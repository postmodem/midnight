/*
 * Shown window management (SDL 3), WGPUSurface, and offscreen-to-surface blit.
 * See midnight_window.h. Zero shape/text/image rendering logic lives here.
 */

#include "midnight_window.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <SDL3/SDL.h>
#include <webgpu/webgpu.h>
#include <webgpu/wgpu.h>

static struct {
    /* SDL's video part has been started. */
    bool sdl;
    /* The shown window, NULL when there is none; the surface on it and how
     * the surface is configured. */
    SDL_Window *window;
    WGPUSurface surface;
    WGPUSurfaceConfiguration config;
#ifdef __APPLE__
    SDL_MetalView metal;
#endif
    /* SDL says the window is hidden, minimized or occluded. */
    bool hidden;
    /* Cached display refresh period in nanoseconds. */
    int64_t refresh_ns;
    /* What draws the offscreen frame texture over the surface: made for the
     * format in `blit_format`, and a binding of the texture view keyed by
     * `blit_serial`. */
    WGPUTextureFormat blit_format;
    WGPUBindGroupLayout blit_layout;
    WGPURenderPipeline blit;
    WGPUBindGroup blit_group;
    uint64_t blit_serial;
    /* What mn_window_show returns. */
    char how[64];
    char reason[300];
} win;

/* ---- Failures ------------------------------------------------------------ */

static _Noreturn void window_fail(const char *format, ...)
    __attribute__((format(printf, 1, 2)));

static _Noreturn void window_fail(const char *format, ...) {
    va_list args;
    va_start(args, format);
    mn_device_fail(true, format, args);
}

static WGPUStringView view(const char *text) {
    return (WGPUStringView){text, WGPU_STRLEN};
}

static WGPUShaderModule shader_module(const char *code) {
    WGPUShaderSourceWGSL source = {0};
    source.chain.sType = WGPUSType_ShaderSourceWGSL;
    source.code = view(code);
    WGPUShaderModuleDescriptor descriptor = {0};
    descriptor.nextInChain = &source.chain;
    return wgpuDeviceCreateShaderModule(mn_gpu_device(), &descriptor);
}

/* ---- Showing the frame on the surface ------------------------------------ */

/* A triangle that covers the target; each pixel is the frame's pixel at
 * the same place, as it is. */
static const char *BLIT_WGSL =
    "@group(0) @binding(0) var frame: texture_2d<f32>;\n"
    "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {\n"
    "  let x = f32((i << 1u) & 2u);\n"
    "  let y = f32(i & 2u);\n"
    "  return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);\n"
    "}\n"
    "@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {\n"
    "  return textureLoad(frame, vec2<i32>(p.xy), 0);\n"
    "}\n";

static void blit_drop(void) {
    if (win.blit_group) wgpuBindGroupRelease(win.blit_group);
    if (win.blit) wgpuRenderPipelineRelease(win.blit);
    if (win.blit_layout) wgpuBindGroupLayoutRelease(win.blit_layout);
    win.blit_group = NULL;
    win.blit_serial = 0;
    win.blit = NULL;
    win.blit_layout = NULL;
    win.blit_format = WGPUTextureFormat_Undefined;
}

/* Makes the pipeline that draws to a surface of `format`, unless it is
 * made. */
