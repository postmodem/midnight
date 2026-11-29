//! PNG files (the PNG specification, third edition) to RGBA bytes, and
//! deterministic 8-bit RGBA PNG encoding.
//!
//! Reads `IHDR`, `PLTE`, `tRNS`, `IDAT` and `IEND`, verifies every chunk's
//! CRC-32, rejects unknown critical chunks, and skips all other ancillary
//! chunks (including color-space and APNG chunks). Every failure is returned
//! as a `PngError`; no input can panic.

use crate::inflate::{adler32, zlib_decompress};

/// The largest width or height allowed in a declared image.
pub const MAX_SIDE: u32 = 8192;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

/// The validated dimensions of a PNG file from its `IHDR` chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngHeader {
    pub width: u32,
    pub height: u32,
}

/// Decoded 8-bit RGBA texels, rows top to bottom, four bytes per texel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PngImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The recognized non-PNG file formats reported by diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotPngKind {
    Jpeg,
    Gif,
    Bmp,
    WebP,
    Qoi,
    Other,
}

/// Why a PNG file could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PngError {
    NotPng(NotPngKind),
    TooLarge { width: u32, height: u32 },
    Damaged(String),
}

impl PngError {
    /// The diagnostic message for a file named `file_display`.
    pub fn message(&self, file_display: &str) -> String {
        match self {
            PngError::NotPng(NotPngKind::Jpeg) => format!("`{file_display}` is a JPEG file"),
            PngError::NotPng(NotPngKind::Gif) => format!("`{file_display}` is a GIF file"),
            PngError::NotPng(NotPngKind::Bmp) => format!("`{file_display}` is a BMP file"),
            PngError::NotPng(NotPngKind::WebP) => format!("`{file_display}` is a WebP file"),
            PngError::NotPng(NotPngKind::Qoi) => format!("`{file_display}` is a QOI file"),
            PngError::NotPng(NotPngKind::Other) => format!("`{file_display}` is not a PNG file"),
            PngError::TooLarge { width, height } => {
                format!("`{file_display}` is {width} by {height} texels")
            }
            PngError::Damaged(reason) => format!("`{file_display}` is damaged: {reason}"),
        }
    }

    /// The diagnostic label for this error.
    pub fn label(&self) -> &'static str {
        match self {
            PngError::NotPng(_) => "images are PNG files",
            PngError::TooLarge { .. } => "an image has at most 8192 texels a side",
            PngError::Damaged(_) => "save it again as a PNG",
        }
    }
}

/// Full parsed `IHDR` fields used during decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Header {
    width: u32,
    height: u32,
    depth: u8,
    color: u8,
    interlaced: bool,
}

/// Reads and validates the PNG signature, the first `IHDR` chunk, and the
/// size limit without decoding image data.
pub fn read_header(bytes: &[u8]) -> Result<PngHeader, PngError> {
    let mut chunks = Chunks::new(bytes)?;
    let header = match chunks.next_chunk()? {
        Some((b"IHDR", data)) => parse_header(data)?,
        _ => return Err(PngError::Damaged("the first chunk is not `IHDR`".into())),
    };
    Ok(PngHeader {
        width: header.width,
        height: header.height,
    })
}

/// Decodes a PNG file into 8-bit straight-alpha RGBA texels.
pub fn decode(bytes: &[u8]) -> Result<PngImage, PngError> {
    let mut chunks = Chunks::new(bytes)?;
    let header = match chunks.next_chunk()? {
        Some((b"IHDR", data)) => parse_header(data)?,
        _ => return Err(PngError::Damaged("the first chunk is not `IHDR`".into())),
    };
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut seen_plte = false;
    let mut seen_trns = false;
    let mut key: Option<[u16; 3]> = None;
    let mut idat = Idat::Empty;
    // 0: before `IDAT`, 1: in the `IDAT` run, 2: after it.
    let mut idat_state = 0u8;
    loop {
        let Some((kind, data)) = chunks.next_chunk()? else {
            return Err(PngError::Damaged("it ends before `IEND`".into()));
        };
        if kind != b"IDAT" && idat_state == 1 {
            idat_state = 2;
        }
        match kind {
            b"IHDR" => return Err(PngError::Damaged("a second `IHDR` chunk".into())),
            b"PLTE" => {
                if header.color == 0 || header.color == 4 {
                    return Err(PngError::Damaged(
                        "`PLTE` is not allowed in a grayscale PNG".into(),
                    ));
                }
                if seen_plte {
                    return Err(PngError::Damaged("a second `PLTE` chunk".into()));
                }
                if idat_state != 0 || seen_trns {
                    return Err(PngError::Damaged("`PLTE` is out of place".into()));
                }
                if data.is_empty() || !data.len().is_multiple_of(3) || data.len() > 768 {
                    return Err(PngError::Damaged("`PLTE` has a wrong length".into()));
                }
                seen_plte = true;
                if header.color == 3 {
                    palette = data
                        .chunks_exact(3)
                        .map(|c| [c[0], c[1], c[2], 255])
                        .collect();
                }
            }
            b"tRNS" => {
                if seen_trns {
                    return Err(PngError::Damaged("a second `tRNS` chunk".into()));
                }
                if idat_state != 0 {
                    return Err(PngError::Damaged("`tRNS` comes after `IDAT`".into()));
                }
                seen_trns = true;
                match header.color {
                    0 => {
                        if data.len() != 2 {
                            return Err(PngError::Damaged("`tRNS` has a wrong length".into()));
                        }
                        let gray = u16::from_be_bytes([data[0], data[1]]);
                        key = Some([gray, gray, gray]);
                    }
                    2 => {
                        if data.len() != 6 {
                            return Err(PngError::Damaged("`tRNS` has a wrong length".into()));
                        }
                        let sample = |i: usize| u16::from_be_bytes([data[i], data[i + 1]]);
                        key = Some([sample(0), sample(2), sample(4)]);
                    }
                    3 => {
                        if !seen_plte {
                            return Err(PngError::Damaged("`tRNS` comes before `PLTE`".into()));
                        }
                        if data.len() > palette.len() {
                            return Err(PngError::Damaged("`tRNS` has a wrong length".into()));
                        }
                        for (entry, &alpha) in palette.iter_mut().zip(data) {
                            entry[3] = alpha;
                        }
                    }
                    // Color types with alpha samples skip `tRNS`.
                    4 | 6 => {}
                    _ => unreachable!(),
                }
            }
            b"IDAT" => {
                if idat_state == 2 {
                    return Err(PngError::Damaged(
                        "`IDAT` chunks are not consecutive".into(),
                    ));
                }
                idat_state = 1;
                idat.push(data);
            }
            b"IEND" => {
                if !data.is_empty() {
                    return Err(PngError::Damaged("`IEND` is not empty".into()));
                }
                break;
            }
            _ if kind[0] & 0x20 == 0 => {
                let name = String::from_utf8_lossy(kind);
                return Err(PngError::Damaged(format!(
                    "unknown critical chunk `{name}`"
                )));
            }
            _ => {}
        }
    }
    if idat_state == 0 {
        return Err(PngError::Damaged("no `IDAT` chunk".into()));
    }
    if header.color == 3 && !seen_plte {
        return Err(PngError::Damaged(
            "an indexed PNG has no `PLTE` chunk".into(),
        ));
    }
    let passes = passes(&header);
    let raw_size: usize = passes.iter().map(|p| p.height * (1 + p.row_bytes)).sum();
    let mut rows = zlib_decompress(idat.as_slice(), raw_size).map_err(PngError::Damaged)?;
    if rows.len() != raw_size {
        return Err(PngError::Damaged(
            "fewer pixels than the header says".into(),
        ));
    }
    let (width, height) = (header.width as usize, header.height as usize);
    let mut rgba = vec![0u8; width * height * 4];
    let pixel_bytes = usize::from(channels(header.color) * header.depth).div_ceil(8);
    let mut at = 0;
    for pass in &passes {
        let stride = 1 + pass.row_bytes;
        let block = &mut rows[at..at + pass.height * stride];
        at += pass.height * stride;
        unfilter(block, stride, pixel_bytes)?;
        if !header.interlaced {
            for (y, out) in rgba.chunks_exact_mut(width * 4).enumerate() {
                to_rgba(
                    &block[y * stride + 1..(y + 1) * stride],
                    &header,
                    &palette,
                    key,
                    out,
                )?;
            }
            break;
        }
        let mut pixels = vec![0u8; pass.width * 4];
        for y in 0..pass.height {
            let row = &block[y * stride + 1..(y + 1) * stride];
            to_rgba(row, &header, &palette, key, &mut pixels)?;
            let out_y = pass.y0 + y * pass.dy;
            for x in 0..pass.width {
                let out = (out_y * width + pass.x0 + x * pass.dx) * 4;
                rgba[out..out + 4].copy_from_slice(&pixels[x * 4..x * 4 + 4]);
            }
        }
    }
    Ok(PngImage {
        width: header.width,
        height: header.height,
        rgba,
    })
}

