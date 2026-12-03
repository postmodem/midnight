# JSON output

Midnight's tools write text for people and agents at a shell. Each can
also write JSON lines, for programs that read what Midnight says: the
compiler with `--format json`, a built program with `MIDNIGHT_FORMAT=json`.
Both forms are made from the same data and say the same thing; a JSON
line may say more (a byte offset, an end position, the filters of a
loop), never less. A program written in Midnight never needs this page.

## Stability

A reader skips a kind it does not know and members it does not know.
Within one `format`, a later version may add kinds, optional members,
values of a string member that lists alternatives (such as `runs`), and
the form of a value of a type the language gains, and changes nothing else:
a member is never removed, renamed or given another type, and its meaning
does not change. Each kind has one shape: what a line says is told by its
kind, never by which members it has. Anything else raises `format`.

## Lines

A JSON form is a sequence of lines, each one JSON object (RFC 8259) in
UTF-8, ended by `\n`, with no newline inside it. Each object has a string
member `kind` that says what it is, and comes first; the other members
follow in the order this page lists them, with no space between tokens.

- **Keys** are lower case with underscores, in the words of the reference.
  A key that names a component or a field is its name as declared.
- **Strings** escape `"` and `\` with a backslash, write `\n`, `\r` and
  `\t` as such, every other byte below 0x20 and 0x7f as `\u00xx` (lower
  case), and every other character as itself. A byte of a command line or
  a file name that is not part of valid UTF-8 is written as U+FFFD.
- **Optional members** are absent when they have no value, never `null`.
  Every other member is always present. An array may be empty.

The first line of every JSON form, from the compiler and from a program,
is

```json
{"kind":"midnight","format":3,"version":"0.19.0"}
```

`format` is the version of the forms on this page, an integer; `version`
is the compiler's, the one that built the program. `format` 2 came with
Midnight 0.11, when a `draws` answer began to list a page of a frame's
draws rather than all of them; `format` 3 came with Midnight 0.14, when
`gpu_cpu_block` renamed `each` to `every`.

### Numbers

- Counts, sizes, line numbers, ticks and bytes are integers.
- An `Int` is its exact decimal digits. A reader that keeps numbers in a
  64-bit float (JavaScript's `Number`) reads values beyond ±2^53
  inexactly.
- A `Float` is the text `to_s` gives it, a JSON number for every finite
  value. `NaN`, `Infinity` and `-Infinity` are the strings `"NaN"`,
  `"Infinity"` and `"-Infinity"`.
- A `Float32` is the shortest text that reads back as the same 32-bit
  value, whether read as a 32-bit number or as a 64-bit number rounded to
  32 bits; non-finite values as for `Float`. It differs from the shortest
  32-bit text for two values only, `7.038531e-26` and its negative, which
  a 64-bit reader would round to the next 32-bit value; they are written
  `7.0385307e-26` and `-7.0385307e-26`. The text forms of `draws`, `query`
  and `resource` use the same rule.

A `Color` is an array of its four bytes, `[r, g, b, a]`. A `Gradient` is
the object `{"gradient":"down","from":[r,g,b,a],"to":[r,g,b,a]}`, with
`"gradient"` one of `"down"`, `"right"` and `"out"` and its two colors in
the order of the constructor's arguments. An entity is the
string `to_s` gives it: `"Entity(3v1)"`, `"Entity(none)"`. An `Image` is an
object of optional members, in this order: `name` (the declared name),
`frame` (for a frame of a sheet, from 0), `flip_x` and `flip_y` (`true` or
`false`), and `turn` (`"cw"` or `"ccw"`, omitted when the image is not
quarter-turned). Whenever `turn` is present, `flip_y` is `false`; a
180-degree turn (`turn_180`) is written with `"flip_x":true,"flip_y":true`
and no `turn`. The empty image has none of them and is `{}`; every other
image of this version has `name`, `flip_x` and `flip_y`.

## The compiler

`--format json` is an option of `check`, `build`, `run`, `plan`, `loops`,
`assets`, `tidy`, `session` and `drive`. The JSON goes where the text goes:
diagnostics and the compiler's own messages on standard error, `plan`,
`loops`, `assets`, `tidy` and `session list` on standard output. The first
line comes before anything else, on standard error for `check`, `build`,
`run`, `session start`, `session stop` and `drive`, and on standard output
for `plan`, `loops`, `assets`, `tidy` and `session list`; when one of those
finds errors it writes the first line to standard error too. Exit statuses
are those of the text form.

### `error`

One line per diagnostic, in the order of the text, at most 20:

```json
{"kind":"error","message":"unknown component `Postion`","label":"did you mean `Position`?","file":"move.12am","start":{"line":14,"column":8,"byte":312},"end":{"line":14,"column":15,"byte":319},"notes":[]}
```

| Member    | Value |
| --------- | ----- |
| `message` | the diagnostic's one line |
| `label`   | optional: the text after the marker |
| `file`    | the file's name as the text prints it, `<built-in>` included |
| `start`, `end` | the offending text: `line` from 1, `column` from 1 in Unicode scalar values (as the text counts them), `byte` from 0 into the file; `end` is just past the text, and equal to `start` for an empty span. The text marks only the first line of a span; these give all of it. |
| `notes`   | an array of `{"message", "file", "start", "end"}`, in order; a note may be in another file |

### `errors`

Follows the diagnostics whenever there is one:
`{"kind":"errors","count":23,"shown":20}`. `count` is the number of
diagnostics, `shown` the number of `error` lines; the text says `note: N
more errors not shown` when they differ. A `check` that finds no error
writes the first line and nothing else.

### The compiler's own messages

| Kind | Members | Text |
| ---- | ------- | ---- |
| `cant_read` | `file`, `message` (the system's reason) | ``midnight: can't read `FILE`: …`` |
| `no_flags` | `variables` (an array of the variables not set), `affects` (`gpu_systems` or `window`), `message` (the text's line after `midnight: `) | the line that says what the program is built without |
| `c_compiler` | `compiler`, `status` (optional: absent when it did not start), `output` (what it wrote on standard error, one string), `kept` (optional: the generated C's path, when it ran and failed), `message` (optional: the system's reason, when it did not start) | the C compiler's failure |
| `cant_write` | `file`, `message` | ``midnight: can't write `FILE`: …`` |
| `build_directory` | `directory`, `message` (optional: absent when every name tried was taken) | ``midnight: can't create a build directory in `DIR` …`` |
| `cant_run` | `message` | `midnight: can't run the program: …` |

