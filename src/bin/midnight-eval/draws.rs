//! The answers of the command `draws`, read and compared.

use std::collections::HashMap;

use crate::json::Map;
use crate::obj;
use crate::text;

/// What a driven program puts before each answer on standard error.
pub const SAID: &str = "midnight: drive: ";

/// The count of numbers of each shape, by its statement's name.
fn numbers_of(kind: &str) -> Option<usize> {
    match kind {
        "rect" => Some(4),
        "circle" => Some(3),
        "line" => Some(5),
        "triangle" => Some(6),
        "ellipse" => Some(4),
        _ => None,
    }
}

/// What a line of a `draws` answer draws: a shape read from its numbers
/// (a tapered line's `end_width` last among them) and its color, or a
/// gradient's first color with the gradient's direction and second color
/// in `paint`, an image draw read from its numbers and image value, or any
/// other line, `Draw.text` among them, as it is written.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Shape {
    Draw {
        kind: String,
        numbers: Vec<u32>,
        color: [u32; 4],
        paint: Option<(String, [u32; 4])>,
        angle: Option<u32>,
        z: Option<u32>,
    },
    Image {
        image: String,
        numbers: Vec<u32>,
        color: [u32; 4],
        angle: Option<u32>,
        z: Option<u32>,
    },
    Other(String),
}

impl Shape {
    fn kind(&self) -> &str {
        match self {
            Shape::Draw { kind, .. } => kind,
            Shape::Image { .. } => "image",
            Shape::Other(_) => "other",
        }
    }
}

/// One answer: its frame (tick, size, background bytes), its shapes, the
/// shapes' lines as printed, and its first two lines.
#[derive(Clone, Debug)]
pub struct Answer {
    pub frame: (i64, String, Option<[u32; 4]>),
    pub view_header: Vec<String>,
    pub shapes: Vec<Shape>,
    pub lines: Vec<String>,
    pub header: Vec<String>,
}

/// The rest of a `draws` answer header after `draws: ` or `draws from N: `.
pub fn after_draws_prefix(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("draws: ") {
        return Some(rest);
    }
    let rest = line.strip_prefix("draws from ")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    rest[digits..].strip_prefix(": ")
}

/// The lines of every `draws` answer in a program's standard error, with
/// `midnight: drive: ` removed: each answer's first line and the lines
/// after it that go on with two spaces.
pub fn answers_text(stderr: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    let more = format!("{SAID}  ");
    for line in text::lines(stderr) {
        let line = text::chomp(line);
        if line
            .strip_prefix(SAID)
            .and_then(after_draws_prefix)
            .is_some()
        {
            inside = true;
        } else if !(inside && line.starts_with(&more)) {
            inside = false;
            continue;
        }
        out.push_str(&line[SAID.len()..]);
        out.push('\n');
    }
    out
}

/// A 32-bit float's bits from the text a draw prints it as: `NaN`,
/// `Infinity`, `-Infinity` or a decimal number; None for anything else.
pub fn bits(text: &str) -> Option<u32> {
    let t = text::strip(text);
    let decimal = t
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b));
    let x: f64 = match t {
        "NaN" => return Some(0x7fc0_0000),
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ if decimal => t.parse().ok()?,
        _ => return None,
    };
    Some((x as f32).to_bits())
}

fn byte_number(s: &str) -> Option<u32> {
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// The four numbers of `Color(a, b, c, d)`.
fn color(s: &str) -> Option<[u32; 4]> {
    let inner = s.strip_prefix("Color(")?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(", ").collect();
    if parts.len() != 4 {
        return None;
    }
    let mut out = [0; 4];
    for (o, p) in out.iter_mut().zip(parts) {
        *o = byte_number(p)?;
    }
    Some(out)
}

/// Whether `s` is a valid image value as `draws` prints it: `Image()`, or
/// `NAME`, optional `[frame]`, and canonical flip/quarter-turn suffixes.
fn is_image(s: &str) -> bool {
    if s == "Image()" {
        return true;
    }
    let bytes = s.as_bytes();
    if bytes.first().is_none_or(|b| !b.is_ascii_uppercase()) {
        return false;
    }
    let name_len = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count();
    let mut rest = &s[name_len..];
    if let Some(after_open) = rest.strip_prefix('[') {
        let digits = after_open.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return false;
        }
        let Some(after_close) = after_open[digits..].strip_prefix(']') else {
            return false;
        };
        rest = after_close;
    }
    matches!(
        rest,
        "" | ".flip_x"
            | ".flip_y"
            | ".flip_x.flip_y"
            | ".turn_cw"
            | ".turn_ccw"
            | ".flip_x.turn_cw"
            | ".flip_x.turn_ccw"
    )
}

