/*
 * The Midnight runtime. See midnight_rt.h for what each function promises.
 */

#define _POSIX_C_SOURCE 200809L

#include "midnight_internal.h"

#include <errno.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

MnWorld mn_world;
MnTime mn_time = {0, 1.0 / 60, 0.0, 1.0};
const MnImageDecl *mn_images = NULL;
uint32_t mn_image_count = 0;

/* ---- Leaving the program ----------------------------------------------- */

/* mn_leave, mn_out_of_memory, mn_malloc, mn_calloc and mn_realloc are also
 * called from midnight_gpu.c, which finds them in midnight_gpu.h. */

/* Flushes both standard streams and ends the process at once. */
_Noreturn void mn_leave(int status) {
    fflush(stdout);
    fflush(stderr);
    _Exit(status);
}

/* ---- Lines on standard error --------------------------------------------- */

/* MIDNIGHT_FORMAT=json: every line on standard error is one JSON object. */
bool mn_json_lines;

/* The bytes the program has written to standard output. */
int64_t mn_stdout_bytes;

/* Writes one whole line to standard error, standard output written out
 * first. Every line the runtime writes goes through here but the
 * out-of-memory lines, which allocate nothing. */
void mn_say(const char *bytes, size_t len) {
    fflush(stdout);
    fwrite(bytes, 1, len, stderr);
}

/* Formats as vprintf does, into new memory. */
char *mn_vformat(const char *format, va_list args) {
    va_list again;
    va_copy(again, args);
    int len = vsnprintf(NULL, 0, format, again);
    va_end(again);
    size_t size = (size_t)(len < 0 ? 0 : len) + 1;
    char *text = malloc(size);
    if (!text) mn_out_of_memory();
    vsnprintf(text, size, format, args);
    return text;
}

/* Says a line of text, formatted as printf does; `format` ends in a
 * newline. */
void mn_say_text(const char *format, ...) {
    va_list args;
    va_start(args, format);
    char *text = mn_vformat(format, args);
    va_end(args);
    mn_say(text, strlen(text));
    free(text);
}

void mn_j_lit(MnBuilder *b, const char *text) {
    mn_sb_bytes(b, text, (int64_t)strlen(text));
}

/* Begins a line: `{"kind":"KIND"`. */
void mn_j_begin(MnBuilder *b, const char *kind) {
    mn_j_lit(b, "{\"kind\":\"");
    mn_j_lit(b, kind);
    mn_j_lit(b, "\"");
}

/* A member's key, after another member. */
void mn_j_key(MnBuilder *b, const char *key) {
    mn_j_lit(b, ",\"");
    mn_j_lit(b, key);
    mn_j_lit(b, "\":");
}

void mn_j_str(MnBuilder *b, const char *key, const char *text) {
    mn_j_key(b, key);
    mn_json_bytes(b, text, (int64_t)strlen(text));
}

void mn_j_int(MnBuilder *b, const char *key, int64_t value) {
    mn_j_key(b, key);
    mn_sb_int(b, value);
}

void mn_j_bool(MnBuilder *b, const char *key, bool value) {
    mn_j_key(b, key);
    mn_sb_bool(b, value);
}

/* Ends the line, says it and frees the builder's storage. */
void mn_j_say(MnBuilder *b) {
    mn_j_lit(b, "}\n");
    mn_say(b->bytes, (size_t)b->len);
    free(b->bytes);
    *b = (MnBuilder){0};
}

void mn_json_bytes(MnBuilder *b, const char *bytes, int64_t len) {
    static const char hex[] = "0123456789abcdef";
    const unsigned char *at = (const unsigned char *)bytes;
    const unsigned char *end = at + (len > 0 ? len : 0);
    mn_sb_bytes(b, "\"", 1);
    while (at < end) {
        unsigned char c = *at;
        if (c == '"' || c == '\\') {
            char escaped[2] = {'\\', (char)c};
            mn_sb_bytes(b, escaped, 2);
            at++;
        } else if (c == '\n' || c == '\r' || c == '\t') {
            char escaped[2] = {'\\', c == '\n' ? 'n' : c == '\r' ? 'r' : 't'};
            mn_sb_bytes(b, escaped, 2);
            at++;
        } else if (c < 0x20 || c == 0x7f) {
            char escaped[6] = {'\\', 'u', '0', '0', hex[c >> 4], hex[c & 15]};
            mn_sb_bytes(b, escaped, 6);
            at++;
        } else if (c < 0x80) {
            mn_sb_bytes(b, (const char *)at, 1);
            at++;
        } else {
            /* A UTF-8 sequence, or U+FFFD for a byte that does not begin
             * a valid one. */
            int need = c >= 0xc2 && c <= 0xdf   ? 1
                       : c >= 0xe0 && c <= 0xef ? 2
                       : c >= 0xf0 && c <= 0xf4 ? 3
                                                : -1;
            bool valid = need > 0 && end - at > need;
            for (int i = 1; valid && i <= need; i++) {
                valid = (at[i] & 0xc0) == 0x80;
            }
            if (valid && c == 0xe0) valid = at[1] >= 0xa0;
            if (valid && c == 0xed) valid = at[1] < 0xa0;
            if (valid && c == 0xf0) valid = at[1] >= 0x90;
            if (valid && c == 0xf4) valid = at[1] < 0x90;
            if (valid) {
                mn_sb_bytes(b, (const char *)at, need + 1);
                at += need + 1;
            } else {
                mn_sb_bytes(b, "\xef\xbf\xbd", 3);
                at++;
            }
        }
    }
    mn_sb_bytes(b, "\"", 1);
}

/* A non-finite number as JSON: "NaN", "Infinity" or "-Infinity". */
static bool json_non_finite(MnBuilder *b, double value) {
    if (value == value && value - value == 0.0) return false;
    mn_j_lit(b, value != value ? "\"NaN\"" : value < 0 ? "\"-Infinity\"" : "\"Infinity\"");
    return true;
}

void mn_json_float(MnBuilder *b, double value) {
    if (json_non_finite(b, value)) return;
    char text[MN_FLOAT_TEXT];
    mn_sb_bytes(b, text, mn_format_number(value, false, text));
}

void mn_json_float32(MnBuilder *b, float value) {
    if (json_non_finite(b, value)) return;
    char text[MN_FLOAT_TEXT];
    mn_sb_bytes(b, text, mn_format_number(value, true, text));
}

void mn_sb_float32(MnBuilder *b, float value) {
    char text[MN_FLOAT_TEXT];
    mn_sb_bytes(b, text, mn_format_number(value, true, text));
}

void mn_json_str(MnBuilder *b, MnString s) {
    mn_json_bytes(b, s ? s->bytes : "", s ? s->len : 0);
}

static int format_entity(MnEntity e, char *out);

void mn_json_entity(MnBuilder *b, MnEntity e) {
    char text[MN_ENTITY_TEXT];
    int len = format_entity(e, text);
    mn_json_bytes(b, text, len);
}

void mn_json_image(MnBuilder *b, MnImage img) {
    uint32_t id = img.head & MN_IMAGE_ID_MASK;
    if (id == 0 || id > mn_image_count) {
        mn_j_lit(b, "{}");
        return;
    }
    const MnImageDecl *d = &mn_images[id - 1];
    mn_j_lit(b, "{\"name\":");
    mn_json_bytes(b, d->name, (int64_t)strlen(d->name));
    if (d->sheet) mn_j_int(b, "frame", (int64_t)img.frame);
    uint32_t o = (img.head >> 16) & 7u;
    bool sw = (o & 4u) != 0;
    bool flip_x = sw ? (o == 4u || o == 7u) : ((o & 1u) != 0);
    bool flip_y = sw ? false : ((o & 2u) != 0);
    mn_j_bool(b, "flip_x", flip_x);
    mn_j_bool(b, "flip_y", flip_y);
    if (sw) mn_j_str(b, "turn", (o == 5u || o == 7u) ? "cw" : "ccw");
    mn_j_lit(b, "}");
}

/* Says that a variable has a word it does not know. */
void mn_say_unknown_word(const char *variable, const char *word, size_t len) {
    if (!mn_json_lines) {
        mn_say_text("midnight: %s: unknown word `%.*s`\n", variable, (int)len, word);
        return;
    }
    MnBuilder b = {0};
    mn_j_begin(&b, "unknown_word");
    mn_j_str(&b, "variable", variable);
    mn_j_key(&b, "word");
    mn_json_bytes(&b, word, (int64_t)len);
    mn_j_say(&b);
}

/* Reads MIDNIGHT_FORMAT and, for JSON, says the first line. */
static void format_start(const MnProgram *program) {
    const char *format = getenv("MIDNIGHT_FORMAT");
    bool known = !format || *format == '\0' || strcmp(format, "text") == 0;
    if (format && strcmp(format, "json") == 0) {
        known = true;
        mn_json_lines = true;
        MnBuilder b = {0};
        mn_j_begin(&b, "midnight");
        mn_j_int(&b, "format", 3);
        mn_j_str(&b, "version", program->version ? program->version : "");
        mn_j_say(&b);
    }
    if (!known) mn_say_unknown_word("MIDNIGHT_FORMAT", format, strlen(format));
}

/* The line of a run-time error, in new memory, ending in a newline. */
static char *error_line(MnLoc loc, const char *format, va_list args) {
    char *message = mn_vformat(format, args);
    MnBuilder b = {0};
    if (mn_json_lines) {
        mn_j_begin(&b, "runtime_error");
        mn_j_str(&b, "file", loc.file);
        mn_j_int(&b, "line", loc.line);
        mn_j_str(&b, "message", message);
        mn_j_lit(&b, "}\n");
    } else {
        mn_j_lit(&b, loc.file);
        mn_j_lit(&b, ":");
        mn_sb_int(&b, loc.line);
        mn_j_lit(&b, ": runtime error: ");
        mn_j_lit(&b, message);
        mn_j_lit(&b, "\n");
    }
    mn_sb_bytes(&b, "", 1);
    free(message);
    return b.bytes;
}

