/*
 * Host-side orchestration of GPU systems and the GPU device: MIDNIGHT_GPU
 * options, device startup and strict check, CPU fallback execution and
 * snapshots, stats reporting, and cleanup. Compiled only when
 * MN_GPU_SYSTEMS or MN_WINDOW is defined.
 */

#include "midnight_internal.h"

#include <stdio.h>
#include <stdlib.h>

MnGpuOptions mn_gpu_options;

bool mn_gpu_rows = false;

uint64_t mn_gpu_uploads;
uint64_t mn_gpu_downloads;
uint64_t mn_gpu_rows_up;
uint64_t mn_gpu_rows_down;
uint64_t mn_gpu_submissions;
uint64_t mn_gpu_waits;

const MnGpuCheck *mn_gpu_check;

#ifdef MN_GPU
const char *mn_gpu_strict_refused;
#endif

/* A tick has ended whose `stats` line is not printed yet. */
static bool stats_pending;

/* What mn_gpu_run keeps for a block between calls. */
typedef struct MnGpuScratch {
    MnGpuBlock *block;
    /* The block that ran for the first time before this one. */
    struct MnGpuScratch *next;
    uint32_t *uniform;
    /* For a run on the CPU: the outer query's tables that have rows.
     * `starts` has the number of each one's first row, the rows being
     * numbered through the tables in order, and then the number of rows
     * in all; `outer` has each one's outer columns, outer_count for each
     * table. */
    uint32_t table_count;
    uint32_t table_capacity;
    uint64_t *starts;
    void **outer;
    const void **inner;
    /* One buffer per inner column, grown as needed. */
    void **snapshots;
    size_t *snapshot_sizes;
    /* What midnight_gpu.c keeps for the block. */
    void *device;
    /* The `info` line that says why the block runs on the CPU has been
     * printed. */
    bool reported;
    /* The `info` line that says how the block is split has been
     * printed. */
    bool split_reported;
    /* Where a run on the CPU writes its records while no window is open. */
    MnDraw *records;
    size_t record_capacity;
} MnGpuScratch;

/* The block that ran for the first time most recently. */
static MnGpuScratch *gpu_blocks;

static MnGpuScratch *gpu_scratch(MnGpuBlock *block) {
    if (block->state) return block->state;
    MnGpuScratch *scratch = mn_calloc(1, sizeof *scratch);
    scratch->block = block;
    scratch->next = gpu_blocks;
    gpu_blocks = scratch;
    scratch->uniform = mn_calloc(block->uniform_words, sizeof(uint32_t));
    scratch->inner = mn_calloc(block->inner_count + 1, sizeof(void *));
    scratch->snapshots = mn_calloc(block->inner_count + 1, sizeof(void *));
    scratch->snapshot_sizes = mn_calloc(block->inner_count + 1, sizeof(size_t));
    block->state = scratch;
    return scratch;
}

static void *gpu_column(const MnTable *table, const MnGpuColumn *column) {
    if (column->component == MN_GPU_ENTITIES) return table->entities;
    return table->columns[column->component];
}

static bool gpu_writes(const MnGpuBlock *block, uint32_t component) {
    for (uint32_t i = 0; i < block->outer_count; i++) {
        const MnGpuColumn *column = &block->outer_columns[i];
        if (column->component == component && column->write) return true;
    }
    return false;
}

/* Points scratch->inner at the snapshot of each inner column and returns
 * its row count. A column the block does not write, in the only table
 * with rows, stands for itself; anything else is copied. */