/// What a line of a `draws` answer draws.
pub fn shape(line: &str) -> Shape {
    let t = text::strip(line);
    let other = || Shape::Other(t.to_string());
    let Some(rest) = t.strip_prefix("Draw.") else {
        return other();
    };
    let Some(open) = rest.find('(') else {
        return other();
    };
    let kind = &rest[..open];
    let want = numbers_of(kind);
    if want.is_none() && kind != "image" {
        return other();
    }
    let Some(args) = rest[open + 1..].strip_suffix(')') else {
        return other();
    };
    let Some(mut at) = args.rfind("Color(") else {
        return other();
    };
    // The first color of a gradient, `Gradient.WAY(Color(…), Color(…))`.
    if let Some(start) = args[..at].rfind("Gradient.")
        && let Some((way, first)) = args[start + 9..at].split_once("(Color(")
        && matches!(way, "down" | "right" | "out")
        && first.ends_with("), ")
        && !first[..first.len() - 3].contains(')')
    {
        at = start;
    }
    let (before_z, z) = if let Some((head, z_part)) = args[at..].split_once(", z: ") {
        let Some(zv) = bits(z_part) else {
            return other();
        };
        (head, Some(zv))
    } else {
        (&args[at..], None)
    };
    let (color_str, angle) = if let Some((c_part, a_part)) = before_z.split_once(", angle: ") {
        if !matches!(kind, "rect" | "image" | "ellipse") {
            return other();
        }
        let Some(a) = bits(a_part) else {
            return other();
        };
        (c_part, Some(a))
    } else {
        (before_z, None)
    };
    let (color_str, end_width) =
        if let Some((c_part, w_part)) = color_str.split_once(", end_width: ") {
            if kind != "line" {
                return other();
            }
            let Some(w) = bits(w_part) else {
                return other();
            };
            (c_part, Some(w))
        } else {
            (color_str, None)
        };
    let (c, paint) = match color_str.strip_prefix("Gradient.") {
        Some(gradient) => {
            let Some((way, colors)) = gradient.split_once('(') else {
                return other();
            };
            let pair = colors
                .strip_suffix(')')
                .and_then(|colors| colors.split_once("), "))
                .and_then(|(first, second)| Some((color(&format!("{first})"))?, color(second)?)));
            match pair {
                Some((first, second))
                    if matches!(way, "down" | "right" | "out") && kind != "image" =>
                {
                    (first, Some((way.to_string(), second)))
                }
                _ => return other(),
            }
        }
        None => match color(color_str) {
            Some(c) => (c, None),
            None => return other(),
        },
    };
    let prefix = &args[..at];
    if !prefix.is_empty() && !prefix.ends_with(", ") {
        return other();
    }
    let items: Vec<&str> = if prefix.is_empty() {
        Vec::new()
    } else {
        prefix[..prefix.len() - 2].split(", ").collect()
    };
    if items.iter().any(|i| i.is_empty() || i.contains(',')) {
        return other();
    }
    if kind == "image" {
        if paint.is_some() || items.len() != 4 || !is_image(items[2]) {
            return other();
        }
        let (Some(x), Some(y), Some(scale)) = (bits(items[0]), bits(items[1]), bits(items[3]))
        else {
            return other();
        };
        return Shape::Image {
            image: items[2].to_string(),
            numbers: vec![x, y, scale],
            color: c,
            angle,
            z,
        };
    }
    let want = want.expect("checked above");
    let numbers: Option<Vec<u32>> = items.iter().map(|n| bits(n)).collect();
    match numbers {
        Some(numbers) if numbers.len() == want => Shape::Draw {
            kind: kind.to_string(),
            numbers: numbers.into_iter().chain(end_width).collect(),
            color: c,
            paint,
            angle,
            z,
        },
        _ => other(),
    }
}

