//! The reference renderer: the pixels a list of draws must give, by "Which
//! pixels a shape covers", "Which pixels an image covers", "The color of a
//! texel" and "Color" in the reference, in 32-bit arithmetic. It states the
//! rules apart from the runtime's shaders, so that each is a check on the
//! other.

use std::collections::HashMap;

/// The shape of a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rect,
    Circle,
    Line,
    Triangle,
    Text,
    Image,
}

impl Shape {
    fn named(name: &str) -> Option<(Shape, usize)> {
        Some(match name {
            "rect" => (Shape::Rect, 4),
            "circle" => (Shape::Circle, 3),
            "line" => (Shape::Line, 5),
            "triangle" => (Shape::Triangle, 6),
            "text" => (Shape::Text, 3),
            "image" => (Shape::Image, 3),
            _ => return None,
        })
    }
}

/// A declared image or frame of a sheet and its mirrors, as `draws` writes
/// it. `None` on a `Draw` of `Shape::Image` is the empty image `Image()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    pub name: String,
    pub frame: Option<u32>,
    pub flip_x: bool,
    pub flip_y: bool,
}

/// The texels and sheet layout of one declared image or sheet, as the
/// reference renderer draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAsset {
    pub width: u32,
    pub height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub columns: u32,
    pub frames: u32,
    pub rgba: Vec<u8>,
}

/// One draw: its shape, its numbers in the order of the statement's
/// arguments (unused ones zero; for text `x`, `y` and `size`; for an image
/// `x`, `y` and `scale`), its color, the text of a draw of text, and the
/// image of a draw of an image (`None` for other shapes and for `Image()`).
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub shape: Shape,
    pub n: [f32; 6],
    pub color: [u8; 4],
    pub text: String,
    pub image: Option<ImageRef>,
}

/// A frame as `draws` lists it: the window's size in points, its
/// background and its draws in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub background: [u8; 4],
    pub draws: Vec<Draw>,
}

/// The four numbers of `Color(r, g, b, a)` at the start of `text`, and
/// what follows it.
fn color(text: &str) -> Option<([u8; 4], &str)> {
    let rest = text.strip_prefix("Color(")?;
    let (inside, rest) = rest.split_once(')')?;
    let bytes: Vec<u8> = inside
        .split(", ")
        .map(|byte| byte.parse().ok())
        .collect::<Option<_>>()?;
    Some((bytes.try_into().ok()?, rest))
}

/// The string written in Midnight's quoted form at the start of `text`, as
/// `to_s` writes a `String` inside a struct, and what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut bytes = Vec::new();
    let mut rest = text.strip_prefix('"')?.as_bytes();
    loop {
        match *rest.first()? {
            b'"' => break,
            b'\\' => {
                let (byte, skip) = match *rest.get(1)? {
                    b'n' => (b'\n', 2),
                    b't' => (b'\t', 2),
                    b'r' => (b'\r', 2),
                    b'0' => (0, 2),
                    b'e' => (0x1b, 2),
                    b'\\' => (b'\\', 2),
                    b'"' => (b'"', 2),
                    b'#' => (b'#', 2),
                    b'x' => {
                        let hex = std::str::from_utf8(rest.get(2..4)?).ok()?;
                        (u8::from_str_radix(hex, 16).ok()?, 4)
                    }
                    _ => return None,
                };
                bytes.push(byte);
                rest = &rest[skip..];
            }
            byte => {
                bytes.push(byte);
                rest = &rest[1..];
            }
        }
    }
    let after = &text[text.len() - rest.len() + 1..];
    Some((String::from_utf8(bytes).ok()?, after))
}

/// The size a `draws` answer's first line gives, or `None` when `head` is
/// not one: `draws: …` or `draws from N: …`.
fn page_size(head: &str) -> Option<(u32, u32)> {
    let rest = head.strip_prefix("draws")?;
    let rest = match rest.strip_prefix(" from ") {
        Some(page) => page.split_once(": ")?.1,
        None => rest.strip_prefix(": ")?,
    };
    let (w, h) = rest.split(", ").nth(1)?.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// Reads the lines of one `draws` answer, or of several pages of one frame
/// one after another, with or without `midnight: drive: ` before each.
/// Every page must give the size and background of the first; the frame
/// has the draws of every page in order.
pub fn parse(answer: &str) -> Result<Frame, String> {
    let mut lines = answer
        .lines()
        .map(|line| line.strip_prefix("midnight: drive: ").unwrap_or(line))
        .peekable();
    let mut frame: Option<Frame> = None;
    while let Some(head) = lines.next() {
        let size = page_size(head)
            .ok_or_else(|| format!("not the first line of a `draws` answer: {head}"))?;
        let line = lines.next().unwrap_or_default();
        let background = line
            .strip_prefix("  Window.background = ")
            .and_then(color)
            .filter(|(_, rest)| rest.is_empty())
            .map(|(bytes, _)| bytes)
            .ok_or_else(|| format!("not a background: {line}"))?;
        let mut page = Vec::new();
        while let Some(line) = lines.next_if(|line| page_size(line).is_none()) {
            page.push(parse_draw(line)?);
        }
        match &mut frame {
            None => {
                frame = Some(Frame {
                    width: size.0,
                    height: size.1,
                    background,
                    draws: page,
                })
            }
            Some(frame)
                if (frame.width, frame.height, frame.background)
                    == (size.0, size.1, background) =>
            {
                frame.draws.extend(page)
            }
            Some(_) => return Err(format!("a page of another frame: {head}")),
        }
    }
    frame.ok_or_else(|| "an empty answer".to_string())
}

/// An image argument of `Draw.image`: `Image()` gives `Some(None)`, and a
/// declared image or sheet frame with optional `.flip_x` and `.flip_y` (in
/// that order) gives `Some(Some(ImageRef))`.
fn parse_image_ref(text: &str) -> Option<Option<ImageRef>> {
    if text == "Image()" {
        return Some(None);
    }
    let (rest, flip_y) = match text.strip_suffix(".flip_y") {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    let (rest, flip_x) = match rest.strip_suffix(".flip_x") {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let (name, frame) = if let Some(without_close) = rest.strip_suffix(']') {
        let (name, digits) = without_close.split_once('[')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        (name, Some(digits.parse::<u32>().ok()?))
    } else {
        (rest, None)
    };
    let first = *name.as_bytes().first()?;
    if !(first.is_ascii_alphabetic() || first == b'_')
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    Some(Some(ImageRef {
        name: name.to_string(),
        frame,
        flip_x,
        flip_y,
    }))
}

/// Reads one line of a `draws` answer that gives a draw.
fn parse_draw(line: &str) -> Result<Draw, String> {
    let draw = (|| {
        let rest = line.strip_prefix("  Draw.")?;
        let (name, rest) = rest.split_once('(')?;
        let (shape, count) = Shape::named(name)?;
        let mut n = [0.0f32; 6];
        let mut rest = rest;
        let mut text = String::new();
        let mut image = None;
        for (k, number) in n.iter_mut().take(count).enumerate() {
            if shape == Shape::Text && k == 2 {
                let (string, after) = quoted(rest)?;
                text = string;
                rest = after.strip_prefix(", ")?;
            } else if shape == Shape::Image && k == 2 {
                let (arg, after) = rest.split_once(", ")?;
                image = parse_image_ref(arg)?;
                rest = after;
            }
            let (digits, after) = rest.split_once(", ")?;
            *number = digits.parse().ok()?;
            rest = after;
        }
        let (color, rest) = color(rest)?;
        (rest == ")").then_some(Draw {
            shape,
            n,
            color,
            text,
            image,
        })
    })();
    draw.ok_or_else(|| format!("not a draw: {line}"))
}

/// Whether a center exactly on an edge of direction `(dx, dy)`, with the
/// shape on its right, counts: a left edge, or a top edge, y down.
fn on_edge_counts(dx: f32, dy: f32) -> bool {
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

/// The test of the edge from `a` to `b` at the center `c`, computed from
/// the edge's ends in one order whichever way it runs.
fn edge(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let b_first = b.0 < a.0 || (b.0 == a.0 && b.1 < a.1);
    let (l, h) = if b_first { (b, a) } else { (a, b) };
    let mut e = (h.0 - l.0) * (c.1 - l.1) - (h.1 - l.1) * (c.0 - l.0);
    if b_first {
        e = -e;
    }
    e > 0.0 || (e == 0.0 && on_edge_counts(b.0 - a.0, b.1 - a.1))
}

/// The font of `runtime/font.txt`: each glyph's twelve rows of six
/// pixels, bit `j` the column `j` from the left, and the glyph of each
/// code point it has. The replacement glyph is the last.
pub struct Font {
    pub glyphs: Vec<[u8; 12]>,
    pub codes: Vec<Option<u32>>,
}

impl Font {
    /// Reads a font file. Says what is wrong with one that does not have
    /// the form of `runtime/font.txt`.
    pub fn read(file: &str) -> Result<Font, String> {
        let mut glyphs = Vec::new();
        let mut codes = Vec::new();
        let mut lines = file.lines().peekable();
        while lines.peek().is_some_and(|line| line.starts_with("# ")) {
            lines.next();
        }
        while let Some(name) = lines.next() {
            let code = if name == "replacement" {
                None
            } else {
                let hex = name
                    .strip_prefix("U+")
                    .filter(|hex| {
                        hex.len() == 4
                            && hex
                                .bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
                    })
                    .ok_or_else(|| format!("not a glyph's name: {name}"))?;
                Some(u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?)
            };
            let mut rows = [0u8; 12];
            for row in &mut rows {
                let line = lines
                    .next()
                    .ok_or_else(|| format!("{name}: fewer than 12 rows"))?;
                if line.len() != 6 || !line.bytes().all(|b| b == b'#' || b == b'.') {
                    return Err(format!("{name}: not a row of 6 pixels: {line}"));
                }
                for (j, pixel) in line.bytes().enumerate() {
                    if pixel == b'#' {
                        *row |= 1 << j;
                    }
                }
            }
            glyphs.push(rows);
            codes.push(code);
            if code.is_none() {
                break;
            }
        }
        if let Some(line) = lines.next() {
            return Err(format!("a line after the replacement glyph: {line}"));
        }
        if codes.last() != Some(&None) {
            return Err("no replacement glyph last".to_string());
        }
        if !file.ends_with('\n') {
            return Err("the file does not end with a newline".to_string());
        }
        Ok(Font { glyphs, codes })
    }

    /// The glyph that a character shows.
    pub fn glyph(&self, code: u32) -> usize {
        self.codes
            .iter()
            .position(|known| *known == Some(code))
            .unwrap_or(self.glyphs.len() - 1)
    }
}

/// The built-in font.
pub fn font() -> &'static Font {
    static FONT: std::sync::OnceLock<Font> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        Font::read(include_str!("../../runtime/font.txt")).expect("runtime/font.txt reads")
    })
}

/// A character of a draw of text that shows a glyph: the text's corner
/// and the side of a pixel of the font, `u`, the glyph, and the first
/// column and row of its cell, counted in pixels of the font from the
/// text's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub glyph: usize,
    pub column: u32,
    pub row: u32,
}

