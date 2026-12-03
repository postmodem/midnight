/*
 * The Midnight runtime: everything a compiled program needs that does not
 * depend on the program's own types. Generated code includes this header
 * and is compiled together with midnight_rt.c.
 *
 * Conventions
 *
 * - All-zero bytes are a valid value of every type: 0, 0.0, false, the
 *   empty string (NULL), the empty list (NULL), Entity.none and the first
 *   variant of an enum. The runtime zero-fills storage it hands out.
 * - Strings and lists are pointers to reference-counted buffers. A function
 *   that returns a MnString or MnList returns an owned reference (the caller
 *   must release it or store it). Arguments are borrowed unless a function
 *   says it takes ownership.
 * - Values handed to the world (spawn, add, emit) are moved in: the caller
 *   must not drop them afterwards.
 * - Counts are not atomic, and generated code calls the runtime from one
 *   thread: the one that called mn_start. "Several threads" lists what the
 *   runtime runs on other threads, and what that code may call.
 * - A MnLoc names the .12am line an operation came from, for run-time
 *   errors.
 *
 * Run-time errors print
 *
 *     FILE:LINE: runtime error: MESSAGE
 *
 * to standard error (after flushing standard output) and exit with status
 * 1. The messages are:
 *
 *     Entity(7v1) has no Health                    mn_get, entity alive
 *     Entity(7v1) is not alive                     mn_get, entity dead
 *     index 5 out of range for a list of length 3  indexing, delete_at
 *     index 24 out of range for WALK, which has 24 frames  sheet indexing
 *     pop on an empty list                         also first, last
 *     division by zero                             Int /
 *     modulo by zero                               Int %
 *     300 does not fit in UInt8                    compact integer stores
 *     negative exponent -2                         Int **
 *     rand(0): the argument must be positive
 *     World.tick called while a tick is in progress      also World.run
 *     Window.open called while a window is open
 *     Window.open: a width of 0 is less than 1           also height
 *     Window.open: no window can be shown: REASON; set MIDNIGHT_WINDOW=headless to run without one
 *
 * With MN_DEBUG defined, the runtime counts live string and list buffers.
 * mn_finish then tears the world down and, if any buffer is still alive,
 * prints
 *
 *     midnight: 2 buffers still alive at exit
 *
 * to standard error and exits with status 70.
 *
 * MIDNIGHT_FORMAT=json, which mn_start reads before anything else, makes
 * every line the runtime writes to standard error one JSON object, as
 * docs/json.md lists them, after a first line
 *
 *     {"kind":"midnight","format":1,"version":"0.9.0"}
 *
 * A run-time error is then
 *
 *     {"kind":"runtime_error","file":FILE,"line":LINE,"message":MESSAGE}
 *
 * and the buffers line {"kind":"buffers_alive","count":2}. Standard output
 * is the same in both forms, and is written out before each line on
 * standard error.
 */

#ifndef MIDNIGHT_RT_H
#define MIDNIGHT_RT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

/* ---- Errors ---------------------------------------------------------- */

typedef struct MnLoc {
    const char *file;
    int32_t line;
} MnLoc;

/* Reports a run-time error (printf-style message) and exits with status 1. */
_Noreturn void mn_panic(MnLoc loc, const char *format, ...)
    __attribute__((format(printf, 2, 3), cold));

/* ---- Program description --------------------------------------------- */

struct MnBuilder;

/* One per component or tag, indexed by component id. */
typedef struct MnComponentInfo {
    const char *name;
    uint32_t size;  /* 0 for a tag */
    uint32_t align; /* 1 for a tag */
    /* Releases what a value owns; NULL when it owns nothing. */
    void (*drop)(void *value);
    /* Append a value to a builder as the drive's `query` writes it: as
     * text, which is `to_s` but for Float32 numbers, and as JSON. NULL for
     * a tag. */
    void (*text)(struct MnBuilder *sb, const void *value);
    void (*json)(struct MnBuilder *sb, const void *value);
} MnComponentInfo;

/* One per resource the program declares, for the drive's `resource`: its
 * storage, NULL for a resource with no fields, and its forms as a struct
 * of its fields, as for components. */
typedef struct MnResourceInfo {
    const char *name;
    const void *data;
    void (*text)(struct MnBuilder *sb, const void *data);
    void (*json)(struct MnBuilder *sb, const void *data);
} MnResourceInfo;

/* One per event type, indexed by event id. */
typedef struct MnEventInfo {
    const char *name;
    uint32_t size; /* at least 1 */
    uint32_t align;
    void (*drop)(void *value); /* as for components */
} MnEventInfo;

typedef struct MnProgram {
    const MnComponentInfo *components;
    uint32_t component_count;
    const MnEventInfo *events;
    uint32_t event_count;
    /* Simulation systems, in the order a tick runs them. */
    void (*const *systems)(void);
    uint32_t system_count;
    /* Render systems, in the order a frame runs them. */
    void (*const *render_systems)(void);
    uint32_t render_system_count;
    /* True when any render system (or function it reaches) reads Time.alpha. */
    bool render_uses_alpha;
    /* Releases what constants and resources own. Called by mn_finish when
     * MN_DEBUG is defined, before the buffer check. */
    void (*drop_globals)(void);
    /* The version of the compiler that built the program, which the first
     * line of the JSON form names. */
    const char *version;
    const MnResourceInfo *resources;
    uint32_t resource_count;
} MnProgram;

/* Call once, first. The program description must outlive the program. */
void mn_start(const MnProgram *program);

/* Call when the top-level statements have finished. Flushes standard
 * output. With MN_DEBUG it also applies nothing further, destroys every
 * entity, event and queued change, calls drop_globals, and exits with
 * status 70 if any string or list buffer is still alive. */
void mn_finish(void);

/* The built-in `exit`: flushes standard output and exits with the low
 * eight bits of status. No teardown and no buffer check. */
_Noreturn void mn_exit(int64_t status);

/* ---- Entities, tables and the world ----------------------------------- */

/* A handle: 64 bits. All-zero is Entity.none. Generations start at 1, so
 * no living entity has generation 0. Compare handles field by field. */
typedef struct MnEntity {
    uint32_t index;
    uint32_t generation;
} MnEntity;

/* Table index of an entity that is alive but in no table yet: one whose
 * spawn is queued. */
#define MN_NO_TABLE UINT32_MAX

/* One per entity index: 12 bytes. */
typedef struct MnSlot {
    uint32_t generation;
    uint32_t table; /* index into mn_world.tables, or MN_NO_TABLE */
    uint32_t row;
} MnSlot;

/* Entities with one set of components. The runtime may add fields after
 * the ones listed here. */
typedef struct MnTable {
    /* Indexed by component id. For a component the table has: its array
     * of `count` values. For a tag the table has: a non-NULL pointer that
     * must not be dereferenced. NULL for anything the table lacks. */
    void **columns;
    /* The handle of each row. */
    MnEntity *entities;
    uint32_t count;
    uint32_t capacity;
    /* Runtime-private fields follow. */
    uint32_t id; /* index into mn_world.tables */
    /* The table's component ids, ascending. */
    uint32_t set_count;
    uint32_t *set;
    /* The ids in `set` that have storage, and the size of each. */
    uint32_t data_count;
    uint32_t *data;
    uint32_t *data_sizes;
    /* The ids in `data` whose values own something. */
    uint32_t drop_count;
    uint32_t *drops;
    uint64_t hash; /* of `set` */
    /* Indexed by component id: the table reached by adding or removing
     * that component, or UINT32_MAX when not looked up yet. */
    uint32_t *add_edges;
    uint32_t *remove_edges;
    /* The table's GPU column copies, or NULL when it has none. */
    struct MnGpuTable *gpu;
} MnTable;

/* The runtime may add fields after the ones listed here. */
typedef struct MnWorld {
    MnSlot *slots;
    uint32_t slot_count;
    /* Tables are never destroyed or reordered while the program runs, and
     * none is created while defer_depth is above zero. */
    MnTable **tables;
    uint32_t table_count;
    /* Nesting depth of `each`. */
    uint32_t defer_depth;
    /* Number of queued structural changes. */
    size_t deferred_count;
    const MnProgram *program;
    /* Runtime-private fields follow. */
    uint32_t slot_capacity;
    uint32_t table_capacity;
    /* The most recently freed slot, or UINT32_MAX. A free slot's `row`
     * holds the next free index. */
    uint32_t free_head;
    bool in_tick;
    bool stop_requested;
    /* Entities that are in a table. */
    int64_t live_entities;
    /* Open-addressed map from a component set's hash to table index + 1. */
    uint32_t *table_map;
    uint32_t table_map_capacity;
    /* Queued structural changes: records at 8-byte boundaries. */
    unsigned char *commands;
    size_t command_len;
    size_t command_capacity;
    /* One per event type. */
    struct MnEventBuf *events;
    /* Working space: a component set and one value pointer per component. */
    uint32_t *scratch_set;
    void **scratch_values;
} MnWorld;

extern MnWorld mn_world;

/* MN_IN_PIECE is true exactly while the calling thread runs a piece of a
 * loop that is split across threads (see "Several threads"). Always false
 * in a program built without MN_THREADS. */
#ifdef MN_THREADS
extern _Thread_local struct MnLoopThread *mn_loop_thread;
#define MN_IN_PIECE (mn_loop_thread != NULL)
#else
#define MN_IN_PIECE false
#endif

/* `e.alive?` */
static inline bool mn_alive(MnEntity e) {
    return e.index < mn_world.slot_count &&
           mn_world.slots[e.index].generation == e.generation;
}

