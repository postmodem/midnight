//! A reader of Midnight's JSON lines, strict about the text of a line as
//! the spec of the JSON forms states it: one object, no space between
//! tokens, no member twice, and strings escaped exactly as Midnight
//! escapes them (`\"`, `\\`, `\n`, `\r`, `\t`, and `\u00xx` in lower case
//! for the other bytes below 0x20 and 0x7f, everything else as itself).

/// A JSON value. A number keeps its text, so that a test can compare it
/// exactly.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// The member `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Number(text) => text.parse().ok(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn members(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(members) => Some(members),
            _ => None,
        }
    }

    /// The string member `key`, or an error naming it.
    pub fn str(&self, key: &str) -> Result<&str, String> {
        self.get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("no string `{key}` in {}", self.text()))
    }

    /// The integer member `key`, or an error naming it.
    pub fn int(&self, key: &str) -> Result<i64, String> {
        self.get(key)
            .and_then(Value::as_i64)
            .ok_or_else(|| format!("no integer `{key}` in {}", self.text()))
    }

    /// The Boolean member `key`, or an error naming it.
    pub fn bool(&self, key: &str) -> Result<bool, String> {
        self.get(key)
            .and_then(Value::as_bool)
            .ok_or_else(|| format!("no Boolean `{key}` in {}", self.text()))
    }

    /// The array member `key`, or an error naming it.
    pub fn array(&self, key: &str) -> Result<&[Value], String> {
        self.get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("no array `{key}` in {}", self.text()))
    }

    /// The value's `kind`, or the empty string.
    pub fn kind(&self) -> &str {
        self.get("kind").and_then(Value::as_str).unwrap_or("")
    }

    /// The value as JSON text, as Midnight writes it.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Value::Number(text) => out.push_str(text),
            Value::Str(text) => write_string(out, text),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Value::Object(members) => {
                out.push('{');
                for (i, (key, value)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_string(out, key);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\x7f' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Parses one line, without its newline, as one object.
pub fn parse_line(line: &str) -> Result<Value, String> {
    let mut reader = Reader {
        bytes: line.as_bytes(),
        pos: 0,
    };
    let value = reader
        .value()
        .map_err(|message| format!("{message} at byte {} of {line:?}", reader.pos))?;
    if reader.pos != line.len() {
        return Err(format!(
            "text after the value at byte {} of {line:?}",
            reader.pos
        ));
    }
    if !matches!(value, Value::Object(_)) {
        return Err(format!("not an object: {line:?}"));
    }
    Ok(value)
}

/// Parses a JSON form: every line one object with a string `kind`, each
/// ended by a newline, the first `{"kind":"midnight","format":3,...}` with
/// a string `version`. Returns the lines after the first.
pub fn parse_form(text: &str) -> Result<Vec<Value>, String> {
    if text.is_empty() {
        return Err("no first line".to_string());
    }
    if !text.ends_with('\n') {
        return Err(format!("the last line has no newline: {text:?}"));
    }
    let mut values = Vec::new();
    for line in text[..text.len() - 1].split('\n') {
        let value = parse_line(line)?;
        if value.get("kind").and_then(Value::as_str).is_none() {
            return Err(format!("no string `kind`: {line}"));
        }
        values.push(value);
    }
    let first = values.remove(0);
    let keys: Vec<&str> = first
        .members()
        .unwrap_or_default()
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    if first.kind() != "midnight"
        || first.int("format") != Ok(3)
        || first.str("version").is_err()
        || keys != ["kind", "format", "version"]
    {
        return Err(format!(
            "the first line is not the `midnight` line: {}",
            first.text()
        ));
    }
    Ok(values)
}

/// `N word` or `N words`.
fn counted(n: i64, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// A number of an answer as the text writes it: its JSON text, or a
/// non-finite one's string.
fn number_text(value: &Value) -> Result<String, String> {
    match value {
        Value::Number(text) => Ok(text.clone()),
        Value::Str(text) if matches!(text.as_str(), "NaN" | "Infinity" | "-Infinity") => {
            Ok(text.clone())
        }
        other => Err(format!("not a number: {}", other.text())),
    }
}

/// A color `[r,g,b,a]` as the text writes it: `Color(r, g, b, a)`.
fn color_text(value: &Value) -> Result<String, String> {
    let bytes: Vec<i64> = value
        .as_array()
        .ok_or("a color is an array")?
        .iter()
        .map(|byte| byte.as_i64().filter(|b| (0..=255).contains(b)))
        .collect::<Option<_>>()
        .ok_or_else(|| format!("not a color: {}", value.text()))?;
    if bytes.len() != 4 {
        return Err(format!("not a color: {}", value.text()));
    }
    Ok(format!(
        "Color({}, {}, {}, {})",
        bytes[0], bytes[1], bytes[2], bytes[3]
    ))
}

/// Whether `name` is a declared constant's name: an ASCII uppercase letter
/// followed by ASCII letters, digits or `_`.
fn is_const_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes[0].is_ascii_uppercase()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// An image value as the text writes it: `Image()`, or `NAME`, optional
/// `[frame]`, optional `.flip_x`, optional `.flip_y`, optional `.turn_cw`
/// or `.turn_ccw`.
pub fn image_text(value: &Value) -> Result<String, String> {
    let members = value.members().ok_or("an image is an object")?;
    if members.is_empty() {
        return Ok("Image()".to_string());
    }
    let keys: Vec<&str> = members.iter().map(|(key, _)| key.as_str()).collect();
    let (name, frame, flip_x, flip_y, turn) = match keys.as_slice() {
        ["name", "flip_x", "flip_y"] => (&members[0].1, None, &members[1].1, &members[2].1, None),
        ["name", "flip_x", "flip_y", "turn"] => (
            &members[0].1,
            None,
            &members[1].1,
            &members[2].1,
            Some(&members[3].1),
        ),
        ["name", "frame", "flip_x", "flip_y"] => (
            &members[0].1,
            Some(&members[1].1),
            &members[2].1,
            &members[3].1,
            None,
        ),
        ["name", "frame", "flip_x", "flip_y", "turn"] => (
            &members[0].1,
            Some(&members[1].1),
            &members[2].1,
            &members[3].1,
            Some(&members[4].1),
        ),
        _ => return Err(format!("not an image: {}", value.text())),
    };
    let name = name
        .as_str()
        .filter(|name| is_const_name(name))
        .ok_or_else(|| format!("not an image name: {}", value.text()))?;
    let frame = match frame {
        Some(f) => Some(
            f.as_i64()
                .filter(|&n| n >= 0)
                .ok_or_else(|| format!("not a frame number: {}", value.text()))?,
        ),
        None => None,
    };
    let flip_x = flip_x
        .as_bool()
        .ok_or_else(|| format!("not a Boolean `flip_x`: {}", value.text()))?;
    let flip_y = flip_y
        .as_bool()
        .ok_or_else(|| format!("not a Boolean `flip_y`: {}", value.text()))?;
    let turn = match turn {
        Some(t) => {
            let s = t
                .as_str()
                .filter(|s| matches!(*s, "cw" | "ccw"))
                .ok_or_else(|| format!("not a turn: {}", value.text()))?;
            if flip_y {
                return Err(format!("`flip_y` with `turn`: {}", value.text()));
            }
            Some(s)
        }
        None => None,
    };
    let mut out = name.to_string();
    if let Some(frame) = frame {
        out.push_str(&format!("[{frame}]"));
    }
    if flip_x {
        out.push_str(".flip_x");
    }
    if flip_y {
        out.push_str(".flip_y");
    }
    if let Some(turn) = turn {
        out.push_str(&format!(".turn_{turn}"));
    }
    Ok(out)
}

/// The argument names of each shape, in the order of its statement.
const SHAPES: [(&str, &[&str]); 7] = [
    ("rect", &["x", "y", "width", "height"]),
    ("circle", &["x", "y", "radius"]),
    ("line", &["x1", "y1", "x2", "y2", "width"]),
    ("triangle", &["x1", "y1", "x2", "y2", "x3", "y3"]),
    ("text", &["x", "y", "text", "size"]),
    ("image", &["x", "y", "image", "scale"]),
    ("ellipse", &["x", "y", "rx", "ry"]),
];

/// A string as the text form writes it inside a struct and in a draw of
/// text: quoted, with `\n \t \r \0 \e \\ \"` escaped, `\#` before `{`, and
/// other bytes below 0x20 as `\x` and two upper-case hexadecimal digits.
fn quoted_text(text: &str) -> String {
    let mut out = String::from("\"");
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            '\x1b' => out.push_str("\\e"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '#' if chars.get(i + 1) == Some(&'{') => out.push_str("\\#"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The leaves of a value of the world in its text form, in order: numbers
/// as written (`n:`), Booleans (`b:`), empty objects/images (`{}`), and as
/// strings (`s:`) strings unescaped, entities, enum variants, declared
/// images, the direction of a gradient and non-finite numbers. Struct and
/// field names and punctuation are
/// left out, so that the JSON form, which has no struct names, gives the
/// same leaves.
pub fn text_leaves(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut leaves = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || matches!(c, ',' | '(' | ')' | '[' | ']') {
            i += 1;
        } else if c == '"' {
            let mut out = String::new();
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    match chars[i] {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        '0' => out.push('\0'),
                        'e' => out.push('\x1b'),
                        'x' => {
                            let hex: String = chars[i + 1..i + 3].iter().collect();
                            out.push(u8::from_str_radix(&hex, 16).unwrap_or(0) as char);
                            i += 2;
                        }
                        other => out.push(other),
                    }
                } else {
                    out.push(chars[i]);
                }
                i += 1;
            }
            i += 1;
            leaves.push(format!("s:{out}"));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            match chars.get(i) {
                Some(':') => i += 1,
                // `Gradient.down(…)`: the direction, as JSON's `"gradient"`.
                Some('.') if word == "Gradient" => {
                    let way = i + 1;
                    i = way;
                    while i < chars.len() && chars[i].is_alphabetic() {
                        i += 1;
                    }
                    leaves.push(format!("s:{}", chars[way..i].iter().collect::<String>()));
                }
                Some('(') if word == "Entity" => {
                    let end = chars[i..]
                        .iter()
                        .position(|&c| c == ')')
                        .map_or(chars.len(), |p| i + p + 1);
                    let entity: String = chars[start..end].iter().collect();
                    leaves.push(format!("s:{entity}"));
                    i = end;
                }
                Some('(') if chars.get(i + 1) == Some(&')') => {
                    leaves.push("{}".to_string());
                    i += 2;
                }
                Some('(') => {}
                _ if word == "true" || word == "false" => leaves.push(format!("b:{word}")),
                _ => {
                    let mut out = word;
                    if chars.get(i) == Some(&'[') {
                        let mut j = i + 1;
                        let digits = j;
                        while j < chars.len() && chars[j].is_ascii_digit() {
                            j += 1;
                        }
                        if j > digits && chars.get(j) == Some(&']') {
                            out.extend(&chars[i..=j]);
                            i = j + 1;
                        }
                    }
                    for suffix in [".flip_x", ".flip_y"] {
                        let need: Vec<char> = suffix.chars().collect();
                        let after = i + need.len();
                        let boundary = chars
                            .get(after)
                            .is_none_or(|c| !(c.is_alphanumeric() || *c == '_'));
                        if chars[i..].starts_with(&need) && boundary {
                            out.push_str(suffix);
                            i = after;
                        }
                    }
                    for suffix in [".turn_cw", ".turn_ccw"] {
                        let need: Vec<char> = suffix.chars().collect();
                        let after = i + need.len();
                        let boundary = chars
                            .get(after)
                            .is_none_or(|c| !(c.is_alphanumeric() || *c == '_'));
                        if chars[i..].starts_with(&need) && boundary {
                            out.push_str(suffix);
                            i = after;
                            break;
                        }
                    }
                    leaves.push(format!("s:{out}"));
                }
            }
        } else if c == '-' && chars[i..].starts_with(&['-', 'I']) {
            leaves.push("s:-Infinity".to_string());
            i += 9;
        } else {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit() || matches!(chars[i], '-' | '+' | '.' | 'e'))
            {
                i += 1;
            }
            if i == start {
                i += 1;
                continue;
            }
            leaves.push(format!("n:{}", chars[start..i].iter().collect::<String>()));
        }
    }
    leaves
}

/// The leaves of a JSON value, as [`text_leaves`] gives them.
pub fn json_leaves(value: &Value, leaves: &mut Vec<String>) {
    match value {
        Value::Null => leaves.push("null".to_string()),
        Value::Bool(b) => leaves.push(format!("b:{b}")),
        Value::Number(text) => leaves.push(format!("n:{text}")),
        Value::Str(text) => leaves.push(format!("s:{text}")),
        Value::Array(items) => items.iter().for_each(|item| json_leaves(item, leaves)),
        Value::Object(members) => {
            if members.is_empty() {
                leaves.push("{}".to_string());
            } else if let Ok(image) = image_text(value) {
                leaves.push(format!("s:{image}"));
            } else {
                members.iter().for_each(|(_, v)| json_leaves(v, leaves));
            }
        }
    }
}

/// A run's standard error with the values of each `query` row and
/// `resource` answer written as their leaves, as [`runtime_text`] writes
/// them from JSON.
pub fn with_leaves(stderr: &str) -> String {
    let mut out = String::new();
    let mut in_query = false;
    for line in stderr.split_inclusive('\n') {
        let said = line.strip_prefix("midnight: drive: ");
        match said {
            Some(answer) if answer.starts_with("query ") => {
                in_query = true;
                out.push_str(line);
            }
            Some(answer) if in_query && answer.starts_with("  ") => {
                let row = answer.trim_start().trim_end_matches('\n');
                let (entity, rest) = row.split_once(' ').unwrap_or((row, ""));
                out.push_str(&format!(
                    "midnight: drive:   {entity} {}\n",
                    text_leaves(rest).join(" ")
                ));
            }
            Some(answer) if answer.starts_with("resource ") => {
                in_query = false;
                let answer = answer.trim_end_matches('\n');
                let (head, value) = answer
                    .split_once(" ticks, ")
                    .or_else(|| answer.split_once(" tick, "))
                    .unwrap_or((answer, ""));
                let ticks = if answer.contains(" ticks, ") {
                    "ticks"
                } else {
                    "tick"
                };
                out.push_str(&format!(
                    "midnight: drive: {head} {ticks}, {}\n",
                    text_leaves(value).join(" ")
                ));
            }
            _ => {
                in_query = false;
                out.push_str(line);
            }
        }
    }
    out
}

/// The text of an answer, each line without `midnight: drive: `.
fn answer_text(line: &Value) -> Result<Vec<String>, String> {
    let command = line.str("command")?;
    let name = line.str("name")?;
    if command.split([' ', '\t']).next() != Some(name) {
        return Err(format!(
            "`name` is not the command's first word: {}",
            line.text()
        ));
    }
    line.int("line")?;
    line.int("tick")?;
    Ok(match name {
        "tick" if line.bool("ended")? => vec![format!(
            "{command}: the program ended after {}",
            counted(line.int("ran")?, "tick")
        )],
        "tick" => {
            line.int("ran")?;
            vec![command.to_string()]
        }
        "capture" => {
            line.str("file")?;
            vec![format!(
                "{command}: {}, {}x{}, crc {}",
                counted(line.int("frame_tick")?, "tick"),
                line.int("pixel_width")?,
                line.int("pixel_height")?,
                line.str("crc")?
            )]
        }
        "draws" => {
            let members = line.members().ok_or("a draws answer is an object")?;
            let top_keys: Vec<&str> = members.iter().map(|(k, _)| k.as_str()).collect();
            let mut expected_top = vec![
                "kind",
                "name",
                "command",
                "line",
                "tick",
                "frame_tick",
                "width",
                "height",
                "background",
            ];
            let has_view = line.get("view").is_some();
            if has_view {
                expected_top.push("view");
            }
            let has_states = line.get("states").is_some();
            if has_states {
                expected_top.push("states");
            }
            expected_top.extend(["count", "from", "draws"]);
            if top_keys != expected_top {
                return Err(format!(
                    "unexpected members in draws answer: {}",
                    line.text()
                ));
            }
            let draws = line.array("draws")?;
            let count = line.int("count")?;
            let from = line.int("from")?;
            let listed = draws.len() as i64;
            let mut head = format!(
                "{command}: {}, {}x{}, {}",
                counted(line.int("frame_tick")?, "tick"),
                line.int("width")?,
                line.int("height")?,
                counted(count, "draw")
            );
            if listed < count && listed == 0 {
                head.push_str(&format!(", none from {from}"));
            } else if listed < count {
                head.push_str(&format!(", {from} to {}", from + listed - 1));
            }
            let mut lines = vec![
                head,
                format!(
                    "  Window.background = {}",
                    color_text(line.get("background").ok_or("no background")?)?
                ),
            ];
            let mut default_filter = "Crisp";
            if let Some(view) = line.get("view") {
                let vmembers = view.members().ok_or("`view` must be an object")?;
                let vkeys: Vec<&str> = vmembers.iter().map(|(k, _)| k.as_str()).collect();
                let mode = view.str("mode")?;
                let mut expected_vkeys = vec!["mode"];
                match mode {
                    "fit" | "integer" => {
                        expected_vkeys.extend(["width", "height", "letterbox"]);
                    }
                    "expand" => {
                        expected_vkeys.extend(["width", "height"]);
                    }
                    "window" => {
                        if view.get("filter").is_none() {
                            return Err(format!(
                                "`view` with mode `window` must include `filter`: {}",
                                view.text()
                            ));
                        }
                    }
                    _ => return Err(format!("unknown view mode `{mode}`")),
                }
                if view.get("filter").is_some() {
                    expected_vkeys.push("filter");
                }
                if vkeys != expected_vkeys {
                    return Err(format!("unexpected members in `view`: {}", view.text()));
                }
                if mode != "window" {
                    lines.push(format!(
                        "  View.{mode}({}, {})",
                        view.int("width")?,
                        view.int("height")?
                    ));
                    if matches!(mode, "fit" | "integer") {
                        lines.push(format!(
                            "  View.letterbox = {}",
                            color_text(view.get("letterbox").ok_or("no letterbox")?)?
                        ));
                    }
                }
                if let Some(filter) = view.get("filter") {
                    let f = filter.as_str().ok_or("`filter` must be a string")?;
                    if !matches!(f, "Pixel" | "Smooth") {
                        return Err(format!("invalid non-default view filter `{f}`"));
                    }
                    default_filter = f;
                    lines.push(format!("  View.filter = Filter::{f}"));
                }
            }
            #[derive(Clone, PartialEq, Eq)]
            struct ViewStateText {
                layer: i64,
                camera: Option<[String; 4]>,
                filter: String,
                light: bool,
            }
            let mut parsed_states: Vec<ViewStateText> = Vec::new();
            if let Some(states) = line.get("states") {
                let items = states.as_array().ok_or("`states` must be an array")?;
                if items.is_empty() {
                    return Err("`states` must be omitted when empty".to_string());
                }
                for st in items {
                    let smembers = st.members().ok_or("state entry must be an object")?;
                    let skeys: Vec<&str> = smembers.iter().map(|(k, _)| k.as_str()).collect();
                    let mut expected_skeys = vec!["layer"];
                    if st.get("camera").is_some() {
                        expected_skeys.push("camera");
                    }
                    if st.get("filter").is_some() {
                        expected_skeys.push("filter");
                    }
                    if st.get("blend").is_some() {
                        expected_skeys.push("blend");
                    }
                    if skeys != expected_skeys {
                        return Err(format!("unexpected members in state: {}", st.text()));
                    }
                    let layer = st.int("layer")?;
                    let camera = if let Some(cam) = st.get("camera") {
                        let cmembers = cam.members().ok_or("`camera` must be an object")?;
                        let ckeys: Vec<&str> = cmembers.iter().map(|(k, _)| k.as_str()).collect();
                        if ckeys != ["x", "y", "zoom", "angle"] {
                            return Err(format!("unexpected members in camera: {}", cam.text()));
                        }
                        Some([
                            number_text(cam.get("x").ok_or("no camera.x")?)?,
                            number_text(cam.get("y").ok_or("no camera.y")?)?,
                            number_text(cam.get("zoom").ok_or("no camera.zoom")?)?,
                            number_text(cam.get("angle").ok_or("no camera.angle")?)?,
                        ])
                    } else {
                        None
                    };
                    let filter = if let Some(fval) = st.get("filter") {
                        let f = fval.as_str().ok_or("state `filter` must be a string")?;
                        if !matches!(f, "Crisp" | "Pixel" | "Smooth") {
                            return Err(format!("unknown filter `{f}`"));
                        }
                        if f == default_filter {
                            return Err(format!(
                                "state `filter` `{f}` equals default filter and must be omitted"
                            ));
                        }
                        f.to_string()
                    } else {
                        default_filter.to_string()
                    };
                    let light = match st.get("blend") {
                        Some(blend) => match blend.as_str() {
                            Some("Add") => true,
                            _ => return Err(format!("`blend` other than \"Add\": {}", st.text())),
                        },
                        None => false,
                    };
                    if layer == 0 && camera.is_none() && filter == default_filter && !light {
                        return Err("default state must not appear in `states`".to_string());
                    }
                    parsed_states.push(ViewStateText {
                        layer,
                        camera,
                        filter,
                        light,
                    });
                }
            }
            let default_state = ViewStateText {
                layer: 0,
                camera: None,
                filter: default_filter.to_string(),
                light: false,
            };
            let mut cur_state = default_state.clone();
            let mut next_new_state = 0usize;
            for draw in draws {
                let shape = draw.str("shape")?;
                let (_, names) = SHAPES
                    .iter()
                    .find(|(name, _)| *name == shape)
                    .ok_or_else(|| format!("no shape `{shape}`"))?;
                let members = draw.members().ok_or("a draw is an object")?;
                let keys: Vec<&str> = members.iter().map(|(key, _)| key.as_str()).collect();
                let mut expected_keys = Vec::with_capacity(names.len() + 5);
                expected_keys.push("shape");
                expected_keys.extend_from_slice(names);
                expected_keys.push("color");
                let gradient = match draw.get("gradient") {
                    Some(_) if matches!(shape, "text" | "image") => {
                        return Err(format!("a gradient on `{shape}`: {}", draw.text()));
                    }
                    Some(way) => {
                        let way = way.as_str().ok_or("`gradient` must be a string")?;
                        if !matches!(way, "down" | "right" | "out") {
                            return Err(format!("no gradient `{way}`"));
                        }
                        expected_keys.extend(["gradient", "to"]);
                        Some(way)
                    }
                    None => None,
                };
                let has_angle =
                    matches!(shape, "rect" | "image" | "ellipse") && draw.get("angle").is_some();
                if has_angle {
                    expected_keys.push("angle");
                }
                let has_end_width = shape == "line" && draw.get("end_width").is_some();
                if has_end_width {
                    expected_keys.push("end_width");
                }
                let has_z = draw.get("z").is_some();
                if has_z {
                    expected_keys.push("z");
                }
                let state_idx = if let Some(sv) = draw.get("state") {
                    expected_keys.push("state");
                    let idx = sv.as_i64().ok_or("`state` must be an integer")?;
                    if idx < 0 || (idx as usize) >= parsed_states.len() {
                        return Err(format!("`state` index {idx} out of range"));
                    }
                    let u = idx as usize;
                    if u > next_new_state {
                        return Err(format!(
                            "`states` not ordered by first appearance: saw {u} before {next_new_state}"
                        ));
                    }
                    if u == next_new_state {
                        next_new_state += 1;
                    }
                    Some(u)
                } else {
                    None
                };
                if keys != expected_keys {
                    return Err(format!("unexpected members in draw: {}", draw.text()));
                }
                let target_state = match state_idx {
                    Some(idx) => &parsed_states[idx],
                    None => &default_state,
                };
                if *target_state != cur_state {
                    let mut st_parts = vec![format!("layer: {}", target_state.layer)];
                    if let Some([x, y, zoom, angle]) = &target_state.camera {
                        st_parts.push(format!(
                            "camera: Camera2D(x: {x}, y: {y}, zoom: {zoom}, angle: {angle})"
                        ));
                    } else if cur_state.camera.is_some() {
                        st_parts.push("camera: screen".to_string());
                    }
                    if target_state.filter != default_filter || cur_state.filter != default_filter {
                        st_parts.push(format!("filter: Filter::{}", target_state.filter));
                    }
                    if target_state.light || cur_state.light {
                        let blend = if target_state.light { "Add" } else { "Over" };
                        st_parts.push(format!("blend: Blend::{blend}"));
                    }
                    lines.push(format!("  View.state({})", st_parts.join(", ")));
                    cur_state = target_state.clone();
                }
                let mut args = Vec::new();
                for name in names.iter() {
                    if *name == "text" {
                        args.push(quoted_text(draw.str("text")?));
                        continue;
                    }
                    if *name == "image" {
                        args.push(image_text(draw.get("image").ok_or("no `image`")?)?);
                        continue;
                    }
                    args.push(number_text(draw.get(name).ok_or(format!("no `{name}`"))?)?);
                }
                let color = color_text(draw.get("color").ok_or("no color")?)?;
                match gradient {
                    Some(way) => args.push(format!(
                        "Gradient.{way}({color}, {})",
                        color_text(draw.get("to").ok_or("no `to`")?)?
                    )),
                    None => args.push(color),
                }
                if has_angle {
                    args.push(format!(
                        "angle: {}",
                        number_text(draw.get("angle").ok_or("no `angle`")?)?
                    ));
                }
                if has_end_width {
                    args.push(format!(
                        "end_width: {}",
                        number_text(draw.get("end_width").ok_or("no `end_width`")?)?
                    ));
                }
                if has_z {
                    args.push(format!(
                        "z: {}",
                        number_text(draw.get("z").ok_or("no `z`")?)?
                    ));
                }
                lines.push(format!("  Draw.{shape}({})", args.join(", ")));
            }
            if next_new_state != parsed_states.len() {
                return Err("`states` contains an unused entry".to_string());
            }
            lines
        }
        "query" => {
            let tick = line.int("tick")?;
            let count = line.int("count")?;
            let from = line.int("from")?;
            let rows = line.array("rows")?;
            let listed = rows.len() as i64;
            let mut head = format!(
                "{command}: {}, {}",
                counted(tick, "tick"),
                counted(count, "row")
            );
            if listed < count && listed == 0 {
                head.push_str(&format!(", none from {from}"));
            } else if listed < count {
                head.push_str(&format!(", {from} to {}", from + listed - 1));
            }
            let mut lines = vec![head];
            for row in rows {
                let members = row.members().ok_or("a row is an object")?;
                let (key, entity) = members.first().ok_or("an empty row")?;
                if key != "entity" {
                    return Err(format!("a row begins with `{key}`"));
                }
                let mut leaves = Vec::new();
                for (_, value) in &members[1..] {
                    json_leaves(value, &mut leaves);
                }
                lines.push(format!(
                    "  {} {}",
                    entity.as_str().ok_or("an entity")?,
                    leaves.join(" ")
                ));
            }
            lines
        }
        "resource" => {
            line.str("resource")?;
            let mut leaves = Vec::new();
            json_leaves(line.get("fields").ok_or("no fields")?, &mut leaves);
            vec![format!(
                "{command}: {}, {}",
                counted(line.int("tick")?, "tick"),
                leaves.join(" ")
            )]
        }
        "render" => {
            let alpha = line.get("alpha").ok_or("no `alpha` in `render` answer")?;
            let Value::Number(text) = alpha else {
                return Err(format!("`alpha` is not a number: {}", alpha.text()));
            };
            let val: f64 = text
                .parse()
                .map_err(|_| format!("bad `alpha` number: {text}"))?;
            if !(0.0..=1.0).contains(&val) {
                return Err(format!("`alpha` out of range: {val}"));
            }
            vec![command.to_string()]
        }
        _ => vec![command.to_string()],
    })
}

/// The text a program writes to standard error for the JSON lines it
/// wrote with `MIDNIGHT_FORMAT=json`, its first line left out.
pub fn runtime_text(lines: &[Value]) -> Result<String, String> {
    let mut out = String::new();
    for line in lines {
        let text = match line.kind() {
            "runtime_error" => format!(
                "{}:{}: runtime error: {}",
                line.str("file")?,
                line.int("line")?,
                line.str("message")?
            ),
            "gpu_error" => format!("midnight: GPU error: {}", line.str("message")?),
            "window_error" => format!("midnight: window error: {}", line.str("message")?),
            "out_of_memory" => "midnight: out of memory".to_string(),
            "buffers_alive" => format!(
                "midnight: {} still alive at exit",
                counted(line.int("count")?, "buffer")
            ),
            "unknown_word" => format!(
                "midnight: {}: unknown word `{}`",
                line.str("variable")?,
                line.str("word")?
            ),
            "gpu_device" => match line.get("device") {
                Some(device) => format!("midnight: gpu: {}", device.as_str().ok_or("device")?),
                None => "midnight: gpu: no device".to_string(),
            },
            "gpu_strict" if line.bool("passed")? => {
                "midnight: gpu: strict check passed".to_string()
            }
            "gpu_strict" => format!(
                "midnight: gpu: strict blocks run on the CPU: {}",
                line.str("difference")?
            ),
            "gpu_cpu_block" => format!(
                "midnight: gpu: {} (every {}) runs on the CPU: {}",
                line.str("system")?,
                line.int("every")?,
                line.str("reason")?
            ),
            "threads" => format!("midnight: threads: {}", line.int("threads")?),
            "threads_split" => format!(
                "midnight: threads: {}:{}: {} in {} on {} threads",
                line.str("file")?,
                line.int("line")?,
                counted(line.int("rows")?, "row"),
                counted(line.int("pieces")?, "piece"),
                line.int("threads")?
            ),
            "window_opened" => {
                let members = line.members().ok_or("`window_opened` is an object")?;
                let keys: Vec<&str> = members.iter().map(|(key, _)| key.as_str()).collect();
                let mut expected_keys = vec![
                    "kind",
                    "width",
                    "height",
                    "pixel_width",
                    "pixel_height",
                    "shown",
                ];
                if line.get("present").is_some() {
                    expected_keys.push("present");
                }
                expected_keys.push("driven");
                if line.get("resizable").is_some() {
                    expected_keys.push("resizable");
                }
                if keys != expected_keys {
                    return Err(format!(
                        "unexpected members in `window_opened`: {}",
                        line.text()
                    ));
                }
                let mut text = format!(
                    "midnight: window: {}x{} points, {}x{} pixels, {}",
                    line.int("width")?,
                    line.int("height")?,
                    line.int("pixel_width")?,
                    line.int("pixel_height")?,
                    line.str("shown")?
                );
                if let Some(present) = line.get("present") {
                    text.push_str(&format!(", {}", present.as_str().ok_or("present")?));
                }
                if let Some(resizable) = line.get("resizable") {
                    if resizable.as_bool() != Some(false) {
                        return Err("`resizable` in `window_opened` must be false".to_string());
                    }
                    text.push_str(", fixed");
                }
                if line.bool("driven")? {
                    text.push_str("\nmidnight: window: input from commands");
                }
                text
            }
            "window_event" => match line.str("event")? {
                "focused" => "midnight: window: focused".to_string(),
                "pointer_inside" => "midnight: window: pointer inside".to_string(),
                other => return Err(format!("no window event `{other}`")),
            },
            "stats" => format!(
                "midnight: gpu: tick {}: {}, {}, {} up, {} down, {}, {}",
                line.int("tick")?,
                counted(line.int("uploads")?, "upload"),
                counted(line.int("downloads")?, "download"),
                counted(line.int("rows_up")?, "row"),
                counted(line.int("rows_down")?, "row"),
                counted(line.int("submissions")?, "submission"),
                counted(line.int("waits")?, "wait")
            ),
            "answer" => answer_text(line)?
                .iter()
                .map(|text| format!("midnight: drive: {text}"))
                .collect::<Vec<_>>()
                .join("\n"),
            "drive_error" => format!(
                "midnight: drive: {}:{}: {}",
                line.str("file")?,
                line.int("line")?,
                line.str("message")?
            ),
            "ready" => format!(
                "midnight: drive: ready: {}, {} out{}",
                counted(line.int("tick")?, "tick"),
                counted(line.int("output_bytes")?, "byte"),
                if line.bool("ended")? {
                    ", the program has ended"
                } else {
                    ""
                }
            ),
            "refused" => {
                line.str("command")?;
                line.int("line")?;
                format!("midnight: drive: refused: {}", line.str("message")?)
            }
            "drive_unopened" => format!(
                "midnight: drive: can't open {}: {}",
                line.str("file")?,
                line.str("message")?
            ),
            other => return Err(format!("no kind `{other}` in a program: {}", line.text())),
        };
        out.push_str(&text);
        out.push('\n');
    }
    Ok(out)
}

/// The text `midnight assets` prints for the JSON lines it wrote with
/// `--format json`, its first line left out.
pub fn assets_text(lines: &[Value]) -> Result<String, String> {
    let (summary, asset_lines) = lines.split_last().ok_or("no `assets` line")?;
    let mut rows: Vec<[String; 7]> = Vec::with_capacity(asset_lines.len());
    let mut total_texels: i64 = 0;

    for line in asset_lines {
        if line.kind() != "asset" {
            return Err(format!("expected `asset`, got {}", line.text()));
        }
        let keys: Vec<&str> = line
            .members()
            .unwrap_or_default()
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        let asset_type = line.str("type")?;
        let valid_keys = match asset_type {
            "image" => {
                keys == [
                    "kind", "file", "line", "name", "type", "width", "height", "crc",
                ] || keys
                    == [
                        "kind", "file", "line", "name", "type", "width", "height", "crc", "path",
                    ]
            }
            "sheet" => {
                keys == [
                    "kind",
                    "file",
                    "line",
                    "name",
                    "type",
                    "width",
                    "height",
                    "crc",
                    "path",
                    "cell_width",
                    "cell_height",
                    "frames",
                    "columns",
                ]
            }
            other => return Err(format!("unknown asset type `{other}` in {}", line.text())),
        };
        if !valid_keys {
            return Err(format!("unexpected members in `asset`: {}", line.text()));
        }

        let file = line.str("file")?;
        let line_no = line.int("line")?;
        if line_no <= 0 {
            return Err(format!("invalid `line` {line_no} in {}", line.text()));
        }
        let name = line.str("name")?;
        let width = line.int("width")?;
        let height = line.int("height")?;
        if width <= 0 || height <= 0 {
            return Err(format!("invalid size {width}x{height} in {}", line.text()));
        }
        let crc = line.str("crc")?;
        if crc.len() != 8 || !crc.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(format!("invalid `crc` `{crc}` in {}", line.text()));
        }
        let source = match line.get("path") {
            Some(path) => format!("\"{}\"", path.as_str().ok_or("no string `path`")?),
            None => "written".to_string(),
        };
        let frames_col = if asset_type == "sheet" {
            let cell_width = line.int("cell_width")?;
            let cell_height = line.int("cell_height")?;
            let frames = line.int("frames")?;
            let columns = line.int("columns")?;
            if cell_width <= 0 || cell_height <= 0 || frames <= 0 || columns <= 0 {
                return Err(format!("invalid sheet metrics in {}", line.text()));
            }
            format!(
                "{} of {cell_width}x{cell_height}, {columns} a row",
                counted(frames, "frame")
            )
        } else {
            String::new()
        };

        total_texels += width * height;
        rows.push([
            format!("{file}:{line_no}"),
            name.to_string(),
            asset_type.to_string(),
            format!("{width}x{height}"),
            source,
            frames_col,
            format!("crc {crc}"),
        ]);
    }

    let summary_keys: Vec<&str> = summary
        .members()
        .unwrap_or_default()
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    if summary.kind() != "assets" || summary_keys != ["kind", "count", "texels", "limit"] {
        return Err(format!("not the `assets` line: {}", summary.text()));
    }
    let count = summary.int("count")?;
    let texels = summary.int("texels")?;
    let limit = summary.int("limit")?;
    if count != asset_lines.len() as i64 {
        return Err(format!(
            "`assets` count {count} does not match {} `asset` lines",
            asset_lines.len()
        ));
    }
    if texels != total_texels {
        return Err(format!(
            "`assets` texels {texels} does not match total {total_texels}"
        ));
    }
    if limit <= 0 {
        return Err(format!("invalid `limit` {limit} in {}", summary.text()));
    }

    let width = |column: usize| {
        rows.iter()
            .map(|row| row[column].chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths = [width(0), width(1), width(2), width(3), width(4), width(5)];
    let mut out = String::new();
    for [c0, c1, c2, c3, c4, c5, c6] in &rows {
        out.push_str(&format!(
            "{c0:w0$}  {c1:w1$}  {c2:w2$}  {c3:w3$}  {c4:w4$}  {c5:w5$}  {c6}\n",
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3],
            w4 = widths[4],
            w5 = widths[5],
        ));
    }
    out.push_str(&format!(
        "{}, {} of {limit}\n",
        counted(count, "declaration"),
        counted(texels, "texel"),
    ));
    Ok(out)
}

/// The text `midnight tidy` prints for the JSON lines it wrote with
/// `--format json`, its first line left out.
pub fn tidy_text(lines: &[Value]) -> Result<String, String> {
    let (summary, change_lines) = lines.split_last().ok_or("no `tidy` line")?;
    let mut rows: Vec<(String, &str)> = Vec::with_capacity(change_lines.len());

    for line in change_lines {
        if line.kind() != "tidy_change" {
            return Err(format!("expected `tidy_change`, got {}", line.text()));
        }
        let keys: Vec<&str> = line
            .members()
            .unwrap_or_default()
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        if keys != ["kind", "file", "line", "column", "rule", "message"] {
            return Err(format!(
                "unexpected members in `tidy_change`: {}",
                line.text()
            ));
        }
        let file = line.str("file")?;
        let line_no = line.int("line")?;
        let column = line.int("column")?;
        if line_no <= 0 || column <= 0 {
            return Err(format!(
                "invalid position {line_no}:{column} in {}",
                line.text()
            ));
        }
        let rule = line.str("rule")?;
        if !matches!(rule, "def_parens" | "call_parens" | "command_parens") {
            return Err(format!("unknown tidy rule `{rule}` in {}", line.text()));
        }
        let message = line.str("message")?;
        rows.push((format!("{file}:{line_no}:{column}"), message));
    }

    let summary_keys: Vec<&str> = summary
        .members()
        .unwrap_or_default()
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    if summary.kind() != "tidy" || summary_keys != ["kind", "check", "files", "changes", "written"]
    {
        return Err(format!("not the `tidy` line: {}", summary.text()));
    }
    let check = summary.bool("check")?;
    let files = summary.int("files")?;
    let changes = summary.int("changes")?;
    let written = summary.bool("written")?;
    if files < 0 {
        return Err(format!("negative `files` {files} in {}", summary.text()));
    }
    if changes != change_lines.len() as i64 {
        return Err(format!(
            "`tidy` changes {changes} does not match {} `tidy_change` lines",
            change_lines.len()
        ));
    }
    if written != (!check && files > 0) {
        return Err(format!(
            "`tidy` written {written} disagrees with check={check}, files={files}"
        ));
    }

    if rows.is_empty() {
        return Ok(String::new());
    }
    let width = rows
        .iter()
        .map(|(prefix, _)| prefix.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for (prefix, message) in &rows {
        let pad = " ".repeat(width - prefix.chars().count());
        out.push_str(&format!("{prefix}{pad}  {message}\n"));
    }
    let files_text = counted(files, "file");
    let changes_text = counted(changes, "change");
    if check {
        out.push_str(&format!("{files_text} would change, {changes_text}\n"));
    } else {
        out.push_str(&format!("tidied {files_text}, {changes_text}\n"));
    }
    Ok(out)
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected `{}`", byte as char))
        }
    }

    fn word(&mut self, word: &str, value: Value) -> Result<Value, String> {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err("unexpected text".to_string())
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(Value::Str(self.string()?)),
            Some(b't') => self.word("true", Value::Bool(true)),
            Some(b'f') => self.word("false", Value::Bool(false)),
            Some(b'n') => self.word("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b' ' | b'\t' | b'\n' | b'\r') => Err("a space between tokens".to_string()),
            _ => Err("expected a value".to_string()),
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.expect(b'{')?;
        let mut members: Vec<(String, Value)> = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Object(members));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err("expected a key".to_string());
            }
            let key = self.string()?;
            if members.iter().any(|(name, _)| *name == key) {
                return Err(format!("member `{key}` twice"));
            }
            self.expect(b':')?;
            let value = self.value()?;
            members.push((key, value));
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(members));
                }
                _ => return Err("expected `,` or `}`".to_string()),
            }
        }
    }

    fn array(&mut self) -> Result<Value, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.value()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err("expected `,` or `]`".to_string()),
            }
        }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        let digits = |reader: &mut Reader| {
            let from = reader.pos;
            while matches!(reader.peek(), Some(b'0'..=b'9')) {
                reader.pos += 1;
            }
            reader.pos - from
        };
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        if self.peek() == Some(b'0') {
            self.pos += 1;
            if matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("a number with a leading zero".to_string());
            }
        } else if digits(self) == 0 {
            return Err("a number with no digits".to_string());
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if digits(self) == 0 {
                return Err("no digits after `.`".to_string());
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if digits(self) == 0 {
                return Err("no digits in the exponent".to_string());
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
        Ok(Value::Number(text.to_string()))
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.pos;
            while !matches!(self.peek(), None | Some(b'"' | b'\\')) {
                if self.peek().unwrap() < 0x20 || self.peek() == Some(0x7f) {
                    return Err("a control character in a string".to_string());
                }
                self.pos += 1;
            }
            out.push_str(std::str::from_utf8(&self.bytes[start..self.pos]).unwrap());
            match self.peek() {
                None => return Err("an unterminated string".to_string()),
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                _ => {}
            }
            self.pos += 1;
            let escape = self.peek().ok_or("an unterminated escape")?;
            self.pos += 1;
            out.push(match escape {
                b'"' => '"',
                b'\\' => '\\',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => {
                    let hex = self
                        .bytes
                        .get(self.pos..self.pos + 4)
                        .and_then(|hex| std::str::from_utf8(hex).ok())
                        .ok_or("a short `\\u` escape")?;
                    if !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                        return Err("a `\\u` escape not in lower-case hex".to_string());
                    }
                    let code = u32::from_str_radix(hex, 16).unwrap();
                    if !(code < 0x20 || code == 0x7f) || matches!(code, 0x09 | 0x0a | 0x0d) {
                        return Err(format!("`\\u{hex}` for a character written as itself"));
                    }
                    self.pos += 4;
                    char::from_u32(code).unwrap()
                }
                other => return Err(format!("the escape `\\{}`", other as char)),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_kind_of_value() {
        let value = parse_line(
            r#"{"kind":"x","a":[1,-2.5e-3,true,false,null],"s":"\"\\\n\r\t\u0001é","o":{}}"#,
        )
        .unwrap();
        assert_eq!(value.kind(), "x");
        assert_eq!(
            value.array("a").unwrap()[1],
            Value::Number("-2.5e-3".into())
        );
        assert_eq!(value.str("s").unwrap(), "\"\\\n\r\t\u{1}é");
        assert_eq!(
            value.text(),
            r#"{"kind":"x","a":[1,-2.5e-3,true,false,null],"s":"\"\\\n\r\t\u0001é","o":{}}"#
        );
    }

    #[test]
    fn refuses_what_midnight_does_not_write() {
        for line in [
            r#"{"a": 1}"#,
            r#"{"a":1,"a":2}"#,
            r#"{"a":"\/"}"#,
            r#"{"a":"\u001B"}"#,
            concat!(r#"{"a":""#, "\\", r#"u0041"}"#),
            r#"{"a":"\u000a"}"#,
            "{\"a\":\"\t\"}",
            r#"{"a":01}"#,
            r#"{"a":1.}"#,
            r#"[1]"#,
            r#"{"a":1}x"#,
            r#"{"a":NaN}"#,
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
    }

    #[test]
    fn a_form_begins_with_the_midnight_line() {
        let first = format!(
            "{{\"kind\":\"midnight\",\"format\":3,\"version\":\"{}\"}}\n",
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(parse_form(&first).unwrap(), vec![]);
        let lines = parse_form(&format!("{first}{{\"kind\":\"x\"}}\n")).unwrap();
        assert_eq!(lines[0].kind(), "x");
        assert!(parse_form("{\"kind\":\"x\"}\n").is_err());
        assert!(parse_form(&format!("{first}{{\"k\":1}}\n")).is_err());
        assert!(parse_form(first.trim_end()).is_err());
        assert!(parse_form("").is_err());
    }

    #[test]
    fn formats_image_values_strictly() {
        for (json, expected) in [
            (r#"{}"#, "Image()"),
            (r#"{"name":"HERO","flip_x":false,"flip_y":false}"#, "HERO"),
            (
                r#"{"name":"HERO","flip_x":true,"flip_y":false}"#,
                "HERO.flip_x",
            ),
            (
                r#"{"name":"HERO","flip_x":false,"flip_y":true}"#,
                "HERO.flip_y",
            ),
            (
                r#"{"name":"HERO","flip_x":true,"flip_y":true}"#,
                "HERO.flip_x.flip_y",
            ),
            (
                r#"{"name":"MOTH","frame":0,"flip_x":false,"flip_y":false}"#,
                "MOTH[0]",
            ),
            (
                r#"{"name":"MOTH","frame":2,"flip_x":true,"flip_y":false}"#,
                "MOTH[2].flip_x",
            ),
            (
                r#"{"name":"MOTH","frame":2,"flip_x":true,"flip_y":true}"#,
                "MOTH[2].flip_x.flip_y",
            ),
            (
                r#"{"name":"HERO","flip_x":false,"flip_y":false,"turn":"cw"}"#,
                "HERO.turn_cw",
            ),
            (
                r#"{"name":"HERO","flip_x":false,"flip_y":false,"turn":"ccw"}"#,
                "HERO.turn_ccw",
            ),
            (
                r#"{"name":"HERO","flip_x":true,"flip_y":false,"turn":"cw"}"#,
                "HERO.flip_x.turn_cw",
            ),
            (
                r#"{"name":"HERO","flip_x":true,"flip_y":false,"turn":"ccw"}"#,
                "HERO.flip_x.turn_ccw",
            ),
            (
                r#"{"name":"MOTH","frame":2,"flip_x":true,"flip_y":false,"turn":"cw"}"#,
                "MOTH[2].flip_x.turn_cw",
            ),
        ] {
            let value = parse_line(json).unwrap();
            assert_eq!(image_text(&value).as_deref(), Ok(expected), "{json}");
        }

        for bad in [
            r#"{"flip_x":false,"name":"HERO","flip_y":false}"#,
            r#"{"name":"MOTH","flip_x":true,"frame":2,"flip_y":false}"#,
            r#"{"name":"HERO","flip_x":false}"#,
            r#"{"name":"HERO","flip_x":false,"flip_y":false,"extra":1}"#,
            r#"{"name":"MOTH","frame":-1,"flip_x":false,"flip_y":false}"#,
            r#"{"name":"MOTH","frame":2.0,"flip_x":false,"flip_y":false}"#,
            r#"{"name":"hero","flip_x":false,"flip_y":false}"#,
            r#"{"name":"HERO","flip_x":1,"flip_y":false}"#,
            r#"{"name":"HERO","flip_x":false,"flip_y":true,"turn":"cw"}"#,
            r#"{"name":"HERO","flip_x":true,"flip_y":true,"turn":"ccw"}"#,
            r#"{"name":"HERO","flip_x":false,"flip_y":false,"turn":"180"}"#,
            r#"{"name":"HERO","turn":"cw","flip_x":false,"flip_y":false}"#,
        ] {
            let value = parse_line(bad).unwrap();
            assert!(image_text(&value).is_err(), "{bad}");
        }
        assert!(image_text(&Value::Null).is_err());
    }

    #[test]
    fn draws_image_in_runtime_text() {
        let line = parse_line(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[16,16,32,255],"count":4,"from":0,"draws":[{"shape":"image","x":40.0,"y":52.5,"image":{"name":"MOTH","frame":2,"flip_x":true,"flip_y":false},"scale":2.0,"color":[255,255,255,255]},{"shape":"image","x":0.0,"y":0.0,"image":{},"scale":1.0,"color":[10,20,30,40]},{"shape":"rect","x":120.0,"y":80.0,"width":8.0,"height":3.0,"color":[24,24,30,140],"angle":0.5},{"shape":"image","x":40.0,"y":52.5,"image":{"name":"CAR","flip_x":true,"flip_y":false,"turn":"cw"},"scale":2.0,"color":[255,255,255,255],"angle":-0.25}]}"#,
        )
        .unwrap();
        let expected = concat!(
            "midnight: drive: draws: 1 tick, 320x200, 4 draws\n",
            "midnight: drive:   Window.background = Color(16, 16, 32, 255)\n",
            "midnight: drive:   Draw.image(40.0, 52.5, MOTH[2].flip_x, 2.0, Color(255, 255, 255, 255))\n",
            "midnight: drive:   Draw.image(0.0, 0.0, Image(), 1.0, Color(10, 20, 30, 40))\n",
            "midnight: drive:   Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)\n",
            "midnight: drive:   Draw.image(40.0, 52.5, CAR.flip_x.turn_cw, 2.0, Color(255, 255, 255, 255), angle: -0.25)\n",
        );
        assert_eq!(runtime_text(&[line]).unwrap(), expected);

        let bad_circle = parse_line(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"count":1,"from":0,"draws":[{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[255,255,255,255],"angle":0.5}]}"#,
        )
        .unwrap();
        assert!(runtime_text(&[bad_circle]).is_err());
    }

    #[test]
    fn draws_ellipses_and_tapered_lines_in_runtime_text() {
        let line = parse_line(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"count":4,"from":0,"draws":[{"shape":"ellipse","x":240.0,"y":238.0,"rx":78.0,"ry":9.0,"color":[20,40,20,110]},{"shape":"ellipse","x":1.0,"y":2.0,"rx":3.0,"ry":4.0,"color":[1,2,3,4],"angle":-0.5,"z":2.0},{"shape":"line","x1":240.0,"y1":236.0,"x2":240.0,"y2":190.0,"width":14.0,"color":[78,56,40,255],"end_width":8.68},{"shape":"line","x1":0.0,"y1":0.0,"x2":1.0,"y2":1.0,"width":2.0,"color":[1,1,1,255],"end_width":0.0,"z":-1.0}]}"#,
        )
        .unwrap();
        let expected = concat!(
            "midnight: drive: draws: 1 tick, 320x200, 4 draws\n",
            "midnight: drive:   Window.background = Color(0, 0, 0, 255)\n",
            "midnight: drive:   Draw.ellipse(240.0, 238.0, 78.0, 9.0, Color(20, 40, 20, 110))\n",
            "midnight: drive:   Draw.ellipse(1.0, 2.0, 3.0, 4.0, Color(1, 2, 3, 4), angle: -0.5, z: 2.0)\n",
            "midnight: drive:   Draw.line(240.0, 236.0, 240.0, 190.0, 14.0, Color(78, 56, 40, 255), end_width: 8.68)\n",
            "midnight: drive:   Draw.line(0.0, 0.0, 1.0, 1.0, 2.0, Color(1, 1, 1, 255), end_width: 0.0, z: -1.0)\n",
        );
        assert_eq!(runtime_text(&[line]).unwrap(), expected);

        for bad in [
            r#"{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[255,255,255,255],"end_width":0.5}"#,
            r#"{"shape":"line","x1":0.0,"y1":0.0,"x2":1.0,"y2":1.0,"width":2.0,"color":[1,1,1,255],"z":1.0,"end_width":0.5}"#,
            r#"{"shape":"line","x1":0.0,"y1":0.0,"x2":1.0,"y2":1.0,"width":2.0,"color":[1,1,1,255],"angle":0.5}"#,
            r#"{"shape":"ellipse","x":1.0,"y":2.0,"rx":3.0,"color":[1,2,3,4]}"#,
        ] {
            let answer = format!(
                r#"{{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"count":1,"from":0,"draws":[{bad}]}}"#
            );
            assert!(
                runtime_text(&[parse_line(&answer).unwrap()]).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn draws_gradients_in_runtime_text() {
        let line = parse_line(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"count":3,"from":0,"draws":[{"shape":"ellipse","x":240.0,"y":238.0,"rx":78.0,"ry":9.0,"color":[20,40,20,110],"gradient":"out","to":[20,40,20,0]},{"shape":"line","x1":240.0,"y1":236.0,"x2":240.0,"y2":190.0,"width":14.0,"color":[97,70,50,255],"gradient":"out","to":[55,39,28,255],"end_width":8.68,"z":1.0},{"shape":"rect","x":0.0,"y":0.0,"width":480.0,"height":236.0,"color":[70,110,180,255],"gradient":"down","to":[220,220,230,255],"angle":0.5}]}"#,
        )
        .unwrap();
        let expected = concat!(
            "midnight: drive: draws: 1 tick, 320x200, 3 draws\n",
            "midnight: drive:   Window.background = Color(0, 0, 0, 255)\n",
            "midnight: drive:   Draw.ellipse(240.0, 238.0, 78.0, 9.0, Gradient.out(Color(20, 40, 20, 110), Color(20, 40, 20, 0)))\n",
            "midnight: drive:   Draw.line(240.0, 236.0, 240.0, 190.0, 14.0, Gradient.out(Color(97, 70, 50, 255), Color(55, 39, 28, 255)), end_width: 8.68, z: 1.0)\n",
            "midnight: drive:   Draw.rect(0.0, 0.0, 480.0, 236.0, Gradient.down(Color(70, 110, 180, 255), Color(220, 220, 230, 255)), angle: 0.5)\n",
        );
        assert_eq!(runtime_text(&[line]).unwrap(), expected);

        for bad in [
            r#"{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"gradient":"up","to":[1,2,3,4]}"#,
            r#"{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"gradient":"out"}"#,
            r#"{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"to":[1,2,3,4]}"#,
            r#"{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"to":[1,2,3,4],"gradient":"out"}"#,
            r#"{"shape":"text","x":1.0,"y":2.0,"text":"a","size":3.0,"color":[1,2,3,4],"gradient":"out","to":[1,2,3,4]}"#,
        ] {
            let answer = format!(
                r#"{{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"count":1,"from":0,"draws":[{bad}]}}"#
            );
            assert!(
                runtime_text(&[parse_line(&answer).unwrap()]).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn draws_light_states_in_runtime_text() {
        let line = parse_line(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"view":{"mode":"window","filter":"Smooth"},"states":[{"layer":1,"blend":"Add"},{"layer":1,"filter":"Crisp","blend":"Add"},{"layer":2}],"count":4,"from":0,"draws":[{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"state":0},{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"state":1},{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"state":2},{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"state":0}]}"#,
        )
        .unwrap();
        let expected = concat!(
            "midnight: drive: draws: 1 tick, 320x200, 4 draws\n",
            "midnight: drive:   Window.background = Color(0, 0, 0, 255)\n",
            "midnight: drive:   View.filter = Filter::Smooth\n",
            "midnight: drive:   View.state(layer: 1, blend: Blend::Add)\n",
            "midnight: drive:   Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))\n",
            "midnight: drive:   View.state(layer: 1, filter: Filter::Crisp, blend: Blend::Add)\n",
            "midnight: drive:   Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))\n",
            "midnight: drive:   View.state(layer: 2, filter: Filter::Smooth, blend: Blend::Over)\n",
            "midnight: drive:   Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))\n",
            "midnight: drive:   View.state(layer: 1, blend: Blend::Add)\n",
            "midnight: drive:   Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 4))\n",
        );
        assert_eq!(runtime_text(&[line]).unwrap(), expected);

        for bad in [
            r#"{"layer":1,"blend":"Over"}"#,
            r#"{"layer":1,"blend":"add"}"#,
            r#"{"layer":1,"blend":"Add","filter":"Crisp"}"#,
            r#"{"layer":0,"blend":1}"#,
        ] {
            let answer = format!(
                r#"{{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"states":[{bad}],"count":1,"from":0,"draws":[{{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,4],"state":0}}]}}"#
            );
            assert!(
                runtime_text(&[parse_line(&answer).unwrap()]).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn gradient_leaves_match_between_text_and_json() {
        let text = "Gradient.down(Color(r: 70, g: 110, b: 180, a: 255), Color(r: 220, g: 220, b: 230, a: 255))";
        let json =
            parse_line(r#"{"gradient":"down","from":[70,110,180,255],"to":[220,220,230,255]}"#)
                .unwrap();
        let mut leaves = Vec::new();
        json_leaves(&json, &mut leaves);
        assert_eq!(text_leaves(text), leaves);
        assert_eq!(leaves[0], "s:down");
    }

    #[test]
    fn image_leaves_match_between_text_and_json() {
        for (text, json) in [
            ("Image()", r#"{}"#),
            ("HERO", r#"{"name":"HERO","flip_x":false,"flip_y":false}"#),
            (
                "MOTH[2].flip_x.flip_y",
                r#"{"name":"MOTH","frame":2,"flip_x":true,"flip_y":true}"#,
            ),
            (
                "HERO.turn_cw",
                r#"{"name":"HERO","flip_x":false,"flip_y":false,"turn":"cw"}"#,
            ),
            (
                "MOTH[2].flip_x.turn_ccw",
                r#"{"name":"MOTH","frame":2,"flip_x":true,"flip_y":false,"turn":"ccw"}"#,
            ),
            (
                "Moth(img: MOTH[2].flip_x, alt: Image(), plain: HERO, flip: HERO.flip_y, pics: [Image(), MOTH[0].flip_x.flip_y], x: 1.5)",
                r#"{"img":{"name":"MOTH","frame":2,"flip_x":true,"flip_y":false},"alt":{},"plain":{"name":"HERO","flip_x":false,"flip_y":false},"flip":{"name":"HERO","flip_x":false,"flip_y":true},"pics":[{},{"name":"MOTH","frame":0,"flip_x":true,"flip_y":true}],"x":1.5}"#,
            ),
            ("Flags()", r#"{}"#),
        ] {
            let value = parse_line(json).unwrap();
            let mut from_json = Vec::new();
            json_leaves(&value, &mut from_json);
            assert_eq!(text_leaves(text), from_json, "{text}");
        }

        let plain = concat!(
            "midnight: drive: query Moth: 1 tick, 1 row\n",
            "midnight: drive:   Entity(0v1) Moth(img: MOTH[2].flip_x.flip_y, alt: Image(), x: 1.5)\n",
            "midnight: drive: resource Art: 1 tick, Art(hero: HERO, empty: Image())\n",
            "midnight: drive: resource Flags: 1 tick, Flags()\n",
        );
        let json_lines = vec![
            parse_line(
                r#"{"kind":"answer","name":"query","command":"query Moth","line":1,"tick":1,"count":1,"from":0,"rows":[{"entity":"Entity(0v1)","Moth":{"img":{"name":"MOTH","frame":2,"flip_x":true,"flip_y":true},"alt":{},"x":1.5}}]}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"answer","name":"resource","command":"resource Art","line":2,"tick":1,"resource":"Art","fields":{"hero":{"name":"HERO","flip_x":false,"flip_y":false},"empty":{}}}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"answer","name":"resource","command":"resource Flags","line":3,"tick":1,"resource":"Flags","fields":{}}"#,
            )
            .unwrap(),
        ];
        assert_eq!(runtime_text(&json_lines).unwrap(), with_leaves(plain));
    }

    #[test]
    fn assets_text_with_and_without_sheets() {
        let with_sheet = vec![
            parse_line(
                r#"{"kind":"asset","file":"moths.12am","line":2,"name":"MOTH","type":"sheet","width":64,"height":16,"crc":"9a0c41d7","path":"art/moth.png","cell_width":16,"cell_height":16,"frames":4,"columns":4}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"asset","file":"moths.12am","line":3,"name":"MOON","type":"image","width":24,"height":24,"crc":"0f3be2a1","path":"art/moon.png"}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"asset","file":"moths.12am","line":6,"name":"LAMP","type":"image","width":8,"height":12,"crc":"51c7d09e"}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"asset","file":"moths.12am","line":21,"name":"STAR","type":"image","width":5,"height":5,"crc":"77e0a6b2"}"#,
            )
            .unwrap(),
            parse_line(r#"{"kind":"assets","count":4,"texels":1721,"limit":33554432}"#).unwrap(),
        ];
        let expected_with_sheet = concat!(
            "moths.12am:2   MOTH  sheet  64x16  \"art/moth.png\"  4 frames of 16x16, 4 a row  crc 9a0c41d7\n",
            "moths.12am:3   MOON  image  24x24  \"art/moon.png\"                              crc 0f3be2a1\n",
            "moths.12am:6   LAMP  image  8x12   written                                     crc 51c7d09e\n",
            "moths.12am:21  STAR  image  5x5    written                                     crc 77e0a6b2\n",
            "4 declarations, 1721 texels of 33554432\n",
        );
        assert_eq!(assets_text(&with_sheet).unwrap(), expected_with_sheet);

        let without_sheet = vec![
            parse_line(
                r#"{"kind":"asset","file":"a.12am","line":1,"name":"HERO","type":"image","width":16,"height":16,"crc":"01234567","path":"art/hero.png"}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"asset","file":"a.12am","line":10,"name":"DOT","type":"image","width":2,"height":2,"crc":"89abcdef"}"#,
            )
            .unwrap(),
            parse_line(r#"{"kind":"assets","count":2,"texels":260,"limit":33554432}"#).unwrap(),
        ];
        let expected_without_sheet = concat!(
            "a.12am:1   HERO  image  16x16  \"art/hero.png\"    crc 01234567\n",
            "a.12am:10  DOT   image  2x2    written           crc 89abcdef\n",
            "2 declarations, 260 texels of 33554432\n",
        );
        assert_eq!(assets_text(&without_sheet).unwrap(), expected_without_sheet);

        let zero =
            vec![parse_line(r#"{"kind":"assets","count":0,"texels":0,"limit":33554432}"#).unwrap()];
        assert_eq!(
            assets_text(&zero).unwrap(),
            "0 declarations, 0 texels of 33554432\n"
        );

        let one = vec![
            parse_line(
                r#"{"kind":"asset","file":"one.12am","line":1,"name":"ONE","type":"sheet","width":1,"height":1,"crc":"00000001","path":"one.png","cell_width":1,"cell_height":1,"frames":1,"columns":1}"#,
            )
            .unwrap(),
            parse_line(r#"{"kind":"assets","count":1,"texels":1,"limit":33554432}"#).unwrap(),
        ];
        assert_eq!(
            assets_text(&one).unwrap(),
            concat!(
                "one.12am:1  ONE  sheet  1x1  \"one.png\"  1 frame of 1x1, 1 a row  crc 00000001\n",
                "1 declaration, 1 texel of 33554432\n",
            )
        );

        assert!(assets_text(&[]).is_err());
        let bad_count =
            vec![parse_line(r#"{"kind":"assets","count":1,"texels":0,"limit":33554432}"#).unwrap()];
        assert!(assets_text(&bad_count).is_err());
        let bad_order = vec![
            parse_line(
                r#"{"kind":"asset","file":"a.12am","line":1,"name":"X","type":"image","path":"a.png","width":1,"height":1,"crc":"00000000"}"#,
            )
            .unwrap(),
            parse_line(r#"{"kind":"assets","count":1,"texels":1,"limit":33554432}"#).unwrap(),
        ];
        assert!(assets_text(&bad_order).is_err());
    }

    #[test]
    fn tidy_text_formats_and_validates() {
        let clean_write = vec![
            parse_line(r#"{"kind":"tidy","check":false,"files":0,"changes":0,"written":false}"#)
                .unwrap(),
        ];
        assert_eq!(tidy_text(&clean_write).unwrap(), "");

        let clean_check = vec![
            parse_line(r#"{"kind":"tidy","check":true,"files":0,"changes":0,"written":false}"#)
                .unwrap(),
        ];
        assert_eq!(tidy_text(&clean_check).unwrap(), "");

        let one_write = vec![
            parse_line(
                r#"{"kind":"tidy_change","file":"a.12am","line":1,"column":8,"rule":"def_parens","message":"removed `()` on `def foo`"}"#,
            )
            .unwrap(),
            parse_line(r#"{"kind":"tidy","check":false,"files":1,"changes":1,"written":true}"#)
                .unwrap(),
        ];
        assert_eq!(
            tidy_text(&one_write).unwrap(),
            "a.12am:1:8  removed `()` on `def foo`\ntidied 1 file, 1 change\n"
        );

        let many_check = vec![
            parse_line(
                r#"{"kind":"tidy_change","file":"café.12am","line":4,"column":10,"rule":"def_parens","message":"removed `()` on `def reset`"}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"tidy_change","file":"move.12am","line":18,"column":14,"rule":"call_parens","message":"removed `()` on `e.despawn`"}"#,
            )
            .unwrap(),
            parse_line(
                r#"{"kind":"tidy_change","file":"move.12am","line":25,"column":6,"rule":"command_parens","message":"removed parentheses on `spawn`"}"#,
            )
            .unwrap(),
            parse_line(r#"{"kind":"tidy","check":true,"files":2,"changes":3,"written":false}"#)
                .unwrap(),
        ];
        assert_eq!(
            tidy_text(&many_check).unwrap(),
            concat!(
                "café.12am:4:10   removed `()` on `def reset`\n",
                "move.12am:18:14  removed `()` on `e.despawn`\n",
                "move.12am:25:6   removed parentheses on `spawn`\n",
                "2 files would change, 3 changes\n",
            )
        );

        assert!(tidy_text(&[]).is_err());
        for bad in [
            &[r#"{"kind":"tidy","check":true,"files":1,"changes":0,"written":true}"#][..],
            &[r#"{"kind":"tidy","check":false,"files":1,"changes":0,"written":false}"#],
            &[r#"{"kind":"tidy","check":false,"files":0,"changes":1,"written":false}"#],
            &[
                r#"{"kind":"tidy_change","file":"a.12am","line":1,"column":8,"rule":"other","message":"x"}"#,
                r#"{"kind":"tidy","check":false,"files":1,"changes":1,"written":true}"#,
            ],
            &[
                r#"{"kind":"tidy_change","file":"a.12am","line":0,"column":8,"rule":"def_parens","message":"x"}"#,
                r#"{"kind":"tidy","check":false,"files":1,"changes":1,"written":true}"#,
            ],
            &[
                r#"{"kind":"tidy_change","file":"a.12am","column":8,"line":1,"rule":"def_parens","message":"x"}"#,
                r#"{"kind":"tidy","check":false,"files":1,"changes":1,"written":true}"#,
            ],
        ] {
            let values: Vec<Value> = bad.iter().map(|line| parse_line(line).unwrap()).collect();
            assert!(tidy_text(&values).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn draws_view_states_and_z_round_trip_and_reject_bad_schema() {
        let good = parse_line(concat!(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":640,"height":400,"background":[16,16,32,255],"#,
            r#""view":{"mode":"integer","width":320,"height":200,"letterbox":[4,4,10,255],"filter":"Pixel"},"#,
            r#""states":[{"layer":0,"camera":{"x":160.0,"y":100.0,"zoom":1.5,"angle":0.0}},{"layer":10,"filter":"Crisp"}],"#,
            r#""count":2,"from":0,"draws":["#,
            r#"{"shape":"image","x":135.5,"y":44.5,"image":{"name":"CAR","flip_x":false,"flip_y":false},"scale":2.0,"color":[235,76,66,255],"angle":0.0,"z":48.0,"state":0},"#,
            r#"{"shape":"text","x":8.0,"y":8.0,"text":"HI","size":12.0,"color":[255,255,255,255],"state":1}"#,
            r#"]}"#,
        ))
        .unwrap();
        assert_eq!(
            runtime_text(&[good]).unwrap(),
            concat!(
                "midnight: drive: draws: 1 tick, 640x400, 2 draws\n",
                "midnight: drive:   Window.background = Color(16, 16, 32, 255)\n",
                "midnight: drive:   View.integer(320, 200)\n",
                "midnight: drive:   View.letterbox = Color(4, 4, 10, 255)\n",
                "midnight: drive:   View.filter = Filter::Pixel\n",
                "midnight: drive:   View.state(layer: 0, camera: Camera2D(x: 160.0, y: 100.0, zoom: 1.5, angle: 0.0))\n",
                "midnight: drive:   Draw.image(135.5, 44.5, CAR, 2.0, Color(235, 76, 66, 255), angle: 0.0, z: 48.0)\n",
                "midnight: drive:   View.state(layer: 10, camera: screen, filter: Filter::Crisp)\n",
                "midnight: drive:   Draw.text(8.0, 8.0, \"HI\", 12.0, Color(255, 255, 255, 255))\n",
            )
        );

        let window_smooth = parse_line(concat!(
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"#,
            r#""view":{"mode":"window","filter":"Smooth"},"#,
            r#""count":1,"from":0,"draws":[{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,255],"z":-0.0}]}"#,
        ))
        .unwrap();
        assert_eq!(
            runtime_text(&[window_smooth]).unwrap(),
            concat!(
                "midnight: drive: draws: 1 tick, 320x200, 1 draw\n",
                "midnight: drive:   Window.background = Color(0, 0, 0, 255)\n",
                "midnight: drive:   View.filter = Filter::Smooth\n",
                "midnight: drive:   Draw.circle(1.0, 2.0, 3.0, Color(1, 2, 3, 255), z: -0.0)\n",
            )
        );

        for bad in [
            // `filter: "Crisp"` must be omitted from `view`.
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"view":{"mode":"fit","width":320,"height":200,"letterbox":[0,0,0,255],"filter":"Crisp"},"count":0,"from":0,"draws":[]}"#,
            // `mode: "window"` requires `filter`.
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"view":{"mode":"window"},"count":0,"from":0,"draws":[]}"#,
            // Empty `states` must be omitted.
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"states":[],"count":0,"from":0,"draws":[]}"#,
            // Unused entry in `states`.
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"states":[{"layer":1},{"layer":2}],"count":1,"from":0,"draws":[{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,255],"state":0}]}"#,
            // Wrong key order (`state` before `z`).
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"states":[{"layer":1}],"count":1,"from":0,"draws":[{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,255],"state":0,"z":1.0}]}"#,
            // Wrong top-level key order (`states` before `view`).
            r#"{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":320,"height":200,"background":[0,0,0,255],"states":[{"layer":1}],"view":{"mode":"expand","width":320,"height":200},"count":1,"from":0,"draws":[{"shape":"circle","x":1.0,"y":2.0,"radius":3.0,"color":[1,2,3,255],"state":0}]}"#,
        ] {
            let value = parse_line(bad).unwrap();
            assert!(runtime_text(&[value]).is_err(), "{bad}");
        }
    }
}
