/*
 * Offscreen frame target, render pass orchestration, and readback for capture.
 * See midnight_render.h. Uses wgpu-native only (no SDL 3, no WGPUSurface).
 */

#include "midnight_render.h"

#include <stdarg.h>
#include <string.h>

#include <webgpu/webgpu.h>
#include <webgpu/wgpu.h>

static struct {
    /* The offscreen RGBA8Unorm texture and the number of the frame it holds,
     * when `holds`. `serial` increments every time the texture is recreated. */
    WGPUTexture texture;
    WGPUTextureView view;
    uint32_t width;
    uint32_t height;
    uint64_t serial;
    uint64_t drawn;
    bool holds;
    /* Where the frame is copied to be read back, and its size in bytes. */
    WGPUBuffer readback;
    uint64_t readback_size;
#ifdef MN_LIGHT
    /* The light target and the copy of the frame, the texture's size when
     * made; `light_serial` goes up every time they are made. */
    WGPUTexture light;
    WGPUTextureView light_view;
    WGPUTexture copy;
    WGPUTextureView copy_view;
    uint64_t light_serial;
#endif
} render_state;

static _Noreturn void render_fail(const char *format, ...)
    __attribute__((format(printf, 1, 2)));

static _Noreturn void render_fail(const char *format, ...) {
    va_list args;
    va_start(args, format);
    mn_device_fail(true, format, args);
}

static void frame_size_check(const MnFrame *frame) {
    if (frame->width > MN_WINDOW_LARGEST || frame->height > MN_WINDOW_LARGEST) {
        render_fail("the desktop made the window %ux%u pixels, larger than %d by %d",
                    frame->width, frame->height, MN_WINDOW_LARGEST,
                    MN_WINDOW_LARGEST);
    }
}

#ifdef MN_LIGHT
static void light_targets_drop(void) {
    if (render_state.light_view) wgpuTextureViewRelease(render_state.light_view);
    if (render_state.copy_view) wgpuTextureViewRelease(render_state.copy_view);
    if (render_state.light) {
        wgpuTextureDestroy(render_state.light);
        wgpuTextureRelease(render_state.light);
    }
    if (render_state.copy) {
        wgpuTextureDestroy(render_state.copy);
        wgpuTextureRelease(render_state.copy);
    }
    render_state.light_view = NULL;
    render_state.copy_view = NULL;
    render_state.light = NULL;
    render_state.copy = NULL;
}

/* A texture of the offscreen texture's size, or the renderer's failure. */
static WGPUTexture light_texture(WGPUTextureFormat format, WGPUTextureUsage usage,
                                 const char *what) {
    WGPUTextureDescriptor descriptor = {0};
    descriptor.usage = usage;
    descriptor.dimension = WGPUTextureDimension_2D;
    descriptor.size = (WGPUExtent3D){render_state.width, render_state.height, 1};
    descriptor.format = format;
    descriptor.mipLevelCount = 1;
    descriptor.sampleCount = 1;
    WGPUTexture texture = wgpuDeviceCreateTexture(mn_gpu_device(), &descriptor);
    if (!texture) {
        render_fail("can't make %s of %ux%u pixels", what, render_state.width,
                    render_state.height);
    }
    return texture;
}

void mn_render_light_targets(MnLightTargets *targets) {
    if (!render_state.light) {
        render_state.light = light_texture(
            WGPUTextureFormat_RGBA16Float,
            WGPUTextureUsage_RenderAttachment | WGPUTextureUsage_TextureBinding,
            "a light target");
        render_state.copy = light_texture(
            WGPUTextureFormat_RGBA8Unorm,
            WGPUTextureUsage_CopyDst | WGPUTextureUsage_TextureBinding, "a copy of a frame");
        render_state.light_view = wgpuTextureCreateView(render_state.light, NULL);
        render_state.copy_view = wgpuTextureCreateView(render_state.copy, NULL);
        if (!render_state.light_view || !render_state.copy_view) {
            render_fail("can't make a view of a light target");
        }
        render_state.light_serial++;
    }
    targets->frame = render_state.texture;
    targets->copy = render_state.copy;
    targets->copy_view = render_state.copy_view;
    targets->light_view = render_state.light_view;
    targets->serial = render_state.light_serial;
}
#endif

static void frame_texture_drop(void) {
#ifdef MN_LIGHT
    light_targets_drop();
#endif
    if (render_state.view) wgpuTextureViewRelease(render_state.view);
    if (render_state.texture) {
        wgpuTextureDestroy(render_state.texture);
        wgpuTextureRelease(render_state.texture);
    }
    render_state.view = NULL;
    render_state.texture = NULL;
    render_state.width = 0;
    render_state.height = 0;
    render_state.holds = false;
}