### `transfer`

`midnight plan`: one line per transfer, in the order of the text.

```json
{"kind":"transfer","direction":"download","component":"Position","from":{"system":"move","strict":false},"to":{"top_level":true},"rows":false}
```

| Member      | Value |
| ----------- | ----- |
| `direction` | `upload` or `download` |
| `component` | the component's name |
| `from`, `to` | `{"system": NAME, "strict": BOOL}` (plus optional `"render": true` for a render system), or `{"top_level": true}` for the top-level code |
| `rows`      | true when only the rows concerned move |
| `on`        | optional: the structural change the transfer happens because of: `spawn`, `despawn`, `add` or `remove` |

### `loop`

`midnight loops`: one line per loop, in the order of the text.

```json
{"kind":"loop","file":"bounce.12am","line":90,"in":{"def":"render"},"terms":["Position","Glyph"],"with":[],"without":[],"runs":"one_core","reason":"uses a `String` at line 93","rule":1}
```

| Member    | Value |
| --------- | ----- |
| `file`, `line` | where the `every` is |
| `in`      | `{"system": NAME, "gpu": BOOL, "strict": BOOL}` (plus optional `"render": true` for a render system), `{"def": NAME}` (`Vec2.length` for a method), or `{"top_level": true}` |
| `terms`   | the terms' names in order; the text prints them after `every `, joined by `, ` |
| `with`, `without` | the filters' names, which the text does not print |
| `runs`    | `gpu`, `cores` or `one_core` |
| `reason`  | optional: for `one_core`, the text after `one core: ` |
| `rule`    | optional: for `one_core`, the number of the rule of an independent `every` it breaks, as "Several cores" in the reference numbers them |

### `asset`

`midnight assets`: one line per declaration, in the order of the text.