/* `e.has?(C)`: false for a dead handle and for a queued spawn. */
static inline bool mn_has(MnEntity e, uint32_t component) {
    if (!mn_alive(e)) return false;
    uint32_t table = mn_world.slots[e.index].table;
    return table != MN_NO_TABLE &&
           mn_world.tables[table]->columns[component] != NULL;
}

_Noreturn void mn_get_failed(MnEntity e, uint32_t component, MnLoc loc)
    __attribute__((cold));

/* `e[C]`: the address of the entity's component, whose size the caller
 * passes. A run-time error if the entity is dead or lacks the component.
 * The address is valid only until the next structural change, tick or call
 * into user code; do not keep it. Never called for a tag. */
static inline void *mn_get(MnEntity e, uint32_t component, size_t size,
                           MnLoc loc) {
    if (mn_alive(e)) {
        const MnSlot *slot = &mn_world.slots[e.index];
        if (slot->table != MN_NO_TABLE) {
            char *column = mn_world.tables[slot->table]->columns[component];
            if (column) return column + (size_t)slot->row * size;
        }
    }
    mn_get_failed(e, component, loc);
}

/* The array of a component in a table, or NULL. Ask again at the start of
 * each table's loop; do not keep the address across a structural change. */
static inline void *mn_column(const MnTable *table, uint32_t component) {
    return table->columns[component];
}

/* ---- Queries ----------------------------------------------------------- */

/* The tables one `each` or `World.count` matches. Generated code keeps one
 * static MnQuery per use, initialized with its component lists and zeros
 * elsewhere:
 *
 *     static const uint32_t q0_with[] = {0, 1};
 *     static const uint32_t q0_without[] = {2};
 *     static MnQuery q0 = {q0_with, 2, q0_without, 1, 0, 0, 0, 0};
 */
typedef struct MnQuery {
    /* Every component the entity must have: the terms, then `with:`. */
    const uint32_t *with;
    uint32_t with_count;
    const uint32_t *without;
    uint32_t without_count;
    /* Matching tables, in the order they were created. Filled by
     * mn_query_update. Tables with no rows are included; skip them. */
    MnTable **tables;
    uint32_t table_count;
    uint32_t table_capacity;
    /* How many of the world's tables have been looked at. */
    uint32_t tables_seen;
} MnQuery;

void mn_query_refresh(MnQuery *query);

/* Brings `tables` up to date. Call before each use of a query. */
static inline void mn_query_update(MnQuery *query) {
    if (query->tables_seen != mn_world.table_count) mn_query_refresh(query);
}

/* `World.count(…)`: updates the query and adds up its tables' row counts. */
int64_t mn_query_count(MnQuery *query);

/* `World.count`: entities that are in a table. */
int64_t mn_entity_count(void);

/* ---- Structural changes ------------------------------------------------- */

/* While mn_world.defer_depth is above zero, mn_spawn, mn_add, mn_remove and
 * mn_despawn queue their work (taking ownership of the values at once) and
 * the world does not change. mn_defer_leave applies the queue, in order,
 * when the depth returns to zero. Generated code calls mn_defer_enter
 * before the loops of an `each` and mn_defer_leave on every way out.
 *
 * Inside a piece the two do nothing: mn_loop keeps the depth raised until
 * the pieces are joined, and what a piece queues is kept with the piece. */
void mn_flush(void);

static inline void mn_defer_enter(void) {
    if (!MN_IN_PIECE) mn_world.defer_depth++;
}

static inline void mn_defer_leave(void) {
    if (MN_IN_PIECE) return;
    if (--mn_world.defer_depth == 0 && mn_world.deferred_count != 0) mn_flush();
}

/* The component list of one `spawn` or `add` in the source. Generated code
 * keeps one static MnBundle per use, initialized with its list and zeros
 * elsewhere; the runtime caches what it likes in the other fields. No
 * component is listed twice. */
typedef struct MnBundle {
    const uint32_t *components;
    uint32_t count;
    /* Runtime-private: the table this bundle last led to and the table it
     * started from (table 0 for a spawn). */
    uint32_t cached_from;
    uint32_t cached_to;
    bool cached;
} MnBundle;

/* `spawn`: values[i] points at the value for components[i] and is ignored
 * for a tag; `values` may be NULL when the bundle has no component with
 * data. The values are moved in. When deferred, the returned handle is
 * alive but in no table until the queue is applied. */
MnEntity mn_spawn(MnBundle *bundle, void *const *values);

/* `e.add(…)`: as mn_spawn. A component the entity already has is replaced
 * (the old value is dropped). If the entity is dead, the values are dropped
 * and nothing else happens. */
void mn_add(MnEntity e, MnBundle *bundle, void *const *values);

/* `e.remove(…)`: absent components and dead entities are ignored. */
void mn_remove(MnEntity e, const uint32_t *components, uint32_t count);

/* `e.despawn`: nothing happens if the entity is dead. */
void mn_despawn(MnEntity e);

/* ---- Systems, ticks and time ------------------------------------------- */

typedef struct MnTime {
    int64_t tick;   /* ticks completed */
    double dt;      /* starts at 1.0 / 60 */
    double elapsed; /* simulated seconds completed */
    double alpha;   /* interpolation fraction for rendering; starts at 1.0 */
} MnTime;

extern MnTime mn_time;

/* `World.tick`: runs every system once, then adds one to mn_time.tick and
 * dt to mn_time.elapsed, then discards events emitted before the end of
 * the previous tick. A run-time error if a tick is in progress, or inside
 * the body of an `each` (mn_world.defer_depth above zero). */
void mn_tick(MnLoc loc);

/* `World.run`: clears the stop flag, then ticks until a tick has finished
 * during which mn_stop was called. The same run-time errors as
 * mn_tick. */
void mn_run(MnLoc loc);

/* `World.stop` */
void mn_stop(void);

/* ---- Events -------------------------------------------------------------- */

/* Every event of a type has a sequence number, counting from 0 in the
 * order emitted. An `on` in the source keeps a static cursor, the sequence
 * number it has read up to, starting at 0:
 *
 *     uint64_t end = mn_event_end(EV);
 *     uint64_t seq = cursor;
 *     cursor = end;
 *     for (; seq < end; seq++) {
 *         void *event = mn_event_at(EV, seq);
 *         if (!event) continue;
 *         ...copy the value out, then run the body...
 *     }
 */

/* `emit`: appends a zeroed slot for one event and returns it. The caller
 * moves the value in at once. */
void *mn_emit(uint32_t event);

/* One past the sequence number of the newest event of this type. */
uint64_t mn_event_end(uint32_t event);

/* The event with this sequence number, or NULL if it has been discarded.
 * The address is valid until the next emit or tick: copy the value out
 * before running any user code, and ask again for the next one. */
void *mn_event_at(uint32_t event, uint64_t seq);

/* ---- Strings ------------------------------------------------------------- */

/* An immutable byte string. NULL is the empty string; no buffer of length
 * zero exists. `refs` below zero marks a static literal that is never
 * counted or freed. */
typedef struct MnStr {
    int64_t refs;
    int64_t len;
    char bytes[];
} MnStr;

typedef MnStr *MnString;

/* Defines a static literal `name`, usable as `(MnString)&name`:
 *
 *     MN_STR_LIT(s0, 13, "Hello, world!");
 *
 * `len` is the byte length, which the C literal's terminating NUL follows.
 * Do not define a literal of length zero; use NULL. */
#define MN_STR_LIT(name, length, text)                                         \
    static struct {                                                            \
        int64_t refs;                                                          \
        int64_t len;                                                           \
        char bytes[(length) + 1];                                              \
    } name = {-1, (length), text}

void mn_str_free(MnString s);

static inline void mn_str_retain(MnString s) {
    if (s && s->refs > 0) s->refs++;
}

static inline void mn_str_release(MnString s) {
    if (s && s->refs > 0 && --s->refs == 0) mn_str_free(s);
}

static inline int64_t mn_str_bytesize(MnString s) { return s ? s->len : 0; }

/* A new string holding `len` bytes copied from `bytes`. */
MnString mn_str_new(const char *bytes, int64_t len);

MnString mn_str_concat(MnString a, MnString b);
/* `s * n`: empty when n <= 0. */
MnString mn_str_repeat(MnString s, int64_t n);
bool mn_str_eq(MnString a, MnString b);
/* Byte-wise order: negative, zero or positive. */
int mn_str_cmp(MnString a, MnString b);
/* Number of Unicode code points. */
int64_t mn_str_length(MnString s);
/* ASCII letters only. */
MnString mn_str_upcase(MnString s);
MnString mn_str_downcase(MnString s);
bool mn_str_include(MnString s, MnString part);
bool mn_str_start_with(MnString s, MnString prefix);
bool mn_str_end_with(MnString s, MnString suffix);
/* Padded with spaces to at least `width` code points. */
MnString mn_str_ljust(MnString s, int64_t width);
MnString mn_str_rjust(MnString s, int64_t width);
/* Padded with `pad`, repeated and cut after a whole code point, to at
 * least `width` code points. A run-time error if `pad` is empty, whatever
 * `width` is. */
MnString mn_str_ljust_pad(MnString s, int64_t width, MnString pad, MnLoc loc);
MnString mn_str_rjust_pad(MnString s, int64_t width, MnString pad, MnLoc loc);
/* The number at the start of the string, after optional whitespace, or
 * zero. mn_str_to_i reads an optional sign and decimal digits (underscores
 * between digits allowed) and wraps on overflow. mn_str_to_f reads what
 * strtod reads, except hexadecimal, infinity and NaN. */
