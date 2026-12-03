/*
 * Window state, drawing lists, keyboard and mouse state, drive commands
 * for windows, pacing, and capture. Compiled only when MN_WINDOW is
 * defined.
 */

#define _POSIX_C_SOURCE 200809L

#include "midnight_internal.h"

#include <errno.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

const MnWindowProgram *mn_window_program;

/* The window as the runtime knows it. `open` is true from Window.open to
 * the tick that reports the close; the sizes are what the desktop gives
 * now, and reach the resource when a tick begins. */
static struct {
    bool headless;
    bool info;

    bool open;
    bool closing;
    bool resizable;
    int64_t width;
    int64_t height;
    int64_t pixel_width;
    int64_t pixel_height;
    /* A headless window's scale: `scale_num / scale_den` pixels a point. */
    int64_t scale_num;
    int64_t scale_den;

    /* Logical view scaling configuration and resolved viewport rect. */
    MnViewMode view_mode;
    int64_t view_req_w;
    int64_t view_req_h;
    int64_t vp_x;
    int64_t vp_y;
    int64_t vp_w;
    int64_t vp_h;
    double view_w;
    double view_h;
    double view_scale;

    /* The last frame: its size in pixels and in points, its background, its
     * logical view geometry, and the value of Time.tick when it was made. Its
     * draws are drawing.frame. */
    uint32_t frame_width;
    uint32_t frame_height;
    int64_t frame_point_width;
    int64_t frame_point_height;
    MnColor frame_background;
    MnViewMode frame_view_mode;
    int64_t frame_view_req_w;
    int64_t frame_view_req_h;
    int64_t frame_vp_x;
    int64_t frame_vp_y;
    int64_t frame_vp_w;
    int64_t frame_vp_h;
    double frame_view_w;
    double frame_view_h;
    double frame_view_scale;
    MnColor frame_letterbox;
    uint8_t frame_default_filter;
    int64_t frame_tick;
    /* Goes up with every frame. */
    uint64_t frame_number;
    /* A new simulation state exists that has not been rendered yet. */
    bool frame_dirty;
    /* `exit` was called while a simulation tick was in progress. */
    bool exited_in_tick;

    /* The window is on the desktop, through midnight_window.c. */
    bool shown;
    /* When the last tick of a shown window was due, in nanoseconds of the
     * monotonic clock; `paced` is false until the first tick after
     * Window.open. */
    bool paced;
    int64_t due;
} win;

bool mn_window_is_open(void) { return win.open; }
bool mn_window_is_headless(void) { return win.headless; }

/* ---- Logical view scaling ------------------------------------------------ */

static void view_compute_rect(MnViewMode mode, int64_t req_w, int64_t req_h,
                              int64_t ww, int64_t wh, int64_t pw, int64_t ph,
                              int64_t *vp_x, int64_t *vp_y, int64_t *vp_w,
                              int64_t *vp_h, double *vw, double *vh,
                              double *vs) {
    if (mode == MN_VIEW_WINDOW) {
        *vp_x = 0;
        *vp_y = 0;
        *vp_w = pw;
        *vp_h = ph;
        *vw = (double)ww;
        *vh = (double)wh;
        *vs = (double)pw / (double)ww;
        return;
    }
    if (mode == MN_VIEW_INTEGER && pw >= req_w && ph >= req_h) {
        int64_t kx = pw / req_w;
        int64_t ky = ph / req_h;
        int64_t k = kx < ky ? kx : ky;
        *vp_w = req_w * k;
        *vp_h = req_h * k;
        *vp_x = (pw - *vp_w) / 2;
        *vp_y = (ph - *vp_h) / 2;
        *vw = (double)req_w;
        *vh = (double)req_h;
        *vs = (double)k;
        return;
    }
    if (mode == MN_VIEW_FIT || mode == MN_VIEW_INTEGER) {
        if (pw * req_h <= ph * req_w) {
            *vp_w = pw;
            int64_t h = (2 * req_h * pw + req_w) / (2 * req_w);
            if (h < 1) h = 1;
            if (h > ph) h = ph;
            *vp_h = h;
            *vs = (double)pw / (double)req_w;
        } else {
            *vp_h = ph;
            int64_t w = (2 * req_w * ph + req_h) / (2 * req_h);
            if (w < 1) w = 1;
            if (w > pw) w = pw;
            *vp_w = w;
            *vs = (double)ph / (double)req_h;
        }
        *vp_x = (pw - *vp_w) / 2;
        *vp_y = (ph - *vp_h) / 2;
        *vw = (double)req_w;
        *vh = (double)req_h;
        return;
    }
    /* MN_VIEW_EXPAND */
    *vp_x = 0;
    *vp_y = 0;
    *vp_w = pw;
    *vp_h = ph;
    if (pw * req_h <= ph * req_w) {
        *vs = (double)pw / (double)req_w;
        *vw = (double)req_w;
        *vh = (double)ph / *vs;
    } else {
        *vs = (double)ph / (double)req_h;
        *vw = (double)pw / *vs;
        *vh = (double)req_h;
    }
}

static void view_update_from_window(const MnWindow *window) {
    view_compute_rect(win.view_mode, win.view_req_w, win.view_req_h,
                      window->width, window->height, window->pixel_width,
                      window->pixel_height, &win.vp_x, &win.vp_y, &win.vp_w,
                      &win.vp_h, &win.view_w, &win.view_h, &win.view_scale);
    MnView *view = mn_window_program->view;
    view->width = win.view_w;
    view->height = win.view_h;
    view->scale = win.view_scale;
}

static void view_from_window(double mx, double my, double *vx, double *vy) {
    if (win.view_mode == MN_VIEW_WINDOW) {
        *vx = mx;
        *vy = my;
        return;
    }
    const MnWindow *window = mn_window_program->window;
    double px = mx * ((double)window->pixel_width / (double)window->width);
    double py = my * ((double)window->pixel_height / (double)window->height);
    *vx = (px - (double)win.vp_x) * (win.view_w / (double)win.vp_w);
    *vy = (py - (double)win.vp_y) * (win.view_h / (double)win.vp_h);
}

void mn_view_set(MnViewMode mode, int64_t width, int64_t height, MnLoc loc) {
    const char *method = mode == MN_VIEW_FIT       ? "View.fit"
                         : mode == MN_VIEW_INTEGER ? "View.integer"
                                                   : "View.expand";
    const char *names[2] = {"width", "height"};
    int64_t sizes[2] = {width, height};
    for (int i = 0; i < 2; i++) {
        if (sizes[i] < 1) {
            mn_panic(loc, "%s: a %s of %lld is less than 1", method, names[i],
                     (long long)sizes[i]);
        }
        if (sizes[i] > MN_WINDOW_LARGEST) {
            mn_panic(loc, "%s: a %s of %lld is more than %d", method, names[i],
                     (long long)sizes[i], MN_WINDOW_LARGEST);
        }
    }
    win.view_mode = mode;
    win.view_req_w = width;
    win.view_req_h = height;
    if (win.open) view_update_from_window(mn_window_program->window);
}

void mn_view_reset(void) {
    win.view_mode = MN_VIEW_WINDOW;
    win.view_req_w = 0;
    win.view_req_h = 0;
    if (win.open) view_update_from_window(mn_window_program->window);
}

/* ---- Drawing ------------------------------------------------------------- */

static const char *filter_name(uint8_t filter) {
    switch (filter) {
    case MN_FILTER_PIXEL: return "Pixel";
    case MN_FILTER_SMOOTH: return "Smooth";
    default: return "Crisp";
    }
}

static bool view_state_eq(const MnViewState *a, const MnViewState *b) {
    if (a->layer != b->layer || a->has_camera != b->has_camera ||
        a->filter != b->filter || a->blend != b->blend) {
        return false;
    }
    if (!a->has_camera) return true;
    return memcmp(&a->camera, &b->camera, sizeof a->camera) == 0;
}

static inline uint32_t mn_sort_key_bits(float z) {
    uint32_t b;
    memcpy(&b, &z, sizeof b);
    if ((b & 0x7fffffffu) > 0x7f800000u) return 0xffffffffu; /* all NaNs canonical last */
    if (b == 0x80000000u) b = 0u;                             /* -0.0 == +0.0 */
    uint32_t mask = (uint32_t)(-(int32_t)(b >> 31)) | 0x80000000u;
    return b ^ mask;
}

/* An array of draw records. */
typedef struct MnDraws {
    MnDraw *data;
    size_t len;
    size_t capacity;
} MnDraws;

/* Opt-in CPU sidecar per-draw sort key (allocated only when `z:` is used). */
typedef struct MnDrawKey {
    float z;
    uint32_t view;
    uint8_t has_z;
} MnDrawKey;

/* A span of draws: `count` records of a list's array from `first`, or,
 * when `state` is not NULL, the records a GPU block wrote on the device for
 * table `table` of its outer query, `state` being what midnight_gpu.c keeps
 * for the block. */
typedef struct DrawSpan {
    size_t first;
    size_t count;
    void *state;
    uint32_t table;
    uint32_t slot;
    int64_t layer;
    uint32_t view;
    uint64_t seq_start;
    bool nan_z;
} DrawSpan;

/* Draws in painter's order (after finalization), as spans, together with
 * deduplicated view states, opt-in `z:` keys, and the bytes of their text. */
typedef struct DrawList {
    MnDraws records;
    MnDrawKey *keys;
    size_t keys_len;
    size_t keys_capacity;
    DrawSpan *spans;
    size_t span_count;
    size_t span_capacity;
    MnViewState *views;
    size_t view_count;
    size_t view_capacity;
    bool has_z;
    bool has_nonzero_layer;
    uint64_t next_seq;
    char *text;
    size_t text_len;
    size_t text_capacity;
} DrawList;

static struct {
    /* The draws since the last frame. */
    DrawList list;
    /* The draws of the last frame. */
    DrawList frame;
    /* Active view state index into `drawing.list.views` during rendering. */
    uint32_t active_view;
    /* Which per-table GPU draw-record buffer (0 or 1) the current tick writes. */
    uint32_t slot;
#ifdef MN_RENDER
    /* The last frame's spans as midnight_render.c is given them. */
    MnSpan *view;
    size_t view_capacity;
#endif
} drawing;

uint32_t mn_window_draw_slot(void) { return drawing.slot; }

/* What a draw, or a draw and its continuation, is given while no window is
 * open. */
#ifdef MN_THREADS
static _Thread_local MnDraw draw_dropped[2];
#else
static MnDraw draw_dropped[2];
#endif

/* Whether a record is a continuation. */
static bool draw_is_more(const MnDraw *draw) {
    return (draw->kind & MN_DRAW_KIND) == MN_DRAW_MORE;
}

/* Records at the end of `drawing.list` reserved for mn_draw (see
 * midnight_rt.h), and how many mn_draw_more reserves at once. */
_Thread_local MnDraw *mn_draw_next;
_Thread_local MnDraw *mn_draw_end;
#define DRAW_RESERVE 4096u

/* Gives back to the list the records reserved for mn_draw and not used,
 * and the span they made if it holds none. Everything else that changes
 * `drawing.list` calls it first. */
static void draw_settle(void) {
    if (mn_draw_end == NULL) return;
    size_t unused = (size_t)(mn_draw_end - mn_draw_next);
    mn_draw_next = mn_draw_end = NULL;
    DrawList *list = &drawing.list;
    DrawSpan *last = &list->spans[list->span_count - 1];
    list->records.len -= unused;
    list->next_seq -= unused;
    last->count -= unused;
    if (last->count == 0) list->span_count--;
}

void mn_window_draws_settle(void) { draw_settle(); }

static uint32_t list_intern_view(DrawList *list, MnViewState state) {
    for (size_t i = 0; i < list->view_count; i++) {
        if (view_state_eq(&list->views[i], &state)) return (uint32_t)i;
    }
    if (list->view_count == list->view_capacity) {
        if (list->view_capacity > SIZE_MAX / 2 / sizeof(MnViewState)) {
            mn_out_of_memory();
        }
        size_t capacity = list->view_capacity ? list->view_capacity * 2 : 8;
        list->views = mn_realloc(list->views, mn_mul(capacity, sizeof(MnViewState)));
        list->view_capacity = capacity;
    }
    uint32_t idx = (uint32_t)list->view_count++;
    list->views[idx] = state;
    return idx;
}