```json
{"kind":"asset","file":"moths.12am","line":2,"name":"MOTH","type":"sheet","width":64,"height":16,"crc":"9a0c41d7","path":"art/moth.png","cell_width":16,"cell_height":16,"frames":4,"columns":4}
```

| Member | Value |
| ------ | ----- |
| `file`, `line` | where the constant is declared |
| `name` | the constant's name |
| `type` | `image` or `sheet` (a later version adds types) |
| `width`, `height` | optional: size in texels (for an image or a sheet) |
| `crc` | optional: CRC-32 of the texels as eight lowercase hex digits (for an image or a sheet) |
| `path` | optional: the path as written in source (absent for a written picture) |
| `cell_width`, `cell_height`, `frames`, `columns` | optional: for a sheet |

### `assets`

Follows the `asset` lines of `midnight assets` (or stands alone when there
are none):

```json
{"kind":"assets","count":4,"texels":1721,"limit":33554432}
```

`count` is the number of declarations; `texels` and `limit` are optional
(always written in this version; a later kind of asset may leave them out).
A program with errors writes its first line and its `error` lines to
standard error, as `plan` does.

### `tidy_change`

`midnight tidy`: one line per logical change on standard output, in output
order.

```json
{"kind":"tidy_change","file":"move.12am","line":4,"column":10,"rule":"def_parens","message":"removed `()` on `def reset`"}
```

| Member | Value |
| ------ | ----- |
| `file` | the file's name as diagnostics print it |
| `line`, `column` | 1-based line and 1-based Unicode scalar column of the edit site |
| `rule` | `"def_parens"`, `"call_parens"` or `"command_parens"` |
| `message` | the same text as `--format text` |

### `tidy`

Follows the `tidy_change` lines of `midnight tidy` on standard output (or
stands alone after the first line when there are no changes):

```json
{"kind":"tidy","check":false,"files":1,"changes":3,"written":true}
```

| Member | Value |
| ------ | ----- |
| `check` | `true` with `--check`, `false` otherwise |
| `files` | integer count of changed (or with `--check`, would-change) files |
| `changes` | integer count of logical changes |
| `written` | `true` if and only if `!check && files > 0` |

When reading, loading, parsing, post-edit re-parsing or writing fails,
`midnight tidy` writes the first line plus `cant_read`, `error` and
`errors`, or `cant_write` to standard error, and writes no `tidy_change` or
`tidy` lines to standard output (standard output holds the first line alone).

## Programs

A built program reads `MIDNIGHT_FORMAT` before any other variable. With
`json` it writes the first line before anything else, and from then on
every line it writes to standard error is a JSON object; `text` (the
default) keeps the text, and any other value is reported once and the
program writes text. Standard output is the program's, byte for byte the
same in both forms. `midnight run --format json` sets the variable for
the program it starts, and `--format text` takes it away; the program's
lines then follow the compiler's, beginning with the program's own first
line.

Standard output is written out before each line on standard error, so
when both go to one pipe the lines arrive in the order they happened. A
line on standard error that does not begin with `{` was written by
something other than Midnight, such as a sanitizer or a driver.

A JSON line has no prefix: the `midnight: TOPIC:` of the text is its
kind.

| Kind | When | Members |
| ---- | ---- | ------- |
| `runtime_error` | a run-time error | `file`, `line`, `message`: the text's three parts |
| `gpu_error` | `midnight: GPU error: …` | `message` |
| `window_error` | `midnight: window error: …` | `message` |
| `out_of_memory` | `midnight: out of memory` | none |
| `buffers_alive` | a debug build's buffers at exit | `count` |
| `unknown_word` | a word a variable does not have | `variable`, `word` |
| `gpu_device` | `MIDNIGHT_GPU=info`, the device | `device` (optional: absent for no device) |
| `gpu_strict` | `MIDNIGHT_GPU=info`, the strict check | `passed`, `difference` (optional: the device and the first difference, when it failed) |
| `gpu_cpu_block` | `MIDNIGHT_GPU=info`, a block on the CPU | `system`, `every`, `reason` |
| `threads` | `MIDNIGHT_THREADS=info`, at start | `threads` |
| `threads_split` | `MIDNIGHT_THREADS=info`, a loop's first split | `file`, `line`, `rows`, `pieces`, `threads` |
| `window_opened` | `MIDNIGHT_WINDOW=info` | `width`, `height`, `pixel_width`, `pixel_height`, `shown` (`headless`, `wayland`, `x11` or `cocoa`), `present` (optional: `mailbox`, `immediate` or `fifo`; absent headless), `driven`, `resizable` (optional: `false` when opened with `resizable: false`, omitted when `true`) |
| `window_event` | `MIDNIGHT_WINDOW=info`, a shown window | `event`: `focused` or `pointer_inside` |
| `stats` | `MIDNIGHT_GPU=stats` | `tick` (the tick the line counts), `uploads`, `downloads`, `rows_up`, `rows_down`, `submissions`, `waits` |
| `answer` | each drive command carried out | below |
| `drive_error` | a command that stops the program | `file`, `line`, `message` |
| `drive_unopened` | a file of commands that can't be opened | `file`, `message` |
| `ready` | a program in a session waits for a command | `tick`, `output_bytes`, `ended` |
| `refused` | a command refused in a session | `command`, `line`, `message` |