static uint32_t gpu_snapshot(const MnGpuBlock *block, MnGpuScratch *scratch) {
    MnQuery *query = block->inner;
    if (!query) return 0;
    uint64_t rows = 0;
    uint32_t populated = 0;
    const MnTable *only = NULL;
    for (uint32_t t = 0; t < query->table_count; t++) {
        const MnTable *table = query->tables[t];
        if (table->count == 0) continue;
        rows += table->count;
        populated++;
        only = table;
    }
    if (rows > UINT32_MAX) mn_out_of_memory();
    for (uint32_t i = 0; i < block->inner_count; i++) {
        const MnGpuColumn *column = &block->inner_columns[i];
        if (populated == 1 && !gpu_writes(block, column->component)) {
            scratch->inner[i] = gpu_column(only, column);
            continue;
        }
        size_t size = mn_mul((size_t)rows, column->size);
        if (size > scratch->snapshot_sizes[i]) {
            scratch->snapshots[i] = mn_realloc(scratch->snapshots[i], size);
            scratch->snapshot_sizes[i] = size;
        }
        char *out = scratch->snapshots[i];
        for (uint32_t t = 0; t < query->table_count; t++) {
            const MnTable *table = query->tables[t];
            if (table->count == 0) continue;
            size_t bytes = (size_t)table->count * column->size;
            memcpy(out, gpu_column(table, column), bytes);
            out += bytes;
        }
        scratch->inner[i] = scratch->snapshots[i];
    }
    return (uint32_t)rows;
}

/* Lists the tables of the outer query that have rows, with their outer
 * columns, and returns the number of rows in all. */
static uint64_t gpu_tables(const MnGpuBlock *block, MnGpuScratch *scratch) {
    const MnQuery *query = block->outer;
    if (query->table_count > scratch->table_capacity) {
        uint32_t capacity = query->table_capacity;
        scratch->starts =
            mn_realloc(scratch->starts, mn_mul((size_t)capacity + 1, sizeof(uint64_t)));
        scratch->outer = mn_realloc(
            scratch->outer,
            mn_mul(mn_mul(capacity, block->outer_count), sizeof(void *)));
        scratch->table_capacity = capacity;
    }
    uint32_t count = 0;
    uint64_t rows = 0;
    for (uint32_t t = 0; t < query->table_count; t++) {
        const MnTable *table = query->tables[t];
        if (table->count == 0) continue;
        void **outer = scratch->outer + (size_t)count * block->outer_count;
        for (uint32_t i = 0; i < block->outer_count; i++) {
            outer[i] = gpu_column(table, &block->outer_columns[i]);
        }
        scratch->starts[count++] = rows;
        rows += table->count;
    }
    if (count != 0) scratch->starts[count] = rows;
    scratch->table_count = count;
    return rows;
}

/* The lowest failure site one thread has recorded. */
typedef struct GpuError {
    _Alignas(64) uint32_t site;
} GpuError;

/* A run of a block on the CPU. */
typedef struct GpuLoop {
    const MnGpuBlock *block;
    const MnGpuScratch *scratch;
    uint64_t rows;
    uint64_t piece_rows;
    /* One for each thread taking part, when the run is split. */
    GpuError *errors;
    /* When the block draws: the records of all its rows, row after row. */
    MnDraw *records;
} GpuLoop;

/* The records of a run on the CPU of a block that draws, `rows` rows of
 * them: at the end of the frame's list while a window is open, otherwise
 * memory of the block's that nothing reads. */
static MnDraw *gpu_records(const MnGpuBlock *block, MnGpuScratch *scratch,
                           uint64_t rows) {
    size_t count = mn_mul((size_t)rows, block->draws);
#ifdef MN_WINDOW
    if (mn_window_is_open()) return mn_window_draws_extend(count);
#endif
    if (count > scratch->record_capacity) {
        scratch->records =
            mn_realloc(scratch->records, mn_mul(count, sizeof(MnDraw)));
        scratch->record_capacity = count;
    }
    return scratch->records;
}

/* Runs the rows numbered `from` up to `to`, table after table. */
static void gpu_rows(const GpuLoop *loop, uint64_t from, uint64_t to,
                     uint32_t *error) {
    const MnGpuScratch *scratch = loop->scratch;
    const MnGpuBlock *block = loop->block;
    uint32_t t = mn_table_of_row(scratch->starts, scratch->table_count, from);
    while (from < to) {
        uint64_t start = scratch->starts[t];
        uint64_t stop = scratch->starts[t + 1] < to ? scratch->starts[t + 1] : to;
        MnGpuRun run = {scratch->uniform,
                        scratch->outer + (size_t)t * block->outer_count,
                        scratch->inner,
                        error,
                        (uint32_t)(from - start),
                        (uint32_t)(stop - start),
                        loop->records ? loop->records + (size_t)start * block->draws
                                      : NULL};
        block->cpu(&run);
        from = stop;
        t++;
    }
}