int64_t mn_str_to_i(MnString s);
double mn_str_to_f(MnString s);

/* `to_s` of the built-in types. */
MnString mn_int_to_s(int64_t value);
MnString mn_float_to_s(double value);
MnString mn_bool_to_s(bool value);
MnString mn_entity_to_s(MnEntity e);

/* ---- String builder ----------------------------------------------------- */

/* Accumulates text for interpolation, `to_s` and output. Zero-initialize
 * it; then append; then end with exactly one of mn_sb_finish or
 * mn_sb_write. Its storage is not a counted buffer.
 *
 * Text forms:
 *   Int      42
 *   Float    the shortest decimal digits that read back as the same
 *            double, printed positionally with at least one fractional
 *            digit when the decimal exponent is in [-5, 16) (1.0, 0.1,
 *            100.0, 1234567.0, 0.00001) and otherwise in exponent form as
 *            C's %g writes it (1e+20, 1.5e-07); also Infinity, -Infinity
 *            and NaN.
 *   Bool     true, false
 *   Entity   Entity(3v1): index, `v`, generation. Entity(none) when both
 *            are zero.
 *   quoted   "text" in double quotes, with \n \t \r \0 \e \\ \" and \#
 *            (only before `{`) escaped as the language writes them, and
 *            other bytes below 0x20 as \xNN.
 */
typedef struct MnBuilder {
    char *bytes;
    int64_t len;
    int64_t capacity;
} MnBuilder;

void mn_sb_bytes(MnBuilder *sb, const char *bytes, int64_t len);
void mn_sb_str(MnBuilder *sb, MnString s);
void mn_sb_quoted(MnBuilder *sb, MnString s);
void mn_sb_int(MnBuilder *sb, int64_t value);
void mn_sb_float(MnBuilder *sb, double value);
void mn_sb_bool(MnBuilder *sb, bool value);
void mn_sb_entity(MnBuilder *sb, MnEntity e);

/* Returns the text as a new string and frees the builder's storage. */
MnString mn_sb_finish(MnBuilder *sb);
/* Writes the text to standard output and frees the builder's storage. */
void mn_sb_write(MnBuilder *sb);

/* JSON values, as docs/json.md writes them:
 *   mn_json_bytes    a string: `"` and `\` escaped with a backslash, \n \r
 *                    \t, \u00xx for the other bytes below 0x20 and 0x7f,
 *                    U+FFFD for a byte that is not part of valid UTF-8,
 *                    every other character as itself
 *   mn_json_float    a Float: its text form, or "NaN", "Infinity" or
 *                    "-Infinity" as strings
 *   mn_json_float32  a Float32: the fewest digits that read back as the
 *                    same 32-bit value both as a 32-bit number and as a
 *                    64-bit number rounded to 32 bits; non-finite values as
 *                    for Float */
void mn_json_bytes(MnBuilder *sb, const char *bytes, int64_t len);
void mn_json_str(MnBuilder *sb, MnString s);
void mn_json_float(MnBuilder *sb, double value);
void mn_json_float32(MnBuilder *sb, float value);
/* An entity as JSON: the string `to_s` gives it. */
void mn_json_entity(MnBuilder *sb, MnEntity e);
/* A Float32 as text, by the rule of mn_json_float32. */
void mn_sb_float32(MnBuilder *sb, float value);

/* ---- Output -------------------------------------------------------------- */

/* Standard output is buffered; the runtime flushes it before a run-time
 * error and at exit. Generated code writes to standard output through
 * these and nothing else: the runtime counts every byte they write, for
 * the `ready` lines of a session. */
void mn_out_bytes(const char *bytes, int64_t len);
void mn_out_str(MnString s);
void mn_out_int(int64_t value);
void mn_out_float(double value);
void mn_out_bool(bool value);
void mn_out_entity(MnEntity e);
void mn_out_newline(void);

/* ---- Lists ---------------------------------------------------------------- */

/* A list is a pointer to a counted buffer: this header, then `cap`
 * elements of which `len` are in use. NULL is the empty list. Elements
 * are aligned to at most 8 bytes. A buffer whose count is above one is
 * shared and must not be written; mn_list_unique makes a private copy. */
typedef struct MnListBuf {
    int64_t refs;
    int64_t len;
    int64_t cap;
} MnListBuf;

typedef MnListBuf *MnList;

/* How to handle one element type. Generated code keeps one static const
 * MnElem per list type. */
typedef struct MnElem {
    uint32_t size;
    /* Adds a reference to everything the element at `value` owns, after
     * its bytes have been copied. NULL when it owns nothing. */
    void (*retain)(void *value);
    /* Releases what the element owns. NULL when it owns nothing. */
    void (*drop)(void *value);
} MnElem;

static inline int64_t mn_list_len(MnList list) { return list ? list->len : 0; }

/* The first element. Only for a non-NULL list. */
static inline void *mn_list_data(MnList list) { return (void *)(list + 1); }

void mn_list_free(MnList list, const MnElem *elem);

static inline void mn_list_retain(MnList list) {
    if (list) list->refs++;
}

/* Drops the elements and frees the buffer when the last reference goes. */
static inline void mn_list_release(MnList list, const MnElem *elem) {
    if (list && --list->refs == 0) mn_list_free(list, elem);
}

/* A new list of `len` zeroed elements; NULL when len <= 0. The caller
 * fills the elements in. */
MnList mn_list_alloc(const MnElem *elem, int64_t len);

/* Makes `*list` safe to write: if its buffer is shared, replaces it with a
 * private copy (retaining each element) and releases the shared one. */
void mn_list_unique(MnList *list, const MnElem *elem);

_Noreturn void mn_index_failed(int64_t index, int64_t len, MnLoc loc)
    __attribute__((cold));

/* Checks an index and returns it counted from the start. A negative index
 * counts from the end. */
static inline int64_t mn_list_index(MnList list, int64_t index, MnLoc loc) {
    int64_t len = mn_list_len(list);
    int64_t i = index < 0 ? index + len : index;
    if (i < 0 || i >= len) mn_index_failed(index, len, loc);
    return i;
}

/* For `first`, `last` and `pop`: a run-time error naming `what` if the
 * list is empty, otherwise its length. */
int64_t mn_list_need(MnList list, const char *what, MnLoc loc);

/* `push`: makes the list unique, grows it by doubling when full, and
 * returns the new last element, zeroed, for the caller to move a value
 * into. */
void *mn_list_push(MnList *list, const MnElem *elem);

/* `pop`: moves the last element into `out` (the caller owns it). A
 * run-time error on an empty list. A list that becomes empty may keep its
 * buffer. */
void mn_list_pop(MnList *list, const MnElem *elem, void *out, MnLoc loc);

/* `delete_at`: moves the element at `index` (checked as in mn_list_index)
 * into `out` and closes the gap. */
void mn_list_delete_at(MnList *list, const MnElem *elem, int64_t index,
                       void *out, MnLoc loc);

/* `clear`: releases the buffer and sets `*list` to NULL. */
void mn_list_clear(MnList *list, const MnElem *elem);

/* `a + b` and `a * n`: a new list (or a retained operand when the result
 * would equal it). Elements are retained. */
MnList mn_list_concat(MnList a, MnList b, const MnElem *elem);
MnList mn_list_repeat(MnList list, int64_t n, const MnElem *elem);

/* ---- Numbers ---------------------------------------------------------------- */

_Noreturn void mn_div_failed(const char *what, MnLoc loc) __attribute__((cold));
_Noreturn void mn_range_failed(int64_t value, const char *type, MnLoc loc)
    __attribute__((cold));

/* The rounds of a counting loop from `low` up to `high`, both included: 0
 * when `high` is below `low`. The whole range of `Int` gives UINT64_MAX,
 * one round short of its size. */
static inline uint64_t mn_rounds(int64_t low, int64_t high) {
    if (high < low) return 0;
    uint64_t span = (uint64_t)high - (uint64_t)low;
    return span == UINT64_MAX ? span : span + 1;
}

/* Int `/`: rounds toward negative infinity; wraps for INT64_MIN / -1. */
static inline int64_t mn_int_div(int64_t a, int64_t b, MnLoc loc) {
    if (b == 0) mn_div_failed("division", loc);
    if (b == -1) return (int64_t)(0 - (uint64_t)a);
    int64_t q = a / b;
    return (a % b != 0 && ((a < 0) != (b < 0))) ? q - 1 : q;
}

/* Int `%`: the result has the sign of the divisor. */
static inline int64_t mn_int_mod(int64_t a, int64_t b, MnLoc loc) {
    if (b == 0) mn_div_failed("modulo", loc);
    if (b == -1) return 0;
    int64_t r = a % b;
    return (r != 0 && ((r < 0) != (b < 0))) ? r + b : r;
}

/* Int `**`: wraps on overflow. A run-time error for a negative exponent. */
int64_t mn_int_pow(int64_t base, int64_t exponent, MnLoc loc);

/* Float `%`: the result has the sign of the divisor; NaN when it is zero. */
double mn_float_mod(double a, double b);

/* Endpoint-exact linear interpolation (P0811R3) and shortest-arc angle
 * interpolation. Pure, reentrant and safe in split-loop pieces. */
double mn_lerp(double a, double b, double t);
double mn_lerp_angle(double from, double to, double t);

