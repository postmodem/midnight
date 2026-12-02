/*
 * Splitting independent `each` loops and GPU CPU-fallback loops across
 * threads: MIDNIGHT_THREADS options, piece sizing, per-thread stretch
 * buffers, deterministic join, and failure reporting. Compiled only when
 * MN_THREADS is defined.
 */

#define _POSIX_C_SOURCE 200809L

#include "midnight_internal.h"

#include <pthread.h>
#include <setjmp.h>
#include <stdlib.h>

/* A piece is this much work, in the units of a loop's weight. */
#define MN_PIECE_WORK UINT64_C(25000)
/* A loop with less work than this runs on the thread that reached it. */
#define MN_SPLIT_WORK UINT64_C(800000)
/* One thread takes part for every this much work. */
#define MN_THREAD_WORK UINT64_C(200000)

/* The words of MIDNIGHT_THREADS that are not the pool's. */
static struct {
    bool small;
    bool info;
} thread_options;

_Thread_local struct MnLoopThread *mn_loop_thread;

/* Divides a loop of `rows` rows whose runs weigh `weight` each. The size
 * of a piece and the choice to split depend on those two alone. */
MnSplit mn_split_of(uint64_t rows, uint64_t weight) {
    MnSplit split = {rows, 1, 1};
    uint32_t count = mn_pool_threads();
    if (count < 2 || rows < 2) return split;
    if (weight == 0) weight = 1;
    uint64_t piece_rows = 1;
    uint64_t threads = rows;
    if (!thread_options.small) {
        uint64_t work = mn_work_mul(rows, weight);
        if (work < MN_SPLIT_WORK) return split;
        piece_rows = MN_PIECE_WORK / weight;
        if (piece_rows == 0) piece_rows = 1;
        threads = work / MN_THREAD_WORK;
        if (threads < 2) threads = 2;
    }
    uint64_t pieces = (rows - 1) / piece_rows + 1;
    if (threads > pieces) threads = pieces;
    if (threads > count) threads = count;
    if (threads < 2) return split;
    split.piece_rows = piece_rows;
    split.pieces = pieces;
    split.threads = (uint32_t)threads;
    return split;
}

/* With `info`: the line for a loop that is split for the first time. */
void mn_split_report(MnLoc loc, uint64_t rows, const MnSplit *split) {
    if (!thread_options.info) return;
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, "threads_split");
        mn_j_str(&b, "file", loc.file);
        mn_j_int(&b, "line", loc.line);
        mn_j_int(&b, "rows", (int64_t)rows);
        mn_j_int(&b, "pieces", (int64_t)split->pieces);
        mn_j_int(&b, "threads", split->threads);
        mn_j_say(&b);
        return;
    }
    mn_say_text("midnight: threads: %s:%d: %llu row%s in %llu piece%s on %u threads\n",
                loc.file, (int)loc.line, (unsigned long long)rows,
                rows == 1 ? "" : "s", (unsigned long long)split->pieces,
                split->pieces == 1 ? "" : "s", (unsigned)split->threads);
}

/* Reads MIDNIGHT_THREADS and sets the thread count. */
void mn_threads_start(void) {
    MnPoolOptions options = {0, false, false, false, false};
    static const struct {
        const char *word;
        int which;
    } words[] = {
        {"small", 0}, {"reverse", 1}, {"jitter", 2}, {"awake", 3}, {"info", 4},
    };
    const size_t word_count = sizeof words / sizeof words[0];
    thread_options.small = false;
    thread_options.info = false;
    const char *list = getenv("MIDNIGHT_THREADS");
    while (list && *list != '\0') {
        size_t len = strcspn(list, ",");
        size_t i = 0;
        while (i < word_count && (strlen(words[i].word) != len ||
                                  memcmp(words[i].word, list, len) != 0)) {
            i++;
        }
        uint32_t number = 0;
        bool digits = len != 0 && len <= 3;
        for (size_t at = 0; digits && at < len; at++) {
            digits = list[at] >= '0' && list[at] <= '9';
            number = number * 10 + (uint32_t)(list[at] - '0');
        }
        if (i < word_count) {
            switch (words[i].which) {
            case 0: thread_options.small = true; break;
            case 1: options.reverse = true; break;
            case 2: options.jitter = true; break;
            case 3: options.awake = true; break;
            default: thread_options.info = true; break;
            }
        } else if (digits && number >= 1 && number <= MN_POOL_MAX) {
            options.threads = number;
        } else if (len != 0) {
            mn_say_unknown_word("MIDNIGHT_THREADS", list, len);
        }
        list += len;
        if (*list == ',') list++;
    }
    options.json = mn_json_lines;
    mn_pool_start(&options);
    if (thread_options.info && mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, "threads");
        mn_j_int(&b, "threads", mn_pool_threads());
        mn_j_say(&b);
    } else if (thread_options.info) {
        mn_say_text("midnight: threads: %u\n", (unsigned)mn_pool_threads());
    }
}