#ifdef MN_THREADS
static void gpu_piece(void *context, uint64_t piece, uint32_t thread) {
    GpuLoop *loop = context;
    uint64_t from = piece * loop->piece_rows;
    uint64_t to = loop->rows - from < loop->piece_rows ? loop->rows
                                                        : from + loop->piece_rows;
    uint32_t error = UINT32_MAX;
    gpu_rows(loop, from, to, &error);
    if (error < loop->errors[thread].site) loop->errors[thread].site = error;
}
#endif

void mn_gpu_run(MnGpuBlock *block) {
    MnGpuScratch *scratch = gpu_scratch(block);
    MnQuery *query = block->outer;
    mn_query_update(query);
    if (block->inner) mn_query_update(block->inner);

    uint32_t *uniform = scratch->uniform;
    float dt = (float)mn_time.dt;
    float elapsed = (float)mn_time.elapsed;
    float alpha = (float)mn_time.alpha;
    uniform[2] = mn_gpu_seed;
    uniform[3] = block->id;
    uniform[4] = (uint32_t)mn_time.tick;
    memcpy(&uniform[5], &dt, sizeof dt);
    memcpy(&uniform[6], &elapsed, sizeof elapsed);
    memcpy(&uniform[7], &alpha, sizeof alpha);
    if (block->fill) block->fill(uniform);

    const char *reason = "no device";
#ifdef MN_GPU
    mn_gpu_device_start_rt(NULL);
    uint32_t draw_slot = 0;
#ifdef MN_WINDOW
    draw_slot = mn_window_draw_slot();
#endif
    reason = mn_gpu_device_run(block, uniform, &scratch->device, draw_slot);
    if (!reason) {
#ifdef MN_WINDOW
        if (block->draws != 0 && mn_window_is_open()) {
            mn_window_gpu_spans(block, scratch->device, draw_slot);
        }
#endif
        return;
    }
#endif
    if (mn_gpu_options.info && !scratch->reported) {
        scratch->reported = true;
        if (mn_json_lines) {
            MnBuilder b = {0};
            mn_j_begin(&b, "gpu_cpu_block");
            mn_j_str(&b, "system", block->system);
            mn_j_int(&b, "every", block->every);
            mn_j_str(&b, "reason", reason);
            mn_j_say(&b);
        } else {
            mn_say_text("midnight: gpu: %s (every %u) runs on the CPU: %s\n",
                        block->system, (unsigned)block->every, reason);
        }
    }

    uniform[1] = gpu_snapshot(block, scratch);
    uint64_t rows = gpu_tables(block, scratch);
    if (rows == 0) return;
    GpuLoop loop = {block, scratch, rows, rows, NULL, NULL};
    if (block->draws != 0) loop.records = gpu_records(block, scratch, rows);
    uint32_t error = UINT32_MAX;
#ifdef MN_THREADS
    uint64_t weight =
        mn_work_add(block->weight, mn_work_mul(block->inner_weight, uniform[1]));
    MnSplit split = mn_split_of(rows, weight);
    loop.piece_rows = split.piece_rows;
    if (split.threads < 2) {
        gpu_rows(&loop, 0, rows, &error);
    } else {
        if (!scratch->split_reported) {
            scratch->split_reported = true;
            mn_split_report(block->loc, rows, &split);
        }
        GpuError errors[MN_POOL_MAX];
        for (uint32_t t = 0; t < split.threads; t++) {
            errors[t].site = UINT32_MAX;
        }
        loop.errors = errors;
        MnPoolLoop pieces = {gpu_piece, NULL, &loop, split.pieces,
                             split.threads};
        mn_pool_loop(&pieces);
        for (uint32_t t = 0; t < split.threads; t++) {
            if (errors[t].site < error) error = errors[t].site;
        }
    }
#else
    gpu_rows(&loop, 0, rows, &error);
#endif
    if (error != UINT32_MAX) {
        const MnGpuSite *site = &block->sites[error];
        mn_panic(site->loc, "%s", site->message);
    }
}

void mn_gpu_submit(void) {
#ifdef MN_GPU
    mn_gpu_device_submit();
#endif
}