impl Cell {
    /// The bound before column `c` of the font's pixels.
    fn left(&self, c: u32) -> f32 {
        self.x + c as f32 * self.u
    }

    /// The bound before row `r` of the font's pixels.
    fn top(&self, r: u32) -> f32 {
        self.y + r as f32 * self.u
    }

    /// Whether the cell covers the pixel whose center is `(px, py)`: the
    /// center lies in the rectangle of one of its glyph's set pixels.
    pub fn covers(&self, px: f32, py: f32) -> bool {
        let rows = &font().glyphs[self.glyph];
        (0..12).any(|r| {
            self.top(self.row + r) <= py
                && py < self.top(self.row + r + 1)
                && (0..6).any(|j| {
                    rows[r as usize] & (1 << j) != 0
                        && self.left(self.column + j) <= px
                        && px < self.left(self.column + j + 1)
                })
        })
    }

    /// The cell's rectangle in points, `(x0, x1)` and `(y0, y1)`.
    fn bounds(&self) -> ((f32, f32), (f32, f32)) {
        (
            (self.left(self.column), self.left(self.column + 6)),
            (self.top(self.row), self.top(self.row + 12)),
        )
    }
}

/// The characters of a draw of text that show a glyph, in order: every
/// character but a space, U+00A0 and `"\n"`, which begins a line.
pub fn cells(draw: &Draw) -> Vec<Cell> {
    let [x, y, size, ..] = draw.n;
    if x.is_nan() || y.is_nan() || size.is_nan() || size <= 0.0 {
        return Vec::new();
    }
    let u = size / 12.0;
    let mut out = Vec::new();
    let (mut column, mut row) = (0u32, 0u32);
    for c in draw.text.chars() {
        if c == '\n' {
            column = 0;
            row += 12;
            continue;
        }
        if c != ' ' && c != '\u{a0}' {
            out.push(Cell {
                x,
                y,
                u,
                glyph: font().glyph(u32::from(c)),
                column,
                row,
            });
        }
        column += 6;
    }
    out
}

/// Whether `draw` covers the pixel whose center is `(px, py)` in points.
pub fn covers(draw: &Draw, px: f32, py: f32) -> bool {
    let n = draw.n;
    if n.iter().any(|number| number.is_nan()) {
        return false;
    }
    match draw.shape {
        Shape::Text => cells(draw).iter().any(|cell| cell.covers(px, py)),
        Shape::Rect => {
            let [x, y, width, height, ..] = n;
            width > 0.0 && height > 0.0 && x <= px && px < x + width && y <= py && py < y + height
        }
        Shape::Circle => {
            let [x, y, radius, ..] = n;
            let (dx, dy) = (px - x, py - y);
            radius > 0.0 && dx * dx + dy * dy < radius * radius
        }
        Shape::Line => {
            let [x1, y1, x2, y2, width, _] = n;
            if width <= 0.0 {
                return false;
            }
            let (dx, dy) = (x2 - x1, y2 - y1);
            let (qx, qy) = (px - x1, py - y1);
            let t = qx * dx + qy * dy;
            let s = qx * dy - qy * dx;
            let l = dx * dx + dy * dy;
            let lhs = (4.0 * s) * s;
            let rhs = (width * width) * l;
            let body = l > 0.0
                && 0.0 <= t
                && t <= l
                && (lhs < rhs
                    || (lhs == rhs
                        && ((s > 0.0 && on_edge_counts(dx, dy))
                            || (s < 0.0 && on_edge_counts(-dx, -dy)))));
            let h = width * 0.5;
            let (ex, ey) = (px - x2, py - y2);
            body || qx * qx + qy * qy < h * h || ex * ex + ey * ey < h * h
        }
        Shape::Triangle => {
            let p1 = (n[0], n[1]);
            let mut p2 = (n[2], n[3]);
            let mut p3 = (n[4], n[5]);
            let w = (p2.0 - p1.0) * (p3.1 - p1.1) - (p2.1 - p1.1) * (p3.0 - p1.0);
            if w == 0.0 {
                return false;
            }
            if w < 0.0 {
                std::mem::swap(&mut p2, &mut p3);
            }
            let c = (px, py);
            edge(p1, p2, c) && edge(p2, p3, c) && edge(p3, p1, c)
        }
        Shape::Image => false,
    }
}

/// A frame's pixels: four bytes each, rows from the top, and for each
/// pixel the number of draws with an alpha from 1 to 254 that cover it
/// since the last draw with an alpha of 255 did.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub layers: Vec<u32>,
}

/// `color` of alpha `a` laid over the byte `under`, rounded to the nearest.
pub fn over(a: u8, color: u8, under: u8) -> u8 {
    let (a, c, d) = (u32::from(a), u32::from(color), u32::from(under));
    ((a * c + (255 - a) * d + 127) / 255) as u8
}

/// Multiplies a texel `texel` by a draw's `color`, each of the four bytes
/// on its own, rounded to the nearest.
pub fn tint(texel: [u8; 4], color: [u8; 4]) -> [u8; 4] {
    let channel = |t: u8, k: u8| ((u32::from(t) * u32::from(k) + 127) / 255) as u8;
    [
        channel(texel[0], color[0]),
        channel(texel[1], color[1]),
        channel(texel[2], color[2]),
        channel(texel[3], color[3]),
    ]
}

/// The bound before column or row `i` of an image drawn at `origin` with
/// texel size `scale`, in 32-bit arithmetic.
fn texel_bound(origin: f32, i: u32, scale: f32) -> f32 {
    origin + (i as f32) * scale
}

/// The column or row in `0..count` whose interval `[bound(i), bound(i + 1))`
/// holds `p`, or `None` when `p` lies outside `[bound(0), bound(count))`.
fn texel_index(origin: f32, count: u32, scale: f32, p: f32) -> Option<u32> {
    if count == 0 {
        return None;
    }
    let first = texel_bound(origin, 0, scale);
    let last = texel_bound(origin, count, scale);
    if !(first <= p && p < last) {
        return None;
    }
    let (mut lo, mut hi) = (0u32, count);
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if texel_bound(origin, mid, scale) <= p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (texel_bound(origin, lo, scale) <= p && p < texel_bound(origin, lo + 1, scale)).then_some(lo)
}

/// An upright rectangle in points, `(x0, x1)` and `(y0, y1)`, that holds
/// every point `draw` can cover; infinite where a number is.
fn bounds(draw: &Draw) -> ((f32, f32), (f32, f32)) {
    let n = draw.n;
    let span = |values: &[f32], pad: f32| {
        let low = values.iter().copied().fold(f32::INFINITY, f32::min);
        let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        (low - pad, high + pad)
    };
    match draw.shape {
        Shape::Rect => ((n[0], n[0] + n[2]), (n[1], n[1] + n[3])),
        Shape::Circle => ((n[0] - n[2], n[0] + n[2]), (n[1] - n[2], n[1] + n[2])),
        Shape::Line => (span(&[n[0], n[2]], n[4]), span(&[n[1], n[3]], n[4])),
        Shape::Triangle => (
            span(&[n[0], n[2], n[4]], 0.0),
            span(&[n[1], n[3], n[5]], 0.0),
        ),
        Shape::Text => unreachable!("text is rendered by its cells"),
        Shape::Image => unreachable!("images are rendered from their assets"),
    }
}

/// The pixels, of `count` of `step` points each, whose centers may lie
/// from `low` to `high`, with two more on each side.
fn pixel_span(low: f32, high: f32, step: f32, count: u32) -> std::ops::Range<u32> {
    if low.is_nan() || high.is_nan() {
        return 0..0;
    }
    let first = ((low / step).floor() as i64)
        .saturating_sub(2)
        .clamp(0, i64::from(count));
    let last = ((high / step).ceil() as i64)
        .saturating_add(2)
        .clamp(0, i64::from(count));
    first as u32..last.max(first) as u32
}

