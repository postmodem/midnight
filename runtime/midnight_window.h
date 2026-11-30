/*
 * What the rest of the runtime and midnight_window.c need from each other.
 *
 * midnight_window.c is the part of the runtime that shows a window with SDL 3,
 * polls desktop events, manages the WGPUSurface, and blits the offscreen
 * rendered texture from midnight_render.c onto the surface. It is compiled
 * (with midnight_gpu.c, midnight_render.c, and midnight_render_2d.c) only into
 * programs with a window when both MIDNIGHT_GPU_FLAGS and MIDNIGHT_WINDOW_FLAGS
 * are set. MN_WINDOW_SHOW, MN_RENDER, and MN_GPU are then defined and
 * midnight_internal.h includes this header. Generated code never does.
 *
 * Everything here is called from the thread that runs the ticks.
 */

#ifndef MIDNIGHT_WINDOW_H
#define MIDNIGHT_WINDOW_H

#include "midnight_render.h"

/* What the desktop says of a window that is shown. */
typedef struct MnWindowSizes {
    int64_t width;  /* points */
    int64_t height; /* points */
    int64_t pixel_width;
    int64_t pixel_height;
    /* The person at the desktop has asked for the window to be closed. */
    bool closed;
} MnWindowSizes;

/* ---- In midnight_window_state.c ------------------------------------------ */

/* What the desktop says of the keyboard, the mouse and the focus of the
 * shown window, in the order it happened; mn_window_poll calls them. Each
 * is something a command can say, and reaches the program when the next
 * tick begins. A driven window takes its input from its commands, and
 * these then drop what they are given.
 *
 * `key` is the number of a `Key` variant and `button` that of a
 * `MouseButton` variant; positions are in points from the window's top
 * left corner; the wheel is in notches, right and up positive. A move
 * after a leave is the pointer coming back. */
void mn_window_key(uint32_t key, bool down);
void mn_window_button(uint32_t button, bool down, double x, double y);
void mn_window_move(double x, double y);
void mn_window_leave(void);
void mn_window_wheel(double x, double y);
void mn_window_focus(bool gained);

/* ---- In midnight_window.c ------------------------------------------------ */

/* Shows a window of `width` by `height` points titled `title`, with SDL's
 * video driver for Wayland before the one for X11. When `resizable` is false,
 * `SDL_WINDOW_RESIZABLE` is omitted so desktops and tiling window managers
 * keep it at its requested size. Starts the device through mn_render_device
 * when there is none, asking for one that can draw to the window. Returns
 * NULL and the window's sizes in `sizes`, with `how` set to where it is
 * shown and how frames reach it ("wayland, mailbox"); or why no window can
 * be shown, with nothing left open but SDL and the device. Neither string
 * needs to be freed. Call it while no window is shown. */
const char *mn_window_show(const char *title, int64_t width, int64_t height,
                           bool resizable, MnWindowSizes *sizes,
                           const char **how);

/* Takes what has happened to the shown window since the last call: its
 * sizes now, and whether a close was asked for. A change of pixel size
 * configures the surface again, and a display change updates the cached
 * refresh period. */
void mn_window_poll(MnWindowSizes *sizes);

/* Display refresh period in nanoseconds for the shown window's current
 * display (exact rational numerator/denominator when available, falling back
 * to 60 Hz = 16666667 ns). */
int64_t mn_window_refresh_ns(void);

/* Whether SDL reports the shown window as hidden, minimized or occluded. */
bool mn_window_is_hidden(void);

/* Whether the surface's selected present mode is WGPUPresentMode_Fifo. */
bool mn_window_present_is_fifo(void);

/* While a window is shown, visible, and its surface pixel size matches
 * `frame`, records `frame` into the offscreen target via mn_render_record,
 * acquires the surface texture, blits it, submits, and presents. Returns true
 * if presented, or false if skipped (hidden, size mismatch, outdated/lost, or
 * non-fatal timeout). */
bool mn_window_present(const MnFrame *frame);

/* Closes the shown window. */
void mn_window_close(void);

/* Releases everything midnight_window.c made, and shuts SDL down when it
 * was started. Call before mn_render_finish and mn_gpu_device_finish. */
void mn_window_finish(void);

#endif
