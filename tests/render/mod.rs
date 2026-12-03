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
    Ellipse,
    /// `Draw.line(…, end_width: w)`: its numbers are `x1`, `y1`, `x2`,
    /// `y2`, `width` and `end_width`.
    TaperedLine,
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
            "ellipse" => (Shape::Ellipse, 4),
            _ => return None,
        })
    }
}

/// A canonical quarter turn on an image, applied after any mirror.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Cw,
    Ccw,
}

/// A declared image or frame of a sheet and its mirrors and optional quarter
/// turn, as `draws` writes it. `None` on a `Draw` of `Shape::Image` is the
/// empty image `Image()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    pub name: String,
    pub frame: Option<u32>,
    pub flip_x: bool,
    pub flip_y: bool,
    pub turn: Option<Turn>,
}

impl ImageRef {
    /// The 3-bit orientation `(fx, fy, sw)` of this image, matching the
    /// canonical $D_4$ encoding (`o = fx | (fy << 1) | (sw << 2)`).
    pub fn orientation(&self) -> (bool, bool, bool) {
        let mut o = u8::from(self.flip_x) | (u8::from(self.flip_y) << 1);
        if let Some(turn) = self.turn {
            let fx = o & 1;
            let fy = (o >> 1) & 1;
            o = match turn {
                Turn::Cw => (fy ^ 1) | (fx << 1) | 4,
                Turn::Ccw => fy | ((fx ^ 1) << 1) | 4,
            };
        }
        ((o & 1) != 0, (o & 2) != 0, (o & 4) != 0)
    }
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

/// Logical view scaling mode of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Window,
    Fit(u32, u32),
    Integer(u32, u32),
    Expand(u32, u32),
}

/// 2D filter mode for a frame or span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterMode {
    #[default]
    Crisp,
    Pixel,
    Smooth,
}

/// 2D camera state as written in `View.state(camera: Camera2D(...))`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub angle: f64,
}

/// Per-draw view state `(layer, camera, filter, blend)`: `light` when the
/// blend is `Blend::Add`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewState {
    pub layer: i64,
    pub camera: Option<Camera>,
    pub filter: FilterMode,
    pub light: bool,
}

/// Frame-wide view configuration parsed from `draws` header lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewConfig {
    pub mode: ViewMode,
    pub letterbox: [u8; 4],
    pub filter: FilterMode,
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            mode: ViewMode::Window,
            letterbox: [0, 0, 0, 255],
            filter: FilterMode::Crisp,
        }
    }
}

/// The direction of a gradient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Down,
    Right,
    Out,
}

impl Way {
    fn named(name: &str) -> Option<Way> {
        Some(match name {
            "down" => Way::Down,
            "right" => Way::Right,
            "out" => Way::Out,
            _ => return None,
        })
    }
}

/// The paint of a draw whose color is a gradient: its direction and its
/// second color (the first is the draw's `color`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gradient {
    pub way: Way,
    pub to: [u8; 4],
}

/// One draw: its shape, its numbers in the order of the statement's
/// arguments (unused ones zero; for text `x`, `y` and `size`; for an image
/// `x`, `y` and `scale`), its color (a gradient's first), its gradient, the
/// text of a draw of text, the image of a draw of an image (`None` for
/// other shapes and for `Image()`), the optional rotation angle in radians
/// for `Draw.rect` and `Draw.image`, the optional `z:` sort key, and the
/// active `ViewState` of the span.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub shape: Shape,
    pub n: [f32; 6],
    pub color: [u8; 4],
    pub gradient: Option<Gradient>,
    pub text: String,
    pub image: Option<ImageRef>,
    pub angle: Option<f32>,
    pub z: Option<f32>,
    pub state: ViewState,
}

/// A frame as `draws` lists it: the window's size in points, its
/// background, its logical view configuration, and its draws in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub background: [u8; 4],
    pub view: ViewConfig,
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

fn parse_filter(text: &str) -> Option<FilterMode> {
    match text {
        "Filter::Crisp" => Some(FilterMode::Crisp),
        "Filter::Pixel" => Some(FilterMode::Pixel),
        "Filter::Smooth" => Some(FilterMode::Smooth),
        _ => None,
    }
}

fn parse_view_mode_line(line: &str) -> Option<ViewMode> {
    let rest = line.strip_prefix("  View.")?;
    let (mode_name, rest) = rest.split_once('(')?;
    let inside = rest.strip_suffix(')')?;
    let (ws, hs) = inside.split_once(", ")?;
    let w = ws.parse::<u32>().ok().filter(|&v| v > 0)?;
    let h = hs.parse::<u32>().ok().filter(|&v| v > 0)?;
    match mode_name {
        "fit" => Some(ViewMode::Fit(w, h)),
        "integer" => Some(ViewMode::Integer(w, h)),
        "expand" => Some(ViewMode::Expand(w, h)),
        _ => None,
    }
}

fn parse_f64_token(text: &str) -> Option<f64> {
    match text {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => text.parse::<f64>().ok(),
    }
}

fn parse_f32_token(text: &str) -> Option<f32> {
    match text {
        "NaN" => Some(f32::NAN),
        "Infinity" => Some(f32::INFINITY),
        "-Infinity" => Some(f32::NEG_INFINITY),
        _ => text.parse::<f32>().ok(),
    }
}

fn parse_view_state(line: &str, default_filter: FilterMode) -> Result<ViewState, String> {
    let parsed = (|| {
        let mut rest = line
            .strip_prefix("  View.state(layer: ")?
            .strip_suffix(')')?;
        let (layer_str, after_layer) = match rest.split_once(", ") {
            Some((l, r)) => (l, r),
            None => (rest, ""),
        };
        let layer = layer_str.parse::<i64>().ok()?;
        rest = after_layer;
        let mut camera = None;
        if let Some(after_cam) = rest.strip_prefix("camera: ") {
            if let Some(after_screen) = after_cam.strip_prefix("screen") {
                rest = after_screen.strip_prefix(", ").unwrap_or(after_screen);
            } else if let Some(cam_body) = after_cam.strip_prefix("Camera2D(x: ") {
                let (xs, cam_body) = cam_body.split_once(", y: ")?;
                let (ys, cam_body) = cam_body.split_once(", zoom: ")?;
                let (zs, cam_body) = cam_body.split_once(", angle: ")?;
                let (as_, after_paren) = cam_body.split_once(')')?;
                camera = Some(Camera {
                    x: parse_f64_token(xs)?,
                    y: parse_f64_token(ys)?,
                    zoom: parse_f64_token(zs)?,
                    angle: parse_f64_token(as_)?,
                });
                rest = after_paren.strip_prefix(", ").unwrap_or(after_paren);
            } else {
                return None;
            }
        }
        let mut filter = default_filter;
        if let Some(after_filter) = rest.strip_prefix("filter: ") {
            let (name, after) = after_filter.split_once(", ").unwrap_or((after_filter, ""));
            filter = parse_filter(name)?;
            rest = after;
        }
        let mut light = false;
        if let Some(after_blend) = rest.strip_prefix("blend: ") {
            light = match after_blend {
                "Blend::Add" => true,
                "Blend::Over" => false,
                _ => return None,
            };
            rest = "";
        }
        rest.is_empty().then_some(ViewState {
            layer,
            camera,
            filter,
            light,
        })
    })();
    parsed.ok_or_else(|| format!("not a view state: {line}"))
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
/// Every page must give the size, background, and view configuration of the
/// first; each page resets its active `View.state(...)` to the frame default
/// before listing draws.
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
        let mut view = ViewConfig::default();
        if let Some(next_line) = lines.peek().copied()
            && let Some(mode) = parse_view_mode_line(next_line)
        {
            lines.next();
            view.mode = mode;
            if matches!(mode, ViewMode::Fit(_, _) | ViewMode::Integer(_, _)) {
                let lb_line = lines.next().unwrap_or_default();
                view.letterbox = lb_line
                    .strip_prefix("  View.letterbox = ")
                    .and_then(color)
                    .filter(|(_, rest)| rest.is_empty())
                    .map(|(bytes, _)| bytes)
                    .ok_or_else(|| format!("not a letterbox color: {lb_line}"))?;
            }
        }
        if let Some(next_line) = lines.peek().copied()
            && let Some(after) = next_line.strip_prefix("  View.filter = ")
        {
            lines.next();
            view.filter =
                parse_filter(after).ok_or_else(|| format!("not a view filter: {next_line}"))?;
        }
        let mut active_state = ViewState {
            layer: 0,
            camera: None,
            filter: view.filter,
            light: false,
        };
        let mut page = Vec::new();
        while let Some(line) = lines.next_if(|line| page_size(line).is_none()) {
            if line.starts_with("  View.state(") {
                active_state = parse_view_state(line, view.filter)?;
            } else {
                let mut draw = parse_draw(line)?;
                draw.state = active_state;
                page.push(draw);
            }
        }
        match &mut frame {
            None => {
                frame = Some(Frame {
                    width: size.0,
                    height: size.1,
                    background,
                    view,
                    draws: page,
                })
            }
            Some(frame)
                if (frame.width, frame.height, frame.background, frame.view)
                    == (size.0, size.1, background, view) =>
            {
                frame.draws.extend(page)
            }
            Some(_) => return Err(format!("a page of another frame: {head}")),
        }
    }
    frame.ok_or_else(|| "an empty answer".to_string())
}

/// An image argument of `Draw.image`: `Image()` gives `Some(None)`, and a
/// declared image or sheet frame in canonical flips-first, then optional
/// quarter turn order (`.flip_x`, `.flip_y` when not turned, `.turn_cw` or
/// `.turn_ccw`) gives `Some(Some(ImageRef))`.
fn parse_image_ref(text: &str) -> Option<Option<ImageRef>> {
    if text == "Image()" {
        return Some(None);
    }
    let (rest, turn) = if let Some(rest) = text.strip_suffix(".turn_cw") {
        (rest, Some(Turn::Cw))
    } else if let Some(rest) = text.strip_suffix(".turn_ccw") {
        (rest, Some(Turn::Ccw))
    } else {
        (text, None)
    };
    let (rest, flip_y) = match rest.strip_suffix(".flip_y") {
        Some(_) if turn.is_some() => return None,
        Some(rest) => (rest, true),
        None => (rest, false),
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
        turn,
    }))
}