_Noreturn void mn_device_fail(bool window, const char *format, va_list args) {
    char *message = mn_vformat(format, args);
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, window ? "window_error" : "gpu_error");
        mn_j_str(&b, "message", message);
        mn_j_say(&b);
    } else {
        mn_say_text("midnight: %s error: %s\n", window ? "window" : "GPU", message);
    }
    mn_leave(70);
}

_Noreturn void mn_panic(MnLoc loc, const char *format, ...) {
    va_list args;
    va_start(args, format);
    char *line = error_line(loc, format, args);
    va_end(args);
#ifdef MN_THREADS
    /* In a piece the error is kept, and reported if no earlier row
     * fails. */
    struct MnLoopThread *thread = mn_loop_thread;
    if (thread) mn_piece_fail(thread, line);
#endif
    mn_say(line, strlen(line));
    mn_leave(1);
}

_Noreturn void mn_exit(int64_t status) {
#ifdef MN_WINDOW
    if (mn_world.in_tick) mn_window_exit_in_tick();
#endif
    mn_drive_finish();
#ifdef MN_GPU
    mn_gpu_device_wait();
#endif
#ifdef MN_WINDOW
    mn_window_finish_rt();
#endif
#if defined(MN_GPU_SYSTEMS) || defined(MN_WINDOW)
    mn_gpu_stats_line();
#endif
    mn_leave((int)(status & 0xff));
}

/* ---- Memory -------------------------------------------------------------- */

_Noreturn void mn_out_of_memory(void) {
    fflush(stdout);
    fputs(mn_json_lines ? "{\"kind\":\"out_of_memory\"}\n" : "midnight: out of memory\n",
          stderr);
    abort();
}

void *mn_malloc(size_t size) {
    void *memory = malloc(size ? size : 1);
    if (!memory) mn_out_of_memory();
    return memory;
}

void *mn_calloc(size_t count, size_t size) {
    void *memory = calloc(count ? count : 1, size ? size : 1);
    if (!memory) mn_out_of_memory();
    return memory;
}

void *mn_realloc(void *memory, size_t size) {
    memory = realloc(memory, size ? size : 1);
    if (!memory) mn_out_of_memory();
    return memory;
}

/* a * b, or an out-of-memory exit if the product does not fit. */
size_t mn_mul(size_t a, size_t b) {
    if (b != 0 && a > SIZE_MAX / b) mn_out_of_memory();
    return a * b;
}

/* The number of live string and list buffers. */
#ifdef MN_DEBUG
static int64_t mn_live_buffers;
#define MN_BUFFER_BORN() ((void)mn_live_buffers++)
#define MN_BUFFER_GONE() ((void)mn_live_buffers--)
#else
#define MN_BUFFER_BORN() ((void)0)
#define MN_BUFFER_GONE() ((void)0)
#endif

/* ---- Entity slots -------------------------------------------------------- */

/* Takes a slot off the free list, or a new one, and returns its handle.
 * The entity is alive and in no table. */
static MnEntity slot_take(void) {
    MnWorld *w = &mn_world;
    uint32_t index = w->free_head;
    if (index != MN_NONE) {
        w->free_head = w->slots[index].row;
    } else {
        if (w->slot_count == w->slot_capacity) {
            if (w->slot_capacity > UINT32_MAX / 2) mn_out_of_memory();
            uint32_t capacity = w->slot_capacity ? w->slot_capacity * 2 : 64;
            w->slots = mn_realloc(w->slots, (size_t)capacity * sizeof(MnSlot));
            w->slot_capacity = capacity;
        }
        index = w->slot_count++;
        w->slots[index].generation = 1;
    }
    MnSlot *slot = &w->slots[index];
    slot->table = MN_NO_TABLE;
    slot->row = 0;
    return (MnEntity){index, slot->generation};
}

/* Ends the life of every handle to this slot and puts it on the free
 * list. */
static void slot_free(uint32_t index) {
    MnWorld *w = &mn_world;
    MnSlot *slot = &w->slots[index];
    if (++slot->generation == 0) slot->generation = 1;
    slot->table = MN_NO_TABLE;
    slot->row = w->free_head;
    w->free_head = index;
}

/* ---- Tables -------------------------------------------------------------- */

/* What `columns` holds for a tag, and for a component while the table has
 * no capacity. Never read or written. */
static _Alignas(16) char mn_no_storage[16];

static uint64_t set_hash(const uint32_t *set, uint32_t count) {
    uint64_t hash = 0xcbf29ce484222325u;
    for (uint32_t i = 0; i < count; i++) {
        hash ^= set[i];
        hash *= 0x100000001b3u;
    }
    hash ^= hash >> 29;
    hash *= 0xbf58476d1ce4e5b9u;
    hash ^= hash >> 32;
    return hash;
}

static void table_map_insert(uint32_t id, uint64_t hash) {
    MnWorld *w = &mn_world;
    uint32_t mask = w->table_map_capacity - 1;
    uint32_t at = (uint32_t)hash & mask;
    while (w->table_map[at] != 0) at = (at + 1) & mask;
    w->table_map[at] = id + 1;
}

/* Creates the table for a component set (ascending ids) and registers
 * it. */
static uint32_t table_create(const uint32_t *set, uint32_t set_count,
                             uint64_t hash) {
    MnWorld *w = &mn_world;
    const MnComponentInfo *info = w->program->components;
    size_t component_count = w->program->component_count;

    /* One block: the table, its columns, then its six id arrays. */
    size_t ints = (size_t)set_count * 4 + component_count * 2;
    char *block = mn_malloc(sizeof(MnTable) +
                            component_count * sizeof(void *) +
                            ints * sizeof(uint32_t));
    MnTable *table = (MnTable *)(void *)block;
    table->columns = (void **)(void *)(block + sizeof(MnTable));
    uint32_t *next = (uint32_t *)(void *)(table->columns + component_count);
    table->set = next;
    next += set_count;
    table->data = next;
    next += set_count;
    table->data_sizes = next;
    next += set_count;
    table->drops = next;
    next += set_count;
    table->add_edges = next;
    next += component_count;
    table->remove_edges = next;

    table->entities = NULL;
    table->count = 0;
    table->capacity = 0;
    table->id = w->table_count;
    table->set_count = set_count;
    table->data_count = 0;
    table->drop_count = 0;
    table->hash = hash;
    table->gpu = NULL;
    for (size_t c = 0; c < component_count; c++) {
        table->columns[c] = NULL;
        table->add_edges[c] = MN_NONE;
        table->remove_edges[c] = table->id;
    }
    for (uint32_t i = 0; i < set_count; i++) {
        uint32_t c = set[i];
        table->set[i] = c;
        table->columns[c] = mn_no_storage;
        table->add_edges[c] = table->id;
        table->remove_edges[c] = MN_NONE;
        if (info[c].size != 0) {
            table->data[table->data_count] = c;
            table->data_sizes[table->data_count] = info[c].size;
            table->data_count++;
            if (info[c].drop) table->drops[table->drop_count++] = c;
        }
    }

    if (w->table_count == w->table_capacity) {
        if (w->table_capacity > UINT32_MAX / 4) mn_out_of_memory();
        uint32_t capacity = w->table_capacity ? w->table_capacity * 2 : 16;
        w->tables = mn_realloc(w->tables, (size_t)capacity * sizeof(MnTable *));
        w->table_capacity = capacity;
    }
    w->tables[w->table_count++] = table;

    if (w->table_count > w->table_map_capacity / 2) {
        free(w->table_map);
        w->table_map_capacity *= 2;
        w->table_map = mn_calloc(w->table_map_capacity, sizeof(uint32_t));
        for (uint32_t i = 0; i < w->table_count; i++) {
            table_map_insert(i, w->tables[i]->hash);
        }
    } else {
        table_map_insert(table->id, hash);
    }
    return table->id;
}

/* The table for a component set (ascending ids), created if new. */
static uint32_t table_for_set(const uint32_t *set, uint32_t set_count) {
    MnWorld *w = &mn_world;
    uint64_t hash = set_hash(set, set_count);
    uint32_t mask = w->table_map_capacity - 1;
    for (uint32_t at = (uint32_t)hash & mask;; at = (at + 1) & mask) {
        uint32_t entry = w->table_map[at];
        if (entry == 0) break;
        const MnTable *table = w->tables[entry - 1];
        if (table->hash != hash || table->set_count != set_count) continue;
        uint32_t i = 0;
        while (i < set_count && table->set[i] == set[i]) i++;
        if (i == set_count) return entry - 1;
    }
    return table_create(set, set_count, hash);
}

/* The table reached from `table` by adding one component. */
static uint32_t table_with_one(MnTable *table, uint32_t component) {
    MnWorld *w = &mn_world;
    uint32_t to = table->add_edges[component];
    if (to != MN_NONE) return to;
    uint32_t *set = w->scratch_set;
    uint32_t count = 0;
    uint32_t i = 0;
    while (i < table->set_count && table->set[i] < component) {
        set[count++] = table->set[i++];
    }
    set[count++] = component;
    while (i < table->set_count) set[count++] = table->set[i++];
    to = table_for_set(set, count);
    table->add_edges[component] = to;
    w->tables[to]->remove_edges[component] = table->id;
    return to;
}

/* The table reached from `table` by adding every listed component. */
static uint32_t table_with(MnTable *table, const uint32_t *components,
                           uint32_t count) {
    if (count == 1) return table_with_one(table, components[0]);
    uint32_t *set = mn_world.scratch_set;
    uint32_t set_count = table->set_count;
    if (set_count != 0) memcpy(set, table->set, set_count * sizeof(uint32_t));
    for (uint32_t i = 0; i < count; i++) {
        uint32_t c = components[i];
        if (table->columns[c]) continue;
        uint32_t at = set_count++;
        while (at > 0 && set[at - 1] > c) {
            set[at] = set[at - 1];
            at--;
        }
        set[at] = c;
    }
    if (set_count == table->set_count) return table->id;
    return table_for_set(set, set_count);
}