#if defined(MN_GPU) && defined(MN_GPU_SYSTEMS)
/* Runs the strict check on `device` and on the CPU, sets
 * mn_gpu_strict_refused when they differ or with `strict-cpu`, and prints
 * the `info` line that says where strict blocks run. */
static void gpu_strict_check(const char *device) {
    static char reason[400];
    const MnGpuCheck *check = mn_gpu_check;
    if (mn_gpu_options.strict_cpu) {
        snprintf(reason, sizeof reason, "MIDNIGHT_GPU has strict-cpu");
    } else {
        size_t words = (size_t)check->rows * check->results;
        uint32_t *on_device = mn_calloc(words, sizeof(uint32_t));
        uint32_t *on_cpu = mn_calloc(words, sizeof(uint32_t));
        const char *unable = mn_gpu_device_check(check, on_device);
        check->cpu(check->inputs, on_cpu);
        if (unable) {
            snprintf(reason, sizeof reason, "%s can't run the strict check: %s",
                     device, unable);
        } else {
            for (size_t i = 0; i < words; i++) {
                if (on_device[i] == on_cpu[i]) continue;
                snprintf(reason, sizeof reason,
                         "%s failed the strict check (result %u of row %u is "
                         "0x%08x on the device and 0x%08x on the CPU)",
                         device, (unsigned)(i % check->results),
                         (unsigned)(i / check->results), (unsigned)on_device[i],
                         (unsigned)on_cpu[i]);
                break;
            }
        }
        free(on_device);
        free(on_cpu);
    }
    if (reason[0] != '\0') mn_gpu_strict_refused = reason;
    if (!mn_gpu_options.info) return;
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, "gpu_strict");
        mn_j_bool(&b, "passed", !mn_gpu_strict_refused);
        if (mn_gpu_strict_refused) mn_j_str(&b, "difference", reason);
        mn_j_say(&b);
    } else if (mn_gpu_strict_refused) {
        mn_say_text("midnight: gpu: strict blocks run on the CPU: %s\n", reason);
    } else {
        mn_say_text("midnight: gpu: strict check passed\n");
    }
}
#endif

/* With `info`: says the device, NULL for none. */
void mn_gpu_device_line(const char *device) {
    if (!mn_json_lines) {
        mn_say_text("midnight: gpu: %s\n", device ? device : "no device");
        return;
    }
    MnBuilder b = {0};
    mn_j_begin(&b, "gpu_device");
    if (device) mn_j_str(&b, "device", device);
    mn_j_say(&b);
}

/* Reads MIDNIGHT_GPU, once. */
void mn_gpu_read_options(void) {
    static bool read;
    if (read) return;
    read = true;
    static const struct {
        const char *word;
        bool *option;
    } words[] = {
        {"off", &mn_gpu_options.off},
        {"software", &mn_gpu_options.software},
        {"info", &mn_gpu_options.info},
        {"stats", &mn_gpu_options.stats},
        {"rows", &mn_gpu_options.rows},
        {"strict-cpu", &mn_gpu_options.strict_cpu},
    };
    const size_t word_count = sizeof words / sizeof words[0];
    const char *list = getenv("MIDNIGHT_GPU");
    while (list && *list != '\0') {
        size_t len = strcspn(list, ",");
        size_t i = 0;
        while (i < word_count && (strlen(words[i].word) != len ||
                                  memcmp(words[i].word, list, len) != 0)) {
            i++;
        }
        if (i < word_count) {
            *words[i].option = true;
        } else if (len != 0) {
            mn_say_unknown_word("MIDNIGHT_GPU", list, len);
        }
        list += len;
        if (*list == ',') list++;
    }
}

#ifdef MN_GPU
/* The device has been asked for. */
static bool gpu_started;

/* Starts the device, fitting `surface` when that is not NULL, unless it
 * has been asked for before or MIDNIGHT_GPU has `off`, and prints the
 * `info` line. Returns its name, or NULL when there is none. */
const char *mn_gpu_device_start_rt(struct WGPUSurfaceImpl *surface) {
    if (gpu_started) return mn_gpu_device_name();
    gpu_started = true;
    const char *device = NULL;
    if (!mn_gpu_options.off) {
        device = mn_gpu_device_start(mn_gpu_options.software, surface);
    }
    if (mn_gpu_options.info) mn_gpu_device_line(device);
#ifdef MN_GPU_SYSTEMS
    if (device && mn_gpu_check) gpu_strict_check(device);
#endif
    return device;
}
#endif