/* Float to Int. NaN gives 0; values out of range give the nearest Int. */
int64_t mn_float_to_i(double value); /* toward zero */
int64_t mn_float_floor(double value);
int64_t mn_float_ceil(double value);
int64_t mn_float_round(double value); /* halves away from zero */
/* `x.round(digits)` */
double mn_float_round_digits(double value, int64_t digits);

/* The bytes of the color helpers. A byte is its value rounded, halves
 * away from zero, and limited to 0..255; a NaN gives 0. Pure, reentrant
 * and safe in split-loop pieces. */
static inline uint8_t mn_color_byte(double value) {
    if (!(value > 0.0)) return 0;
    if (value >= 255.0) return 255;
    int64_t whole = (int64_t)value;
    return (uint8_t)(value - (double)whole >= 0.5 ? whole + 1 : whole);
}

/* One of `r`, `g` and `b` of `c.scale(factor)`. */
static inline uint8_t mn_color_scale(uint8_t byte, double factor) {
    return mn_color_byte((double)byte * factor);
}

/* One byte of `Color.lerp(a, b, t)`. */
static inline uint8_t mn_color_lerp(uint8_t from, uint8_t to, double t) {
    return mn_color_byte(mn_lerp((double)from, (double)to, t));
}

/* The `a` of `c.with_alpha(alpha)`. */
static inline uint8_t mn_color_alpha(int64_t alpha) {
    return alpha < 0 ? 0 : alpha > 255 ? 255 : (uint8_t)alpha;
}

/* Correctly rounded 64-bit trigonometry (docs/trig.md). Compiled into
 * the program only when ordinary code calls one of them or a Camera2D
 * coordinate conversion method. */
double mn_sin(double x);
double mn_cos(double x);
double mn_tan(double x);
double mn_atan2(double y, double x);

/* Built-in plain value struct `Camera2D` (32 bytes, all 64-bit Float). */
typedef struct MnCamera2D {
    double x;
    double y;
    double zoom;
    double angle;
} MnCamera2D;

/* Exact 64-bit Camera2D coordinate conversions. The `_raw` helpers live in
 * midnight_trig.c (pure and reentrant, safe in split loops); `mn_camera2d_bad_zoom`
 * lives in midnight_rt.c. */
_Noreturn void mn_camera2d_bad_zoom(double zoom, MnLoc loc);
double mn_camera2d_world_x_raw(MnCamera2D cam, double vx, double vy, double half_w,
                               double half_h);
double mn_camera2d_world_y_raw(MnCamera2D cam, double vx, double vy, double half_w,
                               double half_h);
double mn_camera2d_view_x_raw(MnCamera2D cam, double wx, double wy, double half_w,
                              double half_h);
double mn_camera2d_view_y_raw(MnCamera2D cam, double wx, double wy, double half_w,
                              double half_h);

static inline double mn_camera2d_world_x(MnCamera2D cam, double vx, double vy,
                                         double half_w, double half_h, MnLoc loc) {
    if (cam.zoom <= 0.0) mn_camera2d_bad_zoom(cam.zoom, loc);
    return mn_camera2d_world_x_raw(cam, vx, vy, half_w, half_h);
}

static inline double mn_camera2d_world_y(MnCamera2D cam, double vx, double vy,
                                         double half_w, double half_h, MnLoc loc) {
    if (cam.zoom <= 0.0) mn_camera2d_bad_zoom(cam.zoom, loc);
    return mn_camera2d_world_y_raw(cam, vx, vy, half_w, half_h);
}

static inline double mn_camera2d_view_x(MnCamera2D cam, double wx, double wy,
                                        double half_w, double half_h, MnLoc loc) {
    if (cam.zoom <= 0.0) mn_camera2d_bad_zoom(cam.zoom, loc);
    return mn_camera2d_view_x_raw(cam, wx, wy, half_w, half_h);
}

static inline double mn_camera2d_view_y(MnCamera2D cam, double wx, double wy,
                                        double half_w, double half_h, MnLoc loc) {
    if (cam.zoom <= 0.0) mn_camera2d_bad_zoom(cam.zoom, loc);
    return mn_camera2d_view_y_raw(cam, wx, wy, half_w, half_h);
}

/* Conversions for stores into compact integer fields and elements: a
 * run-time error when the value does not fit. */
#define MN_DEFINE_NARROW(name, ctype, lo, hi, label)                          \
    static inline ctype name(int64_t value, MnLoc loc) {                       \
        if (value < (lo) || value > (hi)) mn_range_failed(value, label, loc);  \
        return (ctype)value;                                                   \
    }
MN_DEFINE_NARROW(mn_to_int8, int8_t, INT8_MIN, INT8_MAX, "Int8")
MN_DEFINE_NARROW(mn_to_int16, int16_t, INT16_MIN, INT16_MAX, "Int16")
MN_DEFINE_NARROW(mn_to_int32, int32_t, INT32_MIN, INT32_MAX, "Int32")
MN_DEFINE_NARROW(mn_to_uint8, uint8_t, 0, UINT8_MAX, "UInt8")
MN_DEFINE_NARROW(mn_to_uint16, uint16_t, 0, UINT16_MAX, "UInt16")
MN_DEFINE_NARROW(mn_to_uint32, uint32_t, 0, UINT32_MAX, "UInt32")
#undef MN_DEFINE_NARROW

/* ---- Random numbers, time ---------------------------------------------------- */

/* xoshiro256** seeded through splitmix64. The default seed is fixed, so a
 * program that never seeds produces the same numbers every run. */
double mn_rand(void);                      /* in [0, 1) */
int64_t mn_rand_int(int64_t n, MnLoc loc); /* in [0, n); n must be positive */
void mn_srand(int64_t seed);
void mn_srand_clock(void);

/* Real seconds since the program started. */
double mn_clock(void);
/* Flushes standard output, then pauses for that many real seconds;
 * returns at once for zero or less. */
void mn_sleep(double seconds);

/* ---- The window -------------------------------------------------------------- */

/*
 * A program that names `Window`, `WindowResized`, `WindowClosed`,
 * `Keyboard`, `Mouse`, `KeyPressed`, `KeyReleased`, `MousePressed`,
 * `MouseReleased`, `WindowFocused`, `WindowUnfocused` or `Draw` has a
 * window. It is compiled with MN_WINDOW, and before mn_start it sets
 * mn_window_program to a description of the `Window` and `Mouse`
 * resources and the eight events. Generated code lays them out as the
 * structs below and asserts that it does.
 *
 * The resources belong to generated code: it gives the fields their
 * defaults after mn_start and assigns `background`. The runtime assigns
 * the other fields of `Window` in mn_window_open and when a tick begins,
 * and those of `Mouse` when a tick begins, and at no other time.
 *
 * When a tick begins, the keys and buttons pressed and released and the
 * wheel's sums are cleared, whether a window is open or not, and then the
 * commands are carried out, as "Driving" says. When a window is open, the
 * tick then does this before the first system runs: unless it is driven,
 * it waits for the tick's time; takes what happened to the window since the
 * last tick began; when a size changed, assigns the four sizes and emits
 * one WindowResized; applies what happened to the keyboard, the mouse and
 * the focus, in order, emitting their events; assigns the fields of
 * `Mouse` and `focused`; and when the window was closed, releases what is
 * held, sets `open` and `focused` to false, emits WindowClosed and calls
 * mn_stop. When the tick has ended, the window shows the frame of that
 * tick.
 *
 * mn_finish and mn_exit close the window, after the commands of "Driving".
 *
 * ---- Driving ----
 *
 * Every program reads MIDNIGHT_DRIVE when mn_start runs. When it names a
 * file, a driven program runs no tick that a command did not let run:
 * before each tick begins, window open or not, the runtime carries out
 * commands until one lets the tick run, and when they have run out the
 * ticks run freely, an open window closing as by `close`, and one opened
 * later in its first tick. mn_finish and mn_exit first answer a pending
 * `tick` and carry out the commands up to the next one. Commands are
 * carried out only between ticks, on the thread that runs them. The
 * window's commands need `win.open`; without a window they stop the
 * program. A run-time error or a command error ends the program at once.
 */

/* The largest width and height of a frame, in pixels. */
#define MN_WINDOW_LARGEST 8192

/* The variants of `Key`, in order, each with the USB usage number of its
 * key, which is also SDL's scancode for it. */