/* ---- Independent loops ---------------------------------------------------- */

/* Makes the CPU copies of a loop's terms current, as the code of an
 * ordinary `each` does before its tables. */
static void loop_use(const MnLoop *loop) {
    if (loop->use_count == 0 || !mn_gpu_active) return;
    bool overwrites = false;
    for (uint32_t i = 0; i < loop->use_count; i++) {
        if (loop->uses[i].use == MN_USE_OVERWRITE) overwrites = true;
    }
    if (overwrites || mn_gpu_only) {
        mn_gpu_use(loop->query, loop->uses, loop->use_count);
    }
}

/* Reports the tables a loop assigned in: `flags` has wrote_count flags for
 * each of the tables, table after table. */
static void loop_wrote(const MnLoop *loop, MnTable *const *tables,
                       uint32_t table_count, const bool *flags) {
    for (uint32_t t = 0; t < table_count; t++) {
        for (uint32_t i = 0; i < loop->wrote_count; i++) {
            if (flags[(size_t)t * loop->wrote_count + i]) {
                mn_wrote(tables[t], loop->wrote[i]);
            }
        }
    }
}

/* Runs every row of a loop as one piece on the calling thread. Inside a
 * piece it leaves the world's state alone: the loop is part of that
 * piece. */
static void loop_whole(MnLoop *loop, const void *env, int64_t *sums) {
    MnQuery *query = loop->query;
    bool in_piece = MN_IN_PIECE;
    bool *wrote = NULL;
    if (!in_piece) {
        mn_world.defer_depth++;
        loop_use(loop);
        if (loop->wrote_count != 0 && mn_gpu_active) {
            wrote = mn_calloc(mn_mul(query->table_count, loop->wrote_count),
                              sizeof(bool));
        }
    }
    uint32_t last = query->table_count - 1;
    MnPiece piece = {query->tables, query->table_count, 0,
                     query->tables[last]->count, sums, wrote};
    loop->run(&piece, env);
    if (wrote) {
        loop_wrote(loop, query->tables, query->table_count, wrote);
        free(wrote);
    }
    mn_defer_leave();
}

/* Bytes one thread collects while it runs pieces. */
typedef struct MnBytes {
    unsigned char *data;
    size_t len;
    size_t capacity;
} MnBytes;

/* What one piece queued, emitted of one event type, or drew: `count`
 * records in the bytes `begin` up to `end` of the buffer of that kind of the
 * thread that ran it. Kind 0 is queued changes; kind 1 + e is events of
 * type e; kind 1 + the number of events is draws. */
typedef struct MnStretch {
    uint64_t piece;
    uint32_t kind;
    uint32_t thread;
    size_t begin;
    size_t end;
    uint64_t count;
#ifdef MN_WINDOW
    size_t keys_begin;
    size_t keys_end;
    bool has_keys;
#endif
} MnStretch;

/* What a thread keeps for the pieces it runs of one loop. */
struct MnLoopThread {
    /* The piece it is running. */
    _Alignas(64) uint64_t piece;
    uint32_t index;
    /* Where a piece that fails goes on. */
    sigjmp_buf jump;
    /* One per kind. */
    MnBytes *buffers;
    /* Per kind: which of `stretches` is the newest of that kind, or
     * SIZE_MAX. */
    size_t *last;
    MnStretch *stretches;
    size_t stretch_count;
    size_t stretch_capacity;
#ifdef MN_WINDOW
    /* Paired MnPieceKey entries for draw stretches that use `z:`. */
    MnBytes draw_keys;
#endif
    /* The totals of its pieces. */
    int64_t *sums;
    uint32_t sum_capacity;
    /* For each table with rows, the loop's wrote_count flags. */
    bool *wrote;
    size_t wrote_capacity;
};