static void list_ensure_default_view(DrawList *list) {
    if (list->view_count > 0) return;
    MnViewState def = {0};
    def.layer = 0;
    def.has_camera = false;
    def.filter = mn_window_program ? mn_window_program->view->filter : MN_FILTER_CRISP;
    list_intern_view(list, def);
}

void mn_window_render_state(int64_t layer, bool has_camera, MnCamera2D camera,
                            uint8_t filter) {
    if (!win.open) return;
    draw_settle();
    list_ensure_default_view(&drawing.list);
    if (filter == MN_FILTER_DEFAULT) {
        filter = mn_window_program->view->filter;
    }
    if (!has_camera) memset(&camera, 0, sizeof camera);
    MnViewState st = {
        .layer = layer,
        .camera = camera,
        .has_camera = has_camera,
        .filter = filter,
        .blend = MN_BLEND_OVER,
    };
    drawing.active_view = list_intern_view(&drawing.list, st);
}

void mn_window_render_blend(MnBlend blend) {
    if (!win.open) return;
    draw_settle();
    list_ensure_default_view(&drawing.list);
    uint32_t view =
        drawing.active_view < drawing.list.view_count ? drawing.active_view : 0;
    MnViewState st = drawing.list.views[view];
    st.blend = (uint8_t)blend;
    drawing.active_view = list_intern_view(&drawing.list, st);
}

/* Adds `more` records to the end of `draws` and returns the first. */
static MnDraw *draws_extend(MnDraws *draws, size_t more) {
    if (draws->capacity - draws->len < more) {
        size_t capacity = draws->capacity ? draws->capacity : 64;
        while (capacity - draws->len < more) {
            if (capacity > SIZE_MAX / 2 / sizeof(MnDraw)) mn_out_of_memory();
            capacity *= 2;
        }
        draws->data = mn_realloc(draws->data, capacity * sizeof(MnDraw));
        draws->capacity = capacity;
    }
    MnDraw *first = draws->data + draws->len;
    draws->len += more;
    return first;
}

static void keys_reserve(DrawList *list, size_t need_total) {
    if (list->keys_capacity >= need_total) return;
    size_t capacity = list->keys_capacity ? list->keys_capacity : 64;
    while (capacity < need_total) {
        if (capacity > SIZE_MAX / 2 / sizeof(MnDrawKey)) mn_out_of_memory();
        capacity *= 2;
    }
    list->keys = mn_realloc(list->keys, capacity * sizeof(MnDrawKey));
    list->keys_capacity = capacity;
}

static DrawSpan *list_span(DrawList *list) {
    if (list->span_count == list->span_capacity) {
        if (list->span_capacity > SIZE_MAX / 2 / sizeof(DrawSpan)) {
            mn_out_of_memory();
        }
        size_t capacity = list->span_capacity ? list->span_capacity * 2 : 16;
        list->spans = mn_realloc(list->spans, mn_mul(capacity, sizeof(DrawSpan)));
        list->span_capacity = capacity;
    }
    DrawSpan *span = &list->spans[list->span_count++];
    memset(span, 0, sizeof *span);
    return span;
}

/* Adds `more` records in CPU memory to the end of `list` with optional `z:`
 * keys and returns the first new `MnDraw`. */
static MnDraw *list_extend_keys(DrawList *list, size_t more,
                                const MnPieceKey *piece_keys,
                                bool single_has_z, float single_z) {
    draw_settle();
    list_ensure_default_view(list);
    uint32_t view = drawing.active_view < list->view_count ? drawing.active_view : 0;
    int64_t layer = list->views[view].layer;
    if (layer != 0) list->has_nonzero_layer = true;

    bool batch_has_z = false;
    if (piece_keys) {
        for (size_t i = 0; i < more; i++) {
            if (piece_keys[i].has_z) {
                batch_has_z = true;
                break;
            }
        }
    } else {
        batch_has_z = single_has_z;
    }

    if (!list->has_z && batch_has_z) {
        size_t old_len = list->records.len;
        keys_reserve(list, old_len + more);
        for (size_t s = 0; s < list->span_count; s++) {
            const DrawSpan *sp = &list->spans[s];
            if (sp->state) continue;
            for (size_t k = 0; k < sp->count; k++) {
                list->keys[sp->first + k] = (MnDrawKey){0.0f, sp->view, 0};
            }
        }
        list->keys_len = old_len;
        list->has_z = true;
    }

    DrawSpan *last = list->span_count ? &list->spans[list->span_count - 1] : NULL;
    if (!last || last->state || last->view != view) {
        last = list_span(list);
        last->first = list->records.len;
        last->layer = layer;
        last->view = view;
        last->seq_start = list->next_seq;
    }
    last->count += more;
    list->next_seq += more;

    MnDraw *out = draws_extend(&list->records, more);
    if (list->has_z) {
        keys_reserve(list, list->records.len);
        MnDrawKey *dst = list->keys + list->keys_len;
        if (piece_keys) {
            for (size_t i = 0; i < more; i++) {
                dst[i] = (MnDrawKey){
                    piece_keys[i].has_z ? piece_keys[i].z : 0.0f,
                    view,
                    piece_keys[i].has_z,
                };
            }
        } else {
            MnDrawKey k = {single_has_z ? single_z : 0.0f, view, single_has_z ? 1 : 0};
            for (size_t i = 0; i < more; i++) dst[i] = k;
        }
        list->keys_len = list->records.len;
    }
    return out;
}

MnDraw *mn_window_draws_extend(size_t count) {
    return list_extend_keys(&drawing.list, count, NULL, false, 0.0f);
}

void mn_window_draws_extend_keys(const MnDraw *records, const MnPieceKey *keys,
                                 size_t count) {
    if (count == 0) return;
    MnDraw *dst = list_extend_keys(&drawing.list, count, keys, false, 0.0f);
    memcpy(dst, records, count * sizeof(MnDraw));
}

#ifdef MN_GPU
/* Adds to the list the records a block that draws wrote on the device: one
 * span for each table of its outer query that has rows, in the query's
 * order. */
void mn_window_gpu_spans(const MnGpuBlock *block, void *state, uint32_t slot) {
    draw_settle();
    list_ensure_default_view(&drawing.list);
    uint32_t view =
        drawing.active_view < drawing.list.view_count ? drawing.active_view : 0;
    int64_t layer = drawing.list.views[view].layer;
    if (layer != 0) drawing.list.has_nonzero_layer = true;
    const MnQuery *query = block->outer;
    for (uint32_t t = 0; t < query->table_count; t++) {
        uint32_t rows = query->tables[t]->count;
        if (rows == 0) continue;
        DrawSpan *span = list_span(&drawing.list);
        span->count = (size_t)rows * block->draws;
        span->state = state;
        span->table = t;
        span->slot = slot;
        span->layer = layer;
        span->view = view;
        span->seq_start = drawing.list.next_seq;
        drawing.list.next_seq += span->count;
    }
}
#endif

static int span_layer_order(const void *a, const void *b) {
    const DrawSpan *x = a;
    const DrawSpan *y = b;
    if (x->layer != y->layer) return x->layer < y->layer ? -1 : 1;
    return x->seq_start < y->seq_start ? -1 : x->seq_start > y->seq_start ? 1 : 0;
}

typedef struct SortEntry {
    uint32_t key;
    uint32_t rec_idx;
    uint64_t seq;
} SortEntry;

static void append_out_span(DrawSpan **out_spans, size_t *out_count,
                            size_t *out_cap, DrawSpan sp) {
    if (*out_count == *out_cap) {
        size_t cap = *out_cap ? *out_cap * 2 : 16;
        *out_spans = mn_realloc(*out_spans, mn_mul(cap, sizeof(DrawSpan)));
        *out_cap = cap;
    }
    (*out_spans)[(*out_count)++] = sp;
}

/* Finalizes `list` into exact painter's order: ascending `layer`, and within
 * `z:`-active layers stably ascending `z:` with zero-download GPU span
 * interleaving and dedicated `nan_z` spans. Zero work for default frames. */
/* Arrays window_finalize_list sorts with, kept from frame to frame: a spare
 * array of records and one of keys, which become the list's while the
 * list's become the spares, and the entries of the sort. */
static struct {
    MnDraw *records;
    size_t records_capacity;
    MnDrawKey *keys;
    size_t keys_capacity;
    SortEntry *entries;
    size_t entries_capacity;
    SortEntry *tmp;
    size_t tmp_capacity;
} zsort;

/* Returns `array`, or an array for `need` items of `size` bytes in its
 * place if it holds fewer; what it held is not kept. */
static void *zsort_room(void *array, size_t *capacity, size_t need, size_t size) {
    if (*capacity >= need) return array;
    free(array);
    *capacity = need;
    return mn_malloc(mn_mul(need, size));
}

static void zsort_free(void) {
    free(zsort.records);
    free(zsort.keys);
    free(zsort.entries);
    free(zsort.tmp);
    memset(&zsort, 0, sizeof zsort);
}

static void window_finalize_list(DrawList *list) {
    list_ensure_default_view(list);
    if ((!list->has_nonzero_layer && !list->has_z) || list->span_count == 0) {
        return;
    }
    if (list->span_count > 1) {
        qsort(list->spans, list->span_count, sizeof(DrawSpan), span_layer_order);
    }
    if (!list->has_z) return;

    size_t total_cpu = list->records.len;
    zsort.records = zsort_room(zsort.records, &zsort.records_capacity, total_cpu,
                               sizeof(MnDraw));
    zsort.keys = zsort_room(zsort.keys, &zsort.keys_capacity, total_cpu,
                            sizeof(MnDrawKey));
    MnDraw *out_records = zsort.records;
    MnDrawKey *out_keys = zsort.keys;
    size_t out_rec_len = 0;
    DrawSpan *out_spans = NULL;
    size_t out_span_count = 0;
    size_t out_span_cap = 0;

    size_t s = 0;
    while (s < list->span_count) {
        int64_t layer = list->spans[s].layer;
        size_t run_end = s;
        size_t cpu_draws = 0;
        size_t gpu_spans = 0;
        bool layer_has_z = false;
        while (run_end < list->span_count && list->spans[run_end].layer == layer) {
            const DrawSpan *sp = &list->spans[run_end];
            if (sp->state) {
                gpu_spans++;
            } else {
                cpu_draws += sp->count;
                if (!layer_has_z) {
                    for (size_t k = 0; k < sp->count; k++) {
                        if (list->keys[sp->first + k].has_z) {
                            layer_has_z = true;
                            break;
                        }
                    }
                }
            }
            run_end++;
        }

        if (!layer_has_z) {
            for (size_t i = s; i < run_end; i++) {
                DrawSpan sp = list->spans[i];
                if (!sp.state && sp.count > 0) {
                    memcpy(out_records + out_rec_len,
                           list->records.data + sp.first,
                           sp.count * sizeof(MnDraw));
                    memcpy(out_keys + out_rec_len, list->keys + sp.first,
                           sp.count * sizeof(MnDrawKey));
                    sp.first = out_rec_len;
                    out_rec_len += sp.count;
                }
                append_out_span(&out_spans, &out_span_count, &out_span_cap, sp);
            }
            s = run_end;
            continue;
        }

        zsort.entries = zsort_room(zsort.entries, &zsort.entries_capacity,
                                   cpu_draws, sizeof(SortEntry));
        SortEntry *entries = zsort.entries;
        DrawSpan *gpus = gpu_spans ? mn_malloc(mn_mul(gpu_spans, sizeof(DrawSpan))) : NULL;
        size_t ei = 0;
        size_t gi_len = 0;
        for (size_t i = s; i < run_end; i++) {
            const DrawSpan *sp = &list->spans[i];
            if (sp->state) {
                gpus[gi_len++] = *sp;
            } else {
                for (size_t k = 0; k < sp->count; k++) {
                    size_t ri = sp->first + k;
                    /* A continuation moves with its head. */
                    if (draw_is_more(&list->records.data[ri])) continue;
                    float z = list->keys[ri].has_z ? list->keys[ri].z : 0.0f;
                    entries[ei++] = (SortEntry){
                        mn_sort_key_bits(z),
                        (uint32_t)ri,
                        sp->seq_start + k,
                    };
                }
            }
        }
        cpu_draws = ei;

        SortEntry *tmp = NULL;
        SortEntry *sorted = entries;
        if (cpu_draws <= 64) {
            for (size_t i = 1; i < cpu_draws; i++) {
                SortEntry cur = entries[i];
                size_t j = i;
                while (j > 0 && entries[j - 1].key > cur.key) {
                    entries[j] = entries[j - 1];
                    j--;
                }
                entries[j] = cur;
            }
        } else {
            zsort.tmp = zsort_room(zsort.tmp, &zsort.tmp_capacity, cpu_draws,
                                   sizeof(SortEntry));
            tmp = zsort.tmp;
            SortEntry *src = entries;
            SortEntry *dst = tmp;
            for (int shift = 0; shift < 32; shift += 8) {
                size_t counts[256] = {0};
                for (size_t i = 0; i < cpu_draws; i++) {
                    counts[(src[i].key >> shift) & 0xffu]++;
                }
                bool single_bin = false;
                for (int b = 0; b < 256; b++) {
                    if (counts[b] == cpu_draws) {
                        single_bin = true;
                        break;
                    }
                }
                if (single_bin) continue;
                size_t sum = 0;
                for (int b = 0; b < 256; b++) {
                    size_t c = counts[b];
                    counts[b] = sum;
                    sum += c;
                }
                for (size_t i = 0; i < cpu_draws; i++) {
                    uint32_t bin = (src[i].key >> shift) & 0xffu;
                    dst[counts[bin]++] = src[i];
                }
                SortEntry *swap = src;
                src = dst;
                dst = swap;
            }
            sorted = src;
        }

        size_t gi = 0;
        for (size_t i = 0; i < cpu_draws; i++) {
            while (gi < gi_len &&
                   (sorted[i].key > 0x80000000u ||
                    (sorted[i].key == 0x80000000u &&
                     gpus[gi].seq_start < sorted[i].seq))) {
                append_out_span(&out_spans, &out_span_count, &out_span_cap,
                                gpus[gi]);
                gi++;
            }
            uint32_t ri = sorted[i].rec_idx;
            uint32_t view = list->keys[ri].view;
            bool nan_z = sorted[i].key == 0xffffffffu;
            size_t moved = ri + 1 < list->records.len &&
                                   draw_is_more(&list->records.data[ri + 1])
                               ? 2
                               : 1;
            memcpy(out_records + out_rec_len, list->records.data + ri,
                   moved * sizeof(MnDraw));
            memcpy(out_keys + out_rec_len, list->keys + ri, moved * sizeof(MnDrawKey));
            DrawSpan *last = out_span_count ? &out_spans[out_span_count - 1] : NULL;
            if (last && !last->state && last->layer == layer &&
                last->view == view && last->nan_z == nan_z) {
                last->count += moved;
            } else {
                DrawSpan sp = {0};
                sp.first = out_rec_len;
                sp.count = moved;
                sp.layer = layer;
                sp.view = view;
                sp.seq_start = sorted[i].seq;
                sp.nan_z = nan_z;
                append_out_span(&out_spans, &out_span_count, &out_span_cap, sp);
            }
            out_rec_len += moved;
        }
        while (gi < gi_len) {
            append_out_span(&out_spans, &out_span_count, &out_span_cap, gpus[gi]);
            gi++;
        }

        free(gpus);
        s = run_end;
    }

    size_t out_records_capacity = zsort.records_capacity;
    size_t out_keys_capacity = zsort.keys_capacity;
    zsort.records = list->records.data;
    zsort.records_capacity = list->records.capacity;
    list->records.data = out_records;
    list->records.len = out_rec_len;
    list->records.capacity = out_records_capacity;
    zsort.keys = list->keys;
    zsort.keys_capacity = list->keys_capacity;
    list->keys = out_keys;
    list->keys_len = out_rec_len;
    list->keys_capacity = out_keys_capacity;
    free(list->spans);
    list->spans = out_spans;
    list->span_count = out_span_count;
    list->span_capacity = out_span_cap;
}