/* The table reached from `table` by removing every listed component. */
static uint32_t table_without(MnTable *table, const uint32_t *components,
                              uint32_t count) {
    MnWorld *w = &mn_world;
    if (count == 1) {
        uint32_t to = table->remove_edges[components[0]];
        if (to != MN_NONE) return to;
    }
    uint32_t *set = w->scratch_set;
    uint32_t set_count = 0;
    for (uint32_t i = 0; i < table->set_count; i++) {
        uint32_t c = table->set[i];
        uint32_t j = 0;
        while (j < count && components[j] != c) j++;
        if (j == count) set[set_count++] = c;
    }
    if (set_count == table->set_count) return table->id;
    uint32_t to = table_for_set(set, set_count);
    if (count == 1) {
        table->remove_edges[components[0]] = to;
        w->tables[to]->add_edges[components[0]] = table->id;
    }
    return to;
}

/* The table a bundle leads to from `from`, remembered in the bundle. */
static uint32_t bundle_table(MnTable *from, MnBundle *bundle) {
    if (bundle->cached && bundle->cached_from == from->id) {
        return bundle->cached_to;
    }
    uint32_t to = table_with(from, bundle->components, bundle->count);
    bundle->cached_from = from->id;
    bundle->cached_to = to;
    bundle->cached = true;
    return to;
}

static void table_grow(MnTable *table) {
    if (table->capacity > UINT32_MAX / 2) mn_out_of_memory();
    uint32_t capacity = table->capacity ? table->capacity * 2 : 8;
    table->entities =
        mn_realloc(table->entities, (size_t)capacity * sizeof(MnEntity));
    for (uint32_t i = 0; i < table->data_count; i++) {
        uint32_t c = table->data[i];
        void *old = table->capacity ? table->columns[c] : NULL;
        table->columns[c] =
            mn_realloc(old, mn_mul(capacity, table->data_sizes[i]));
    }
    table->capacity = capacity;
}

/* Call before a row moves from `table` to another table: makes CPU memory
 * have the row's value in every column but those in `skip`, which the
 * move leaves behind. */
static inline void table_moving(MnTable *table, uint32_t row,
                                const uint32_t *skip, uint32_t skip_count) {
#ifdef MN_GPU
    if (table->gpu && mn_gpu_only) {
        mn_gpu_want_row(table, row, skip, skip_count);
        mn_gpu_fetch();
    }
#else
    (void)table;
    (void)row;
    (void)skip;
    (void)skip_count;
#endif
}

/* Call before the value of a row is replaced in place. */
static inline void table_replacing(MnTable *table, uint32_t row,
                                   uint32_t component) {
#ifdef MN_GPU
    if (table->gpu && mn_gpu_active) {
        mn_gpu_row(table, row, component, MN_ROW_WHOLE);
    }
#else
    (void)table;
    (void)row;
    (void)component;
#endif
}

/* Adds a row for `e` and returns its index. The row's values are not
 * initialized. */
static inline uint32_t table_append(MnTable *table, MnEntity e) {
    if (table->count == table->capacity) table_grow(table);
    uint32_t row = table->count++;
    table->entities[row] = e;
    return row;
}

/* Takes a row out by moving the last row into its place. The values of
 * the row are not dropped. */
static void table_remove(MnTable *table, uint32_t row) {
#ifdef MN_GPU
    if (table->gpu) mn_gpu_leave(table, row);
#endif
    uint32_t last = --table->count;
    if (row == last) return;
    for (uint32_t i = 0; i < table->data_count; i++) {
        size_t size = table->data_sizes[i];
        char *column = table->columns[table->data[i]];
        memcpy(column + row * size, column + last * size, size);
    }
    MnEntity moved = table->entities[last];
    table->entities[row] = moved;
    mn_world.slots[moved.index].row = row;
}

/* Drops everything the components of one row own. */
static void table_drop_row(MnTable *table, uint32_t row) {
    const MnComponentInfo *info = mn_world.program->components;
    for (uint32_t i = 0; i < table->drop_count; i++) {
        uint32_t c = table->drops[i];
        info[c].drop((char *)table->columns[c] + (size_t)row * info[c].size);
    }
}

/* ---- Structural changes, applied at once -------------------------------- */

/* Drops the values of a bundle that will not be stored. */
static void bundle_drop(const MnBundle *bundle, void *const *values) {
    const MnComponentInfo *info = mn_world.program->components;
    if (!values) return;
    for (uint32_t i = 0; i < bundle->count; i++) {
        const MnComponentInfo *c = &info[bundle->components[i]];
        if (c->size != 0 && c->drop && values[i]) c->drop(values[i]);
    }
}

/* Puts an entity that is in no table into the bundle's table. */
static void spawn_now(MnEntity e, MnBundle *bundle, void *const *values) {
    MnWorld *w = &mn_world;
    const MnComponentInfo *info = w->program->components;
    uint32_t id = bundle_table(w->tables[0], bundle);
    MnTable *table = w->tables[id];
    uint32_t row = table_append(table, e);
    MnSlot *slot = &w->slots[e.index];
    slot->table = id;
    slot->row = row;
    for (uint32_t i = 0; i < bundle->count; i++) {
        uint32_t c = bundle->components[i];
        size_t size = info[c].size;
        if (size == 0) continue;
        char *to = (char *)table->columns[c] + row * size;
        const void *from = values ? values[i] : NULL;
        if (from) {
            memcpy(to, from, size);
        } else {
            memset(to, 0, size);
        }
    }
    w->live_entities++;
}

static void add_now(MnEntity e, MnBundle *bundle, void *const *values) {
    MnWorld *w = &mn_world;
    const MnComponentInfo *info = w->program->components;
    if (!mn_alive(e) || w->slots[e.index].table == MN_NO_TABLE) {
        bundle_drop(bundle, values);
        return;
    }
    MnSlot *slot = &w->slots[e.index];
    MnTable *from = w->tables[slot->table];
    uint32_t from_row = slot->row;
    uint32_t id = bundle_table(from, bundle);
    MnTable *to = w->tables[id];
    uint32_t to_row = from_row;
    if (to != from) {
        table_moving(from, from_row, NULL, 0);
        to_row = table_append(to, e);
        for (uint32_t i = 0; i < from->data_count; i++) {
            uint32_t c = from->data[i];
            size_t size = from->data_sizes[i];
            memcpy((char *)to->columns[c] + to_row * size,
                   (char *)from->columns[c] + from_row * size, size);
        }
    }
    for (uint32_t i = 0; i < bundle->count; i++) {
        uint32_t c = bundle->components[i];
        size_t size = info[c].size;
        if (size == 0) continue;
        if (to == from) table_replacing(to, to_row, c);
        char *value = (char *)to->columns[c] + to_row * size;
        if (from->columns[c] && info[c].drop) info[c].drop(value);
        const void *given = values ? values[i] : NULL;
        if (given) {
            memcpy(value, given, size);
        } else {
            memset(value, 0, size);
        }
    }
    if (to != from) {
        table_remove(from, from_row);
        slot->table = id;
        slot->row = to_row;
    }
}

static void remove_now(MnEntity e, const uint32_t *components,
                       uint32_t count) {
    MnWorld *w = &mn_world;
    const MnComponentInfo *info = w->program->components;
    if (!mn_alive(e) || w->slots[e.index].table == MN_NO_TABLE) return;
    MnSlot *slot = &w->slots[e.index];
    MnTable *from = w->tables[slot->table];
    uint32_t from_row = slot->row;
    uint32_t id = table_without(from, components, count);
    if (id == from->id) return;
    MnTable *to = w->tables[id];
    table_moving(from, from_row, components, count);
    uint32_t to_row = table_append(to, e);
    for (uint32_t i = 0; i < to->data_count; i++) {
        uint32_t c = to->data[i];
        size_t size = to->data_sizes[i];
        memcpy((char *)to->columns[c] + to_row * size,
               (char *)from->columns[c] + from_row * size, size);
    }
    for (uint32_t i = 0; i < from->drop_count; i++) {
        uint32_t c = from->drops[i];
        if (to->columns[c]) continue;
        info[c].drop((char *)from->columns[c] +
                     (size_t)from_row * info[c].size);
    }
    table_remove(from, from_row);
    slot->table = id;
    slot->row = to_row;
}

static void despawn_now(MnEntity e) {
    MnWorld *w = &mn_world;
    if (!mn_alive(e)) return;
    MnSlot *slot = &w->slots[e.index];
    if (slot->table != MN_NO_TABLE) {
        MnTable *table = w->tables[slot->table];
        if (table->drop_count != 0) table_drop_row(table, slot->row);
        table_remove(table, slot->row);
        w->live_entities--;
    }
    slot_free(e.index);
}

/* ---- Structural changes, queued ----------------------------------------- */

enum { MN_CMD_SPAWN, MN_CMD_ADD, MN_CMD_REMOVE, MN_CMD_DESPAWN };

/* The start of every queued record. A spawn or add record continues with
 * the bundle's address and then each of its values with storage, in bundle
 * order; a remove record continues with `count` component ids. Every part
 * starts at an 8-byte boundary. */
typedef struct MnCommand {
    uint32_t kind;
    uint32_t count;
    MnEntity entity;
} MnCommand;

/* A queue larger than this is released once it has been applied. */
#define MN_COMMANDS_KEPT ((size_t)1 << 20)

static size_t round8(size_t size) { return (size + 7) & ~(size_t)7; }

/* Makes the world's queue `need` bytes longer and returns where they
 * start. */
unsigned char *mn_commands_extend(size_t need) {
    MnWorld *w = &mn_world;
    if (w->command_capacity - w->command_len < need) {
        size_t capacity = w->command_capacity ? w->command_capacity : 1024;
        while (capacity - w->command_len < need) {
            if (capacity > SIZE_MAX / 2) mn_out_of_memory();
            capacity *= 2;
        }
        w->commands = mn_realloc(w->commands, capacity);
        w->command_capacity = capacity;
    }
    unsigned char *at = w->commands + w->command_len;
    w->command_len += need;
    return at;
}

