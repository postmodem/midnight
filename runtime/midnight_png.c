/*
 * PNG encoding for frame capture: CRC-32, fixed-Huffman deflate, and
 * unfiltered RGBA8 PNG chunks. Compiled only when MN_RENDER is defined.
 */

#include "midnight_internal.h"

#include <stdlib.h>

/* The CRC-32 of PNG and zlib's gzip, continued from `crc` over `len`
 * bytes; 0 to begin. */
uint32_t mn_crc32(uint32_t crc, const unsigned char *bytes, size_t len) {
    /* table[0] steps one byte; table[t] steps a byte followed by t zero
     * bytes, so eight bytes are taken at once. */
    static uint32_t table[8][256];
    if (table[7][1] == 0) {
        for (uint32_t n = 0; n < 256; n++) {
            uint32_t c = n;
            for (int k = 0; k < 8; k++) c = c & 1 ? 0xedb88320u ^ (c >> 1) : c >> 1;
            table[0][n] = c;
        }
        for (int t = 1; t < 8; t++) {
            for (uint32_t n = 0; n < 256; n++) {
                uint32_t c = table[t - 1][n];
                table[t][n] = table[0][c & 0xff] ^ (c >> 8);
            }
        }
    }
    crc = ~crc;
    size_t i = 0;
    for (; i + 8 <= len; i += 8) {
        uint32_t lo = crc ^ ((uint32_t)bytes[i] | (uint32_t)bytes[i + 1] << 8 |
                             (uint32_t)bytes[i + 2] << 16 | (uint32_t)bytes[i + 3] << 24);
        uint32_t hi = (uint32_t)bytes[i + 4] | (uint32_t)bytes[i + 5] << 8 |
                      (uint32_t)bytes[i + 6] << 16 | (uint32_t)bytes[i + 7] << 24;
        crc = table[7][lo & 0xff] ^ table[6][(lo >> 8) & 0xff] ^
              table[5][(lo >> 16) & 0xff] ^ table[4][lo >> 24] ^
              table[3][hi & 0xff] ^ table[2][(hi >> 8) & 0xff] ^
              table[1][(hi >> 16) & 0xff] ^ table[0][hi >> 24];
    }
    for (; i < len; i++) crc = table[0][(crc ^ bytes[i]) & 0xff] ^ (crc >> 8);
    return ~crc;
}

static void png_byte(MnPngOut *out, unsigned char byte) {
    if (out->len == out->capacity) {
        if (out->capacity > SIZE_MAX / 2) mn_out_of_memory();
        out->capacity = out->capacity ? out->capacity * 2 : 4096;
        out->data = mn_realloc(out->data, out->capacity);
    }
    out->data[out->len++] = byte;
}

static void png_u32(MnPngOut *out, uint32_t value) {
    for (int shift = 24; shift >= 0; shift -= 8) png_byte(out, (unsigned char)(value >> shift));
}

/* Writes the `n` low bits of `value`, lowest first. */
static void png_bits(MnPngOut *out, uint32_t value, int n) {
    out->bits |= (uint64_t)value << out->count;
    out->count += n;
    while (out->count >= 8) {
        png_byte(out, (unsigned char)out->bits);
        out->bits >>= 8;
        out->count -= 8;
    }
}

/* Writes a Huffman code of `n` bits, its highest bit first. */
static void png_code(MnPngOut *out, uint32_t code, int n) {
    uint32_t reversed = 0;
    for (int i = 0; i < n; i++) reversed |= ((code >> i) & 1u) << (n - 1 - i);
    png_bits(out, reversed, n);
}

/* A symbol of deflate's fixed literal and length code. */
static void png_symbol(MnPngOut *out, uint32_t symbol) {
    if (symbol < 144) {
        png_code(out, 0x30 + symbol, 8);
    } else if (symbol < 256) {
        png_code(out, 0x190 + symbol - 144, 9);
    } else if (symbol < 280) {
        png_code(out, symbol - 256, 7);
    } else {
        png_code(out, 0xc0 + symbol - 280, 8);
    }
}

/* A copy of `length` bytes, 3 to 258, from `distance` bytes back, 1 to
 * 32768. */