static void list_clear(DrawList *list) {
    if (list == &drawing.list) mn_draw_next = mn_draw_end = NULL;
    list->records.len = 0;
    list->keys_len = 0;
    list->span_count = 0;
    list->view_count = 0;
    list->has_z = false;
    list->has_nonzero_layer = false;
    list->next_seq = 0;
    list->text_len = 0;
}

static void list_free(DrawList *list) {
    if (list == &drawing.list) mn_draw_next = mn_draw_end = NULL;
    free(list->records.data);
    free(list->keys);
    free(list->spans);
    free(list->views);
    free(list->text);
    memset(list, 0, sizeof *list);
}

/* `count` (1 or 2) consecutive records of a draw, all zeros, kept with the
 * frame's list, with the piece the thread runs, or nowhere while no window
 * is open. */
static MnDraw *draw_alloc_records(size_t count, bool has_z, float z) {
    MnDraw *record;
    if (!win.open) {
        record = draw_dropped;
    }
#ifdef MN_THREADS
    /* In a piece the draw is kept with the piece. */
    else if (mn_loop_thread) {
        record = mn_piece_draw(mn_loop_thread, count, has_z, z);
    }
#endif
    else {
        record = list_extend_keys(&drawing.list, count, NULL, has_z, z);
    }
    memset(record, 0, count * sizeof *record);
    return record;
}

static MnDraw *draw_alloc_one(bool has_z, float z) {
    return draw_alloc_records(1, has_z, z);
}

/* Makes the `count` records of a draw as mn_draw does, reserving records for
 * the next ones when the window is open, the frame has no `z:` and the
 * thread runs no piece. */
static MnDraw *draw_reserve(size_t count) {
    draw_settle();
    bool reserve = win.open && !drawing.list.has_z;
#ifdef MN_THREADS
    if (mn_loop_thread) reserve = false;
#endif
    if (!reserve) return draw_alloc_records(count, false, 0.0f);
    MnDraw *record = list_extend_keys(&drawing.list, DRAW_RESERVE, NULL, false, 0.0f);
    mn_draw_next = record + count;
    mn_draw_end = record + DRAW_RESERVE;
    memset(record, 0, count * sizeof *record);
    return record;
}

MnDraw *mn_draw_more(void) { return draw_reserve(1); }

static MnDraw *draw_alloc(bool has_z, float z) {
    return has_z ? draw_alloc_one(true, z) : mn_draw();
}

MnDraw *mn_draw_z(float z) { return draw_alloc_one(true, z); }

MnDraw *mn_draw2(void) {
    MnDraw *record = mn_draw_next;
    if (mn_draw_end != NULL && mn_draw_end - record >= 2) {
        mn_draw_next = record + 2;
        memset(record, 0, 2 * sizeof *record);
        return record;
    }
    return draw_reserve(2);
}

MnDraw *mn_draw2_z(float z) { return draw_alloc_records(2, true, z); }

static void draw_text_impl(float x, float y, MnString text, float size,
                           MnColor color, bool has_z, float z) {
#if defined(MN_DEBUG) && defined(MN_THREADS)
    if (mn_loop_thread) {
        fprintf(stderr, "midnight: mn_draw_text was called in a piece\n");
        abort();
    }
#endif
    if (!win.open) return;
    DrawList *list = &drawing.list;
    size_t len = (size_t)mn_str_bytesize(text);
    if (len > UINT32_MAX - list->text_len) mn_out_of_memory();
    if (list->text_capacity - list->text_len < len) {
        size_t capacity = list->text_capacity ? list->text_capacity : 256;
        while (capacity - list->text_len < len) capacity = mn_mul(capacity, 2);
        list->text = mn_realloc(list->text, capacity);
        list->text_capacity = capacity;
    }
    uint32_t place[2] = {(uint32_t)list->text_len, (uint32_t)len};
    if (len != 0) memcpy(list->text + list->text_len, text->bytes, len);
    list->text_len += len;
    MnDraw *record = list_extend_keys(list, 1, NULL, has_z, z);
    memset(record, 0, sizeof *record);
    record->kind = MN_DRAW_TEXT;
    record->n[0] = x;
    record->n[1] = y;
    record->n[2] = size;
    memcpy(&record->n[3], place, sizeof place);
    record->color = color;
}

void mn_draw_text(float x, float y, MnString text, float size, MnColor color) {
    draw_text_impl(x, y, text, size, color, false, 0.0f);
}

void mn_draw_text_z(float x, float y, MnString text, float size, MnColor color,
                    float z) {
    draw_text_impl(x, y, text, size, color, true, z);
}

static void draw_image_fill(MnDraw *record, float x, float y, MnImage image,
                            float scale, MnColor color, bool rotated,
                            float angle) {
    record->kind = rotated ? MN_DRAW_IMAGE_ROTATED : MN_DRAW_IMAGE;
    record->n[0] = x;
    record->n[1] = y;
    record->n[2] = scale;
    uint32_t words[2] = {image.head, image.frame};
    memcpy(&record->n[3], words, sizeof words);
    if (rotated) record->n[5] = angle;
    record->color = color;
}

void mn_draw_image(float x, float y, MnImage image, float scale, MnColor color) {
    draw_image_fill(draw_alloc(false, 0.0f), x, y, image, scale, color, false, 0.0f);
}

void mn_draw_image_z(float x, float y, MnImage image, float scale, MnColor color,
                     float z) {
    draw_image_fill(draw_alloc(true, z), x, y, image, scale, color, false, 0.0f);
}

void mn_draw_image_angle(float x, float y, MnImage image, float scale, MnColor color,
                         float angle) {
    draw_image_fill(draw_alloc(false, 0.0f), x, y, image, scale, color, true, angle);
}

void mn_draw_image_angle_z(float x, float y, MnImage image, float scale,
                           MnColor color, float angle, float z) {
    draw_image_fill(draw_alloc(true, z), x, y, image, scale, color, true, angle);
}

static void draw_rect_angle_fill(MnDraw *record, float x, float y, float width,
                                 float height, MnColor color, float angle) {
    record->kind = MN_DRAW_RECT_ROTATED;
    record->n[0] = x;
    record->n[1] = y;
    record->n[2] = width;
    record->n[3] = height;
    record->n[4] = angle;
    record->color = color;
}

void mn_draw_rect_angle(float x, float y, float width, float height, MnColor color,
                        float angle) {
    draw_rect_angle_fill(draw_alloc(false, 0.0f), x, y, width, height, color, angle);
}

void mn_draw_rect_angle_z(float x, float y, float width, float height,
                          MnColor color, float angle, float z) {
    draw_rect_angle_fill(draw_alloc(true, z), x, y, width, height, color, angle);
}

/* ---- The keyboard and the mouse ------------------------------------------ */

/* Something that happened to the keyboard, the mouse or the focus. `which`
 * is the number of a `Key` or `MouseButton` variant; `x` and `y` are a
 * position in points, or the wheel's notches. */
typedef enum {
    HAPPENED_KEY_DOWN,
    HAPPENED_KEY_UP,
    HAPPENED_BUTTON_DOWN,
    HAPPENED_BUTTON_UP,
    HAPPENED_MOVE,
    HAPPENED_LEAVE,
    HAPPENED_WHEEL,
    HAPPENED_BLUR,
    HAPPENED_FOCUS,
    HAPPENED_CLOSE,
} HappenedKind;

typedef struct {
    HappenedKind kind;
    uint32_t which;
    double x;
    double y;
} Happening;

/* The keys and buttons held, where the pointer is, whether the last thing
 * it did was a leave, and the focus. */
typedef struct {
    bool keys[MN_KEY_COUNT];
    bool buttons[MN_MOUSE_BUTTON_COUNT];
    double x;
    double y;
    bool moved;
    bool left;
    bool focused;
} InputHeld;

static struct {
    /* What happened since the last tick began, in order. */
    Happening *list;
    size_t count;
    size_t capacity;

    /* The state when the tick began. */
    InputHeld now;
    bool key_pressed[MN_KEY_COUNT];
    bool key_released[MN_KEY_COUNT];
    bool button_pressed[MN_MOUSE_BUTTON_COUNT];
    bool button_released[MN_MOUSE_BUTTON_COUNT];
    double wheel_x;
    double wheel_y;

    /* The state the commands read so far leave. */
    InputHeld commands;

    /* The pointer has left the shown window, as the desktop says. */
    bool desktop_left;
} input;

static const char *const key_names[MN_KEY_COUNT] = {
#define MN_KEY_NAME(name, usage) #name,
    MN_KEYS(MN_KEY_NAME)
#undef MN_KEY_NAME
};

static const char *const button_names[MN_MOUSE_BUTTON_COUNT] = {
#define MN_BUTTON_NAME(name, number) #name,
    MN_MOUSE_BUTTONS(MN_BUTTON_NAME)
#undef MN_BUTTON_NAME
};