`ready` and `refused` are the lines of a [session](language.md#a-session):
`output_bytes` counts every byte the program has written to standard
output, and `ended` is true once the program has reached its end.
`refused` has the command as written and the message of the error a
file would report, without the file and the line.

```json
{"kind":"ready","tick":10,"output_bytes":117,"ended":false}
{"kind":"refused","command":"query Bal","line":3,"message":"query: `Bal` is not a component or tag of this program; it has Ball"}
```

### `answer`

Every answer has `name` (the command's first word), `command` (the line
as written, the spaces around it removed), `line` (its line in the file,
or on standard input in a session, empty lines and comments counted)
and `tick` (the value of `Time.tick` when it is answered: one more than
the tick that last ended), then members by command:

| Command | Members |
| ------- | ------- |
| `tick`, `tick N` | `ran` (the ticks that ran), `ended` (true when the program ended first) |
| `resize`, `scale`, `close`, `quit`, the keyboard and mouse commands | none |
| `render`, `render ALPHA` | `alpha` (`Float`: `1.0` when omitted, or `ALPHA`) |
| `capture FILE` | `file`, `frame_tick`, `pixel_width`, `pixel_height`, `crc` (eight hex digits, as the text) |
| `draws`, `draws from N` | `frame_tick`, `width`, `height`, `background` (a color, with the `a` the program gave it), `view` (optional: present when logical `View` scaling is active or `View.filter` is not `Filter::Crisp`), `states` (optional: per-page deduplicated array of non-default `(layer, camera, filter, blend)` states in order of first appearance among listed draws on this page), `count` (the draws in the frame, all of them), `from` (the first draw listed), `draws`: an array of at most 100 shapes |
| `query …` | `count` (the entities that match, all of them), `from` (the first row listed), `rows`: an array of at most 100 rows |
| `resource NAME` | `resource` (the name), `fields`: the resource as an object |

When `view` is present on a `draws` answer, its members appear in order:
`mode` (`"fit"`, `"integer"`, `"expand"`, or `"window"`), `width` and `height`
(integers, present for `"fit"`, `"integer"`, and `"expand"`), `letterbox` (a
color, present for `"fit"` and `"integer"`), and `filter` (`"Pixel"` or
`"Smooth"`, omitted when `"Crisp"`; required when `mode` is `"window"`). When
`states` is present, each entry has `layer` (an integer), optional `camera`
(`{"x":…,"y":…,"zoom":…,"angle":…}`, 64-bit `Float` numbers or non-finite
strings, omitted for screen space), optional `filter` (`"Crisp"`,
`"Pixel"`, or `"Smooth"`, omitted when equal to `View.filter`), and
optional `blend` (`"Add"`, omitted for `Blend::Over`).

A shape is an object with `shape` (`rect`, `circle`, `ellipse`, `line`,
`triangle`, `text` or `image`) and its arguments in order under the names
of the reference's table (`x`, `y`, `width`, `height`, `radius`, `rx`,
`ry`, `x1` … `y3`, `text`, `size`, `image`, `scale`), each number a
`Float32`, `text` a string and `image` an image object, then `color` (for a
draw painted with a gradient, its first color), optional `gradient`
(`"down"`, `"right"` or `"out"`) and `to` (the second color), both present
exactly when the paint is a gradient, optional `angle` on `rect`, `ellipse`
and `image` (a `Float32`, or `"NaN"`, `"Infinity"`, `"-Infinity"`) when
`angle:` was written, optional `end_width` on `line` (a `Float32`) when
`end_width:` was written, optional `z` (a `Float32`, or `"NaN"`,
`"Infinity"`, `"-Infinity"`) when `z:` was written, and optional `state`
(an integer index into this page's `states` array, omitted for the frame's
default state). A string of any length is written whole.