/* What split loops share. One runs at a time. */
static struct {
    struct MnLoopThread *threads;
    uint32_t thread_count;
    /* The tables of the loop that have rows; `starts` has the number of
     * each one's first row, the rows being numbered through the tables in
     * order, and then the number of rows in all. */
    MnTable **tables;
    uint64_t *starts;
    uint32_t table_capacity;
    /* Working space for joining the pieces: every stretch; for each one,
     * the next stretch of its piece or UINT32_MAX; and for each piece, its
     * first stretch or UINT32_MAX. */
    MnStretch *joined;
    uint32_t *next;
    size_t joined_capacity;
    uint32_t *first;
    uint64_t first_capacity;
    /* The earliest piece that has failed, and its error. */
    pthread_mutex_t lock;
    uint64_t failed_piece;
    char *failed_text;
} loops = {.lock = PTHREAD_MUTEX_INITIALIZER};

unsigned char *mn_piece_bytes(struct MnLoopThread *thread, uint32_t kind,
                              size_t need) {
    MnBytes *bytes = &thread->buffers[kind];
    if (bytes->capacity - bytes->len < need) {
        size_t capacity = bytes->capacity ? bytes->capacity : 1024;
        while (capacity - bytes->len < need) {
            if (capacity > SIZE_MAX / 2) mn_out_of_memory();
            capacity *= 2;
        }
        bytes->data = mn_realloc(bytes->data, capacity);
        bytes->capacity = capacity;
    }
    size_t newest = thread->last[kind];
    if (newest == SIZE_MAX || thread->stretches[newest].piece != thread->piece) {
        if (thread->stretch_count == thread->stretch_capacity) {
            size_t capacity =
                thread->stretch_capacity ? thread->stretch_capacity * 2 : 16;
            thread->stretches = mn_realloc(thread->stretches,
                                           mn_mul(capacity, sizeof(MnStretch)));
            thread->stretch_capacity = capacity;
        }
        newest = thread->stretch_count++;
        thread->stretches[newest] = (MnStretch){
            .piece = thread->piece,
            .kind = kind,
            .thread = thread->index,
            .begin = bytes->len,
            .end = bytes->len,
            .count = 0,
        };
        thread->last[kind] = newest;
    }
    unsigned char *at = bytes->data + bytes->len;
    bytes->len += need;
    thread->stretches[newest].end = bytes->len;
    thread->stretches[newest].count++;
    return at;
}

#ifdef MN_WINDOW
static void bytes_reserve(MnBytes *bytes, size_t need) {
    if (bytes->capacity - bytes->len < need) {
        size_t capacity = bytes->capacity ? bytes->capacity : 256;
        while (capacity - bytes->len < need) {
            if (capacity > SIZE_MAX / 2) mn_out_of_memory();
            capacity *= 2;
        }
        bytes->data = mn_realloc(bytes->data, capacity);
        bytes->capacity = capacity;
    }
}

MnDraw *mn_piece_draw(struct MnLoopThread *thread, size_t count, bool has_z,
                      float z) {
    uint32_t kind = 1 + mn_world.program->event_count;
    MnDraw *record =
        (MnDraw *)(void *)mn_piece_bytes(thread, kind, count * sizeof(MnDraw));
    MnStretch *st = &thread->stretches[thread->last[kind]];
    st->count += count - 1;
    MnPieceKey key = {has_z ? z : 0.0f, has_z ? 1 : 0};
    if (!st->has_keys) {
        if (!has_z) return record;
        size_t need = mn_mul((size_t)st->count, sizeof(MnPieceKey));
        bytes_reserve(&thread->draw_keys, need);
        st->has_keys = true;
        st->keys_begin = thread->draw_keys.len;
        size_t before = (size_t)st->count - count;
        if (before > 0) {
            memset(thread->draw_keys.data + thread->draw_keys.len, 0,
                   before * sizeof(MnPieceKey));
        }
        for (size_t i = 0; i < count; i++) {
            memcpy(thread->draw_keys.data + thread->draw_keys.len +
                       (before + i) * sizeof(MnPieceKey),
                   &key, sizeof key);
        }
        thread->draw_keys.len += need;
        st->keys_end = thread->draw_keys.len;
    } else {
        bytes_reserve(&thread->draw_keys, count * sizeof(MnPieceKey));
        for (size_t i = 0; i < count; i++) {
            memcpy(thread->draw_keys.data + thread->draw_keys.len, &key, sizeof key);
            thread->draw_keys.len += sizeof(MnPieceKey);
        }
        st->keys_end = thread->draw_keys.len;
    }
    return record;
}
#endif