static void blit_make(WGPUTextureFormat format) {
    if (win.blit && win.blit_format == format) return;
    blit_drop();
    WGPUDevice device = mn_gpu_device();
    WGPUShaderModule module = shader_module(BLIT_WGSL);

    WGPUBindGroupLayoutEntry entry = {0};
    entry.binding = 0;
    entry.visibility = WGPUShaderStage_Fragment;
    entry.texture.sampleType = WGPUTextureSampleType_Float;
    entry.texture.viewDimension = WGPUTextureViewDimension_2D;
    WGPUBindGroupLayoutDescriptor layout_descriptor = {0};
    layout_descriptor.entryCount = 1;
    layout_descriptor.entries = &entry;
    win.blit_layout = wgpuDeviceCreateBindGroupLayout(device, &layout_descriptor);
    if (!win.blit_layout) window_fail("can't build the pipeline that shows a frame");
    WGPUPipelineLayoutDescriptor pipeline_layout_descriptor = {0};
    pipeline_layout_descriptor.bindGroupLayoutCount = 1;
    pipeline_layout_descriptor.bindGroupLayouts = &win.blit_layout;
    WGPUPipelineLayout pipeline_layout =
        wgpuDeviceCreatePipelineLayout(device, &pipeline_layout_descriptor);
    if (!pipeline_layout) window_fail("can't build the pipeline that shows a frame");

    WGPUColorTargetState target = {0};
    target.format = format;
    target.writeMask = WGPUColorWriteMask_All;
    WGPUFragmentState fragment = {0};
    fragment.module = module;
    fragment.entryPoint = view("fs");
    fragment.targetCount = 1;
    fragment.targets = &target;
    WGPURenderPipelineDescriptor descriptor = {0};
    descriptor.layout = pipeline_layout;
    descriptor.vertex.module = module;
    descriptor.vertex.entryPoint = view("vs");
    descriptor.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    descriptor.multisample.count = 1;
    descriptor.multisample.mask = ~0u;
    descriptor.fragment = &fragment;
    win.blit = wgpuDeviceCreateRenderPipeline(device, &descriptor);
    if (!win.blit) window_fail("can't build the pipeline that shows a frame");
    wgpuPipelineLayoutRelease(pipeline_layout);
    wgpuShaderModuleRelease(module);
    win.blit_format = format;
}

/* Records the pass that draws the offscreen frame texture over `target`. */
static void blit_record(WGPUCommandEncoder encoder, WGPUTextureView target) {
    uint64_t serial = 0;
    WGPUTextureView source_view = mn_render_target_view(&serial);
    if (!win.blit_group || win.blit_serial != serial) {
        if (win.blit_group) wgpuBindGroupRelease(win.blit_group);
        WGPUBindGroupEntry entry = {0};
        entry.binding = 0;
        entry.textureView = source_view;
        WGPUBindGroupDescriptor descriptor = {0};
        descriptor.layout = win.blit_layout;
        descriptor.entryCount = 1;
        descriptor.entries = &entry;
        win.blit_group = wgpuDeviceCreateBindGroup(mn_gpu_device(), &descriptor);
        win.blit_serial = serial;
    }
    WGPURenderPassColorAttachment attachment = {0};
    attachment.view = target;
    attachment.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    attachment.loadOp = WGPULoadOp_Clear;
    attachment.storeOp = WGPUStoreOp_Store;
    attachment.clearValue = (WGPUColor){0.0, 0.0, 0.0, 1.0};
    WGPURenderPassDescriptor pass_descriptor = {0};
    pass_descriptor.colorAttachmentCount = 1;
    pass_descriptor.colorAttachments = &attachment;
    WGPURenderPassEncoder pass =
        wgpuCommandEncoderBeginRenderPass(encoder, &pass_descriptor);
    wgpuRenderPassEncoderSetPipeline(pass, win.blit);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, win.blit_group, 0, NULL);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
}

/* Submits `encoder`'s commands as one submission. */
static void submit(WGPUCommandEncoder encoder) {
    mn_gpu_device_submit_commands(wgpuCommandEncoderFinish(encoder, NULL), true);
    wgpuCommandEncoderRelease(encoder);
}