/* The number of the name among `count` names, or -1. */
static int input_named(const char *const *names, int count, const char *name) {
    for (int i = 0; i < count; i++) {
        if (strcmp(names[i], name) == 0) return i;
    }
    return -1;
}

static void input_happened(HappenedKind kind, uint32_t which, double x, double y) {
    if (input.count == input.capacity) {
        if (input.capacity > SIZE_MAX / 2 / sizeof *input.list) {
            mn_out_of_memory();
        }
        input.capacity = input.capacity ? input.capacity * 2 : 64;
        input.list = mn_realloc(input.list, input.capacity * sizeof *input.list);
    }
    input.list[input.count++] = (Happening){kind, which, x, y};
}

/* Whether a position is within the window's size now. */
static bool input_within(double x, double y) {
    return x >= 0.0 && y >= 0.0 && x < (double)win.width && y < (double)win.height;
}

static bool input_any_button(const InputHeld *held) {
    for (int i = 0; i < MN_MOUSE_BUTTON_COUNT; i++) {
        if (held->buttons[i]) return true;
    }
    return false;
}

/* The state of a window that has just opened: nothing held, the pointer
 * outside at 0, 0, and no focus. */
static void input_opened(InputHeld *held) {
    memset(held, 0, sizeof *held);
    held->left = true;
}

/* Releases what is held, keys in the order of `Key`, then buttons in the
 * order of `MouseButton`, emitting their events. */
static void input_release_all(void) {
    const MnWindowProgram *program = mn_window_program;
    for (uint32_t key = 0; key < MN_KEY_COUNT; key++) {
        if (!input.now.keys[key]) continue;
        input.now.keys[key] = false;
        input.key_released[key] = true;
        MnKeyEvent *event = mn_emit(program->key_released);
        event->key = (uint8_t)key;
    }
    for (uint32_t button = 0; button < MN_MOUSE_BUTTON_COUNT; button++) {
        if (!input.now.buttons[button]) continue;
        input.now.buttons[button] = false;
        input.button_released[button] = true;
        MnButtonEvent *event = mn_emit(program->mouse_released);
        event->button = (uint8_t)button;
        view_from_window(input.now.x, input.now.y, &event->x, &event->y);
    }
}

/* What a close does to the state: everything held is released, and there
 * is no focus and no pointer over the window. */
static void input_close(void) {
    input_release_all();
    input.now.focused = false;
    input.now.left = true;
}

/* Applies what happened since the last tick began, in order, emitting
 * the events. Nothing after a close is applied. */
static void input_apply(void) {
    const MnWindowProgram *program = mn_window_program;
    for (size_t i = 0; i < input.count; i++) {
        const Happening *h = &input.list[i];
        switch (h->kind) {
        case HAPPENED_KEY_DOWN:
        case HAPPENED_KEY_UP: {
            bool down = h->kind == HAPPENED_KEY_DOWN;
            if (input.now.keys[h->which] == down) break;
            input.now.keys[h->which] = down;
            (down ? input.key_pressed : input.key_released)[h->which] = true;
            MnKeyEvent *event =
                mn_emit(down ? program->key_pressed : program->key_released);
            event->key = (uint8_t)h->which;
            break;
        }
        case HAPPENED_BUTTON_DOWN:
        case HAPPENED_BUTTON_UP: {
            bool down = h->kind == HAPPENED_BUTTON_DOWN;
            input.now.x = h->x;
            input.now.y = h->y;
            input.now.moved = true;
            if (input.now.buttons[h->which] == down) break;
            input.now.buttons[h->which] = down;
            (down ? input.button_pressed : input.button_released)[h->which] = true;
            MnButtonEvent *event =
                mn_emit(down ? program->mouse_pressed : program->mouse_released);
            event->button = (uint8_t)h->which;
            view_from_window(h->x, h->y, &event->x, &event->y);
            break;
        }
        case HAPPENED_MOVE:
            input.now.x = h->x;
            input.now.y = h->y;
            input.now.moved = true;
            input.now.left = false;
            break;
        case HAPPENED_LEAVE:
            input.now.left = true;
            break;
        case HAPPENED_WHEEL:
            input.wheel_x += h->x;
            input.wheel_y += h->y;
            break;
        case HAPPENED_BLUR:
            if (!input.now.focused) break;
            input_release_all();
            input.now.focused = false;
            mn_emit(program->unfocused);
            break;
        case HAPPENED_FOCUS:
            if (input.now.focused) break;
            input.now.focused = true;
            mn_emit(program->focused);
            break;
        case HAPPENED_CLOSE:
            input_close();
            input.count = 0;
            return;
        }
    }
    input.count = 0;
}

/* Clears what was pressed and released and the wheel, as every tick
 * begins. */
void mn_window_input_clear(void) {
    memset(input.key_pressed, 0, sizeof input.key_pressed);
    memset(input.key_released, 0, sizeof input.key_released);
    memset(input.button_pressed, 0, sizeof input.button_pressed);
    memset(input.button_released, 0, sizeof input.button_released);
    input.wheel_x = 0.0;
    input.wheel_y = 0.0;
}

/* Assigns the fields of `Mouse` and `Window.focused` from the state. */
static void input_assign(void) {
    MnMouse *mouse = mn_window_program->mouse;
    mouse->wheel_x = input.wheel_x;
    mouse->wheel_y = input.wheel_y;
    if (!win.open) {
        mouse->inside = false;
        mn_window_program->window->focused = false;
        return;
    }
    if (!input.now.moved) {
        mouse->x = 0.0;
        mouse->y = 0.0;
        mouse->inside = false;
    } else {
        double vx, vy;
        view_from_window(input.now.x, input.now.y, &vx, &vy);
        mouse->x = vx;
        mouse->y = vy;
        mouse->inside = !input.now.left && vx >= 0.0 && vx < win.view_w &&
                        vy >= 0.0 && vy < win.view_h;
    }
    mn_window_program->window->focused = input.now.focused;
}

bool mn_key_down(uint32_t key) { return key < MN_KEY_COUNT && input.now.keys[key]; }

bool mn_key_pressed(uint32_t key) { return key < MN_KEY_COUNT && input.key_pressed[key]; }

bool mn_key_released(uint32_t key) {
    return key < MN_KEY_COUNT && input.key_released[key];
}

bool mn_button_down(uint32_t button) {
    return button < MN_MOUSE_BUTTON_COUNT && input.now.buttons[button];
}

bool mn_button_pressed(uint32_t button) {
    return button < MN_MOUSE_BUTTON_COUNT && input.button_pressed[button];
}

bool mn_button_released(uint32_t button) {
    return button < MN_MOUSE_BUTTON_COUNT && input.button_released[button];
}

#ifdef MN_WINDOW_SHOW
/* What the desktop says. A driven window takes its input from its
 * commands, and these drop what they are given. */

/* With `info`: says what happened to a shown window. */
static void window_event(const char *event, const char *text) {
    if (!mn_json_lines) {
        mn_say_text("midnight: window: %s\n", text);
        return;
    }
    MnBuilder b = {0};
    mn_j_begin(&b, "window_event");
    mn_j_str(&b, "event", event);
    mn_j_say(&b);
}

void mn_window_key(uint32_t key, bool down) {
    if (mn_drive_is_active() || key >= MN_KEY_COUNT) return;
    input_happened(down ? HAPPENED_KEY_DOWN : HAPPENED_KEY_UP, key, 0.0, 0.0);
}

void mn_window_button(uint32_t button, bool down, double x, double y) {
    if (mn_drive_is_active() || button >= MN_MOUSE_BUTTON_COUNT) return;
    input_happened(down ? HAPPENED_BUTTON_DOWN : HAPPENED_BUTTON_UP, button, x, y);
}

void mn_window_move(double x, double y) {
    if (mn_drive_is_active()) return;
    if (input.desktop_left && win.info) window_event("pointer_inside", "pointer inside");
    input.desktop_left = false;
    input_happened(HAPPENED_MOVE, 0, x, y);
}

void mn_window_leave(void) {
    if (mn_drive_is_active()) return;
    input.desktop_left = true;
    input_happened(HAPPENED_LEAVE, 0, 0.0, 0.0);
}

void mn_window_wheel(double x, double y) {
    if (mn_drive_is_active()) return;
    input_happened(HAPPENED_WHEEL, 0, x, y);
}

void mn_window_focus(bool gained) {
    if (mn_drive_is_active()) return;
    if (gained && win.info) window_event("focused", "focused");
    input_happened(gained ? HAPPENED_FOCUS : HAPPENED_BLUR, 0, 0.0, 0.0);
}
#endif

/* ---- Commands of the keyboard and the mouse ------------------------------ */

/* A number of a command: an optional `-`, one or more digits, and
 * optionally a point and one to eight digits, from -most to most. Sets
 * `out` to the Float nearest to it and returns true, or returns false. */
static bool drive_number(const char *word, int64_t most, double *out) {
    static const int64_t tens[9] = {1,      10,      100,      1000,     10000,
                                    100000, 1000000, 10000000, 100000000};
    bool negative = *word == '-';
    if (negative) word++;
    int64_t digits = 0;
    int places = -1;
    int count = 0;
    for (const char *c = word; *c != '\0'; c++) {
        if (*c == '.' && places < 0 && count > 0) {
            places = 0;
            continue;
        }
        if (*c < '0' || *c > '9') return false;
        if (places >= 0 && ++places > 8) return false;
        count++;
        digits = digits * 10 + (*c - '0');
        if (digits > most * tens[8]) return false;
    }
    if (count == 0 || places == 0) return false;
    if (places < 0) places = 0;
    if (digits > most * tens[places]) return false;
    double value = (double)digits / (double)tens[places];
    *out = negative && digits != 0 ? -value : value;
    return true;
}

/* Carries out `key …`, `mouse …`, `scroll …`, `blur` and `focus`, given
 * as words; returns false for any other command. */
static bool drive_input(const char *text, char **words, int count) {
    InputHeld *held = &input.commands;
    const char *name = words[0];
    if (strcmp(name, "key") == 0) {
        int mode = 0; /* 1 down, 2 up, 3 both */
        const char *key_name = NULL;
        if (count == 3 && strcmp(words[1], "down") == 0) {
            mode = 1;
        } else if (count == 3 && strcmp(words[1], "up") == 0) {
            mode = 2;
        } else if (count == 2) {
            mode = 3;
        }
        if (mode == 0) {
            mn_drive_fail("`key` takes `down` or `up` and a key, or a key");
        }
        key_name = words[count - 1];
        int key = input_named(key_names, MN_KEY_COUNT, key_name);
        if (key < 0) mn_drive_fail("`%s` is not a key", key_name);
        if (!held->focused) {
            mn_drive_fail("`%s` while the window does not have the focus", text);
        }
        if (mode != 2 && held->keys[key]) mn_drive_fail("`%s` is already down", key_name);
        if (mode == 2 && !held->keys[key]) mn_drive_fail("`%s` is already up", key_name);
        if (mode != 2) input_happened(HAPPENED_KEY_DOWN, (uint32_t)key, 0.0, 0.0);
        if (mode != 1) input_happened(HAPPENED_KEY_UP, (uint32_t)key, 0.0, 0.0);
        held->keys[key] = mode == 1;
    } else if (strcmp(name, "mouse") == 0) {
        bool over = !held->left && input_within(held->x, held->y);
        if (count >= 2 && strcmp(words[1], "move") == 0) {
            double x;
            double y;
            if (count != 4 || !drive_number(words[2], MN_WINDOW_LARGEST, &x) ||
                !drive_number(words[3], MN_WINDOW_LARGEST, &y)) {
                mn_drive_fail("`mouse move` takes a position in points, each a number "
                              "from -%d to %d",
                              MN_WINDOW_LARGEST, MN_WINDOW_LARGEST);
            }
            if (!input_within(x, y) && !input_any_button(held)) {
                mn_drive_fail("`%s` is outside the window of %lldx%lld points while no "
                              "button is held; a pointer that leaves is `mouse leave`",
                              text, (long long)win.width, (long long)win.height);
            }
            held->x = x;
            held->y = y;
            held->left = false;
            input_happened(HAPPENED_MOVE, 0, x, y);
        } else if (count == 2 && strcmp(words[1], "leave") == 0) {
            if (!over) mn_drive_fail("`mouse leave` while the pointer is not over the window");
            held->left = true;
            input_happened(HAPPENED_LEAVE, 0, 0.0, 0.0);
        } else {
            int mode = 0; /* 1 down, 2 up, 3 both */
            if (count == 3 && strcmp(words[1], "down") == 0) {
                mode = 1;
            } else if (count == 3 && strcmp(words[1], "up") == 0) {
                mode = 2;
            } else if (count == 2) {
                mode = 3;
            }
            if (mode == 0) {
                mn_drive_fail("`mouse` takes `move` and a position, `down` or `up` and a "
                              "button, `leave`, or a button");
            }
            const char *button_name = words[count - 1];
            int button = input_named(button_names, MN_MOUSE_BUTTON_COUNT, button_name);
            if (button < 0) mn_drive_fail("`%s` is not a mouse button", button_name);
            if (mode != 2 && held->buttons[button]) {
                mn_drive_fail("`%s` is already down", button_name);
            }
            if (mode == 2 && !held->buttons[button]) {
                mn_drive_fail("`%s` is already up", button_name);
            }
            if (mode != 2 && !over && !input_any_button(held)) {
                mn_drive_fail("`%s` while the pointer is not over the window and no "
                              "button is held",
                              text);
            }
            if (mode != 2) {
                input_happened(HAPPENED_BUTTON_DOWN, (uint32_t)button, held->x, held->y);
            }
            if (mode != 1) {
                input_happened(HAPPENED_BUTTON_UP, (uint32_t)button, held->x, held->y);
            }
            held->buttons[button] = mode == 1;
        }
    } else if (strcmp(name, "scroll") == 0) {
        double x;
        double y;
        if (count != 3 || !drive_number(words[1], 1000, &x) ||
            !drive_number(words[2], 1000, &y)) {
            mn_drive_fail("`scroll` takes two numbers of notches, each from -1000 to 1000");
        }
        input_happened(HAPPENED_WHEEL, 0, x, y);
    } else if (strcmp(name, "blur") == 0 || strcmp(name, "focus") == 0) {
        bool focus = name[0] == 'f';
        if (count != 1) mn_drive_fail("`%s` takes nothing", name);
        if (focus && held->focused) {
            mn_drive_fail("`focus` while the window has the focus");
        }
        if (!focus && !held->focused) {
            mn_drive_fail("`blur` while the window does not have the focus");
        }
        if (!focus) {
            memset(held->keys, 0, sizeof held->keys);
            memset(held->buttons, 0, sizeof held->buttons);
        }
        held->focused = focus;
        input_happened(focus ? HAPPENED_FOCUS : HAPPENED_BLUR, 0, 0.0, 0.0);
    } else {
        return false;
    }
    mn_drive_answer_command(text);
    return true;
}