static void frame_texture_size(uint32_t width, uint32_t height) {
    if (render_state.texture && render_state.width == width &&
        render_state.height == height) {
        return;
    }
    frame_texture_drop();
    WGPUTextureDescriptor descriptor = {0};
    descriptor.usage = WGPUTextureUsage_RenderAttachment |
                       WGPUTextureUsage_TextureBinding |
                       WGPUTextureUsage_CopySrc;
    descriptor.dimension = WGPUTextureDimension_2D;
    descriptor.size = (WGPUExtent3D){width, height, 1};
    descriptor.format = WGPUTextureFormat_RGBA8Unorm;
    descriptor.mipLevelCount = 1;
    descriptor.sampleCount = 1;
    render_state.texture = wgpuDeviceCreateTexture(mn_gpu_device(), &descriptor);
    if (!render_state.texture) {
        render_fail("can't make a frame of %ux%u pixels", width, height);
    }
    render_state.view = wgpuTextureCreateView(render_state.texture, NULL);
    if (!render_state.view) render_fail("can't make a view of a frame");
    render_state.width = width;
    render_state.height = height;
    render_state.serial++;
}

WGPUCommandEncoder mn_render_record(WGPUCommandEncoder encoder,
                                    const MnFrame *frame) {
    frame_size_check(frame);
    frame_texture_size(frame->width, frame->height);
    encoder = mn_render_2d_record(encoder, render_state.view, frame);
    render_state.drawn = frame->number;
    render_state.holds = true;
    return encoder;
}

WGPUTextureView mn_render_target_view(uint64_t *serial) {
    if (serial) *serial = render_state.serial;
    return render_state.view;
}

static void on_map(WGPUMapAsyncStatus status, WGPUStringView message,
                   void *done, void *unused) {
    (void)message;
    (void)unused;
    *(int *)done = status == WGPUMapAsyncStatus_Success ? 1 : -1;
}

/* Bytes per row of a copy to a buffer: a multiple of 256. */
static uint32_t padded_row(uint32_t width) { return (width * 4 + 255) & ~255u; }

const char *mn_render_read(const MnFrame *frame, unsigned char *rgba) {
    if (!mn_gpu_device() && !mn_render_device(NULL)) {
        return "the program has no device";
    }
    if (frame->width == 0 || frame->height == 0) return "the frame has no pixels";
    frame_size_check(frame);
    WGPUDevice device = mn_gpu_device();
    bool redraw = !render_state.holds || render_state.drawn != frame->number ||
                  render_state.width != frame->width ||
                  render_state.height != frame->height;
    uint32_t row = padded_row(frame->width);
    uint64_t size = (uint64_t)row * frame->height;
    WGPUCommandEncoder encoder = wgpuDeviceCreateCommandEncoder(device, NULL);
    if (!encoder) render_fail("can't make a command encoder");
    if (redraw) {
        encoder = mn_render_record(encoder, frame);
    }
    if (render_state.readback_size < size) {
        if (render_state.readback) {
            wgpuBufferDestroy(render_state.readback);
            wgpuBufferRelease(render_state.readback);
        }
        WGPUBufferDescriptor descriptor = {0};
        descriptor.usage = WGPUBufferUsage_MapRead | WGPUBufferUsage_CopyDst;
        descriptor.size = size;
        render_state.readback = wgpuDeviceCreateBuffer(device, &descriptor);
        if (!render_state.readback) {
            render_fail("can't make a buffer of %llu bytes",
                        (unsigned long long)size);
        }
        render_state.readback_size = size;
    }
    WGPUTexelCopyTextureInfo from = {0};
    from.texture = render_state.texture;
    WGPUTexelCopyBufferInfo to = {0};
    to.buffer = render_state.readback;
    to.layout.bytesPerRow = row;
    to.layout.rowsPerImage = frame->height;
    WGPUExtent3D extent = {frame->width, frame->height, 1};
    wgpuCommandEncoderCopyTextureToBuffer(encoder, &from, &to, &extent);
    mn_gpu_device_submit_commands(wgpuCommandEncoderFinish(encoder, NULL), true);
    wgpuCommandEncoderRelease(encoder);
    mn_gpu_device_wait();

    int done = 0;
    WGPUBufferMapCallbackInfo callback = {0};
    callback.mode = WGPUCallbackMode_AllowProcessEvents;
    callback.callback = on_map;
    callback.userdata1 = &done;
    wgpuBufferMapAsync(render_state.readback, WGPUMapMode_Read, 0, (size_t)size,
                       callback);
    while (done == 0) wgpuDevicePoll(device, true, NULL);
    if (done < 0) render_fail("can't read a frame back");
    const unsigned char *mapped =
        wgpuBufferGetConstMappedRange(render_state.readback, 0, (size_t)size);
    if (!mapped) render_fail("can't read a frame back");
    for (uint32_t y = 0; y < frame->height; y++) {
        memcpy(rgba + (size_t)y * frame->width * 4, mapped + (size_t)y * row,
               (size_t)frame->width * 4);
    }
    wgpuBufferUnmap(render_state.readback);
    return NULL;
}

void mn_render_finish(void) {
    if (mn_gpu_device()) mn_gpu_device_wait();
    mn_render_2d_finish();
    frame_texture_drop();
    if (render_state.readback) {
        wgpuBufferDestroy(render_state.readback);
        wgpuBufferRelease(render_state.readback);
    }
    render_state.readback = NULL;
    render_state.readback_size = 0;
}