bool mn_window_present(const MnFrame *frame) {
    if (frame->width == 0 || frame->height == 0) return false;
    if (!win.window || win.hidden) return false;
    if (win.config.width != frame->width || win.config.height != frame->height) {
        return false;
    }
    WGPUCommandEncoder encoder =
        mn_render_record(wgpuDeviceCreateCommandEncoder(mn_gpu_device(), NULL), frame);
    WGPUSurfaceTexture target = {0};
    wgpuSurfaceGetCurrentTexture(win.surface, &target);
    WGPUTextureView target_view = NULL;
    bool presented = false;
    switch (target.status) {
    case WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal:
    case WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal:
        target_view = wgpuTextureCreateView(target.texture, NULL);
        blit_record(encoder, target_view);
        presented = true;
        break;
    case WGPUSurfaceGetCurrentTextureStatus_Outdated:
    case WGPUSurfaceGetCurrentTextureStatus_Lost:
        wgpuSurfaceConfigure(win.surface, &win.config);
        break;
    case WGPUSurfaceGetCurrentTextureStatus_Timeout:
        break;
    case WGPUSurfaceGetCurrentTextureStatus_OutOfMemory:
    case WGPUSurfaceGetCurrentTextureStatus_DeviceLost:
    case WGPUSurfaceGetCurrentTextureStatus_Error:
        window_fail("the window's surface gave no texture (status %d)",
                    (int)target.status);
    default:
        break;
    }
    /* The frame before is finished before this one is handed over. */
    mn_gpu_device_wait();
    submit(encoder);
    if (target_view) {
        wgpuSurfacePresent(win.surface);
        wgpuTextureViewRelease(target_view);
    }
    if (target.texture) wgpuTextureRelease(target.texture);
    return presented;
}

/* ---- The shown window ---------------------------------------------------- */

/* Whether a display can be reached without guessing one: on Linux and the
 * BSDs a Wayland or X11 display must be named. */
static bool display_named(void) {
#ifdef __APPLE__
    return true;
#else
    const char *names[] = {"WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"};
    for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
        const char *value = getenv(names[i]);
        if (value && *value != '\0') return true;
    }
    return false;
#endif
}

/* Queries the display refresh period in nanoseconds for `win.window`. */
static int64_t query_refresh_ns(void) {
    enum { DEFAULT_REFRESH_NS = 16666667 };
    if (!win.window) return DEFAULT_REFRESH_NS;
    SDL_DisplayID display = SDL_GetDisplayForWindow(win.window);
    if (!display) return DEFAULT_REFRESH_NS;
    const SDL_DisplayMode *mode = SDL_GetCurrentDisplayMode(display);
    if (!mode) return DEFAULT_REFRESH_NS;
    if (mode->refresh_rate_numerator > 0 && mode->refresh_rate_denominator > 0) {
        int64_t period = (int64_t)mode->refresh_rate_denominator *
                         INT64_C(1000000000) /
                         (int64_t)mode->refresh_rate_numerator;
        if (period > 0) return period;
    }
    if (mode->refresh_rate > 0.0f) {
        int64_t period = (int64_t)(1e9 / (double)mode->refresh_rate);
        if (period > 0) return period;
    }
    return DEFAULT_REFRESH_NS;
}

int64_t mn_window_refresh_ns(void) {
    return win.refresh_ns > 0 ? win.refresh_ns : 16666667;
}

bool mn_window_is_hidden(void) { return win.hidden; }

bool mn_window_present_is_fifo(void) {
    return win.config.presentMode == WGPUPresentMode_Fifo;
}

/* A surface on the shown window from the native handles SDL gives for
 * `driver`, or NULL. */