#ifdef MN_RENDER
const char *mn_render_device(struct WGPUSurfaceImpl *surface) {
    return mn_gpu_device_start_rt(surface);
}
#endif

/* Reads MIDNIGHT_WINDOW and MIDNIGHT_GPU. */
void mn_window_start(void) {
    mn_gpu_read_options();
    const char *list = getenv("MIDNIGHT_WINDOW");
    while (list && *list != '\0') {
        size_t len = strcspn(list, ",");
        if (len == 8 && memcmp(list, "headless", 8) == 0) {
            win.headless = true;
        } else if (len == 4 && memcmp(list, "info", 4) == 0) {
            win.info = true;
        } else if (len != 0) {
            mn_say_unknown_word("MIDNIGHT_WINDOW", list, len);
        }
        list += len;
        if (*list == ',') list++;
    }
}

/* The pixels of `points` at a scale of `num / den` pixels a point, halves
 * rounded up. */
static int64_t scaled_by(int64_t points, int64_t num, int64_t den) {
    return (points * num * 2 + den) / (den * 2);
}

static void window_capture(const char *text, const char *file);
#ifdef MN_WINDOW_SHOW
static bool window_present(void);
#endif

/* A color as JSON: `[r,g,b,a]`. */
static void json_color(MnBuilder *b, MnColor color) {
    char text[24];
    int len = snprintf(text, sizeof text, "[%u,%u,%u,%u]", (unsigned)color.r,
                       (unsigned)color.g, (unsigned)color.b, (unsigned)color.a);
    mn_sb_bytes(b, text, len);
}

/* The most draws an answer to `draws` lists. */
#define MN_DRAWS_LISTED 100

/* Whether `draws` lists a draw: every draw but those of nothing and
 * continuations. */
static bool draw_listed(const MnDraw *draw) {
    uint32_t kind = draw->kind & MN_DRAW_KIND;
    return (kind >= MN_DRAW_RECT && kind <= MN_DRAW_TEXT) ||
           (kind >= MN_DRAW_IMAGE && kind <= MN_DRAW_LINE_TAPERED);
}

/* The names of the paints of the kind word, for `Gradient.NAME`. */
static const char *const paint_names[4] = {"", "down", "right", "out"};

/* One listed draw collected for a `draws` / `draws from N` page: the
 * record with its kind masked, its paint, and a gradient's second stop. */
typedef struct PageDraw {
    MnDraw draw;
    uint32_t view;
    float z;
    bool has_z;
    uint32_t paint;
    MnColor to;
} PageDraw;

/* The page entry of the draw `draws[0]`, of which `draws[1]` is the next
 * record of its span when `more` is set. */
static PageDraw page_draw(const MnDraw *draws, bool more, uint32_t view, float z,
                          bool has_z) {
    PageDraw page = {draws[0], view, z, has_z, 0, {0, 0, 0, 0}};
    page.draw.kind = draws[0].kind & MN_DRAW_KIND;
    page.paint = (draws[0].kind & MN_DRAW_PAINT) >> MN_DRAW_PAINT_SHIFT;
    if (page.paint != 0) {
        if (page.draw.kind == MN_DRAW_TRIANGLE ||
            page.draw.kind == MN_DRAW_LINE_TAPERED) {
            if (more && draw_is_more(&draws[1])) page.to = draws[1].color;
        } else {
            memcpy(&page.to, &draws[0].n[5], sizeof page.to);
        }
    }
    return page;
}

static void json_view_object(MnBuilder *b) {
    const char *mode = win.frame_view_mode == MN_VIEW_FIT       ? "fit"
                       : win.frame_view_mode == MN_VIEW_INTEGER ? "integer"
                       : win.frame_view_mode == MN_VIEW_EXPAND  ? "expand"
                                                                : "window";
    mn_j_key(b, "view");
    mn_j_lit(b, "{\"mode\":\"");
    mn_j_lit(b, mode);
    mn_j_lit(b, "\"");
    if (win.frame_view_mode != MN_VIEW_WINDOW) {
        mn_j_int(b, "width", win.frame_view_req_w);
        mn_j_int(b, "height", win.frame_view_req_h);
    }
    if (win.frame_view_mode == MN_VIEW_FIT ||
        win.frame_view_mode == MN_VIEW_INTEGER) {
        mn_j_key(b, "letterbox");
        json_color(b, win.frame_letterbox);
    }
    if (win.frame_default_filter != MN_FILTER_CRISP) {
        mn_j_str(b, "filter", filter_name(win.frame_default_filter));
    }
    mn_j_lit(b, "}");
}

/* Answers `draws` with a JSON line: the frame, its background, optional
 * `view` and per-page `states`, the number of draws it lists, and an object
 * for each draw of the page from draw `from`. */
static void draws_json(const DrawList *list, const PageDraw *page,
                       size_t page_len, const char *command, int64_t count,
                       int64_t from) {
    static const char *const shapes[] = {"",         "rect",    "circle",  "line",
                                         "triangle", "text",    "",        "image",
                                         "image",    "rect",    "ellipse", "ellipse",
                                         "line"};
    static const char *const names[][6] = {
        {""},
        {"x", "y", "width", "height"},
        {"x", "y", "radius"},
        {"x1", "y1", "x2", "y2", "width"},
        {"x1", "y1", "x2", "y2", "x3", "y3"},
        {"x", "y", "size"},
        {""},
        {"x", "y", "scale"},
        {"x", "y", "scale"},
        {"x", "y", "width", "height"},
        {"x", "y", "rx", "ry"},
        {"x", "y", "rx", "ry"},
        {"x1", "y1", "x2", "y2", "width"},
    };
    static const int numbers[] = {0, 4, 3, 5, 6, 3, 0, 3, 3, 4, 4, 4, 5};

    MnViewState default_st = {
        .layer = 0,
        .camera = {0.0, 0.0, 0.0, 0.0},
        .has_camera = false,
        .filter = win.frame_default_filter,
    };
    uint32_t page_states[MN_DRAWS_LISTED];
    int draw_state[MN_DRAWS_LISTED];
    size_t page_state_count = 0;
    for (size_t i = 0; i < page_len; i++) {
        uint32_t v = page[i].view;
        const MnViewState *st = &list->views[v];
        if (view_state_eq(st, &default_st)) {
            draw_state[i] = -1;
            continue;
        }
        int found = -1;
        for (size_t k = 0; k < page_state_count; k++) {
            if (page_states[k] == v) {
                found = (int)k;
                break;
            }
        }
        if (found < 0) {
            found = (int)page_state_count;
            page_states[page_state_count++] = v;
        }
        draw_state[i] = found;
    }

    MnBuilder b = {0};
    mn_drive_answer_begin(&b, command, mn_drive_line());
    mn_j_int(&b, "frame_tick", win.frame_tick);
    mn_j_int(&b, "width", win.frame_point_width);
    mn_j_int(&b, "height", win.frame_point_height);
    mn_j_key(&b, "background");
    json_color(&b, win.frame_background);
    if (win.frame_view_mode != MN_VIEW_WINDOW ||
        win.frame_default_filter != MN_FILTER_CRISP) {
        json_view_object(&b);
    }
    if (page_state_count > 0) {
        mn_j_key(&b, "states");
        mn_j_lit(&b, "[");
        for (size_t k = 0; k < page_state_count; k++) {
            const MnViewState *st = &list->views[page_states[k]];
            mn_j_lit(&b, k == 0 ? "{\"layer\":" : ",{\"layer\":");
            mn_sb_int(&b, st->layer);
            if (st->has_camera) {
                mn_j_key(&b, "camera");
                mn_j_lit(&b, "{\"x\":");
                mn_json_float(&b, st->camera.x);
                mn_j_key(&b, "y");
                mn_json_float(&b, st->camera.y);
                mn_j_key(&b, "zoom");
                mn_json_float(&b, st->camera.zoom);
                mn_j_key(&b, "angle");
                mn_json_float(&b, st->camera.angle);
                mn_j_lit(&b, "}");
            }
            if (st->filter != win.frame_default_filter) {
                mn_j_str(&b, "filter", filter_name(st->filter));
            }
            if (st->blend == MN_BLEND_ADD) mn_j_str(&b, "blend", "Add");
            mn_j_lit(&b, "}");
        }
        mn_j_lit(&b, "]");
    }
    mn_j_int(&b, "count", count);
    mn_j_int(&b, "from", from);
    mn_j_key(&b, "draws");
    mn_j_lit(&b, "[");
    for (size_t i = 0; i < page_len; i++) {
        const MnDraw *draw = &page[i].draw;
        mn_j_lit(&b, i == 0 ? "{\"shape\":\"" : ",{\"shape\":\"");
        mn_j_lit(&b, shapes[draw->kind]);
        mn_j_lit(&b, "\"");
        for (int n = 0; n < numbers[draw->kind]; n++) {
            if (draw->kind == MN_DRAW_TEXT && n == 2) {
                uint32_t place[2];
                memcpy(place, &draw->n[3], sizeof place);
                mn_j_key(&b, "text");
                mn_json_bytes(&b, place[1] ? list->text + place[0] : "", place[1]);
            } else if ((draw->kind == MN_DRAW_IMAGE ||
                        draw->kind == MN_DRAW_IMAGE_ROTATED) &&
                       n == 2) {
                uint32_t words[2];
                memcpy(words, &draw->n[3], sizeof words);
                MnImage img = {words[0], words[1]};
                mn_j_key(&b, "image");
                mn_json_image(&b, img);
            }
            mn_j_key(&b, names[draw->kind][n]);
            mn_json_float32(&b, draw->n[n]);
        }
        mn_j_key(&b, "color");
        json_color(&b, draw->color);
        if (page[i].paint != 0) {
            mn_j_str(&b, "gradient", paint_names[page[i].paint]);
            mn_j_key(&b, "to");
            json_color(&b, page[i].to);
        }
        if (draw->kind == MN_DRAW_IMAGE_ROTATED) {
            mn_j_key(&b, "angle");
            mn_json_float32(&b, draw->n[5]);
        } else if (draw->kind == MN_DRAW_RECT_ROTATED ||
                   draw->kind == MN_DRAW_ELLIPSE_ROTATED) {
            mn_j_key(&b, "angle");
            mn_json_float32(&b, draw->n[4]);
        } else if (draw->kind == MN_DRAW_LINE_TAPERED) {
            mn_j_key(&b, "end_width");
            mn_json_float32(&b, draw->n[5]);
        }
        if (page[i].has_z) {
            mn_j_key(&b, "z");
            mn_json_float32(&b, page[i].z);
        }
        if (draw_state[i] >= 0) {
            mn_j_int(&b, "state", draw_state[i]);
        }
        mn_j_lit(&b, "}");
    }
    mn_j_lit(&b, "]");
    mn_j_say(&b);
}