_Noreturn void mn_piece_fail(struct MnLoopThread *thread, char *text) {
    pthread_mutex_lock(&loops.lock);
    if (thread->piece < loops.failed_piece) {
        free(loops.failed_text);
        loops.failed_text = text;
        loops.failed_piece = thread->piece;
    } else {
        free(text);
    }
    pthread_mutex_unlock(&loops.lock);
    mn_pool_fail(thread->piece);
    siglongjmp(thread->jump, 1);
}

/* Every piece before the earliest failed one has finished: reports its
 * error, which is the one the loop stops with on one thread. */
static void loop_failed(void *context, uint64_t piece) {
    (void)context;
    (void)piece;
    pthread_mutex_lock(&loops.lock);
    mn_say(loops.failed_text, strlen(loops.failed_text));
    mn_leave(1);
}

/* One run of a split loop. */
typedef struct LoopRun {
    const MnLoop *loop;
    const void *env;
    uint64_t rows;
    uint64_t piece_rows;
    /* How many tables have rows. */
    uint32_t table_count;
    /* The pieces record the tables they assign in. */
    bool flags;
} LoopRun;

static void loop_piece(void *context, uint64_t piece, uint32_t index) {
    const LoopRun *run = context;
    const MnLoop *loop = run->loop;
    struct MnLoopThread *thread = &loops.threads[index];
    uint64_t from = piece * run->piece_rows;
    uint64_t to = run->rows - from < run->piece_rows ? run->rows
                                                      : from + run->piece_rows;
    uint32_t first = mn_table_of_row(loops.starts, run->table_count, from);
    uint32_t last = mn_table_of_row(loops.starts, run->table_count, to - 1);
    MnPiece rows = {
        loops.tables + first,
        last - first + 1,
        (uint32_t)(from - loops.starts[first]),
        (uint32_t)(to - loops.starts[last]),
        thread->sums,
        run->flags ? thread->wrote + (size_t)first * loop->wrote_count : NULL,
    };
    thread->piece = piece;
    mn_loop_thread = thread;
    if (sigsetjmp(thread->jump, 0) == 0) loop->run(&rows, run->env);
    mn_loop_thread = NULL;
}

static int stretch_order(const void *a, const void *b) {
    const MnStretch *x = a;
    const MnStretch *y = b;
    if (x->piece != y->piece) return x->piece < y->piece ? -1 : 1;
    return x->kind < y->kind ? -1 : x->kind > y->kind;
}

/* Hands one stretch to the world: queued changes to the end of the queue,
 * events to the end of their buffer, draws to the end of the list. */
static void stretch_append(const MnStretch *stretch) {
    const MnBytes *bytes = &loops.threads[stretch->thread].buffers[stretch->kind];
    size_t size = stretch->end - stretch->begin;
    if (stretch->kind == 0) {
        memcpy(mn_commands_extend(size), bytes->data + stretch->begin, size);
        mn_world.deferred_count += (size_t)stretch->count;
    } else if (stretch->kind == 1 + mn_world.program->event_count) {
#ifdef MN_WINDOW
        const MnDraw *recs =
            (const MnDraw *)(const void *)(bytes->data + stretch->begin);
        const MnPieceKey *keys = NULL;
        if (stretch->has_keys) {
            const MnBytes *kb = &loops.threads[stretch->thread].draw_keys;
            keys = (const MnPieceKey *)(const void *)(kb->data + stretch->keys_begin);
        }
        mn_window_draws_extend_keys(recs, keys, (size_t)stretch->count);
#endif
    } else {
        memcpy(mn_events_extend(stretch->kind - 1, stretch->count),
               bytes->data + stretch->begin, size);
    }
}