/// Concatenated `IDAT` payloads without copying when there is a single chunk.
enum Idat<'a> {
    Empty,
    One(&'a [u8]),
    Many(Vec<u8>),
}

impl<'a> Idat<'a> {
    fn push(&mut self, data: &'a [u8]) {
        match self {
            Idat::Empty => *self = Idat::One(data),
            Idat::One(first) => {
                let mut joined = Vec::with_capacity(first.len() + data.len());
                joined.extend_from_slice(first);
                joined.extend_from_slice(data);
                *self = Idat::Many(joined);
            }
            Idat::Many(joined) => joined.extend_from_slice(data),
        }
    }

    fn as_slice(&self) -> &[u8] {
        match self {
            Idat::Empty => &[],
            Idat::One(slice) => slice,
            Idat::Many(vec) => vec,
        }
    }
}

/// Classifies a non-PNG byte buffer by its leading signature bytes.
fn detect_not_png(bytes: &[u8]) -> NotPngKind {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        NotPngKind::Jpeg
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        NotPngKind::Gif
    } else if bytes.len() >= 6
        && &bytes[..2] == b"BM"
        && u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize == bytes.len()
    {
        NotPngKind::Bmp
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        NotPngKind::WebP
    } else if bytes.starts_with(b"qoif") {
        NotPngKind::Qoi
    } else {
        NotPngKind::Other
    }
}

/// Iterates PNG chunks, checking chunk bounds, type letters, and CRC-32.
struct Chunks<'a> {
    file: &'a [u8],
    at: usize,
}

impl<'a> Chunks<'a> {
    fn new(file: &'a [u8]) -> Result<Chunks<'a>, PngError> {
        if file.len() < 8 || file[..8] != SIGNATURE {
            return Err(PngError::NotPng(detect_not_png(file)));
        }
        Ok(Chunks { file, at: 8 })
    }

    /// Reads the next chunk's type and body, or `None` at end of file.
    #[allow(clippy::type_complexity)]
    fn next_chunk(&mut self) -> Result<Option<(&'a [u8; 4], &'a [u8])>, PngError> {
        let rest = &self.file[self.at..];
        if rest.is_empty() {
            return Ok(None);
        }
        if rest.len() < 12 {
            return Err(PngError::Damaged("it ends inside a chunk".into()));
        }
        let length = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]);
        if length > 0x7fff_ffff {
            return Err(PngError::Damaged("a chunk length is over 2^31 - 1".into()));
        }
        let length = length as usize;
        if rest.len() - 12 < length {
            return Err(PngError::Damaged("it ends inside a chunk".into()));
        }
        let kind: &[u8; 4] = rest[4..8].try_into().expect("four bytes");
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return Err(PngError::Damaged("a chunk type is not four letters".into()));
        }
        let data = &rest[8..8 + length];
        let stored = &rest[8 + length..12 + length];
        let crc = crc32(&rest[4..8 + length]);
        if crc.to_be_bytes() != stored {
            let name = String::from_utf8_lossy(kind);
            return Err(PngError::Damaged(format!(
                "chunk `{name}` fails its CRC check"
            )));
        }
        self.at += 12 + length;
        Ok(Some((kind, data)))
    }
}