static void emit_view_state_line(const MnViewState *cur, const MnViewState *next) {
    MnBuilder line = {0};
    mn_sb_bytes(&line, "midnight: drive:   View.state(layer: ", 37);
    mn_sb_int(&line, next->layer);
    if (next->has_camera) {
        mn_sb_bytes(&line, ", camera: Camera2D(x: ", 22);
        mn_sb_float(&line, next->camera.x);
        mn_sb_bytes(&line, ", y: ", 5);
        mn_sb_float(&line, next->camera.y);
        mn_sb_bytes(&line, ", zoom: ", 8);
        mn_sb_float(&line, next->camera.zoom);
        mn_sb_bytes(&line, ", angle: ", 9);
        mn_sb_float(&line, next->camera.angle);
        mn_sb_bytes(&line, ")", 1);
    } else if (cur->has_camera) {
        mn_sb_bytes(&line, ", camera: screen", 16);
    }
    if (next->filter != win.frame_default_filter ||
        cur->filter != win.frame_default_filter) {
        const char *fname = filter_name(next->filter);
        mn_sb_bytes(&line, ", filter: Filter::", 18);
        mn_sb_bytes(&line, fname, (int64_t)strlen(fname));
    }
    if (next->blend != MN_BLEND_OVER || cur->blend != MN_BLEND_OVER) {
        if (next->blend == MN_BLEND_ADD) {
            mn_sb_bytes(&line, ", blend: Blend::Add", 19);
        } else {
            mn_sb_bytes(&line, ", blend: Blend::Over", 20);
        }
    }
    mn_sb_bytes(&line, ")\n", 2);
    mn_say(line.bytes, (size_t)line.len);
    free(line.bytes);
}

/* Answers `draws`, `text` as written: the last frame, its background, view
 * configuration, the number of draws it lists, and the page of them from draw
 * `from`. */
static void window_draws(const char *text, int64_t from) {
    static const char *const shapes[] = {"",         "rect",    "circle",  "line",
                                         "triangle", "text",    "",        "",
                                         "",         "rect",    "ellipse", "ellipse",
                                         "line"};
    static const int numbers[] = {0, 4, 3, 5, 6, 3, 0, 0, 0, 4, 4, 4, 5};
    const DrawList *list = &drawing.frame;
    size_t on_device = 0;
    for (size_t s = 0; s < list->span_count; s++) {
        if (list->spans[s].state) on_device++;
    }
    MnDraw *back = NULL;
#ifdef MN_GPU
    if (on_device != 0) {
        MnGpuRecords *fetch = mn_calloc(on_device, sizeof(MnGpuRecords));
        size_t fetched = 0;
        size_t fetched_records = 0;
        for (size_t s = 0; s < list->span_count; s++) {
            const DrawSpan *span = &list->spans[s];
            if (!span->state) continue;
            fetch[fetched].state = span->state;
            fetch[fetched].table = span->table;
            fetch[fetched].slot = span->slot;
            fetch[fetched].count = span->count;
            fetched++;
            fetched_records += span->count;
        }
        back = mn_calloc(fetched_records, sizeof(MnDraw));
        mn_gpu_records_read(fetch, on_device, back);
        free(fetch);
    }
#else
    (void)on_device;
#endif
    PageDraw page[MN_DRAWS_LISTED];
    size_t page_len = 0;
    int64_t count = 0;
    size_t from_back = 0;
    for (size_t s = 0; s < list->span_count; s++) {
        const DrawSpan *span = &list->spans[s];
        const MnDraw *src = span->state ? back + from_back
                                        : list->records.data + span->first;
        const MnDrawKey *keys_src =
            (!span->state && list->has_z) ? list->keys + span->first : NULL;
        for (size_t k = 0; k < span->count; k++) {
            const MnDraw *draw = &src[k];
            if (!draw_listed(draw)) continue;
            if (count >= from && page_len < MN_DRAWS_LISTED) {
                page[page_len++] = page_draw(
                    draw, k + 1 < span->count, span->view,
                    keys_src ? keys_src[k].z : 0.0f,
                    keys_src ? (keys_src[k].has_z != 0) : false);
            }
            count++;
        }
        if (span->state) from_back += span->count;
    }
    free(back);

    if (mn_json_lines) {
        draws_json(list, page, page_len, text, count, from);
        return;
    }
    int64_t shown = (int64_t)page_len;
    char range[64] = "";
    if (shown < count && shown == 0) {
        snprintf(range, sizeof range, ", none from %lld", (long long)from);
    } else if (shown < count) {
        snprintf(range, sizeof range, ", %lld to %lld", (long long)from,
                 (long long)(from + shown - 1));
    }
    mn_drive_answer("%s: %lld tick%s, %lldx%lld, %lld draw%s%s", text,
                    (long long)win.frame_tick, win.frame_tick == 1 ? "" : "s",
                    (long long)win.frame_point_width,
                    (long long)win.frame_point_height, (long long)count,
                    count == 1 ? "" : "s", range);
    MnColor background = win.frame_background;
    mn_drive_answer("  Window.background = Color(%u, %u, %u, %u)",
                    (unsigned)background.r, (unsigned)background.g,
                    (unsigned)background.b, (unsigned)background.a);
    if (win.frame_view_mode != MN_VIEW_WINDOW) {
        const char *mname = win.frame_view_mode == MN_VIEW_FIT       ? "fit"
                            : win.frame_view_mode == MN_VIEW_INTEGER ? "integer"
                                                                     : "expand";
        mn_drive_answer("  View.%s(%lld, %lld)", mname,
                        (long long)win.frame_view_req_w,
                        (long long)win.frame_view_req_h);
        if (win.frame_view_mode == MN_VIEW_FIT ||
            win.frame_view_mode == MN_VIEW_INTEGER) {
            MnColor lb = win.frame_letterbox;
            mn_drive_answer("  View.letterbox = Color(%u, %u, %u, %u)",
                            (unsigned)lb.r, (unsigned)lb.g, (unsigned)lb.b,
                            (unsigned)lb.a);
        }
    }
    if (win.frame_default_filter != MN_FILTER_CRISP) {
        mn_drive_answer("  View.filter = Filter::%s",
                        filter_name(win.frame_default_filter));
    }

    MnViewState cur = {
        .layer = 0,
        .camera = {0.0, 0.0, 0.0, 0.0},
        .has_camera = false,
        .filter = win.frame_default_filter,
    };
    for (size_t i = 0; i < page_len; i++) {
        const MnViewState *st = &list->views[page[i].view];
        if (!view_state_eq(&cur, st)) {
            emit_view_state_line(&cur, st);
            cur = *st;
        }
        const MnDraw *draw = &page[i].draw;
        if (draw->kind == MN_DRAW_TEXT) {
            uint32_t place[2];
            memcpy(place, &draw->n[3], sizeof place);
            MnBuilder line = {0};
            char number[MN_FLOAT_TEXT];
            mn_sb_bytes(&line, "midnight: drive:   Draw.text(", 29);
            for (int n = 0; n < 2; n++) {
                mn_sb_bytes(&line, number,
                            mn_format_number((double)draw->n[n], true, number));
                mn_sb_bytes(&line, ", ", 2);
            }
            mn_sb_quoted_bytes(&line, place[1] ? list->text + place[0] : "", place[1]);
            mn_sb_bytes(&line, ", ", 2);
            mn_sb_bytes(&line, number,
                        mn_format_number((double)draw->n[2], true, number));
            char color[64];
            int color_len = snprintf(color, sizeof color, ", Color(%u, %u, %u, %u)",
                                     (unsigned)draw->color.r, (unsigned)draw->color.g,
                                     (unsigned)draw->color.b, (unsigned)draw->color.a);
            mn_sb_bytes(&line, color, color_len);
            if (page[i].has_z) {
                mn_sb_bytes(&line, ", z: ", 5);
                mn_sb_float32(&line, page[i].z);
            }
            mn_sb_bytes(&line, ")\n", 2);
            mn_say(line.bytes, line.len);
            free(line.bytes);
            continue;
        }
        if (draw->kind == MN_DRAW_IMAGE || draw->kind == MN_DRAW_IMAGE_ROTATED) {
            uint32_t words[2];
            memcpy(words, &draw->n[3], sizeof words);
            MnImage img = {words[0], words[1]};
            MnBuilder line = {0};
            char number[MN_FLOAT_TEXT];
            mn_sb_bytes(&line, "midnight: drive:   Draw.image(", 30);
            for (int n = 0; n < 2; n++) {
                mn_sb_bytes(&line, number,
                            mn_format_number((double)draw->n[n], true, number));
                mn_sb_bytes(&line, ", ", 2);
            }
            mn_sb_image(&line, img);
            mn_sb_bytes(&line, ", ", 2);
            mn_sb_bytes(&line, number,
                        mn_format_number((double)draw->n[2], true, number));
            char color[64];
            int color_len = snprintf(color, sizeof color, ", Color(%u, %u, %u, %u)",
                                     (unsigned)draw->color.r, (unsigned)draw->color.g,
                                     (unsigned)draw->color.b, (unsigned)draw->color.a);
            mn_sb_bytes(&line, color, color_len);
            if (draw->kind == MN_DRAW_IMAGE_ROTATED) {
                mn_sb_bytes(&line, ", angle: ", 9);
                mn_sb_float32(&line, draw->n[5]);
            }
            if (page[i].has_z) {
                mn_sb_bytes(&line, ", z: ", 5);
                mn_sb_float32(&line, page[i].z);
            }
            mn_sb_bytes(&line, ")\n", 2);
            mn_say(line.bytes, (size_t)line.len);
            free(line.bytes);
            continue;
        }
        char line[512];
        int len = snprintf(line, sizeof line, "  Draw.%s(", shapes[draw->kind]);
        for (int n = 0; n < numbers[draw->kind]; n++) {
            len += mn_format_number((double)draw->n[n], true, line + len);
            line[len++] = ',';
            line[len++] = ' ';
        }
        if (page[i].paint != 0) {
            const MnColor *to = &page[i].to;
            len += snprintf(line + len, sizeof line - (size_t)len,
                            "Gradient.%s(Color(%u, %u, %u, %u), Color(%u, %u, %u, %u))",
                            paint_names[page[i].paint], (unsigned)draw->color.r,
                            (unsigned)draw->color.g, (unsigned)draw->color.b,
                            (unsigned)draw->color.a, (unsigned)to->r, (unsigned)to->g,
                            (unsigned)to->b, (unsigned)to->a);
        } else {
            len += snprintf(line + len, sizeof line - (size_t)len,
                            "Color(%u, %u, %u, %u)", (unsigned)draw->color.r,
                            (unsigned)draw->color.g, (unsigned)draw->color.b,
                            (unsigned)draw->color.a);
        }
        if (draw->kind == MN_DRAW_RECT_ROTATED || draw->kind == MN_DRAW_ELLIPSE_ROTATED) {
            memcpy(line + len, ", angle: ", 9);
            len += 9;
            len += mn_format_number((double)draw->n[4], true, line + len);
        } else if (draw->kind == MN_DRAW_LINE_TAPERED) {
            memcpy(line + len, ", end_width: ", 13);
            len += 13;
            len += mn_format_number((double)draw->n[5], true, line + len);
        }
        if (page[i].has_z) {
            memcpy(line + len, ", z: ", 5);
            len += 5;
            len += mn_format_number((double)page[i].z, true, line + len);
        }
        line[len++] = ')';
        line[len] = '\0';
        mn_drive_answer("%s", line);
    }
}

/* Carries out a command of the window, `text` as written and split into
 * `words`, while the window is open. */
