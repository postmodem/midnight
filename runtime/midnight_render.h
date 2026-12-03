/*
 * What the rest of the runtime, midnight_render.c, midnight_render_2d.c, and
 * midnight_window.c need from each other.
 *
 * midnight_render.c and midnight_render_2d.c render a frame into an offscreen
 * RGBA8Unorm texture on the wgpu-native device and read it back for `capture`.
 * They use no SDL 3 and no WGPUSurface, and are compiled (with midnight_gpu.c
 * and midnight_png.c) into any program with a window when MIDNIGHT_GPU_FLAGS
 * is set. MN_RENDER and MN_GPU are then defined and midnight_internal.h
 * includes this header. Generated code never does.
 *
 * Everything here is called from the thread that runs the ticks.
 */

#ifndef MIDNIGHT_RENDER_H
#define MIDNIGHT_RENDER_H

#include "midnight_rt.h"

#include "midnight_gpu.h"

struct WGPUSurfaceImpl;
struct WGPUCommandEncoderImpl;
struct WGPUTextureViewImpl;

/* Draw records of a frame: `count` records in CPU memory at `records`, or,
 * when `records` is NULL, the records a GPU block wrote on the device,
 * `on_device`. `view` indexes `MnFrame.views`. */
typedef struct MnSpan {
    const MnDraw *records;
    size_t count;
    MnGpuRecords on_device;
    uint32_t view;
} MnSpan;

/* A frame: the window's size, logical view geometry, background, view states
 * and draws after a render pass, span after span, each record in painter's
 * order. The background and letterbox alphas are ignored. The spans stay valid
 * until the next frame is made, and so do the bytes of its text: a record of
 * kind MN_DRAW_TEXT names its string by offset and length in `text`. Records
 * on the device are never of text. */
typedef struct MnFrame {
    uint32_t width;  /* pixels, 1 to MN_WINDOW_LARGEST */
    uint32_t height; /* pixels, 1 to MN_WINDOW_LARGEST */
    int64_t point_width;
    int64_t point_height;
    MnColor background;
    MnViewMode view_mode;
    int64_t vp_x;
    int64_t vp_y;
    int64_t vp_w;
    int64_t vp_h;
    double view_w;
    double view_h;
    double view_scale;
    MnColor letterbox;
    uint8_t default_filter;
    const MnViewState *views;
    size_t view_count;
    const MnSpan *spans;
    size_t span_count;
    const char *text;
    size_t text_length;
    /* Goes up with every frame the runtime makes. */
    uint64_t number;
} MnFrame;

/* ---- In midnight_window_state.c ------------------------------------------ */

/* Starts the device, fitting `surface` when that is not NULL, unless it has
 * been asked for before or MIDNIGHT_GPU has `off`, and prints MIDNIGHT_GPU's
 * `info` line. Returns the device's name, or NULL when there is none. */
const char *mn_render_device(struct WGPUSurfaceImpl *surface);

/* ---- In midnight_render.c ------------------------------------------------ */

/* Ensures the offscreen color texture matches `frame->width` by `frame->height`
 * and records every render pass for `frame` into it. Returns the active command
 * encoder (which may be replaced if record chunking flushed intermediate
 * passes). */
struct WGPUCommandEncoderImpl *mn_render_record(
    struct WGPUCommandEncoderImpl *encoder, const MnFrame *frame);

/* Returns the offscreen target texture view and stores its generation serial
 * in `*serial` (when non-NULL), incremented whenever the offscreen texture is
 * recreated so surface blitting rebuilds its bind group only on resize. */
struct WGPUTextureViewImpl *mn_render_target_view(uint64_t *serial);

/* Writes the pixels of `frame` to `rgba`, width * height * 4 bytes, rows
 * from the top: reads the offscreen texture back, after rendering the frame
 * into it when it holds another. Starts the device through mn_render_device
 * when there is none. Returns NULL, or why the frame can't be read. */
const char *mn_render_read(const MnFrame *frame, unsigned char *rgba);

/* Releases pass backends, the offscreen texture, and the readback buffer.
 * Call before mn_gpu_device_finish. */
void mn_render_finish(void);

#ifdef MN_LIGHT
struct WGPUTextureImpl;

/* What the light step of a frame uses beside the offscreen texture, which
 * it copies from: the light target (rgba16float), where a layer's light
 * adds up, and the copy of the frame (RGBA8Unorm), each the size of the
 * offscreen texture. `serial` goes up whenever they are made again. */
typedef struct MnLightTargets {
    struct WGPUTextureImpl *frame;
    struct WGPUTextureImpl *copy;
    struct WGPUTextureViewImpl *copy_view;
    struct WGPUTextureViewImpl *light_view;
    uint64_t serial;
} MnLightTargets;

/* Gives the light target and the copy of the offscreen texture, made at the
 * first call and made again with the offscreen texture when its size
 * changes. Called while mn_render_record records a frame. */
void mn_render_light_targets(MnLightTargets *targets);
#endif

/* ---- In midnight_render_2d.c --------------------------------------------- */

/* Records the 2D shape/text/image render pass for `frame` into `target`.
 * Returns the active command encoder. */
struct WGPUCommandEncoderImpl *mn_render_2d_record(
    struct WGPUCommandEncoderImpl *encoder,
    struct WGPUTextureViewImpl *target, const MnFrame *frame);

/* Releases the 2D pipeline and its GPU buffers. */
void mn_render_2d_finish(void);

#ifdef MN_IMAGES
/* ---- In midnight_images.c ------------------------------------------------ */

/* Every declared image's texels, four bytes each, in declaration order, and
 * their size in bytes: at least four. */
extern const uint8_t mn_image_bytes[];
extern const size_t mn_image_bytes_size;
#endif

#endif