#define MN_KEYS(X) \
    X(A, 4) \
    X(B, 5) \
    X(C, 6) \
    X(D, 7) \
    X(E, 8) \
    X(F, 9) \
    X(G, 10) \
    X(H, 11) \
    X(I, 12) \
    X(J, 13) \
    X(K, 14) \
    X(L, 15) \
    X(M, 16) \
    X(N, 17) \
    X(O, 18) \
    X(P, 19) \
    X(Q, 20) \
    X(R, 21) \
    X(S, 22) \
    X(T, 23) \
    X(U, 24) \
    X(V, 25) \
    X(W, 26) \
    X(X, 27) \
    X(Y, 28) \
    X(Z, 29) \
    X(Digit1, 30) \
    X(Digit2, 31) \
    X(Digit3, 32) \
    X(Digit4, 33) \
    X(Digit5, 34) \
    X(Digit6, 35) \
    X(Digit7, 36) \
    X(Digit8, 37) \
    X(Digit9, 38) \
    X(Digit0, 39) \
    X(Enter, 40) \
    X(Escape, 41) \
    X(Backspace, 42) \
    X(Tab, 43) \
    X(Space, 44) \
    X(Minus, 45) \
    X(Equal, 46) \
    X(BracketLeft, 47) \
    X(BracketRight, 48) \
    X(Backslash, 49) \
    X(Semicolon, 51) \
    X(Quote, 52) \
    X(Backquote, 53) \
    X(Comma, 54) \
    X(Period, 55) \
    X(Slash, 56) \
    X(CapsLock, 57) \
    X(F1, 58) \
    X(F2, 59) \
    X(F3, 60) \
    X(F4, 61) \
    X(F5, 62) \
    X(F6, 63) \
    X(F7, 64) \
    X(F8, 65) \
    X(F9, 66) \
    X(F10, 67) \
    X(F11, 68) \
    X(F12, 69) \
    X(PrintScreen, 70) \
    X(ScrollLock, 71) \
    X(Pause, 72) \
    X(Insert, 73) \
    X(Home, 74) \
    X(PageUp, 75) \
    X(Delete, 76) \
    X(End, 77) \
    X(PageDown, 78) \
    X(ArrowRight, 79) \
    X(ArrowLeft, 80) \
    X(ArrowDown, 81) \
    X(ArrowUp, 82) \
    X(NumLock, 83) \
    X(NumpadDivide, 84) \
    X(NumpadMultiply, 85) \
    X(NumpadSubtract, 86) \
    X(NumpadAdd, 87) \
    X(NumpadEnter, 88) \
    X(Numpad1, 89) \
    X(Numpad2, 90) \
    X(Numpad3, 91) \
    X(Numpad4, 92) \
    X(Numpad5, 93) \
    X(Numpad6, 94) \
    X(Numpad7, 95) \
    X(Numpad8, 96) \
    X(Numpad9, 97) \
    X(Numpad0, 98) \
    X(NumpadDecimal, 99) \
    X(IntlBackslash, 100) \
    X(ContextMenu, 101) \
    X(ControlLeft, 224) \
    X(ShiftLeft, 225) \
    X(AltLeft, 226) \
    X(MetaLeft, 227) \
    X(ControlRight, 228) \
    X(ShiftRight, 229) \
    X(AltRight, 230) \
    X(MetaRight, 231)

#define MN_KEY_COUNT 105

/* The variants of `MouseButton`, in order, each with SDL's number for the
 * button. */
#define MN_MOUSE_BUTTONS(X) \
    X(Left, 1) \
    X(Middle, 2) \
    X(Right, 3) \
    X(Back, 4) \
    X(Forward, 5)

#define MN_MOUSE_BUTTON_COUNT 5

typedef struct MnColor {
    uint8_t r;
    uint8_t g;
    uint8_t b;
    uint8_t a;
} MnColor;

typedef enum MnFilter {
    MN_FILTER_CRISP = 0,
    MN_FILTER_PIXEL = 1,
    MN_FILTER_SMOOTH = 2,
} MnFilter;

#define MN_FILTER_COUNT 3
#define MN_FILTER_DEFAULT 255u

/* How a render system's draws reach the frame: the variants of `Blend`.
 * MN_BLEND_ADD draws add light, laid onto the frame at the end of their
 * layer. */
typedef enum MnBlend {
    MN_BLEND_OVER = 0,
    MN_BLEND_ADD = 1,
} MnBlend;

typedef struct MnViewState {
    int64_t layer;
    MnCamera2D camera;
    bool has_camera;
    uint8_t filter;
    uint8_t blend;
} MnViewState;

typedef enum MnViewMode {
    MN_VIEW_WINDOW = 0,
    MN_VIEW_FIT = 1,
    MN_VIEW_INTEGER = 2,
    MN_VIEW_EXPAND = 3,
} MnViewMode;

typedef struct MnWindow {
    int64_t width;
    int64_t height;
    int64_t pixel_width;
    int64_t pixel_height;
    MnColor background;
    bool open;
    bool focused;
    bool resizable;
} MnWindow;

typedef struct MnView {
    double width;
    double height;
    double scale;
    MnColor letterbox;
    uint8_t filter;
} MnView;

typedef struct MnWindowResized {
    int64_t width;
    int64_t height;
    int64_t pixel_width;
    int64_t pixel_height;
} MnWindowResized;

typedef struct MnMouse {
    double x;
    double y;
    double wheel_x;
    double wheel_y;
    bool inside;
} MnMouse;

/* KeyPressed and KeyReleased. `key` is the variant's number. */
typedef struct MnKeyEvent {
    uint8_t key;
} MnKeyEvent;

/* MousePressed and MouseReleased. `button` is the variant's number. */
typedef struct MnButtonEvent {
    double x;
    double y;
    uint8_t button;
} MnButtonEvent;

typedef struct MnWindowProgram {
    MnWindow *window;
    MnMouse *mouse;
    MnView *view;
    uint32_t resized;        /* the id of WindowResized */
    uint32_t closed;         /* the id of WindowClosed */
    uint32_t key_pressed;    /* the id of KeyPressed */
    uint32_t key_released;   /* the id of KeyReleased */
    uint32_t mouse_pressed;  /* the id of MousePressed */
    uint32_t mouse_released; /* the id of MouseReleased */
    uint32_t focused;        /* the id of WindowFocused */
    uint32_t unfocused;      /* the id of WindowUnfocused */
} MnWindowProgram;

/* Set by generated code before mn_start in a program with a window. */
extern const MnWindowProgram *mn_window_program;

/* `Window.open(title, width, height[, resizable: Bool])`: the run-time errors
 * listed at the top, and those of World.tick for a tick in progress and an
 * `every`. */
void mn_window_open(MnString title, int64_t width, int64_t height,
                    bool resizable, MnLoc loc);

/* `View.fit(w, h)`, `View.integer(w, h)`, `View.expand(w, h)`, and `View.reset`. */
void mn_view_set(MnViewMode mode, int64_t width, int64_t height, MnLoc loc);
void mn_view_reset(void);

/* Sets the active render state for subsequent draws of the current render
 * system. `filter == MN_FILTER_DEFAULT` inherits the current `View.filter`.
 * The blend is MN_BLEND_OVER. */
void mn_window_render_state(int64_t layer, bool has_camera, MnCamera2D camera,
                            uint8_t filter);

/* Sets the blend of the active render state, after mn_window_render_state:
 * called by a render system whose `blend:` is `Blend::Add` with
 * MN_BLEND_ADD. */
void mn_window_render_blend(MnBlend blend);

/* `Keyboard.down?`, `Keyboard.pressed?` and `Keyboard.released?` of the
 * key with that number, and the same of `Mouse` for a button. They read
 * what was set when the tick began, which does not change during a tick;
 * code in a piece may call them (see "Several threads"). A number that is
 * not a variant's gives false. */
bool mn_key_down(uint32_t key);
bool mn_key_pressed(uint32_t key);
bool mn_key_released(uint32_t key);
bool mn_button_down(uint32_t button);
bool mn_button_pressed(uint32_t button);
bool mn_button_released(uint32_t button);

/* ---- Images ------------------------------------------------------------------ */

/* An image value: 8 bytes. All-zero is the empty image `Image()`.
 * `head` holds the declaration number (1 to 65535, 0 for empty) in its low
 * 16 bits, bit 16 for flip_x, bit 17 for flip_y and bit 18 for swap, the
 * rest zero.
 * `frame` holds the frame number from 0 (0 for a single image or empty). */
typedef struct MnImage {
    uint32_t head;
    uint32_t frame;
} MnImage;

#define MN_IMAGE_ID_MASK 0xffffu
#define MN_IMAGE_FLIP_X (1u << 16)
#define MN_IMAGE_FLIP_Y (1u << 17)
#define MN_IMAGE_SWAP (1u << 18)
#define MN_IMAGE_EMPTY ((MnImage){0, 0})

typedef struct MnImageDecl {
    const char *name;
    uint32_t width;
    uint32_t height;
    uint32_t cell_width;
    uint32_t cell_height;
    uint32_t columns;
    uint32_t frames;
    uint32_t offset;
    bool sheet;
} MnImageDecl;

/* Set by generated code before mn_start in a program that declares images. */
extern const MnImageDecl *mn_images;
extern uint32_t mn_image_count;

static inline MnImage mn_image_flip_x(MnImage img) {
    if ((img.head & MN_IMAGE_ID_MASK) == 0) return img;
    img.head ^= MN_IMAGE_FLIP_X;
    return img;
}

static inline MnImage mn_image_flip_y(MnImage img) {
    if ((img.head & MN_IMAGE_ID_MASK) == 0) return img;
    img.head ^= MN_IMAGE_FLIP_Y;
    return img;
}

static inline MnImage mn_image_turn_cw(MnImage img) {
    if ((img.head & MN_IMAGE_ID_MASK) == 0) return img;
    uint32_t o = (img.head >> 16) & 7u;
    uint32_t fx = o & 1u;
    uint32_t fy = (o >> 1) & 1u;
    uint32_t sw = (o >> 2) & 1u;
    uint32_t no = (fy ^ 1u) | (fx << 1) | ((sw ^ 1u) << 2);
    img.head = (img.head & MN_IMAGE_ID_MASK) | (no << 16);
    return img;
}

static inline MnImage mn_image_turn_ccw(MnImage img) {
    if ((img.head & MN_IMAGE_ID_MASK) == 0) return img;
    uint32_t o = (img.head >> 16) & 7u;
    uint32_t fx = o & 1u;
    uint32_t fy = (o >> 1) & 1u;
    uint32_t sw = (o >> 2) & 1u;
    uint32_t no = fy | ((fx ^ 1u) << 1) | ((sw ^ 1u) << 2);
    img.head = (img.head & MN_IMAGE_ID_MASK) | (no << 16);
    return img;
}

