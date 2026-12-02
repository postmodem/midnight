/*
 * Internal contracts between the C files of the Midnight runtime.
 * Generated code never includes this header.
 */

#ifndef MIDNIGHT_INTERNAL_H
#define MIDNIGHT_INTERNAL_H

#include "midnight_rt.h"

#ifdef MN_GPU
#include "midnight_gpu.h"
#endif
#ifdef MN_RENDER
#include "midnight_render.h"
#endif
#ifdef MN_WINDOW_SHOW
#include "midnight_window.h"
#endif
#ifdef MN_THREADS
#include "midnight_pool.h"
#endif

#include <stdarg.h>

#define MN_NONE UINT32_MAX
#define MN_MAYBE_UNUSED __attribute__((unused))

/* The most bytes of a text form. */
enum { MN_INT_TEXT = 20, MN_FLOAT_TEXT = 32, MN_ENTITY_TEXT = 32 };

/* ---- Core runtime (midnight_rt.c) ---------------------------------------- */

/* MIDNIGHT_FORMAT=json: every line on standard error is one JSON object. */
extern bool mn_json_lines;

/* The bytes the program has written to standard output. */
extern int64_t mn_stdout_bytes;

/* Word 2 of the uniform data of every GPU block. */
extern uint32_t mn_gpu_seed;

_Noreturn void mn_leave(int status);
_Noreturn void mn_out_of_memory(void);
_Noreturn void mn_device_fail(bool window, const char *format, va_list args);

void *mn_malloc(size_t size);
void *mn_calloc(size_t count, size_t size);
void *mn_realloc(void *memory, size_t size);
size_t mn_mul(size_t a, size_t b);

/* Lines and JSON helpers on standard error. */
void mn_say(const char *bytes, size_t len);
char *mn_vformat(const char *format, va_list args);
void mn_say_text(const char *format, ...) __attribute__((format(printf, 1, 2)));
void mn_say_unknown_word(const char *variable, const char *word, size_t len);

void mn_j_lit(MnBuilder *b, const char *text);
void mn_j_begin(MnBuilder *b, const char *kind);
void mn_j_key(MnBuilder *b, const char *key);
void mn_j_str(MnBuilder *b, const char *key, const char *text);
void mn_j_int(MnBuilder *b, const char *key, int64_t value);
void mn_j_bool(MnBuilder *b, const char *key, bool value);
void mn_j_say(MnBuilder *b);

/* Text forms and builder helpers. */
int mn_format_number(double value, bool single, char *out);
void mn_sb_quoted_bytes(MnBuilder *sb, const char *bytes, int64_t len);

/* ECS queue and event helpers used when joining split loops. */
unsigned char *mn_commands_extend(size_t need);
void *mn_events_extend(uint32_t event, uint64_t more);

/* The index of the table that holds row `row`, where `starts` has the
 * number of each table's first row, ascending, and then the number of
 * rows in all. */
static inline uint32_t mn_table_of_row(const uint64_t *starts, uint32_t tables,
                                       uint64_t row) {
    uint32_t low = 0;
    uint32_t high = tables;
    while (high - low > 1) {
        uint32_t middle = low + (high - low) / 2;
        if (starts[middle] <= row) {
            low = middle;
        } else {
            high = middle;
        }
    }
    return low;
}

/* ---- Driving (midnight_drive.c) ------------------------------------------ */

void mn_drive_start(void);
void mn_drive_tick_begin(void);
void mn_drive_tick_end(void);
void mn_drive_finish(void);

bool mn_drive_is_active(void);
bool mn_drive_is_done(void);
bool mn_drive_tick_is_last(void);
int64_t mn_drive_line(void);
void *mn_drive_hold(void *memory);
void mn_drive_answer(const char *format, ...)
    __attribute__((format(printf, 1, 2)));
void mn_drive_answer_begin(MnBuilder *b, const char *command, int64_t line);
void mn_drive_answer_command(const char *text);
_Noreturn void mn_drive_fail(const char *format, ...)
    __attribute__((format(printf, 1, 2)));
int64_t mn_drive_count(const char *word, int64_t most);
bool mn_drive_whole(const char *word, int64_t *out);
int mn_drive_words(char *text, char **words, int most);

/* ---- Window state (midnight_window_state.c, under MN_WINDOW) ------------- */