/// Validates an `IHDR` chunk body. Checks header validity before the side limit.
fn parse_header(data: &[u8]) -> Result<Header, PngError> {
    if data.len() != 13 {
        return Err(PngError::Damaged("`IHDR` has a wrong length".into()));
    }
    let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    let (depth, color) = (data[8], data[9]);
    if width == 0 || height == 0 || width > 0x7fff_ffff || height > 0x7fff_ffff {
        return Err(PngError::Damaged("invalid image dimensions".into()));
    }
    let depth_ok = match color {
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(depth, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(depth, 8 | 16),
        _ => {
            return Err(PngError::Damaged(format!("unknown color type {color}")));
        }
    };
    if !depth_ok {
        return Err(PngError::Damaged(format!(
            "bit depth {depth} is not allowed for color type {color}"
        )));
    }
    if data[10] != 0 {
        return Err(PngError::Damaged("unknown compression method".into()));
    }
    if data[11] != 0 {
        return Err(PngError::Damaged("unknown filter method".into()));
    }
    if data[12] > 1 {
        return Err(PngError::Damaged("unknown interlace method".into()));
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(PngError::TooLarge { width, height });
    }
    Ok(Header {
        width,
        height,
        depth,
        color,
        interlaced: data[12] == 1,
    })
}

fn channels(color: u8) -> u8 {
    match color {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    }
}

/// One pass of the image: the whole picture, or one of Adam7's seven passes.
struct Pass {
    x0: usize,
    y0: usize,
    dx: usize,
    dy: usize,
    width: usize,
    height: usize,
    row_bytes: usize,
}

/// Non-empty passes in file order.
fn passes(header: &Header) -> Vec<Pass> {
    const ADAM7: [(usize, usize, usize, usize); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    let all = [(0, 0, 1, 1)];
    let shapes: &[(usize, usize, usize, usize)] = if header.interlaced { &ADAM7 } else { &all };
    let (w, h) = (header.width as usize, header.height as usize);
    let bits = usize::from(channels(header.color) * header.depth);
    shapes
        .iter()
        .map(|&(x0, y0, dx, dy)| {
            let width = (w + dx - 1 - x0) / dx;
            let height = (h + dy - 1 - y0) / dy;
            Pass {
                x0,
                y0,
                dx,
                dy,
                width,
                height,
                row_bytes: (width * bits).div_ceil(8),
            }
        })
        .filter(|pass| pass.width > 0 && pass.height > 0)
        .collect()
}

/// Reverses each row's filter in place; every row begins with its filter byte.
fn unfilter(block: &mut [u8], stride: usize, bpp: usize) -> Result<(), PngError> {
    let rows = block.len() / stride;
    for y in 0..rows {
        let (before, rest) = block.split_at_mut(y * stride);
        let prior: &[u8] = if y == 0 {
            &[]
        } else {
            &before[(y - 1) * stride + 1..]
        };
        let (filter, row) = rest[..stride]
            .split_first_mut()
            .expect("a row has its filter byte");
        let up = |i: usize| if y == 0 { 0 } else { prior[i] };
        match *filter {
            0 => {}
            1 => {
                for i in bpp..row.len() {
                    row[i] = row[i].wrapping_add(row[i - bpp]);
                }
            }
            2 => {
                for (i, byte) in row.iter_mut().enumerate() {
                    *byte = byte.wrapping_add(up(i));
                }
            }
            3 => {
                for i in 0..row.len() {
                    let left = if i >= bpp { u16::from(row[i - bpp]) } else { 0 };
                    row[i] = row[i].wrapping_add(((left + u16::from(up(i))) / 2) as u8);
                }
            }
            4 => {
                for i in 0..row.len() {
                    let left = if i >= bpp { row[i - bpp] } else { 0 };
                    let corner = if i >= bpp { up(i - bpp) } else { 0 };
                    row[i] = row[i].wrapping_add(paeth(left, up(i), corner));
                }
            }
            filter => {
                return Err(PngError::Damaged(format!("invalid row filter {filter}")));
            }
        }
    }
    Ok(())
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a16, b16, c16) = (i16::from(a), i16::from(b), i16::from(c));
    let p = a16 + b16 - c16;
    let (pa, pb, pc) = ((p - a16).abs(), (p - b16).abs(), (p - c16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Converts one unfiltered scanline into 8-bit RGBA pixels in `out`.
fn to_rgba(
    row: &[u8],
    header: &Header,
    palette: &[[u8; 4]],
    key: Option<[u16; 3]>,
    out: &mut [u8],
) -> Result<(), PngError> {
    let depth = u32::from(header.depth);
    let n = usize::from(channels(header.color));
    let width = out.len() / 4;
    if header.color == 6 && depth == 8 {
        out.copy_from_slice(row);
        return Ok(());
    }
    let sample = |i: usize| -> u16 {
        match depth {
            16 => u16::from_be_bytes([row[2 * i], row[2 * i + 1]]),
            8 => u16::from(row[i]),
            _ => {
                let bit = i * depth as usize;
                let byte = row[bit / 8];
                u16::from(byte >> (8 - depth as usize - bit % 8)) & ((1 << depth) - 1)
            }
        }
    };
    let to8 = |value: u16| -> u8 {
        match depth {
            8 => value as u8,
            16 => ((u32::from(value) * 255 + 32767) / 65535) as u8,
            _ => (u32::from(value) * 255 / ((1u32 << depth) - 1)) as u8,
        }
    };
    for x in 0..width {
        let pixel: [u8; 4] = match header.color {
            3 => {
                let index = usize::from(sample(x));
                match palette.get(index) {
                    Some(&entry) => entry,
                    None => {
                        return Err(PngError::Damaged(format!(
                            "palette index {index} is out of range"
                        )));
                    }
                }
            }
            0 => {
                let gray = sample(x);
                let alpha = if key.is_some_and(|k| k[0] == gray) {
                    0
                } else {
                    255
                };
                let g = to8(gray);
                [g, g, g, alpha]
            }
            2 => {
                let rgb = [sample(3 * x), sample(3 * x + 1), sample(3 * x + 2)];
                let alpha = if key == Some(rgb) { 0 } else { 255 };
                [to8(rgb[0]), to8(rgb[1]), to8(rgb[2]), alpha]
            }
            4 => {
                let g = to8(sample(2 * x));
                [g, g, g, to8(sample(2 * x + 1))]
            }
            _ => {
                let s = |c: usize| to8(sample(n * x + c));
                [s(0), s(1), s(2), s(3)]
            }
        };
        out[x * 4..x * 4 + 4].copy_from_slice(&pixel);
    }
    Ok(())
}

/// The CRC-32 of PNG chunks (ISO 3309, polynomial 0xedb88320 reflected).
pub fn crc32(bytes: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (n, entry) in table.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *entry = c;
        }
        table
    });
    !bytes.iter().fold(!0u32, |crc, &b| {
        table[((crc ^ u32::from(b)) & 0xff) as usize] ^ (crc >> 8)
    })
}

/// Encodes 8-bit RGBA texels as a deterministic PNG with each texel scaled to
/// `scale` by `scale` pixels.
///
/// Matches the format of `runtime/midnight_png.c`: 8-bit RGBA, unfiltered rows,
/// and one fixed-Huffman deflate block using matches against the pixel to the
/// left or the row above.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8], scale: u32) -> Vec<u8> {
    assert!(
        width >= 1 && height >= 1,
        "image dimensions must be nonzero"
    );
    assert!(scale >= 1, "scale must be at least 1");
    let src_w = width as usize;
    let src_h = height as usize;
    assert_eq!(rgba.len(), src_w * src_h * 4);
    let out_w = width.checked_mul(scale).expect("scaled width overflow");
    let out_h = height.checked_mul(scale).expect("scaled height overflow");
    let scale_usize = scale as usize;

    let stride = 1 + out_w as usize * 4;
    let mut raw = Vec::with_capacity(stride * out_h as usize);
    let mut scanline = Vec::with_capacity(stride);
    for y in 0..src_h {
        scanline.clear();
        scanline.push(0);
        let row = &rgba[y * src_w * 4..(y + 1) * src_w * 4];
        if scale_usize == 1 {
            scanline.extend_from_slice(row);
        } else {
            for texel in row.chunks_exact(4) {
                for _ in 0..scale_usize {
                    scanline.extend_from_slice(texel);
                }
            }
        }
        for _ in 0..scale_usize {
            raw.extend_from_slice(&scanline);
        }
    }

    let mut out = PngWriter::new();
    out.bytes.extend_from_slice(&SIGNATURE);

    let ihdr = out.chunk_begin(*b"IHDR");
    out.u32_be(out_w);
    out.u32_be(out_h);
    out.byte(8);
    out.byte(6);
    out.byte(0);
    out.byte(0);
    out.byte(0);
    out.chunk_end(ihdr);

    let idat = out.chunk_begin(*b"IDAT");
    out.byte(0x78);
    out.byte(0x01);
    out.bits(1, 1); // BFINAL = 1
    out.bits(1, 2); // BTYPE = 1 (fixed Huffman)
    let end = raw.len();
    let mut at = 0usize;
    while at < end {
        let left = match_run(&raw, at, end, 4);
        let up = match_run(&raw, at, end, stride);
        let length = left.max(up);
        if length >= 3 {
            let distance = if left >= up { 4 } else { stride as u32 };
            out.emit_match(length, distance);
            at += length as usize;
        } else {
            out.emit_symbol(u32::from(raw[at]));
            at += 1;
        }
    }
    out.emit_symbol(256);
    out.flush_bits();
    out.u32_be(adler32(&raw));
    out.chunk_end(idat);

    let iend = out.chunk_begin(*b"IEND");
    out.chunk_end(iend);

    out.bytes
}