static inline MnImage mn_image_turn_180(MnImage img) {
    if ((img.head & MN_IMAGE_ID_MASK) == 0) return img;
    img.head ^= MN_IMAGE_FLIP_X | MN_IMAGE_FLIP_Y;
    return img;
}

static inline bool mn_image_eq(MnImage a, MnImage b) {
    return a.head == b.head && a.frame == b.frame;
}

static inline int64_t mn_image_width(MnImage img) {
    uint32_t id = img.head & MN_IMAGE_ID_MASK;
    if (id == 0 || id > mn_image_count) return 0;
    const MnImageDecl *d = &mn_images[id - 1];
    return (int64_t)((img.head & MN_IMAGE_SWAP) != 0 ? d->cell_height : d->cell_width);
}

static inline int64_t mn_image_height(MnImage img) {
    uint32_t id = img.head & MN_IMAGE_ID_MASK;
    if (id == 0 || id > mn_image_count) return 0;
    const MnImageDecl *d = &mn_images[id - 1];
    return (int64_t)((img.head & MN_IMAGE_SWAP) != 0 ? d->cell_width : d->cell_height);
}

_Noreturn void mn_sheet_index_failed(int64_t index, const char *name,
                                     uint32_t frames, MnLoc loc)
    __attribute__((cold));

/* Checks a sheet frame index and returns the image value. A negative index
 * counts from the end. */
static inline MnImage mn_sheet_frame(uint32_t decl, int64_t index,
                                     const char *name, uint32_t frames,
                                     MnLoc loc) {
    int64_t count = (int64_t)frames;
    int64_t f = index < 0 ? index + count : index;
    if (f < 0 || f >= count) mn_sheet_index_failed(index, name, frames, loc);
    return (MnImage){decl, (uint32_t)f};
}

void mn_sb_image(MnBuilder *sb, MnImage img);
MnString mn_to_s_image(MnImage img);
void mn_out_image(MnImage img);
void mn_json_image(MnBuilder *b, MnImage img);

/* ---- Drawing ----------------------------------------------------------------- */

/*
 * A program that has a draw statement has a window. A draw is a record of
 * 32 bytes, MnDraw: its kind, the shape's numbers in the order of the
 * statement's arguments, each rounded to the nearest 32-bit float, unused
 * ones zero, and the four bytes of its color. All-zero bytes are a draw of
 * nothing. Generated code asserts the layout.
 *
 * While a window is open, the runtime keeps every draw since the last
 * frame, in the order the draws were made. When a tick ends, those draws
 * become the frame's, with the window's size and background as they are
 * then, and a new list begins; mn_window_open begins a new list and makes
 * a frame of the background alone. While no window is open no draw is
 * kept.
 *
 * A GPU block may draw: `draws` in its MnGpuBlock is the number of its
 * draw statements, and each run has a record for each, used or not. The
 * record of row `r` and draw statement `s` is record `r * draws + s` of
 * the block's records for the table. A run first stores kind 0 in each of
 * its records, so a draw the run does not reach is a draw of nothing. Its
 * records, in the order of the query's tables and rows, take the place in
 * the frame that the draws of an ordinary `each` would. A GPU block never
 * draws text.
 *
 * A draw of text, of kind MN_DRAW_TEXT, holds x, y and size in n[0] to
 * n[2], and in the bytes of n[3] and n[4] two uint32_t: the offset and the
 * length of its string's bytes in the bytes of the list of draws it
 * belongs to; n[5] is zero. The list owns those bytes: they are copied
 * when the draw is made, cleared and swapped with the records, and a frame
 * has them beside its spans.
 *
 * A draw of an image, of kind MN_DRAW_IMAGE, holds x, y and scale in n[0]
 * to n[2], and in the bytes of n[3] and n[4] the image's two words (head
 * and frame, each a uint32_t); n[5] is zero.
 *
 * A draw of a rotated image, of kind MN_DRAW_IMAGE_ROTATED, holds x, y and
 * scale in n[0] to n[2], image.head and image.frame as u32 bits in n[3]
 * and n[4], and angle in n[5].
 *
 * A draw of a rotated rectangle, of kind MN_DRAW_RECT_ROTATED, holds x, y,
 * width and height in n[0] to n[3], angle in n[4], and zero in n[5].
 *
 * A draw of an ellipse, of kind MN_DRAW_ELLIPSE, holds x, y, rx and ry in
 * n[0] to n[3] and zero in n[4] and n[5]; one with `angle:`, of kind
 * MN_DRAW_ELLIPSE_ROTATED, holds its angle in n[4]. A tapered line, of kind
 * MN_DRAW_LINE_TAPERED, holds x1, y1, x2, y2, width and end_width in n[0]
 * to n[5].
 *
 * The kind word. Its low 8 bits (MN_DRAW_KIND) are the kind; bits 8 and 9
 * (MN_DRAW_PAINT) are the paint: 0 the record's color, 1 Gradient.down, 2
 * Gradient.right, 3 Gradient.out; bits 10 to 31 are zero. Whatever reads
 * a kind word masks it. A gradient's first color is the record's color.
 * Its second is the four bytes of n[5] for a rectangle, a rotated
 * rectangle, a circle, a line and an ellipse, whose n[5] holds no number;
 * a triangle and a tapered line keep it as the color of a second record,
 * of kind MN_DRAW_MORE, with all-zero numbers: the continuation. A
 * continuation always directly follows the record it continues, its head,
 * and is never a draw of its own; whatever moves records keeps the two
 * together and in order. The second stop is four bytes, never a number.
 *
 * A GPU block keeps two records for a draw statement that takes a
 * continuation: the head in the statement's first and the continuation in
 * its second, and its `draws` counts both.
 */

#define MN_DRAW_KIND 0xffu
#define MN_DRAW_PAINT_SHIFT 8u
#define MN_DRAW_PAINT 0x300u

enum {
    MN_DRAW_NOTHING,
    MN_DRAW_RECT,     /* x, y, width, height */
    MN_DRAW_CIRCLE,   /* x, y, radius */
    MN_DRAW_LINE,     /* x1, y1, x2, y2, width */
    MN_DRAW_TRIANGLE, /* x1, y1, x2, y2, x3, y3 */
    MN_DRAW_TEXT,     /* x, y, size, then where its text is (below) */
    /* 6 is reserved for the renderer's own glyph record. */
    MN_DRAW_IMAGE = 7,         /* x, y, scale, then image.head and image.frame as u32 bits */
    MN_DRAW_IMAGE_ROTATED = 8, /* x, y, scale, image.head and image.frame as u32 bits, angle */
    MN_DRAW_RECT_ROTATED = 9,  /* x, y, width, height, angle */
    MN_DRAW_ELLIPSE = 10,         /* x, y, rx, ry */
    MN_DRAW_ELLIPSE_ROTATED = 11, /* x, y, rx, ry, angle */
    MN_DRAW_LINE_TAPERED = 12,    /* x1, y1, x2, y2, width, end_width */
    MN_DRAW_MORE = 13,            /* zeros; the second stop as its color */
};

typedef struct MnDraw {
    uint32_t kind;
    float n[6];
    MnColor color;
} MnDraw;

/* The record of a draw, all zeros, for generated code to fill at once once
 * it has evaluated the draw's arguments. While no window is open it is a
 * record that belongs to the calling thread and that nothing reads. Code in
 * a piece may call it (see "Several threads"); the draw is then kept with
 * the piece. `mn_draw_z` attaches an explicit `z:` sort key.
 *
 * mn_draw_next up to mn_draw_end are records the runtime has reserved at
 * the end of the frame's list for the calling thread, equal when there are
 * none; only the runtime sets them, and never while the thread runs a
 * piece. mn_draw_more makes the draw when none is left. */
extern _Thread_local MnDraw *mn_draw_next;
extern _Thread_local MnDraw *mn_draw_end;
MnDraw *mn_draw_more(void);
static inline MnDraw *mn_draw(void) {
    MnDraw *record = mn_draw_next;
    if (record == mn_draw_end) return mn_draw_more();
    mn_draw_next = record + 1;
    memset(record, 0, sizeof *record);
    return record;
}
MnDraw *mn_draw_z(float z);

/* Two consecutive records, all zeros, for a draw and its continuation, as
 * mn_draw and mn_draw_z make one. Code in a piece may call them. */
MnDraw *mn_draw2(void);
MnDraw *mn_draw2_z(float z);

/* Makes a draw of text, copying the bytes of `text`. While no window is
 * open it keeps nothing. Never called in a piece (see "Several threads"):
 * a debug build stops if it is. A frame whose text would not fit in
 * 2^32 - 1 bytes stops the program as out of memory. */
void mn_draw_text(float x, float y, MnString text, float size, MnColor color);
void mn_draw_text_z(float x, float y, MnString text, float size, MnColor color,
                    float z);

/* Makes a draw of an image. While no window is open it keeps nothing. Code
 * in a piece may call it (see "Several threads"); the draw is then kept
 * with the piece. */
void mn_draw_image(float x, float y, MnImage image, float scale, MnColor color);
void mn_draw_image_z(float x, float y, MnImage image, float scale, MnColor color,
                     float z);

/* Makes a draw of a rotated image. While no window is open it keeps
 * nothing. Code in a piece may call it (see "Several threads"); the draw
 * is then kept with the piece. */
void mn_draw_image_angle(float x, float y, MnImage image, float scale, MnColor color,
                         float angle);