static void png_match(MnPngOut *out, uint32_t length, uint32_t distance) {
    static const uint16_t length_base[29] = {
        3,  4,  5,  6,  7,  8,  9,  10, 11,  13,  15,  17,  19,  23, 27,
        31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258};
    static const uint8_t length_extra[29] = {0, 0, 0, 0, 0, 0, 0, 0, 1, 1,
                                             1, 1, 2, 2, 2, 2, 3, 3, 3, 3,
                                             4, 4, 4, 4, 5, 5, 5, 5, 0};
    static const uint16_t distance_base[30] = {
        1,    2,    3,    4,    5,    7,     9,     13,    17,  25,
        33,   49,   65,   97,   129,  193,   257,   385,   513, 769,
        1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577};
    static const uint8_t distance_extra[30] = {0, 0, 0, 0, 1, 1, 2,  2,  3,  3,
                                               4, 4, 5, 5, 6, 6, 7,  7,  8,  8,
                                               9, 9, 10, 10, 11, 11, 12, 12, 13, 13};
    int l = 28;
    while (length_base[l] > length) l--;
    png_symbol(out, 257 + (uint32_t)l);
    png_bits(out, length - length_base[l], length_extra[l]);
    int d = 29;
    while (distance_base[d] > distance) d--;
    png_code(out, (uint32_t)d, 5);
    png_bits(out, distance - distance_base[d], distance_extra[d]);
}

/* How many bytes from `at`, at most 258, equal those `distance` bytes
 * before them. */
static uint32_t png_run(const unsigned char *raw, size_t at, size_t end,
                        size_t distance) {
    if (distance == 0 || distance > 32768 || at < distance) return 0;
    uint32_t length = 0;
    while (length < 258 && at + length < end &&
           raw[at + length] == raw[at + length - distance]) {
        length++;
    }
    return length;
}

/* Writes a chunk of the PNG from `out->data[start]` on: its length and
 * type were written before the data, and its CRC follows. */
static void png_chunk_end(MnPngOut *out, size_t start) {
    size_t length = out->len - start - 4;
    for (int i = 0; i < 4; i++) {
        out->data[start - 4 + i] = (unsigned char)(length >> (24 - 8 * i));
    }
    png_u32(out, mn_crc32(0, out->data + start, out->len - start));
}

static size_t png_chunk_begin(MnPngOut *out, const char *type) {
    png_u32(out, 0);
    size_t start = out->len;
    for (int i = 0; i < 4; i++) png_byte(out, (unsigned char)type[i]);
    return start;
}

/* The PNG file of `rgba`, 8 bits each of red, green, blue and alpha, in
 * `out->data`. Every row is stored unfiltered, and the pixels are one
 * deflate block of fixed codes in which a run of bytes equal to those of
 * the pixel before, or of the pixel above, is a copy. */
void mn_png_make(MnPngOut *out, uint32_t width, uint32_t height,
                 const unsigned char *rgba) {
    static const unsigned char signature[8] = {0x89, 'P', 'N', 'G', '\r', '\n', 0x1a, '\n'};
    for (int i = 0; i < 8; i++) png_byte(out, signature[i]);

    size_t start = png_chunk_begin(out, "IHDR");
    png_u32(out, width);
    png_u32(out, height);
    png_byte(out, 8); /* bits a sample */
    png_byte(out, 6); /* red, green, blue and alpha */
    png_byte(out, 0);
    png_byte(out, 0);
    png_byte(out, 0);
    png_chunk_end(out, start);

    size_t stride = 1 + (size_t)width * 4;
    size_t end = stride * height;
    unsigned char *raw = mn_malloc(end);
    for (uint32_t y = 0; y < height; y++) {
        raw[y * stride] = 0;
        memcpy(raw + y * stride + 1, rgba + (size_t)y * width * 4, (size_t)width * 4);
    }
    start = png_chunk_begin(out, "IDAT");
    png_byte(out, 0x78);
    png_byte(out, 0x01);
    png_bits(out, 1, 1); /* the last block */
    png_bits(out, 1, 2); /* of fixed codes */
    size_t at = 0;
    while (at < end) {
        uint32_t left = png_run(raw, at, end, 4);
        uint32_t up = png_run(raw, at, end, stride);
        uint32_t length = left >= up ? left : up;
        if (length >= 3) {
            png_match(out, length, left >= up ? 4 : (uint32_t)stride);
            at += length;
        } else {
            png_symbol(out, raw[at++]);
        }
    }
    png_symbol(out, 256);
    if (out->count > 0) png_bits(out, 0, 8 - out->count);
    uint32_t a = 1;
    uint32_t b = 0;
    /* 5552 bytes is the most that can be summed before `b` could pass
     * 2^32 - 1, so the remainders are taken once per 5552 bytes. */
    for (size_t i = 0; i < end;) {
        size_t stop = end - i > 5552 ? i + 5552 : end;
        for (; i < stop; i++) {
            a += raw[i];
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    png_u32(out, (b << 16) | a);
    free(raw);
    png_chunk_end(out, start);

    start = png_chunk_begin(out, "IEND");
    png_chunk_end(out, start);
}
