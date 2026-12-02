/*
 * The texels of a program's declared images and sheets, which the driver
 * writes into midnight_images.bin beside this file: four bytes each (red,
 * green, blue, alpha), in declaration order. Compiled with -DMN_RENDER and
 * -DMN_IMAGES into a program that draws images, and with nothing else of
 * the runtime: midnight_render.h declares what it defines.
 */

#include <stddef.h>
#include <stdint.h>

extern const uint8_t mn_image_bytes[];
extern const size_t mn_image_bytes_size;

#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wc23-extensions"
#endif
const uint8_t mn_image_bytes[] = {
#embed "midnight_images.bin"
};
#if defined(__clang__)
#pragma clang diagnostic pop
#endif

const size_t mn_image_bytes_size = sizeof mn_image_bytes;