/* Appends what the pieces queued to the world's queue and what they
 * emitted to the event buffers, piece after piece: the order in which one
 * thread queues and emits. A piece has one stretch of a kind at most, and
 * the kinds go to different places, so only the order of the pieces
 * counts. */
static void loop_join(uint32_t threads, uint64_t pieces) {
    size_t total = 0;
    for (uint32_t t = 0; t < threads; t++) {
        total += loops.threads[t].stretch_count;
    }
    if (total == 0) return;
    if (total > loops.joined_capacity) {
        loops.joined = mn_realloc(loops.joined, mn_mul(total, sizeof(MnStretch)));
        loops.next = mn_realloc(loops.next, mn_mul(total, sizeof(uint32_t)));
        loops.joined_capacity = total;
    }
    size_t at = 0;
    for (uint32_t t = 0; t < threads; t++) {
        const struct MnLoopThread *thread = &loops.threads[t];
        if (thread->stretch_count == 0) continue;
        memcpy(loops.joined + at, thread->stretches,
               thread->stretch_count * sizeof(MnStretch));
        at += thread->stretch_count;
    }
    /* With stretches for few of very many pieces, or too many to number
     * in 32 bits, they are sorted. */
    if (pieces / 64 > total || total >= UINT32_MAX) {
        qsort(loops.joined, total, sizeof(MnStretch), stretch_order);
        for (size_t i = 0; i < total; i++) stretch_append(&loops.joined[i]);
        return;
    }
    /* Otherwise each piece gets the list of its stretches. */
    if (pieces > loops.first_capacity) {
        loops.first = mn_realloc(loops.first, mn_mul(pieces, sizeof(uint32_t)));
        loops.first_capacity = pieces;
    }
    memset(loops.first, 0xff, (size_t)pieces * sizeof(uint32_t));
    for (size_t i = 0; i < total; i++) {
        uint64_t piece = loops.joined[i].piece;
        loops.next[i] = loops.first[piece];
        loops.first[piece] = (uint32_t)i;
    }
    for (uint64_t piece = 0; piece < pieces; piece++) {
        for (uint32_t i = loops.first[piece]; i != UINT32_MAX; i = loops.next[i]) {
            stretch_append(&loops.joined[i]);
        }
    }
}