#ifdef MN_GPU_SYSTEMS
/* Reads MIDNIGHT_GPU, chooses the device and prints the `info` line.
 * When a shown window may open, defer device selection until Window.open
 * provides its surface (or the first GPU block runs) so multi-GPU hosts
 * pick an adapter that can present to that surface. */
void mn_gpu_start(void) {
    mn_gpu_read_options();
    mn_gpu_rows = mn_gpu_options.rows;
#ifdef MN_GPU
#ifdef MN_WINDOW_SHOW
    if (mn_window_is_headless()) mn_gpu_device_start_rt(NULL);
#else
    mn_gpu_device_start_rt(NULL);
#endif
#else
    if (mn_gpu_options.info) mn_gpu_device_line(NULL);
#endif
}

/* Waits for the device to finish the work the tick gave it; a frame in
 * flight is waited for by the next frame. With `stats`, the tick's line is
 * printed when the next tick starts or the program ends, so that it also
 * counts what the top-level code after the tick transfers. */
void mn_gpu_tick_end(void) {
#ifdef MN_GPU
    mn_gpu_device_wait_work();
#endif
    if (mn_gpu_options.stats) stats_pending = true;
}
#endif

/* Prints the `stats` line of the last tick that ended, if it has not been
 * printed. */
void mn_gpu_stats_line(void) {
    if (!stats_pending) return;
    stats_pending = false;
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, "stats");
        mn_j_int(&b, "tick", mn_time.tick - 1);
        mn_j_int(&b, "uploads", (int64_t)mn_gpu_uploads);
        mn_j_int(&b, "downloads", (int64_t)mn_gpu_downloads);
        mn_j_int(&b, "rows_up", (int64_t)mn_gpu_rows_up);
        mn_j_int(&b, "rows_down", (int64_t)mn_gpu_rows_down);
        mn_j_int(&b, "submissions", (int64_t)mn_gpu_submissions);
        mn_j_int(&b, "waits", (int64_t)mn_gpu_waits);
        mn_j_say(&b);
    } else {
        mn_say_text(
            "midnight: gpu: tick %lld: %llu upload%s, %llu download%s, "
            "%llu row%s up, %llu row%s down, %llu submission%s, %llu wait%s\n",
            (long long)(mn_time.tick - 1), (unsigned long long)mn_gpu_uploads,
            mn_gpu_uploads == 1 ? "" : "s",
            (unsigned long long)mn_gpu_downloads,
            mn_gpu_downloads == 1 ? "" : "s",
            (unsigned long long)mn_gpu_rows_up, mn_gpu_rows_up == 1 ? "" : "s",
            (unsigned long long)mn_gpu_rows_down,
            mn_gpu_rows_down == 1 ? "" : "s",
            (unsigned long long)mn_gpu_submissions,
            mn_gpu_submissions == 1 ? "" : "s",
            (unsigned long long)mn_gpu_waits, mn_gpu_waits == 1 ? "" : "s");
    }
    mn_gpu_uploads = 0;
    mn_gpu_downloads = 0;
    mn_gpu_rows_up = 0;
    mn_gpu_rows_down = 0;
    mn_gpu_submissions = 0;
    mn_gpu_waits = 0;
}

/* Releases what mn_gpu_run kept for every block, then the device. */
void mn_gpu_finish(void) {
    while (gpu_blocks) {
        MnGpuScratch *scratch = gpu_blocks;
        gpu_blocks = scratch->next;
#ifdef MN_GPU
        mn_gpu_device_forget(scratch->device);
#endif
        for (uint32_t i = 0; i < scratch->block->inner_count; i++) {
            free(scratch->snapshots[i]);
        }
        free(scratch->uniform);
        free(scratch->starts);
        free(scratch->outer);
        free(scratch->inner);
        free(scratch->snapshots);
        free(scratch->snapshot_sizes);
        free(scratch->records);
        scratch->block->state = NULL;
        free(scratch);
    }
#ifdef MN_GPU
    mn_gpu_device_finish();
#endif
}