/* Appends a record with `payload` bytes after its start and returns the
 * address of the payload. In a piece the record is kept with the piece. */
static unsigned char *command_push(uint32_t kind, uint32_t count, MnEntity e,
                                   size_t payload) {
    size_t need = sizeof(MnCommand) + payload;
    unsigned char *at;
#ifdef MN_THREADS
    if (mn_loop_thread) {
        at = mn_piece_bytes(mn_loop_thread, 0, need);
    } else
#endif
    {
        at = mn_commands_extend(need);
        mn_world.deferred_count++;
    }
    MnCommand command = {kind, count, e};
    memcpy(at, &command, sizeof command);
    return at + sizeof command;
}

/* Queues a spawn or an add, copying the values in. */
static void command_push_bundle(uint32_t kind, MnEntity e, MnBundle *bundle,
                                void *const *values) {
    const MnComponentInfo *info = mn_world.program->components;
    size_t payload = round8(sizeof bundle);
    for (uint32_t i = 0; i < bundle->count; i++) {
        payload += round8(info[bundle->components[i]].size);
    }
    unsigned char *at = command_push(kind, bundle->count, e, payload);
    memcpy(at, &bundle, sizeof bundle);
    at += round8(sizeof bundle);
    for (uint32_t i = 0; i < bundle->count; i++) {
        size_t size = info[bundle->components[i]].size;
        if (size == 0) continue;
        const void *from = values ? values[i] : NULL;
        if (from) {
            memcpy(at, from, size);
        } else {
            memset(at, 0, size);
        }
        at += round8(size);
    }
}

#ifdef MN_GPU
/* Brings back, in one round trip, the rows that the queued `add`s and
 * `remove`s will move to another table and that only a GPU copy has. A row
 * brought back stays known as it moves, so applying the queue needs no
 * round trip of its own. */
static void commands_want_rows(void) {
    MnWorld *w = &mn_world;
    const MnComponentInfo *info = w->program->components;
    unsigned char *at = w->commands;
    unsigned char *end = at + w->command_len;
    while (at < end) {
        MnCommand command;
        memcpy(&command, at, sizeof command);
        at += sizeof command;
        MnEntity e = command.entity;
        MnTable *table = NULL;
        uint32_t row = 0;
        if (mn_alive(e) && w->slots[e.index].table != MN_NO_TABLE) {
            table = w->tables[w->slots[e.index].table];
            row = w->slots[e.index].row;
        }
        bool moves = false;
        switch (command.kind) {
        case MN_CMD_SPAWN:
        case MN_CMD_ADD: {
            MnBundle *bundle;
            memcpy(&bundle, at, sizeof bundle);
            at += round8(sizeof bundle);
            for (uint32_t i = 0; i < bundle->count; i++) {
                uint32_t c = bundle->components[i];
                at += round8(info[c].size);
                if (table && !table->columns[c]) moves = true;
            }
            if (command.kind == MN_CMD_ADD && moves) {
                mn_gpu_want_row(table, row, NULL, 0);
            }
            break;
        }
        case MN_CMD_REMOVE: {
            const uint32_t *components = (const uint32_t *)(void *)at;
            for (uint32_t i = 0; i < command.count; i++) {
                if (table && table->columns[components[i]]) moves = true;
            }
            if (moves) mn_gpu_want_row(table, row, components, command.count);
            at += round8((size_t)command.count * sizeof(uint32_t));
            break;
        }
        default:
            break;
        }
    }
    mn_gpu_fetch();
}
#endif

/* Goes through the queue in order and empties it. With `apply`, each
 * change is made; without, the queued values are only dropped. */
static void commands_run(bool apply) {
    MnWorld *w = &mn_world;
    const MnComponentInfo *info = w->program->components;
#ifdef MN_GPU
    if (apply && mn_gpu_only) commands_want_rows();
#endif
    unsigned char *at = w->commands;
    unsigned char *end = at + w->command_len;
    while (at < end) {
        MnCommand command;
        memcpy(&command, at, sizeof command);
        at += sizeof command;
        MnEntity e = command.entity;
        switch (command.kind) {
        case MN_CMD_SPAWN:
        case MN_CMD_ADD: {
            MnBundle *bundle;
            memcpy(&bundle, at, sizeof bundle);
            at += round8(sizeof bundle);
            void **values = w->scratch_values;
            for (uint32_t i = 0; i < bundle->count; i++) {
                size_t size = info[bundle->components[i]].size;
                values[i] = size ? at : NULL;
                at += round8(size);
            }
            if (!apply) {
                bundle_drop(bundle, values);
            } else if (command.kind == MN_CMD_ADD) {
                add_now(e, bundle, values);
            } else if (mn_alive(e) &&
                       w->slots[e.index].table == MN_NO_TABLE) {
                spawn_now(e, bundle, values);
            } else {
                bundle_drop(bundle, values);
            }
            break;
        }
        case MN_CMD_REMOVE:
            if (apply) {
                remove_now(e, (const uint32_t *)(void *)at, command.count);
            }
            at += round8((size_t)command.count * sizeof(uint32_t));
            break;
        default:
            if (apply) despawn_now(e);
            break;
        }
    }
    w->command_len = 0;
    w->deferred_count = 0;
    if (w->command_capacity > MN_COMMANDS_KEPT) {
        free(w->commands);
        w->commands = NULL;
        w->command_capacity = 0;
    }
}

void mn_flush(void) { commands_run(true); }

MnEntity mn_spawn(MnBundle *bundle, void *const *values) {
    MnEntity e = slot_take();
    if (mn_world.defer_depth != 0) {
        command_push_bundle(MN_CMD_SPAWN, e, bundle, values);
    } else {
        spawn_now(e, bundle, values);
    }
    return e;
}

void mn_add(MnEntity e, MnBundle *bundle, void *const *values) {
    if (mn_world.defer_depth == 0) {
        add_now(e, bundle, values);
    } else if (mn_alive(e)) {
        command_push_bundle(MN_CMD_ADD, e, bundle, values);
    } else {
        bundle_drop(bundle, values);
    }
}

void mn_remove(MnEntity e, const uint32_t *components, uint32_t count) {
    if (mn_world.defer_depth == 0) {
        remove_now(e, components, count);
    } else if (mn_alive(e) && count != 0) {
        size_t bytes = (size_t)count * sizeof(uint32_t);
        unsigned char *at =
            command_push(MN_CMD_REMOVE, count, e, round8(bytes));
        memcpy(at, components, bytes);
    }
}

void mn_despawn(MnEntity e) {
    if (mn_world.defer_depth == 0) {
        despawn_now(e);
    } else if (mn_alive(e)) {
        command_push(MN_CMD_DESPAWN, 0, e, 0);
    }
}

/* ---- Queries ------------------------------------------------------------- */

void mn_query_refresh(MnQuery *query) {
    MnWorld *w = &mn_world;
    for (uint32_t t = query->tables_seen; t < w->table_count; t++) {
        MnTable *table = w->tables[t];
        bool matches = true;
        for (uint32_t i = 0; matches && i < query->with_count; i++) {
            matches = table->columns[query->with[i]] != NULL;
        }
        for (uint32_t i = 0; matches && i < query->without_count; i++) {
            matches = table->columns[query->without[i]] == NULL;
        }
        if (!matches) continue;
        if (query->table_count == query->table_capacity) {
            if (query->table_capacity > UINT32_MAX / 2) mn_out_of_memory();
            uint32_t capacity =
                query->table_capacity ? query->table_capacity * 2 : 4;
            query->tables = mn_realloc(query->tables,
                                       (size_t)capacity * sizeof(MnTable *));
            query->table_capacity = capacity;
        }
        query->tables[query->table_count++] = table;
    }
    query->tables_seen = w->table_count;
}

int64_t mn_query_count(MnQuery *query) {
    mn_query_update(query);
    int64_t count = 0;
    for (uint32_t i = 0; i < query->table_count; i++) {
        count += query->tables[i]->count;
    }
    return count;
}

int64_t mn_entity_count(void) { return mn_world.live_entities; }

/* ---- Events -------------------------------------------------------------- */

/* The events of one type that have not been discarded: those numbered
 * [base, end), stored from the start of `data`. */
typedef struct MnEventBuf {
    char *data;
    uint64_t base;
    uint64_t end;
    /* `end` as it was when the previous tick finished. */
    uint64_t mark;
    uint64_t capacity; /* in events */
} MnEventBuf;

/* Makes room for `more` events of one type after the newest and returns
 * where the first goes. The caller fills them in. */
void *mn_events_extend(uint32_t event, uint64_t more) {
    MnEventBuf *buf = &mn_world.events[event];
    size_t size = mn_world.program->events[event].size;
    uint64_t count = buf->end - buf->base;
    if (buf->capacity - count < more) {
        uint64_t capacity = buf->capacity ? buf->capacity : 16;
        while (capacity - count < more) {
            if (capacity > SIZE_MAX / 2) mn_out_of_memory();
            capacity *= 2;
        }
        buf->data = mn_realloc(buf->data, mn_mul((size_t)capacity, size));
        buf->capacity = capacity;
    }
    buf->end += more;
    return buf->data + count * size;
}

void *mn_emit(uint32_t event) {
    size_t size = mn_world.program->events[event].size;
    void *slot;
#ifdef MN_THREADS
    /* In a piece the event is kept with the piece. */
    if (mn_loop_thread) {
        slot = mn_piece_bytes(mn_loop_thread, 1 + event, size);
    } else
#endif
    {
        slot = mn_events_extend(event, 1);
    }
    memset(slot, 0, size);
    return slot;
}

uint64_t mn_event_end(uint32_t event) { return mn_world.events[event].end; }

void *mn_event_at(uint32_t event, uint64_t seq) {
    const MnEventBuf *buf = &mn_world.events[event];
    if (seq < buf->base || seq >= buf->end) return NULL;
    return buf->data + (seq - buf->base) * mn_world.program->events[event].size;
}