/// Draws one `Draw.image` statement onto `picture`.
fn render_image(
    draw: &Draw,
    images: &HashMap<String, ImageAsset>,
    step: (f32, f32),
    picture: &mut Picture,
) {
    let [x, y, scale, ..] = draw.n;
    if x.is_nan() || y.is_nan() || scale.is_nan() || scale <= 0.0 {
        return;
    }
    let Some(image) = &draw.image else {
        return;
    };
    let Some(asset) = images.get(&image.name) else {
        return;
    };
    let (w, h) = (asset.cell_width, asset.cell_height);
    if w == 0 || h == 0 || asset.columns == 0 || asset.frames == 0 {
        return;
    }
    let f = image.frame.unwrap_or(0);
    if f >= asset.frames {
        return;
    }
    let ox = (f % asset.columns) * w;
    let oy = (f / asset.columns) * h;
    if ox.saturating_add(w) > asset.width || oy.saturating_add(h) > asset.height {
        return;
    }
    let (step_x, step_y) = step;
    let columns = pixel_span(
        texel_bound(x, 0, scale),
        texel_bound(x, w, scale),
        step_x,
        picture.width,
    );
    let rows = pixel_span(
        texel_bound(y, 0, scale),
        texel_bound(y, h, scale),
        step_y,
        picture.height,
    );
    for j in rows {
        let py = (j as f32 + 0.5) * step_y;
        let Some(r) = texel_index(y, h, scale, py) else {
            continue;
        };
        let tr = if image.flip_y { h - 1 - r } else { r };
        let row_offset = (oy + tr) as usize * asset.width as usize;
        for i in columns.clone() {
            let px = (i as f32 + 0.5) * step_x;
            let Some(c) = texel_index(x, w, scale, px) else {
                continue;
            };
            let tc = if image.flip_x { w - 1 - c } else { c };
            let texel_at = (row_offset + (ox + tc) as usize) * 4;
            let Some(t) = asset.rgba.get(texel_at..texel_at + 4) else {
                continue;
            };
            let m = tint([t[0], t[1], t[2], t[3]], draw.color);
            if m[3] == 0 {
                continue;
            }
            let at = j as usize * picture.width as usize + i as usize;
            let pixel = &mut picture.rgba[at * 4..at * 4 + 4];
            if m[3] == 255 {
                pixel[..3].copy_from_slice(&m[..3]);
                pixel[3] = 255;
                picture.layers[at] = 0;
            } else {
                for (byte, color) in pixel.iter_mut().zip(m).take(3) {
                    *byte = over(m[3], color, *byte);
                }
                picture.layers[at] += 1;
            }
        }
    }
}

/// Renders `frame` at `pixel_width` by `pixel_height` pixels.
pub fn render(frame: &Frame, pixel_width: u32, pixel_height: u32) -> Picture {
    render_with_images(frame, pixel_width, pixel_height, &HashMap::new())
}

/// Renders `frame` at `pixel_width` by `pixel_height` pixels, reading texels
/// for `Draw.image` from `images`.
pub fn render_with_images(
    frame: &Frame,
    pixel_width: u32,
    pixel_height: u32,
    images: &HashMap<String, ImageAsset>,
) -> Picture {
    let count = pixel_width as usize * pixel_height as usize;
    let [r, g, b, _] = frame.background;
    let mut picture = Picture {
        width: pixel_width,
        height: pixel_height,
        rgba: [r, g, b, 255].repeat(count),
        layers: vec![0u32; count],
    };
    let step_x = frame.width as f32 / pixel_width as f32;
    let step_y = frame.height as f32 / pixel_height as f32;
    for draw in &frame.draws {
        let a = draw.color[3];
        if a == 0 {
            continue;
        }
        if draw.shape == Shape::Image {
            render_image(draw, images, (step_x, step_y), &mut picture);
            continue;
        }
        // A draw of text is the cells of its characters, which never
        // overlap; any other draw is its shape.
        let parts: Vec<(_, Option<Cell>)> = if draw.shape == Shape::Text {
            cells(draw)
                .into_iter()
                .map(|cell| (cell.bounds(), Some(cell)))
                .collect()
        } else {
            vec![(bounds(draw), None)]
        };
        for (((x0, x1), (y0, y1)), cell) in parts {
            let columns = pixel_span(x0, x1, step_x, pixel_width);
            let rows = pixel_span(y0, y1, step_y, pixel_height);
            for j in rows {
                let py = (j as f32 + 0.5) * step_y;
                for i in columns.clone() {
                    let px = (i as f32 + 0.5) * step_x;
                    let hit = match &cell {
                        Some(cell) => cell.covers(px, py),
                        None => covers(draw, px, py),
                    };
                    if !hit {
                        continue;
                    }
                    let at = j as usize * pixel_width as usize + i as usize;
                    let pixel = &mut picture.rgba[at * 4..at * 4 + 4];
                    if a == 255 {
                        pixel[..3].copy_from_slice(&draw.color[..3]);
                        picture.layers[at] = 0;
                    } else {
                        for (byte, color) in pixel.iter_mut().zip(draw.color).take(3) {
                            *byte = over(a, color, *byte);
                        }
                        picture.layers[at] += 1;
                    }
                }
            }
        }
    }
    picture
}