#ifdef MN_WINDOW
/* Per-draw z metadata paired 1:1 with piece draws in split loops. */
typedef struct MnPieceKey {
    float z;
    uint8_t has_z;
} MnPieceKey;

void mn_window_start(void);
void mn_window_input_clear(void);
void mn_window_tick_begin(bool poll_and_pace);
void mn_window_clear_dirty(void);
void mn_window_exit_in_tick(void);
void mn_window_tick_end(void);
void mn_window_render(double alpha);
void mn_window_manual_present(void);
#ifdef MN_WINDOW_SHOW
bool mn_window_run_shown(void (*step)(void));
#endif
void mn_window_finish_rt(void);

bool mn_window_is_open(void);
bool mn_window_is_headless(void);
uint32_t mn_window_draw_slot(void);
/* Gives back to the frame's list the records reserved for mn_draw and not
 * used; called before a loop is split, so that no piece draws into them. */
void mn_window_draws_settle(void);
MnDraw *mn_window_draws_extend(size_t count);
void mn_window_draws_extend_keys(const MnDraw *records, const MnPieceKey *keys,
                                 size_t count);
void mn_window_command(const char *text, char **words, int count);
#ifdef MN_GPU
void mn_window_gpu_spans(const MnGpuBlock *block, void *state, uint32_t slot);
#endif
#endif

/* ---- PNG encoding (midnight_png.c, under MN_RENDER) ---------------------- */

#ifdef MN_RENDER
typedef struct MnPngOut {
    unsigned char *data;
    size_t len;
    size_t capacity;
    uint64_t bits;
    int count;
} MnPngOut;

uint32_t mn_crc32(uint32_t crc, const unsigned char *bytes, size_t len);
void mn_png_make(MnPngOut *out, uint32_t width, uint32_t height,
                 const unsigned char *rgba);
#endif

/* ---- Parallel loops (midnight_loops.c, under MN_THREADS) ----------------- */

#ifdef MN_THREADS
typedef struct MnSplit {
    /* Rows in a piece; the last piece may have fewer. */
    uint64_t piece_rows;
    uint64_t pieces;
    /* How many threads take part: 1 when the loop is not split. */
    uint32_t threads;
} MnSplit;

MnSplit mn_split_of(uint64_t rows, uint64_t weight);
void mn_split_report(MnLoc loc, uint64_t rows, const MnSplit *split);

void mn_threads_start(void);
void mn_loops_finish(void);

/* Keeps the error of the piece the thread is running, when no earlier
 * piece has failed, and leaves the piece. `text` is the whole line, which
 * it takes over. */
_Noreturn void mn_piece_fail(struct MnLoopThread *thread, char *text);

/* Makes room for `need` bytes of what the thread's piece queues (`kind`
 * 0), emits (`kind` 1 + the event's id) or draws (`kind` 1 + the number of
 * events), counts one record more, and returns where the bytes start. */
unsigned char *mn_piece_bytes(struct MnLoopThread *thread, uint32_t kind,
                              size_t need);
#ifdef MN_WINDOW
/* Appends `count` consecutive records of one draw (1, or 2 for a draw and
 * its continuation) to the thread's piece, recording paired `z` metadata
 * lazily when any draw in the piece uses `z:`. */
MnDraw *mn_piece_draw(struct MnLoopThread *thread, size_t count, bool has_z,
                      float z);
#endif
#endif

/* ---- GPU host orchestration (midnight_gpu_host.c) ------------------------ */

#if defined(MN_GPU_SYSTEMS) || defined(MN_WINDOW)
typedef struct MnGpuOptions {
    bool off;
    bool software;
    bool info;
    bool stats;
    bool rows;
    bool strict_cpu;
} MnGpuOptions;

extern MnGpuOptions mn_gpu_options;

void mn_gpu_read_options(void);
void mn_gpu_device_line(const char *device);
void mn_gpu_stats_line(void);
void mn_gpu_finish(void);

#ifdef MN_GPU
struct WGPUSurfaceImpl;
const char *mn_gpu_device_start_rt(struct WGPUSurfaceImpl *surface);
#endif

#ifdef MN_GPU_SYSTEMS
void mn_gpu_start(void);
void mn_gpu_tick_end(void);
#endif
#endif

#endif