void mn_window_command(const char *text, char **words, int count) {
    const char *name = words[0];
    if (strcmp(name, "capture") == 0) {
        const char *file = text + 7;
        while (*file == ' ' || *file == '\t') file++;
        window_capture(text, file);
    } else if (strcmp(name, "resize") == 0 || strcmp(name, "scale") == 0) {
        if (!win.headless) {
            mn_drive_fail("`%s` needs MIDNIGHT_WINDOW=headless", name);
        }
        int64_t new_width = win.width;
        int64_t new_height = win.height;
        int64_t new_num = win.scale_num;
        int64_t new_den = win.scale_den;
        if (name[0] == 'r') {
            int64_t width = count == 3 ? mn_drive_count(words[1], MN_WINDOW_LARGEST) : -1;
            int64_t height = count == 3 ? mn_drive_count(words[2], MN_WINDOW_LARGEST) : -1;
            if (width < 1 || height < 1) {
                mn_drive_fail("`resize` takes a width and a height in points, "
                              "each from 1 to %d",
                              MN_WINDOW_LARGEST);
            }
            new_width = width;
            new_height = height;
        } else {
            /* A decimal number: digits, then optionally a point and at
             * most six digits more. */
            int64_t num = 0;
            int64_t den = 1;
            bool point = false;
            bool digits = false;
            bool bad = count != 2;
            for (const char *c = bad ? "" : words[1]; *c != '\0' && !bad; c++) {
                if (*c == '.' && !point) {
                    point = true;
                } else if (*c >= '0' && *c <= '9' && num < 100000000 &&
                           den < 1000000) {
                    num = num * 10 + (*c - '0');
                    if (point) den *= 10;
                    digits = true;
                } else {
                    bad = true;
                }
            }
            if (bad || !digits || num * 2 < den || num > den * 4) {
                mn_drive_fail("`scale` takes a number from 0.5 to 4");
            }
            new_num = num;
            new_den = den;
        }
        int64_t pixel_width = scaled_by(new_width, new_num, new_den);
        int64_t pixel_height = scaled_by(new_height, new_num, new_den);
        if (pixel_width > MN_WINDOW_LARGEST || pixel_height > MN_WINDOW_LARGEST) {
            mn_drive_fail("a frame of %lldx%lld pixels is larger than %d by %d",
                          (long long)pixel_width, (long long)pixel_height,
                          MN_WINDOW_LARGEST, MN_WINDOW_LARGEST);
        }
        win.width = new_width;
        win.height = new_height;
        win.scale_num = new_num;
        win.scale_den = new_den;
        win.pixel_width = pixel_width;
        win.pixel_height = pixel_height;
        mn_drive_answer_command(text);
    } else if (strcmp(name, "draws") == 0) {
        int64_t from = 0;
        bool paged = count > 1 && strcmp(words[1], "from") == 0;
        if (paged && (count < 3 || !mn_drive_whole(words[2], &from))) {
            mn_drive_fail("draws: `from` takes a draw number from 0 up");
        }
        if (count > 3 || (count > 1 && !paged)) {
            mn_drive_fail("`draws` takes nothing, or `from` and a draw number");
        }
        if (win.frame_dirty) mn_window_render(1.0);
        window_draws(text, from);
    } else if (strcmp(name, "render") == 0) {
        if (win.exited_in_tick) {
            mn_drive_fail("can't `render`: the program exited during a tick");
        }
        double alpha = 1.0;
        if (count == 2) {
            if (words[1][0] == '-' || !drive_number(words[1], 1, &alpha) ||
                alpha < 0.0 || alpha > 1.0) {
                mn_drive_fail("`render` takes nothing, or a number from 0 to 1");
            }
        } else if (count > 2) {
            mn_drive_fail("`render` takes nothing, or a number from 0 to 1");
        }
        mn_window_render(alpha);
#ifdef MN_WINDOW_SHOW
        if (win.shown) window_present();
#endif
#ifdef MN_GPU
        if (!win.shown) mn_gpu_device_submit();
#endif
        if (mn_json_lines) {
            MnBuilder b = {0};
            mn_drive_answer_begin(&b, text, mn_drive_line());
            mn_j_key(&b, "alpha");
            mn_json_float(&b, alpha);
            mn_j_say(&b);
        } else {
            mn_drive_answer("%s", text);
        }
    } else if (strcmp(name, "close") == 0) {
        if (count != 1) mn_drive_fail("`close` takes nothing");
        win.closing = true;
        input_happened(HAPPENED_CLOSE, 0, 0.0, 0.0);
        input.commands.focused = false;
        input.commands.left = true;
        memset(input.commands.keys, 0, sizeof input.commands.keys);
        memset(input.commands.buttons, 0, sizeof input.commands.buttons);
        mn_drive_answer_command(text);
    } else {
        drive_input(text, words, count);
    }
}

/* Makes the frame of the window as the resource has it now, with the draws
 * since the last frame, and begins a new list. */
static void window_frame(void) {
    const MnWindow *window = mn_window_program->window;
    const MnView *view = mn_window_program->view;
    draw_settle();
    window_finalize_list(&drawing.list);
    win.frame_width = (uint32_t)window->pixel_width;
    win.frame_height = (uint32_t)window->pixel_height;
    win.frame_point_width = window->width;
    win.frame_point_height = window->height;
    win.frame_background = window->background;
    win.frame_view_mode = win.view_mode;
    win.frame_view_req_w = win.view_req_w;
    win.frame_view_req_h = win.view_req_h;
    win.frame_vp_x = win.vp_x;
    win.frame_vp_y = win.vp_y;
    win.frame_vp_w = win.vp_w;
    win.frame_vp_h = win.vp_h;
    win.frame_view_w = win.view_w;
    win.frame_view_h = win.view_h;
    win.frame_view_scale = win.view_scale;
    win.frame_letterbox = view->letterbox;
    win.frame_default_filter = view->filter;
    win.frame_tick = mn_time.tick;
    win.frame_number++;
    DrawList frame = drawing.frame;
    drawing.frame = drawing.list;
    drawing.list = frame;
    list_clear(&drawing.list);
    drawing.active_view = 0;
    drawing.slot ^= 1u;
}

/* Shows a window of win.width by win.height points titled `title` and
 * sets the sizes the desktop gave it; or returns why it can't be shown. */
static const char *window_show(MnString title, const char **how) {
#ifndef MN_WINDOW_SHOW
    (void)title;
    (void)how;
    return "the program was built without the window flags";
#else
    if (mn_gpu_options.off) return "MIDNIGHT_GPU has `off`";
    int64_t len = mn_str_bytesize(title);
    char *text = mn_malloc((size_t)len + 1);
    if (len > 0) memcpy(text, title->bytes, (size_t)len);
    text[len] = '\0';
    MnWindowSizes sizes;
    const char *unable =
        mn_window_show(text, win.width, win.height, win.resizable, &sizes, how);
    free(text);
    if (unable) return unable;
    win.shown = true;
    win.width = sizes.width;
    win.height = sizes.height;
    win.pixel_width = sizes.pixel_width;
    win.pixel_height = sizes.pixel_height;
    return NULL;
#endif
}

#ifdef MN_RENDER
/* The last frame, for midnight_render.c and midnight_window.c. */
static MnFrame frame_now(void) {
    const DrawList *list = &drawing.frame;
    if (list->span_count > drawing.view_capacity) {
        drawing.view =
            mn_realloc(drawing.view, mn_mul(list->span_count, sizeof(MnSpan)));
        drawing.view_capacity = list->span_count;
    }
    size_t out_spans = 0;
    for (size_t s = 0; s < list->span_count; s++) {
        const DrawSpan *from = &list->spans[s];
        if (from->nan_z) continue;
        MnSpan *span = &drawing.view[out_spans++];
        memset(span, 0, sizeof *span);
        span->count = from->count;
        span->view = from->view;
        if (from->state) {
            span->on_device.state = from->state;
            span->on_device.table = from->table;
            span->on_device.slot = from->slot;
            span->on_device.count = from->count;
        } else {
            span->records = list->records.data + from->first;
        }
    }
    MnFrame frame = {0};
    frame.width = win.frame_width;
    frame.height = win.frame_height;
    frame.point_width = win.frame_point_width;
    frame.point_height = win.frame_point_height;
    frame.background = win.frame_background;
    frame.view_mode = win.frame_view_mode;
    frame.vp_x = win.frame_vp_x;
    frame.vp_y = win.frame_vp_y;
    frame.vp_w = win.frame_vp_w;
    frame.vp_h = win.frame_vp_h;
    frame.view_w = win.frame_view_w;
    frame.view_h = win.frame_view_h;
    frame.view_scale = win.frame_view_scale;
    frame.letterbox = win.frame_letterbox;
    frame.default_filter = win.frame_default_filter;
    frame.views = list->views;
    frame.view_count = list->view_count;
    frame.spans = drawing.view;
    frame.span_count = out_spans;
    frame.text = list->text;
    frame.text_length = list->text_len;
    frame.number = win.frame_number;
    return frame;
}
#endif

#ifdef MN_WINDOW_SHOW
/* Renders the last frame and shows it on the desktop. */
static bool window_present(void) {
    MnFrame frame = frame_now();
    return mn_window_present(&frame);
}
#endif

/* Takes a shown window off the desktop. */
static void window_hide(void) {
#ifdef MN_WINDOW_SHOW
    if (win.shown) mn_window_close();
#endif
    win.shown = false;
}

void mn_window_open(MnString title, int64_t width, int64_t height,
                    bool resizable, MnLoc loc) {
    if (mn_world.in_tick) {
        mn_panic(loc, "Window.open called while a tick is in progress");
    }
    if (mn_world.defer_depth != 0) {
        mn_panic(loc, "Window.open called inside an `every`");
    }
    if (win.open) mn_panic(loc, "Window.open called while a window is open");
    const char *names[2] = {"width", "height"};
    int64_t sizes[2] = {width, height};
    for (int i = 0; i < 2; i++) {
        if (sizes[i] < 1) {
            mn_panic(loc, "Window.open: a %s of %lld is less than 1", names[i],
                     (long long)sizes[i]);
        }
        if (sizes[i] > MN_WINDOW_LARGEST) {
            mn_panic(loc, "Window.open: a %s of %lld is more than %d", names[i],
                     (long long)sizes[i], MN_WINDOW_LARGEST);
        }
    }
    win.scale_num = 1;
    win.scale_den = 1;
    win.resizable = resizable;
    win.width = width;
    win.height = height;
    win.pixel_width = width;
    win.pixel_height = height;
    const char *how = "headless";
    if (!win.headless) {
        const char *unable = window_show(title, &how);
        if (unable) {
            mn_panic(loc,
                     "Window.open: no window can be shown: %s; set "
                     "MIDNIGHT_WINDOW=headless to run without one",
                     unable);
        }
    }
    win.open = true;
    win.closing = false;
    win.paced = false;
    win.frame_dirty = false;
    win.exited_in_tick = false;
    input.count = 0;
    input_opened(&input.now);
    input_opened(&input.commands);
    input.desktop_left = true;
    if (win.headless || mn_drive_is_active()) {
        input.commands.focused = true;
        input_happened(HAPPENED_FOCUS, 0, 0.0, 0.0);
    }
    MnWindow *window = mn_window_program->window;
    window->width = win.width;
    window->height = win.height;
    window->pixel_width = win.pixel_width;
    window->pixel_height = win.pixel_height;
    window->open = true;
    window->resizable = win.resizable;
    view_update_from_window(window);
    list_clear(&drawing.list);
    window_frame();
#ifdef MN_WINDOW_SHOW
    if (win.shown) window_present();
#endif
    if (win.info && mn_json_lines) {
        /* `how` is `headless`, or the driver and the present mode. */
        size_t driver = strcspn(how, ",");
        MnBuilder b = {0};
        mn_j_begin(&b, "window_opened");
        mn_j_int(&b, "width", win.width);
        mn_j_int(&b, "height", win.height);
        mn_j_int(&b, "pixel_width", win.pixel_width);
        mn_j_int(&b, "pixel_height", win.pixel_height);
        mn_j_key(&b, "shown");
        mn_json_bytes(&b, how, (int64_t)driver);
        if (how[driver] == ',') mn_j_str(&b, "present", how + driver + 2);
        mn_j_bool(&b, "driven", mn_drive_is_active());
        if (!win.resizable) mn_j_bool(&b, "resizable", false);
        mn_j_say(&b);
    } else if (win.info) {
        mn_say_text("midnight: window: %lldx%lld points, %lldx%lld pixels, %s%s\n",
                    (long long)win.width, (long long)win.height,
                    (long long)win.pixel_width, (long long)win.pixel_height, how,
                    win.resizable ? "" : ", fixed");
        if (mn_drive_is_active()) mn_say_text("midnight: window: input from commands\n");
    }
}