/* Drops and removes the events of one type numbered below `until`. */
static void events_discard(uint32_t event, uint64_t until) {
    MnEventBuf *buf = &mn_world.events[event];
    const MnEventInfo *info = &mn_world.program->events[event];
    size_t size = info->size;
    size_t gone = (size_t)(until - buf->base);
    if (gone == 0) return;
    if (info->drop) {
        for (size_t i = 0; i < gone; i++) info->drop(buf->data + i * size);
    }
    size_t kept = (size_t)(buf->end - until);
    if (kept != 0) memmove(buf->data, buf->data + gone * size, kept * size);
    buf->base = until;
}

/* ---- Systems and ticks --------------------------------------------------- */

static void sim_tick(bool poll_and_pace) {
    MnWorld *w = &mn_world;
    const MnProgram *program = w->program;
#ifdef MN_WINDOW
    mn_window_input_clear();
#else
    (void)poll_and_pace;
#endif
    mn_drive_tick_begin();
#ifdef MN_WINDOW
    mn_window_tick_begin(poll_and_pace);
#endif
#if defined(MN_GPU_SYSTEMS) || defined(MN_WINDOW)
    mn_gpu_stats_line();
#endif
#ifdef MN_WINDOW
    mn_window_clear_dirty();
#endif
    w->in_tick = true;
    for (uint32_t i = 0; i < program->system_count; i++) program->systems[i]();
    w->in_tick = false;
#ifdef MN_GPU_SYSTEMS
    mn_gpu_tick_end();
#endif
    mn_time.tick++;
    mn_time.elapsed += mn_time.dt;
    for (uint32_t i = 0; i < program->event_count; i++) {
        events_discard(i, w->events[i].mark);
        w->events[i].mark = w->events[i].end;
    }
#ifdef MN_WINDOW
    mn_window_tick_end();
#endif
    mn_drive_tick_end();
}

#ifdef MN_WINDOW_SHOW
static void sim_tick_decoupled(void) { sim_tick(false); }
#endif

void mn_tick(MnLoc loc) {
    if (mn_world.in_tick) {
        mn_panic(loc, "World.tick called while a tick is in progress");
    }
    if (mn_world.defer_depth != 0) {
        mn_panic(loc, "World.tick called inside an `every`");
    }
    sim_tick(true);
#ifdef MN_WINDOW
    mn_window_manual_present();
#endif
}

void mn_run(MnLoc loc) {
    if (mn_world.in_tick) {
        mn_panic(loc, "World.run called while a tick is in progress");
    }
    if (mn_world.defer_depth != 0) {
        mn_panic(loc, "World.run called inside an `every`");
    }
    mn_world.stop_requested = false;
#ifdef MN_WINDOW_SHOW
    if (mn_window_run_shown(sim_tick_decoupled)) return;
#endif
    do {
        sim_tick(true);
    } while (!mn_world.stop_requested);
}

void mn_stop(void) { mn_world.stop_requested = true; }

/* ---- Text forms ---------------------------------------------------------- */

/* Each writes at `out` and returns the number of bytes written. */

static int format_int(int64_t value, char *out) {
    char digits[20];
    int count = 0;
    uint64_t rest = value < 0 ? 0 - (uint64_t)value : (uint64_t)value;
    do {
        digits[count++] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest != 0);
    int len = 0;
    if (value < 0) out[len++] = '-';
    while (count > 0) out[len++] = digits[--count];
    return len;
}

/* Writes `value` with `precision` significant digits in exponent form and
 * reports whether that text reads back as the same number: as the same
 * 32-bit float when `single`, read as a 32-bit number and as a 64-bit
 * number rounded to 32 bits. */
static bool float_reads_back(double value, bool single, int precision,
                             char *text, size_t size) {
    snprintf(text, size, "%.*e", precision - 1, value);
    if (single) {
        return strtof(text, NULL) == (float)value &&
               (float)strtod(text, NULL) == (float)value;
    }
    return strtod(text, NULL) == value;
}

/* The text of a `Float`; with `single`, of a 32-bit float, with the
 * fewest digits that read back as that float. */
int mn_format_number(double value, bool single, char *out) {
    if (value != value) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    if (value - value != 0.0) {
        if (value < 0) {
            memcpy(out, "-Infinity", 9);
            return 9;
        }
        memcpy(out, "Infinity", 8);
        return 8;
    }

    /* The fewest significant digits that read back. When 15 digits do not,
     * no smaller number does; 9 always do for a 32-bit float. */
    char text[32];
    int most = single ? 9 : 17;
    int precision =
        single || float_reads_back(value, false, 15, text, sizeof text) ? 1 : 16;
    while (precision < most &&
           !float_reads_back(value, single, precision, text, sizeof text)) {
        precision++;
    }
    if (precision == most) snprintf(text, sizeof text, "%.*e", most - 1, value);

    /* `text` is [-]d[.ddd]e[+-]xx: split it into digits and exponent. */
    const char *in = text;
    int len = 0;
    if (*in == '-') {
        out[len++] = '-';
        in++;
    }
    char digits[20];
    int count = 0;
    for (; *in != 'e' && *in != '\0'; in++) {
        if (*in >= '0' && *in <= '9' && count < 17) digits[count++] = *in;
    }
    int exponent = *in == 'e' ? atoi(in + 1) : 0;

    if (exponent >= -5 && exponent < 16) {
        if (exponent >= 0) {
            for (int i = 0; i <= exponent; i++) {
                out[len++] = i < count ? digits[i] : '0';
            }
            out[len++] = '.';
            if (count <= exponent + 1) out[len++] = '0';
            for (int i = exponent + 1; i < count; i++) out[len++] = digits[i];
        } else {
            out[len++] = '0';
            out[len++] = '.';
            for (int i = -1; i > exponent; i--) out[len++] = '0';
            for (int i = 0; i < count; i++) out[len++] = digits[i];
        }
        return len;
    }

    out[len++] = digits[0];
    if (count > 1) {
        out[len++] = '.';
        for (int i = 1; i < count; i++) out[len++] = digits[i];
    }
    out[len++] = 'e';
    out[len++] = exponent < 0 ? '-' : '+';
    if (exponent < 0) exponent = -exponent;
    if (exponent < 10) out[len++] = '0';
    return len + format_int(exponent, out + len);
}

static int format_float(double value, char *out) {
    return mn_format_number(value, false, out);
}

static int format_entity(MnEntity e, char *out) {
    if (e.index == 0 && e.generation == 0) {
        memcpy(out, "Entity(none)", 12);
        return 12;
    }
    memcpy(out, "Entity(", 7);
    int len = 7;
    len += format_int(e.index, out + len);
    out[len++] = 'v';
    len += format_int(e.generation, out + len);
    out[len++] = ')';
    return len;
}

/* ---- Failures reported from the header's inline functions --------------- */

_Noreturn void mn_get_failed(MnEntity e, uint32_t component, MnLoc loc) {
    char entity[MN_ENTITY_TEXT];
    int len = format_entity(e, entity);
    if (mn_alive(e)) {
        mn_panic(loc, "%.*s has no %s", len, entity,
                 mn_world.program->components[component].name);
    }
    mn_panic(loc, "%.*s is not alive", len, entity);
}

_Noreturn void mn_index_failed(int64_t index, int64_t len, MnLoc loc) {
    mn_panic(loc, "index %lld out of range for a list of length %lld",
             (long long)index, (long long)len);
}

_Noreturn void mn_sheet_index_failed(int64_t index, const char *name,
                                     uint32_t frames, MnLoc loc) {
    mn_panic(loc, "index %lld out of range for %s, which has %u frame%s",
             (long long)index, name, (unsigned)frames,
             frames == 1 ? "" : "s");
}

_Noreturn void mn_div_failed(const char *what, MnLoc loc) {
    mn_panic(loc, "%s by zero", what);
}

_Noreturn void mn_range_failed(int64_t value, const char *type, MnLoc loc) {
    mn_panic(loc, "%lld does not fit in %s", (long long)value, type);
}

/* ---- Strings ------------------------------------------------------------- */

/* A new buffer for `len` bytes (above zero), which the caller fills in.
 * A NUL follows the bytes. */
static MnString str_alloc(int64_t len) {
    if ((uint64_t)len > SIZE_MAX - sizeof(MnStr) - 1) mn_out_of_memory();
    MnStr *s = mn_malloc(sizeof(MnStr) + (size_t)len + 1);
    s->refs = 1;
    s->len = len;
    s->bytes[len] = '\0';
    MN_BUFFER_BORN();
    return s;
}

void mn_str_free(MnString s) {
    if (!s || s->refs < 0) return;
    free(s);
    MN_BUFFER_GONE();
}

MnString mn_str_new(const char *bytes, int64_t len) {
    if (len <= 0) return NULL;
    MnString s = str_alloc(len);
    memcpy(s->bytes, bytes, (size_t)len);
    return s;
}

MnString mn_str_concat(MnString a, MnString b) {
    if (!a) {
        mn_str_retain(b);
        return b;
    }
    if (!b) {
        mn_str_retain(a);
        return a;
    }
    if (a->len > INT64_MAX - b->len) mn_out_of_memory();
    MnString s = str_alloc(a->len + b->len);
    memcpy(s->bytes, a->bytes, (size_t)a->len);
    memcpy(s->bytes + a->len, b->bytes, (size_t)b->len);
    return s;
}

MnString mn_str_repeat(MnString s, int64_t n) {
    if (!s || n <= 0) return NULL;
    if (n == 1) {
        mn_str_retain(s);
        return s;
    }
    if (s->len > INT64_MAX / n) mn_out_of_memory();
    MnString result = str_alloc(s->len * n);
    for (int64_t i = 0; i < n; i++) {
        memcpy(result->bytes + i * s->len, s->bytes, (size_t)s->len);
    }
    return result;
}

bool mn_str_eq(MnString a, MnString b) {
    if (a == b) return true;
    int64_t len = mn_str_bytesize(a);
    if (len != mn_str_bytesize(b)) return false;
    return len == 0 || memcmp(a->bytes, b->bytes, (size_t)len) == 0;
}