/// Reads one line of a `draws` answer that gives a draw.
fn parse_draw(line: &str) -> Result<Draw, String> {
    let draw = (|| {
        let rest = line.strip_prefix("  Draw.")?;
        let (name, rest) = rest.split_once('(')?;
        let (mut shape, count) = Shape::named(name)?;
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
            *number = parse_f32_token(digits)?;
            rest = after;
        }
        let (color, gradient, rest) = match rest.strip_prefix("Gradient.") {
            Some(after) => {
                let (name, after) = after.split_once('(')?;
                let way = Way::named(name)?;
                if matches!(shape, Shape::Text | Shape::Image) {
                    return None;
                }
                let (from, after) = color(after)?;
                let (to, after) = color(after.strip_prefix(", ")?)?;
                (from, Some(Gradient { way, to }), after.strip_prefix(')')?)
            }
            None => {
                let (color, rest) = color(rest)?;
                (color, None, rest)
            }
        };
        let mut rest = rest.strip_suffix(')')?;
        let mut angle = None;
        if let Some(after) = rest.strip_prefix(", angle: ") {
            if !matches!(shape, Shape::Rect | Shape::Image | Shape::Ellipse) {
                return None;
            }
            let (digits, after_angle) = match after.split_once(", ") {
                Some((d, _)) => (d, &after[d.len()..]),
                None => (after, ""),
            };
            angle = Some(parse_f32_token(digits)?);
            rest = after_angle;
        } else if let Some(after) = rest.strip_prefix(", end_width: ") {
            if shape != Shape::Line {
                return None;
            }
            let (digits, after_width) = match after.split_once(", ") {
                Some((d, _)) => (d, &after[d.len()..]),
                None => (after, ""),
            };
            n[5] = parse_f32_token(digits)?;
            shape = Shape::TaperedLine;
            rest = after_width;
        }
        let mut z = None;
        if let Some(after) = rest.strip_prefix(", z: ") {
            z = Some(parse_f32_token(after)?);
            rest = "";
        }
        rest.is_empty().then_some(Draw {
            shape,
            n,
            color,
            gradient,
            text,
            image,
            angle,
            z,
            state: ViewState::default(),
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

/// Exact unsigned 32-by-32 to 64-bit product `(hi, lo)` in pure `u32`
/// arithmetic, matching `docs/trig.md`.
fn mul32x32(a: u32, b: u32) -> (u32, u32) {
    let a0 = a & 0xffff;
    let a1 = a >> 16;
    let b0 = b & 0xffff;
    let b1 = b >> 16;
    let p00 = a0.wrapping_mul(b0);
    let p01 = a0.wrapping_mul(b1);
    let p10 = a1.wrapping_mul(b0);
    let p11 = a1.wrapping_mul(b1);
    let mid = (p00 >> 16)
        .wrapping_add(p01 & 0xffff)
        .wrapping_add(p10 & 0xffff);
    let lo = (p00 & 0xffff) | (mid << 16);
    let hi = p11
        .wrapping_add(p01 >> 16)
        .wrapping_add(p10 >> 16)
        .wrapping_add(mid >> 16);
    (hi, lo)
}

/// Rounded high 32 bits of `a * b`.
fn mulhi_u32(a: u32, b: u32) -> u32 {
    let (hi, lo) = mul32x32(a, b);
    hi.wrapping_add(lo >> 31)
}

/// Rounds a normalized significand `sig` in `[2^31, 2^32 - 1]` with sign
/// `sign`, binary exponent `exp`, and sticky bits `sticky` to binary32,
/// flushing subnormals after rounding.
fn pack_f32_u32(sign: u32, mut exp: i32, sig: u32, sticky: u32) -> u32 {
    let mut mant = sig >> 8;
    let rem = sig & 0xff;
    if rem > 0x80 || (rem == 0x80 && (sticky != 0 || (mant & 1) != 0)) {
        mant = mant.wrapping_add(1);
        if mant == 0x0100_0000 {
            mant = 0x0080_0000;
            exp += 1;
        }
    }
    let bexp = exp + 127;
    if bexp >= 255 {
        return sign | 0x7f80_0000;
    }
    if bexp <= 0 {
        return sign;
    }
    sign | ((bexp as u32) << 23) | (mant & 0x007f_ffff)
}

struct U32Red {
    q: u32,
    t_neg: u32,
    t_hi: u32,
    t_sig: u32,
    t_exp: i32,
}

/// Payne-Hanek range reduction of normal `ax` (`0x39800000 <= ax < 0x7f800000`)
/// modulo `pi / 2`, matching `docs/trig.md`.
fn reduce_pio2_u32(ax: u32) -> U32Red {
    const W0: u32 = 0xa2f9_836e;
    const W1: u32 = 0x4e44_1529;
    const W2: u32 = 0xfc27_57d1;
    const W3: u32 = 0xf534_ddc0;
    const W4: u32 = 0xdb62_9599;
    const W5: u32 = 0x3c43_9041;
    const W6: u32 = 0xfe51_63ab;

    let e = (ax >> 23) as i32 - 127;
    let m = (ax & 0x007f_ffff) | 0x0080_0000;

    let b = if e > 25 { (e - 25) as u32 } else { 0 };
    let wi = b >> 5;
    let bi = b & 31;

    let (w0, w1, w2, w3) = match wi {
        0 => (W0, W1, W2, W3),
        1 => (W1, W2, W3, W4),
        2 => (W2, W3, W4, W5),
        _ => (W3, W4, W5, W6),
    };

    let (c0, c1, c2) = if bi == 0 {
        (w0, w1, w2)
    } else {
        let rbi = 32 - bi;
        (
            (w0 << bi) | (w1 >> rbi),
            (w1 << bi) | (w2 >> rbi),
            (w2 << bi) | (w3 >> rbi),
        )
    };

    let (pr2_hi, pr2_lo) = mul32x32(m, c2);
    let (pr1_hi, pr1_lo) = mul32x32(m, c1);
    let (pr0_hi, pr0_lo) = mul32x32(m, c0);

    let p0 = pr2_lo;
    let p1 = pr1_lo.wrapping_add(pr2_hi);
    let cy1 = u32::from(p1 < pr1_lo);
    let t_sum = pr0_lo.wrapping_add(pr1_hi);
    let cy2a = u32::from(t_sum < pr0_lo);
    let p2 = t_sum.wrapping_add(cy1);
    let cy2b = u32::from(p2 < t_sum);
    let p3 = pr0_hi.wrapping_add(cy2a).wrapping_add(cy2b);

    let v2 = (p3 << 2) | (p2 >> 30);
    let v1 = (p2 << 2) | (p1 >> 30);
    let v0 = (p1 << 2) | (p0 >> 30);

    let (mut q, f_hi, f_lo) = if e >= 25 {
        (v2 & 3, v1, v0)
    } else {
        let s = (25 - e) as u32;
        if s < 32 {
            let rs = 32 - s;
            (
                (v2 >> s) & 3,
                (v2 << rs) | (v1 >> s),
                (v1 << rs) | (v0 >> s),
            )
        } else {
            let s2 = s - 32;
            if s2 == 0 {
                (0, v2, v1)
            } else {
                let rs2 = 32 - s2;
                (0, v2 >> s2, (v2 << rs2) | (v1 >> s2))
            }
        }
    };

    let (mut t_neg, mut hi, mut lo) = (0u32, f_hi, f_lo);
    if f_hi >= 0x8000_0000 {
        q = q.wrapping_add(1) & 3;
        t_neg = 1;
        lo = 0u32.wrapping_sub(f_lo);
        hi = 0u32.wrapping_sub(f_hi).wrapping_sub(u32::from(f_lo != 0));
    }

    let t_hi = hi.wrapping_add(lo >> 31);
    let (t_sig, t_exp) = if hi != 0 {
        let lz = hi.leading_zeros();
        let sig = if lz == 0 {
            hi
        } else {
            (hi << lz) | (lo >> (32 - lz))
        };
        (sig, -(lz as i32) - 1)
    } else if lo != 0 {
        let lz = lo.leading_zeros();
        (lo << lz, -(lz as i32) - 33)
    } else {
        (0, -127)
    };

    U32Red {
        q,
        t_neg,
        t_hi,
        t_sig,
        t_exp,
    }
}

fn eval_s_minimax(u: u32) -> u32 {
    let mut p = 0x0005_2f21u32;
    p = 0x0099_654fu32.wrapping_sub(mulhi_u32(p, u));
    p = 0x0a33_5dd6u32.wrapping_sub(mulhi_u32(p, u));
    p = 0x52ae_f396u32.wrapping_sub(mulhi_u32(p, u));
    p = 0xc90f_daa2u32.wrapping_sub(mulhi_u32(p, u));
    p
}

fn eval_c_minimax(u: u32) -> u32 {
    let mut p = 0x0000_d077u32;
    p = 0x001e_1e7du32.wrapping_sub(mulhi_u32(p, u));
    p = 0x02ab_a774u32.wrapping_sub(mulhi_u32(p, u));
    p = 0x2078_3e0fu32.wrapping_sub(mulhi_u32(p, u));
    p = 0x9de9_e64eu32.wrapping_sub(mulhi_u32(p, u));
    p = 0x8000_0000u32.wrapping_sub(mulhi_u32(p, u));
    p
}

fn pack_ts(sign: u32, t_sig: u32, t_exp: i32, s_q31: u32) -> u32 {
    if t_sig == 0 {
        return sign;
    }
    let (p_hi, p_lo) = mul32x32(t_sig, s_q31);
    if p_hi >= 0x8000_0000 {
        pack_f32_u32(sign, t_exp + 1, p_hi, p_lo)
    } else {
        pack_f32_u32(sign, t_exp, (p_hi << 1) | (p_lo >> 31), p_lo << 1)
    }
}

fn pack_c(sign: u32, c_q31: u32) -> u32 {
    if c_q31 >= 0x8000_0000 {
        return sign | 0x3f80_0000;
    }
    pack_f32_u32(sign, -1, c_q31 << 1, 0)
}

/// Exact pure-`u32` `(sin, cos)` of a binary32 bit pattern, matching
/// `docs/trig.md` bit-for-bit.
fn u32_sincosf(xb: u32) -> (f32, f32) {
    let sign = xb & 0x8000_0000;
    let ax = xb & 0x7fff_ffff;
    if ax >= 0x7f80_0000 {
        return (f32::from_bits(0x7fc0_0000), f32::from_bits(0x7fc0_0000));
    }
    if ax < 0x3980_0000 {
        let s = if ax < 0x0080_0000 { sign } else { xb };
        return (f32::from_bits(s), f32::from_bits(0x3f80_0000));
    }
    let r = reduce_pio2_u32(ax);
    let u = mulhi_u32(r.t_hi, r.t_hi);
    let s_val = eval_s_minimax(u);
    let c_val = eval_c_minimax(u);
    let qc = r.q.wrapping_add(1) & 3;
    let (s, c) = if (r.q & 1) == 0 {
        (
            pack_ts(
                sign ^ (((r.q >> 1) ^ r.t_neg) << 31),
                r.t_sig,
                r.t_exp,
                s_val,
            ),
            pack_c((qc >> 1) << 31, c_val),
        )
    } else {
        (
            pack_c(sign ^ ((r.q >> 1) << 31), c_val),
            pack_ts(((qc >> 1) ^ r.t_neg) << 31, r.t_sig, r.t_exp, s_val),
        )
    };
    (f32::from_bits(s), f32::from_bits(c))
}

#[derive(Clone, Copy)]
enum Rotation {
    Upright,
    Invalid,
    Turned(f32, f32),
}

fn rotation(angle: Option<f32>) -> Rotation {
    let Some(a) = angle else {
        return Rotation::Upright;
    };
    let bits = a.to_bits();
    let exp = bits & 0x7f80_0000;
    if exp == 0x7f80_0000 {
        Rotation::Invalid
    } else if exp == 0 {
        Rotation::Upright
    } else {
        let (s, c) = u32_sincosf(bits);
        Rotation::Turned(s, c)
    }
}

/// Inverse-rotates pixel center `(px, py)` around `(cx, cy)` by `(s, c)` in
/// unfused 32-bit steps.
fn inverse_rotate(px: f32, py: f32, cx: f32, cy: f32, s: f32, c: f32) -> (f32, f32) {
    let dx = px - cx;
    let dy = py - cy;
    let rx = (dx * c) + (dy * s);
    let ry = (dy * c) - (dx * s);
    (cx + rx, cy + ry)
}

/// Conservative axis-aligned bounding box of a rotated box `(x, y, bw, bh)`,
/// falling back to `(-Infinity, +Infinity)` on `NaN` from infinite boxes.
fn rotated_bounds(x: f32, y: f32, bw: f32, bh: f32, s: f32, c: f32) -> ((f32, f32), (f32, f32)) {
    let rx = bw * 0.5;
    let ry = bh * 0.5;
    let cx = x + rx;
    let cy = y + ry;
    let ex = c.abs() * rx + s.abs() * ry;
    let ey = s.abs() * rx + c.abs() * ry;
    let span = |center: f32, extent: f32| {
        let lo = center - extent;
        let hi = center + extent;
        if lo.is_nan() || hi.is_nan() {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            (lo, hi)
        }
    };
    (span(cx, ex), span(cy, ey))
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
            if !(width > 0.0 && height > 0.0) {
                return false;
            }
            let (qx, qy) = match rotation(draw.angle) {
                Rotation::Invalid => return false,
                Rotation::Upright => (px, py),
                Rotation::Turned(s, c) => {
                    let cx = x + width * 0.5;
                    let cy = y + height * 0.5;
                    inverse_rotate(px, py, cx, cy, s, c)
                }
            };
            x <= qx && qx < x + width && y <= qy && qy < y + height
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
        Shape::Ellipse => {
            let [x, y, rx, ry, ..] = n;
            if !(rx > 0.0 && ry > 0.0) {
                return false;
            }
            let (dx, dy) = (px - x, py - y);
            let (ex, ey) = match rotation(draw.angle) {
                Rotation::Invalid => return false,
                Rotation::Upright => (dx, dy),
                Rotation::Turned(s, c) => ((dx * c) + (dy * s), (dy * c) - (dx * s)),
            };
            let a = ex * ry;
            let b = ey * rx;
            let k = rx * ry;
            (a * a) + (b * b) < k * k
        }
        Shape::TaperedLine => {
            let [x1, y1, x2, y2, width, end_width] = n;
            if !tapered_line_valid(width, end_width) {
                return false;
            }
            let r1 = width * 0.5;
            let r2 = end_width * 0.5;
            let (dx, dy) = (x2 - x1, y2 - y1);
            let (qx, qy) = (px - x1, py - y1);
            let (ex, ey) = (px - x2, py - y2);
            let w = r2 - r1;
            let a = ((dx * dx) + (dy * dy)) - (w * w);
            let b = ((qx * dx) + (qy * dy)) + (r1 * w);
            let q2 = (qx * qx) + (qy * qy);
            let c = q2 - (r1 * r1);
            q2 < r1 * r1
                || (ex * ex) + (ey * ey) < r2 * r2
                || (a > 0.0 && b > 0.0 && b < a && a * c < b * b)
        }
        Shape::Image => false,
    }
}

/// Whether a tapered line of these widths draws anything: neither below
/// zero, nor both zero (a NaN is neither).
fn tapered_line_valid(width: f32, end_width: f32) -> bool {
    width >= 0.0 && end_width >= 0.0 && (width > 0.0 || end_width > 0.0)
}

/// `x` under the strict rules: zero with its sign when its magnitude is
/// below 2 ** -126.
fn ftz(x: f32) -> f32 {
    if x != 0.0 && x.abs() < f32::MIN_POSITIVE {
        0.0f32.copysign(x)
    } else {
        x
    }
}

/// `+`, `-`, `*`, `/` and `sqrt` under the strict rules: each rounded on
/// its own, with subnormal operands and results as zero.
fn s_add(a: f32, b: f32) -> f32 {
    ftz(ftz(a) + ftz(b))
}

fn s_sub(a: f32, b: f32) -> f32 {
    ftz(ftz(a) - ftz(b))
}

fn s_mul(a: f32, b: f32) -> f32 {
    ftz(ftz(a) * ftz(b))
}

fn s_div(a: f32, b: f32) -> f32 {
    ftz(ftz(a) / ftz(b))
}

fn s_sqrt(a: f32) -> f32 {
    ftz(ftz(a).sqrt())
}

/// `a < b` under the strict rules.
fn s_lt(a: f32, b: f32) -> bool {
    ftz(a) < ftz(b)
}

/// `v` limited to 0..1, and 0 for a NaN, on its bits.
pub fn lim(v: f32) -> f32 {
    let bits = v.to_bits();
    if bits > 0x7f80_0000 {
        0.0
    } else if bits >= 0x3f80_0000 {
        1.0
    } else {
        v
    }
}

/// `t` of a box with half sizes `hx`, `hy` at offsets `lx`, `ly` from its
/// center.
fn box_t(way: Way, lx: f32, ly: f32, hx: f32, hy: f32) -> f32 {
    let u = s_mul(lx, s_div(1.0, hx));
    let v = s_mul(ly, s_div(1.0, hy));
    match way {
        Way::Down => s_mul(s_add(v, 1.0), 0.5),
        Way::Right => s_mul(s_add(u, 1.0), 0.5),
        Way::Out => s_sqrt(s_add(s_mul(u, u), s_mul(v, v))),
    }
}

/// `t` of a line from `(x1, y1)` to `(x2, y2)` of half widths `h1` and
/// `h2` at `(px, py)`.
#[allow(clippy::too_many_arguments)]
fn line_t(way: Way, px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32, h1: f32, h2: f32) -> f32 {
    let dx = s_sub(x2, x1);
    let dy = s_sub(y2, y1);
    let qx = s_sub(px, x1);
    let qy = s_sub(py, y1);
    let l = s_add(s_mul(dx, dx), s_mul(dy, dy));
    if l == 0.0 {
        let h = if s_lt(h1, h2) { h2 } else { h1 };
        return box_t(way, qx, qy, h, h);
    }
    let a = lim(s_mul(s_add(s_mul(qx, dx), s_mul(qy, dy)), s_div(1.0, l)));
    let r = s_add(h1, s_mul(a, s_sub(h2, h1)));
    match way {
        Way::Right => a,
        Way::Down => {
            let e = s_mul(s_sub(s_mul(qy, dx), s_mul(qx, dy)), s_div(1.0, s_sqrt(l)));
            s_mul(s_add(s_div(e, r), 1.0), 0.5)
        }
        Way::Out => {
            let fx = s_sub(qx, s_mul(a, dx));
            let fy = s_sub(qy, s_mul(a, dy));
            s_div(s_sqrt(s_add(s_mul(fx, fx), s_mul(fy, fy))), r)
        }
    }
}

/// The parameter `t` of the gradient `way` of `draw` at the pixel center
/// `(px, py)` in the draw's own coordinates, by "The box and the
/// directions of each shape".
pub fn gradient_t(draw: &Draw, way: Way, px: f32, py: f32) -> f32 {
    let n = draw.n;
    let min = |a: f32, b: f32| if s_lt(b, a) { b } else { a };
    let max = |a: f32, b: f32| if s_lt(a, b) { b } else { a };
    match draw.shape {
        Shape::Rect => {
            let hx = s_mul(n[2], 0.5);
            let hy = s_mul(n[3], 0.5);
            let dx = s_sub(px, s_add(n[0], hx));
            let dy = s_sub(py, s_add(n[1], hy));
            match rotation(draw.angle) {
                Rotation::Turned(s, c) => {
                    let lx = s_add(s_mul(dx, c), s_mul(dy, s));
                    let ly = s_sub(s_mul(dy, c), s_mul(dx, s));
                    box_t(way, lx, ly, hx, hy)
                }
                _ => box_t(way, dx, dy, hx, hy),
            }
        }
        Shape::Circle => box_t(way, s_sub(px, n[0]), s_sub(py, n[1]), n[2], n[2]),
        Shape::Ellipse => {
            let dx = s_sub(px, n[0]);
            let dy = s_sub(py, n[1]);
            match rotation(draw.angle) {
                Rotation::Turned(s, c) => {
                    let ex = s_add(s_mul(dx, c), s_mul(dy, s));
                    let ey = s_sub(s_mul(dy, c), s_mul(dx, s));
                    box_t(way, ex, ey, n[2], n[3])
                }
                _ => box_t(way, dx, dy, n[2], n[3]),
            }
        }
        Shape::Triangle => {
            let xmin = min(min(n[0], n[2]), n[4]);
            let xmax = max(max(n[0], n[2]), n[4]);
            let ymin = min(min(n[1], n[3]), n[5]);
            let ymax = max(max(n[1], n[3]), n[5]);
            let hx = s_mul(s_sub(xmax, xmin), 0.5);
            let hy = s_mul(s_sub(ymax, ymin), 0.5);
            box_t(
                way,
                s_sub(px, s_add(xmin, hx)),
                s_sub(py, s_add(ymin, hy)),
                hx,
                hy,
            )
        }
        Shape::Line => {
            let h = s_mul(n[4], 0.5);
            line_t(way, px, py, n[0], n[1], n[2], n[3], h, h)
        }
        Shape::TaperedLine => line_t(
            way,
            px,
            py,
            n[0],
            n[1],
            n[2],
            n[3],
            s_mul(n[4], 0.5),
            s_mul(n[5], 0.5),
        ),
        Shape::Text | Shape::Image => 0.0,
    }
}

/// The Bayer index `M` of the pixel at column `i` and row `j` of the
/// frame, by "Storing a color to 8 bits".
pub fn bayer(i: u32, j: u32) -> u32 {
    let x = i & 7;
    let y = j & 7;
    let u = x ^ y;
    ((u & 1) << 5)
        | ((y & 1) << 4)
        | ((u & 2) << 2)
        | ((y & 2) << 1)
        | ((u & 4) >> 1)
        | ((y & 4) >> 2)
}

/// The bytes a gradient from `c0` to `c1` paints at `t` at the pixel at
/// column `i` and row `j`, by "The exact paint".
pub fn gradient_bytes(t: f32, c0: [u8; 4], c1: [u8; 4], i: u32, j: u32) -> [u8; 4] {
    let tq = (lim(t) * 65536.0) as u32;
    let w0 = 65536 - tq;
    let (a0, a1) = (u32::from(c0[3]), u32::from(c1[3]));
    let a = a0 * w0 + a1 * tq;
    if a == 0 {
        return [0; 4];
    }
    let threshold = bayer(i, j) * 1024 + 512;
    let store = |v: u32| ((v + threshold) >> 16) as u8;
    let mut out = [0u8; 4];
    for k in 0..3 {
        let p = (u32::from(c0[k]) * a0) * w0 + (u32::from(c1[k]) * a1) * tq;
        let (q0, s0) = (p / a, p % a);
        let (q1, s1) = ((s0 * 256) / a, (s0 * 256) % a);
        let q2 = (s1 * 256) / a;
        out[k] = store(q0 * 65536 + q1 * 256 + q2);
    }
    out[3] = store(a);
    out
}

/// The bytes `draw` paints at the pixel at column `i` and row `j`, whose
/// center is `(px, py)` in the draw's own coordinates by the steps of the
/// `Filter::Crisp` test: its color, or its gradient's bytes there.
pub fn paint(draw: &Draw, px: f32, py: f32, i: u32, j: u32) -> [u8; 4] {
    match draw.gradient {
        None => draw.color,
        Some(gradient) => {
            let t = gradient_t(draw, gradient.way, px, py);
            gradient_bytes(t, draw.color, gradient.to, i, j)
        }
    }
}

/// The decode table of `docs/srgb.md`, `D[k]`: the lines that give `k`,
/// the bits of `D[k]` and its decimal, in order. Says what is wrong with a
/// file that does not hold the 256 entries.
pub fn read_srgb(file: &str) -> Result<[f32; 256], String> {
    let mut table = Vec::with_capacity(256);
    for line in file.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [k, hex, decimal] = words[..] else {
            continue;
        };
        let (Ok(k), Some(hex)) = (k.parse::<usize>(), hex.strip_prefix("0x")) else {
            continue;
        };
        if k != table.len() {
            return Err(format!("entry {k} where {} belongs", table.len()));
        }
        let bits = u32::from_str_radix(hex, 16).map_err(|e| format!("entry {k}: {e}"))?;
        if decimal.parse::<f32>().map(f32::to_bits) != Ok(bits) {
            return Err(format!("entry {k}: {hex} and {decimal} differ"));
        }
        table.push(f32::from_bits(bits));
    }
    table
        .try_into()
        .map_err(|table: Vec<f32>| format!("{} entries, not 256", table.len()))
}

/// The decode table of light.
pub fn srgb() -> &'static [f32; 256] {
    static SRGB: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    SRGB.get_or_init(|| read_srgb(include_str!("../../docs/srgb.md")).expect("docs/srgb.md reads"))
}

/// The light a draw of paint bytes `color` and coverage `cov` adds to a
/// pixel, on each of red, green and blue, by "The light step":
/// `D[r] * ((a * cov) * (1 / 255))`, each product rounded on its own.
pub fn light_of(color: [u8; 4], cov: f32) -> [f32; 3] {
    let d = srgb();
    let w = (f32::from(color[3]) * cov) * (1.0f32 / 255.0);
    [
        d[usize::from(color[0])] * w,
        d[usize::from(color[1])] * w,
        d[usize::from(color[2])] * w,
    ]
}

/// The byte `d` under the light `l` at a pixel of Bayer index `m`, by the
/// encode rule of `docs/srgb.md`.
pub fn enc(d: u8, l: f32, m: u32) -> u8 {
    let table = srgb();
    let v = table[usize::from(d)] + l;
    let mut lo = 0usize;
    for step in [128, 64, 32, 16, 8, 4, 2, 1] {
        if table[lo + step] <= v {
            lo += step;
        }
    }
    if lo == 255 {
        return 255;
    }
    let t = (table[lo + 1] - table[lo]) * ((127 - 2 * m) as f32 / 128.0);
    if v - table[lo] >= t {
        lo as u8 + 1
    } else {
        lo as u8
    }
}

/// `min`, `max`, `abs` and the limit to 0..1 of a light draw's coverage,
/// on comparisons and bits.
fn s_min(x: f32, y: f32) -> f32 {
    if s_lt(y, x) { y } else { x }
}

fn s_max(x: f32, y: f32) -> f32 {
    if s_lt(x, y) { y } else { x }
}

fn s_abs(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7fff_ffff)
}

fn s_unit(x: f32) -> f32 {
    s_min(s_max(x, 0.0), 1.0)
}

fn s_len(x: f32, y: f32) -> f32 {
    s_sqrt(s_add(s_mul(x, x), s_mul(y, y)))
}

/// The area of the triangle `q0 q1 q2` inside the square of a pixel, by
/// the steps of the smoothed triangle under the strict rules.
fn s_tri_box_cov(q0: (f32, f32), q1: (f32, f32), q2: (f32, f32)) -> f32 {
    let mut poly = vec![q0, q1, q2];
    // Each plane: the axis (0 for x, 1 for y), its bound, and whether the
    // inside is above it.
    for (axis, bound, above) in [
        (0, -0.5f32, true),
        (0, 0.5, false),
        (1, -0.5, true),
        (1, 0.5, false),
    ] {
        let inside = |p: (f32, f32)| {
            let c = if axis == 0 { p.0 } else { p.1 };
            if above { c >= bound } else { c <= bound }
        };
        let mut out = Vec::with_capacity(8);
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            if inside(a) != inside(b) {
                if axis == 0 {
                    let t = s_div(s_sub(bound, a.0), s_sub(b.0, a.0));
                    out.push((bound, s_add(a.1, s_mul(s_sub(b.1, a.1), t))));
                } else {
                    let t = s_div(s_sub(bound, a.1), s_sub(b.1, a.1));
                    out.push((s_add(a.0, s_mul(s_sub(b.0, a.0), t)), bound));
                }
            }
            if inside(b) {
                out.push(b);
            }
        }
        if out.len() < 3 {
            return 0.0;
        }
        poly = out;
    }
    let mut area2 = 0.0f32;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        area2 = s_add(area2, s_sub(s_mul(a.0, b.1), s_mul(b.0, a.1)));
    }
    let area = s_abs(s_mul(0.5, area2));
    if area.is_nan() { 0.0 } else { s_unit(area) }
}