#ifdef MN_WINDOW_SHOW
static int64_t monotonic_ns(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (int64_t)now.tv_sec * INT64_C(1000000000) + now.tv_nsec;
}

static void sleep_until_ns(int64_t target_ns, int64_t now_ns) {
    if (target_ns <= now_ns) return;
    fflush(stdout);
#if defined(__APPLE__)
    int64_t wait_ns = target_ns - now_ns;
    struct timespec pause = {(time_t)(wait_ns / INT64_C(1000000000)),
                             (long)(wait_ns % INT64_C(1000000000))};
    struct timespec rem = {0};
    while (nanosleep(&pause, &rem) == -1 && errno == EINTR) {
        pause = rem;
    }
#else
    struct timespec due = {(time_t)(target_ns / INT64_C(1000000000)),
                           (long)(target_ns % INT64_C(1000000000))};
    while (clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &due, NULL) == EINTR) {
    }
#endif
}

static int64_t dt_ns_of(double dt) {
    if (dt < 1e9) {
        int64_t ns = (int64_t)(dt * 1e9);
        return ns > 0 ? ns : 1;
    }
    return INT64_C(1000000000000000000);
}

/* Holds a manual tick of a shown window that is not driven until `Time.dt`
 * after the tick before it was due. A tick that begins late is due when it
 * begins; the first after Window.open begins at once. */
static void window_pace(void) {
    int64_t now_ns = monotonic_ns();
    double dt = mn_time.dt;
    if (!win.paced || !(dt > 0.0)) {
        win.paced = true;
        win.due = now_ns;
        return;
    }
    win.due += dt_ns_of(dt);
    if (win.due <= now_ns) {
        win.due = now_ns;
        return;
    }
    sleep_until_ns(win.due, now_ns);
}

/* Integer-nanosecond fixed-timestep accumulator loop for shown, undriven
 * `World.run`. Returns true when it ran the loop, or false to fall back to the
 * unpaced loop (no window open, headless, or driven). */
bool mn_window_run_shown(void (*step)(void)) {
    if (!win.open || !win.shown || mn_drive_is_active()) return false;
    int64_t last_ns = monotonic_ns();
    int64_t next_present_ns = last_ns;
    int64_t acc_ns = (mn_time.dt > 0.0) ? dt_ns_of(mn_time.dt) : 0;
    bool presented = false;
    while (!mn_world.stop_requested) {
        double dt = mn_time.dt;
        int64_t dt_ns = (dt > 0.0) ? dt_ns_of(dt) : 0;
        int64_t now_ns = monotonic_ns();
        if (mn_window_is_hidden()) {
            if (dt_ns > 0 && acc_ns < dt_ns) {
                int64_t wait_ns = dt_ns - acc_ns;
                if (wait_ns > INT64_C(16666667)) wait_ns = INT64_C(16666667);
                sleep_until_ns(now_ns + wait_ns, now_ns);
                now_ns = monotonic_ns();
            }
            next_present_ns = now_ns;
        } else if (!presented || !mn_window_present_is_fifo()) {
            int64_t period_ns = mn_window_refresh_ns();
            if (period_ns > 0) {
                if (next_present_ns > now_ns) {
                    sleep_until_ns(next_present_ns, now_ns);
                    now_ns = monotonic_ns();
                }
                if (now_ns - next_present_ns >= period_ns) {
                    next_present_ns = now_ns + period_ns;
                } else {
                    next_present_ns += period_ns;
                }
            }
        } else {
            next_present_ns = now_ns;
        }

        int64_t raw_ns = now_ns - last_ns;
        if (raw_ns < 0) raw_ns = 0;
        last_ns = now_ns;
        if (dt_ns > 0) {
            int64_t half_dt = dt_ns / 2;
            int64_t frame_ns = raw_ns;
            int64_t diff_full = raw_ns - dt_ns;
            int64_t diff_half = raw_ns - half_dt;
            if (diff_full >= -INT64_C(200000) && diff_full <= INT64_C(200000)) {
                frame_ns = dt_ns;
            } else if (diff_half >= -INT64_C(200000) &&
                       diff_half <= INT64_C(200000)) {
                frame_ns = half_dt;
            }
            int64_t max_frame_ns = INT64_C(250000000);
            int64_t eight_dt = dt_ns > INT64_C(125000000000000000)
                                   ? INT64_C(1000000000000000000)
                                   : dt_ns * 8;
            if (eight_dt > max_frame_ns) max_frame_ns = eight_dt;
            if (frame_ns > max_frame_ns) frame_ns = max_frame_ns;
            acc_ns += frame_ns;
        }

        MnWindowSizes sizes;
        mn_window_poll(&sizes);
        win.width = sizes.width;
        win.height = sizes.height;
        win.pixel_width = sizes.pixel_width;
        win.pixel_height = sizes.pixel_height;
        if (sizes.closed) {
            win.closing = true;
            if (dt_ns > 0 && acc_ns < dt_ns) acc_ns = dt_ns;
        }

        int ticks = 0;
        if (dt_ns == 0) {
            if (!mn_world.stop_requested) {
                step();
                ticks = 1;
            }
        } else {
            while (acc_ns >= dt_ns && ticks < 8 && !mn_world.stop_requested) {
                step();
                acc_ns -= dt_ns;
                ticks++;
                dt = mn_time.dt;
                if (!(dt > 0.0)) {
                    dt_ns = 0;
                    break;
                }
                dt_ns = dt_ns_of(dt);
            }
            if (ticks == 8 && dt_ns > 0 && acc_ns >= dt_ns) {
                acc_ns = 0;
            }
        }

        presented = false;
        if (win.open && !mn_window_is_hidden() && !mn_world.stop_requested) {
            const MnWindow *window = mn_window_program->window;
            bool skip_static = ticks == 0 &&
                               !mn_world.program->render_uses_alpha &&
                               !win.frame_dirty;
            bool skip_size = win.pixel_width == 0 || win.pixel_height == 0 ||
                             win.pixel_width != window->pixel_width ||
                             win.pixel_height != window->pixel_height;
            if (!skip_static && !skip_size) {
                double alpha = 1.0;
                if (dt_ns > 0) {
                    alpha = (double)acc_ns / (double)dt_ns;
                    if (alpha < 0.0) alpha = 0.0;
                    if (alpha >= 1.0) alpha = nextafter(1.0, 0.0);
                }
                mn_window_render(alpha);
                presented = window_present();
            }
        }
    }
    return true;
}
#endif

/* What happens before the first system of a tick runs. */
void mn_window_tick_begin(bool poll_and_pace) {
    if (!win.open) {
        input.count = 0;
        input_assign();
        return;
    }
    if (mn_drive_is_done()) win.closing = true;
#ifdef MN_WINDOW_SHOW
    if (win.shown && poll_and_pace) {
        if (!mn_drive_is_active()) window_pace();
        MnWindowSizes sizes;
        mn_window_poll(&sizes);
        win.width = sizes.width;
        win.height = sizes.height;
        win.pixel_width = sizes.pixel_width;
        win.pixel_height = sizes.pixel_height;
        if (sizes.closed) win.closing = true;
    }
#else
    (void)poll_and_pace;
#endif
    MnWindow *window = mn_window_program->window;
    if (window->width != win.width || window->height != win.height ||
        window->pixel_width != win.pixel_width ||
        window->pixel_height != win.pixel_height) {
        window->width = win.width;
        window->height = win.height;
        window->pixel_width = win.pixel_width;
        window->pixel_height = win.pixel_height;
        MnWindowResized *event = mn_emit(mn_window_program->resized);
        event->width = win.width;
        event->height = win.height;
        event->pixel_width = win.pixel_width;
        event->pixel_height = win.pixel_height;
    }
    view_update_from_window(window);
    input_apply();
    if (win.closing) {
        input_close();
        input_opened(&input.commands);
    }
    input_assign();
    if (win.closing) {
        win.open = false;
        win.closing = false;
        win.frame_dirty = false;
        window->open = false;
        window_hide();
        list_clear(&drawing.list);
        list_clear(&drawing.frame);
        mn_emit(mn_window_program->closed);
        mn_stop();
    }
}

void mn_window_clear_dirty(void) { win.frame_dirty = false; }

void mn_window_exit_in_tick(void) {
    win.frame_dirty = false;
    win.exited_in_tick = true;
}

/* Runs every render system at `Time.alpha = alpha` and snapshots the new frame. */
void mn_window_render(double alpha) {
    if (!win.open) return;
    mn_time.alpha = alpha;
    list_clear(&drawing.list);
    list_ensure_default_view(&drawing.list);
    drawing.active_view = 0;
    mn_world.in_tick = true;
    const MnProgram *program = mn_world.program;
    for (uint32_t i = 0; i < program->render_system_count; i++) {
        draw_settle();
        drawing.active_view = 0;
        program->render_systems[i]();
    }
    mn_world.in_tick = false;
    mn_time.alpha = 1.0;
    window_frame();
    win.frame_dirty = false;
}

/* What happens when a simulation tick has ended. */
void mn_window_tick_end(void) {
    if (!win.open) return;
    win.frame_dirty = true;
#ifdef MN_WINDOW_SHOW
    if (win.shown && mn_drive_is_active() &&
        (mn_drive_tick_is_last() || mn_world.stop_requested)) {
        mn_window_render(1.0);
        window_present();
    }
#endif
}

/* Presents a shown undriven window after a manual tick. */
void mn_window_manual_present(void) {
#ifdef MN_WINDOW_SHOW
    if (win.open && win.shown && !mn_drive_is_active() &&
        !mn_window_is_hidden()) {
        mn_window_render(1.0);
        window_present();
    }
#endif
}

/* Writes the last frame to `file`, for `capture`, and answers with the
 * number of ticks it is the picture of, its size and the CRC-32 of its
 * pixels. */
static void window_capture(const char *text, const char *file) {
    if (*file == '\0') mn_drive_fail("`capture` takes the name of a file");
#ifndef MN_RENDER
    (void)text;
    mn_drive_fail("can't capture: the program was built without the GPU flags");
#else
    if (win.frame_dirty) mn_window_render(1.0);
    MnFrame frame = frame_now();
    size_t size = (size_t)frame.width * frame.height * 4;
    unsigned char *rgba = mn_drive_hold(mn_malloc(size));
    const char *unable = mn_render_read(&frame, rgba);
    if (unable) mn_drive_fail("can't capture: %s", unable);
    MnPngOut png = {0};
    mn_png_make(&png, frame.width, frame.height, rgba);
    mn_drive_hold(png.data);
    uint32_t crc = mn_crc32(0, rgba, size);
    FILE *out = fopen(file, "wb");
    bool written = out && fwrite(png.data, 1, png.len, out) == png.len;
    if (out && fclose(out) != 0) written = false;
    if (!written) {
        mn_drive_fail("can't capture: can't write %s: %s", file, strerror(errno));
    }
    if (mn_json_lines) {
        char hex[9];
        snprintf(hex, sizeof hex, "%08x", (unsigned)crc);
        MnBuilder b = {0};
        mn_drive_answer_begin(&b, text, mn_drive_line());
        mn_j_str(&b, "file", file);
        mn_j_int(&b, "frame_tick", win.frame_tick);
        mn_j_int(&b, "pixel_width", frame.width);
        mn_j_int(&b, "pixel_height", frame.height);
        mn_j_str(&b, "crc", hex);
        mn_j_say(&b);
        return;
    }
    mn_drive_answer("%s: %lld tick%s, %ux%u, crc %08x", text, (long long)win.frame_tick,
                    win.frame_tick == 1 ? "" : "s", frame.width, frame.height,
                    (unsigned)crc);
#endif
}

/* Releases window state and closes the shown window when the program ends. */
void mn_window_finish_rt(void) {
    free(input.list);
    input.list = NULL;
    input.count = 0;
    input.capacity = 0;
    win.open = false;
    list_free(&drawing.list);
    list_free(&drawing.frame);
    zsort_free();
#ifdef MN_RENDER
    free(drawing.view);
#endif
    memset(&drawing, 0, sizeof drawing);
    window_hide();
#ifdef MN_WINDOW_SHOW
    mn_window_finish();
#endif
#ifdef MN_RENDER
    mn_render_finish();
#endif
}