/* Runs the rows of a loop in pieces on several threads. */
static void loop_split(MnLoop *loop, const void *env, int64_t *sums,
                       uint64_t rows, const MnSplit *split) {
    MnWorld *w = &mn_world;
    MnQuery *query = loop->query;
#ifdef MN_WINDOW
    mn_window_draws_settle();
#endif
    w->defer_depth++;
    loop_use(loop);

    if (query->table_count > loops.table_capacity) {
        uint32_t capacity = query->table_capacity;
        loops.tables =
            mn_realloc(loops.tables, mn_mul(capacity, sizeof(MnTable *)));
        loops.starts = mn_realloc(loops.starts,
                                  mn_mul((size_t)capacity + 1, sizeof(uint64_t)));
        loops.table_capacity = capacity;
    }
    uint32_t tables = 0;
    uint64_t numbered = 0;
    for (uint32_t t = 0; t < query->table_count; t++) {
        MnTable *table = query->tables[t];
        if (table->count == 0) continue;
        loops.tables[tables] = table;
        loops.starts[tables++] = numbered;
        numbered += table->count;
    }
    loops.starts[tables] = numbered;

    if (!loops.threads) {
        loops.thread_count = mn_pool_threads();
        size_t size = mn_mul(loops.thread_count, sizeof(struct MnLoopThread));
        loops.threads = aligned_alloc(_Alignof(struct MnLoopThread), size);
        if (!loops.threads) mn_out_of_memory();
        memset(loops.threads, 0, size);
    }
    uint32_t kinds = 2 + w->program->event_count;
    bool flags = loop->wrote_count != 0 && mn_gpu_active;
    size_t flag_count = flags ? mn_mul(tables, loop->wrote_count) : 0;
    for (uint32_t t = 0; t < split->threads; t++) {
        struct MnLoopThread *thread = &loops.threads[t];
        thread->index = t;
        if (!thread->buffers) {
            thread->buffers = mn_calloc(kinds, sizeof(MnBytes));
            thread->last = mn_calloc(kinds, sizeof(size_t));
        }
        for (uint32_t kind = 0; kind < kinds; kind++) {
            thread->buffers[kind].len = 0;
            thread->last[kind] = SIZE_MAX;
        }
        thread->stretch_count = 0;
#ifdef MN_WINDOW
        thread->draw_keys.len = 0;
#endif
        if (loop->sum_count > thread->sum_capacity) {
            thread->sums = mn_realloc(
                thread->sums, mn_mul(loop->sum_count, sizeof(int64_t)));
            thread->sum_capacity = loop->sum_count;
        }
        for (uint32_t i = 0; i < loop->sum_count; i++) thread->sums[i] = 0;
        if (flag_count > thread->wrote_capacity) {
            thread->wrote = mn_realloc(thread->wrote, flag_count);
            thread->wrote_capacity = flag_count;
        }
        for (size_t i = 0; i < flag_count; i++) thread->wrote[i] = false;
    }
    loops.failed_piece = UINT64_MAX;
    if (!loop->reported) {
        loop->reported = true;
        mn_split_report(loop->loc, rows, split);
    }

    LoopRun run = {loop, env, rows, split->piece_rows, tables, flags};
    MnPoolLoop pieces = {loop_piece, loop_failed, &run, split->pieces,
                         split->threads};
    mn_pool_loop(&pieces);

    loop_join(split->threads, split->pieces);
    for (uint32_t t = 0; t < split->threads; t++) {
        const struct MnLoopThread *thread = &loops.threads[t];
        for (uint32_t i = 0; i < loop->sum_count; i++) {
            sums[i] = (int64_t)((uint64_t)sums[i] + (uint64_t)thread->sums[i]);
        }
    }
    if (flags) {
        /* The flags of thread 0 become those of every thread. */
        bool *all = loops.threads[0].wrote;
        for (uint32_t t = 1; t < split->threads; t++) {
            for (size_t i = 0; i < flag_count; i++) {
                all[i] |= loops.threads[t].wrote[i];
            }
        }
        loop_wrote(loop, loops.tables, tables, all);
    }
    if (--w->defer_depth == 0 && w->deferred_count != 0) mn_flush();
}

/* Releases what split loops kept. */
void mn_loops_finish(void) {
    for (uint32_t t = 0; t < loops.thread_count; t++) {
        struct MnLoopThread *thread = &loops.threads[t];
        if (thread->buffers) {
            uint32_t kinds = 2 + mn_world.program->event_count;
            for (uint32_t kind = 0; kind < kinds; kind++) {
                free(thread->buffers[kind].data);
            }
        }
        free(thread->buffers);
        free(thread->last);
        free(thread->stretches);
#ifdef MN_WINDOW
        free(thread->draw_keys.data);
#endif
        free(thread->sums);
        free(thread->wrote);
    }
    free(loops.threads);
    free(loops.tables);
    free(loops.starts);
    free(loops.joined);
    free(loops.next);
    free(loops.first);
    free(loops.failed_text);
    loops.threads = NULL;
    loops.thread_count = 0;
    loops.tables = NULL;
    loops.starts = NULL;
    loops.table_capacity = 0;
    loops.joined = NULL;
    loops.next = NULL;
    loops.joined_capacity = 0;
    loops.first = NULL;
    loops.first_capacity = 0;
    loops.failed_text = NULL;
}

void mn_loop(MnLoop *loop, const void *env, int64_t *sums) {
    for (uint32_t i = 0; i < loop->sum_count; i++) sums[i] = 0;
    MnQuery *query = loop->query;
    bool in_piece = MN_IN_PIECE;
    /* Inside a piece the query is up to date: the loop that is split
     * lists it. */
    if (!in_piece) mn_query_update(query);
    if (query->table_count == 0) return;
    if (!in_piece && mn_world.defer_depth == 0 && mn_pool_threads() > 1) {
        for (uint32_t i = 0; i < loop->query_count; i++) {
            mn_query_update(loop->queries[i]);
        }
        uint64_t rows = mn_query_rows(query);
        MnSplit split = mn_split_of(rows, loop->weight());
        if (split.threads > 1) {
            loop_split(loop, env, sums, rows, &split);
            return;
        }
    }
    loop_whole(loop, env, sums);
}