static WGPUSurface surface_for(const char *driver) {
    SDL_PropertiesID props = SDL_GetWindowProperties(win.window);
    WGPUSurfaceDescriptor descriptor = {0};
    WGPUSurfaceSourceWaylandSurface wayland = {0};
    WGPUSurfaceSourceXlibWindow xlib = {0};
#ifdef __APPLE__
    WGPUSurfaceSourceMetalLayer metal = {0};
#endif
    if (strcmp(driver, "wayland") == 0) {
        wayland.chain.sType = WGPUSType_SurfaceSourceWaylandSurface;
        wayland.display = SDL_GetPointerProperty(
            props, SDL_PROP_WINDOW_WAYLAND_DISPLAY_POINTER, NULL);
        wayland.surface = SDL_GetPointerProperty(
            props, SDL_PROP_WINDOW_WAYLAND_SURFACE_POINTER, NULL);
        if (!wayland.display || !wayland.surface) return NULL;
        descriptor.nextInChain = &wayland.chain;
    } else if (strcmp(driver, "x11") == 0) {
        xlib.chain.sType = WGPUSType_SurfaceSourceXlibWindow;
        xlib.display = SDL_GetPointerProperty(
            props, SDL_PROP_WINDOW_X11_DISPLAY_POINTER, NULL);
        xlib.window = (uint64_t)SDL_GetNumberProperty(
            props, SDL_PROP_WINDOW_X11_WINDOW_NUMBER, 0);
        if (!xlib.display || !xlib.window) return NULL;
        descriptor.nextInChain = &xlib.chain;
#ifdef __APPLE__
    } else if (strcmp(driver, "cocoa") == 0) {
        win.metal = SDL_Metal_CreateView(win.window);
        if (!win.metal) return NULL;
        metal.chain.sType = WGPUSType_SurfaceSourceMetalLayer;
        metal.layer = SDL_Metal_GetLayer(win.metal);
        descriptor.nextInChain = &metal.chain;
#endif
    } else {
        return NULL;
    }
    return wgpuInstanceCreateSurface(mn_gpu_instance(), &descriptor);
}

static const char *mode_name(WGPUPresentMode mode) {
    switch (mode) {
    case WGPUPresentMode_Mailbox:
        return "mailbox";
    case WGPUPresentMode_Immediate:
        return "immediate";
    default:
        return "fifo";
    }
}

/* Builds the surface's configuration from what it lists for the device:
 * the first of RGBA8Unorm and BGRA8Unorm, the first of mailbox, FIFO and
 * immediate, opaque when it can be. Returns false when it lists no such
 * format or mode, or can't be drawn to. */
static bool surface_config(void) {
    WGPUSurfaceCapabilities caps = {0};
    if (wgpuSurfaceGetCapabilities(win.surface, mn_gpu_adapter(), &caps) !=
        WGPUStatus_Success) {
        return false;
    }
    WGPUSurfaceConfiguration config = {0};
    config.device = mn_gpu_device();
    config.usage = WGPUTextureUsage_RenderAttachment;
    static const WGPUTextureFormat formats[] = {WGPUTextureFormat_RGBA8Unorm,
                                                WGPUTextureFormat_BGRA8Unorm};
    for (size_t f = 0; f < 2 && !config.format; f++) {
        for (size_t i = 0; i < caps.formatCount; i++) {
            if (caps.formats[i] == formats[f]) config.format = formats[f];
        }
    }
    static const WGPUPresentMode modes[] = {
        WGPUPresentMode_Mailbox, WGPUPresentMode_Fifo, WGPUPresentMode_Immediate};
    for (size_t m = 0; m < 3 && !config.presentMode; m++) {
        for (size_t i = 0; i < caps.presentModeCount; i++) {
            if (caps.presentModes[i] == modes[m]) config.presentMode = modes[m];
        }
    }
    config.alphaMode = WGPUCompositeAlphaMode_Auto;
    for (size_t i = 0; i < caps.alphaModeCount; i++) {
        if (caps.alphaModes[i] == WGPUCompositeAlphaMode_Opaque) {
            config.alphaMode = WGPUCompositeAlphaMode_Opaque;
        }
    }
    bool drawable = (caps.usages & WGPUTextureUsage_RenderAttachment) != 0;
    wgpuSurfaceCapabilitiesFreeMembers(caps);
    if (!config.format || !config.presentMode || !drawable) return false;
    win.config = config;
    return true;
}