/// The coverage of a light draw at the pixel center `p` (in pixels), whose
/// point in the draw's coordinates is `c`, under `Filter::Pixel` and
/// `Filter::Smooth`: the formulas of the smoothed shapes with every step
/// one 32-bit operation under the strict rules, as the light pipelines
/// compute them.
fn light_smooth_cov(draw: &Draw, u: &Uniform2D, p: (f32, f32), c: (f32, f32)) -> f32 {
    let n = draw.n;
    let fwd = |x: f32, y: f32| u.s_fwd_pt(x, y);
    let s_px = s_mul(0.5, s_add(u.fwd_px.0, u.fwd_px.1));
    let turned = |angle: Option<f32>| match rotation(angle) {
        Rotation::Turned(s, cos) => Some((cos, s)),
        _ => None,
    };
    let v_cs = match draw.shape {
        Shape::Rect | Shape::Ellipse => turned(draw.angle),
        _ => None,
    };
    let (vcx, vcy) = v_cs.unwrap_or((1.0, 0.0));
    let net_cs = (
        s_add(s_mul(vcx, u.cs.0), s_mul(vcy, u.cs.1)),
        s_sub(s_mul(vcy, u.cs.0), s_mul(vcx, u.cs.1)),
    );
    let sx = s_len(s_mul(net_cs.0, u.fwd_px.0), s_mul(net_cs.1, u.fwd_px.1));
    let sy = s_len(s_mul(-net_cs.1, u.fwd_px.0), s_mul(net_cs.0, u.fwd_px.1));
    let band = |r: f32, d: f32| s_unit(s_add(s_min(0.5, s_sub(r, d)), s_min(0.5, s_add(r, d))));
    match draw.shape {
        Shape::Rect => {
            if v_cs.is_none() && !u.rotated {
                let x1 = s_add(n[0], n[2]);
                let y1 = s_add(n[1], n[3]);
                if x1.is_nan() || y1.is_nan() {
                    return 0.0;
                }
                let lo = fwd(n[0], n[1]);
                let hi = fwd(x1, y1);
                let cx = s_unit(s_add(
                    s_min(0.5, s_sub(hi.0, p.0)),
                    s_min(0.5, s_sub(p.0, lo.0)),
                ));
                let cy = s_unit(s_add(
                    s_min(0.5, s_sub(hi.1, p.1)),
                    s_min(0.5, s_sub(p.1, lo.1)),
                ));
                s_mul(cx, cy)
            } else {
                let off = (
                    s_sub(c.0, s_add(n[0], s_mul(n[2], 0.5))),
                    s_sub(c.1, s_add(n[1], s_mul(n[3], 0.5))),
                );
                let (dx, dy) = match v_cs {
                    Some((cos, s)) => (
                        s_add(s_mul(off.0, cos), s_mul(off.1, s)),
                        s_sub(s_mul(off.1, cos), s_mul(off.0, s)),
                    ),
                    None => off,
                };
                let (lx, ly) = (s_mul(dx, sx), s_mul(dy, sy));
                let hx = s_mul(s_mul(n[2], 0.5), sx);
                let hy = s_mul(s_mul(n[3], 0.5), sy);
                s_mul(band(hx, lx), band(hy, ly))
            }
        }
        Shape::Circle => {
            let center = fwd(n[0], n[1]);
            let r_px = s_mul(n[2], s_px);
            let dist = s_len(s_sub(p.0, center.0), s_sub(p.1, center.1));
            s_mul(band(r_px, dist), s_min(1.0, s_mul(2.0, r_px)))
        }
        Shape::Line => {
            let a = fwd(n[0], n[1]);
            let b = fwd(n[2], n[3]);
            let r_px = s_mul(s_mul(n[4], 0.5), s_px);
            let ba = (s_sub(b.0, a.0), s_sub(b.1, a.1));
            let pa = (s_sub(p.0, a.0), s_sub(p.1, a.1));
            let l2 = s_add(s_mul(ba.0, ba.0), s_mul(ba.1, ba.1));
            let h = if l2 != 0.0 {
                s_unit(s_div(s_add(s_mul(pa.0, ba.0), s_mul(pa.1, ba.1)), l2))
            } else {
                0.0
            };
            let sd = s_len(s_sub(pa.0, s_mul(ba.0, h)), s_sub(pa.1, s_mul(ba.1, h)));
            band(r_px, sd)
        }
        Shape::Triangle => {
            let v0 = fwd(n[0], n[1]);
            let v1 = fwd(n[2], n[3]);
            let v2 = fwd(n[4], n[5]);
            let q0 = (s_sub(v0.0, p.0), s_sub(v0.1, p.1));
            let q1 = (s_sub(v1.0, p.0), s_sub(v1.1, p.1));
            let q2 = (s_sub(v2.0, p.0), s_sub(v2.1, p.1));
            let w = s_sub(
                s_mul(s_sub(q1.0, q0.0), s_sub(q2.1, q0.1)),
                s_mul(s_sub(q1.1, q0.1), s_sub(q2.0, q0.0)),
            );
            if s_abs(w) != 0.0 {
                s_tri_box_cov(q0, q1, q2)
            } else {
                0.0
            }
        }
        Shape::Ellipse => {
            let off = (s_sub(c.0, n[0]), s_sub(c.1, n[1]));
            let (dx, dy) = match v_cs {
                Some((cos, s)) => (
                    s_add(s_mul(off.0, cos), s_mul(off.1, s)),
                    s_sub(s_mul(off.1, cos), s_mul(off.0, s)),
                ),
                None => off,
            };
            let (lx, ly) = (s_mul(dx, sx), s_mul(dy, sy));
            let (ax, ay) = (s_mul(n[2], sx), s_mul(n[3], sy));
            let (eu, ev) = (s_div(lx, ax), s_div(ly, ay));
            let f = s_sub(s_add(s_mul(eu, eu), s_mul(ev, ev)), 1.0);
            let (gu, gv) = (s_div(eu, ax), s_div(ev, ay));
            let grad = s_mul(2.0, s_sqrt(s_add(s_mul(gu, gu), s_mul(gv, gv))));
            let g = s_max(
                s_div(f, s_max(grad, f32::MIN_POSITIVE)),
                s_max(s_sub(s_abs(lx), ax), s_sub(s_abs(ly), ay)),
            );
            s_mul(s_unit(s_sub(0.5, g)), s_min(1.0, s_mul(2.0, s_min(ax, ay))))
        }
        Shape::TaperedLine => {
            let a = fwd(n[0], n[1]);
            let b = fwd(n[2], n[3]);
            let r1 = s_mul(s_mul(n[4], 0.5), s_px);
            let r2 = s_mul(s_mul(n[5], 0.5), s_px);
            let span = (s_sub(b.0, a.0), s_sub(b.1, a.1));
            let h = s_len(span.0, span.1);
            let pa = (s_sub(p.0, a.0), s_sub(p.1, a.1));
            let (g, r) = if h <= s_abs(s_sub(r1, r2)) {
                (
                    s_min(
                        s_sub(s_len(pa.0, pa.1), r1),
                        s_sub(s_len(s_sub(p.0, b.0), s_sub(p.1, b.1)), r2),
                    ),
                    s_max(r1, r2),
                )
            } else {
                let tu = (s_div(span.0, h), s_div(span.1, h));
                let lx = s_abs(s_add(s_mul(pa.0, -tu.1), s_mul(pa.1, tu.0)));
                let ly = s_add(s_mul(pa.0, tu.0), s_mul(pa.1, tu.1));
                let m = s_div(s_sub(r1, r2), h);
                let k = s_sqrt(s_sub(1.0, s_mul(m, m)));
                let e = s_sub(s_mul(ly, k), s_mul(lx, m));
                let g = if e < 0.0 {
                    s_sub(s_len(lx, ly), r1)
                } else if e > s_mul(k, h) {
                    s_sub(s_len(lx, s_sub(ly, h)), r2)
                } else {
                    s_sub(s_add(s_mul(lx, k), s_mul(ly, m)), r1)
                };
                (g, s_add(r1, s_mul(s_unit(s_div(ly, h)), s_sub(r2, r1))))
            };
            s_unit(s_add(s_min(0.5, -g), s_min(0.5, s_add(g, s_mul(2.0, r)))))
        }
        Shape::Text | Shape::Image => 0.0,
    }
}

/// The light of a layer as it adds up: for each pixel, the sum of what its
/// light draws add on each of red, green and blue, in 64 bits, and the
/// number of light draws that cover it.
struct LayerLight {
    sums: Vec<[f64; 3]>,
    covering: Vec<u32>,
}

impl LayerLight {
    fn new(count: usize) -> LayerLight {
        LayerLight {
            sums: vec![[0.0; 3]; count],
            covering: vec![0; count],
        }
    }

    fn add(&mut self, at: usize, light: [f32; 3]) {
        for (sum, value) in self.sums[at].iter_mut().zip(light) {
            *sum += f64::from(value);
        }
        self.covering[at] += 1;
    }