```json
{"kind":"answer","name":"draws","command":"draws","line":2,"tick":1,"frame_tick":1,"width":64,"height":48,"background":[10,20,30,255],"count":3,"from":0,"draws":[{"shape":"circle","x":10.0,"y":10.0,"radius":2.25,"color":[4,5,6,7]},{"shape":"text","x":4.0,"y":4.5,"text":"SCORE 00040\nLIVES 3","size":24.0,"color":[255,255,255,255]},{"shape":"image","x":40.0,"y":52.5,"image":{"name":"MOTH","frame":2,"flip_x":true,"flip_y":false},"scale":2.0,"color":[255,255,255,255]}]}
```

A rotated rectangle and a quarter-turned, rotated image look like:

```json
{"shape":"rect","x":120.0,"y":80.0,"width":8.0,"height":3.0,"color":[24,24,30,140],"angle":0.5}
{"shape":"image","x":40.0,"y":52.5,"image":{"name":"CAR","flip_x":true,"flip_y":false,"turn":"cw"},"scale":2.0,"color":[255,255,255,255],"angle":-0.25}
```

A turned ellipse painted with a gradient, and a tapered line, look like:

```json
{"shape":"ellipse","x":240.0,"y":238.0,"rx":78.0,"ry":9.0,"color":[20,40,20,110],"gradient":"out","to":[20,40,20,0],"angle":0.05}
{"shape":"line","x1":240.0,"y1":236.0,"x2":240.0,"y2":190.0,"width":14.0,"color":[78,56,40,255],"end_width":8.68}
```

A row of `query` is an object: `entity`, then a member for each
component term, in the order written, named by the component. A
component, struct or resource value is an object of its fields in
declared order (`{}` for none); a list is an array; an enum is its
variant's name as a string; a `String` is a string; `Bool` is `true` or
`false`; numbers, colors, entities and images as in [Numbers](#numbers).

```json
{"kind":"answer","name":"query","command":"query Body","line":3,"tick":4,"count":100000,"from":0,"rows":[{"entity":"Entity(0v1)","Body":{"x":12.5,"y":40.25,"vx":1.0,"vy":0.5}}]}
{"kind":"answer","name":"resource","command":"resource Score","line":4,"tick":4,"resource":"Score","fields":{"points":30,"best":30}}
```

In an answer, `tick` is `Time.tick` when it is answered: one more than
the tick that last ended, or, after `exit` in a system, the tick in
progress. In a `stats` line, `tick` is the tick the line counts.

## Sessions

`midnight session start`, `stop` and `list` and `midnight drive` take
`--format text|json` for their own lines, as the compiler does: with
`json` each writes the first line first, on standard error, or on
standard output for `session list`, whose lines go there. `session start
--format json` also makes the session's program write JSON, and passes
its lines on after the compiler's, beginning with the program's own first
line, as `run --format json` does. `drive` passes the program's lines on
in the session's form, whatever its own.

| Kind | When | Members |
| ---- | ---- | ------- |
| `session` | a session started or stopped | `name`, `event` (`started` or `stopped`), `status` (optional: for `stopped`, the program's status, or 128 plus the signal that ended it) |
| `session_listed` | `midnight session list`, one per session | `name`, `file` (as `session start` was given it), `tick`, `ended` |
| `session_error` | a message of `session` or `drive` | `message`: the text's line after `midnight: ` |

```json
{"kind":"session","name":"catch","event":"started"}
{"kind":"session_listed","name":"catch","file":"examples/catch.12am","tick":10,"ended":false}
{"kind":"session","name":"catch","event":"stopped","status":0}
{"kind":"session_error","message":"no session is running; start one with `midnight session start FILE`"}
```