/* The shown window's sizes now. */
static void sizes_now(MnWindowSizes *sizes) {
    int width = 0, height = 0, pixel_width = 0, pixel_height = 0;
    SDL_GetWindowSize(win.window, &width, &height);
    SDL_GetWindowSizeInPixels(win.window, &pixel_width, &pixel_height);
    sizes->width = width;
    sizes->height = height;
    sizes->pixel_width = pixel_width;
    sizes->pixel_height = pixel_height;
}

/* Configures the surface for the window's pixel size, when it has one and
 * it is not what the surface has. */
static void surface_size(const MnWindowSizes *sizes) {
    uint32_t width = (uint32_t)sizes->pixel_width;
    uint32_t height = (uint32_t)sizes->pixel_height;
    if (width == 0 || height == 0) return;
    if (width == win.config.width && height == win.config.height) return;
    win.config.width = width;
    win.config.height = height;
    wgpuSurfaceConfigure(win.surface, &win.config);
}

static void key_table_make(void);

const char *mn_window_show(const char *title, int64_t width, int64_t height,
                           bool resizable, MnWindowSizes *sizes,
                           const char **how) {
    if (!display_named()) return "no display was found";
    if (!win.sdl) {
#ifndef __APPLE__
        SDL_SetHint(SDL_HINT_VIDEO_DRIVER, "wayland,x11");
#endif
        SDL_SetHint(SDL_HINT_NO_SIGNAL_HANDLERS, "1");
        SDL_SetHint(SDL_HINT_TOUCH_MOUSE_EVENTS, "0");
        SDL_SetHint(SDL_HINT_PEN_MOUSE_EVENTS, "0");
        SDL_SetHint(SDL_HINT_MOUSE_FOCUS_CLICKTHROUGH, "1");
        if (!SDL_InitSubSystem(SDL_INIT_VIDEO)) return "no display was found";
        key_table_make();
        win.sdl = true;
    }
    SDL_WindowFlags flags = SDL_WINDOW_HIGH_PIXEL_DENSITY;
    if (resizable) flags |= SDL_WINDOW_RESIZABLE;
    win.window = SDL_CreateWindow(title, (int)width, (int)height, flags);
    if (!win.window) {
        snprintf(win.reason, sizeof win.reason, "SDL can't make a window: %s",
                 SDL_GetError());
        return win.reason;
    }
    win.hidden = false;
    win.refresh_ns = query_refresh_ns();
    const char *driver = SDL_GetCurrentVideoDriver();
    if (!driver) driver = "";
    if (!mn_gpu_instance()) {
        mn_window_close();
        return "wgpu-native has no instance";
    }
    win.surface = surface_for(driver);
    if (!win.surface) {
        snprintf(win.reason, sizeof win.reason,
                 "no surface can be made on a window of SDL's `%s`", driver);
        mn_window_close();
        return win.reason;
    }
    if (!mn_gpu_device() && !mn_render_device(win.surface)) {
        mn_window_close();
        return "no device can draw to the desktop";
    }
    if (!surface_config()) {
        snprintf(win.reason, sizeof win.reason, "%s can't draw to the desktop",
                 mn_gpu_device_name());
        mn_window_close();
        return win.reason;
    }
    blit_make(win.config.format);
    sizes_now(sizes);
    sizes->closed = false;
    win.config.width = 0;
    win.config.height = 0;
    surface_size(sizes);
    snprintf(win.how, sizeof win.how, "%s, %s", driver,
             mode_name(win.config.presentMode));
    *how = win.how;
    return NULL;
}

/* The number of the `Key` variant of each SDL scancode below 256, plus
 * one; 0 for a scancode without a `Key`. */
static uint8_t key_of_scancode[256];

static void key_table_make(void) {
    uint8_t key = 0;
#define MN_KEY_SCANCODE(name, usage) key_of_scancode[usage] = ++key;
    MN_KEYS(MN_KEY_SCANCODE)
#undef MN_KEY_SCANCODE
}