/// Whether `rgba`, a frame from a device, agrees with `picture`: every
/// pixel opaque, and each of its three bytes within the pixel's number of
/// translucent layers of the picture's. Says where it does not.
pub fn agrees(picture: &Picture, rgba: &[u8]) -> Result<(), String> {
    if rgba.len() != picture.rgba.len() {
        return Err(format!(
            "{} bytes, not the {} of {}x{} pixels",
            rgba.len(),
            picture.rgba.len(),
            picture.width,
            picture.height
        ));
    }
    let mut wrong = 0usize;
    let mut first = None;
    for (at, layers) in picture.layers.iter().enumerate() {
        let got = &rgba[at * 4..at * 4 + 4];
        let want = &picture.rgba[at * 4..at * 4 + 4];
        let off = got[3] != 255 || (0..3).any(|k| u32::from(got[k].abs_diff(want[k])) > *layers);
        if off {
            wrong += 1;
            first.get_or_insert((at, got.to_vec(), want.to_vec(), *layers));
        }
    }
    match first {
        None => Ok(()),
        Some((at, got, want, layers)) => Err(format!(
            "{wrong} of {} pixels disagree; the first, column {} row {}, is {got:?} \
             where the reference renderer has {want:?} under {layers} translucent draws",
            picture.layers.len(),
            at % picture.width as usize,
            at / picture.width as usize
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: [u8; 4] = [255, 255, 255, 255];

    fn draw(shape: Shape, numbers: &[f32]) -> Draw {
        let mut n = [0.0; 6];
        n[..numbers.len()].copy_from_slice(numbers);
        Draw {
            shape,
            n,
            color: WHITE,
            text: String::new(),
            image: None,
        }
    }

    fn text(x: f32, y: f32, string: &str, size: f32) -> Draw {
        Draw {
            text: string.to_string(),
            ..draw(Shape::Text, &[x, y, size])
        }
    }

    /// The glyph of `c` as the pixels it sets, (column, row) from the
    /// cell's top left.
    fn glyph_pixels(c: char) -> Vec<(u32, u32)> {
        let rows = font().glyphs[font().glyph(u32::from(c))];
        (0..12u32)
            .flat_map(|r| (0..6u32).map(move |j| (j, r)))
            .filter(|&(j, r)| rows[r as usize] & (1 << j) != 0)
            .collect()
    }

    /// The pixels of the font of `draw` (set or not) whose rectangles hold
    /// the point `(px, py)`, as (cell, column, row) in pixels of the font.
    fn font_pixels_at(draw: &Draw, px: f32, py: f32) -> Vec<(usize, u32, u32)> {
        let mut found = Vec::new();
        for (k, cell) in cells(draw).iter().enumerate() {
            for r in cell.row..cell.row + 12 {
                for c in cell.column..cell.column + 6 {
                    if cell.left(c) <= px
                        && px < cell.left(c + 1)
                        && cell.top(r) <= py
                        && py < cell.top(r + 1)
                    {
                        found.push((k, c, r));
                    }
                }
            }
        }
        found
    }

    /// The pixels `draw` covers in a frame of `width` by `height` points
    /// at `pixel_width` by `pixel_height` pixels, as (column, row).
    fn covered(draw: &Draw, size: (u32, u32), pixels: (u32, u32)) -> Vec<(u32, u32)> {
        let step_x = size.0 as f32 / pixels.0 as f32;
        let step_y = size.1 as f32 / pixels.1 as f32;
        let mut out = Vec::new();
        for j in 0..pixels.1 {
            for i in 0..pixels.0 {
                let (px, py) = ((i as f32 + 0.5) * step_x, (j as f32 + 0.5) * step_y);
                if covers(draw, px, py) {
                    out.push((i, j));
                }
            }
        }
        out
    }

    fn at_one(draw: &Draw) -> Vec<(u32, u32)> {
        covered(draw, (128, 128), (128, 128))
    }

    fn block(columns: std::ops::Range<u32>, rows: std::ops::Range<u32>) -> Vec<(u32, u32)> {
        rows.flat_map(|j| columns.clone().map(move |i| (i, j)))
            .collect()
    }

    const SCALES: [(u32, u32); 4] = [(320, 200), (400, 250), (480, 300), (640, 400)];

    #[test]
    fn the_examples_of_the_reference() {
        let rect = draw(Shape::Rect, &[10.0, 20.0, 30.0, 5.0]);
        assert_eq!(at_one(&rect), block(10..40, 20..25));
        let line = draw(Shape::Line, &[0.0, 10.0, 100.0, 10.0, 1.0]);
        assert_eq!(at_one(&line), block(0..100, 9..10));
    }

    #[test]
    fn rectangles_side_by_side_neither_overlap_nor_leave_a_gap() {
        for pixels in SCALES {
            for (x, width) in [(10.0f32, 30.0f32), (10.5, 7.25), (0.1, 33.3)] {
                let first = draw(Shape::Rect, &[x, 20.0, width, 40.0]);
                let second = draw(Shape::Rect, &[x + width, 20.0, 50.0, 40.0]);
                let (a, b) = (
                    covered(&first, (320, 200), pixels),
                    covered(&second, (320, 200), pixels),
                );
                assert!(
                    a.iter().all(|pixel| !b.contains(pixel)),
                    "{pixels:?} {x} {width}"
                );
                let both = [a, b].concat();
                for row in 0..pixels.1 {
                    let columns: Vec<u32> =
                        both.iter().filter(|p| p.1 == row).map(|p| p.0).collect();
                    if let (Some(lo), Some(hi)) = (columns.iter().min(), columns.iter().max()) {
                        assert_eq!(hi - lo + 1, columns.len() as u32, "{pixels:?} {x} {width}");
                    }
                }
            }
        }
    }

    #[test]
    fn triangles_that_share_edges_cover_each_pixel_once() {
        // A fan around a center, corners on a circle, and a square split on
        // a diagonal that runs through pixel centers.
        let center = (64.3f32, 63.7f32);
        let corner = |k: u32| {
            let angle = k as f32 * std::f32::consts::TAU / 7.0;
            (center.0 + 50.0 * angle.cos(), center.1 + 47.0 * angle.sin())
        };
        let mut fan: Vec<Draw> = (0..7)
            .map(|k| {
                let (a, b) = (corner(k), corner(k + 1));
                draw(Shape::Triangle, &[center.0, center.1, a.0, a.1, b.0, b.1])
            })
            .collect();
        fan.push(draw(Shape::Triangle, &[0.5, 0.5, 20.5, 0.5, 20.5, 20.5]));
        fan.push(draw(Shape::Triangle, &[20.5, 20.5, 0.5, 20.5, 0.5, 0.5]));
        for pixels in [(128, 128), (160, 160), (192, 192), (256, 256)] {
            let mut count = vec![0u32; (pixels.0 * pixels.1) as usize];
            for triangle in &fan {
                for (i, j) in covered(triangle, (128, 128), pixels) {
                    count[(j * pixels.0 + i) as usize] += 1;
                }
            }
            assert!(count.iter().all(|&n| n <= 1), "{pixels:?}");
        }
        // Each center on the diagonal is in one of the two halves.
        let halves = &fan[7..];
        for i in 1..20u32 {
            let (px, py) = (i as f32 + 0.5, i as f32 + 0.5);
            let inside = halves.iter().filter(|t| covers(t, px, py)).count();
            assert_eq!(inside, 1, "the center ({px}, {py})");
        }
    }

    #[test]
    fn a_line_one_point_wide_is_one_row_or_column() {
        for (ends, want) in [
            ([0.0, 10.0, 100.0, 10.0], block(0..100, 9..10)),
            ([100.0, 10.0, 0.0, 10.0], block(0..100, 9..10)),
            ([0.0, 10.5, 100.0, 10.5], block(0..100, 10..11)),
            ([100.0, 10.5, 0.0, 10.5], block(0..100, 10..11)),
            ([10.0, 0.0, 10.0, 100.0], block(9..10, 0..100)),
            ([10.0, 100.0, 10.0, 0.0], block(9..10, 0..100)),
            ([10.5, 0.0, 10.5, 100.0], block(10..11, 0..100)),
            ([10.5, 100.0, 10.5, 0.0], block(10..11, 0..100)),
        ] {
            let line = draw(Shape::Line, &[ends[0], ends[1], ends[2], ends[3], 1.0]);
            assert_eq!(at_one(&line), want, "{ends:?}");
        }
        let diagonal: Vec<(u32, u32)> = (0..10).map(|i| (i, i)).collect();
        for ends in [[0.0, 0.0, 10.0, 10.0], [10.0, 10.0, 0.0, 0.0]] {
            let line = draw(Shape::Line, &[ends[0], ends[1], ends[2], ends[3], 1.0]);
            assert_eq!(at_one(&line), diagonal, "{ends:?}");
        }
    }

    #[test]
    fn shapes_that_cover_nothing() {
        let nothing = [
            draw(Shape::Circle, &[10.0, 10.0, -5.0]),
            draw(Shape::Circle, &[10.0, 10.0, 0.0]),
            draw(Shape::Line, &[0.0, 0.0, 20.0, 20.0, -2.0]),
            draw(Shape::Rect, &[0.0, 0.0, -5.0, 10.0]),
            draw(Shape::Rect, &[0.0, 0.0, 10.0, 0.0]),
            draw(Shape::Triangle, &[0.0, 0.0, 10.0, 10.0, 20.0, 20.0]),
        ];
        for shape in &nothing {
            assert!(at_one(shape).is_empty(), "{shape:?}");
        }
        let whole = draw(Shape::Triangle, &[0.0, 0.0, 100.0, 0.0, 0.0, 100.0]);
        assert!(!at_one(&whole).is_empty());
        for k in 0..6 {
            let mut with_nan = whole.clone();
            with_nan.n[k] = f32::NAN;
            assert!(at_one(&with_nan).is_empty(), "a NaN at {k}");
        }
    }

    #[test]
    fn a_shape_covers_nothing_outside_the_pixels_render_visits() {
        let mut shapes = vec![
            draw(Shape::Rect, &[-1e6, -1e6, 2e6, 2e6]),
            draw(Shape::Rect, &[f32::NEG_INFINITY, 3.0, f32::INFINITY, 4.0]),
            draw(Shape::Rect, &[319.75, 199.75, 0.25, 0.25]),
            draw(Shape::Circle, &[64.0, 64.0, 1e6]),
            draw(Shape::Circle, &[-0.5, 200.5, 1.0]),
            draw(Shape::Circle, &[10.0, 10.0, f32::INFINITY]),
            draw(Shape::Line, &[-1e6, 64.0, 1e6, 64.0, 2.0]),
            draw(Shape::Line, &[5.0, 5.0, 5.0, 5.0, 9.0]),
            draw(Shape::Line, &[300.0, 10.0, 20.0, 190.0, 0.5]),
            draw(Shape::Triangle, &[1e30, 64.0, -10.0, -10.0, -10.0, 200.0]),
            draw(Shape::Triangle, &[0.0, 0.0, 100.0, 0.0, 0.0, f32::NAN]),
        ];
        for k in 0..40u16 {
            let f = f32::from(k);
            shapes.push(draw(
                Shape::Rect,
                &[f * 7.9 - 3.0, f * 4.7, 0.6 + f * 0.3, 1.0],
            ));
            shapes.push(draw(
                Shape::Circle,
                &[f * 8.1, 199.0 - f * 5.2, 0.3 + f * 0.1],
            ));
            shapes.push(draw(
                Shape::Line,
                &[f * 8.0, 0.0, 320.0 - f * 8.0, 200.0, f * 0.05],
            ));
            let (x, y) = (f * 7.7 + 0.3, f * 4.9 + 0.1);
            shapes.push(draw(
                Shape::Triangle,
                &[x, y, x + 2.5, y + 0.5, x + 0.75, y + 3.0],
            ));
        }
        for pixels in SCALES.into_iter().chain([(160, 100), (333, 211)]) {
            for shape in &shapes {
                let frame = Frame {
                    width: 320,
                    height: 200,
                    background: [0, 0, 0, 255],
                    draws: vec![shape.clone()],
                };
                let picture = render(&frame, pixels.0, pixels.1);
                let drawn: Vec<(u32, u32)> = (0..pixels.1)
                    .flat_map(|j| (0..pixels.0).map(move |i| (i, j)))
                    .filter(|(i, j)| {
                        let at = (*j * pixels.0 + *i) as usize * 4;
                        picture.rgba[at..at + 3] != [0, 0, 0]
                    })
                    .collect();
                assert_eq!(
                    drawn,
                    covered(shape, (320, 200), pixels),
                    "{shape:?} at {pixels:?}"
                );
            }
        }
    }

    #[test]
    fn shapes_far_larger_than_the_frame() {
        let all = block(0..128, 0..128);
        assert_eq!(at_one(&draw(Shape::Rect, &[-1e6, -1e6, 2e6, 2e6])), all);
        assert_eq!(at_one(&draw(Shape::Circle, &[64.0, 64.0, 1e6])), all);
        let wide = draw(Shape::Line, &[-1e6, 64.0, 1e6, 64.0, 2.0]);
        assert_eq!(at_one(&wide), block(0..128, 63..65));
        let far = draw(Shape::Triangle, &[1e30, 64.0, -10.0, -10.0, -10.0, 200.0]);
        assert_eq!(at_one(&far), all);
    }

    #[test]
    fn a_frame_of_every_size_is_covered_by_its_own_rectangle() {
        for pixels in SCALES {
            let rect = draw(Shape::Rect, &[0.0, 0.0, 320.0, 200.0]);
            assert_eq!(
                covered(&rect, (320, 200), pixels),
                block(0..pixels.0, 0..pixels.1)
            );
        }
        let rect = draw(Shape::Rect, &[10.0, 20.0, 30.0, 5.0]);
        assert_eq!(
            covered(&rect, (320, 200), (640, 400)),
            block(20..80, 40..50)
        );
    }

    #[test]
    fn the_color_rule() {
        for a in 0..=255u8 {
            for (c, d) in [
                (0u8, 255u8),
                (255, 0),
                (128, 64),
                (7, 200),
                (255, 255),
                (0, 0),
            ] {
                let exact =
                    (f64::from(a) * f64::from(c) + f64::from(255 - a) * f64::from(d)) / 255.0;
                assert_eq!(over(a, c, d), exact.round() as u8, "{a} {c} {d}");
            }
        }
        assert_eq!(over(128, 255, 0), 128);
        let frame = Frame {
            width: 2,
            height: 1,
            background: [0, 0, 0, 7],
            draws: vec![
                Draw {
                    color: [255, 255, 255, 128],
                    ..draw(Shape::Rect, &[0.0, 0.0, 2.0, 1.0])
                },
                Draw {
                    color: [255, 0, 0, 128],
                    ..draw(Shape::Rect, &[1.0, 0.0, 1.0, 1.0])
                },
                Draw {
                    color: [9, 9, 9, 0],
                    ..draw(Shape::Rect, &[0.0, 0.0, 2.0, 1.0])
                },
            ],
        };
        let picture = render(&frame, 2, 1);
        assert_eq!(picture.rgba, [128, 128, 128, 255, 192, 64, 64, 255]);
        assert_eq!(picture.layers, [1, 2]);
        assert!(agrees(&picture, &[129, 127, 128, 255, 194, 62, 64, 255]).is_ok());
        assert!(agrees(&picture, &[130, 128, 128, 255, 192, 64, 64, 255]).is_err());
        assert!(agrees(&picture, &[128, 128, 128, 254, 192, 64, 64, 255]).is_err());
    }

    #[test]
    fn answers_are_read() {
        let frame = parse(
            "midnight: drive: draws: 3 ticks, 320x200, 2 draws\n\
             midnight: drive:   Window.background = Color(16, 16, 32, 255)\n\
             midnight: drive:   Draw.rect(0.0, 190.0, 320.0, 10.0, Color(40, 40, 60, 255))\n\
             midnight: drive:   Draw.line(NaN, -Infinity, 1e+30, -0.0, 0.33333334, Color(1, 2, 3, 4))\n",
        )
        .unwrap();
        assert_eq!(
            (frame.width, frame.height, frame.background),
            (320, 200, [16, 16, 32, 255])
        );
        assert_eq!(
            frame.draws[0],
            draw(Shape::Rect, &[0.0, 190.0, 320.0, 10.0]).with([40, 40, 60, 255])
        );
        let line = &frame.draws[1];
        assert!(line.n[0].is_nan() && line.n[1] == f32::NEG_INFINITY && line.n[2] == 1e30);
        assert!(line.n[3] == 0.0 && line.n[3].is_sign_negative() && line.n[4] == 1.0 / 3.0);
        assert!(parse("draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n  Draw.oval(1.0, Color(0, 0, 0, 255))\n").is_err());
    }

    #[test]
    fn pages_are_put_together() {
        let page = |head: &str, x: &str| {
            format!(
                "{head}\n  Window.background = Color(1, 2, 3, 255)\n  \
                 Draw.circle({x}, 1.0, 1.0, Color(9, 9, 9, 255))\n"
            )
        };
        let frame = parse(&format!(
            "{}{}{}",
            page("draws: 1 tick, 8x8, 3 draws, 0 to 0", "1.0"),
            page("draws from 1: 1 tick, 8x8, 3 draws, 1 to 1", "2.0"),
            page("draws from 2: 1 tick, 8x8, 3 draws, 2 to 2", "3.0"),
        ))
        .unwrap();
        let xs: Vec<f32> = frame.draws.iter().map(|draw| draw.n[0]).collect();
        assert_eq!(xs, [1.0, 2.0, 3.0]);
        let other = page("draws from 1: 1 tick, 9x8, 3 draws, 1 to 1", "2.0");
        assert!(
            parse(&format!(
                "{}{other}",
                page("draws: 1 tick, 8x8, 3 draws, 0 to 0", "1.0")
            ))
            .is_err()
        );
    }

    /// Every pixel whose center lies in a cell of `draw` lies in exactly one
    /// pixel of the font, and no other pixel lies in one.
    fn tiles(draw: &Draw, pixels: (u32, u32)) {
        let step_x = 320.0 / pixels.0 as f32;
        let step_y = 200.0 / pixels.1 as f32;
        let cells = cells(draw);
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for cell in &cells {
            let ((a, b), (c, d)) = cell.bounds();
            (x0, x1, y0, y1) = (x0.min(a), x1.max(b), y0.min(c), y1.max(d));
        }
        for j in pixel_span(y0, y1, step_y, pixels.1) {
            for i in pixel_span(x0, x1, step_x, pixels.0) {
                let (px, py) = ((i as f32 + 0.5) * step_x, (j as f32 + 0.5) * step_y);
                let found = font_pixels_at(draw, px, py);
                let inside = cells.iter().any(|cell| {
                    let ((x0, x1), (y0, y1)) = cell.bounds();
                    x0 <= px && px < x1 && y0 <= py && py < y1
                });
                assert_eq!(
                    found.len(),
                    usize::from(inside),
                    "{draw:?} at {pixels:?}, pixel {i} {j}: {found:?}"
                );
            }
        }
    }

    const TEXT_PLACES: [(f32, f32); 4] = [(10.0, 20.0), (10.5, 20.5), (0.3, 7.7), (101.25, 3.125)];
    const TEXT_SIZES: [f32; 7] = [12.0, 24.0, 48.0, 10.0, 17.0, 7.3, 13.000_001];

    #[test]
    fn characters_and_lines_share_their_bounds() {
        for pixels in SCALES {
            for (x, y) in TEXT_PLACES {
                for size in TEXT_SIZES {
                    for string in ["AB", "A\nB", "MW\nQ\u{f0}"] {
                        let draw = text(x, y, string, size);
                        let cells = cells(&draw);
                        if string == "AB" {
                            assert_eq!(cells[0].bounds().0.1, cells[1].bounds().0.0);
                        } else {
                            assert_eq!(cells[0].bounds().1.1, cells[cells.len() / 2].bounds().1.0);
                        }
                        tiles(&draw, pixels);
                    }
                }
            }
        }
    }

    #[test]
    fn a_size_of_twelve_at_a_scale_of_one_is_the_font() {
        // The reference's example: the cell covers columns 10 to 15 and rows
        // 20 to 31, the letter columns 10 to 14 and rows 23 to 29.
        let a = text(10.0, 20.0, "A", 12.0);
        let want: Vec<(u32, u32)> = glyph_pixels('A')
            .iter()
            .map(|&(j, r)| (10 + j, 20 + r))
            .collect();
        let mut got = at_one(&a);
        got.sort_by_key(|&(i, j)| (j, i));
        let mut want_sorted = want.clone();
        want_sorted.sort_by_key(|&(i, j)| (j, i));
        assert_eq!(got, want_sorted);
        assert!(
            got.iter()
                .all(|&(i, j)| (10..15).contains(&i) && (23..30).contains(&j))
        );

        // Every glyph of the font, one pixel of the font on one pixel.
        let all: String = (0x20u32..=0xff)
            .filter_map(char::from_u32)
            .filter(|c| !c.is_control())
            .collect();
        let line = text(0.0, 0.0, &all, 12.0);
        let size = (6 * all.chars().count() as u32, 12);
        let mut got = covered(&line, size, size);
        let mut want = Vec::new();
        for (k, c) in all.chars().enumerate() {
            if c == ' ' || c == '\u{a0}' {
                continue;
            }
            want.extend(glyph_pixels(c).iter().map(|&(j, r)| (6 * k as u32 + j, r)));
        }
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got, want);

        // At 24, and at 12 on a scale of 2, each pixel of the font is two by two.
        let doubled: Vec<(u32, u32)> = want_sorted
            .iter()
            .flat_map(|&(i, j)| {
                [
                    (2 * i, 2 * j),
                    (2 * i + 1, 2 * j),
                    (2 * i, 2 * j + 1),
                    (2 * i + 1, 2 * j + 1),
                ]
            })
            .collect();
        let mut doubled = doubled;
        doubled.sort_unstable();
        let mut big = covered(&text(20.0, 40.0, "A", 24.0), (128, 128), (128, 128));
        big.sort_unstable();
        assert_eq!(big, doubled);
        let mut scaled = covered(&a, (128, 128), (256, 256));
        scaled.sort_unstable();
        assert_eq!(scaled, doubled);
    }

    #[test]
    fn sizes_that_make_u_inexact() {
        let mut inexact = 0;
        for size in [10.0f32, 17.0, 7.3, 13.000_001, 100.0 / 3.0] {
            if f64::from(size / 12.0) != f64::from(size) / 12.0 {
                inexact += 1;
            }
            for pixels in SCALES.into_iter().chain([(333, 211)]) {
                for (x, y) in TEXT_PLACES {
                    let draw = text(x, y, "Hg\u{f0}\n\u{e9}#", size);
                    tiles(&draw, pixels);
                    let frame = Frame {
                        width: 320,
                        height: 200,
                        background: [0, 0, 0, 255],
                        draws: vec![draw.clone()],
                    };
                    let picture = render(&frame, pixels.0, pixels.1);
                    let drawn: Vec<(u32, u32)> = (0..pixels.1)
                        .flat_map(|j| (0..pixels.0).map(move |i| (i, j)))
                        .filter(|(i, j)| {
                            let at = (*j * pixels.0 + *i) as usize * 4;
                            picture.rgba[at..at + 3] != [0, 0, 0]
                        })
                        .collect();
                    let (step_x, step_y) = (320.0 / pixels.0 as f32, 200.0 / pixels.1 as f32);
                    let near = |low: f32, high: f32, step: f32, count: u32| {
                        pixel_span(low - 4.0, high + 4.0, step, count)
                    };
                    let last = cells(&draw).last().unwrap().bounds();
                    let mut want = Vec::new();
                    for j in near(y, last.1.1, step_y, pixels.1) {
                        for i in near(x, x + 6.0 * size, step_x, pixels.0) {
                            let (px, py) = ((i as f32 + 0.5) * step_x, (j as f32 + 0.5) * step_y);
                            if covers(&draw, px, py) {
                                want.push((i, j));
                            }
                        }
                    }
                    assert_eq!(drawn, want, "{size} {x} {y} {pixels:?}");
                }
            }
        }
        assert!(inexact >= 3);
        // A bound comes from the text's corner: at 10 points, the fourth
        // character's first column is x + 18 * u, which is not the sum of
        // the widths of the cells before it.
        let draw = text(0.1, 0.0, "ABCD", 10.0);
        let u = 10.0f32 / 12.0;
        assert_eq!(cells(&draw)[3].bounds().0.0, 0.1 + 18.0 * u);
    }

    #[test]
    fn the_replacement_glyph_and_eth() {
        let replacement = font().glyphs.len() - 1;
        let lacking = text(
            0.0,
            0.0,
            "\t\r\u{1b}\0\u{7f}\u{85}\u{ad}\u{20ac}\u{2192}\u{1f600}",
            12.0,
        );
        let cells = cells(&lacking);
        assert_eq!(cells.len(), 10);
        for (k, cell) in cells.iter().enumerate() {
            assert_eq!(
                (cell.glyph, cell.column),
                (replacement, 6 * k as u32),
                "{k}"
            );
        }
        let mut box_pixels = at_one(&text(10.0, 20.0, "\t", 12.0));
        box_pixels.sort_unstable();
        let mut want: Vec<(u32, u32)> = (10..15)
            .flat_map(|i| (23..30).map(move |j| (i, j)))
            .filter(|&(i, j)| i == 10 || i == 14 || j == 23 || j == 29)
            .collect();
        want.sort_unstable();
        assert_eq!(box_pixels, want);

        // `ð` reaches the sixth column of its cell; the next cell begins after it.
        let eth = at_one(&text(10.0, 20.0, "\u{f0}A", 12.0));
        assert!(eth.contains(&(15, 23)));
        let a: Vec<(u32, u32)> = glyph_pixels('A')
            .iter()
            .map(|&(j, r)| (16 + j, 20 + r))
            .collect();
        assert!(a.iter().all(|pixel| eth.contains(pixel)));
        assert_eq!(eth.len(), glyph_pixels('\u{f0}').len() + a.len());
    }

    #[test]
    fn line_breaks() {
        let at = |string: &str| -> Vec<(u32, u32)> {
            cells(&text(5.0, 5.0, string, 12.0))
                .iter()
                .map(|cell| (cell.column, cell.row))
                .collect()
        };
        assert_eq!(at("\nA"), [(0, 12)]);
        assert_eq!(at("A\n\nB"), [(0, 0), (0, 24)]);
        assert_eq!(at("A\n"), at("A"));
        assert_eq!(at("A\r\nB"), [(0, 0), (6, 0), (0, 12)]);
        assert_eq!(at(" A\u{a0}B"), [(6, 0), (18, 0)]);
        assert_eq!(
            at_one(&text(5.0, 5.0, "A\n", 12.0)),
            at_one(&text(5.0, 5.0, "A", 12.0))
        );
    }

    #[test]
    fn text_that_covers_nothing() {
        for draw in [
            text(f32::NAN, 0.0, "A", 12.0),
            text(0.0, f32::NAN, "A", 12.0),
            text(0.0, 0.0, "A", f32::NAN),
            text(0.0, 0.0, "A", 0.0),
            text(0.0, 0.0, "A", -0.0),
            text(0.0, 0.0, "A", -12.0),
            text(0.0, 0.0, "", 12.0),
            text(0.0, 0.0, "  \n\u{a0}", 12.0),
        ] {
            assert!(at_one(&draw).is_empty(), "{draw:?}");
            let frame = Frame {
                width: 128,
                height: 128,
                background: [0, 0, 0, 255],
                draws: vec![draw],
            };
            assert!(
                render(&frame, 128, 128)
                    .rgba
                    .chunks(4)
                    .all(|p| p == [0, 0, 0, 255])
            );
        }
        assert!(!at_one(&text(0.0, 0.0, "A", 12.0)).is_empty());
    }

    #[test]
    fn text_is_read() {
        let frame = parse(
            "draws: 1 tick, 320x200, 2 draws\n  Window.background = Color(0, 0, 0, 255)\n  \
             Draw.text(8.0, 8.5, \"A, \\\"B\\\"\\n\\t\\r\\0\\e\\\\\\#{x}\\x01\\x7F é\", 24.0, Color(1, 2, 3, 255))\n  \
             Draw.text(NaN, 0.0, \"\", -1.0, Color(0, 0, 0, 0))\n",
        )
        .unwrap();
        assert_eq!(frame.draws[0], {
            let mut d = text(8.0, 8.5, "A, \"B\"\n\t\r\0\u{1b}\\#{x}\u{1}\u{7f} é", 24.0);
            d.color = [1, 2, 3, 255];
            d
        });
        assert!(frame.draws[1].n[0].is_nan() && frame.draws[1].text.is_empty());
        assert!(parse("draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n  Draw.text(1.0, 1.0, \"open, 2.0, Color(0, 0, 0, 255))\n").is_err());
    }

    fn image_draw(x: f32, y: f32, image: Option<ImageRef>, scale: f32, color: [u8; 4]) -> Draw {
        Draw {
            color,
            image,
            ..draw(Shape::Image, &[x, y, scale])
        }
    }

    fn image_ref(name: &str, frame: Option<u32>, flip_x: bool, flip_y: bool) -> ImageRef {
        ImageRef {
            name: name.to_string(),
            frame,
            flip_x,
            flip_y,
        }
    }

    fn single_asset(width: u32, height: u32, rgba: Vec<u8>) -> ImageAsset {
        ImageAsset {
            width,
            height,
            cell_width: width,
            cell_height: height,
            columns: 1,
            frames: 1,
            rgba,
        }
    }

    /// Unique non-black opaque RGBA color encoding `(c, r)` for a texel grid
    /// of up to 255 columns and 255 rows.
    fn unique_texel(c: u32, r: u32) -> [u8; 4] {
        [
            (c as u8).wrapping_add(1),
            (r as u8).wrapping_add(1),
            200,
            255,
        ]
    }

    fn unique_image(width: u32, height: u32) -> ImageAsset {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for r in 0..height {
            for c in 0..width {
                rgba.extend_from_slice(&unique_texel(c, r));
            }
        }
        single_asset(width, height, rgba)
    }

    /// Brute-force lookup of all texel indices `i in 0..count` with
    /// `bound(i) <= p < bound(i + 1)`.
    fn brute_indices(origin: f32, count: u32, scale: f32, p: f32) -> Vec<u32> {
        (0..count)
            .filter(|&i| {
                texel_bound(origin, i, scale) <= p && p < texel_bound(origin, i + 1, scale)
            })
            .collect()
    }

    #[test]
    fn image_is_read() {
        let frame = parse(
            "draws: 1 tick, 320x200, 7 draws\n  Window.background = Color(0, 0, 0, 255)\n  \
             Draw.image(10.0, 20.0, Image(), 1.0, Color(255, 255, 255, 255))\n  \
             Draw.image(1.0, 2.0, HERO, 3.0, Color(10, 20, 30, 40))\n  \
             Draw.image(40.0, 52.5, MOTH[2], 2.0, Color(255, 255, 255, 255))\n  \
             Draw.image(40.0, 52.5, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))\n  \
             Draw.image(0.0, 0.0, HERO.flip_y, 1.0, Color(255, 255, 255, 255))\n  \
             Draw.image(0.0, 0.0, MOTH[0].flip_x.flip_y, 0.5, Color(255, 255, 255, 255))\n  \
             Draw.image(NaN, -0.0, HERO_2, -1.0, Color(0, 0, 0, 0))\n",
        )
        .unwrap();
        assert_eq!(frame.draws[0], image_draw(10.0, 20.0, None, 1.0, WHITE));
        assert_eq!(
            frame.draws[1],
            image_draw(
                1.0,
                2.0,
                Some(image_ref("HERO", None, false, false)),
                3.0,
                [10, 20, 30, 40]
            )
        );
        assert_eq!(
            frame.draws[2],
            image_draw(
                40.0,
                52.5,
                Some(image_ref("MOTH", Some(2), false, false)),
                2.0,
                WHITE
            )
        );
        assert_eq!(
            frame.draws[3],
            image_draw(
                40.0,
                52.5,
                Some(image_ref("MOTH", Some(2), true, false)),
                2.0,
                WHITE
            )
        );
        assert_eq!(
            frame.draws[4],
            image_draw(
                0.0,
                0.0,
                Some(image_ref("HERO", None, false, true)),
                1.0,
                WHITE
            )
        );
        assert_eq!(
            frame.draws[5],
            image_draw(
                0.0,
                0.0,
                Some(image_ref("MOTH", Some(0), true, true)),
                0.5,
                WHITE
            )
        );
        let special = &frame.draws[6];
        assert!(special.n[0].is_nan());
        assert!(special.n[1] == 0.0 && special.n[1].is_sign_negative());
        assert_eq!(special.n[2], -1.0);
        assert_eq!(special.image, Some(image_ref("HERO_2", None, false, false)));

        for bad in [
            "HERO.flip_y.flip_x",
            "HERO.flip_x.flip_x",
            "HERO.flip_y.flip_y",
            "Image().flip_x",
            "MOTH[]",
            "MOTH[-1]",
            "MOTH[1][2]",
            "123",
            "",
        ] {
            let answer = format!(
                "draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n  \
                 Draw.image(1.0, 1.0, {bad}, 1.0, Color(255, 255, 255, 255))\n"
            );
            assert!(parse(&answer).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn texels_and_rows_share_their_bounds() {
        let asset = unique_image(4, 3);
        let mut images = HashMap::new();
        images.insert("IMG".to_string(), asset);
        for (x, y) in TEXT_PLACES {
            for scale in [1.0f32, 2.0, 0.3, 1.3, 1.7, 0.75, 13.000_001] {
                for c in 0..4 {
                    assert!(texel_bound(x, c, scale) <= texel_bound(x, c + 1, scale));
                }
                for r in 0..3 {
                    assert!(texel_bound(y, r, scale) <= texel_bound(y, r + 1, scale));
                }
                for pixels in SCALES.into_iter().chain([(333, 211)]) {
                    let frame = Frame {
                        width: 320,
                        height: 200,
                        background: [0, 0, 0, 255],
                        draws: vec![image_draw(
                            x,
                            y,
                            Some(image_ref("IMG", None, false, false)),
                            scale,
                            WHITE,
                        )],
                    };
                    let picture = render_with_images(&frame, pixels.0, pixels.1, &images);
                    let (step_x, step_y) = (320.0 / pixels.0 as f32, 200.0 / pixels.1 as f32);
                    let (x0, x1) = (texel_bound(x, 0, scale), texel_bound(x, 4, scale));
                    let (y0, y1) = (texel_bound(y, 0, scale), texel_bound(y, 3, scale));
                    for j in pixel_span(y0, y1, step_y, pixels.1) {
                        let py = (j as f32 + 0.5) * step_y;
                        let rs = brute_indices(y, 3, scale, py);
                        assert_eq!(rs.len(), usize::from(y0 <= py && py < y1));
                        for i in pixel_span(x0, x1, step_x, pixels.0) {
                            let px = (i as f32 + 0.5) * step_x;
                            let cs = brute_indices(x, 4, scale, px);
                            assert_eq!(cs.len(), usize::from(x0 <= px && px < x1));
                            let at = (j * pixels.0 + i) as usize * 4;
                            let want = match (cs.first(), rs.first()) {
                                (Some(&c), Some(&r)) => unique_texel(c, r),
                                _ => [0, 0, 0, 255],
                            };
                            assert_eq!(
                                &picture.rgba[at..at + 4],
                                &want,
                                "{x} {y} {scale} {pixels:?} pixel ({i}, {j})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn image_scale_of_one_puts_each_texel_on_a_pixel() {
        let mut images = HashMap::new();
        images.insert("HERO".to_string(), unique_image(16, 16));
        let frame = Frame {
            width: 64,
            height: 64,
            background: [0, 0, 0, 255],
            draws: vec![image_draw(
                10.0,
                20.0,
                Some(image_ref("HERO", None, false, false)),
                1.0,
                WHITE,
            )],
        };
        let picture = render_with_images(&frame, 64, 64, &images);
        for j in 0..64u32 {
            for i in 0..64u32 {
                let at = (j * 64 + i) as usize * 4;
                let want = if (10..26).contains(&i) && (20..36).contains(&j) {
                    unique_texel(i - 10, j - 20)
                } else {
                    [0, 0, 0, 255]
                };
                assert_eq!(&picture.rgba[at..at + 4], &want, "pixel ({i}, {j})");
            }
        }

        // At scale 2, and at scale 1 on a window scale of 2, each texel is 2x2 pixels.
        let frame_two = Frame {
            width: 64,
            height: 64,
            background: [0, 0, 0, 255],
            draws: vec![image_draw(
                10.0,
                20.0,
                Some(image_ref("HERO", None, false, false)),
                2.0,
                WHITE,
            )],
        };
        let pic_two = render_with_images(&frame_two, 64, 64, &images);
        let pic_hidpi = render_with_images(&frame, 128, 128, &images);
        for j in 0..64u32 {
            for i in 0..64u32 {
                let at = (j * 64 + i) as usize * 4;
                let want = if (10..42).contains(&i) && (20..52).contains(&j) {
                    unique_texel((i - 10) / 2, (j - 20) / 2)
                } else {
                    [0, 0, 0, 255]
                };
                assert_eq!(&pic_two.rgba[at..at + 4], &want, "scale 2 ({i}, {j})");
            }
        }
        for j in 0..128u32 {
            for i in 0..128u32 {
                let at = (j * 128 + i) as usize * 4;
                let want = if (20..52).contains(&i) && (40..72).contains(&j) {
                    unique_texel((i - 20) / 2, (j - 40) / 2)
                } else {
                    [0, 0, 0, 255]
                };
                assert_eq!(&pic_hidpi.rgba[at..at + 4], &want, "hidpi ({i}, {j})");
            }
        }
    }

    #[test]
    fn image_scales_that_make_bounds_inexact() {
        let mut images = HashMap::new();
        images.insert("IMG".to_string(), unique_image(8, 6));
        let scales = [0.3f32, 1.3, 1.7, 1.0 / 3.0, 0.7, 13.000_001];
        for scale in scales {
            for (x, y) in TEXT_PLACES {
                for pixels in SCALES.into_iter().chain([(333, 211)]) {
                    let frame = Frame {
                        width: 320,
                        height: 200,
                        background: [0, 0, 0, 255],
                        draws: vec![image_draw(
                            x,
                            y,
                            Some(image_ref("IMG", None, false, false)),
                            scale,
                            WHITE,
                        )],
                    };
                    let picture = render_with_images(&frame, pixels.0, pixels.1, &images);
                    let (step_x, step_y) = (320.0 / pixels.0 as f32, 200.0 / pixels.1 as f32);
                    for j in 0..pixels.1 {
                        let py = (j as f32 + 0.5) * step_y;
                        let rs = brute_indices(y, 6, scale, py);
                        assert!(rs.len() <= 1);
                        for i in 0..pixels.0 {
                            let px = (i as f32 + 0.5) * step_x;
                            let cs = brute_indices(x, 8, scale, px);
                            assert!(cs.len() <= 1);
                            let at = (j * pixels.0 + i) as usize * 4;
                            let want = match (cs.first(), rs.first()) {
                                (Some(&c), Some(&r)) => unique_texel(c, r),
                                _ => [0, 0, 0, 255],
                            };
                            assert_eq!(
                                &picture.rgba[at..at + 4],
                                &want,
                                "{scale} {x} {y} {pixels:?} ({i}, {j})"
                            );
                        }
                    }
                }
            }
        }
        // Bounds come from the image's corner (`x + c * u`), not repeated sums.
        let mut stepped = 0.1f32;
        for _ in 0..10 {
            stepped += 0.3f32;
        }
        assert_ne!(texel_bound(0.1, 10, 0.3), stepped);
    }

    #[test]
    fn image_whose_bounds_repeat() {
        // 8192 texels wide at scale 0.00005 near x = 8000.3: adjacent bounds
        // collapse to the same 32-bit float and cover nothing.
        let width = 8192u32;
        let encode = |c: u32| [(c & 0xff) as u8, ((c >> 8) & 0xff) as u8, 255, 255];
        let mut rgba = Vec::with_capacity((width * 4) as usize);
        for c in 0..width {
            rgba.extend_from_slice(&encode(c));
        }
        let mut images = HashMap::new();
        images.insert("WIDE".to_string(), single_asset(width, 1, rgba));

        let (x, y, scale) = (8000.3f32, 0.49998f32, 0.00005f32);
        assert!(texel_bound(y, 0, scale) <= 0.5 && 0.5 < texel_bound(y, 1, scale));
        let repeated = (0..width)
            .filter(|&c| texel_bound(x, c, scale) == texel_bound(x, c + 1, scale))
            .count();
        assert!(repeated > 7000, "expected repeating bounds, got {repeated}");

        for pixel_width in [8002u32, 80020] {
            let frame = Frame {
                width: 8002,
                height: 1,
                background: [0, 0, 0, 255],
                draws: vec![image_draw(
                    x,
                    y,
                    Some(image_ref("WIDE", None, false, false)),
                    scale,
                    WHITE,
                )],
            };
            let picture = render_with_images(&frame, pixel_width, 1, &images);
            let step_x = 8002.0 / pixel_width as f32;
            let mut covered_count = 0usize;
            for i in pixel_span(
                texel_bound(x, 0, scale) - 1.0,
                texel_bound(x, width, scale) + 1.0,
                step_x,
                pixel_width,
            ) {
                let px = (i as f32 + 0.5) * step_x;
                let matches = brute_indices(x, width, scale, px);
                assert!(matches.len() <= 1);
                let want = match matches.first() {
                    Some(&c) => {
                        covered_count += 1;
                        encode(c)
                    }
                    None => [0, 0, 0, 255],
                };
                let at = i as usize * 4;
                assert_eq!(&picture.rgba[at..at + 4], &want, "px={px}");
            }
            assert!(covered_count > 0);
        }

        // Large negative origin with scale 128 crossing the frame around 0..320.
        let (neg_x, big_scale) = (-1_000_000.0f32, 128.0f32);
        for pixel_width in [320u32, 480] {
            let frame = Frame {
                width: 320,
                height: 2,
                background: [0, 0, 0, 255],
                draws: vec![image_draw(
                    neg_x,
                    0.0,
                    Some(image_ref("WIDE", None, false, false)),
                    big_scale,
                    WHITE,
                )],
            };
            let picture = render_with_images(&frame, pixel_width, 2, &images);
            let step_x = 320.0 / pixel_width as f32;
            for i in 0..pixel_width {
                let px = (i as f32 + 0.5) * step_x;
                let matches = brute_indices(neg_x, width, big_scale, px);
                assert_eq!(matches.len(), 1);
                let want = encode(matches[0]);
                assert_eq!(&picture.rgba[i as usize * 4..i as usize * 4 + 4], &want);
            }
        }

        // Direct check of texel_index on long repeating runs at x = 1_000_000.
        let (far_x, small_scale) = (1_000_000.0f32, 0.01f32);
        let mut distinct = 0usize;
        for c in 0..width {
            let lo = texel_bound(far_x, c, small_scale);
            let hi = texel_bound(far_x, c + 1, small_scale);
            if lo < hi {
                distinct += 1;
                assert_eq!(texel_index(far_x, width, small_scale, lo), Some(c));
                let mid = lo + (hi - lo) * 0.5;
                if lo <= mid && mid < hi {
                    assert_eq!(texel_index(far_x, width, small_scale, mid), Some(c));
                }
            }
        }
        assert!(distinct > 100 && distinct < width as usize / 2);
    }

    #[test]
    fn image_mirrors_do_not_move_the_rectangle() {
        let (w, h) = (5u32, 3u32);
        let mut images = HashMap::new();
        images.insert("ASYM".to_string(), unique_image(w, h));

        for (size, pixels, x, y, scale) in [
            ((64u32, 64u32), (64u32, 64u32), 10.0f32, 20.0f32, 1.0f32),
            ((320, 200), (480, 300), 10.3, 20.7, 1.7),
        ] {
            let (step_x, step_y) = (
                size.0 as f32 / pixels.0 as f32,
                size.1 as f32 / pixels.1 as f32,
            );
            let mut covered_sets = Vec::new();
            for (flip_x, flip_y) in [(false, false), (true, false), (false, true), (true, true)] {
                let frame = Frame {
                    width: size.0,
                    height: size.1,
                    background: [0, 0, 0, 255],
                    draws: vec![image_draw(
                        x,
                        y,
                        Some(image_ref("ASYM", None, flip_x, flip_y)),
                        scale,
                        WHITE,
                    )],
                };
                let picture = render_with_images(&frame, pixels.0, pixels.1, &images);
                let mut covered_pixels = Vec::new();
                for j in 0..pixels.1 {
                    let py = (j as f32 + 0.5) * step_y;
                    let r = texel_index(y, h, scale, py);
                    for i in 0..pixels.0 {
                        let px = (i as f32 + 0.5) * step_x;
                        let c = texel_index(x, w, scale, px);
                        let at = (j * pixels.0 + i) as usize * 4;
                        let got = &picture.rgba[at..at + 4];
                        match (c, r) {
                            (Some(c), Some(r)) => {
                                covered_pixels.push((i, j));
                                let tc = if flip_x { w - 1 - c } else { c };
                                let tr = if flip_y { h - 1 - r } else { r };
                                assert_eq!(
                                    got,
                                    &unique_texel(tc, tr),
                                    "flip=({flip_x},{flip_y}) ({i},{j})"
                                );
                            }
                            _ => assert_eq!(got, &[0, 0, 0, 255]),
                        }
                    }
                }
                assert!(!covered_pixels.is_empty());
                covered_sets.push(covered_pixels);
            }
            for other in &covered_sets[1..] {
                assert_eq!(&covered_sets[0], other);
            }
        }
    }

    #[test]
    fn sheet_frame_in_last_column_and_last_row() {
        let (cell_w, cell_h, columns, rows) = (5u32, 4u32, 4u32, 3u32);
        let (sheet_w, sheet_h, frames) = (cell_w * columns, cell_h * rows, columns * rows);
        let cell_color = |f: u32, tc: u32, tr: u32| -> [u8; 4] {
            [
                (f * 20 + 10) as u8,
                (tc * 40 + 15) as u8,
                (tr * 50 + 25) as u8,
                255,
            ]
        };
        let mut rgba = vec![0u8; (sheet_w * sheet_h * 4) as usize];
        for f in 0..frames {
            let ox = (f % columns) * cell_w;
            let oy = (f / columns) * cell_h;
            for tr in 0..cell_h {
                for tc in 0..cell_w {
                    let at = ((oy + tr) * sheet_w + (ox + tc)) as usize * 4;
                    rgba[at..at + 4].copy_from_slice(&cell_color(f, tc, tr));
                }
            }
        }
        let mut images = HashMap::new();
        images.insert(
            "SHEET".to_string(),
            ImageAsset {
                width: sheet_w,
                height: sheet_h,
                cell_width: cell_w,
                cell_height: cell_h,
                columns,
                frames,
                rgba,
            },
        );

        // Test first frame (0), middle frame (6), and last frame (11 = col 3, row 2),
        // including mirroring on the last frame.
        for (f, flip_x, flip_y) in [
            (0u32, false, false),
            (6, false, false),
            (11, false, false),
            (11, true, true),
        ] {
            let frame = Frame {
                width: 16,
                height: 16,
                background: [0, 0, 0, 255],
                draws: vec![image_draw(
                    3.0,
                    4.0,
                    Some(image_ref("SHEET", Some(f), flip_x, flip_y)),
                    1.0,
                    WHITE,
                )],
            };
            let picture = render_with_images(&frame, 16, 16, &images);
            for j in 0..16u32 {
                for i in 0..16u32 {
                    let at = (j * 16 + i) as usize * 4;
                    let want = if (3..3 + cell_w).contains(&i) && (4..4 + cell_h).contains(&j) {
                        let c = i - 3;
                        let r = j - 4;
                        let tc = if flip_x { cell_w - 1 - c } else { c };
                        let tr = if flip_y { cell_h - 1 - r } else { r };
                        cell_color(f, tc, tr)
                    } else {
                        [0, 0, 0, 255]
                    };
                    assert_eq!(&picture.rgba[at..at + 4], &want, "frame {f} ({i},{j})");
                }
            }
        }

        // Frame index equal to frame count draws nothing.
        let oob = Frame {
            width: 16,
            height: 16,
            background: [0, 0, 0, 255],
            draws: vec![image_draw(
                0.0,
                0.0,
                Some(image_ref("SHEET", Some(frames), false, false)),
                1.0,
                WHITE,
            )],
        };
        assert!(
            render_with_images(&oob, 16, 16, &images)
                .rgba
                .chunks(4)
                .all(|p| p == [0, 0, 0, 255])
        );
    }

    #[test]
    fn texel_alpha_under_color_alpha() {
        for v in 0..=255u8 {
            assert_eq!(tint([v, v, v, v], WHITE), [v, v, v, v]);
        }

        // Four texels: alpha 0, 128, 255, and 1 (to check non-zero product rounding to 0).
        let texels = [
            [200u8, 100, 50, 0],
            [200, 100, 50, 128],
            [200, 100, 50, 255],
            [200, 100, 50, 1],
        ];
        let mut rgba = Vec::new();
        for t in texels {
            rgba.extend_from_slice(&t);
        }
        let mut images = HashMap::new();
        images.insert("ALPHA".to_string(), single_asset(4, 1, rgba));

        // Draw a translucent rect first so every pixel starts at layers = 1.
        let bg = [40u8, 80, 120, 255];
        let under_rect = [200u8, 150, 100, 100];
        let base = [
            over(100, 200, 40),
            over(100, 150, 80),
            over(100, 100, 120),
            255,
        ];

        for ka in [0u8, 1, 128, 255] {
            let color = [128, 255, 64, ka];
            let frame = Frame {
                width: 4,
                height: 1,
                background: bg,
                draws: vec![
                    Draw {
                        color: under_rect,
                        ..draw(Shape::Rect, &[0.0, 0.0, 4.0, 1.0])
                    },
                    image_draw(
                        0.0,
                        0.0,
                        Some(image_ref("ALPHA", None, false, false)),
                        1.0,
                        color,
                    ),
                ],
            };
            let picture = render_with_images(&frame, 4, 1, &images);
            for (i, t) in texels.iter().enumerate() {
                let m = tint(*t, color);
                let (want_rgb, want_layers) = if m[3] == 0 {
                    (base, 1u32)
                } else if m[3] == 255 {
                    ([m[0], m[1], m[2], 255], 0u32)
                } else {
                    (
                        [
                            over(m[3], m[0], base[0]),
                            over(m[3], m[1], base[1]),
                            over(m[3], m[2], base[2]),
                            255,
                        ],
                        2u32,
                    )
                };
                assert_eq!(
                    &picture.rgba[i * 4..i * 4 + 4],
                    &want_rgb,
                    "ta={} ka={ka}",
                    t[3]
                );
                assert_eq!(picture.layers[i], want_layers, "ta={} ka={ka}", t[3]);
            }
        }
    }

    #[test]
    fn images_that_cover_nothing() {
        let mut images = HashMap::new();
        images.insert("HERO".to_string(), unique_image(4, 4));
        let hero = Some(image_ref("HERO", None, false, false));

        for d in [
            image_draw(0.0, 0.0, None, 1.0, WHITE),
            image_draw(f32::NAN, 0.0, hero.clone(), 1.0, WHITE),
            image_draw(0.0, f32::NAN, hero.clone(), 1.0, WHITE),
            image_draw(0.0, 0.0, hero.clone(), f32::NAN, WHITE),
            image_draw(0.0, 0.0, hero.clone(), 0.0, WHITE),
            image_draw(0.0, 0.0, hero.clone(), -0.0, WHITE),
            image_draw(0.0, 0.0, hero.clone(), -1.0, WHITE),
            image_draw(0.0, 0.0, hero.clone(), f32::NEG_INFINITY, WHITE),
            image_draw(
                0.0,
                0.0,
                Some(image_ref("MISSING", None, false, false)),
                1.0,
                WHITE,
            ),
            image_draw(
                0.0,
                0.0,
                Some(image_ref("HERO", Some(1), false, false)),
                1.0,
                WHITE,
            ),
        ] {
            let frame = Frame {
                width: 16,
                height: 16,
                background: [12, 34, 56, 255],
                draws: vec![d.clone()],
            };
            let picture = render_with_images(&frame, 16, 16, &images);
            assert!(
                picture.rgba.chunks(4).all(|p| p == [12, 34, 56, 255]),
                "{d:?}"
            );
            assert!(picture.layers.iter().all(|&l| l == 0), "{d:?}");
        }

        // Control: a valid draw of the same asset paints pixels.
        let valid = Frame {
            width: 16,
            height: 16,
            background: [12, 34, 56, 255],
            draws: vec![image_draw(0.0, 0.0, hero, 1.0, WHITE)],
        };
        assert!(
            render_with_images(&valid, 16, 16, &images)
                .rgba
                .chunks(4)
                .any(|p| p != [12, 34, 56, 255])
        );
    }

    #[test]
    fn even_texels_at_each_named_scale() {
        // Window widths named in the spec, scaled the way the runtime rounds
        // `points * num / den` (halves rounded up).
        let scaled_by = |points: u32, num: u32, den: u32| (points * num * 2 + den) / (den * 2);
        let encode = |c: u32| [(c & 0xff) as u8, ((c >> 8) & 0xff) as u8, 255, 255];

        let cases: &[(u32, &[(u32, u32)])] = &[
            (1, &[(1, 1), (2, 1)]),
            (2, &[(1, 1), (3, 2), (2, 1)]),
            (4, &[(1, 1), (5, 4), (3, 2), (2, 1)]),
        ];

        for &window_width in &[320u32, 333, 401, 1280] {
            for &(image_scale, window_scales) in cases {
                let cols = window_width / image_scale;
                let mut rgba = Vec::with_capacity((cols * 4) as usize);
                for c in 0..cols {
                    rgba.extend_from_slice(&encode(c));
                }
                let mut images = HashMap::new();
                images.insert("STRIP".to_string(), single_asset(cols, 1, rgba));

                for &(num, den) in window_scales {
                    let pixel_width = scaled_by(window_width, num, den);
                    let expected = image_scale * num / den;
                    let frame = Frame {
                        width: window_width,
                        height: image_scale,
                        background: [0, 0, 0, 255],
                        draws: vec![image_draw(
                            0.0,
                            0.0,
                            Some(image_ref("STRIP", None, false, false)),
                            image_scale as f32,
                            WHITE,
                        )],
                    };
                    let picture = render_with_images(&frame, pixel_width, 1, &images);
                    let mut counts = vec![0u32; cols as usize];
                    for p in picture.rgba.chunks_exact(4) {
                        if p[2] == 255 {
                            let c = u32::from(p[0]) | (u32::from(p[1]) << 8);
                            counts[c as usize] += 1;
                        }
                    }
                    for (c, &got) in counts.iter().enumerate() {
                        assert_eq!(
                            got, expected,
                            "window {window_width}pt ({pixel_width}px), image scale {image_scale}, \
                             window scale {num}/{den}, column {c}"
                        );
                    }
                }
            }
        }
    }

    impl Draw {
        fn with(self, color: [u8; 4]) -> Draw {
            Draw { color, ..self }
        }
    }
}