void mn_draw_image_angle_z(float x, float y, MnImage image, float scale,
                           MnColor color, float angle, float z);

/* Makes a draw of a rotated rectangle. While no window is open it keeps
 * nothing. Code in a piece may call it (see "Several threads"); the draw
 * is then kept with the piece. */
void mn_draw_rect_angle(float x, float y, float width, float height, MnColor color,
                        float angle);
void mn_draw_rect_angle_z(float x, float y, float width, float height,
                          MnColor color, float angle, float z);

/* ---- GPU systems ------------------------------------------------------------- */

/*
 * A GPU block is one `each` of a `gpu system`. Generated code describes
 * each block with a static MnGpuBlock and runs it with mn_gpu_run. The
 * runtime runs the block's shader when a device is in use and the block
 * fits it, and calls the block's C implementation otherwise. Both mean the
 * same thing:
 *
 * - The block runs once for every row of every table its outer query
 *   matches. A run reads and writes its own row of the outer columns.
 * - The nested query is read from a snapshot: for each inner column, the
 *   rows of every table the nested query matches, one table after another
 *   in the query's table order, as they were when mn_gpu_run was called.
 * - The uniform words are fixed when mn_gpu_run is called.
 * - A failing operation records its site and the run goes on. When every
 *   run has finished, mn_gpu_run reports the lowest site recorded, as a
 *   run-time error.
 *
 * When the runtime calls the C implementation, it may divide the rows into
 * pieces and run the pieces on several threads at once (see "Several
 * threads"). The result is the same for every division.
 *
 * Uniform words. A block's uniform data is `uniform_words` 32-bit words,
 * at least MN_GPU_HEADER_WORDS. The runtime fills the header and the
 * block's `fill` writes the rest:
 *
 *     word 0  u32  rows of the table being run, for the shader
 *     word 1  u32  rows of the snapshot (0 without a nested query)
 *     word 2  u32  seed: the low 32 bits of the seed last given to srand,
 *                  exclusive-or the high 32 bits
 *     word 3  u32  the block's `id`
 *     word 4  i32  Time.tick, wrapped to 32 bits
 *     word 5  f32  Time.dt
 *     word 6  f32  Time.elapsed
 *     word 7  f32  Time.alpha (in render systems; 0.0 in simulation systems)
 *
 * From word MN_GPU_HEADER_WORDS the layout belongs to generated code, and
 * a program has one, the same for every block, so that a function several
 * blocks call reads the same words in each. Every constant and resource
 * field that GPU code reads has its words there, in the order they are
 * first read. A block's `fill` writes the ones the block reads, and its
 * `uniform_words` ends after the last of them. A constant whose value the
 * compiler knows is a literal in the code and has no word.
 *
 * The shader. `wgsl` is one module with the compute entry point `main`,
 * `@workgroup_size(64)`. The run for row
 *
 *     global_invocation_id.x + global_invocation_id.y * MN_GPU_ROW_SPAN
 *
 * does nothing when that is not below word 0. Its bindings, all in group
 * 0, are numbered in this order:
 *
 *     the uniform words          var<uniform>, a struct of 32-bit scalars
 *     each outer column          var<storage, read_write> array<u32> when
 *                                `write`, var<storage, read> otherwise
 *     each inner column          var<storage, read> array<u32>
 *     the error word             var<storage, read_write> atomic<u32>, only
 *                                when `fallible`
 *     two zeros                  var<storage, read> array<u32, 2>, only
 *                                when `strict`
 *
 * A column buffer holds the column's bytes exactly as CPU memory does,
 * padded with zeros to a whole number of words. The shader lowers the
 * error word to a site with atomicMin; it starts at UINT32_MAX.
 */

/* In place of a component id: the handles of the rows (MnEntity, 8 bytes). */
#define MN_GPU_ENTITIES UINT32_MAX
#define MN_GPU_HEADER_WORDS 8
#define MN_GPU_ROW_SPAN (65535u * 64u)

typedef struct MnGpuColumn {
    uint32_t component; /* a component id, or MN_GPU_ENTITIES */
    uint32_t size;      /* bytes per row; a multiple of 4 when `write` */
    bool write;         /* outer columns only */
    /* Outer columns only, and then `write` too: every run assigns the whole
     * component before it reads it, so the values the column held before
     * are never used. */
    bool overwrite;
} MnGpuColumn;

/* An operation that can fail. A program's sites are in source order, so
 * the lowest index is the earliest in the source. */
typedef struct MnGpuSite {
    MnLoc loc;
    const char *message; /* "division by zero" */
} MnGpuSite;

/* What the C implementation of a block is given: some rows of one table.
 * Several threads may run rows of a block at once, each call with a
 * MnGpuRun and an error word of its own. Word 0 of `uniform` says nothing
 * here. */
typedef struct MnGpuRun {
    const uint32_t *uniform;
    /* One array per outer column, in order: the table's own. */
    void *const *outer;
    /* One array per inner column, in order: the snapshot. */
    const void *const *inner;
    /* Lower it to the site of a failing operation. */
    uint32_t *error;
    /* The rows to run: `first` up to `end`, not included. */
    uint32_t first;
    uint32_t end;
    /* When the block draws: the records of the table, row 0 first (see
     * "Drawing"). The rows to run write theirs. */
    MnDraw *records;
} MnGpuRun;

typedef struct MnGpuBlock {
    const char *system; /* the system's name, for messages */
    uint32_t every;     /* which `every` of the system, from 1 */
    uint32_t id;        /* unique in the program */
    MnQuery *outer;
    const MnGpuColumn *outer_columns; /* no component twice */
    uint32_t outer_count;
    MnQuery *inner; /* NULL without a nested query */
    const MnGpuColumn *inner_columns;
    uint32_t inner_count;
    uint32_t uniform_words;
    /* Writes words MN_GPU_HEADER_WORDS and up. NULL when there are none. */
    void (*fill)(uint32_t *words);
    /* Runs the rows `first` up to `end` of one table. It reads the uniform
     * words, the snapshot and its own rows, writes its own rows, their
     * records and the error word it is given, and calls nothing in the
     * runtime but
     * mn_strict_enter and mn_strict_leave. */
    void (*cpu)(const MnGpuRun *run);
    /* An estimate of the work of one run, in operations: `weight`, plus
     * `inner_weight` for each row of the snapshot. `weight` is at least
     * 1. */
    uint64_t weight;
    uint64_t inner_weight;
    /* Where the `each` is, for messages. */
    MnLoc loc;
    const char *wgsl;
    bool fallible;
    /* The program's sites. NULL unless `fallible`. */
    const MnGpuSite *sites;
    /* A block of a strict GPU system. */
    bool strict;
    /* The number of its draw statements (see "Drawing"). */
    uint32_t draws;
    /* Runtime-private. Initialize to NULL. */
    void *state;
} MnGpuBlock;

void mn_gpu_run(MnGpuBlock *block);

/* The C implementation of a strict block calls mn_strict_enter before its
 * first row and mn_strict_leave with what it returned after its last. In
 * between, the CPU counts a subnormal operand of a floating-point operation
 * as zero and gives zero with its sign for a result below the smallest
 * normal number; mn_strict_leave restores the state from before. Defined
 * for x86-64 and AArch64. */
#if defined(__x86_64__)
#include <xmmintrin.h>
static inline uint64_t mn_strict_enter(void) {
    unsigned int saved = _mm_getcsr();
    _mm_setcsr(saved | 0x8040u); /* flush to zero (bit 15), denormals are zero (bit 6) */
    return saved;
}
static inline void mn_strict_leave(uint64_t saved) {
    _mm_setcsr((unsigned int)saved);
}
#elif defined(__aarch64__)
static inline uint64_t mn_strict_enter(void) {
    uint64_t saved;
    __asm__ volatile("mrs %0, fpcr" : "=r"(saved));
    uint64_t strict = saved | (UINT64_C(1) << 24); /* FZ */
    __asm__ volatile("msr fpcr, %0" : : "r"(strict) : "memory");
    return saved;
}
static inline void mn_strict_leave(uint64_t saved) {
    __asm__ volatile("msr fpcr, %0" : : "r"(saved) : "memory");
}
#endif

/* The strict check of a program with a strict GPU system: strict code the
 * runtime runs on the device and on the CPU when it opens the device. When
 * the two give different bits, or the device cannot run it, every strict
 * block runs on the CPU, and the `info` line after the device's says so.
 *
 * `inputs` holds `rows` rows of three words. `cpu` writes `results` words
 * per row to `out`, row after row. `wgsl` is one module with the compute
 * entry point `main`, `@workgroup_size(64)`, that does the same: the run
 * for row global_invocation_id.x, when that is below `rows`, writes the
 * row's words. Its bindings, all in group 0, are
 *
 *     0  the inputs   var<storage, read> array<u32>
 *     1  the results  var<storage, read_write> array<u32>
 *     2  two zeros    var<storage, read> array<u32, 2>
 */
typedef struct MnGpuCheck {
    const char *wgsl;
    const uint32_t *inputs;
    uint32_t rows;
    uint32_t results;
    void (*cpu)(const uint32_t *inputs, uint32_t *out);
} MnGpuCheck;

/* Set by generated code before mn_start in a program with a strict GPU
 * system; NULL otherwise. */
extern const MnGpuCheck *mn_gpu_check;

/* Hands the GPU work recorded so far to the device without waiting for
 * it. Generated code calls it after the last block of a GPU system that an
 * ordinary system follows in the tick, so that the device works while the
 * ordinary system runs. */
void mn_gpu_submit(void);

