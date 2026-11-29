# Reading a PNG file

How `midnight` reads PNG files declared with `Image` and `Sheet`.

A file is a PNG as the PNG specification (third edition) defines it. The same
bytes give the same image on every machine.

- **Accepted.** Every color type and bit depth the specification pairs:
  grayscale at 1, 2, 4, 8 and 16 bits; truecolor at 8 and 16; indexed at 1, 2,
  4 and 8; grayscale with alpha and truecolor with alpha at 8 and 16;
  interlaced (Adam7) or not.
- **Chunks.** `IHDR`, `PLTE`, `tRNS`, `IDAT` and `IEND` are read. Every chunk's
  CRC-32 is checked. Any other chunk the specification's naming marks as
  critical is an error; every other chunk is skipped.
- **Order.** `IHDR` comes first, once, 13 bytes long. `PLTE` comes at most
  once, before the first `IDAT`, with 1 to 256 entries of 3 bytes; in a
  grayscale file it is an error, and in a truecolor file it is skipped. `tRNS`
  comes at most once, after `PLTE` and before the first `IDAT`; in a file with
  alpha samples it is skipped. The `IDAT` chunks follow one another with no
  chunk between them. `IEND` has length 0 and ends the picture, and what
  follows it is not read. A chunk's length is at most 2^31 - 1. Anything else
  is an error of a damaged file.
- **The header.** A width or height of 0, a color type and bit depth the
  specification does not pair, and a compression, filter or interlace method it
  does not have are errors of a damaged file.
- **The data.** The `IDAT` chunks hold one zlib stream (RFC 1950, with method
  8, a window of at most 32,768 bytes and no preset dictionary) of deflate data
  (RFC 1951). Its Adler-32 is checked. A stream that ends early, that holds
  more or fewer bytes than the header's size needs, or that is followed by more
  bytes in `IDAT`, is an error. Each row's filter is one of the five (0 to 4).
- **To four bytes a texel.** A gray sample `g` is the color `g`, `g`, `g`. An
  indexed sample is its entry of `PLTE`; an index with no entry is an error. A
  sample of `d` bits, `d` below 8, becomes `v * 255 / (2^d - 1)`, which is
  exact. A sample of 16 bits becomes `(v * 255 + 32767) / 65535`, the whole
  number part: the nearest byte.
- **Alpha.** An alpha sample is the texel's `a`, converted as a color sample
  is. With no alpha samples, `a` is 255, except for `tRNS`. For an indexed
  image it gives the `a` of the first entries of the palette, and the entries
  it does not reach have 255; one longer than the palette is an error. For
  grayscale it is 2 bytes and for truecolor 6, another length is an error, and
  it names one color, compared at the file's own bit depth, whose texels get an
  `a` of 0.
- **The bytes are sRGB**, as a `Color`'s are. `gAMA`, `cHRM`, `iCCP`, `sRGB`
  and `cICP` are not read, and neither is anything else that would change a
  color. Reading changes no byte of the file's samples beyond the depth
  conversions above.
- **An animated PNG** is the picture its `IDAT` chunks hold, the one a viewer
  without animation shows (`acTL`, `fcTL` and `fdAT` are ancillary and skipped).
- **Size.** Each side is from 1 to 8192 texels. The header is checked before
  anything is decoded, and no more memory is asked for than the header's size
  needs.

## Diagnostics

A file that is not read gives one compile error at the string that names it:

| The file | Message | Label |
| -------- | ------- | ----- |
| begins `FF D8 FF` | `` `art/hero.jpg` is a JPEG file `` | `images are PNG files` |
| begins `GIF87a` or `GIF89a`; `BM` followed by a 4-byte little-endian length equal to the file's length; `RIFF` with `WEBP` at byte 8; `qoif` | the same with `a GIF file`, `a BMP file`, `a WebP file`, `a QOI file` | `images are PNG files` |
| is empty, or begins any other way than a PNG does | `` `art/hero.png` is not a PNG file `` | `images are PNG files` |
| has a side above 8192 | `` `art/map.png` is 9000 by 600 texels `` | `an image has at most 8192 texels a side` |
| breaks any other rule above | `` `art/hero.png` is damaged: `` and what failed (a chunk's CRC, a chunk out of place, the header, the compressed data, more or fewer pixels than the header says) | `save it again as a PNG` |