    /// Lays the light onto `picture` at the end of its layer: each sum
    /// rounded to the nearest 32-bit float, the bytes of a pixel with light
    /// by the encode rule, and one unit of tolerance for each light draw
    /// that covers it.
    fn lay(self, picture: &mut Picture) {
        for (at, (sum, covering)) in self.sums.iter().zip(&self.covering).enumerate() {
            if *covering == 0 {
                continue;
            }
            picture.layers[at] += covering;
            let light = sum.map(|s| s as f32);
            if light.iter().all(|&l| l == 0.0) {
                continue;
            }
            let i = (at % picture.width as usize) as u32;
            let j = (at / picture.width as usize) as u32;
            let m = bayer(i, j);
            for (k, l) in light.into_iter().enumerate() {
                let byte = &mut picture.rgba[at * 4 + k];
                *byte = enc(*byte, l, m);
            }
        }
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
        Shape::Rect => match rotation(draw.angle) {
            Rotation::Upright => ((n[0], n[0] + n[2]), (n[1], n[1] + n[3])),
            Rotation::Invalid => ((f32::NAN, f32::NAN), (f32::NAN, f32::NAN)),
            Rotation::Turned(s, c) => {
                if n[0].is_nan()
                    || n[1].is_nan()
                    || n[2].is_nan()
                    || n[3].is_nan()
                    || !(n[2] > 0.0 && n[3] > 0.0)
                {
                    ((f32::NAN, f32::NAN), (f32::NAN, f32::NAN))
                } else {
                    rotated_bounds(n[0], n[1], n[2], n[3], s, c)
                }
            }
        },
        Shape::Circle => ((n[0] - n[2], n[0] + n[2]), (n[1] - n[2], n[1] + n[2])),
        Shape::Line => (span(&[n[0], n[2]], n[4]), span(&[n[1], n[3]], n[4])),
        Shape::TaperedLine => {
            let (r1, r2) = (n[4] * 0.5, n[5] * 0.5);
            (
                ((n[0] - r1).min(n[2] - r2), (n[0] + r1).max(n[2] + r2)),
                ((n[1] - r1).min(n[3] - r2), (n[1] + r1).max(n[3] + r2)),
            )
        }
        Shape::Ellipse => {
            let (s, c) = match rotation(draw.angle) {
                Rotation::Turned(s, c) => (s, c),
                _ => (0.0, 1.0),
            };
            let ex = c.abs() * n[2] + s.abs() * n[3];
            let ey = s.abs() * n[2] + c.abs() * n[3];
            ((n[0] - ex, n[0] + ex), (n[1] - ey, n[1] + ey))
        }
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
#[cfg(test)]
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

struct Viewport {
    vp_x: i64,
    vp_y: i64,
    vp_w: i64,
    vp_h: i64,
    view_w: f64,
    view_h: f64,
}

/// Computes the physical viewport rectangle and logical view dimensions,
/// matching `view_compute_rect` in `runtime/midnight_window_state.c`.
fn compute_viewport(mode: ViewMode, ww: u32, wh: u32, pw: u32, ph: u32) -> Viewport {
    let (ww, wh, pw, ph) = (i64::from(ww), i64::from(wh), i64::from(pw), i64::from(ph));
    match mode {
        ViewMode::Window => Viewport {
            vp_x: 0,
            vp_y: 0,
            vp_w: pw,
            vp_h: ph,
            view_w: ww as f64,
            view_h: wh as f64,
        },
        ViewMode::Integer(rw, rh) if pw >= i64::from(rw) && ph >= i64::from(rh) => {
            let (rw, rh) = (i64::from(rw), i64::from(rh));
            let k = (pw / rw).min(ph / rh);
            let vp_w = rw * k;
            let vp_h = rh * k;
            Viewport {
                vp_x: (pw - vp_w) / 2,
                vp_y: (ph - vp_h) / 2,
                vp_w,
                vp_h,
                view_w: rw as f64,
                view_h: rh as f64,
            }
        }
        ViewMode::Fit(rw, rh) | ViewMode::Integer(rw, rh) => {
            let (rw, rh) = (i64::from(rw), i64::from(rh));
            let (vp_w, vp_h) = if pw * rh <= ph * rw {
                let h = ((2 * rh * pw + rw) / (2 * rw)).clamp(1, ph);
                (pw, h)
            } else {
                let w = ((2 * rw * ph + rh) / (2 * rh)).clamp(1, pw);
                (w, ph)
            };
            Viewport {
                vp_x: (pw - vp_w) / 2,
                vp_y: (ph - vp_h) / 2,
                vp_w,
                vp_h,
                view_w: rw as f64,
                view_h: rh as f64,
            }
        }
        ViewMode::Expand(rw, rh) => {
            let (rw, rh) = (i64::from(rw), i64::from(rh));
            let (view_w, view_h) = if pw * rh <= ph * rw {
                let scale = pw as f64 / rw as f64;
                (rw as f64, ph as f64 / scale)
            } else {
                let scale = ph as f64 / rh as f64;
                (pw as f64 / scale, rh as f64)
            };
            Viewport {
                vp_x: 0,
                vp_y: 0,
                vp_w: pw,
                vp_h: ph,
                view_w,
                view_h,
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Uniform2D {
    inv_px: (f32, f32),
    fwd_px: (f32, f32),
    origin_px: (f32, f32),
    cam_pos: (f32, f32),
    cs: (f32, f32),
    raw_identity: bool,
    has_camera: bool,
    rotated: bool,
    degenerate_cam: bool,
    filter: FilterMode,
}

impl Uniform2D {
    fn new(frame: &Frame, pw: u32, ph: u32, vp: &Viewport, state: &ViewState) -> Self {
        let mut u = Self {
            inv_px: (0.0, 0.0),
            fwd_px: (0.0, 0.0),
            origin_px: (0.0, 0.0),
            cam_pos: (0.0, 0.0),
            cs: (1.0, 0.0),
            raw_identity: false,
            has_camera: state.camera.is_some(),
            rotated: false,
            degenerate_cam: false,
            filter: state.filter,
        };
        if !u.has_camera
            && vp.vp_x == 0
            && vp.vp_y == 0
            && vp.vp_w == i64::from(pw)
            && vp.vp_h == i64::from(ph)
            && vp.view_w == f64::from(frame.width)
            && vp.view_h == f64::from(frame.height)
        {
            u.raw_identity = true;
            u.inv_px = (
                frame.width as f32 / pw as f32,
                frame.height as f32 / ph as f32,
            );
            u.fwd_px = (
                pw as f32 / frame.width as f32,
                ph as f32 / frame.height as f32,
            );
            return u;
        }
        let Some(cam) = state.camera else {
            u.inv_px = (
                (vp.view_w / vp.vp_w as f64) as f32,
                (vp.view_h / vp.vp_h as f64) as f32,
            );
            u.fwd_px = (
                (vp.vp_w as f64 / vp.view_w) as f32,
                (vp.vp_h as f64 / vp.view_h) as f32,
            );
            u.origin_px = (vp.vp_x as f32, vp.vp_y as f32);
            return u;
        };
        let cx = cam.x as f32;
        let cy = cam.y as f32;
        let cz = cam.zoom as f32;
        let ca = cam.angle as f32;
        let mut ok = cam.x.is_finite()
            && cam.y.is_finite()
            && cam.zoom.is_finite()
            && cam.angle.is_finite()
            && cam.zoom > 0.0
            && cx.is_finite()
            && cy.is_finite()
            && cz.is_finite()
            && ca.is_finite()
            && cz > 0.0;
        let (mut inv_x, mut inv_y, mut fwd_x, mut fwd_y) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        if ok {
            inv_x = (vp.view_w / (vp.vp_w as f64 * cam.zoom)) as f32;
            inv_y = (vp.view_h / (vp.vp_h as f64 * cam.zoom)) as f32;
            fwd_x = ((vp.vp_w as f64 * cam.zoom) / vp.view_w) as f32;
            fwd_y = ((vp.vp_h as f64 * cam.zoom) / vp.view_h) as f32;
            ok = inv_x.is_finite()
                && inv_y.is_finite()
                && fwd_x.is_finite()
                && fwd_y.is_finite()
                && inv_x > 0.0
                && inv_y > 0.0
                && fwd_x > 0.0
                && fwd_y > 0.0;
        }
        if !ok {
            u.degenerate_cam = true;
            return u;
        }
        u.inv_px = (inv_x, inv_y);
        u.fwd_px = (fwd_x, fwd_y);
        u.origin_px = (
            (vp.vp_x as f64 + vp.vp_w as f64 * 0.5) as f32,
            (vp.vp_y as f64 + vp.vp_h as f64 * 0.5) as f32,
        );
        u.cam_pos = (cx, cy);
        let abits = ca.to_bits();
        if (abits & 0x7f80_0000) != 0 {
            let (s, c) = u32_sincosf(abits);
            u.cs = (c, s);
            u.rotated = true;
        }
        u
    }

    fn fwd_pt(&self, x: f32, y: f32) -> (f32, f32) {
        if !self.has_camera {
            return (
                self.origin_px.0 + x * self.fwd_px.0,
                self.origin_px.1 + y * self.fwd_px.1,
            );
        }
        let dx = x - self.cam_pos.0;
        let dy = y - self.cam_pos.1;
        let (rx, ry) = if self.rotated {
            (
                dx * self.cs.0 + dy * self.cs.1,
                -dx * self.cs.1 + dy * self.cs.0,
            )
        } else {
            (dx, dy)
        };
        (
            self.origin_px.0 + rx * self.fwd_px.0,
            self.origin_px.1 + ry * self.fwd_px.1,
        )
    }

    /// `fwd_pt` with every step under the strict rules, as a light draw's
    /// coverage computes it.
    fn s_fwd_pt(&self, x: f32, y: f32) -> (f32, f32) {
        let (mut rx, mut ry) = (x, y);
        if self.has_camera {
            rx = s_sub(x, self.cam_pos.0);
            ry = s_sub(y, self.cam_pos.1);
            if self.rotated {
                (rx, ry) = (
                    s_add(s_mul(rx, self.cs.0), s_mul(ry, self.cs.1)),
                    s_add(s_mul(-rx, self.cs.1), s_mul(ry, self.cs.0)),
                );
            }
        }
        (
            s_add(self.origin_px.0, s_mul(rx, self.fwd_px.0)),
            s_add(self.origin_px.1, s_mul(ry, self.fwd_px.1)),
        )
    }

    fn inv_pt_crisp(&self, px: f32, py: f32) -> (f32, f32) {
        if self.raw_identity {
            return (px * self.inv_px.0, py * self.inv_px.1);
        }
        if !self.has_camera {
            return (
                (px - self.origin_px.0) * self.inv_px.0,
                (py - self.origin_px.1) * self.inv_px.1,
            );
        }
        let uc = (px - self.origin_px.0) * self.inv_px.0;
        let vc = (py - self.origin_px.1) * self.inv_px.1;
        if self.rotated {
            (
                self.cam_pos.0 + (uc * self.cs.0 - vc * self.cs.1),
                self.cam_pos.1 + (uc * self.cs.1 + vc * self.cs.0),
            )
        } else {
            (self.cam_pos.0 + uc, self.cam_pos.1 + vc)
        }
    }

    fn inv_pt_smooth(&self, px: f32, py: f32) -> (f32, f32) {
        self.inv_pt_crisp(px, py)
    }
}

fn projected_pixel_span(
    bounds: ((f32, f32), (f32, f32)),
    u: &Uniform2D,
    sc_x: std::ops::Range<u32>,
    sc_y: std::ops::Range<u32>,
) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
    let ((x0, x1), (y0, y1)) = bounds;
    let clamp_range = |lo: f32, hi: f32, sc: std::ops::Range<u32>| -> std::ops::Range<u32> {
        let a = if lo.is_nan() {
            sc.start
        } else {
            ((lo.floor() as i64).saturating_sub(2)).clamp(i64::from(sc.start), i64::from(sc.end))
                as u32
        };
        let b = if hi.is_nan() {
            sc.end
        } else {
            ((hi.ceil() as i64).saturating_add(2)).clamp(i64::from(sc.start), i64::from(sc.end))
                as u32
        };
        a..b.max(a)
    };
    if !u.rotated {
        let p_lo = u.fwd_pt(x0, y0);
        let p_hi = u.fwd_pt(x1, y1);
        (
            clamp_range(p_lo.0, p_hi.0, sc_x),
            clamp_range(p_lo.1, p_hi.1, sc_y),
        )
    } else if !x0.is_finite() || !x1.is_finite() || !y0.is_finite() || !y1.is_finite() {
        (sc_x, sc_y)
    } else {
        let all = [
            u.fwd_pt(x0, y0),
            u.fwd_pt(x1, y0),
            u.fwd_pt(x0, y1),
            u.fwd_pt(x1, y1),
        ];
        if all.iter().any(|(x, y)| x.is_nan() || y.is_nan()) {
            return (sc_x, sc_y);
        }
        let min_x = all.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let max_x = all.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let min_y = all.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_y = all.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        (
            clamp_range(min_x, max_x, sc_x),
            clamp_range(min_y, max_y, sc_y),
        )
    }
}

fn len2(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn premul_over(out_rgb: [f32; 3], out_a: f32, pixel: &mut [u8]) {
    let inv = 1.0 - out_a;
    for (byte, &src) in pixel.iter_mut().zip(out_rgb.iter()).take(3) {
        let dst = *byte as f32 / 255.0;
        let v = (src + inv * dst).clamp(0.0, 1.0);
        *byte = (v * 255.0 + 0.5).floor() as u8;
    }
    pixel[3] = 255;
}

fn tri_box_cov(q0: (f32, f32), q1: (f32, f32), q2: (f32, f32)) -> f32 {
    let mut poly_a = [(0.0f32, 0.0f32); 8];
    let mut poly_b = [(0.0f32, 0.0f32); 8];
    poly_a[0] = q0;
    poly_a[1] = q1;
    poly_a[2] = q2;
    let mut n = 3usize;

    let mut m = 0usize;
    for i in 0..n {
        let a = poly_a[i];
        let b = poly_a[if i + 1 == n { 0 } else { i + 1 }];
        let ia = a.0 >= -0.5;
        let ib = b.0 >= -0.5;
        if ia != ib {
            let t = (-0.5 - a.0) / (b.0 - a.0);
            poly_b[m] = (-0.5, a.1 + (b.1 - a.1) * t);
            m += 1;
        }
        if ib {
            poly_b[m] = b;
            m += 1;
        }
    }
    if m < 3 {
        return 0.0;
    }

    n = 0;
    for i in 0..m {
        let a = poly_b[i];
        let b = poly_b[if i + 1 == m { 0 } else { i + 1 }];
        let ia = a.0 <= 0.5;
        let ib = b.0 <= 0.5;
        if ia != ib {
            let t = (0.5 - a.0) / (b.0 - a.0);
            poly_a[n] = (0.5, a.1 + (b.1 - a.1) * t);
            n += 1;
        }
        if ib {
            poly_a[n] = b;
            n += 1;
        }
    }
    if n < 3 {
        return 0.0;
    }

    m = 0;
    for i in 0..n {
        let a = poly_a[i];
        let b = poly_a[if i + 1 == n { 0 } else { i + 1 }];
        let ia = a.1 >= -0.5;
        let ib = b.1 >= -0.5;
        if ia != ib {
            let t = (-0.5 - a.1) / (b.1 - a.1);
            poly_b[m] = (a.0 + (b.0 - a.0) * t, -0.5);
            m += 1;
        }
        if ib {
            poly_b[m] = b;
            m += 1;
        }
    }
    if m < 3 {
        return 0.0;
    }

    n = 0;
    for i in 0..m {
        let a = poly_b[i];
        let b = poly_b[if i + 1 == m { 0 } else { i + 1 }];
        let ia = a.1 <= 0.5;
        let ib = b.1 <= 0.5;
        if ia != ib {
            let t = (0.5 - a.1) / (b.1 - a.1);
            poly_a[n] = (a.0 + (b.0 - a.0) * t, 0.5);
            n += 1;
        }
        if ib {
            poly_a[n] = b;
            n += 1;
        }
    }
    if n < 3 {
        return 0.0;
    }

    let mut area2 = 0.0f32;
    for i in 0..n {
        let a = poly_a[i];
        let b = poly_a[if i + 1 == n { 0 } else { i + 1 }];
        area2 += a.0 * b.1 - b.0 * a.1;
    }
    let area = (0.5 * area2).abs();
    if area.is_nan() {
        0.0
    } else {
        area.clamp(0.0, 1.0)
    }
}

fn sharp_weight(f: f32, d: f32) -> f32 {
    let d_c = d.clamp(1e-6, 1.0);
    let u_lin = ((f - 0.5) / d_c + 0.5).clamp(0.0, 1.0);
    u_lin * u_lin * (3.0 - 2.0 * u_lin)
}

fn shape_valid(draw: &Draw) -> bool {
    let n = draw.n;
    match draw.shape {
        Shape::Rect => {
            !n[0].is_nan()
                && !n[1].is_nan()
                && !n[2].is_nan()
                && !n[3].is_nan()
                && n[2] > 0.0
                && n[3] > 0.0
                && !matches!(rotation(draw.angle), Rotation::Invalid)
        }
        Shape::Circle => !n[0].is_nan() && !n[1].is_nan() && !n[2].is_nan() && n[2] > 0.0,
        Shape::Line => {
            !n[0].is_nan()
                && !n[1].is_nan()
                && !n[2].is_nan()
                && !n[3].is_nan()
                && !n[4].is_nan()
                && n[4] > 0.0
        }
        Shape::Triangle => !n.iter().any(|v| v.is_nan()),
        Shape::Ellipse => {
            !n[..4].iter().any(|v| v.is_nan())
                && n[2] > 0.0
                && n[3] > 0.0
                && !matches!(rotation(draw.angle), Rotation::Invalid)
        }
        Shape::TaperedLine => !n.iter().any(|v| v.is_nan()) && tapered_line_valid(n[4], n[5]),
        Shape::Text | Shape::Image => true,
    }
}

fn smooth_shape_cov(draw: &Draw, u: &Uniform2D, p: (f32, f32), c: (f32, f32)) -> f32 {
    let n = draw.n;
    let s_px = 0.5 * (u.fwd_px.0 + u.fwd_px.1);
    match draw.shape {
        Shape::Rect => {
            let rot = rotation(draw.angle);
            let (v_cs, is_rot) = match rot {
                Rotation::Upright => ((1.0f32, 0.0f32), false),
                Rotation::Turned(s, cos) => ((cos, s), true),
                Rotation::Invalid => return 0.0,
            };
            if !is_rot && !u.rotated {
                let x1 = n[0] + n[2];
                let y1 = n[1] + n[3];
                if x1.is_nan() || y1.is_nan() {
                    return 0.0;
                }
                let lo_px = u.fwd_pt(n[0], n[1]);
                let hi_px = u.fwd_pt(x1, y1);
                let cx = ((hi_px.0 - p.0).min(0.5) + (p.0 - lo_px.0).min(0.5)).clamp(0.0, 1.0);
                let cy = ((hi_px.1 - p.1).min(0.5) + (p.1 - lo_px.1).min(0.5)).clamp(0.0, 1.0);
                cx * cy
            } else {
                let net_cs = (
                    v_cs.0 * u.cs.0 + v_cs.1 * u.cs.1,
                    v_cs.1 * u.cs.0 - v_cs.0 * u.cs.1,
                );
                let center = (n[0] + n[2] * 0.5, n[1] + n[3] * 0.5);
                let off = (c.0 - center.0, c.1 - center.1);
                let (dx, dy) = if is_rot {
                    (
                        off.0 * v_cs.0 + off.1 * v_cs.1,
                        off.1 * v_cs.0 - off.0 * v_cs.1,
                    )
                } else {
                    off
                };
                let sx = len2(net_cs.0 * u.fwd_px.0, net_cs.1 * u.fwd_px.1);
                let sy = len2(-net_cs.1 * u.fwd_px.0, net_cs.0 * u.fwd_px.1);
                let lx = dx * sx;
                let ly = dy * sy;
                let hx = (n[2] * 0.5) * sx;
                let hy = (n[3] * 0.5) * sy;
                let cx = ((hx - lx).min(0.5) + (hx + lx).min(0.5)).clamp(0.0, 1.0);
                let cy = ((hy - ly).min(0.5) + (hy + ly).min(0.5)).clamp(0.0, 1.0);
                cx * cy
            }
        }
        Shape::Circle => {
            let center_px = u.fwd_pt(n[0], n[1]);
            let r_px = n[2] * s_px;
            let dist = len2(p.0 - center_px.0, p.1 - center_px.1);
            let radial = ((r_px - dist).min(0.5) + (r_px + dist).min(0.5)).clamp(0.0, 1.0);
            radial * (2.0 * r_px).min(1.0)
        }
        Shape::Line => {
            let a_px = u.fwd_pt(n[0], n[1]);
            let b_px = u.fwd_pt(n[2], n[3]);
            let r_px = n[4] * 0.5 * s_px;
            let ba = (b_px.0 - a_px.0, b_px.1 - a_px.1);
            let pa = (p.0 - a_px.0, p.1 - a_px.1);
            let l2 = ba.0 * ba.0 + ba.1 * ba.1;
            let h = if l2 == 0.0 {
                0.0
            } else {
                ((pa.0 * ba.0 + pa.1 * ba.1) / l2).clamp(0.0, 1.0)
            };
            let sd = len2(pa.0 - ba.0 * h, pa.1 - ba.1 * h);
            ((r_px - sd).min(0.5) + (r_px + sd).min(0.5)).clamp(0.0, 1.0)
        }
        Shape::Triangle => {
            let v0 = u.fwd_pt(n[0], n[1]);
            let v1 = u.fwd_pt(n[2], n[3]);
            let v2 = u.fwd_pt(n[4], n[5]);
            let q0 = (v0.0 - p.0, v0.1 - p.1);
            let q1 = (v1.0 - p.0, v1.1 - p.1);
            let q2 = (v2.0 - p.0, v2.1 - p.1);
            if ((q1.0 - q0.0) * (q2.1 - q0.1) - (q1.1 - q0.1) * (q2.0 - q0.0)).abs() == 0.0 {
                0.0
            } else {
                tri_box_cov(q0, q1, q2)
            }
        }
        Shape::Ellipse => {
            let (v_cs, is_rot) = match rotation(draw.angle) {
                Rotation::Upright => ((1.0f32, 0.0f32), false),
                Rotation::Turned(s, cos) => ((cos, s), true),
                Rotation::Invalid => return 0.0,
            };
            let net_cs = (
                v_cs.0 * u.cs.0 + v_cs.1 * u.cs.1,
                v_cs.1 * u.cs.0 - v_cs.0 * u.cs.1,
            );
            let off = (c.0 - n[0], c.1 - n[1]);
            let (dx, dy) = if is_rot {
                (
                    off.0 * v_cs.0 + off.1 * v_cs.1,
                    off.1 * v_cs.0 - off.0 * v_cs.1,
                )
            } else {
                off
            };
            let sx = len2(net_cs.0 * u.fwd_px.0, net_cs.1 * u.fwd_px.1);
            let sy = len2(-net_cs.1 * u.fwd_px.0, net_cs.0 * u.fwd_px.1);
            let (lx, ly) = (dx * sx, dy * sy);
            let (ax, ay) = (n[2] * sx, n[3] * sy);
            let (eu, ev) = (lx / ax, ly / ay);
            let f = eu * eu + ev * ev - 1.0;
            let (gu, gv) = (eu / ax, ev / ay);
            let grad = 2.0 * (gu * gu + gv * gv).sqrt();
            let g = (f / grad.max(1.1754944e-38)).max((lx.abs() - ax).max(ly.abs() - ay));
            (0.5 - g).clamp(0.0, 1.0) * (2.0 * ax.min(ay)).min(1.0)
        }
        Shape::TaperedLine => {
            let a = u.fwd_pt(n[0], n[1]);
            let b = u.fwd_pt(n[2], n[3]);
            let r1 = (n[4] * 0.5) * s_px;
            let r2 = (n[5] * 0.5) * s_px;
            let span = (b.0 - a.0, b.1 - a.1);
            let h = len2(span.0, span.1);
            let (g, r) = if h <= (r1 - r2).abs() {
                (
                    (len2(p.0 - a.0, p.1 - a.1) - r1).min(len2(p.0 - b.0, p.1 - b.1) - r2),
                    r1.max(r2),
                )
            } else {
                let tu = (span.0 / h, span.1 / h);
                let tn = (-tu.1, tu.0);
                let pa = (p.0 - a.0, p.1 - a.1);
                let lx = (pa.0 * tn.0 + pa.1 * tn.1).abs();
                let ly = pa.0 * tu.0 + pa.1 * tu.1;
                let m = (r1 - r2) / h;
                let k = (1.0 - m * m).sqrt();
                let e = ly * k - lx * m;
                let g = if e < 0.0 {
                    len2(lx, ly) - r1
                } else if e > k * h {
                    len2(lx, ly - h) - r2
                } else {
                    (lx * k + ly * m) - r1
                };
                (g, r1 + (ly / h).clamp(0.0, 1.0) * (r2 - r1))
            };
            ((-g).min(0.5) + (g + 2.0 * r).min(0.5)).clamp(0.0, 1.0)
        }
        Shape::Text | Shape::Image => 0.0,
    }
}

fn smooth_cell_cov(cell: &Cell, u: &Uniform2D, c: (f32, f32)) -> f32 {
    let tx = (c.0 - cell.x) / cell.u - cell.column as f32;
    let ty = (c.1 - cell.y) / cell.u - cell.row as f32;
    if !(-1.0..=7.0).contains(&tx) || !(-1.0..=13.0).contains(&ty) {
        return 0.0;
    }
    let dx = len2(u.cs.0 * u.inv_px.0, -u.cs.1 * u.inv_px.1) / cell.u;
    let dy = len2(u.cs.1 * u.inv_px.0, u.cs.0 * u.inv_px.1) / cell.u;
    let tcx = tx - 0.5;
    let tcy = ty - 0.5;
    let bx = tcx.floor() as i32;
    let by = tcy.floor() as i32;
    let fx = tcx - bx as f32;
    let fy = tcy - by as f32;
    let wx = sharp_weight(fx, dx);
    let wy = sharp_weight(fy, dy);
    let rows = &font().glyphs[cell.glyph];
    let sample = |col: i32, row: i32| -> f32 {
        if !(0..6).contains(&col) || !(0..12).contains(&row) {
            0.0
        } else if rows[row as usize] & (1 << col) != 0 {
            1.0
        } else {
            0.0
        }
    };
    let g00 = sample(bx, by);
    let g10 = sample(bx + 1, by);
    let g01 = sample(bx, by + 1);
    let g11 = sample(bx + 1, by + 1);
    let top = g00 * (1.0 - wx) + g10 * wx;
    let bot = g01 * (1.0 - wx) + g11 * wx;
    top * (1.0 - wy) + bot * wy
}

/// Draws one `Draw.image` statement onto `picture`.
fn render_image(
    draw: &Draw,
    images: &HashMap<String, ImageAsset>,
    u: &Uniform2D,
    sc_x: std::ops::Range<u32>,
    sc_y: std::ops::Range<u32>,
    picture: &mut Picture,
) {
    let [x, y, scale, ..] = draw.n;
    if x.is_nan() || y.is_nan() || scale.is_nan() || scale <= 0.0 {
        return;
    }
    let rot = rotation(draw.angle);
    if matches!(rot, Rotation::Invalid) {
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
    let (fx, fy, sw) = image.orientation();
    let (g, r_dim) = if sw { (h, w) } else { (w, h) };
    let ((x0, x1), (y0, y1), pivot) = match rot {
        Rotation::Upright => (
            (texel_bound(x, 0, scale), texel_bound(x, g, scale)),
            (texel_bound(y, 0, scale), texel_bound(y, r_dim, scale)),
            None,
        ),
        Rotation::Turned(s, c) => {
            let bw = (g as f32) * scale;
            let bh = (r_dim as f32) * scale;
            let (xs, ys) = rotated_bounds(x, y, bw, bh, s, c);
            (xs, ys, Some((x + bw * 0.5, y + bh * 0.5, s, c)))
        }
        Rotation::Invalid => return,
    };
    let (columns, rows) = projected_pixel_span(((x0, x1), (y0, y1)), u, sc_x, sc_y);
    if u.filter == FilterMode::Crisp {
        for j in rows {
            let py = j as f32 + 0.5;
            for i in columns.clone() {
                let px = i as f32 + 0.5;
                let (cx_pt, cy_pt) = u.inv_pt_crisp(px, py);
                let (col, row) = match pivot {
                    None => {
                        let Some(c) = texel_index(x, g, scale, cx_pt) else {
                            continue;
                        };
                        let Some(r) = texel_index(y, r_dim, scale, cy_pt) else {
                            continue;
                        };
                        (c, r)
                    }
                    Some((cx, cy, s, cos)) => {
                        let (qx, qy) = inverse_rotate(cx_pt, cy_pt, cx, cy, s, cos);
                        let Some(c) = texel_index(x, g, scale, qx) else {
                            continue;
                        };
                        let Some(r) = texel_index(y, r_dim, scale, qy) else {
                            continue;
                        };
                        (c, r)
                    }
                };
                let gc = if fx { g - 1 - col } else { col };
                let gr = if fy { r_dim - 1 - row } else { row };
                let (tc, tr) = if sw { (gr, gc) } else { (gc, gr) };
                let texel_at = ((oy + tr) as usize * asset.width as usize + (ox + tc) as usize) * 4;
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
        return;
    }

    let bw = (g as f32) * scale;
    let bh = (r_dim as f32) * scale;
    let (v_cs, is_rot) = match rot {
        Rotation::Upright => ((1.0f32, 0.0f32), false),
        Rotation::Turned(s, cos) => ((cos, s), true),
        Rotation::Invalid => return,
    };
    let net_cs = (
        v_cs.0 * u.cs.0 + v_cs.1 * u.cs.1,
        v_cs.1 * u.cs.0 - v_cs.0 * u.cs.1,
    );
    let k = [
        draw.color[0] as f32 / 255.0,
        draw.color[1] as f32 / 255.0,
        draw.color[2] as f32 / 255.0,
        draw.color[3] as f32 / 255.0,
    ];
    let sample_pm = |gx_i: i32, gy_i: i32| -> [f32; 4] {
        let mut gc = gx_i.clamp(0, g as i32 - 1) as u32;
        let mut gr = gy_i.clamp(0, r_dim as i32 - 1) as u32;
        if fx {
            gc = g - 1 - gc;
        }
        if fy {
            gr = r_dim - 1 - gr;
        }
        let (tc, tr) = if sw { (gr, gc) } else { (gc, gr) };
        let texel_at = ((oy + tr) as usize * asset.width as usize + (ox + tc) as usize) * 4;
        let Some(t) = asset.rgba.get(texel_at..texel_at + 4) else {
            return [0.0; 4];
        };
        let a = t[3] as f32 / 255.0;
        [
            (t[0] as f32 / 255.0) * a,
            (t[1] as f32 / 255.0) * a,
            (t[2] as f32 / 255.0) * a,
            a,
        ]
    };

    for j in rows {
        let py = j as f32 + 0.5;
        for i in columns.clone() {
            let px = i as f32 + 0.5;
            let c = u.inv_pt_smooth(px, py);
            let (qx, qy, edge_cov) = if !is_rot && !u.rotated {
                let bx1 = x + bw;
                let by1 = y + bh;
                if bx1.is_nan() || by1.is_nan() {
                    continue;
                }
                let lo_px = u.fwd_pt(x, y);
                let hi_px = u.fwd_pt(bx1, by1);
                let cx = ((hi_px.0 - px).min(0.5) + (px - lo_px.0).min(0.5)).clamp(0.0, 1.0);
                let cy = ((hi_px.1 - py).min(0.5) + (py - lo_px.1).min(0.5)).clamp(0.0, 1.0);
                (c.0, c.1, cx * cy)
            } else {
                let center = (x + bw * 0.5, y + bh * 0.5);
                let off = (c.0 - center.0, c.1 - center.1);
                let (dx, dy, qx, qy) = if is_rot {
                    let dx = off.0 * v_cs.0 + off.1 * v_cs.1;
                    let dy = off.1 * v_cs.0 - off.0 * v_cs.1;
                    (dx, dy, center.0 + dx, center.1 + dy)
                } else {
                    (off.0, off.1, c.0, c.1)
                };
                let sx = len2(net_cs.0 * u.fwd_px.0, net_cs.1 * u.fwd_px.1);
                let sy = len2(-net_cs.1 * u.fwd_px.0, net_cs.0 * u.fwd_px.1);
                let lx = dx * sx;
                let ly = dy * sy;
                let hx = (bw * 0.5) * sx;
                let hy = (bh * 0.5) * sy;
                let cx = ((hx - lx).min(0.5) + (hx + lx).min(0.5)).clamp(0.0, 1.0);
                let cy = ((hy - ly).min(0.5) + (hy + ly).min(0.5)).clamp(0.0, 1.0);
                (qx, qy, cx * cy)
            };
            if edge_cov <= 0.0 || edge_cov.is_nan() {
                continue;
            }
            let tx = (qx - x) / scale;
            let ty = (qy - y) / scale;
            let tcx = tx - 0.5;
            let tcy = ty - 0.5;
            let bx = tcx.floor() as i32;
            let by = tcy.floor() as i32;
            let frac_x = tcx - bx as f32;
            let frac_y = tcy - by as f32;
            let (wx, wy) = if u.filter == FilterMode::Pixel {
                let dx = len2(net_cs.0 * u.inv_px.0, net_cs.1 * u.inv_px.1) / scale;
                let dy = len2(-net_cs.1 * u.inv_px.0, net_cs.0 * u.inv_px.1) / scale;
                (sharp_weight(frac_x, dx), sharp_weight(frac_y, dy))
            } else {
                (frac_x, frac_y)
            };
            let t00 = sample_pm(bx, by);
            let t10 = sample_pm(bx + 1, by);
            let t01 = sample_pm(bx, by + 1);
            let t11 = sample_pm(bx + 1, by + 1);
            let mut pm = [0.0f32; 4];
            for ch in 0..4 {
                let top = t00[ch] * (1.0 - wx) + t10[ch] * wx;
                let bot = t01[ch] * (1.0 - wx) + t11[ch] * wx;
                pm[ch] = top * (1.0 - wy) + bot * wy;
            }
            let out_rgb = [
                pm[0] * k[0] * k[3] * edge_cov,
                pm[1] * k[1] * k[3] * edge_cov,
                pm[2] * k[2] * k[3] * edge_cov,
            ];
            let out_a = pm[3] * k[3] * edge_cov;
            if out_a <= 0.0 {
                continue;
            }
            let at = j as usize * picture.width as usize + i as usize;
            let pixel = &mut picture.rgba[at * 4..at * 4 + 4];
            premul_over(out_rgb, out_a, pixel);
            let unblended = (wx == 0.0 || wx == 1.0) && (wy == 0.0 || wy == 1.0) && edge_cov == 1.0;
            if out_a >= 1.0 {
                picture.layers[at] = if unblended { 0 } else { 2 };
            } else {
                picture.layers[at] += 2;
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
    let vp = compute_viewport(
        frame.view.mode,
        frame.width,
        frame.height,
        pixel_width,
        pixel_height,
    );
    let count = pixel_width as usize * pixel_height as usize;
    let [bg_r, bg_g, bg_b, _] = frame.background;
    let [lb_r, lb_g, lb_b, _] = frame.view.letterbox;
    let has_bars = !(vp.vp_x == 0
        && vp.vp_y == 0
        && vp.vp_w == i64::from(pixel_width)
        && vp.vp_h == i64::from(pixel_height));
    let sc_x0 = vp.vp_x.clamp(0, i64::from(pixel_width)) as u32;
    let sc_x1 = (vp.vp_x + vp.vp_w).clamp(0, i64::from(pixel_width)) as u32;
    let sc_y0 = vp.vp_y.clamp(0, i64::from(pixel_height)) as u32;
    let sc_y1 = (vp.vp_y + vp.vp_h).clamp(0, i64::from(pixel_height)) as u32;

    let mut picture = if has_bars {
        let mut rgba = [lb_r, lb_g, lb_b, 255].repeat(count);
        for j in sc_y0..sc_y1 {
            for i in sc_x0..sc_x1 {
                let at = (j as usize * pixel_width as usize + i as usize) * 4;
                rgba[at..at + 4].copy_from_slice(&[bg_r, bg_g, bg_b, 255]);
            }
        }
        Picture {
            width: pixel_width,
            height: pixel_height,
            rgba,
            layers: vec![0u32; count],
        }
    } else {
        Picture {
            width: pixel_width,
            height: pixel_height,
            rgba: [bg_r, bg_g, bg_b, 255].repeat(count),
            layers: vec![0u32; count],
        }
    };

    // The light of the layer being drawn, laid onto the frame when the
    // layer ends.
    let mut light: Option<(i64, LayerLight)> = None;
    for draw in &frame.draws {
        if draw.z.is_some_and(f32::is_nan) {
            continue;
        }
        if light
            .as_ref()
            .is_some_and(|(layer, _)| *layer != draw.state.layer)
        {
            let (_, ended) = light.take().expect("a layer's light");
            ended.lay(&mut picture);
        }
        let a = draw.color[3];
        if a == 0 && draw.gradient.is_none_or(|gradient| gradient.to[3] == 0) {
            continue;
        }
        let u = Uniform2D::new(frame, pixel_width, pixel_height, &vp, &draw.state);
        if u.degenerate_cam {
            continue;
        }
        if draw.state.light {
            if matches!(draw.shape, Shape::Text | Shape::Image) || !shape_valid(draw) {
                continue;
            }
            let layer = &mut light
                .get_or_insert_with(|| (draw.state.layer, LayerLight::new(count)))
                .1;
            let (columns, rows) =
                projected_pixel_span(bounds(draw), &u, sc_x0..sc_x1, sc_y0..sc_y1);
            for j in rows {
                let py = j as f32 + 0.5;
                for i in columns.clone() {
                    let px = i as f32 + 0.5;
                    let (cx, cy) = u.inv_pt_crisp(px, py);
                    let cov = if u.filter == FilterMode::Crisp {
                        if covers(draw, cx, cy) { 1.0 } else { 0.0 }
                    } else {
                        light_smooth_cov(draw, &u, (px, py), (cx, cy))
                    };
                    if cov <= 0.0 || cov.is_nan() {
                        continue;
                    }
                    let at = j as usize * pixel_width as usize + i as usize;
                    layer.add(at, light_of(paint(draw, cx, cy, i, j), cov));
                }
            }
            continue;
        }
        if draw.shape == Shape::Image {
            render_image(draw, images, &u, sc_x0..sc_x1, sc_y0..sc_y1, &mut picture);
            continue;
        }
        if !shape_valid(draw) {
            continue;
        }
        let parts: Vec<(_, Option<Cell>)> = if draw.shape == Shape::Text {
            cells(draw)
                .into_iter()
                .map(|cell| (cell.bounds(), Some(cell)))
                .collect()
        } else {
            vec![(bounds(draw), None)]
        };
        let col_f = [
            draw.color[0] as f32 / 255.0,
            draw.color[1] as f32 / 255.0,
            draw.color[2] as f32 / 255.0,
            draw.color[3] as f32 / 255.0,
        ];
        for (part_bounds, cell) in parts {
            let (columns, rows) = projected_pixel_span(part_bounds, &u, sc_x0..sc_x1, sc_y0..sc_y1);
            if u.filter == FilterMode::Crisp {
                for j in rows {
                    let py = j as f32 + 0.5;
                    for i in columns.clone() {
                        let px = i as f32 + 0.5;
                        let (cx, cy) = u.inv_pt_crisp(px, py);
                        let hit = match &cell {
                            Some(cell) => cell.covers(cx, cy),
                            None => covers(draw, cx, cy),
                        };
                        if !hit {
                            continue;
                        }
                        let color = paint(draw, cx, cy, i, j);
                        let a = color[3];
                        let at = j as usize * pixel_width as usize + i as usize;
                        let pixel = &mut picture.rgba[at * 4..at * 4 + 4];
                        if a == 255 {
                            pixel[..3].copy_from_slice(&color[..3]);
                            picture.layers[at] = 0;
                        } else if a != 0 {
                            for (byte, color) in pixel.iter_mut().zip(color).take(3) {
                                *byte = over(a, color, *byte);
                            }
                            picture.layers[at] += 1;
                        }
                    }
                }
            } else {
                for j in rows {
                    let py = j as f32 + 0.5;
                    for i in columns.clone() {
                        let px = i as f32 + 0.5;
                        let c = u.inv_pt_smooth(px, py);
                        let cov = match &cell {
                            Some(cell) => smooth_cell_cov(cell, &u, c),
                            None => smooth_shape_cov(draw, &u, (px, py), c),
                        };
                        if cov <= 0.0 || cov.is_nan() {
                            continue;
                        }
                        let (color, col_f) = if draw.gradient.is_some() {
                            let (cx, cy) = u.inv_pt_crisp(px, py);
                            let color = paint(draw, cx, cy, i, j);
                            (color, color.map(|byte| f32::from(byte) / 255.0))
                        } else {
                            (draw.color, col_f)
                        };
                        let a = color[3];
                        let a_eff = col_f[3] * cov;
                        if a_eff <= 0.0 {
                            continue;
                        }
                        let at = j as usize * pixel_width as usize + i as usize;
                        let pixel = &mut picture.rgba[at * 4..at * 4 + 4];
                        if cov >= 1.0 && a == 255 {
                            pixel[..3].copy_from_slice(&color[..3]);
                            pixel[3] = 255;
                            picture.layers[at] = 0;
                        } else {
                            let out_rgb = [col_f[0] * a_eff, col_f[1] * a_eff, col_f[2] * a_eff];
                            premul_over(out_rgb, a_eff, pixel);
                            picture.layers[at] += 2;
                        }
                    }
                }
            }
        }
    }
    if let Some((_, ended)) = light {
        ended.lay(&mut picture);
    }
    picture
}

/// Whether `rgba`, a frame from a device, agrees with `picture`: every
/// pixel opaque, and each of its three bytes within the pixel's tolerance
/// of the picture's. Says where it does not.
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
             where the reference renderer has {want:?} within tolerance {layers}",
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
            gradient: None,
            text: String::new(),
            image: None,
            angle: None,
            z: None,
            state: ViewState::default(),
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
            draw(Shape::Ellipse, &[10.0, 10.0, 0.0, 5.0]),
            draw(Shape::Ellipse, &[10.0, 10.0, 5.0, -1.0]),
            draw(Shape::Ellipse, &[10.0, 10.0, 5.0, 3.0]).with_angle(f32::NAN),
            draw(Shape::Ellipse, &[10.0, 10.0, 5.0, 3.0]).with_angle(f32::INFINITY),
            draw(Shape::Ellipse, &[10.0, 10.0, 5.0, 3.0]).with_angle(f32::NEG_INFINITY),
            draw(Shape::TaperedLine, &[0.0, 0.0, 20.0, 20.0, 0.0, 0.0]),
            draw(Shape::TaperedLine, &[0.0, 0.0, 20.0, 20.0, -1.0, 4.0]),
            draw(Shape::TaperedLine, &[0.0, 0.0, 20.0, 20.0, 4.0, -1.0]),
            draw(Shape::TaperedLine, &[0.0, 0.0, 20.0, 20.0, 4.0, f32::NAN]),
            draw(Shape::TaperedLine, &[f32::NAN, 0.0, 20.0, 20.0, 4.0, 2.0]),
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
            draw(Shape::Rect, &[-1e6, -1e6, 2e6, 2e6]).with_angle(0.75),
            draw(Shape::Rect, &[0.0, 3.0, f32::INFINITY, 4.0]).with_angle(0.5),
            draw(Shape::Rect, &[f32::NEG_INFINITY, 3.0, f32::INFINITY, 4.0]).with_angle(0.5),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(0.0),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(-0.0),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(f32::from_bits(1)),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(f32::NAN),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(f32::INFINITY),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(f32::NEG_INFINITY),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(1e20),
            draw(Shape::Rect, &[10.0, 20.0, 80.0, 12.0]).with_angle(f32::from_bits(0x6f79_be45)),
            draw(Shape::Rect, &[280.0, 160.0, 60.0, 10.0]).with_angle(-0.8),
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
            shapes.push(
                draw(Shape::Rect, &[f * 7.9 - 3.0, f * 4.7, 14.0 + f * 0.5, 4.0])
                    .with_angle((f - 20.0) * 0.19),
            );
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
            shapes.push(
                draw(
                    Shape::Ellipse,
                    &[f * 8.1 + 0.4, f * 4.6 + 0.2, 3.0 + f * 0.4, 0.4 + f * 0.05],
                )
                .with_angle((f - 20.0) * 0.157),
            );
            shapes.push(draw(
                Shape::TaperedLine,
                &[
                    f * 8.0 + 0.3,
                    200.0 - f * 5.0,
                    320.0 - f * 7.5,
                    f * 3.1,
                    f * 0.3,
                    6.0 - f * 0.15,
                ],
            ));
        }
        shapes.extend([
            draw(Shape::Ellipse, &[160.0, 100.0, 1e6, 3.0]).with_angle(0.01),
            draw(Shape::Ellipse, &[-0.5, 200.5, 1.0, 2.0]),
            draw(Shape::TaperedLine, &[-1000.0, 64.0, 1000.0, 90.0, 2.0, 7.0]),
            draw(Shape::TaperedLine, &[50.0, 50.0, 52.0, 51.0, 30.0, 4.0]),
            draw(Shape::TaperedLine, &[5.0, 5.0, 5.0, 5.0, 3.0, 9.0]),
        ]);
        for pixels in SCALES.into_iter().chain([(160, 100), (333, 211)]) {
            for shape in &shapes {
                let frame = Frame {
                    width: 320,
                    height: 200,
                    background: [0, 0, 0, 255],
                    view: ViewConfig::default(),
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
            view: ViewConfig::default(),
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
                        view: ViewConfig::default(),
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
                view: ViewConfig::default(),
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
            turn: None,
        }
    }

    fn turned_image_ref(
        name: &str,
        frame: Option<u32>,
        flip_x: bool,
        flip_y: bool,
        turn: Option<Turn>,
    ) -> ImageRef {
        ImageRef {
            name: name.to_string(),
            frame,
            flip_x,
            flip_y,
            turn,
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
                        view: ViewConfig::default(),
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
            view: ViewConfig::default(),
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
            view: ViewConfig::default(),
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
                        view: ViewConfig::default(),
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
                view: ViewConfig::default(),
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
                view: ViewConfig::default(),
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
                    view: ViewConfig::default(),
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
                view: ViewConfig::default(),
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
            view: ViewConfig::default(),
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
                view: ViewConfig::default(),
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
                view: ViewConfig::default(),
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
            view: ViewConfig::default(),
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
                        view: ViewConfig::default(),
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

    #[test]
    fn u32_sincosf_matches_spec_and_cancellation_vectors() {
        // Top-5 worst binary32 cancellation vectors from docs/trig.md.
        let vectors = [
            (0x6f79_be45u32, 0x3f80_0000u32, 0xb0dd_eea9u32),
            (0x50a3_e87f, 0x3f80_0000, 0xb10a_4ed8),
            (0x6ff9_be45, 0xb15d_eea9, 0xbf80_0000),
            (0x5123_e87f, 0xb18a_4ed8, 0xbf80_0000),
            (0x437c_e5f1, 0x3f80_0000, 0xb18f_d1de),
        ];
        for (xb, want_s, want_c) in vectors {
            let (s, c) = u32_sincosf(xb);
            assert_eq!(s.to_bits(), want_s, "sin({xb:#010x})");
            assert_eq!(c.to_bits(), want_c, "cos({xb:#010x})");
            let (ns, nc) = u32_sincosf(xb ^ 0x8000_0000);
            assert_eq!(ns.to_bits(), want_s ^ 0x8000_0000, "sin(-{xb:#010x})");
            assert_eq!(nc.to_bits(), want_c, "cos(-{xb:#010x})");
        }

        // Signed zeros, subnormals, small normals, infinities and NaNs.
        for (xb, want_s, want_c) in [
            (0x0000_0000u32, 0x0000_0000u32, 0x3f80_0000u32),
            (0x8000_0000, 0x8000_0000, 0x3f80_0000),
            (0x0000_0001, 0x0000_0000, 0x3f80_0000),
            (0x007f_ffff, 0x0000_0000, 0x3f80_0000),
            (0x8000_0001, 0x8000_0000, 0x3f80_0000),
            (0x807f_ffff, 0x8000_0000, 0x3f80_0000),
            (0x0080_0000, 0x0080_0000, 0x3f80_0000),
            (0x397f_ffff, 0x397f_ffff, 0x3f80_0000),
            (0xb97f_ffff, 0xb97f_ffff, 0x3f80_0000),
            (0x7f80_0000, 0x7fc0_0000, 0x7fc0_0000),
            (0xff80_0000, 0x7fc0_0000, 0x7fc0_0000),
            (0x7fc0_0000, 0x7fc0_0000, 0x7fc0_0000),
            (0x7f80_0001, 0x7fc0_0000, 0x7fc0_0000),
            (0xffc0_0001, 0x7fc0_0000, 0x7fc0_0000),
        ] {
            let (s, c) = u32_sincosf(xb);
            assert_eq!(s.to_bits(), want_s, "sin({xb:#010x})");
            assert_eq!(c.to_bits(), want_c, "cos({xb:#010x})");
        }

        // Huge finite angle 1e20: finite, unit circle, odd/even symmetry.
        let huge = 1e20_f32.to_bits();
        let (s, c) = u32_sincosf(huge);
        assert!(s.is_finite() && c.is_finite());
        assert!((s * s + c * c - 1.0).abs() < 1e-6, "s={s} c={c}");
        let (ns, nc) = u32_sincosf(huge ^ 0x8000_0000);
        assert_eq!(ns.to_bits(), s.to_bits() ^ 0x8000_0000);
        assert_eq!(nc.to_bits(), c.to_bits());
    }

    #[test]
    fn turns_and_angles_are_read() {
        let frame = parse(
            "draws: 1 tick, 320x200, 12 draws\n  Window.background = Color(0, 0, 0, 255)\n  \
             Draw.image(1.0, 2.0, HERO.turn_cw, 1.0, Color(255, 255, 255, 255))\n  \
             Draw.image(1.0, 2.0, HERO.turn_ccw, 1.0, Color(255, 255, 255, 255))\n  \
             Draw.image(1.0, 2.0, HERO.flip_x.turn_cw, 1.0, Color(255, 255, 255, 255))\n  \
             Draw.image(1.0, 2.0, HERO.flip_x.turn_ccw, 1.0, Color(255, 255, 255, 255))\n  \
             Draw.image(1.0, 2.0, MOTH[2].flip_x.turn_cw, 2.0, Color(255, 255, 255, 255), angle: -0.25)\n  \
             Draw.rect(10.0, 20.0, 30.0, 40.0, Color(1, 2, 3, 255))\n  \
             Draw.rect(10.0, 20.0, 30.0, 40.0, Color(1, 2, 3, 255), angle: 0.5)\n  \
             Draw.rect(10.0, 20.0, 30.0, 40.0, Color(1, 2, 3, 255), angle: 0.0)\n  \
             Draw.rect(10.0, 20.0, 30.0, 40.0, Color(1, 2, 3, 255), angle: -0.0)\n  \
             Draw.rect(10.0, 20.0, 30.0, 40.0, Color(1, 2, 3, 255), angle: NaN)\n  \
             Draw.image(0.0, 0.0, HERO, 1.0, Color(255, 255, 255, 255), angle: Infinity)\n  \
             Draw.image(0.0, 0.0, Image(), 1.0, Color(255, 255, 255, 255), angle: -Infinity)\n",
        )
        .unwrap();

        assert_eq!(
            frame.draws[0].image,
            Some(turned_image_ref("HERO", None, false, false, Some(Turn::Cw)))
        );
        assert_eq!(
            frame.draws[0].image.as_ref().unwrap().orientation(),
            (true, false, true)
        );
        assert_eq!(frame.draws[0].angle, None);

        assert_eq!(
            frame.draws[1].image,
            Some(turned_image_ref(
                "HERO",
                None,
                false,
                false,
                Some(Turn::Ccw)
            ))
        );
        assert_eq!(
            frame.draws[1].image.as_ref().unwrap().orientation(),
            (false, true, true)
        );

        assert_eq!(
            frame.draws[2].image,
            Some(turned_image_ref("HERO", None, true, false, Some(Turn::Cw)))
        );
        assert_eq!(
            frame.draws[2].image.as_ref().unwrap().orientation(),
            (true, true, true)
        );

        assert_eq!(
            frame.draws[3].image,
            Some(turned_image_ref("HERO", None, true, false, Some(Turn::Ccw)))
        );
        assert_eq!(
            frame.draws[3].image.as_ref().unwrap().orientation(),
            (false, false, true)
        );

        assert_eq!(
            frame.draws[4],
            image_draw(
                1.0,
                2.0,
                Some(turned_image_ref(
                    "MOTH",
                    Some(2),
                    true,
                    false,
                    Some(Turn::Cw)
                )),
                2.0,
                WHITE,
            )
            .with_angle(-0.25)
        );
        assert_eq!(frame.draws[5].angle, None);
        assert_eq!(frame.draws[6].angle, Some(0.5));
        assert_eq!(frame.draws[7].angle.unwrap().to_bits(), 0.0f32.to_bits());
        assert_eq!(frame.draws[8].angle.unwrap().to_bits(), (-0.0f32).to_bits());
        assert!(frame.draws[9].angle.unwrap().is_nan());
        assert_eq!(frame.draws[10].angle, Some(f32::INFINITY));
        assert_eq!(frame.draws[11].image, None);
        assert_eq!(frame.draws[11].angle, Some(f32::NEG_INFINITY));

        for bad_img in [
            "HERO.flip_y.turn_cw",
            "HERO.flip_y.turn_ccw",
            "HERO.flip_x.flip_y.turn_cw",
            "HERO.turn_cw.flip_x",
            "HERO.turn_cw.flip_y",
            "HERO.turn_ccw.flip_x",
            "HERO.turn_cw.turn_cw",
            "HERO.turn_180",
            "Image().turn_cw",
            "Image().turn_ccw",
        ] {
            let answer = format!(
                "draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n  \
                 Draw.image(1.0, 1.0, {bad_img}, 1.0, Color(255, 255, 255, 255))\n"
            );
            assert!(parse(&answer).is_err(), "expected error for {bad_img:?}");
        }

        for bad_line in [
            "  Draw.circle(1.0, 2.0, 3.0, Color(255, 255, 255, 255), angle: 0.5)",
            "  Draw.line(0.0, 0.0, 1.0, 1.0, 2.0, Color(255, 255, 255, 255), angle: 0.5)",
            "  Draw.triangle(0.0, 0.0, 1.0, 0.0, 0.0, 1.0, Color(255, 255, 255, 255), angle: 0.5)",
            "  Draw.text(1.0, 2.0, \"hi\", 12.0, Color(255, 255, 255, 255), angle: 0.5)",
            "  Draw.rect(0.0, 0.0, 1.0, 1.0, Color(255, 255, 255, 255), angle: )",
            "  Draw.rect(0.0, 0.0, 1.0, 1.0, Color(255, 255, 255, 255), angle: 0.5, extra: 1.0)",
            "  Draw.rect(0.0, 0.0, 1.0, 1.0, Color(255, 255, 255, 255), rot: 0.5)",
        ] {
            let answer = format!(
                "draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n{bad_line}\n"
            );
            assert!(parse(&answer).is_err(), "expected error for {bad_line:?}");
        }
    }

    #[test]
    fn all_eight_d4_orientations_on_non_square_image() {
        let (w, h) = (13u32, 7u32);
        let mut images = HashMap::new();
        images.insert("RECT".to_string(), unique_image(w, h));

        // Canonical table from Spec 0014: (o, flip_x, flip_y, turn, expected corners (tl, tr, bl, br))
        let cases = [
            (
                0u8,
                false,
                false,
                None,
                ((0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)),
            ),
            (
                1,
                true,
                false,
                None,
                ((w - 1, 0), (0, 0), (w - 1, h - 1), (0, h - 1)),
            ),
            (
                2,
                false,
                true,
                None,
                ((0, h - 1), (w - 1, h - 1), (0, 0), (w - 1, 0)),
            ),
            (
                3,
                true,
                true,
                None,
                ((w - 1, h - 1), (0, h - 1), (w - 1, 0), (0, 0)),
            ),
            // o = 5: 90 degrees CW (display 7x13)
            (
                5,
                false,
                false,
                Some(Turn::Cw),
                ((0, h - 1), (0, 0), (w - 1, h - 1), (w - 1, 0)),
            ),
            // o = 6: 90 degrees CCW (display 7x13)
            (
                6,
                false,
                false,
                Some(Turn::Ccw),
                ((w - 1, 0), (w - 1, h - 1), (0, 0), (0, h - 1)),
            ),
            // o = 7: flip_x then 90 degrees CW (display 7x13)
            (
                7,
                true,
                false,
                Some(Turn::Cw),
                ((w - 1, h - 1), (w - 1, 0), (0, h - 1), (0, 0)),
            ),
            // o = 4: flip_x then 90 degrees CCW (display 7x13)
            (
                4,
                true,
                false,
                Some(Turn::Ccw),
                ((0, 0), (0, h - 1), (w - 1, 0), (w - 1, h - 1)),
            ),
        ];

        let (ox, oy) = (10u32, 20u32);
        for (want_o, flip_x, flip_y, turn, (tl, tr, bl, br)) in cases {
            let iref = turned_image_ref("RECT", None, flip_x, flip_y, turn);
            let (fx, fy, sw) = iref.orientation();
            let got_o = u8::from(fx) | (u8::from(fy) << 1) | (u8::from(sw) << 2);
            assert_eq!(got_o, want_o);

            let (g, r_dim) = if sw { (h, w) } else { (w, h) };
            let frame = Frame {
                width: 64,
                height: 64,
                background: [0, 0, 0, 255],
                view: ViewConfig::default(),
                draws: vec![image_draw(ox as f32, oy as f32, Some(iref), 1.0, WHITE)],
            };
            let picture = render_with_images(&frame, 64, 64, &images);

            let pixel_at = |x: u32, y: u32| {
                let at = (y * 64 + x) as usize * 4;
                &picture.rgba[at..at + 4]
            };
            assert_eq!(pixel_at(ox, oy), &unique_texel(tl.0, tl.1), "o={want_o} tl");
            assert_eq!(
                pixel_at(ox + g - 1, oy),
                &unique_texel(tr.0, tr.1),
                "o={want_o} tr"
            );
            assert_eq!(
                pixel_at(ox, oy + r_dim - 1),
                &unique_texel(bl.0, bl.1),
                "o={want_o} bl"
            );
            assert_eq!(
                pixel_at(ox + g - 1, oy + r_dim - 1),
                &unique_texel(br.0, br.1),
                "o={want_o} br"
            );

            for j in 0..64u32 {
                for i in 0..64u32 {
                    let want = if (ox..ox + g).contains(&i) && (oy..oy + r_dim).contains(&j) {
                        let c = i - ox;
                        let r = j - oy;
                        let gc = if fx { g - 1 - c } else { c };
                        let gr = if fy { r_dim - 1 - r } else { r };
                        let (tc, tr_s) = if sw { (gr, gc) } else { (gc, gr) };
                        unique_texel(tc, tr_s)
                    } else {
                        [0, 0, 0, 255]
                    };
                    assert_eq!(pixel_at(i, j), &want, "o={want_o} ({i}, {j})");
                }
            }
        }
    }

    #[test]
    fn zero_angle_short_circuit_at_scale_one_point_five() {
        // Scale-1.5 counterexample: 300x200 at 450x300 pixels, x = 0.333333343f, width = 100.0f.
        let x = 0.333_333_34_f32;
        let y = 20.0_f32;
        let width = 100.0_f32;
        let height = 40.0_f32;
        let step_x = 300.0_f32 / 450.0_f32;
        let px0 = 0.5_f32 * step_x;
        let cx = x + width * 0.5_f32;
        // Confirm the naive round-trip cx + (px0 - cx) would drift below x.
        assert_eq!(px0, x);
        assert!(cx + (px0 - cx) < x);

        let zero_angles = [
            0.0_f32,
            -0.0_f32,
            f32::from_bits(1),
            f32::from_bits(0x007f_ffff),
            f32::from_bits(0x8000_0001),
        ];

        // Draw.rect: every zero/subnormal angle matches upright bit-for-bit.
        let upright_rect = Frame {
            width: 300,
            height: 200,
            background: [0, 0, 0, 255],
            view: ViewConfig::default(),
            draws: vec![draw(Shape::Rect, &[x, y, width, height])],
        };
        let want_rect = render(&upright_rect, 450, 300);
        for a in zero_angles {
            let rotated = Frame {
                draws: vec![draw(Shape::Rect, &[x, y, width, height]).with_angle(a)],
                ..upright_rect.clone()
            };
            let got = render(&rotated, 450, 300);
            assert_eq!(
                got.rgba,
                want_rect.rgba,
                "rect angle bits {:#010x}",
                a.to_bits()
            );
            assert_eq!(
                got.layers,
                want_rect.layers,
                "rect layers bits {:#010x}",
                a.to_bits()
            );
        }

        // Draw.image: 100x40 at scale 1.0 and 50x20 at scale 2.0 match upright bit-for-bit.
        let mut images = HashMap::new();
        images.insert("BIG".to_string(), unique_image(100, 40));
        images.insert("HALF".to_string(), unique_image(50, 20));
        for (name, scale) in [("BIG", 1.0_f32), ("HALF", 2.0_f32)] {
            let iref = Some(image_ref(name, None, false, false));
            let upright_img = Frame {
                width: 300,
                height: 200,
                background: [0, 0, 0, 255],
                view: ViewConfig::default(),
                draws: vec![image_draw(x, y, iref.clone(), scale, WHITE)],
            };
            let want_img = render_with_images(&upright_img, 450, 300, &images);
            for a in zero_angles {
                let rotated = Frame {
                    draws: vec![image_draw(x, y, iref.clone(), scale, WHITE).with_angle(a)],
                    ..upright_img.clone()
                };
                let got = render_with_images(&rotated, 450, 300, &images);
                assert_eq!(
                    got.rgba,
                    want_img.rgba,
                    "image {name} angle bits {:#010x}",
                    a.to_bits()
                );
                assert_eq!(
                    got.layers,
                    want_img.layers,
                    "image {name} layers bits {:#010x}",
                    a.to_bits()
                );
            }
        }
    }

    #[test]
    fn rotated_rect_and_opaque_image_cover_same_pixels_at_binary_scales() {
        let (w, h) = (13u32, 7u32);
        let white_rgba = [255u8, 255, 255, 255].repeat((w * h) as usize);
        let mut images = HashMap::new();
        images.insert("SOLID".to_string(), single_asset(w, h, white_rgba));

        let orientations = [
            turned_image_ref("SOLID", None, false, false, None),
            turned_image_ref("SOLID", None, false, false, Some(Turn::Cw)),
            turned_image_ref("SOLID", None, false, false, Some(Turn::Ccw)),
            turned_image_ref("SOLID", None, true, false, Some(Turn::Cw)),
            turned_image_ref("SOLID", None, true, false, Some(Turn::Ccw)),
        ];
        let angles = [
            0.0_f32,
            0.25,
            -0.5,
            std::f32::consts::FRAC_PI_4,
            std::f32::consts::FRAC_PI_2,
            2.3,
            -3.0,
            1e20,
            f32::from_bits(0x6f79_be45),
        ];

        for scale in [0.5_f32, 1.0, 2.0] {
            for iref in &orientations {
                let (_, _, sw) = iref.orientation();
                let (g, r_dim) = if sw { (h, w) } else { (w, h) };
                let bw = (g as f32) * scale;
                let bh = (r_dim as f32) * scale;
                for &angle in &angles {
                    for pixels in [(320u32, 200u32), (480, 300)] {
                        let (x, y) = (97.3_f32, 61.7_f32);
                        let rect_frame = Frame {
                            width: 320,
                            height: 200,
                            background: [0, 0, 0, 255],
                            view: ViewConfig::default(),
                            draws: vec![draw(Shape::Rect, &[x, y, bw, bh]).with_angle(angle)],
                        };
                        let img_frame = Frame {
                            width: 320,
                            height: 200,
                            background: [0, 0, 0, 255],
                            view: ViewConfig::default(),
                            draws: vec![
                                image_draw(x, y, Some(iref.clone()), scale, WHITE)
                                    .with_angle(angle),
                            ],
                        };
                        let rect_pic = render(&rect_frame, pixels.0, pixels.1);
                        let img_pic = render_with_images(&img_frame, pixels.0, pixels.1, &images);
                        assert_eq!(
                            img_pic.rgba, rect_pic.rgba,
                            "scale={scale} iref={iref:?} angle={angle} pixels={pixels:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn non_finite_angles_cover_nothing() {
        let mut images = HashMap::new();
        images.insert("HERO".to_string(), unique_image(8, 6));
        let bg = [12u8, 34, 56, 255];

        for angle in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let rect = draw(Shape::Rect, &[4.0, 4.0, 12.0, 10.0]).with_angle(angle);
            assert!(
                covered(&rect, (32, 32), (32, 32)).is_empty(),
                "angle={angle}"
            );
            let rect_frame = Frame {
                width: 32,
                height: 32,
                background: bg,
                view: ViewConfig::default(),
                draws: vec![rect],
            };
            let rect_pic = render(&rect_frame, 32, 32);
            assert!(rect_pic.rgba.chunks(4).all(|p| p == bg));
            assert!(rect_pic.layers.iter().all(|&l| l == 0));

            for turn in [None, Some(Turn::Cw)] {
                let img = image_draw(
                    4.0,
                    4.0,
                    Some(turned_image_ref("HERO", None, false, false, turn)),
                    2.0,
                    WHITE,
                )
                .with_angle(angle);
                let img_frame = Frame {
                    width: 32,
                    height: 32,
                    background: bg,
                    view: ViewConfig::default(),
                    draws: vec![img],
                };
                let img_pic = render_with_images(&img_frame, 32, 32, &images);
                assert!(
                    img_pic.rgba.chunks(4).all(|p| p == bg),
                    "angle={angle} turn={turn:?}"
                );
                assert!(img_pic.layers.iter().all(|&l| l == 0));
            }
        }
    }

    #[test]
    fn huge_and_negative_angles() {
        let (w, h) = (13u32, 7u32);
        let mut images = HashMap::new();
        images.insert("BAR".to_string(), unique_image(w, h));
        let (x, y, scale) = (20.0_f32, 20.0_f32, 2.0_f32);
        let (bw, bh) = ((w as f32) * scale, (h as f32) * scale);
        let (cx, cy) = (x + bw * 0.5, y + bh * 0.5);

        for angle in [
            1e20_f32,
            -1e20_f32,
            f32::from_bits(0x6f79_be45),
            f32::from_bits(0x6f79_be45 ^ 0x8000_0000),
            -std::f32::consts::FRAC_PI_2,
            -0.7,
        ] {
            let rect = draw(Shape::Rect, &[x, y, bw, bh]).with_angle(angle);
            let rect_frame = Frame {
                width: 64,
                height: 64,
                background: [0, 0, 0, 255],
                view: ViewConfig::default(),
                draws: vec![rect.clone()],
            };
            let rect_pic = render(&rect_frame, 64, 64);
            let rect_drawn: Vec<(u32, u32)> = (0..64u32)
                .flat_map(|j| (0..64u32).map(move |i| (i, j)))
                .filter(|&(i, j)| {
                    let at = (j * 64 + i) as usize * 4;
                    rect_pic.rgba[at..at + 3] != [0, 0, 0]
                })
                .collect();
            assert!(!rect_drawn.is_empty(), "rect angle={angle}");
            assert_eq!(rect_drawn, covered(&rect, (64, 64), (64, 64)));

            let img = image_draw(
                x,
                y,
                Some(image_ref("BAR", None, false, false)),
                scale,
                WHITE,
            )
            .with_angle(angle);
            let img_frame = Frame {
                width: 64,
                height: 64,
                background: [0, 0, 0, 255],
                view: ViewConfig::default(),
                draws: vec![img],
            };
            let img_pic = render_with_images(&img_frame, 64, 64, &images);
            let (s, cos) = u32_sincosf(angle.to_bits());
            let mut painted = 0usize;
            for j in 0..64u32 {
                let py = j as f32 + 0.5;
                for i in 0..64u32 {
                    let px = i as f32 + 0.5;
                    let (qx, qy) = inverse_rotate(px, py, cx, cy, s, cos);
                    let want = match (texel_index(x, w, scale, qx), texel_index(y, h, scale, qy)) {
                        (Some(c), Some(r)) => {
                            painted += 1;
                            unique_texel(c, r)
                        }
                        _ => [0, 0, 0, 255],
                    };
                    let at = (j * 64 + i) as usize * 4;
                    assert_eq!(&img_pic.rgba[at..at + 4], &want, "angle={angle} ({i}, {j})");
                }
            }
            assert_eq!(painted, rect_drawn.len(), "angle={angle}");
        }
    }

    #[test]
    fn view_headers_states_and_z_are_parsed_and_reset_per_page() {
        let answer = "\
midnight: drive: draws: 2 ticks, 640x400, 3 draws, 0 to 1
midnight: drive:   Window.background = Color(16, 16, 32, 255)
midnight: drive:   View.integer(320, 200)
midnight: drive:   View.letterbox = Color(4, 4, 10, 255)
midnight: drive:   View.filter = Filter::Pixel
midnight: drive:   View.state(layer: 0, camera: Camera2D(x: 160.0, y: 100.0, zoom: 1.5, angle: 0.25))
midnight: drive:   Draw.rect(10.0, 20.0, 30.0, 40.0, Color(255, 0, 0, 255), angle: 0.5, z: -0.0)
midnight: drive:   View.state(layer: 10, camera: screen, filter: Filter::Crisp)
midnight: drive:   Draw.circle(5.0, 6.0, 2.0, Color(0, 255, 0, 255), z: NaN)
midnight: drive: draws from 2: 2 ticks, 640x400, 3 draws, 2 to 2
midnight: drive:   Window.background = Color(16, 16, 32, 255)
midnight: drive:   View.integer(320, 200)
midnight: drive:   View.letterbox = Color(4, 4, 10, 255)
midnight: drive:   View.filter = Filter::Pixel
midnight: drive:   Draw.line(0.0, 0.0, 10.0, 10.0, 1.0, Color(0, 0, 255, 255), z: 5.0)
";
        let frame = parse(answer).unwrap();
        assert_eq!(frame.view.mode, ViewMode::Integer(320, 200));
        assert_eq!(frame.view.letterbox, [4, 4, 10, 255]);
        assert_eq!(frame.view.filter, FilterMode::Pixel);
        assert_eq!(frame.draws.len(), 3);
        assert_eq!(
            frame.draws[0].state,
            ViewState {
                layer: 0,
                camera: Some(Camera {
                    x: 160.0,
                    y: 100.0,
                    zoom: 1.5,
                    angle: 0.25,
                }),
                filter: FilterMode::Pixel,
                light: false,
            }
        );
        assert_eq!(frame.draws[0].angle, Some(0.5));
        assert!(frame.draws[0].z.unwrap() == 0.0 && frame.draws[0].z.unwrap().is_sign_negative());
        assert_eq!(
            frame.draws[1].state,
            ViewState {
                layer: 10,
                camera: None,
                filter: FilterMode::Crisp,
                light: false,
            }
        );
        assert!(frame.draws[1].z.unwrap().is_nan());
        // Page 2 resets state back to frame default (layer 0, screen, Filter::Pixel).
        assert_eq!(
            frame.draws[2].state,
            ViewState {
                layer: 0,
                camera: None,
                filter: FilterMode::Pixel,
                light: false,
            }
        );
        assert_eq!(frame.draws[2].z, Some(5.0));
    }

    #[test]
    fn nan_z_and_degenerate_camera_cover_nothing() {
        let mut nan_draw = draw(Shape::Rect, &[0.0, 0.0, 16.0, 16.0]);
        nan_draw.z = Some(f32::NAN);
        let mut deg_draws = vec![nan_draw];
        for cam in [
            Camera {
                x: 8.0,
                y: 8.0,
                zoom: 0.0,
                angle: 0.0,
            },
            Camera {
                x: 8.0,
                y: 8.0,
                zoom: -2.0,
                angle: 0.0,
            },
            Camera {
                x: f64::NAN,
                y: 8.0,
                zoom: 1.0,
                angle: 0.0,
            },
            Camera {
                x: 8.0,
                y: 8.0,
                zoom: 1.0,
                angle: f64::INFINITY,
            },
        ] {
            let mut d = draw(Shape::Rect, &[0.0, 0.0, 16.0, 16.0]);
            d.state.camera = Some(cam);
            deg_draws.push(d);
        }
        let frame = Frame {
            width: 16,
            height: 16,
            background: [10, 20, 30, 255],
            view: ViewConfig::default(),
            draws: deg_draws,
        };
        let pic = render(&frame, 16, 16);
        assert_eq!(pic.rgba, [10, 20, 30, 255].repeat(256));
    }

    #[test]
    fn view_letterbox_and_scissor_clip_draws() {
        let frame = Frame {
            width: 30,
            height: 25,
            background: [10, 20, 30, 255],
            view: ViewConfig {
                mode: ViewMode::Integer(10, 10),
                letterbox: [1, 2, 3, 255],
                filter: FilterMode::Crisp,
            },
            draws: vec![draw(Shape::Rect, &[-10.0, -10.0, 30.0, 30.0]).with([200, 100, 50, 255])],
        };
        // k = 2 -> vp = 20x20 centered at (5, 2) inside 30x25.
        let pic = render(&frame, 30, 25);
        for j in 0..25u32 {
            for i in 0..30u32 {
                let at = (j * 30 + i) as usize * 4;
                let inside = (5..25).contains(&i) && (2..22).contains(&j);
                let want = if inside {
                    [200, 100, 50, 255]
                } else {
                    [1, 2, 3, 255]
                };
                assert_eq!(&pic.rgba[at..at + 4], &want, "({i}, {j})");
            }
        }
    }

    #[test]
    fn smooth_shapes_and_premultiplied_images_no_dark_halos_or_sheet_bleed() {
        // 2x1 sheet (2 frames of 2x1 each): frame 0 has opaque red next to
        // transparent green (0, 255, 0, 0); frame 1 is opaque bright green.
        let sheet = ImageAsset {
            width: 4,
            height: 1,
            cell_width: 2,
            cell_height: 1,
            columns: 2,
            frames: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 0, // frame 0
                0, 255, 0, 255, 0, 255, 0, 255, // frame 1
            ],
        };
        let mut images = HashMap::new();
        images.insert("S".to_string(), sheet);
        let mut img_draw = image_draw(
            0.0,
            0.0,
            Some(image_ref("S", Some(0), false, false)),
            2.0,
            WHITE,
        );
        img_draw.state.filter = FilterMode::Smooth;
        let frame = Frame {
            width: 4,
            height: 2,
            background: [255, 255, 255, 255],
            view: ViewConfig {
                mode: ViewMode::Window,
                letterbox: [0, 0, 0, 255],
                filter: FilterMode::Smooth,
            },
            draws: vec![img_draw],
        };
        let pic = render_with_images(&frame, 4, 2, &images);
        // Every pixel must have zero green darkening below its blue channel
        // (no dark halo and no green bleed from frame 1 or transparent RGB).
        for px in pic.rgba.chunks_exact(4) {
            assert_eq!(px[0], 255, "red stays 255 over white: {px:?}");
            assert_eq!(px[1], px[2], "no green tint bleed: {px:?}");
        }
        // Aligned upright rect under Filter::Smooth has exact 0 tolerance inside.
        let mut rect = draw(Shape::Rect, &[1.0, 1.0, 2.0, 2.0]).with([10, 20, 30, 255]);
        rect.state.filter = FilterMode::Smooth;
        let rect_frame = Frame {
            width: 4,
            height: 4,
            background: [0, 0, 0, 255],
            view: ViewConfig::default(),
            draws: vec![rect],
        };
        let rect_pic = render(&rect_frame, 4, 4);
        assert!(rect_pic.layers.iter().all(|&l| l == 0));
    }

    #[test]
    fn ellipses_and_tapered_lines_by_hand() {
        // An ellipse whose two radii are equal covers what the circle does
        // where no center is near the rim, and an angle of zero or a
        // subnormal turns it not at all.
        for (x, y, r) in [(20.0, 30.0, 6.0), (64.5, 40.25, 11.0), (8.0, 8.0, 0.5)] {
            let ellipse = draw(Shape::Ellipse, &[x, y, r, r]);
            assert_eq!(at_one(&ellipse), at_one(&draw(Shape::Circle, &[x, y, r])));
            for angle in [0.0, -0.0, f32::from_bits(1), f32::from_bits(0x8000_0001)] {
                assert_eq!(at_one(&ellipse.clone().with_angle(angle)), at_one(&ellipse));
            }
        }
        let wide = draw(Shape::Ellipse, &[50.0, 50.0, 10.0, 3.0]);
        assert!(covers(&wide, 59.5, 50.5) && !covers(&wide, 60.5, 50.5));
        assert!(covers(&wide, 50.5, 52.5) && !covers(&wide, 50.5, 53.5));
        // A quarter turn stands it up, to within a rounding step of the rim.
        let turned = at_one(&wide.clone().with_angle(std::f32::consts::FRAC_PI_2));
        let standing = at_one(&draw(Shape::Ellipse, &[50.0, 50.0, 3.0, 10.0]));
        assert_eq!(turned, standing);

        // Equal widths: the line with round ends.
        let line = draw(Shape::Line, &[10.0, 20.0, 60.0, 20.0, 6.0]);
        let even = draw(Shape::TaperedLine, &[10.0, 20.0, 60.0, 20.0, 6.0, 6.0]);
        assert_eq!(at_one(&even), at_one(&line));
        // One disc inside the other, and both ends at one point: the larger
        // disc.
        let held = draw(Shape::TaperedLine, &[50.0, 50.0, 51.0, 50.0, 20.0, 2.0]);
        assert_eq!(
            at_one(&held),
            at_one(&draw(Shape::Circle, &[50.0, 50.0, 10.0]))
        );
        let point = draw(Shape::TaperedLine, &[30.0, 30.0, 30.0, 30.0, 4.0, 9.0]);
        assert_eq!(
            at_one(&point),
            at_one(&draw(Shape::Circle, &[30.0, 30.0, 4.5]))
        );
        // An end of width zero is a point.
        let sharp = draw(Shape::TaperedLine, &[10.0, 10.0, 40.0, 10.0, 8.0, 0.0]);
        assert!(covers(&sharp, 12.5, 13.5) && !covers(&sharp, 12.5, 14.5));
        assert!(covers(&sharp, 34.5, 10.5) && !covers(&sharp, 37.5, 10.5));
        assert!(!covers(&sharp, 40.5, 10.5));
        // The width goes evenly from one end to the other: half way, the
        // half width is the mean of the two, 3.
        let taper = draw(Shape::TaperedLine, &[0.0, 64.0, 100.0, 64.0, 10.0, 2.0]);
        assert!(covers(&taper, 50.5, 66.5) && !covers(&taper, 50.5, 67.5));
        assert!(covers(&taper, 50.5, 61.5) && !covers(&taper, 50.5, 60.5));
    }

    #[test]
    fn smoothed_ellipses_and_tapered_lines_stay_within_a_pixel() {
        // Under Filter::Smooth a pixel deep inside is covered whole, and
        // one whose center is more than a pixel outside not at all.
        let shapes = [
            draw(Shape::Ellipse, &[40.3, 30.7, 14.0, 5.0]).with_angle(0.7),
            draw(Shape::Ellipse, &[90.0, 30.0, 0.4, 6.0]).with_angle(-1.2),
            draw(Shape::Ellipse, &[20.0, 80.0, 9.0, 9.0]),
            draw(Shape::TaperedLine, &[60.2, 60.9, 120.6, 90.3, 11.0, 2.5]),
            draw(Shape::TaperedLine, &[10.0, 100.0, 50.0, 70.0, 0.3, 0.6]),
            draw(Shape::TaperedLine, &[100.0, 20.0, 102.0, 21.0, 16.0, 3.0]),
            draw(Shape::TaperedLine, &[70.0, 110.0, 70.0, 110.0, 2.0, 7.0]),
        ];
        let inside = |shape: &Draw, x: f32, y: f32| -> bool {
            (0..16).any(|k| {
                let t = k as f32 * std::f32::consts::PI / 8.0;
                [0.0f32, 0.5, 1.0]
                    .iter()
                    .any(|r| covers(shape, x + r * t.cos(), y + r * t.sin()))
            })
        };
        for shape in shapes {
            let mut smooth = shape.clone();
            smooth.state.filter = FilterMode::Smooth;
            let frame = Frame {
                width: 128,
                height: 128,
                background: [0, 0, 0, 255],
                view: ViewConfig::default(),
                draws: vec![smooth],
            };
            let picture = render(&frame, 128, 128);
            let mut whole = 0;
            for j in 0..128u32 {
                for i in 0..128u32 {
                    let at = (j * 128 + i) as usize * 4;
                    let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
                    if picture.rgba[at] != 0 {
                        assert!(inside(&shape, x, y), "{shape:?} at {i}, {j}");
                    }
                    let deep = (0..16).all(|k| {
                        let t = k as f32 * std::f32::consts::PI / 8.0;
                        covers(&shape, x + 1.5 * t.cos(), y + 1.5 * t.sin())
                    });
                    if deep {
                        assert_eq!(
                            (
                                &picture.rgba[at..at + 3],
                                picture.layers[(j * 128 + i) as usize]
                            ),
                            (&[255u8, 255, 255][..], 0),
                            "{shape:?} at {i}, {j}"
                        );
                        whole += 1;
                    }
                }
            }
            let thin = match shape.shape {
                Shape::Ellipse => shape.n[2].min(shape.n[3]) < 1.5,
                _ => shape.n[4].max(shape.n[5]) < 3.0,
            };
            assert!(thin || whole > 0, "{shape:?} has no pixel deep inside");
        }
    }

    /// `tests/run/taper_seam.12am` draws one opaque branch twice under
    /// `Filter::Smooth`: as two triangles sharing a diagonal, which let the
    /// sky show through along it at least a pixel inside the branch, and as
    /// one tapered line, whose every pixel at least a pixel inside it is
    /// the fill color.
    #[test]
    fn a_tapered_line_has_no_seam() {
        let answer =
            std::fs::read_to_string("tests/run/taper_seam.draws").expect("read taper_seam.draws");
        let frame = parse(&answer).expect("a `draws` answer");
        let [first, second, line] = &frame.draws[..] else {
            panic!("three draws")
        };
        assert_eq!(
            (first.shape, second.shape),
            (Shape::Triangle, Shape::Triangle)
        );
        assert_eq!(line.shape, Shape::TaperedLine);
        let picture = render(&frame, frame.width, frame.height);
        let fill = &line.color[..3];
        let at = |i: u32, j: u32| ((j * frame.width + i) * 4) as usize;
        let point = |x: f32, y: f32| (f64::from(x), f64::from(y));
        // The trapezoid a, b, c, d, the first triangle a, b, c and the
        // second a, c, d; how far inside it a point is, in pixels.
        let corners = [
            point(first.n[0], first.n[1]),
            point(first.n[2], first.n[3]),
            point(first.n[4], first.n[5]),
            point(second.n[4], second.n[5]),
        ];
        let cross = |o: (f64, f64), p: (f64, f64), q: (f64, f64)| {
            (p.0 - o.0) * (q.1 - o.1) - (p.1 - o.1) * (q.0 - o.0)
        };
        let turn = cross(corners[0], corners[1], corners[2]).signum();
        let depth = |q: (f64, f64)| -> f64 {
            (0..4)
                .map(|k| {
                    let (u, v) = (corners[k], corners[(k + 1) % 4]);
                    turn * cross(u, v, q) / ((v.0 - u.0).hypot(v.1 - u.1))
                })
                .fold(f64::INFINITY, f64::min)
        };
        let (a, c) = (corners[0], corners[2]);
        let mut seam = 0;
        for j in 0..frame.height {
            for i in 0..frame.width {
                let q = (f64::from(i) + 0.5, f64::from(j) + 0.5);
                let on_diagonal = cross(a, c, q).abs() / (c.0 - a.0).hypot(c.1 - a.1) <= 0.5;
                if depth(q) >= 1.0 && on_diagonal && picture.rgba[at(i, j)..at(i, j) + 3] != *fill {
                    seam += 1;
                }
            }
        }
        assert!(seam > 0, "the triangles leave no seam");

        // How far outside the tapered line a point is, in pixels.
        let (p1, p2) = (point(line.n[0], line.n[1]), point(line.n[2], line.n[3]));
        let (r1, r2) = (f64::from(line.n[4]) * 0.5, f64::from(line.n[5]) * 0.5);
        let h = (p2.0 - p1.0).hypot(p2.1 - p1.1);
        let u = ((p2.0 - p1.0) / h, (p2.1 - p1.1) / h);
        let m = (r1 - r2) / h;
        let k = (1.0 - m * m).sqrt();
        let outside = |q: (f64, f64)| -> f64 {
            let d = (q.0 - p1.0, q.1 - p1.1);
            let lx = (-d.0 * u.1 + d.1 * u.0).abs();
            let ly = d.0 * u.0 + d.1 * u.1;
            let e = ly * k - lx * m;
            if e < 0.0 {
                lx.hypot(ly) - r1
            } else if e > k * h {
                lx.hypot(ly - h) - r2
            } else {
                lx * k + ly * m - r1
            }
        };
        let mut deep = 0;
        for j in 0..frame.height {
            for i in 0..frame.width {
                let q = (f64::from(i) + 0.5, f64::from(j) + 0.5);
                if outside(q) <= -1.0 {
                    assert_eq!(&picture.rgba[at(i, j)..at(i, j) + 3], fill, "at {i}, {j}");
                    deep += 1;
                }
            }
        }
        assert!(deep > 100, "{deep} pixels inside the tapered line");
    }

    #[test]
    fn ellipses_and_tapered_lines_are_read() {
        let frame = parse(
            "draws: 1 tick, 64x48, 4 draws\n  \
             Window.background = Color(0, 0, 0, 255)\n  \
             Draw.ellipse(10.0, 12.5, 4.0, 2.0, Color(1, 2, 3, 255))\n  \
             Draw.ellipse(10.0, 12.5, 4.0, 2.0, Color(1, 2, 3, 255), angle: -0.0, z: 2.0)\n  \
             Draw.line(1.0, 2.0, 3.0, 4.0, 5.0, Color(1, 2, 3, 255), end_width: 0.5)\n  \
             Draw.line(1.0, 2.0, 3.0, 4.0, 5.0, Color(1, 2, 3, 255), end_width: NaN, z: -1.0)\n",
        )
        .unwrap();
        let shapes: Vec<Shape> = frame.draws.iter().map(|d| d.shape).collect();
        assert_eq!(
            shapes,
            [
                Shape::Ellipse,
                Shape::Ellipse,
                Shape::TaperedLine,
                Shape::TaperedLine
            ]
        );
        assert_eq!(frame.draws[0].n, [10.0, 12.5, 4.0, 2.0, 0.0, 0.0]);
        assert_eq!(frame.draws[0].angle, None);
        assert_eq!(frame.draws[1].angle.unwrap().to_bits(), (-0.0f32).to_bits());
        assert_eq!(frame.draws[1].z, Some(2.0));
        assert_eq!(frame.draws[2].n, [1.0, 2.0, 3.0, 4.0, 5.0, 0.5]);
        assert!(frame.draws[3].n[5].is_nan());
        assert_eq!(frame.draws[3].z, Some(-1.0));
        for wrong in [
            "  Draw.ellipse(1.0, 2.0, 3.0, Color(0, 0, 0, 255))",
            "  Draw.circle(1.0, 2.0, 3.0, Color(0, 0, 0, 255), end_width: 1.0)",
            "  Draw.ellipse(1.0, 2.0, 3.0, 4.0, Color(0, 0, 0, 255), end_width: 1.0)",
            "  Draw.line(1.0, 2.0, 3.0, 4.0, 5.0, Color(0, 0, 0, 255), angle: 1.0)",
            "  Draw.line(1.0, 2.0, 3.0, 4.0, 5.0, Color(0, 0, 0, 255), end_width: 1.0, end_width: 2.0)",
        ] {
            let answer = format!(
                "draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n{wrong}\n"
            );
            assert!(parse(&answer).is_err(), "{wrong}");
        }
    }

    fn gradient(shape: Shape, numbers: &[f32], way: Way, from: [u8; 4], to: [u8; 4]) -> Draw {
        Draw {
            color: from,
            gradient: Some(Gradient { way, to }),
            ..draw(shape, numbers)
        }
    }

    /// `t` quantized as "The exact paint" does.
    fn tq(t: f32) -> u32 {
        (lim(t) * 65536.0) as u32
    }

    #[test]
    fn gradients_are_read() {
        let frame = parse(
            "draws: 1 tick, 64x48, 3 draws\n  \
             Window.background = Color(0, 0, 0, 255)\n  \
             Draw.rect(1.0, 2.0, 3.0, 4.0, Gradient.down(Color(1, 2, 3, 255), Color(4, 5, 6, 7)), angle: 0.5)\n  \
             Draw.line(1.0, 2.0, 3.0, 4.0, 5.0, Gradient.out(Color(1, 2, 3, 255), Color(0, 0, 0, 0)), end_width: 0.5, z: 1.0)\n  \
             Draw.triangle(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, Gradient.right(Color(9, 9, 9, 9), Color(8, 8, 8, 8)))\n",
        )
        .unwrap();
        let d = &frame.draws;
        assert_eq!(
            (d[0].color, d[0].gradient, d[0].angle),
            (
                [1, 2, 3, 255],
                Some(Gradient {
                    way: Way::Down,
                    to: [4, 5, 6, 7]
                }),
                Some(0.5)
            )
        );
        assert_eq!(d[1].shape, Shape::TaperedLine);
        assert_eq!(d[1].n, [1.0, 2.0, 3.0, 4.0, 5.0, 0.5]);
        assert_eq!(d[1].gradient.unwrap().way, Way::Out);
        assert_eq!(d[1].z, Some(1.0));
        assert_eq!(
            d[2].gradient.unwrap(),
            Gradient {
                way: Way::Right,
                to: [8, 8, 8, 8]
            }
        );
        for wrong in [
            "  Draw.rect(1.0, 2.0, 3.0, 4.0, Gradient.up(Color(1, 2, 3, 255), Color(4, 5, 6, 7)))",
            "  Draw.rect(1.0, 2.0, 3.0, 4.0, Gradient.down(Color(1, 2, 3, 255)))",
            "  Draw.text(1.0, 2.0, \"a\", 12.0, Gradient.down(Color(1, 2, 3, 255), Color(4, 5, 6, 7)))",
        ] {
            let answer = format!(
                "draws: 1 tick, 2x2, 1 draw\n  Window.background = Color(0, 0, 0, 255)\n{wrong}\n"
            );
            assert!(parse(&answer).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_dither_is_the_bayer_matrix() {
        let first_row: Vec<u32> = (0..8).map(|i| bayer(i, 0)).collect();
        assert_eq!(first_row, [0, 32, 8, 40, 2, 34, 10, 42]);
        for (bx, by) in [(0, 0), (8, 0), (16, 24), (1000, 504)] {
            let mut seen = [false; 64];
            for j in by..by + 8 {
                for i in bx..bx + 8 {
                    let m = bayer(i, j) as usize;
                    assert!(!seen[m], "{m} twice in the block at {bx}, {by}");
                    seen[m] = true;
                }
            }
            assert!(seen.iter().all(|&s| s));
        }
        // The thresholds run from 512 to 65,024 with a mean of 32,768.
        let sum: u32 = (0..8)
            .flat_map(|j| (0..8).map(move |i| bayer(i, j) * 1024 + 512))
            .sum();
        assert_eq!(sum / 64, 32768);
    }

    #[test]
    fn the_paint_of_a_gradient_by_hand() {
        // Opaque, half way: every byte exact whatever the threshold.
        let c0 = [10, 20, 30, 255];
        let c1 = [250, 120, 0, 255];
        for (i, j) in [(0, 0), (1, 0), (5, 3), (7, 7)] {
            assert_eq!(gradient_bytes(0.5, c0, c1, i, j), [130, 70, 15, 255]);
        }
        // Translucent at a quarter: A = 5,734,400 (87.5 * 65536), red
        // 171.43, blue 28.57, alpha 87.5, stored by the pixel's threshold.
        let c0 = [200, 0, 0, 100];
        let c1 = [0, 0, 200, 50];
        assert_eq!(tq(0.25), 16384);
        assert_eq!(gradient_bytes(0.25, c0, c1, 0, 0), [171, 0, 28, 87]);
        assert_eq!(gradient_bytes(0.25, c0, c1, 1, 0), [171, 0, 29, 88]);
        // M = 37 is the first that rounds red up, 27 blue, 32 alpha.
        let at = |m: u32| {
            (0..8)
                .flat_map(|j| (0..8).map(move |i| (i, j)))
                .find(|&(i, j)| bayer(i, j) == m)
                .unwrap()
        };
        for (m, want) in [
            (26, [171, 0, 28, 87]),
            (27, [171, 0, 29, 87]),
            (31, [171, 0, 29, 87]),
            (32, [171, 0, 29, 88]),
            (36, [171, 0, 29, 88]),
            (37, [172, 0, 29, 88]),
        ] {
            let (i, j) = at(m);
            assert_eq!(gradient_bytes(0.25, c0, c1, i, j), want, "M = {m}");
        }
        // An opaque eighth of the way from black to white: red is
        // 255 * 8192 / 65536 = 31.875, 31 below M = 8 and 32 from it.
        let black = [0, 0, 0, 255];
        let white = [255, 255, 255, 255];
        assert_eq!(gradient_bytes(0.125, black, white, 0, 0), [31, 31, 31, 255]);
        assert_eq!(gradient_bytes(0.125, black, white, 2, 0), [32, 32, 32, 255]);
    }

    #[test]
    fn the_box_of_each_shape_by_hand() {
        let (a, b) = ([0, 0, 0, 255], [255, 255, 255, 255]);
        // A rectangle's box is its own: down at the first row is 1/8.
        let rect = gradient(Shape::Rect, &[0.0, 0.0, 10.0, 4.0], Way::Down, a, b);
        assert_eq!(gradient_t(&rect, Way::Down, 3.5, 0.5), 0.125);
        assert_eq!(gradient_t(&rect, Way::Right, 7.5, 0.5), 0.75);
        // Its corners take the second color of `out`.
        assert!(gradient_t(&rect, Way::Out, 9.5, 3.5) > 1.0);
        let out = gradient(Shape::Rect, &[0.0, 0.0, 10.0, 4.0], Way::Out, a, b);
        assert_eq!(paint(&out, 9.5, 3.5, 9, 3), b);
        // A circle's: half way out.
        let circle = gradient(Shape::Circle, &[10.5, 10.5, 8.0], Way::Out, a, b);
        assert_eq!(gradient_t(&circle, Way::Out, 14.5, 10.5), 0.5);
        assert_eq!(tq(gradient_t(&circle, Way::Out, 14.5, 10.5)), 32768);
        // An ellipse's: 1.5 down of a half height of 4.
        let ellipse = gradient(Shape::Ellipse, &[10.0, 10.0, 8.0, 4.0], Way::Down, a, b);
        assert_eq!(gradient_t(&ellipse, Way::Down, 10.5, 11.5), 0.6875);
        // A triangle's box is its upright bounding box: 0 to 8 across.
        let triangle = gradient(
            Shape::Triangle,
            &[0.0, 0.0, 8.0, 2.0, 2.0, 4.0],
            Way::Right,
            a,
            b,
        );
        assert_eq!(gradient_t(&triangle, Way::Right, 6.5, 1.5), 0.8125);
        assert_eq!(gradient_t(&triangle, Way::Down, 6.5, 1.5), 0.375);
        // A line's: along it from its first end, across it from its left.
        let line = gradient(Shape::Line, &[0.0, 0.0, 8.0, 0.0, 4.0], Way::Right, a, b);
        assert_eq!(gradient_t(&line, Way::Right, 2.5, 1.5), 0.3125);
        assert_eq!(tq(0.3125), 20480);
        assert_eq!(gradient_t(&line, Way::Down, 2.5, 1.5), 0.875);
        assert_eq!(gradient_t(&line, Way::Out, 2.5, -1.5), 0.75);
        // Past an end, its position is that end's.
        assert_eq!(gradient_t(&line, Way::Right, -1.5, 0.5), 0.0);
        assert_eq!(gradient_t(&line, Way::Right, 9.5, 0.5), 1.0);
        // A tapered line: the half width goes from 2 to 0.
        let tapered = gradient(
            Shape::TaperedLine,
            &[0.5, 0.5, 8.5, 0.5, 4.0, 0.0],
            Way::Out,
            a,
            b,
        );
        let t = gradient_t(&tapered, Way::Out, 3.0, 1.0);
        assert_eq!(tq(t), (0.5f64 / 1.375 * 65536.0).floor() as u32);
        // At its tip `t` is 0 / 0, a NaN, and the first color is painted.
        assert!(gradient_t(&tapered, Way::Out, 8.5, 0.5).is_nan());
        assert_eq!(paint(&tapered, 8.5, 0.5, 8, 0), a);
        // A line whose squared length counts as zero though its ends differ
        // takes the circle's rule around its first end, with the larger
        // half width.
        let tiny = gradient(
            Shape::TaperedLine,
            &[1.0e-30, 0.0, 3.0e-30, 0.0, 4.0, 10.0],
            Way::Right,
            a,
            b,
        );
        assert_eq!(gradient_t(&tiny, Way::Right, 2.5, 0.5), 0.75);
        assert_eq!(tq(0.75), 49152);
        // A rectangle of subnormal width: its half size counts as zero, so
        // `t` is infinite or NaN and paints one of the two colors.
        let thin = gradient(Shape::Rect, &[0.0, 0.0, 1.0e-40, 4.0], Way::Right, a, b);
        assert!(!gradient_t(&thin, Way::Right, 0.5, 0.5).is_finite());
        assert!([a, b].contains(&paint(&thin, 0.5, 0.5, 0, 0)));
    }

    #[test]
    fn stops_paint_their_colors() {
        let ts = [
            0.0,
            1.0e-6,
            0.1,
            0.333,
            0.5,
            0.75,
            0.9999,
            1.0,
            f32::NAN,
            -3.0,
            7.0,
        ];
        for c in [
            [37, 99, 201, 77],
            [0, 0, 0, 255],
            [255, 255, 255, 1],
            [12, 34, 56, 255],
        ] {
            for &t in &ts {
                for j in 0..8 {
                    for i in 0..8 {
                        // Equal stops paint their color.
                        assert_eq!(gradient_bytes(t, c, c, i, j), c, "{t} {i} {j}");
                        // A clear stop adds no color, only less alpha.
                        let mut clear = c;
                        clear[3] = 0;
                        assert_eq!(
                            gradient_bytes(t, c, clear, i, j),
                            gradient_bytes(t, c, [0, 0, 0, 0], i, j)
                        );
                    }
                }
            }
        }
        // The ends are the stops; a clear stop paints nothing.
        let (c0, c1) = ([200, 10, 30, 90], [5, 250, 60, 255]);
        for j in 0..8 {
            for i in 0..8 {
                assert_eq!(gradient_bytes(0.0, c0, c1, i, j), c0);
                assert_eq!(gradient_bytes(1.0, c0, c1, i, j), c1);
                assert_eq!(gradient_bytes(f32::NAN, c0, c1, i, j), c0);
                assert_eq!(gradient_bytes(1.0, c0, [9, 9, 9, 0], i, j), [0; 4]);
            }
        }
        // A solid draw paints its color: nothing is dithered.
        let solid = draw(Shape::Rect, &[0.0, 0.0, 4.0, 4.0]).with([1, 2, 3, 128]);
        for (i, j) in [(0, 0), (1, 0), (3, 3)] {
            assert_eq!(
                paint(&solid, i as f32 + 0.5, j as f32 + 0.5, i, j),
                [1, 2, 3, 128]
            );
        }
    }

    #[test]
    fn an_opaque_gradient_resets_the_tolerance() {
        let frame = Frame {
            width: 8,
            height: 4,
            background: [0, 0, 0, 255],
            view: ViewConfig::default(),
            draws: vec![
                draw(Shape::Rect, &[0.0, 0.0, 8.0, 4.0]).with([255, 0, 0, 100]),
                gradient(
                    Shape::Rect,
                    &[0.0, 0.0, 8.0, 2.0],
                    Way::Right,
                    [0, 0, 0, 255],
                    [255, 255, 255, 255],
                ),
                gradient(
                    Shape::Rect,
                    &[0.0, 2.0, 8.0, 2.0],
                    Way::Right,
                    [0, 0, 0, 200],
                    [255, 255, 255, 0],
                ),
            ],
        };
        let picture = render(&frame, 8, 4);
        assert!(picture.layers[..16].iter().all(|&layers| layers == 0));
        assert!(picture.layers[16..].iter().all(|&layers| layers >= 1));
    }

    /// `docs/srgb.md` holds, for each byte, the 32-bit float nearest to the
    /// sRGB transfer function computed at 64 bits, each above the last.
    #[test]
    fn the_decode_table_is_the_formula() {
        let table = srgb();
        for (k, &d) in table.iter().enumerate() {
            let s = k as f64 / 255.0;
            let linear = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
            assert_eq!(d.to_bits(), (linear as f32).to_bits(), "D[{k}]");
            if k > 0 {
                assert!(table[k - 1] < d, "D[{k}]");
            }
        }
        assert_eq!((table[0], table[255]), (0.0, 1.0));
        assert!(read_srgb("  0 0x00000000 0\n").is_err());
        assert!(
            read_srgb(
                &include_str!("../../docs/srgb.md").replace("0x3f800000 1", "0x3f800000 0.5")
            )
            .is_err()
        );
    }

    /// The encode rule: no light keeps every byte, a light of 1 or more
    /// gives 255, and half a byte step of light over a solid byte gives the
    /// higher byte at exactly 32 pixels of each 8 by 8 block.
    #[test]
    fn the_encode_rule_by_hand() {
        let table = srgb();
        for d in 0..=255u8 {
            for m in 0..64 {
                assert_eq!(enc(d, 0.0, m), d, "{d} at {m}");
                assert_eq!(enc(d, 1.0, m), 255);
                assert_eq!(enc(d, 2.5, m), 255);
            }
        }
        for d in [0u8, 1, 17, 100, 128, 200, 254] {
            let step = table[usize::from(d) + 1] - table[usize::from(d)];
            let half = step * 0.5;
            for (bx, by) in [(0, 0), (8, 16)] {
                let higher = (by..by + 8)
                    .flat_map(|j| (bx..bx + 8).map(move |i| (i, j)))
                    .filter(|&(i, j)| enc(d, half, bayer(i, j)) == d + 1)
                    .count();
                assert_eq!(higher, 32, "{d}");
            }
            // Every byte is d or d + 1.
            assert!((0..64).all(|m| enc(d, half, m) == d || enc(d, half, m) == d + 1));
        }
        // A quarter of white over black is the byte whose light is
        // nearest above or below it.
        let quarter = (0..64).map(|m| enc(0, 0.25, m)).collect::<Vec<_>>();
        assert!(quarter.iter().all(|&b| b == 136 || b == 137), "{quarter:?}");
    }

    /// What a light draw adds, by hand: `D[r] * ((a * cov) * (1 / 255))`.
    #[test]
    fn the_light_of_a_draw_by_hand() {
        let d = srgb();
        assert_eq!(light_of([255, 255, 255, 255], 1.0), [1.0, 1.0, 1.0]);
        assert_eq!(light_of([255, 0, 128, 0], 1.0), [0.0, 0.0, 0.0]);
        let w = (128.0f32 * 0.5) * (1.0f32 / 255.0);
        assert_eq!(
            light_of([10, 20, 30, 128], 0.5),
            [d[10] * w, d[20] * w, d[30] * w]
        );
        assert_eq!((1.0f32 / 255.0).to_bits(), 0x3b80_8081);
    }

    /// A light draw changes no pixel it does not cover and adds no
    /// tolerance there; where it covers, its light lands at the end of its
    /// layer, on the draws after it in the layer, with one unit of
    /// tolerance, and an opaque draw of a later layer resets it.
    #[test]
    fn light_lands_at_the_end_of_its_layer() {
        let lit = ViewState {
            light: true,
            ..ViewState::default()
        };
        let mut lamp = draw(Shape::Rect, &[0.0, 0.0, 4.0, 2.0]).with([255, 255, 255, 64]);
        lamp.state = lit;
        let mut later = draw(Shape::Rect, &[2.0, 0.0, 2.0, 4.0]).with([10, 20, 30, 255]);
        later.state.layer = 0;
        let mut top = draw(Shape::Rect, &[3.0, 0.0, 1.0, 4.0]).with([200, 0, 0, 255]);
        top.state.layer = 1;
        let frame = Frame {
            width: 4,
            height: 4,
            background: [0, 0, 0, 255],
            view: ViewConfig::default(),
            draws: vec![lamp, later, top],
        };
        let picture = render(&frame, 4, 4);
        let at = |i: usize, j: usize| &picture.rgba[(j * 4 + i) * 4..(j * 4 + i) * 4 + 3];
        let tol = |i: usize, j: usize| picture.layers[j * 4 + i];
        // Lit black at (0, 0): a quarter of white, about byte 137.
        assert!(
            at(0, 0).iter().all(|b| (136..=138).contains(b)),
            "{:?}",
            at(0, 0)
        );
        assert_eq!(tol(0, 0), 1);
        // The opaque draw after the light in the same layer is lit too.
        assert!(at(2, 0).iter().zip([10, 20, 30]).all(|(&b, c)| b > c));
        assert_eq!(tol(2, 0), 1);
        // Below the light: the opaque draw, exactly, no tolerance.
        assert_eq!(at(2, 3), [10, 20, 30]);
        assert_eq!(tol(2, 3), 0);
        assert_eq!(at(0, 3), [0, 0, 0]);
        assert_eq!(tol(0, 3), 0);
        // The opaque draw of the next layer lies on the light.
        assert_eq!(at(3, 0), [200, 0, 0]);
        assert_eq!(tol(3, 0), 0);
    }

    /// The strict coverage of a light draw is the coverage of the same
    /// shape laid over: the same formulas, rounded on their own.
    #[test]
    fn strict_light_coverage_is_the_smoothed_coverage() {
        let frame = Frame {
            width: 64,
            height: 48,
            ..Frame::default()
        };
        let turned = ViewState {
            camera: Some(Camera {
                x: 30.0,
                y: 20.0,
                zoom: 1.3,
                angle: 0.4,
            }),
            filter: FilterMode::Smooth,
            ..ViewState::default()
        };
        let flat = ViewState {
            filter: FilterMode::Smooth,
            ..ViewState::default()
        };
        let shapes = [
            draw(Shape::Rect, &[3.25, 4.5, 20.0, 11.0]),
            draw(Shape::Rect, &[30.0, 10.0, 16.0, 9.0]).with_angle(0.6),
            draw(Shape::Circle, &[20.0, 30.0, 9.5]),
            draw(Shape::Line, &[2.0, 40.0, 60.0, 30.0, 3.5]),
            draw(Shape::Triangle, &[40.0, 40.0, 60.0, 20.0, 50.0, 46.0]),
            draw(Shape::Ellipse, &[44.0, 12.0, 12.0, 5.0]).with_angle(-0.9),
            draw(Shape::Ellipse, &[10.0, 12.0, 0.3, 7.0]),
            draw(Shape::TaperedLine, &[5.0, 5.0, 55.0, 44.0, 9.0, 2.0]),
            draw(Shape::TaperedLine, &[30.0, 24.0, 31.0, 25.0, 12.0, 3.0]),
        ];
        let vp = compute_viewport(ViewMode::Window, 64, 48, 80, 60);
        for state in [flat, turned] {
            let u = Uniform2D::new(&frame, 80, 60, &vp, &state);
            for shape in &shapes {
                for j in 0..60 {
                    for i in 0..80 {
                        let p = (i as f32 + 0.5, j as f32 + 0.5);
                        let c = u.inv_pt_crisp(p.0, p.1);
                        let strict = light_smooth_cov(shape, &u, p, c);
                        let plain = smooth_shape_cov(shape, &u, p, u.inv_pt_smooth(p.0, p.1));
                        assert!(
                            (strict - plain).abs() <= 1e-5,
                            "{:?} at {i}, {j}: {strict} and {plain}",
                            shape.shape
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn light_states_are_read() {
        let answer = "draws: 1 tick, 64x48, 3 draws
  Window.background = Color(0, 0, 0, 255)
  View.filter = Filter::Smooth
  View.state(layer: 1, blend: Blend::Add)
  Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))
  View.state(layer: 1, filter: Filter::Crisp, blend: Blend::Add)
  Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))
  View.state(layer: 2, filter: Filter::Smooth, blend: Blend::Over)
  Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))
";
        let frame = parse(answer).unwrap();
        let states: Vec<(i64, FilterMode, bool)> = frame
            .draws
            .iter()
            .map(|d| (d.state.layer, d.state.filter, d.state.light))
            .collect();
        assert_eq!(
            states,
            [
                (1, FilterMode::Smooth, true),
                (1, FilterMode::Crisp, true),
                (2, FilterMode::Smooth, false)
            ]
        );
        assert!(parse(&answer.replace("Blend::Over", "Blend::Multiply")).is_err());
    }

    impl Draw {
        fn with(self, color: [u8; 4]) -> Draw {
            Draw { color, ..self }
        }

        fn with_angle(self, angle: f32) -> Draw {
            Draw {
                angle: Some(angle),
                ..self
            }
        }
    }
}