/* True exactly while the GPU copy of some component column, of any table,
 * is current, alone or together with the CPU copy. A GPU copy that is no
 * longer current does not count, and neither does the copy of a table's
 * handles (MN_GPU_ENTITIES). Always false when no device is in use. */
extern bool mn_gpu_active;

/* True exactly while the GPU copy of some component column, of any table,
 * is the only current one. Always false when mn_gpu_active is. */
extern bool mn_gpu_only;

/* How an ordinary `each` uses the column of a component that some GPU
 * block names. */
enum {
    MN_USE_READ,      /* the body reads the parameter and never assigns it */
    MN_USE_ASSIGN,    /* the body can assign through the parameter */
    MN_USE_OVERWRITE, /* every run assigns the whole component before it
                         reads it, and the loop visits every row */
};

typedef struct MnUse {
    uint32_t component;
    uint32_t use;
} MnUse;

/* Makes the CPU copy of each listed column current in every table of the
 * query that has rows, bringing back what it lacks with one wait for the
 * device at most; for MN_USE_OVERWRITE it makes the CPU copy the only
 * current one and brings nothing back. Generated code calls it before the
 * table loop of an ordinary `each`, listing each term whose component some
 * GPU block names and whose parameter the body uses: when mn_gpu_only is
 * true, or, if any use is MN_USE_OVERWRITE, when mn_gpu_active is. */
void mn_gpu_use(MnQuery *query, const MnUse *uses, uint32_t count);

void mn_gpu_wrote(MnTable *table, uint32_t component);

/* Makes the CPU copy of a column the only current one. Generated code
 * calls it for an MN_USE_ASSIGN term after the rows of each table in which
 * the body assigned through the parameter, and for the table being visited
 * when the loop is left early. */
static inline void mn_wrote(MnTable *table, uint32_t component) {
    if (mn_gpu_active) mn_gpu_wrote(table, component);
}

/* What `e[C]` does with the component. */
enum {
    MN_ROW_READ,  /* reads it */
    MN_ROW_PART,  /* writes part of it: `e[C].f = v`, `e[C].f += v` */
    MN_ROW_WHOLE, /* replaces it: `e[C] = v` */
};

/* Makes the CPU copy of one row of a column current for `use`: brings it
 * back unless CPU memory has it, and for a write marks it to send with the
 * next block that uses the column. When that would cost more than the
 * whole column, the column moves whole instead. */
void mn_gpu_row(MnTable *table, uint32_t row, uint32_t component,
                uint32_t use);

/* mn_get for a component that some GPU block names. */
static inline void *mn_get_synced(MnEntity e, uint32_t component, size_t size,
                                  uint32_t use, MnLoc loc) {
    if ((use == MN_ROW_READ ? mn_gpu_only : mn_gpu_active) && mn_alive(e)) {
        const MnSlot *slot = &mn_world.slots[e.index];
        if (slot->table != MN_NO_TABLE) {
            mn_gpu_row(mn_world.tables[slot->table], slot->row, component, use);
        }
    }
    return mn_get(e, component, size, loc);
}

/* ---- Several threads --------------------------------------------------------- */

/*
 * A program built with MN_THREADS is linked with midnight_pool.c and may
 * run the rows of a loop in pieces, on several threads at once. A piece is
 * a run of consecutive rows in visiting order, the rows of a query being
 * numbered through its tables in order; it may cross from one table into
 * the next. The pieces of a loop are the same for every number of threads.
 *
 * MIDNIGHT_THREADS, read once by mn_start, is a comma-separated list:
 *
 *     1 to 256   the thread count; without it, one thread for each core
 *                the process may run on
 *     small      every piece is one row, every loop of two rows or more
 *                that can be split is, and a thread takes part for each
 *                piece, up to the thread count
 *     reverse    each thread's share of the pieces is run from the last
 *     jitter     each thread yields at random, from a fixed seed, before
 *                each piece
 *     awake      threads never block
 *     info       prints `midnight: threads: N` on standard error, and for
 *                each loop the first time it is split
 *                `midnight: threads: FILE:LINE: R rows in P pieces on T threads`
 *
 * An unknown word is reported on standard error and ignored. With a thread
 * count of 1 no thread is created and no loop is split.
 *
 * What runs in pieces:
 *
 * - The C implementation of a GPU block. It calls nothing here but
 *   mn_strict_enter and mn_strict_leave.
 * - The function of an independent `each` (MnLoop.run), and through it any
 *   function of the program. While pieces run, no other code of the
 *   program does, and the world's tables, slots and queries do not change.
 *   A piece may read anything; it writes only its own rows of the columns
 *   it is given, the sums and flags of its MnPiece, and what it creates
 *   itself. It may call:
 *
 *       mn_alive, mn_has, mn_get, mn_get_failed, mn_column
 *       mn_query_update, mn_query_count, mn_query_rows, mn_entity_count,
 *           for queries listed in the MnLoop, which are up to date
 *       mn_add, mn_remove, mn_despawn, mn_emit, mn_draw, mn_draw_z,
 *           mn_draw2, mn_draw2_z,
 *           mn_draw_image, mn_draw_image_z, mn_draw_image_angle,
 *           mn_draw_image_angle_z, mn_draw_rect_angle and
 *           mn_draw_rect_angle_z, which keep what they are given with the
 *           piece
 *       mn_defer_enter, mn_defer_leave
 *       mn_loop, which then runs the loop as part of the piece
 *       mn_key_down, mn_key_pressed, mn_key_released, mn_button_down,
 *           mn_button_pressed, mn_button_released
 *       mn_image_width, mn_image_height, mn_image_flip_x, mn_image_flip_y,
 *           mn_image_turn_cw, mn_image_turn_ccw, mn_image_turn_180,
 *           mn_image_eq, mn_sheet_frame, mn_sheet_index_failed
 *       the functions under "Numbers", and mn_panic
 *
 *   and nothing else: no mn_spawn, no string or list function, no output,
 *   no random number, no tick, no mn_gpu_use, mn_get_synced or mn_wrote.
 *   A run-time error in a piece ends the piece; the program stops with the
 *   error of the earliest row that fails, as soon as every piece before
 *   that row's has finished.
 */

/* a + b and a * b for weights and row counts: the result, or 2^62 when it
 * would be more. No argument is above 2^62. */
static inline uint64_t mn_work_add(uint64_t a, uint64_t b) {
    uint64_t most = UINT64_C(1) << 62;
    return a + b > most ? most : a + b;
}

static inline uint64_t mn_work_mul(uint64_t a, uint64_t b) {
    uint64_t most = UINT64_C(1) << 62;
    if (a != 0 && b > most / a) return most;
    return a * b > most ? most : a * b;
}

/* The rows of a query that is up to date. */
static inline uint64_t mn_query_rows(const MnQuery *query) {
    uint64_t rows = 0;
    for (uint32_t i = 0; i < query->table_count; i++) {
        rows += query->tables[i]->count;
    }
    return rows;
}

/* The rows the function of an independent `each` is to run: of
 * `table_count` tables in order, from row `first` of the first one up to
 * row `end`, not included, of the last one, and every row of the tables
 * between. A table may have no rows. */
typedef struct MnPiece {
    MnTable *const *tables;
    uint32_t table_count;
    uint32_t first;
    uint32_t end;
    /* One per sum of the loop: the function adds what its rows add. */
    int64_t *sums;
    /* NULL, or MnLoop.wrote_count flags for each of the tables, table
     * after table: the function sets the flag of a term in the tables in
     * which it assigned through the term's parameter. */
    bool *wrote;
} MnPiece;

/* One independent `each`: a query loop no run of which can see what
 * another run does, as the reference defines it. Generated code keeps one
 * static MnLoop per such loop and runs it with mn_loop. */
typedef struct MnLoop {
    /* Runs the rows of a piece, in order. `env` is what mn_loop was
     * given. */
    void (*run)(MnPiece *piece, const void *env);
    MnQuery *query;
    /* An estimate of the work of one run, in operations, from the rows
     * the loop's other queries have now: at least 1, at most 2^62. */
    uint64_t (*weight)(void);
    uint32_t sum_count;
    /* Every other query the function can reach, through nested `each`es,
     * `World.count` and the functions it calls. */
    MnQuery *const *queries;
    uint32_t query_count;
    /* As for mn_gpu_use: the terms whose component some GPU block names
     * and whose parameter the function uses. */
    const MnUse *uses;
    uint32_t use_count;
    /* The components of the MN_USE_ASSIGN terms among them, in the order
     * of their flags in MnPiece.wrote. */
    const uint32_t *wrote;
    uint32_t wrote_count;
    /* Where the `each` is, for messages. */
    MnLoc loc;
    /* Runtime-private. Initialize to false. */
    bool reported;
} MnLoop;

/* Runs an independent `each`: brings its queries up to date, makes the
 * CPU copies of its terms current as mn_gpu_use does, runs every row of
 * the query, sets sums[i] to the total of sum i, reports the tables it
 * assigned in as mn_wrote does, and applies the queued changes when no
 * other `each` is running. What the loop queues, emits and draws is in the
 * order of its rows.
 *
 * The rows run in one piece on the calling thread when the thread count is
 * 1, when the loop has little work, and when it is reached inside another
 * `each` or inside a piece. Otherwise they are divided into pieces that
 * several threads run at once. `env` must stay as it is until mn_loop
 * returns. `sums` may be NULL when the loop has no sum. */
void mn_loop(MnLoop *loop, const void *env, int64_t *sums);

#endif