int mn_str_cmp(MnString a, MnString b) {
    int64_t a_len = mn_str_bytesize(a);
    int64_t b_len = mn_str_bytesize(b);
    int64_t shared = a_len < b_len ? a_len : b_len;
    if (shared != 0) {
        int order = memcmp(a->bytes, b->bytes, (size_t)shared);
        if (order != 0) return order < 0 ? -1 : 1;
    }
    return (a_len > b_len) - (a_len < b_len);
}

int64_t mn_str_length(MnString s) {
    if (!s) return 0;
    int64_t count = 0;
    for (int64_t i = 0; i < s->len; i++) {
        count += ((unsigned char)s->bytes[i] & 0xc0) != 0x80;
    }
    return count;
}

/* Copies `s` with the ASCII letters in [first, first + 26) moved by
 * `shift`. Returns `s` itself when it has none. */
static MnString str_shift_case(MnString s, char first, int shift) {
    if (!s) return NULL;
    int64_t i = 0;
    while (i < s->len && !(s->bytes[i] >= first && s->bytes[i] < first + 26)) {
        i++;
    }
    if (i == s->len) {
        mn_str_retain(s);
        return s;
    }
    MnString result = str_alloc(s->len);
    for (i = 0; i < s->len; i++) {
        char byte = s->bytes[i];
        if (byte >= first && byte < first + 26) byte = (char)(byte + shift);
        result->bytes[i] = byte;
    }
    return result;
}

MnString mn_str_upcase(MnString s) { return str_shift_case(s, 'a', 'A' - 'a'); }

MnString mn_str_downcase(MnString s) {
    return str_shift_case(s, 'A', 'a' - 'A');
}

bool mn_str_include(MnString s, MnString part) {
    if (!part) return true;
    if (!s || part->len > s->len) return false;
    size_t len = (size_t)part->len;
    const char *at = s->bytes;
    const char *last = s->bytes + (s->len - part->len);
    while (at <= last) {
        at = memchr(at, part->bytes[0], (size_t)(last - at) + 1);
        if (!at) return false;
        if (memcmp(at, part->bytes, len) == 0) return true;
        at++;
    }
    return false;
}

bool mn_str_start_with(MnString s, MnString prefix) {
    if (!prefix) return true;
    if (!s || prefix->len > s->len) return false;
    return memcmp(s->bytes, prefix->bytes, (size_t)prefix->len) == 0;
}

bool mn_str_end_with(MnString s, MnString suffix) {
    if (!suffix) return true;
    if (!s || suffix->len > s->len) return false;
    return memcmp(s->bytes + (s->len - suffix->len), suffix->bytes,
                  (size_t)suffix->len) == 0;
}

/* `s` with spaces after it (`after`) or before it, up to `width` code
 * points. */
static MnString str_pad(MnString s, int64_t width, bool after) {
    int64_t length = mn_str_length(s);
    if (width <= length) {
        mn_str_retain(s);
        return s;
    }
    int64_t pad = width - length;
    int64_t len = mn_str_bytesize(s);
    if (pad > INT64_MAX - len) mn_out_of_memory();
    MnString result = str_alloc(len + pad);
    char *text = result->bytes + (after ? 0 : pad);
    char *spaces = result->bytes + (after ? len : 0);
    if (len != 0) memcpy(text, s->bytes, (size_t)len);
    memset(spaces, ' ', (size_t)pad);
    return result;
}

MnString mn_str_ljust(MnString s, int64_t width) {
    return str_pad(s, width, true);
}

MnString mn_str_rjust(MnString s, int64_t width) {
    return str_pad(s, width, false);
}

/* `s` with `pad` after it (`after`) or before it, repeated and cut after a
 * whole code point, up to `width` code points. */
static MnString str_pad_with(MnString s, int64_t width, MnString pad, bool after,
                             MnLoc loc) {
    int64_t pad_len = mn_str_bytesize(pad);
    if (pad_len == 0) {
        mn_panic(loc, "`%s` needs a padding string that is not empty",
                 after ? "ljust" : "rjust");
    }
    int64_t length = mn_str_length(s);
    if (width <= length) {
        mn_str_retain(s);
        return s;
    }
    int64_t count = width - length;
    int64_t pad_count = mn_str_length(pad);
    int64_t whole = count / pad_count;
    int64_t rest = count % pad_count;
    /* The bytes of the first `rest` code points of `pad`. */
    int64_t rest_len = 0;
    for (int64_t seen = 0; seen < rest; seen++) {
        rest_len++;
        while (rest_len < pad_len && ((unsigned char)pad->bytes[rest_len] & 0xc0) == 0x80) {
            rest_len++;
        }
    }
    int64_t len = mn_str_bytesize(s);
    if (whole > (INT64_MAX - rest_len - len) / pad_len) mn_out_of_memory();
    int64_t fill = whole * pad_len + rest_len;
    MnString result = str_alloc(len + fill);
    char *text = result->bytes + (after ? 0 : fill);
    char *padding = result->bytes + (after ? len : 0);
    if (len != 0) memcpy(text, s->bytes, (size_t)len);
    for (int64_t i = 0; i < whole; i++) {
        memcpy(padding + i * pad_len, pad->bytes, (size_t)pad_len);
    }
    if (rest_len != 0) memcpy(padding + whole * pad_len, pad->bytes, (size_t)rest_len);
    return result;
}

MnString mn_str_ljust_pad(MnString s, int64_t width, MnString pad, MnLoc loc) {
    return str_pad_with(s, width, pad, true, loc);
}

MnString mn_str_rjust_pad(MnString s, int64_t width, MnString pad, MnLoc loc) {
    return str_pad_with(s, width, pad, false, loc);
}

static bool is_space(char c) {
    return c == ' ' || (c >= '\t' && c <= '\r');
}

static bool is_digit(char c) { return c >= '0' && c <= '9'; }

int64_t mn_str_to_i(MnString s) {
    if (!s) return 0;
    /* The NUL after the bytes ends every scan. */
    const char *at = s->bytes;
    while (is_space(*at)) at++;
    bool negative = *at == '-';
    if (*at == '-' || *at == '+') at++;
    uint64_t value = 0;
    while (is_digit(*at)) {
        value = value * 10 + (uint64_t)(*at - '0');
        at++;
        if (*at == '_' && is_digit(at[1])) at++;
    }
    return (int64_t)(negative ? 0 - value : value);
}

double mn_str_to_f(MnString s) {
    if (!s) return 0.0;
    const char *at = s->bytes;
    while (is_space(*at)) at++;
    const char *start = at;
    bool negative = *at == '-';
    if (*at == '-' || *at == '+') at++;
    if (!is_digit(*at) && !(*at == '.' && is_digit(at[1]))) return 0.0;
    if (*at == '0' && (at[1] == 'x' || at[1] == 'X')) {
        return negative ? -0.0 : 0.0;
    }
    return strtod(start, NULL);
}

MnString mn_int_to_s(int64_t value) {
    char text[MN_INT_TEXT];
    return mn_str_new(text, format_int(value, text));
}

MnString mn_float_to_s(double value) {
    char text[MN_FLOAT_TEXT];
    return mn_str_new(text, format_float(value, text));
}

MN_STR_LIT(mn_text_true, 4, "true");
MN_STR_LIT(mn_text_false, 5, "false");

MnString mn_bool_to_s(bool value) {
    return value ? (MnString)(void *)&mn_text_true
                 : (MnString)(void *)&mn_text_false;
}

MnString mn_entity_to_s(MnEntity e) {
    char text[MN_ENTITY_TEXT];
    return mn_str_new(text, format_entity(e, text));
}

/* ---- String builder ------------------------------------------------------ */

/* Makes room for `extra` more bytes and returns where they go. */
static char *sb_reserve(MnBuilder *sb, int64_t extra) {
    if (sb->capacity - sb->len < extra) {
        int64_t capacity = sb->capacity ? sb->capacity : 64;
        while (capacity - sb->len < extra) {
            if (capacity > INT64_MAX / 2) mn_out_of_memory();
            capacity *= 2;
        }
        sb->bytes = mn_realloc(sb->bytes, (size_t)capacity);
        sb->capacity = capacity;
    }
    return sb->bytes + sb->len;
}

void mn_sb_bytes(MnBuilder *sb, const char *bytes, int64_t len) {
    if (len <= 0) return;
    memcpy(sb_reserve(sb, len), bytes, (size_t)len);
    sb->len += len;
}

void mn_sb_str(MnBuilder *sb, MnString s) {
    if (s) mn_sb_bytes(sb, s->bytes, s->len);
}

void mn_sb_quoted(MnBuilder *sb, MnString s) {
    mn_sb_quoted_bytes(sb, s ? s->bytes : NULL, mn_str_bytesize(s));
}

/* `len` bytes at `bytes` as mn_sb_quoted writes a string. */
void mn_sb_quoted_bytes(MnBuilder *sb, const char *bytes, int64_t len) {
    static const char hex[] = "0123456789ABCDEF";
    mn_sb_bytes(sb, "\"", 1);
    int64_t plain = 0; /* start of the bytes not yet appended */
    for (int64_t i = 0; i < len; i++) {
        unsigned char byte = (unsigned char)bytes[i];
        char escape[4] = {'\\', 0, 0, 0};
        int escape_len = 2;
        switch (byte) {
        case '\n': escape[1] = 'n'; break;
        case '\t': escape[1] = 't'; break;
        case '\r': escape[1] = 'r'; break;
        case '\0': escape[1] = '0'; break;
        case 0x1b: escape[1] = 'e'; break;
        case '\\': escape[1] = '\\'; break;
        case '"': escape[1] = '"'; break;
        case '#':
            if (i + 1 >= len || bytes[i + 1] != '{') continue;
            escape[1] = '#';
            break;
        default:
            if (byte >= 0x20) continue;
            escape[1] = 'x';
            escape[2] = hex[byte >> 4];
            escape[3] = hex[byte & 15];
            escape_len = 4;
            break;
        }
        mn_sb_bytes(sb, bytes + plain, i - plain);
        mn_sb_bytes(sb, escape, escape_len);
        plain = i + 1;
    }
    if (len != 0) mn_sb_bytes(sb, bytes + plain, len - plain);
    mn_sb_bytes(sb, "\"", 1);
}