/* Whether a mouse event is made by SDL from touch or a pen. */
static bool from_touch_or_pen(SDL_MouseID which) {
    return which == SDL_TOUCH_MOUSEID || which == SDL_PEN_MOUSEID;
}

void mn_window_poll(MnWindowSizes *sizes) {
    SDL_Event event;
    bool closed = false;
    while (SDL_PollEvent(&event)) {
        switch (event.type) {
        case SDL_EVENT_QUIT:
        case SDL_EVENT_WINDOW_CLOSE_REQUESTED:
            closed = true;
            break;
        case SDL_EVENT_KEY_DOWN:
        case SDL_EVENT_KEY_UP: {
            SDL_Scancode code = event.key.scancode;
            if (event.key.repeat || code < 0 || code >= 256) break;
            if (key_of_scancode[code] == 0) break;
            mn_window_key(key_of_scancode[code] - 1u,
                          event.type == SDL_EVENT_KEY_DOWN);
            break;
        }
        case SDL_EVENT_MOUSE_BUTTON_DOWN:
        case SDL_EVENT_MOUSE_BUTTON_UP:
            if (from_touch_or_pen(event.button.which)) break;
            if (event.button.button < 1 ||
                event.button.button > MN_MOUSE_BUTTON_COUNT) {
                break;
            }
            mn_window_button(event.button.button - 1u,
                             event.type == SDL_EVENT_MOUSE_BUTTON_DOWN,
                             event.button.x, event.button.y);
            break;
        case SDL_EVENT_MOUSE_MOTION:
            if (from_touch_or_pen(event.motion.which)) break;
            mn_window_move(event.motion.x, event.motion.y);
            break;
        case SDL_EVENT_MOUSE_WHEEL:
            if (from_touch_or_pen(event.wheel.which)) break;
            mn_window_wheel(event.wheel.x, event.wheel.y);
            break;
        case SDL_EVENT_WINDOW_MOUSE_LEAVE:
            mn_window_leave();
            break;
        case SDL_EVENT_WINDOW_FOCUS_GAINED:
            win.hidden = false;
            mn_window_focus(true);
            break;
        case SDL_EVENT_WINDOW_FOCUS_LOST:
            mn_window_focus(false);
            break;
        case SDL_EVENT_WINDOW_HIDDEN:
        case SDL_EVENT_WINDOW_MINIMIZED:
        case SDL_EVENT_WINDOW_OCCLUDED:
            win.hidden = true;
            break;
        case SDL_EVENT_WINDOW_SHOWN:
        case SDL_EVENT_WINDOW_RESTORED:
        case SDL_EVENT_WINDOW_EXPOSED:
            win.hidden = false;
            break;
        case SDL_EVENT_WINDOW_DISPLAY_CHANGED:
        case SDL_EVENT_WINDOW_MOVED:
            win.refresh_ns = query_refresh_ns();
            break;
        default:
            break;
        }
    }
    sizes_now(sizes);
    sizes->closed = closed;
    surface_size(sizes);
}

void mn_window_close(void) {
    if (win.surface) {
        if (mn_gpu_device()) mn_gpu_device_wait();
        if (win.config.width != 0) wgpuSurfaceUnconfigure(win.surface);
        wgpuSurfaceRelease(win.surface);
    }
    win.surface = NULL;
    win.config = (WGPUSurfaceConfiguration){0};
#ifdef __APPLE__
    if (win.metal) SDL_Metal_DestroyView(win.metal);
    win.metal = NULL;
#endif
    if (win.window) SDL_DestroyWindow(win.window);
    win.window = NULL;
}

/* ---- The end ------------------------------------------------------------- */

void mn_window_finish(void) {
    if (mn_gpu_device()) mn_gpu_device_wait();
    mn_window_close();
    blit_drop();
    if (win.sdl) SDL_Quit();
    win.sdl = false;
}