/// `draws: N tick(s), SIZE, N draw(s)` (or `draws from K: ...`): the tick and the size.
fn header(line: &str) -> Option<(i64, String)> {
    let rest = after_draws_prefix(line)?;
    let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 {
        return None;
    }
    let tick: i64 = rest[..n].parse().ok()?;
    let rest = &rest[n..];
    let rest = rest
        .strip_prefix(" ticks, ")
        .or_else(|| rest.strip_prefix(" tick, "))?;
    let comma = rest.find(", ")?;
    let size = &rest[..comma];
    if size.is_empty() || size.chars().any(text::is_space) {
        return None;
    }
    let rest = &rest[comma + 2..];
    let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 {
        return None;
    }
    match &rest[n..] {
        " draws" | " draw" => Some((tick, size.to_string())),
        _ => None,
    }
}

/// Each answer of a text of `draws` answers.
pub fn parse(text: &str) -> Vec<Answer> {
    let mut answers: Vec<Answer> = Vec::new();
    for line in text::lines(text) {
        let line = text::chomp(line);
        if let Some((tick, size)) = header(line) {
            answers.push(Answer {
                frame: (tick, size, None),
                view_header: Vec::new(),
                shapes: Vec::new(),
                lines: Vec::new(),
                header: vec![line.to_string()],
            });
            continue;
        }
        let Some(last) = answers.last_mut() else {
            continue;
        };
        let stripped = text::strip(line);
        let background = stripped
            .strip_prefix("Window.background = ")
            .and_then(color);
        if last.header.len() == 1
            && let Some(b) = background
        {
            last.frame.2 = Some(b);
            last.header.push(line.to_string());
        } else if last.shapes.is_empty()
            && last.header.len() >= 2
            && (stripped.starts_with("View.fit(")
                || stripped.starts_with("View.integer(")
                || stripped.starts_with("View.expand(")
                || stripped.starts_with("View.letterbox = ")
                || stripped.starts_with("View.filter = "))
        {
            last.view_header.push(stripped.to_string());
            last.header.push(line.to_string());
        } else {
            last.shapes.push(shape(line));
            last.lines.push(stripped.to_string());
        }
    }
    answers
}

/// Where answers first differ: its answer (from 1), how (`answers`,
/// `frame`, `missing`, `extra`, `order`, `differs`, `cut`), and the lines
/// got and wanted.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub answer: Option<usize>,
    pub how: String,
    pub got: Option<String>,
    pub want: Option<String>,
}

impl Difference {
    /// As a results file records it.
    pub fn to_json(&self) -> Map {
        if self.how == "answers" || self.how == "frame" || self.how == "cut" {
            obj! {
                "answer" => self.answer,
                "how" => self.how.as_str(),
                "got" => self.got.clone(),
                "want" => self.want.clone(),
            }
        } else {
            obj! {
                "how" => self.how.as_str(),
                "got" => self.got.clone(),
                "want" => self.want.clone(),
                "answer" => self.answer,
            }
        }
    }
}

/// Where the answers got first differ from those wanted, or None when they
/// are equal. any: each answer's shapes compared as a set with counts.
pub fn difference(got: &[Answer], want: &[Answer], any: bool) -> Option<Difference> {
    for i in 0..got.len().max(want.len()) {
        let (g, w) = match (got.get(i), want.get(i)) {
            (Some(g), Some(w)) => (g, w),
            (g, w) => {
                return Some(Difference {
                    answer: Some(i + 1),
                    how: "answers".to_string(),
                    got: g.map(|a| a.header[0].clone()),
                    want: w.map(|a| a.header[0].clone()),
                });
            }
        };
        if g.frame != w.frame || g.view_header != w.view_header {
            return Some(Difference {
                answer: Some(i + 1),
                how: "frame".to_string(),
                got: Some(g.header.join(" / ")),
                want: Some(w.header.join(" / ")),
            });
        }
        let d = if any {
            set_difference(g, w)
        } else {
            list_difference(g, w)
        };
        if let Some(mut d) = d {
            d.answer = Some(i + 1);
            return Some(d);
        }
    }
    None
}

fn at(how: &str, g: &Answer, gi: Option<usize>, w: &Answer, wi: Option<usize>) -> Difference {
    Difference {
        answer: None,
        how: how.to_string(),
        got: gi.map(|i| g.lines[i].clone()),
        want: wi.map(|i| w.lines[i].clone()),
    }
}