struct PngWriter {
    bytes: Vec<u8>,
    bits: u64,
    count: u32,
}

impl PngWriter {
    fn new() -> PngWriter {
        PngWriter {
            bytes: Vec::with_capacity(4096),
            bits: 0,
            count: 0,
        }
    }

    fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn u32_be(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    fn bits(&mut self, value: u32, n: u32) {
        self.bits |= u64::from(value) << self.count;
        self.count += n;
        while self.count >= 8 {
            self.byte(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    fn flush_bits(&mut self) {
        if self.count > 0 {
            self.bits(0, 8 - self.count);
        }
    }

    fn code(&mut self, code: u32, n: u32) {
        let reversed = code.reverse_bits() >> (32 - n);
        self.bits(reversed, n);
    }

    fn emit_symbol(&mut self, symbol: u32) {
        if symbol < 144 {
            self.code(0x30 + symbol, 8);
        } else if symbol < 256 {
            self.code(0x190 + symbol - 144, 9);
        } else if symbol < 280 {
            self.code(symbol - 256, 7);
        } else {
            self.code(0xc0 + symbol - 280, 8);
        }
    }

    fn emit_match(&mut self, length: u32, distance: u32) {
        const LENGTH_BASE: [u16; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const LENGTH_EXTRA: [u8; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        const DISTANCE_BASE: [u16; 30] = [
            1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
            1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
        ];
        const DISTANCE_EXTRA: [u8; 30] = [
            0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12,
            12, 13, 13,
        ];
        let mut l = 28usize;
        while u32::from(LENGTH_BASE[l]) > length {
            l -= 1;
        }
        self.emit_symbol(257 + l as u32);
        self.bits(
            length - u32::from(LENGTH_BASE[l]),
            u32::from(LENGTH_EXTRA[l]),
        );
        let mut d = 29usize;
        while u32::from(DISTANCE_BASE[d]) > distance {
            d -= 1;
        }
        self.code(d as u32, 5);
        self.bits(
            distance - u32::from(DISTANCE_BASE[d]),
            u32::from(DISTANCE_EXTRA[d]),
        );
    }

    fn chunk_begin(&mut self, kind: [u8; 4]) -> usize {
        self.u32_be(0);
        let start = self.bytes.len();
        self.bytes.extend_from_slice(&kind);
        start
    }

    fn chunk_end(&mut self, start: usize) {
        let length = (self.bytes.len() - start - 4) as u32;
        self.bytes[start - 4..start].copy_from_slice(&length.to_be_bytes());
        let crc = crc32(&self.bytes[start..]);
        self.u32_be(crc);
    }
}

fn match_run(raw: &[u8], at: usize, end: usize, distance: usize) -> u32 {
    if distance == 0 || distance > 32768 || at < distance {
        return 0;
    }
    let mut length = 0usize;
    while length < 258 && at + length < end && raw[at + length] == raw[at + length - distance] {
        length += 1;
    }
    length as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate::stored_zlib;

    fn make_chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[4..]);
        out.extend_from_slice(&crc.to_be_bytes());
        out
    }

    fn make_ihdr(w: u32, h: u32, depth: u8, color: u8, interlace: u8) -> Vec<u8> {
        let mut data = Vec::with_capacity(13);
        data.extend_from_slice(&w.to_be_bytes());
        data.extend_from_slice(&h.to_be_bytes());
        data.push(depth);
        data.push(color);
        data.push(0);
        data.push(0);
        data.push(interlace);
        make_chunk(*b"IHDR", &data)
    }

    fn make_png(chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        for chunk in chunks {
            out.extend_from_slice(chunk);
        }
        out
    }

    fn minimal_rgba_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut raw = Vec::new();
        for y in 0..h as usize {
            raw.push(0);
            raw.extend_from_slice(&rgba[y * w as usize * 4..(y + 1) * w as usize * 4]);
        }
        make_png(&[
            make_ihdr(w, h, 8, 6, 0),
            make_chunk(*b"IDAT", &stored_zlib(&raw)),
            make_chunk(*b"IEND", &[]),
        ])
    }

    #[test]
    fn crc_of_iend() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }

    #[test]
    fn paeth_needs_signed_arithmetic() {
        assert_eq!(paeth(200, 10, 250), 10);
        assert_eq!(paeth(0, 0, 0), 0);
    }

    #[test]
    fn format_detection_messages_and_labels() {
        let cases: &[(&[u8], NotPngKind, &str)] = &[
            (
                &[0xff, 0xd8, 0xff, 0xe0],
                NotPngKind::Jpeg,
                "is a JPEG file",
            ),
            (b"GIF87a......", NotPngKind::Gif, "is a GIF file"),
            (b"GIF89a......", NotPngKind::Gif, "is a GIF file"),
            (b"BM\x0a\x00\x00\x001234", NotPngKind::Bmp, "is a BMP file"),
            (
                b"BM\x09\x00\x00\x001234",
                NotPngKind::Other,
                "is not a PNG file",
            ),
            (b"BM123", NotPngKind::Other, "is not a PNG file"),
            (
                b"RIFF\x00\x00\x00\x00WEBP",
                NotPngKind::WebP,
                "is a WebP file",
            ),
            (
                b"RIFF\x00\x00\x00\x00WAVE",
                NotPngKind::Other,
                "is not a PNG file",
            ),
            (b"qoif01234567", NotPngKind::Qoi, "is a QOI file"),
            (b"", NotPngKind::Other, "is not a PNG file"),
            (b"hello world", NotPngKind::Other, "is not a PNG file"),
        ];
        for &(bytes, kind, suffix) in cases {
            let err = read_header(bytes).unwrap_err();
            assert_eq!(err, PngError::NotPng(kind));
            assert_eq!(
                err.message("art/hero.png"),
                format!("`art/hero.png` {suffix}")
            );
            assert_eq!(err.label(), "images are PNG files");
            assert_eq!(decode(bytes).unwrap_err(), err);
        }
    }

    #[test]
    fn size_limit_and_error_priority() {
        // 8192 is accepted by read_header.
        let ok_hdr = make_png(&[make_ihdr(8192, 8192, 8, 6, 0)]);
        assert_eq!(
            read_header(&ok_hdr).unwrap(),
            PngHeader {
                width: 8192,
                height: 8192
            }
        );

        // 8193 is TooLarge.
        let too_wide = make_png(&[make_ihdr(9000, 600, 8, 6, 0)]);
        let err = read_header(&too_wide).unwrap_err();
        assert_eq!(
            err,
            PngError::TooLarge {
                width: 9000,
                height: 600
            }
        );
        assert_eq!(
            err.message("art/map.png"),
            "`art/map.png` is 9000 by 600 texels"
        );
        assert_eq!(err.label(), "an image has at most 8192 texels a side");

        let too_tall = make_png(&[make_ihdr(10, 8193, 8, 6, 0)]);
        assert_eq!(
            read_header(&too_tall).unwrap_err(),
            PngError::TooLarge {
                width: 10,
                height: 8193
            }
        );

        // Damaged header takes priority over side > 8192.
        let bad_color_and_huge = make_png(&[make_ihdr(9000, 600, 8, 99, 0)]);
        assert!(matches!(
            read_header(&bad_color_and_huge),
            Err(PngError::Damaged(_))
        ));

        // 0 width or height is Damaged.
        assert!(matches!(
            read_header(&make_png(&[make_ihdr(0, 10, 8, 6, 0)])),
            Err(PngError::Damaged(_))
        ));
        assert!(matches!(
            read_header(&make_png(&[make_ihdr(10, 0, 8, 6, 0)])),
            Err(PngError::Damaged(_))
        ));
        // Over 2^31 - 1 is Damaged (invalid PNG dimension).
        assert!(matches!(
            read_header(&make_png(&[make_ihdr(0x8000_0000, 1, 8, 6, 0)])),
            Err(PngError::Damaged(_))
        ));
    }

    #[test]
    fn header_validation_rules() {
        // Wrong IHDR length.
        let short_ihdr = make_png(&[make_chunk(*b"IHDR", &[0; 12])]);
        let err = read_header(&short_ihdr).unwrap_err();
        assert!(matches!(err, PngError::Damaged(_)));
        assert_eq!(err.label(), "save it again as a PNG");
        assert!(err.message("a.png").starts_with("`a.png` is damaged: "));

        // First chunk not IHDR.
        let no_ihdr = make_png(&[make_chunk(*b"IEND", &[])]);
        assert!(matches!(read_header(&no_ihdr), Err(PngError::Damaged(_))));

        // Invalid color type / bit depth pairs.
        for &(color, depth) in &[
            (0, 3),
            (1, 8),
            (2, 1),
            (2, 4),
            (3, 16),
            (4, 4),
            (5, 8),
            (6, 4),
            (7, 8),
        ] {
            let png = make_png(&[make_ihdr(1, 1, depth, color, 0)]);
            assert!(
                matches!(read_header(&png), Err(PngError::Damaged(_))),
                "color={color} depth={depth} should fail"
            );
        }

        // Bad compression, filter, interlace.
        for (idx, val) in [(10, 1u8), (11, 1), (12, 2)] {
            let mut body = vec![0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0];
            body[idx] = val;
            let png = make_png(&[make_chunk(*b"IHDR", &body)]);
            assert!(matches!(read_header(&png), Err(PngError::Damaged(_))));
        }
    }

    #[test]
    fn chunk_rules_and_ordering() {
        let px = [10, 20, 30, 255];
        let valid = minimal_rgba_png(1, 1, &px);

        // Bad CRC.
        let mut bad_crc = valid.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 1;
        assert!(matches!(decode(&bad_crc), Err(PngError::Damaged(_))));

        // Duplicate IHDR.
        let dup_ihdr = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 1, 2, 3, 4])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&dup_ihdr), Err(PngError::Damaged(_))));

        // PLTE in grayscale (color 0 and color 4) is an error.
        for color in [0u8, 4] {
            let raw = if color == 0 {
                vec![0, 128]
            } else {
                vec![0, 128, 255]
            };
            let png = make_png(&[
                make_ihdr(1, 1, 8, color, 0),
                make_chunk(*b"PLTE", &[255, 0, 0]),
                make_chunk(*b"IDAT", &stored_zlib(&raw)),
                make_chunk(*b"IEND", &[]),
            ]);
            assert!(matches!(decode(&png), Err(PngError::Damaged(_))));
        }

        // PLTE is skipped in truecolor (2) and truecolor+alpha (6).
        let rgb_with_plte = make_png(&[
            make_ihdr(1, 1, 8, 2, 0),
            make_chunk(*b"PLTE", &[1, 2, 3]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 10, 20, 30])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&rgb_with_plte).unwrap().rgba, vec![10, 20, 30, 255]);

        let rgba_with_plte = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"PLTE", &[1, 2, 3]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 10, 20, 30, 40])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&rgba_with_plte).unwrap().rgba, vec![10, 20, 30, 40]);

        // Duplicate PLTE in indexed and truecolor.
        let dup_plte = make_png(&[
            make_ihdr(1, 1, 8, 2, 0),
            make_chunk(*b"PLTE", &[1, 2, 3]),
            make_chunk(*b"PLTE", &[4, 5, 6]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 10, 20, 30])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&dup_plte), Err(PngError::Damaged(_))));

        // PLTE after tRNS in truecolor is out of place.
        let plte_after_trns = make_png(&[
            make_ihdr(1, 1, 8, 2, 0),
            make_chunk(*b"tRNS", &[0, 1, 0, 2, 0, 3]),
            make_chunk(*b"PLTE", &[1, 2, 3]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 10, 20, 30])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(
            decode(&plte_after_trns),
            Err(PngError::Damaged(_))
        ));

        // PLTE invalid lengths (0, not multiple of 3, > 768).
        for bad_len in [0usize, 2, 4, 771] {
            let png = make_png(&[
                make_ihdr(1, 1, 8, 3, 0),
                make_chunk(*b"PLTE", &vec![0u8; bad_len]),
                make_chunk(*b"IDAT", &stored_zlib(&[0, 0])),
                make_chunk(*b"IEND", &[]),
            ]);
            assert!(matches!(decode(&png), Err(PngError::Damaged(_))));
        }

        // Indexed without PLTE.
        let no_plte = make_png(&[
            make_ihdr(1, 1, 8, 3, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&no_plte), Err(PngError::Damaged(_))));

        // tRNS before PLTE in indexed.
        let trns_before_plte = make_png(&[
            make_ihdr(1, 1, 8, 3, 0),
            make_chunk(*b"tRNS", &[100]),
            make_chunk(*b"PLTE", &[10, 20, 30]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(
            decode(&trns_before_plte),
            Err(PngError::Damaged(_))
        ));

        // Duplicate tRNS.
        let dup_trns = make_png(&[
            make_ihdr(1, 1, 8, 0, 0),
            make_chunk(*b"tRNS", &[0, 5]),
            make_chunk(*b"tRNS", &[0, 6]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 5])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&dup_trns), Err(PngError::Damaged(_))));

        // tRNS skipped in alpha types 4 and 6.
        let ga_trns = make_png(&[
            make_ihdr(1, 1, 8, 4, 0),
            make_chunk(*b"tRNS", &[0, 1]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 50, 200])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&ga_trns).unwrap().rgba, vec![50, 50, 50, 200]);

        let rgba_trns = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"tRNS", &[0, 1, 0, 2, 0, 3]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 10, 20, 30, 40])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&rgba_trns).unwrap().rgba, vec![10, 20, 30, 40]);

        // tRNS after IDAT.
        let trns_after_idat = make_png(&[
            make_ihdr(1, 1, 8, 0, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 5])),
            make_chunk(*b"tRNS", &[0, 5]),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(
            decode(&trns_after_idat),
            Err(PngError::Damaged(_))
        ));

        // Non-consecutive IDAT.
        let z = stored_zlib(&[0, 1, 2, 3, 4]);
        let split_idat = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"IDAT", &z[..4]),
            make_chunk(*b"tEXt", b"note"),
            make_chunk(*b"IDAT", &z[4..]),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&split_idat), Err(PngError::Damaged(_))));

        // Consecutive IDATs (including an empty IDAT) succeed.
        let multi_idat = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"IDAT", &[]),
            make_chunk(*b"IDAT", &z[..4]),
            make_chunk(*b"IDAT", &z[4..]),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&multi_idat).unwrap().rgba, vec![1, 2, 3, 4]);

        // No IDAT.
        let no_idat = make_png(&[make_ihdr(1, 1, 8, 6, 0), make_chunk(*b"IEND", &[])]);
        assert!(matches!(decode(&no_idat), Err(PngError::Damaged(_))));

        // Unknown critical chunk.
        let unknown_crit = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"FOOB", &[1, 2]),
            make_chunk(*b"IDAT", &z),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&unknown_crit), Err(PngError::Damaged(_))));

        // Non-empty IEND.
        let bad_iend = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"IDAT", &z),
            make_chunk(*b"IEND", &[0]),
        ]);
        assert!(matches!(decode(&bad_iend), Err(PngError::Damaged(_))));

        // Trailing bytes after IEND are ignored.
        let mut with_trailing = valid.clone();
        with_trailing.extend_from_slice(b"junk after IEND");
        assert_eq!(decode(&with_trailing).unwrap().rgba, px);

        // Trailing bytes inside IDAT after zlib end are an error.
        let mut z_extra = z.clone();
        z_extra.push(0);
        let idat_trailing = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"IDAT", &z_extra),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&idat_trailing), Err(PngError::Damaged(_))));

        // Invalid row filter.
        let bad_filter = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[5, 1, 2, 3, 4])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&bad_filter), Err(PngError::Damaged(_))));

        // Chunk length > 2^31 - 1.
        let mut huge_len = SIGNATURE.to_vec();
        huge_len.extend_from_slice(&0x8000_0000u32.to_be_bytes());
        huge_len.extend_from_slice(b"IHDR");
        huge_len.extend_from_slice(&[0; 4]);
        assert!(matches!(read_header(&huge_len), Err(PngError::Damaged(_))));

        // Non-alphabetic chunk type.
        let bad_type = make_png(&[make_chunk(*b"IH1R", &[0; 13])]);
        assert!(matches!(read_header(&bad_type), Err(PngError::Damaged(_))));
    }

    #[test]
    fn trns_indexed_and_16_bit_keys() {
        // Indexed with tRNS shorter than palette: remaining entries default to 255.
        let indexed = make_png(&[
            make_ihdr(3, 1, 8, 3, 0),
            make_chunk(*b"PLTE", &[10, 20, 30, 40, 50, 60, 70, 80, 90]),
            make_chunk(*b"tRNS", &[0, 128]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0, 1, 2])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&indexed).unwrap().rgba,
            vec![10, 20, 30, 0, 40, 50, 60, 128, 70, 80, 90, 255]
        );

        // Indexed with tRNS longer than palette is an error.
        let trns_too_long = make_png(&[
            make_ihdr(1, 1, 8, 3, 0),
            make_chunk(*b"PLTE", &[10, 20, 30]),
            make_chunk(*b"tRNS", &[0, 128]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&trns_too_long), Err(PngError::Damaged(_))));

        // Palette index out of range is an error.
        let bad_idx = make_png(&[
            make_ihdr(1, 1, 8, 3, 0),
            make_chunk(*b"PLTE", &[10, 20, 30]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 1])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&bad_idx), Err(PngError::Damaged(_))));

        // 16-bit grayscale tRNS compares at 16 bits before scaling.
        // Both 0x0080 (128) and 0x0001 (1) round to 0 in 8-bit, but only 0x0080 matches tRNS.
        let gray16 = make_png(&[
            make_ihdr(2, 1, 16, 0, 0),
            make_chunk(*b"tRNS", &[0x00, 0x80]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0x00, 0x80, 0x00, 0x01])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&gray16).unwrap().rgba,
            vec![0, 0, 0, 0, 0, 0, 0, 255]
        );

        // 16-bit RGB tRNS compares at 16 bits before scaling.
        let rgb16 = make_png(&[
            make_ihdr(2, 1, 16, 2, 0),
            make_chunk(*b"tRNS", &[0x00, 0x80, 0x00, 0x80, 0x00, 0x80]),
            make_chunk(
                *b"IDAT",
                &stored_zlib(&[
                    0, // filter
                    0x00, 0x80, 0x00, 0x80, 0x00, 0x80, // matches key
                    0x00, 0x80, 0x00, 0x80, 0x00,
                    0x7f, // rounds to same 8-bit, does not match
                ]),
            ),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&rgb16).unwrap().rgba, vec![0, 0, 0, 0, 0, 0, 0, 255]);

        // Wrong tRNS length for grayscale or truecolor.
        let bad_gray_trns = make_png(&[
            make_ihdr(1, 1, 8, 0, 0),
            make_chunk(*b"tRNS", &[0]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&bad_gray_trns), Err(PngError::Damaged(_))));

        let bad_rgb_trns = make_png(&[
            make_ihdr(1, 1, 8, 2, 0),
            make_chunk(*b"tRNS", &[0, 1, 0, 2]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0, 0, 0])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert!(matches!(decode(&bad_rgb_trns), Err(PngError::Damaged(_))));
    }

    #[test]
    fn sixteen_bit_rounding_boundaries() {
        let samples: &[(u16, u8)] = &[
            (0, 0),
            (128, 0),
            (129, 1),
            (256, 1),
            (257, 1),
            (385, 1),
            (386, 2),
            (32767, 127),
            (32768, 128),
            (65406, 254),
            (65407, 255),
            (65535, 255),
        ];
        let mut raw = vec![0u8];
        for &(v, _) in samples {
            raw.extend_from_slice(&v.to_be_bytes());
        }
        let png = make_png(&[
            make_ihdr(samples.len() as u32, 1, 16, 0, 0),
            make_chunk(*b"IDAT", &stored_zlib(&raw)),
            make_chunk(*b"IEND", &[]),
        ]);
        let img = decode(&png).unwrap();
        for (i, &(v, expected)) in samples.iter().enumerate() {
            assert_eq!(img.rgba[i * 4], expected, "16-bit sample {v}");
            assert_eq!(img.rgba[i * 4 + 1], expected);
            assert_eq!(img.rgba[i * 4 + 2], expected);
            assert_eq!(img.rgba[i * 4 + 3], 255);
        }
    }

    #[test]
    fn sub_eight_bit_depths_and_filters_and_adam7() {
        // 1-bit, 2-bit, 4-bit grayscale.
        let g1 = make_png(&[
            make_ihdr(2, 1, 1, 0, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0b1000_0000])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&g1).unwrap().rgba,
            vec![255, 255, 255, 255, 0, 0, 0, 255]
        );

        let g2 = make_png(&[
            make_ihdr(4, 1, 2, 0, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0b00_01_10_11])),
            make_chunk(*b"IEND", &[]),
        ]);
        let rgba = decode(&g2).unwrap().rgba;
        assert_eq!([rgba[0], rgba[4], rgba[8], rgba[12]], [0, 85, 170, 255]);

        let g4 = make_png(&[
            make_ihdr(2, 1, 4, 0, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0x3f])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&g4).unwrap().rgba,
            vec![51, 51, 51, 255, 255, 255, 255, 255]
        );

        // All 5 filters on a 2x5 grayscale image where every decoded pixel is 100.
        // Row 0 (None):    [100, 100]
        // Row 1 (Sub):     [100, 0]   -> [100, 100]
        // Row 2 (Up):      [0, 0]     -> [100, 100]
        // Row 3 (Average): [50, 0]    -> left=0,up=100 avg=50 -> 100; left=100,up=100 avg=100 -> 100
        // Row 4 (Paeth):   [0, 0]     -> paeth(0,100,0)=100 -> 100; paeth(100,100,100)=100 -> 100
        let filtered = make_png(&[
            make_ihdr(2, 5, 8, 0, 0),
            make_chunk(
                *b"IDAT",
                &stored_zlib(&[
                    0, 100, 100, // None
                    1, 100, 0, // Sub
                    2, 0, 0, // Up
                    3, 50, 0, // Average
                    4, 0, 0, // Paeth
                ]),
            ),
            make_chunk(*b"IEND", &[]),
        ]);
        let img = decode(&filtered).unwrap();
        assert_eq!(img.rgba.len(), 2 * 5 * 4);
        for px in img.rgba.chunks_exact(4) {
            assert_eq!(px, [100, 100, 100, 255]);
        }

        // Adam7 interlaced 3x2 grayscale image:
        // Pass 1 (0,0,8,8): (0,0) -> 10
        // Pass 2 (4,0,8,8): empty
        // Pass 3 (0,4,4,8): empty
        // Pass 4 (2,0,4,4): (2,0) -> 30
        // Pass 5 (0,2,2,4): empty
        // Pass 6 (1,0,2,2): (1,0) -> 20
        // Pass 7 (0,1,1,2): (0,1), (1,1), (2,1) -> 40, 50, 60
        let adam7 = make_png(&[
            make_ihdr(3, 2, 8, 0, 1),
            make_chunk(
                *b"IDAT",
                &stored_zlib(&[
                    0, 10, // pass 1
                    0, 30, // pass 4
                    0, 20, // pass 6
                    0, 40, 50, 60, // pass 7
                ]),
            ),
            make_chunk(*b"IEND", &[]),
        ]);
        let img = decode(&adam7).unwrap();
        let grays: Vec<u8> = img.rgba.chunks_exact(4).map(|p| p[0]).collect();
        assert_eq!(grays, vec![10, 20, 30, 40, 50, 60]);
    }

    #[test]
    fn apng_and_color_space_chunks_are_skipped() {
        let png = make_png(&[
            make_ihdr(1, 1, 8, 6, 0),
            make_chunk(*b"sRGB", &[0]),
            make_chunk(*b"gAMA", &45455u32.to_be_bytes()),
            make_chunk(*b"cHRM", &[0; 32]),
            make_chunk(*b"iCCP", b"profile\0\0\x78\x01"),
            make_chunk(*b"cICP", &[1, 13, 0, 1]),
            make_chunk(*b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]),
            make_chunk(*b"fcTL", &[0; 26]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 12, 34, 56, 78])),
            make_chunk(*b"fcTL", &[1; 26]),
            make_chunk(*b"fdAT", &[0, 0, 0, 2, 9, 9, 9]),
            make_chunk(*b"IEND", &[]),
        ]);
        let img = decode(&png).unwrap();
        assert_eq!(img.rgba, vec![12, 34, 56, 78]);
    }

    #[test]
    fn truncation_at_every_byte_length() {
        let valid = encode_rgba(
            2,
            2,
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 10, 20, 30, 128,
            ],
            1,
        );
        assert!(decode(&valid).is_ok());
        for len in 0..valid.len() {
            let err = decode(&valid[..len]).unwrap_err();
            if len < 8 {
                assert_eq!(err, PngError::NotPng(NotPngKind::Other));
            } else {
                assert!(
                    matches!(err, PngError::Damaged(_)),
                    "truncation at {len} gave {err:?}"
                );
            }
        }
    }

    #[test]
    fn all_color_types_and_bit_depths() {
        // Indexed 1, 2, 4, 8 bits.
        let palette = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];
        let i1 = make_png(&[
            make_ihdr(2, 1, 1, 3, 0),
            make_chunk(*b"PLTE", &palette[..6]),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0b0100_0000])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&i1).unwrap().rgba,
            vec![10, 20, 30, 255, 40, 50, 60, 255]
        );

        let i2 = make_png(&[
            make_ihdr(4, 1, 2, 3, 0),
            make_chunk(*b"PLTE", &palette),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0b00_01_10_11])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&i2).unwrap().rgba,
            vec![
                10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255
            ]
        );

        let i4 = make_png(&[
            make_ihdr(2, 1, 4, 3, 0),
            make_chunk(*b"PLTE", &palette),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0x23])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(
            decode(&i4).unwrap().rgba,
            vec![70, 80, 90, 255, 100, 110, 120, 255]
        );

        // Grayscale+alpha 8-bit and 16-bit.
        let ga8 = make_png(&[
            make_ihdr(1, 1, 8, 4, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 80, 160])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&ga8).unwrap().rgba, vec![80, 80, 80, 160]);

        let ga16 = make_png(&[
            make_ihdr(1, 1, 16, 4, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 0x80, 0x00, 0xff, 0xff])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&ga16).unwrap().rgba, vec![128, 128, 128, 255]);

        // Truecolor 8-bit and 16-bit, RGBA 16-bit.
        let rgb8 = make_png(&[
            make_ihdr(1, 1, 8, 2, 0),
            make_chunk(*b"IDAT", &stored_zlib(&[0, 1, 2, 3])),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&rgb8).unwrap().rgba, vec![1, 2, 3, 255]);

        let rgba16 = make_png(&[
            make_ihdr(1, 1, 16, 6, 0),
            make_chunk(
                *b"IDAT",
                &stored_zlib(&[0, 0x00, 0x00, 0x80, 0x00, 0xff, 0xff, 0x00, 0x81]),
            ),
            make_chunk(*b"IEND", &[]),
        ]);
        assert_eq!(decode(&rgba16).unwrap().rgba, vec![0, 128, 255, 1]);
    }

    #[test]
    fn encode_rgba_round_trip_and_determinism() {
        let src = vec![
            10, 20, 30, 255, 40, 50, 60, 128, // row 0
            70, 80, 90, 0, 10, 20, 30, 255, // row 1
        ];
        let a = encode_rgba(2, 2, &src, 1);
        let b = encode_rgba(2, 2, &src, 1);
        assert_eq!(a, b);
        let decoded = decode(&a).unwrap();
        assert_eq!(decoded.width, 2);
        assert_eq!(decoded.height, 2);
        assert_eq!(decoded.rgba, src);

        // Scale 3: every texel becomes a 3x3 block.
        let scaled = encode_rgba(2, 2, &src, 3);
        let scaled2 = encode_rgba(2, 2, &src, 3);
        assert_eq!(scaled, scaled2);
        let img = decode(&scaled).unwrap();
        assert_eq!(img.width, 6);
        assert_eq!(img.height, 6);
        for y in 0..6usize {
            for x in 0..6usize {
                let expected_idx = ((y / 3) * 2 + (x / 3)) * 4;
                let actual_idx = (y * 6 + x) * 4;
                assert_eq!(
                    &img.rgba[actual_idx..actual_idx + 4],
                    &src[expected_idx..expected_idx + 4],
                    "mismatch at ({x}, {y})"
                );
            }
        }

        // Wide image where row stride (1 + 8192 * 4 = 32769) exceeds deflate's 32768 window.
        let wide_src = vec![42u8; 8192 * 2 * 4];
        let wide_png = encode_rgba(8192, 2, &wide_src, 1);
        let wide_img = decode(&wide_png).unwrap();
        assert_eq!(wide_img.width, 8192);
        assert_eq!(wide_img.height, 2);
        assert_eq!(wide_img.rgba, wide_src);
    }

    #[test]
    fn hundred_thousand_damaged_inputs_never_panic() {
        let seeds: [Vec<u8>; 4] = [
            encode_rgba(
                2,
                2,
                &[1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, 1, 2, 3, 255],
                1,
            ),
            make_png(&[
                make_ihdr(2, 1, 8, 3, 0),
                make_chunk(*b"PLTE", &[10, 20, 30, 40, 50, 60]),
                make_chunk(*b"tRNS", &[128]),
                make_chunk(*b"IDAT", &stored_zlib(&[0, 0, 1])),
                make_chunk(*b"IEND", &[]),
            ]),
            make_png(&[
                make_ihdr(3, 2, 4, 0, 1),
                make_chunk(
                    *b"IDAT",
                    &stored_zlib(&[0, 0x10, 0, 0x20, 0, 0x30, 0, 0x45, 0x60]),
                ),
                make_chunk(*b"IEND", &[]),
            ]),
            make_png(&[
                make_ihdr(2, 2, 16, 6, 0),
                make_chunk(*b"IDAT", &stored_zlib(&[0; 34])),
                make_chunk(*b"IEND", &[]),
            ]),
        ];

        // Deterministic xorshift64*.
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = || -> u64 {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };

        let mut buf = Vec::with_capacity(256);
        for i in 0..100_000usize {
            let seed = &seeds[i % seeds.len()];
            buf.clear();
            buf.extend_from_slice(seed);
            match next() % 6 {
                0 => {
                    // Flip 1 to 4 random bytes.
                    let flips = (next() % 4 + 1) as usize;
                    for _ in 0..flips {
                        let idx = (next() as usize) % buf.len();
                        buf[idx] ^= (next() as u8) | 1;
                    }
                }
                1 => {
                    // Truncate to a random prefix.
                    let len = (next() as usize) % buf.len();
                    buf.truncate(len);
                }
                2 => {
                    // Mutate payload inside a chunk and fix its CRC so the
                    // parser reaches header/chunk/inflate/unfilter paths.
                    if buf.len() > 20 {
                        let mut pos = 8usize;
                        let target = (next() % 3) as usize;
                        let mut chunk_idx = 0usize;
                        while pos + 12 <= buf.len() {
                            let len = u32::from_be_bytes([
                                buf[pos],
                                buf[pos + 1],
                                buf[pos + 2],
                                buf[pos + 3],
                            ]) as usize;
                            if pos + 12 + len > buf.len() {
                                break;
                            }
                            if chunk_idx == target {
                                if len > 0 {
                                    let off = pos + 8 + (next() as usize) % len;
                                    buf[off] ^= (next() as u8) | 1;
                                }
                                let crc = crc32(&buf[pos + 4..pos + 8 + len]);
                                buf[pos + 8 + len..pos + 12 + len]
                                    .copy_from_slice(&crc.to_be_bytes());
                                break;
                            }
                            pos += 12 + len;
                            chunk_idx += 1;
                        }
                    }
                }
                3 => {
                    // Pure random bytes.
                    let len = (next() % 64) as usize;
                    buf.clear();
                    for _ in 0..len {
                        buf.push(next() as u8);
                    }
                }
                4 => {
                    // Valid signature + random chunk bytes.
                    buf.truncate(8);
                    let extra = (next() % 48) as usize;
                    for _ in 0..extra {
                        buf.push(next() as u8);
                    }
                }
                _ => {
                    // Insert or remove a byte in the middle.
                    let idx = (next() as usize) % buf.len();
                    if next() & 1 == 0 {
                        buf.remove(idx);
                    } else {
                        buf.insert(idx, next() as u8);
                    }
                }
            }
            let _ = read_header(&buf);
            let _ = decode(&buf);
        }
    }
}