void mn_sb_int(MnBuilder *sb, int64_t value) {
    sb->len += format_int(value, sb_reserve(sb, MN_INT_TEXT));
}

void mn_sb_float(MnBuilder *sb, double value) {
    sb->len += format_float(value, sb_reserve(sb, MN_FLOAT_TEXT));
}

void mn_sb_bool(MnBuilder *sb, bool value) {
    if (value) {
        mn_sb_bytes(sb, "true", 4);
    } else {
        mn_sb_bytes(sb, "false", 5);
    }
}

void mn_sb_entity(MnBuilder *sb, MnEntity e) {
    sb->len += format_entity(e, sb_reserve(sb, MN_ENTITY_TEXT));
}

void mn_sb_image(MnBuilder *sb, MnImage img) {
    static const char *const suffixes[8] = {
        "",
        ".flip_x",
        ".flip_y",
        ".flip_x.flip_y",
        ".flip_x.turn_ccw",
        ".turn_cw",
        ".turn_ccw",
        ".flip_x.turn_cw",
    };
    uint32_t id = img.head & MN_IMAGE_ID_MASK;
    if (id == 0 || id > mn_image_count) {
        mn_sb_bytes(sb, "Image()", 7);
        return;
    }
    const MnImageDecl *d = &mn_images[id - 1];
    mn_sb_bytes(sb, d->name, (int64_t)strlen(d->name));
    if (d->sheet) {
        mn_sb_bytes(sb, "[", 1);
        mn_sb_int(sb, (int64_t)img.frame);
        mn_sb_bytes(sb, "]", 1);
    }
    const char *suffix = suffixes[(img.head >> 16) & 7u];
    mn_sb_bytes(sb, suffix, (int64_t)strlen(suffix));
}

MnString mn_to_s_image(MnImage img) {
    MnBuilder sb = {0};
    mn_sb_image(&sb, img);
    return mn_sb_finish(&sb);
}

static void sb_reset(MnBuilder *sb) {
    free(sb->bytes);
    sb->bytes = NULL;
    sb->len = 0;
    sb->capacity = 0;
}

MnString mn_sb_finish(MnBuilder *sb) {
    MnString s = mn_str_new(sb->bytes, sb->len);
    sb_reset(sb);
    return s;
}

void mn_sb_write(MnBuilder *sb) {
    mn_out_bytes(sb->bytes, sb->len);
    sb_reset(sb);
}

/* ---- Output -------------------------------------------------------------- */

void mn_out_bytes(const char *bytes, int64_t len) {
    if (len > 0) {
        fwrite(bytes, 1, (size_t)len, stdout);
        mn_stdout_bytes += len;
    }
}

void mn_out_str(MnString s) {
    if (s) mn_out_bytes(s->bytes, s->len);
}

void mn_out_int(int64_t value) {
    char text[MN_INT_TEXT];
    mn_out_bytes(text, format_int(value, text));
}

void mn_out_float(double value) {
    char text[MN_FLOAT_TEXT];
    mn_out_bytes(text, format_float(value, text));
}

void mn_out_bool(bool value) {
    if (value) {
        mn_out_bytes("true", 4);
    } else {
        mn_out_bytes("false", 5);
    }
}

void mn_out_entity(MnEntity e) {
    char text[MN_ENTITY_TEXT];
    mn_out_bytes(text, format_entity(e, text));
}

void mn_out_image(MnImage img) {
    MnBuilder sb = {0};
    mn_sb_image(&sb, img);
    mn_sb_write(&sb);
}

void mn_out_newline(void) {
    putc('\n', stdout);
    mn_stdout_bytes++;
}

/* ---- Lists --------------------------------------------------------------- */

static char *list_at(MnList list, const MnElem *elem, int64_t index) {
    return (char *)mn_list_data(list) + (size_t)index * elem->size;
}

static size_t list_bytes(const MnElem *elem, int64_t capacity) {
    if ((uint64_t)capacity > SIZE_MAX) mn_out_of_memory();
    size_t bytes = mn_mul((size_t)capacity, elem->size);
    if (bytes > SIZE_MAX - sizeof(MnListBuf)) mn_out_of_memory();
    return sizeof(MnListBuf) + bytes;
}

/* A new buffer with room for `capacity` elements (above zero) and none in
 * use. */
static MnList list_new(const MnElem *elem, int64_t capacity) {
    MnList list = mn_malloc(list_bytes(elem, capacity));
    list->refs = 1;
    list->len = 0;
    list->cap = capacity;
    MN_BUFFER_BORN();
    return list;
}

/* Appends copies of `count` elements, retaining what they own. The buffer
 * must have room. */
static void list_append_copies(MnList list, const MnElem *elem,
                               const char *from, int64_t count) {
    char *to = list_at(list, elem, list->len);
    memcpy(to, from, (size_t)count * elem->size);
    if (elem->retain) {
        for (int64_t i = 0; i < count; i++) {
            elem->retain(to + (size_t)i * elem->size);
        }
    }
    list->len += count;
}

static int64_t list_grown(int64_t capacity) {
    if (capacity > INT64_MAX / 2) mn_out_of_memory();
    return capacity < 2 ? 4 : capacity * 2;
}

void mn_list_free(MnList list, const MnElem *elem) {
    if (!list) return;
    if (elem->drop) {
        for (int64_t i = 0; i < list->len; i++) {
            elem->drop(list_at(list, elem, i));
        }
    }
    free(list);
    MN_BUFFER_GONE();
}

MnList mn_list_alloc(const MnElem *elem, int64_t len) {
    if (len <= 0) return NULL;
    MnList list = list_new(elem, len);
    memset(mn_list_data(list), 0, (size_t)len * elem->size);
    list->len = len;
    return list;
}

void mn_list_unique(MnList *list, const MnElem *elem) {
    MnList shared = *list;
    if (!shared || shared->refs == 1) return;
    MnList own = NULL;
    if (shared->len != 0) {
        own = list_new(elem, shared->len);
        list_append_copies(own, elem, mn_list_data(shared), shared->len);
    }
    shared->refs--;
    *list = own;
}

int64_t mn_list_need(MnList list, const char *what, MnLoc loc) {
    int64_t len = mn_list_len(list);
    if (len == 0) mn_panic(loc, "%s on an empty list", what);
    return len;
}

void *mn_list_push(MnList *list, const MnElem *elem) {
    MnList buf = *list;
    if (!buf) {
        buf = list_new(elem, 4);
    } else if (buf->refs > 1) {
        MnList own = list_new(elem, list_grown(buf->len));
        list_append_copies(own, elem, mn_list_data(buf), buf->len);
        buf->refs--;
        buf = own;
    } else if (buf->len == buf->cap) {
        int64_t capacity = list_grown(buf->cap);
        buf = mn_realloc(buf, list_bytes(elem, capacity));
        buf->cap = capacity;
    }
    *list = buf;
    void *slot = list_at(buf, elem, buf->len);
    memset(slot, 0, elem->size);
    buf->len++;
    return slot;
}

void mn_list_pop(MnList *list, const MnElem *elem, void *out, MnLoc loc) {
    int64_t len = mn_list_need(*list, "pop", loc);
    mn_list_unique(list, elem);
    MnList buf = *list;
    memcpy(out, list_at(buf, elem, len - 1), elem->size);
    buf->len = len - 1;
}

void mn_list_delete_at(MnList *list, const MnElem *elem, int64_t index,
                       void *out, MnLoc loc) {
    int64_t at = mn_list_index(*list, index, loc);
    mn_list_unique(list, elem);
    MnList buf = *list;
    char *slot = list_at(buf, elem, at);
    memcpy(out, slot, elem->size);
    buf->len--;
    memmove(slot, slot + elem->size, (size_t)(buf->len - at) * elem->size);
}

void mn_list_clear(MnList *list, const MnElem *elem) {
    mn_list_release(*list, elem);
    *list = NULL;
}

MnList mn_list_concat(MnList a, MnList b, const MnElem *elem) {
    int64_t a_len = mn_list_len(a);
    int64_t b_len = mn_list_len(b);
    if (a_len == 0 && b_len == 0) return NULL;
    if (b_len == 0) {
        mn_list_retain(a);
        return a;
    }
    if (a_len == 0) {
        mn_list_retain(b);
        return b;
    }
    if (a_len > INT64_MAX - b_len) mn_out_of_memory();
    MnList list = list_new(elem, a_len + b_len);
    list_append_copies(list, elem, mn_list_data(a), a_len);
    list_append_copies(list, elem, mn_list_data(b), b_len);
    return list;
}

MnList mn_list_repeat(MnList list, int64_t n, const MnElem *elem) {
    int64_t len = mn_list_len(list);
    if (len == 0 || n <= 0) return NULL;
    if (n == 1) {
        mn_list_retain(list);
        return list;
    }
    if (len > INT64_MAX / n) mn_out_of_memory();
    MnList result = list_new(elem, len * n);
    for (int64_t i = 0; i < n; i++) {
        list_append_copies(result, elem, mn_list_data(list), len);
    }
    return result;
}

/* ---- Numbers ------------------------------------------------------------- */

int64_t mn_int_pow(int64_t base, int64_t exponent, MnLoc loc) {
    if (exponent < 0) {
        mn_panic(loc, "negative exponent %lld", (long long)exponent);
    }
    uint64_t result = 1;
    uint64_t factor = (uint64_t)base;
    for (uint64_t left = (uint64_t)exponent; left != 0; left >>= 1) {
        if (left & 1) result *= factor;
        factor *= factor;
    }
    return (int64_t)result;
}

double mn_float_mod(double a, double b) {
    if (b == 0.0) return NAN;
    double r = fmod(a, b);
    if (r != 0.0 && (r < 0.0) != (b < 0.0)) r += b;
    return r;
}