fn list_difference(g: &Answer, w: &Answer) -> Option<Difference> {
    let gs = &g.shapes;
    let ws = &w.shapes;
    let k = (0..gs.len().max(ws.len())).find(|&j| gs.get(j) != ws.get(j))?;
    let mut sg = gs.clone();
    let mut sw = ws.clone();
    sg.sort();
    sw.sort();
    if gs.len() == ws.len() && sg == sw {
        Some(at("order", g, Some(k), w, Some(k)))
    } else if k >= gs.len() || gs.get(k..) == ws.get(k + 1..) {
        Some(at("missing", g, None, w, Some(k)))
    } else if k >= ws.len() || gs.get(k + 1..) == ws.get(k..) {
        Some(at("extra", g, Some(k), w, None))
    } else {
        Some(at("differs", g, Some(k), w, Some(k)))
    }
}

/// The indices of a's shapes that b does not have, counting repeats.
fn take_away(a: &Answer, b: &Answer) -> Vec<usize> {
    let mut left: HashMap<&Shape, usize> = HashMap::new();
    for s in &b.shapes {
        *left.entry(s).or_insert(0) += 1;
    }
    (0..a.shapes.len())
        .filter(|&i| match left.get_mut(&a.shapes[i]) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

fn likeness(a: &Shape, b: &Shape) -> i64 {
    if a.kind() != b.kind() {
        return -1;
    }
    match (a, b) {
        (
            Shape::Draw {
                numbers: an,
                color: ac,
                paint: ap,
                angle: aa,
                z: az,
                ..
            },
            Shape::Draw {
                numbers: bn,
                color: bc,
                paint: bp,
                angle: ba,
                z: bz,
                ..
            },
        ) => {
            an.iter().zip(bn).filter(|(x, y)| x == y).count() as i64
                + i64::from(ac == bc)
                + i64::from(ap == bp)
                + i64::from(aa == ba)
                + i64::from(az == bz)
        }
        (
            Shape::Image {
                image: ai,
                numbers: an,
                color: ac,
                angle: aa,
                z: az,
            },
            Shape::Image {
                image: bi,
                numbers: bn,
                color: bc,
                angle: ba,
                z: bz,
            },
        ) => {
            an.iter().zip(bn).filter(|(x, y)| x == y).count() as i64
                + i64::from(ai == bi)
                + i64::from(ac == bc)
                + i64::from(aa == ba)
                + i64::from(az == bz)
        }
        _ => 1,
    }
}

fn set_difference(g: &Answer, w: &Answer) -> Option<Difference> {
    let missing = take_away(w, g);
    let extra = take_away(g, w);
    if missing.is_empty() && extra.is_empty() {
        return None;
    }
    if missing.is_empty() {
        return Some(at("extra", g, Some(extra[0]), w, None));
    }
    if extra.is_empty() {
        return Some(at("missing", g, None, w, Some(missing[0])));
    }
    let want = &w.shapes[missing[0]];
    let mut near = extra[0];
    let mut best = likeness(&g.shapes[near], want);
    for &i in &extra[1..] {
        let l = likeness(&g.shapes[i], want);
        if l > best {
            best = l;
            near = i;
        }
    }
    Some(at("differs", g, Some(near), w, Some(missing[0])))
}

/// Whether the shape of line got is the one of line want with two of its
/// numbers in each other's places.
pub fn swapped(got: Option<&str>, want: Option<&str>) -> bool {
    let g = shape(got.unwrap_or(""));
    let w = shape(want.unwrap_or(""));
    let (gn, wn) = match (&g, &w) {
        (
            Shape::Draw {
                kind: gk,
                numbers: gn,
                color: gc,
                paint: gp,
                angle: ga,
                z: gz,
            },
            Shape::Draw {
                kind: wk,
                numbers: wn,
                color: wc,
                paint: wp,
                angle: wa,
                z: wz,
            },
        ) if gk == wk && gc == wc && gp == wp && ga == wa && gz == wz => (gn, wn),
        (
            Shape::Image {
                image: gi,
                numbers: gn,
                color: gc,
                angle: ga,
                z: gz,
            },
            Shape::Image {
                image: wi,
                numbers: wn,
                color: wc,
                angle: wa,
                z: wz,
            },
        ) if gi == wi && gc == wc && ga == wa && gz == wz => (gn, wn),
        _ => return false,
    };
    let diff: Vec<usize> = (0..gn.len())
        .filter(|&i| wn.get(i) != Some(&gn[i]))
        .collect();
    diff.len() == 2
        && wn.get(diff[1]) == Some(&gn[diff[0]])
        && wn.get(diff[0]) == Some(&gn[diff[1]])
}

/// Whether the shape of line got is a rectangle with want's width and
/// height at want's place plus half its width and half its height.
pub fn by_center(got: Option<&str>, want: Option<&str>) -> bool {
    let g = shape(got.unwrap_or(""));
    let w = shape(want.unwrap_or(""));
    let (
        Shape::Draw {
            kind: gk,
            numbers: gn,
            angle: ga,
            ..
        },
        Shape::Draw {
            kind: wk,
            numbers: wn,
            angle: wa,
            ..
        },
    ) = (&g, &w)
    else {
        return false;
    };
    if gk != "rect" || wk != "rect" || ga != wa {
        return false;
    }
    let f = |b: u32| f32::from_bits(b) as f64;
    let plus_half = |at: f64, size: f64| -> u32 {
        let half = (size * 0.5) as f32 as f64;
        ((at + half) as f32).to_bits()
    };
    let (x, y, width, height) = (f(wn[0]), f(wn[1]), f(wn[2]), f(wn[3]));
    gn == &vec![plus_half(x, width), plus_half(y, height), wn[2], wn[3]]
}

/// A line for a grade's notes.
pub fn note(d: &Difference) -> String {
    if d.how == "cut" {
        return "standard error was cut at 1 MB".to_string();
    }
    let mut parts = vec![format!(
        "answer {}: {}",
        d.answer.map(|a| a.to_string()).unwrap_or_default(),
        d.how
    )];
    if let Some(g) = &d.got {
        parts.push(format!("got `{g}`"));
    }
    if let Some(w) = &d.want {
        parts.push(format!("want `{w}`"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_draw_image_variants() {
        assert_eq!(
            shape("Draw.image(40.0, 52.5, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))"),
            Shape::Image {
                image: "MOTH[2].flip_x".to_string(),
                numbers: [40.0f32, 52.5, 2.0].iter().map(|x| x.to_bits()).collect(),
                color: [255, 255, 255, 255],
                angle: None,
                z: None,
            }
        );
        assert_eq!(
            shape("Draw.image(40, 52.50, MOTH[2].flip_x, 2, Color(255, 255, 255, 255))"),
            shape("Draw.image(40.0, 52.5, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))")
        );
        assert_eq!(
            shape("Draw.image(0.0, -0.0, Image(), 1.0, Color(1, 2, 3, 4))"),
            Shape::Image {
                image: "Image()".to_string(),
                numbers: [0.0f32, -0.0, 1.0].iter().map(|x| x.to_bits()).collect(),
                color: [1, 2, 3, 4],
                angle: None,
                z: None,
            }
        );
        assert!(matches!(
            shape("Draw.image(1.0, 2.0, HERO.flip_x.flip_y, 3.0, Color(0, 0, 0, 255))"),
            Shape::Image { .. }
        ));
        assert!(matches!(
            shape("Draw.image(1.0, 2.0, HERO.turn_cw, 3.0, Color(0, 0, 0, 255))"),
            Shape::Image { .. }
        ));
        assert!(matches!(
            shape("Draw.image(1.0, 2.0, HERO.turn_ccw, 3.0, Color(0, 0, 0, 255))"),
            Shape::Image { .. }
        ));
        assert!(matches!(
            shape("Draw.image(1.0, 2.0, HERO.flip_x.turn_cw, 3.0, Color(0, 0, 0, 255))"),
            Shape::Image { .. }
        ));
        assert!(matches!(
            shape("Draw.image(1.0, 2.0, MOTH[2].flip_x.turn_ccw, 3.0, Color(0, 0, 0, 255))"),
            Shape::Image { .. }
        ));
        for bad in [
            "Draw.image(1.0, 2.0, hero, 3.0, Color(0, 0, 0, 255))",
            "Draw.image(1.0, 2.0, HERO.flip_y.flip_x, 3.0, Color(0, 0, 0, 255))",
            "Draw.image(1.0, 2.0, HERO.flip_y.turn_cw, 3.0, Color(0, 0, 0, 255))",
            "Draw.image(1.0, 2.0, HERO.flip_x.flip_y.turn_cw, 3.0, Color(0, 0, 0, 255))",
            "Draw.image(1.0, 2.0, HERO.turn_cw.flip_x, 3.0, Color(0, 0, 0, 255))",
            "Draw.image(1.0, 2.0, HERO.turn_180, 3.0, Color(0, 0, 0, 255))",
            "Draw.image(1.0, 2.0, MOTH[], 3.0, Color(0, 0, 0, 255))",
        ] {
            assert!(matches!(shape(bad), Shape::Other(_)), "{bad}");
        }
        assert!(swapped(
            Some("Draw.image(52.5, 40.0, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))"),
            Some("Draw.image(40.0, 52.5, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))"),
        ));
        assert!(!swapped(
            Some("Draw.image(52.5, 40.0, MOTH[3].flip_x, 2.0, Color(255, 255, 255, 255))"),
            Some("Draw.image(40.0, 52.5, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))"),
        ));
    }

    #[test]
    fn parses_rotated_rect_and_image() {
        let rotated_rect =
            shape("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)");
        assert_eq!(
            rotated_rect,
            Shape::Draw {
                kind: "rect".to_string(),
                numbers: [120.0f32, 80.0, 8.0, 3.0]
                    .iter()
                    .map(|x| x.to_bits())
                    .collect(),
                color: [24, 24, 30, 140],
                paint: None,
                angle: Some(0.5f32.to_bits()),
                z: None,
            }
        );
        let upright_rect = shape("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140))");
        let zero_angle_rect =
            shape("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.0)");
        assert_ne!(upright_rect, zero_angle_rect);

        let rotated_img = shape(
            "Draw.image(40.0, 52.5, CAR.flip_x.turn_cw, 2.0, Color(255, 255, 255, 255), angle: -0.25)",
        );
        assert_eq!(
            rotated_img,
            Shape::Image {
                image: "CAR.flip_x.turn_cw".to_string(),
                numbers: [40.0f32, 52.5, 2.0].iter().map(|x| x.to_bits()).collect(),
                color: [255, 255, 255, 255],
                angle: Some((-0.25f32).to_bits()),
                z: None,
            }
        );
        let z_img = shape(
            "Draw.image(40.0, 52.5, CAR, 2.0, Color(255, 255, 255, 255), angle: 0.0, z: 48.0)",
        );
        assert_eq!(
            z_img,
            Shape::Image {
                image: "CAR".to_string(),
                numbers: [40.0f32, 52.5, 2.0].iter().map(|x| x.to_bits()).collect(),
                color: [255, 255, 255, 255],
                angle: Some(0.0f32.to_bits()),
                z: Some(48.0f32.to_bits()),
            }
        );
        let z_circle = shape("Draw.circle(1.0, 2.0, 3.0, Color(0, 0, 0, 255), z: -0.0)");
        assert_eq!(
            z_circle,
            Shape::Draw {
                kind: "circle".to_string(),
                numbers: [1.0f32, 2.0, 3.0].iter().map(|x| x.to_bits()).collect(),
                color: [0, 0, 0, 255],
                paint: None,
                angle: None,
                z: Some((-0.0f32).to_bits()),
            }
        );
        assert_ne!(
            shape("Draw.image(40.0, 52.5, CAR, 2.0, Color(255, 255, 255, 255))"),
            shape("Draw.image(40.0, 52.5, CAR, 2.0, Color(255, 255, 255, 255), angle: 0.0)")
        );
        assert!(matches!(
            shape("Draw.circle(1.0, 2.0, 3.0, Color(0, 0, 0, 255), angle: 0.5)"),
            Shape::Other(_)
        ));
        assert!(matches!(
            shape("Draw.rect(1.0, 2.0, 3.0, 4.0, Color(0, 0, 0, 255), angle: bad)"),
            Shape::Other(_)
        ));

        assert!(swapped(
            Some("Draw.rect(80.0, 120.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)"),
            Some("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)"),
        ));
        assert!(!swapped(
            Some("Draw.rect(80.0, 120.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)"),
            Some("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140))"),
        ));
        assert!(by_center(
            Some("Draw.rect(124.0, 81.5, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)"),
            Some("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)"),
        ));
        assert!(!by_center(
            Some("Draw.rect(124.0, 81.5, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)"),
            Some("Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140))"),
        ));
    }
}