double mn_lerp(double a, double b, double t) {
    if (isnan(a) || isnan(b) || isnan(t)) return NAN;
    if ((a <= 0.0 && b >= 0.0) || (a >= 0.0 && b <= 0.0)) {
        return t * b + (1.0 - t) * a;
    }
    if (t == 1.0) return b;
    double x = a + t * (b - a);
    if ((t > 1.0) == (b > a)) {
        return b > x ? b : x;
    }
    return b < x ? b : x;
}

double mn_lerp_angle(double from, double to, double t) {
    if (!isfinite(from) || !isfinite(to) || isnan(t)) return NAN;
    if (t == 0.0) return from;
    if (t == 1.0) return to;
    if (from == to && isfinite(t)) return from;
    const double pi = 3.14159265358979323846;
    const double tau = 6.2831853071795864769;
    double delta = to - from;
    double diff = delta;
    if (!(delta > -pi && delta <= pi)) {
        double d = mn_float_mod(delta, tau);
        diff = d > pi ? d - tau : d;
    }
    return from + diff * t;
}

/* A Float with no fractional part as an Int. */
static int64_t whole_to_int(double value) {
    if (value != value) return 0;
    if (value >= 9223372036854775808.0) return INT64_MAX;
    if (value <= -9223372036854775808.0) return INT64_MIN;
    return (int64_t)value;
}

int64_t mn_float_to_i(double value) { return whole_to_int(trunc(value)); }
int64_t mn_float_floor(double value) { return whole_to_int(floor(value)); }
int64_t mn_float_ceil(double value) { return whole_to_int(ceil(value)); }
int64_t mn_float_round(double value) { return whole_to_int(round(value)); }

double mn_float_round_digits(double value, int64_t digits) {
    if (value - value != 0.0 || value == 0.0) return value;
    if (digits >= 0) {
        if (digits > 308) return value;
        double scale = pow(10.0, (double)digits);
        double scaled = value * scale;
        /* At or above 2^52 the value has no fractional digits left. */
        if (scaled - scaled != 0.0 || fabs(scaled) >= 4503599627370496.0) {
            return value;
        }
        return round(scaled) / scale;
    }
    if (digits < -308) return copysign(0.0, value);
    double scale = pow(10.0, (double)-digits);
    return round(value / scale) * scale;
}

/* ---- Random numbers ------------------------------------------------------ */

#define MN_DEFAULT_SEED 0x6772656d6c696eLL

static uint64_t mn_random[4];

/* Word 2 of the uniform data of every GPU block. */
uint32_t mn_gpu_seed;

static uint64_t rotate_left(uint64_t value, int by) {
    return (value << by) | (value >> (64 - by));
}

/* xoshiro256** */
static uint64_t random_next(void) {
    uint64_t *s = mn_random;
    uint64_t result = rotate_left(s[1] * 5, 7) * 9;
    uint64_t t = s[1] << 17;
    s[2] ^= s[0];
    s[3] ^= s[1];
    s[1] ^= s[2];
    s[0] ^= s[3];
    s[2] ^= t;
    s[3] = rotate_left(s[3], 45);
    return result;
}

void mn_srand(int64_t seed) {
    mn_gpu_seed = (uint32_t)seed ^ (uint32_t)((uint64_t)seed >> 32);
    /* splitmix64 */
    uint64_t state = (uint64_t)seed;
    for (int i = 0; i < 4; i++) {
        uint64_t z = (state += 0x9e3779b97f4a7c15u);
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9u;
        z = (z ^ (z >> 27)) * 0x94d049bb133111ebu;
        mn_random[i] = z ^ (z >> 31);
    }
}

void mn_srand_clock(void) {
    struct timespec now = {0, 0};
    clock_gettime(CLOCK_REALTIME, &now);
    mn_srand((int64_t)((uint64_t)now.tv_sec * 1000000000u +
                       (uint64_t)now.tv_nsec));
}

double mn_rand(void) {
    return (double)(random_next() >> 11) * (1.0 / 9007199254740992.0);
}

int64_t mn_rand_int(int64_t n, MnLoc loc) {
    if (n <= 0) {
        mn_panic(loc, "rand(%lld): the argument must be positive",
                 (long long)n);
    }
    /* Numbers below 2^64 mod n are passed over, which leaves a whole
     * number of runs of n. */
    uint64_t range = (uint64_t)n;
    uint64_t skipped = (0 - range) % range;
    for (;;) {
        uint64_t value = random_next();
        if (value >= skipped) return (int64_t)(value % range);
    }
}

/* ---- Time ---------------------------------------------------------------- */

static struct timespec mn_started;

double mn_clock(void) {
    struct timespec now = mn_started;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (double)(now.tv_sec - mn_started.tv_sec) +
           (double)(now.tv_nsec - mn_started.tv_nsec) * 1e-9;
}

void mn_sleep(double seconds) {
    if (!(seconds > 0.0)) return;
    fflush(stdout);
    struct timespec left;
    if (seconds >= 2147483647.0) {
        left.tv_sec = 2147483647;
        left.tv_nsec = 0;
    } else {
        double whole = floor(seconds);
        left.tv_sec = (time_t)whole;
        left.tv_nsec = (long)((seconds - whole) * 1e9);
        if (left.tv_nsec > 999999999) left.tv_nsec = 999999999;
    }
    while (nanosleep(&left, &left) == -1 && errno == EINTR) {
    }
}

/* ---- GPU column state (present in every build) --------------------------- */

bool mn_gpu_active = false;
bool mn_gpu_only = false;

#ifndef MN_GPU
/* No column has a GPU copy. */
void mn_gpu_row(MnTable *table, uint32_t row, uint32_t component,
                uint32_t use) {
    (void)table;
    (void)row;
    (void)component;
    (void)use;
}

void mn_gpu_use(MnQuery *query, const MnUse *uses, uint32_t count) {
    (void)query;
    (void)uses;
    (void)count;
}

void mn_gpu_wrote(MnTable *table, uint32_t component) {
    (void)table;
    (void)component;
}
#endif

/* ---- Start and finish ---------------------------------------------------- */

void mn_start(const MnProgram *program) {
    format_start(program);
    MnWorld *w = &mn_world;
    memset(w, 0, sizeof *w);
    w->program = program;
    w->free_head = MN_NONE;
    size_t component_count = program->component_count;
    w->scratch_set = mn_malloc((component_count + 1) * sizeof(uint32_t));
    w->scratch_values = mn_malloc((component_count + 1) * sizeof(void *));
    w->events = mn_calloc(program->event_count, sizeof(MnEventBuf));
    w->table_map_capacity = 64;
    w->table_map = mn_calloc(w->table_map_capacity, sizeof(uint32_t));
    table_for_set(w->scratch_set, 0);
    mn_srand(MN_DEFAULT_SEED);
#ifdef MN_THREADS
    mn_threads_start();
#endif
#ifdef MN_WINDOW
    mn_window_start();
#endif
#ifdef MN_GPU_SYSTEMS
    mn_gpu_start();
#endif
    mn_drive_start();
    clock_gettime(CLOCK_MONOTONIC, &mn_started);
}

#ifdef MN_DEBUG
/* Drops every value the world holds and frees the world's memory. */
static void world_destroy(void) {
    MnWorld *w = &mn_world;
    const MnProgram *program = w->program;

    for (uint32_t t = 0; t < w->table_count; t++) {
        MnTable *table = w->tables[t];
        if (table->drop_count != 0) {
            for (uint32_t row = 0; row < table->count; row++) {
                table_drop_row(table, row);
            }
        }
    }
    for (uint32_t i = 0; i < program->event_count; i++) {
        events_discard(i, w->events[i].end);
    }
    commands_run(false);
    if (program->drop_globals) program->drop_globals();

    for (uint32_t t = 0; t < w->table_count; t++) {
        MnTable *table = w->tables[t];
        if (table->capacity != 0) {
            for (uint32_t i = 0; i < table->data_count; i++) {
                free(table->columns[table->data[i]]);
            }
        }
        free(table->entities);
        free(table);
    }
    for (uint32_t i = 0; i < program->event_count; i++) {
        free(w->events[i].data);
    }
    free(w->tables);
    free(w->slots);
    free(w->table_map);
    free(w->commands);
    free(w->events);
    free(w->scratch_set);
    free(w->scratch_values);
    memset(w, 0, sizeof *w);
    w->program = program;
    w->free_head = MN_NONE;
}
#endif

/* Says how many string and list buffers are still alive at exit. */
static MN_MAYBE_UNUSED void say_buffers_alive(int64_t count) {
    if (!mn_json_lines) {
        mn_say_text("midnight: %lld buffer%s still alive at exit\n", (long long)count,
                    count == 1 ? "" : "s");
        return;
    }
    MnBuilder b = {0};
    mn_j_begin(&b, "buffers_alive");
    mn_j_int(&b, "count", count);
    mn_j_say(&b);
}

_Noreturn void mn_camera2d_bad_zoom(double zoom, MnLoc loc) {
    MnBuilder b = {0};
    mn_sb_float(&b, zoom);
    char buf[64];
    size_t n = b.len < (int64_t)(sizeof buf - 1) ? (size_t)b.len : sizeof buf - 1;
    if (n > 0) memcpy(buf, b.bytes, n);
    buf[n] = '\0';
    free(b.bytes);
    mn_panic(loc, "Camera2D: zoom must be positive, got %s", buf);
}

void mn_finish(void) {
    mn_drive_finish();
#ifdef MN_GPU
    mn_gpu_device_wait();
#endif
#ifdef MN_WINDOW
    mn_window_finish_rt();
#endif
#if defined(MN_GPU_SYSTEMS) || defined(MN_WINDOW)
    mn_gpu_stats_line();
#endif
    fflush(stdout);
#if defined(MN_GPU_SYSTEMS) || defined(MN_WINDOW)
    mn_gpu_finish();
#endif
#ifdef MN_THREADS
    mn_pool_finish();
    mn_loops_finish();
#endif
#ifdef MN_DEBUG
    world_destroy();
    if (mn_live_buffers != 0) {
        say_buffers_alive(mn_live_buffers);
        mn_leave(70);
    }
#endif
}
