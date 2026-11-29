# 0018 — `every` for ECS queries and `Color.hex`

- **Status:** implemented
- **Depends on:** 0014

## Goal

In Midnight 0.13, two unrelated loops share the name `each`:

- Statement-form ECS queries (`each Position, Velocity do |pos, vel|`),
  which iterate entities matching a component query across the world and
  may run in parallel on several cores or on the GPU.
- Method-form list iteration (`names.each do |name|`), which iterates a
  single `[T]` value sequentially in index order.

Meanwhile, `Color` values can only be constructed with decimal channels
(`Color(255, 136, 0)` or `Color(255, 136, 0, 128)`), which makes color
palettes, window backgrounds, and inline `Image` palettes verbose to read
and write compared to standard hex notation.

After this spec:

1. **`every` for ECS queries; `.each` for lists.**
   - ECS queries are written with the reserved keyword `every`:
     `every Position, Velocity, with: Alive, without: Frozen do |pos, vel| … end`.
   - `.each` and `.each_with_index` remain the ordered list iteration
     methods (`names.each do |name| … end`), and `each` is no longer a
     reserved keyword.
   - Writing a statement-form ECS query with `each` (`each Position,
     Velocity do |pos, vel|`, `each with: Alive do |e|`, `each without:
     Frozen do |e|`, `each do |e|`) produces a dedicated parser diagnostic
     directing the author to `every`.
   - Every tool, diagnostic, runtime panic, `midnight loops`,
     `midnight drive`, eval harness `systems` file, and `MIDNIGHT_GPU=info`
     output refers to ECS queries as `every` (renaming `gpu_cpu_block`'s
     `"each"` member to `"every"` and raising JSON `format` from `2` to
     `3`).

2. **Compile-time `Color.hex(...)`.**
   - `Color.hex("#RGB")`, `Color.hex("#RGBA")`, `Color.hex("#RRGGBB")`,
     and `Color.hex("#RRGGBBAA")` construct `Color` values from plain
     hex string literals, validated at compile time and lowered directly
     to `Color(r, g, b, a)` with zero runtime cost and no `String` in TIR.
   - Works everywhere `Color(r, g, b, a)` works: standalone programs with
     no window, ordinary expressions, `Window.background`, `Draw.*`,
     top-level constants, struct/component/resource field defaults,
     written picture palettes (`Image(w, h, [Color.hex("#145a28")], rows)`
     and palette constants), split (`cores`) loops, `gpu system`, and
     `strict gpu system`.

```ruby
BG   = Color.hex("#101020")
GOLD = Color.hex("#fc0")
GLOW = Color.hex("#ff880080")

system move
  every Position, Velocity do |pos, vel|
    pos.x += vel.x * Time.dt
    pos.y += vel.y * Time.dt
  end
end

system draw
  every Position do |pos|
    Draw.circle(pos.x, pos.y, 4, GOLD)
  end
end
```

### How this serves the principles

- **Agents write, people review.** Separating `every` (world-wide ECS
  query, parallel/GPU-eligible) from `.each` (ordered list loop) makes the
  two kinds of iteration immediately distinct at a glance. `Color.hex`
  expresses palettes and UI colors directly in standard CSS hex notation
  without manual base-16 arithmetic.
- **The domain is in the language.** Validating and lowering `Color.hex`
  in the compiler gives exact compile-time errors on typos and lets hex
  colors live inside constants, inline `Image` palettes, split loops, and
  GPU shaders without pulling strings into GPU or parallel code.
- **Fast by construction.** `Color.hex("#ff8800")` compiles to the exact
  same four `UInt8` fields as `Color(255, 136, 0, 255)` with zero runtime
  parsing or allocation.
- **Errors teach.** A statement written `each Pos, Vel do |p, v|` gets a
  pinpoint diagnostic pointing to `every`, and malformed hex strings
  explain the exact missing `#`, non-hex digit, or length.
- **Observable and repeatable.** `midnight loops`, `MIDNIGHT_GPU=info`,
  and `docs/json.md` (`format: 3`) use `every` consistently across text
  and JSON outputs.
- **The syntax is Midnight's own.** List `.each` keeps its Ruby meaning,
  while ECS queries take `every` so a world-wide parallel/GPU-eligible
  query looks clearly distinct from sequential list iteration. Before 1.0,
  removing that collision is worth a breaking change.

One principle is worked against, and the design answers it: `Color.hex`
adds a second way to construct a literal `Color` alongside
`Color(r, g, b[, a])`. The two forms serve distinct roles —
`Color(r, g, b[, a])` handles computed channel expressions and defaults,
while `Color.hex("…")` handles literal hex palettes.

### Foundational vs. deferrable choices

**Foundational** (locks in user-facing syntax, semantics, and JSON
contracts):

- `every` is the reserved keyword for ECS queries (replacing `each` in the
  keyword set); `.each` and `.each_with_index` are exclusively list
  iteration methods, and `each` is a normal identifier.
- `gpu_cpu_block` renames its `"each"` member to `"every"` and raises JSON
  `format` from `2` to `3`.
- `Color.hex(...)` accepts a compile-time plain string literal in any of
  the four CSS Color 4 forms (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`,
  required leading `#`, case-insensitive hex digits, `a = 255` when alpha
  is omitted) and desugars to `Color(r, g, b, a)`.

**Deferrable** (can be added later without changing any syntax or contract
here):

- Dynamic/runtime hex parsing (e.g. from user input or files).
- Additional color spaces (`Color.hsl`, `Color.hsv`) or color helper
  methods (`with_alpha`, `lerp`, `to_hex`).
- Hex color literals outside `Color.hex("…")`.

### What this must not preclude

- **Future `Color` namespace constructors and instance methods.**
  Dispatching `Color.*` through a dedicated `color_namespace` helper leaves
  room for `Color.hsl(…)` or named helpers later, while instance methods
  on `Color` values remain open via `record_member`.
- **Future query extensions on `every`.** Keeping `every` structurally
  identical to the previous `each` query syntax (`every Terms, with: …,
  without: … do |params| … end`) preserves full compatibility with future
  query clauses, spatial filters, and render or guard extensions.
- **Future JSON additions within `format: 3`.** Raising `format` to `3`
  for the `"each"` → `"every"` rename preserves `docs/json.md`'s
  additive-only Stability rules for subsequent changes.

---

## Language Rules

### 1. `every` for ECS queries

#### Keywords

`every` replaces `each` in the language's 35 reserved keywords (`src/lexer.rs`):

- `every` cannot be used as a variable, parameter, field, function, or
  system name (after a `.` it remains a valid member name, matching every
  other keyword).
- `each` is no longer reserved and may be used as a normal lowercase
  identifier (`each = 1`, `def each`, `names.each do |name|`).

#### Query loop syntax and semantics

All ECS query loops use `every` in place of `each`:

```ruby
every Position, Velocity do |pos, vel|
  pos.x += vel.x * Time.dt
  pos.y += vel.y * Time.dt
end

every Entity, Health, with: Enemy, without: Dead do |e, h|
  e.despawn if h.hp <= 0
end
```

Query terms, `with:` / `without:` filters, block parameter rules,
deferred structural changes, parallel splitting (`cores`), and `gpu
system` / `strict gpu system` lowering are completely unchanged.

List iteration keeps `.each` and `.each_with_index`:

```ruby
names.each do |name|
  puts name
end

scores.each_with_index do |s, i|
  puts "#{i}: #{s}"
end
```

#### Statement-form `each` migration diagnostic

In `Parser::statement`, before falling through to `simple()`, if the
current token is `Ident("each")` and the immediately following token on
the same line begins an ECS query — specifically any of:

1. `Const(_)` (e.g. `each Position, Velocity do |p, v|`, `each Entity do |e|`)
2. `Ident("with" | "without")` followed by `Colon` (e.g. `each with: Alive do |e|`, `each without: Frozen do |e|`)
3. `Kw(Kw::Do)` (e.g. `each do |e|`)

the parser reports a dedicated diagnostic rather than falling through to
`bare_argument` or `check_no_do_block`:

- **Span:** the `each` token
- **Message:** ``queries are written with `every`, not `each` ``
- **Label:** ``write `every …`; `.each` is for lists``

Valid identifier uses of `each` (`each = 1`, `each: Int = 1`, `each + 1`,
`each(x)`, `each.to_s`, `each` alone as a tail expression, `each if ok`,
and `xs.each do |x|`) do not match any of the three conditions and parse
normally.

Using `every` where an expression is expected (e.g. `x = every Pos do |p| end`)
produces the existing statement-in-expression diagnostic (replacing
`Kw::Each` with `Kw::Every` in `Parser::primary`).

#### Grammar (`docs/language.md`)

```ebnf
statement   = simple [ ("if" | "unless") expr ]
            | if | unless | case | while | until | loop | every | on
every       = "every" query do_block
```

### 2. `Color.hex(...)`

#### Syntax and accepted formats

```ruby
Color.hex("#RGB")       # 3 hex digits: each nibble duplicated, a = 255
Color.hex("#RGBA")      # 4 hex digits: each nibble duplicated
Color.hex("#RRGGBB")    # 6 hex digits: r, g, b pairs, a = 255
Color.hex("#RRGGBBAA")  # 8 hex digits: r, g, b, a pairs
```

Exact channel decoding:

- `#RGB`: `r = d0 * 17`, `g = d1 * 17`, `b = d2 * 17`, `a = 255`
  (e.g. `Color.hex("#f80")` == `Color(255, 136, 0, 255)`).
- `#RGBA`: `r = d0 * 17`, `g = d1 * 17`, `b = d2 * 17`, `a = d3 * 17`
  (e.g. `Color.hex("#f80c")` == `Color(255, 136, 0, 204)`).
- `#RRGGBB`: `r = d0 * 16 + d1`, `g = d2 * 16 + d3`, `b = d4 * 16 + d5`,
  `a = 255` (e.g. `Color.hex("#102030")` == `Color(16, 32, 48, 255)`).
- `#RRGGBBAA`: `r = d0 * 16 + d1`, `g = d2 * 16 + d3`,
  `b = d4 * 16 + d5`, `a = d6 * 16 + d7`
  (e.g. `Color.hex("#ff880080")` == `Color(255, 136, 0, 128)`).

Rules:

- **Plain string literal only:** The argument must be a single- or
  double-quoted string literal with no interpolation (`plain_string`,
  matching `Image("…")` and `Sheet("…", w, h)`). Variables, constants,
  concatenations, and `#{…}` interpolations are compile errors.
- **Leading `#` required:** `"ff8800"` without `#` is a compile error
  (with a pinpoint hint adding `#`).
- **No whitespace:** Leading, trailing, or internal whitespace (`" #fff"`,
  `"#fff "`, `"#ff 8800"`) is rejected.
- **Case-insensitive ASCII hex digits:** `0`–`9`, `a`–`f`, `A`–`F` are all
  accepted (including mixed case such as `"#Ff88aA"`).
- **Exact positional arity:** Takes exactly 1 positional argument and no
  keyword arguments.
- **Built-in availability:** Using `Color.hex(…)` includes the built-in
  `struct Color` without giving the program a window (matching
  `Color(r, g, b)`).

#### Where `Color.hex(...)` is valid

Because `Color.hex(…)` desugars in the checker directly to the exact same
`tir::ExprKind::Construct` node as `Color(r, g, b, a)` (four `Type::Int`
literal arguments of `Type::Record(color_id)`):

- **Ordinary expressions:** `Draw.rect(…, Color.hex("#fc0"))`,
  `Window.background = Color.hex("#101020")`, `c = Color.hex("#f80c")`,
  `Color.hex("#ff8800").r`, `Color.hex("#ff8800") == Color(255, 136, 0)`.
- **Constants and field defaults:** `INK = Color.hex("#1c1917")`,
  `struct Theme; bg: Color = Color.hex("#101020"); end`,
  `component Tint; c: Color = Color.hex("#fff8"); end`,
  `resource Palette; fg: Color = Color.hex("#fff"); end`.
- **Written picture palettes (`Image(w, h, colors, rows)`):**
  - Inline: `Image(2, 2, [Color.hex("#145a28"), Color.hex("#fff")], ["01", "10"])`
  - Via earlier `Color` constant: `LEAF = Color.hex("#145a28"); Image(2, 2, [LEAF], ["00", "00"])`
  - Via earlier palette constant: `PAL = [Color.hex("#145a28"), Color(255, 255, 255)]; Image(2, 2, PAL, ["01", "10"])`
- **Parallel loops and GPU systems:** Valid in split (`cores`) loops,
  `gpu system`, and `strict gpu system` with zero `Type::String` nodes in
  TIR and identical generated C and WGSL to `Color(r, g, b, a)`.

---

## Diagnostics

All diagnostics follow Midnight's style (one line, lower case, backticks
around source names, no trailing period, Unicode `…` in hints).

### `every` diagnostics

| Situation | Span | Message | Label |
| --- | --- | --- | --- |
| Statement `each Pos, Vel do …` / `each with: …` / `each without: …` / `each do …` | `each` token | ``queries are written with `every`, not `each` `` | ``write `every …`; `.each` is for lists`` |
| All 19 existing ECS-query diagnostics in `src/check/{stmts,members,gpu}.rs` | unchanged | replace ECS `` `each` `` with `` `every` `` (e.g. `` `World.tick` is not allowed inside an `every` ``, `` `World.count` takes the same terms and filters as `every` ``, ``GPU system `name` has no `every` ``, ``statement outside `every` in a GPU system``, `` `every` nested two deep in a GPU system``) | unchanged phrasing with `` `every` `` |
| Runtime panics (`midnight_rt.c`, `midnight_window_state.c`) | runtime line | ``World.tick called inside an `every` ``, ``World.run called inside an `every` ``, ``Window.open called inside an `every` `` | — |
| `midnight drive` unreadable `query` (`midnight_drive.c`) | drive line | `` `query` takes the terms of an `every` `` | — |

List `.each` / `.each_with_index` diagnostics (`DO_BLOCK_TAKERS`,
`list_method`, `loop_stmt`) keep `` `each` `` unchanged.

### `Color.hex` diagnostics

| Situation | Span | Message | Label |
| --- | --- | --- | --- |
| `Color.other` / `Color.rgb(1, 2, 3)` | `name.span` | ``unknown method `other` for the type `Color` `` | ``the type has `Color.hex(…)` and `Color(r, g, b)` `` |
| `Color.hex` (no parens) or `Color.hex()` or `Color.hex(a, b)` | call `span` | `` `Color.hex` takes 1 argument, but … `` (standard `arity`) | — |
| `Color.hex(code: "#fff")` | keyword `span` | `` `Color.hex` takes no keyword arguments `` (standard `no_keywords`) | `pass the value by position` |
| `Color.hex(var)` / `Color.hex(HEX)` / `Color.hex("##{x}")` | argument `span` | ``the argument of `Color.hex` is written out`` | ``write a plain hex string literal, like `Color.hex("#ff8800")` `` |
| `Color.hex("ff8800")` (missing `#`, 3/4/6/8 ASCII hex digits) | argument `span` | ``hex color must start with `#` `` | ``write `Color.hex("#ff8800")` `` |
| `Color.hex("red")` / `Color.hex("")` / `Color.hex(" #fff")` (missing `#`, not 3/4/6/8 ASCII hex digits) | argument `span` | ``hex color must start with `#` `` | ``write `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA` `` |
| `Color.hex("#gggggg")` / `Color.hex("#ff 8800")` / `Color.hex("#fff ")` / `Color.hex("#🎉")` (starts with `#`, non-empty, contains non-ASCII-hex byte) | argument `span` | ``invalid hex color `#gggggg` `` (or `invalid hex color` if the string contains control chars, backticks, or >32 chars) | ``use hex digits `0` to `9`, `a` to `f` or `A` to `F` `` |
| `Color.hex("#")` / `Color.hex("#12")` / `Color.hex("#12345")` (starts with `#`, empty or all ASCII hex digits but length not in `{3, 4, 6, 8}`) | argument `span` | ``invalid hex color `#12` `` (or `invalid hex color` under the same guard) | ``expected `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA` `` |
| Malformed inline `Color.hex(…)` inside `Image(w, h, […], rows)` | argument / item `span` | the exact `Color.hex` diagnostic above (rather than generic `bad_palette`) | same as above |

Validation order in `parse_hex_color(s: &str)`:

1. Require a leading `#` (`s.strip_prefix('#')`). If absent, return
   `MissingHashSuggest` when `matches!(s.len(), 3 | 4 | 6 | 8) &&
   s.bytes().all(|b| b.is_ascii_hexdigit())`, else `MissingHash`.
2. If `rest.is_empty()`, return `WrongLength`.
3. If `!rest.bytes().all(|b| b.is_ascii_hexdigit())`, return `InvalidDigit`.
4. If `!matches!(rest.len(), 3 | 4 | 6 | 8)`, return `WrongLength`.
5. When formatting `InvalidDigit` / `WrongLength`, include `` `{s}` ``
   only when `s.chars().count() <= 32 && !s.chars().any(|c| c.is_control()
   || c == '`')`; otherwise emit `invalid hex color` so every diagnostic
   stays strictly one line.

Outside constant expressions and written picture palettes
(`self.cx.const_use().is_none()`), `color_namespace` probes invalid or
extra arguments (`self.probe`) on unknown `Color.*` methods, wrong arity,
and non-literal arguments so independent errors inside them are reported
in the same pass. Inside constant expressions, field defaults, and `Image`
palettes, arguments are not probed (matching `Image(path)` and
`Sheet(path, …)`), preventing duplicate `not a constant expression`
diagnostics on the same span.

`Checker::const_name` (`src/check/exprs.rs`) stays unchanged (bare `Color`
keeps the standard struct diagnostic ``construct one with `Color(…)` ``).
Update `bad_palette`'s label in `src/check/images.rs` to ``a list of
`Color(r, g, b)` with numbers or `Color.hex("…")`, or a constant written
so``.

---

## Tools, Runtime, and JSON (`format: 3`)

### `midnight loops` (`src/loops.rs`)

- Text column: `every Position, Velocity` (was `each Position, Velocity`).
- Nested-query `one core:` reasons (both text and JSON `reason` string):
  ``in the nested `every` …`` and ``assigns `…` through the nested `every` …``.
- JSON `loop` line keys (`file`, `line`, `in`, `terms`, `with`, `without`,
  `runs`, `reason`, `rule`) are unchanged.

### `MIDNIGHT_GPU=info`, pipeline labels, and JSON `format: 3`

- `src/json.rs`: raise `pub const FORMAT: u32 = 3;` (and update its unit
  test).
- `runtime/midnight_rt.c`: write `"format": 3` in the first line of
  `MIDNIGHT_FORMAT=json`.
- `runtime/midnight_rt.h`: rename `MnGpuBlock.each` → `MnGpuBlock.every`
  (`/* which \`every\` of the system, from 1 */`).
- `src/emit/gpu/lower.rs`, `src/emit/gpu/c.rs`, `src/emit/gpu/wgsl.rs`:
  rename `Block.each` → `Block.every` and update WGSL header comment
  `// system {}, every {}`.
- `runtime/midnight_gpu_host.c`:
  - JSON `gpu_cpu_block`: `{"kind":"gpu_cpu_block","system":"move","every":1,"reason":"…"}`
    (member `"each"` renamed to `"every"`).
  - Text: `midnight: gpu: %s (every %u) runs on the CPU: %s\n`.
- `runtime/midnight_gpu.c`:
  - Pipeline / bind-group / shader labels: `%s (every %u)`.
  - Error message: `can't build the pipeline of %s (every %u)`.
- `docs/json.md`:
  - Update first-line example to `{"kind":"midnight","format":3,"version":"0.14.0"}`
    and record that `format` 3 came with Midnight 0.14 when `gpu_cpu_block`
    renamed `each` to `every`.
  - Update `loop` prose and `gpu_cpu_block` table (`system`, `every`,
    `reason`).

### Eval Harness (`src/bin/midnight-eval/`)

- Update `Task::systems` (`src/bin/midnight-eval/task.rs`) and
  `missing_systems` (`src/bin/midnight-eval/grade.rs`) from `NAME [each]`
  to `NAME [every]` (plus the `copy_assets` unit-test JSON stub in
  `src/bin/midnight-eval/grade.rs` to `"format":3,"version":"0.14.0"`),
  along with `evals/README.md` and `tests/harness/`.

---

## Compiler and Runtime Architecture

### 1. `src/lexer.rs`
- Replace `Kw::Each` (`"each"`) with `Kw::Every` (`"every"`).
- Update `every_keyword_is_reserved` and `keywords_after_a_dot_are_names`
  unit tests.

### 2. `src/ast.rs` and `src/tir.rs`
- Rename `ast::StmtKind::Each` → `ast::StmtKind::Every` and
  `tir::StmtKind::Each` → `tir::StmtKind::Every` (updating both stage
  contracts and every consumer in the same commit).

### 3. `src/parser.rs`
- In `Parser::statement`:
  - Match `T::Kw(Kw::Every) => self.every()?`.
  - Before `self.simple()`, detect `T::Ident("each")` when the immediately
    following token is on the same line
    (`!self.source(Span::new(self.file, start.end, next.span.start)).contains('\n')`)
    and matches `T::Const(_)`, `(T::Ident("with" | "without"), T::Colon)`,
    or `T::Kw(Kw::Do)`, and return the migration diagnostic
    ``queries are written with `every`, not `each` `` /
    ``write `every …`; `.each` is for lists``.
- Rename `Parser::each` → `Parser::every`.
- Replace `Kw::Each` with `Kw::Every` in `Parser::primary`'s
  statement-in-expression match.

### 4. `src/check/` (`members.rs`, `exprs.rs`, `images.rs`, `stmts.rs`, `gpu.rs`, `effects.rs`)
- Add `pub(super) fn parse_hex_color(s: &str) -> Result<[u8; 4], HexColorError>`
  in `src/check/images.rs` (alongside `plain_string` and `parse_color_lit`)
  and a shared `Checker::check_color_hex` helper used by both
  `Checker::color_namespace` and `Checker::parse_palette`.
- In `src/check/members.rs`:
  - Add `"Color" => return self.color_namespace(name, args, span)` in
    `Checker::member()`.
  - Implement `color_namespace`: validate `name.name == "hex"`,
    `no_keywords`, `arity("Color.hex", 1, …)`, and `check_color_hex`
    (probing invalid/extra arguments only when `self.cx.const_use().is_none()`),
    then return `Some(Resolved::Value(mk(ExprKind::Construct([Int(r),
    Int(g), Int(b), Int(a)]), Type::Record(color_id), span)))`. (Lookup
    `color_id` via `self.global("Color")`; `with_builtins` guarantees it
    is present whenever `Color` is referenced.)
  - Update `world_member` (`"inside an \`every\`"`) and `count_query`
    (`"as \`every\`"`).
- In `src/check/exprs.rs`:
  - Add `owner == "Color"` to `Checker::constant_form()` so `Color.hex(…)`
    is accepted in top-level constants and field defaults.
- In `src/check/images.rs`:
  - Extend `parse_palette()` to recognize `Color.hex(…)` (requiring
    `block.is_none()` on `ast::ExprKind::Member`):
    1. **Named palette constant (`PAL`):** after the existing order check
       (`c_order < decl_order`), if `self.const_type(id).is_none()`
       (`force_const` already reported an error on `PAL`), return `None`
       silently without emitting `bad_palette`. Otherwise decode each
       element of `PAL`'s AST list (`Color(…)`, `Color.hex(…)`, or an
       earlier `Color` constant).
    2. **Inline palette list (`[…]`):** for any element whose AST is
       `Color.hex` (with or without parentheses, `block.is_none()`),
       validate and decode it via the shared `check_color_hex` helper
       (without `self.probe`). On failure, record the failure and continue
       scanning the remaining palette items so every malformed inline
       `Color.hex` reports its exact diagnostic without a follow-up
       `bad_palette`. Any other `Color.*` member or `block.is_some()`
       falls through to `bad_palette`.
    3. **Earlier `Color` constant element (`[C]`):** when
       `self.consts[cid.0].decl_order < item_order_limit`, if
       `self.const_type(cid).is_none()` (`force_const` already reported an
       error on `C`), return `None` silently without `bad_palette`.
       Otherwise accept `Color(…)` literals and `Color.hex("…")`
       (`block.is_none()`) as `C`'s AST value; any other valid constant
       (e.g. `C2 = C1` or `N = 5`) reports `bad_palette`.
  - Update `bad_palette`'s label to ``a list of `Color(r, g, b)` with
    numbers or `Color.hex("…")`, or a constant written so``.
- In `src/check/stmts.rs`, `src/check/gpu.rs`, `src/check/effects.rs`,
  `src/plan.rs`, `src/loops.rs`, `src/emit/`:
  - Update `StmtKind::Each` → `StmtKind::Every` and all 19 ECS-query
    diagnostics to `` `every` `` — including `jump` (`it belongs in
    \`while\`, \`until\`, \`loop\`, \`every\`, \`on\` or a \`do\` block`),
    `window_open`, and `loop_body("the \`every\`", …)` in
    `src/check/stmts.rs`.

### 5. `runtime/`, `src/json.rs`, and Test Harnesses
- `src/json.rs`: `FORMAT = 3` and update unit test.
- `runtime/midnight_rt.h`: `MnGpuBlock.every`.
- `runtime/midnight_rt.c`: `"format": 3`, and panics
  ``World.tick called inside an `every` ``,
  ``World.run called inside an `every` ``.
- `runtime/midnight_window_state.c`: panic
  ``Window.open called inside an `every` ``.
- `runtime/midnight_drive.c`: `` `query` takes the terms of an `every` ``.
- `runtime/midnight_gpu_host.c`: `gpu_cpu_block` JSON key `"every"` and
  text `(every %u)`.
- `runtime/midnight_gpu.c`: pipeline label `%s (every %u)` and error
  message `can't build the pipeline of %s (every %u)`.
- `tests/json_lines/mod.rs`: `parse_form` expecting `format: 3`,
  `runtime_text` reading `"every"` and printing `(every {})`, and its unit
  test.
- `tests/suite.rs`: `loop_text` printing `every`, `(every 1)` assertion in
  `a_block_runs_on_the_cpu_only_as_stated`, and drive `query` unreadable
  string.
- `src/bin/midnight-eval/grade.rs`: `missing_systems` and the
  `copy_assets` unit-test JSON stub.

### 6. Documentation, Skill, and Existing Corpus
- Bump version to `0.14.0` in `Cargo.toml`, `0.14` in `docs/language.md`
  (including `## Not in 0.13` → `## Not in 0.14` and its TOC link) and
  `README.md` (including `[Not in 0.14](docs/language.md#not-in-014)`).
- Update `docs/language.md`:
  - Replace ECS `each` with `every` throughout (keywords list, Queries,
    `## Structural changes inside \`every\`` heading and TOC anchor
    `#structural-changes-inside-every`, GPU systems, Several cores,
    Driving, Errors, Grammar, and Not in 0.14), keeping list `.each` and
    `.each_with_index` clearly distinguished.
  - Document `Color.hex("#RGB" | "#RGBA" | "#RRGGBB" | "#RRGGBBAA")` under
    `Color`, under **Defaults** and **Constants** (constant expressions),
    and under written picture palettes.
- Update `docs/json.md`, `docs/running.md`, `docs/building.md`,
  `README.md`, `AGENTS.md`, `bench/README.md`, `skills/midnight/SKILL.md`
  (update `each` → `every` on the `query` bullet and note
  `Color.hex("#RRGGBB")` alongside `Color(255, 255, 255)`, staying at 141
  lines ≤ 150), `evals/README.md`, and `tests/COVERAGE.md`.
- Migrate all 386 `.12am` files with statement-form `each` across
  `examples/`, `bench/`, `tests/{run,fail,panic,plan,loops,json,session}/`,
  all 44 `.loops` files, all affected `tests/fail/*.err` files (ECS
  diagnostics, shifted source lines, and `image_written.err`), all 4
  `tests/panic/*.err` files, `tests/json/*.json`, `tests/json_lines/mod.rs`,
  `tests/suite.rs`, `tests/harness/`, and inline Rust unit tests in `src/`
  (including `src/check/tests/images.rs`).

---

## Tests

- **Lexer & parser unit tests (`src/lexer.rs`, `src/parser/tests.rs`):**
  - `every` is a reserved keyword (`every = 1`, `def every`, `every: Int = 1`,
    `system every` rejected); `xs.every` after `.` is an identifier; `each`
    is a valid variable/parameter/function/system name (`each = 1`,
    `each: Int = 1`, `def each`, `each.each do |x|`).
  - `every Pos, Vel, with: Alive, without: Dead do |p, v| … end` parses to
    `StmtKind::Every`.
  - Statement-form `each Pos, Vel do |p, v|`, `each with: Alive do |e|`,
    `each without: Frozen do |e|`, and `each do |e|` report ``queries are
    written with `every`, not `each` ``.
  - `each = 1`, `each + 1`, `each(1)`, `xs.each do |x|`, and `each if ok`
    all parse cleanly.
  - `x = every Pos do |p| end` reports statement-in-expression error.
- **`every` runtime, fail, panic, loops, plan, JSON, and GPU tests:**
  - All migrated `tests/run/`, `tests/fail/`, `tests/panic/`,
    `tests/plan/`, `tests/loops/` (including nested `every` `one core:`
    reasons in text and JSON), `tests/json/`, `tests/session/`,
    `examples/`, and `bench/` suites pass with `every` and `format: 3`.
  - New `tests/run/` test verifying `each` works as a local variable and
    function name alongside `xs.each do |x|` and `every Pos do |p|`.
  - New `tests/fail/` test for `each Pos do |p|`, `each with: Alive do |e|`,
    `each without: Frozen do |e|`, and `each do |e|` migration diagnostics.
  - `MIDNIGHT_GPU=info` (text and JSON `format: 3`) verifies `(every 1)`
    and `"every":1` on `gpu_cpu_block`.
- **`Color.hex` unit, run, fail, image, and GPU tests:**
  - `tests/run/color_hex.12am` (no window; also assert
    `program.window.is_none()` in `src/source.rs` /
    `src/check/tests/typed.rs`): tests `#RGB`, `#RGBA`, `#RRGGBB`,
    `#RRGGBBAA`, uppercase/lowercase/mixed hex, single- and double-quoted
    strings, equality with `Color(r, g, b, a)`, field access
    (`.r`/`.g`/`.b`/`.a`), `.to_s`, top-level constants, struct/component/
    resource field defaults, and split (`cores`) loops.
  - `Color.hex` in written picture palettes (`Image(w, h, [Color.hex(…)],
    rows)`, via earlier `Color` constant, and via palette constant) and
    `Draw.rect` / `Window.background` in headless window tests.
  - `Color.hex` inside `gpu system` and `strict gpu system` (confirming
    zero `String` in TIR, identical `emit-c` and `emit-wgsl` to same-line
    `Color(r, g, b, a)`).
  - `tests/fail/` and checker unit tests covering every `Color.hex`
    diagnostic:
    - unknown method (`Color.rgb(1, 2, 3)`), arity (`Color.hex`,
      `Color.hex()`, `Color.hex("#fff", 1)`), keyword arg
      (`Color.hex(code: "#fff")`), assignment rejection
      (`Color.hex("#fff") = Color(0, 0, 0)`, `Color.hex = Color(0, 0, 0)`,
      `Color.hex("#fff").r = 1`);
    - non-literal/interpolated (`Color.hex(s)`, `Color.hex("##{x}")`,
      `Color.hex(HEX)`), including inside a constant (`x = "#fff";
      C = Color.hex(x)` verifying a single diagnostic with no duplicate
      `not a constant expression`);
    - missing `#` (`Color.hex("ff8800")`, `Color.hex("red")`,
      `Color.hex("")`, `Color.hex(" #fff")`), wrong length
      (`Color.hex("#")`, `Color.hex("#12")`, `Color.hex("#12345")`,
      `Color.hex("#123456789")`), non-hex characters, embedded/trailing
      whitespace, control chars, backticks, and UTF-8
      (`Color.hex("#gggggg")`, `Color.hex("#ff 8800")`,
      `Color.hex("#fff ")`, `Color.hex("#1234g")`, `Color.hex("#fff\n")`,
      `Color.hex("#🎉")`);
    - palettes: malformed inline `Color.hex` inside `Image(…)` palette,
      `Image(1, 1, [Color.hex("#fff") do end], ["0"])` rejected, and
      failed constants `BAD = Color.hex("bad"); Image(1, 1, [BAD], ["0"])`
      and `PAL = [Color.hex("bad")]; Image(1, 1, PAL, ["0"])` emitting no
      duplicate or spurious `bad_palette`.

---

## Acceptance Criteria

1. **`every` keyword & `.each` lists:** `every` is a reserved keyword for
   ECS queries; `each` is no longer reserved and works as a normal
   identifier; `xs.each do |x|` and `xs.each_with_index do |x, i|`
   continue working identically.
2. **Migration diagnostic:** Statement-form `each Pos, Vel do |p, v|`,
   `each with: Alive do |e|`, `each without: Frozen do |e|`, and
   `each do |e|` fail to parse with ``queries are written with `every`,
   not `each` `` and label ``write `every …`; `.each` is for lists``,
   without false-positiving on valid uses of `each` as an identifier.
3. **End-to-end `every` consistency:** `midnight loops`, all checker
   diagnostics, runtime panics, `midnight drive`, `MIDNIGHT_GPU=info`,
   `midnight_gpu.c` pipeline labels, `midnight-eval` (`NAME [every]`),
   `docs/`, `README.md`, `AGENTS.md`, `bench/README.md`,
   `skills/midnight/SKILL.md` (≤150 lines), and all tracked `.12am` files
   use `every` for ECS queries.
4. **JSON `format: 3`:** Compiler and runtime emit `format: 3`;
   `gpu_cpu_block` uses `"every"` in JSON and `(every N)` in text;
   `docs/json.md` and `tests/json/` match.
5. **`Color.hex` decoding & availability:** `Color.hex` accepts plain
   string literals in `#RGB`, `#RGBA`, `#RRGGBB`, and `#RRGGBBAA`
   (case-insensitive, leading `#` required, `a = 255` when omitted) and
   works standalone (no window), in expressions, constants, field
   defaults, written `Image` palettes (inline and via constants), split
   (`cores`) loops, `gpu system`, and `strict gpu system`.
6. **`Color.hex` errors:** Unknown `Color.*` methods, wrong arity, keyword
   arguments, non-literal/interpolated strings, missing `#`, wrong
   lengths, whitespace, control characters, and non-hex characters all
   produce pinpoint one-line compile-time diagnostics (including inline
   inside `Image` palettes, with no duplicate diagnostics in constants or
   palettes).
7. **Zero-cost `Color.hex` codegen:** For any program using
   `Color.hex(…)`, `emit-c` and `emit-wgsl` are byte-for-byte identical to
   replacing each `Color.hex(…)` on the same line with its equivalent
   `Color(r, g, b, a)`.
8. **Full suite green:** `nix flake check` passes cleanly (package,
   clippy with `-D warnings`, rustfmt, nixfmt, eval harness, GPU tests on
   `llvmpipe`, TSan, and window tests).

---

## Outcome

Implemented in Midnight **0.14.0**.

### Verification

- **`every` keyword, `.each` lists, and migration diagnostic:**
  `src/lexer.rs` (`Kw::Every`), `src/ast.rs` / `src/tir.rs`
  (`StmtKind::Every`), `src/parser.rs`, and all checker, loops, plan,
  emitter, runtime, and eval-harness touchpoints use `every` for ECS
  queries while keeping `.each` and `.each_with_index` for lists.
  `tests/run/each_as_identifier.12am` verifies `each` as a normal variable
  and function name alongside `.each` and `every`; `tests/fail/query_each_*.12am`
  and `tests/fail/syntax_every_as_variable.12am` verify the migration
  diagnostics and reserved keyword error. All 386 `.12am` programs and
  expected `.loops`, `.err`, and `.json` files are migrated.
- **JSON `format: 3`:** `src/json.rs` (`FORMAT = 3`),
  `runtime/midnight_rt.c`, `runtime/midnight_gpu_host.c` (`gpu_cpu_block`
  `"every"` and `(every N)`), `runtime/midnight_gpu.c` (`%s (every %u)`),
  `docs/json.md`, `tests/json/`, and `tests/json_lines/mod.rs` all agree on
  `format: 3`.
- **Compile-time `Color.hex(...)`:** `parse_hex_color` and
  `check_color_hex` in `src/check/images.rs`, `color_namespace` in
  `src/check/members.rs`, and `constant_form` in `src/check/exprs.rs`
  validate and lower `#RGB`, `#RGBA`, `#RRGGBB`, and `#RRGGBBAA` directly
  to `Color(r, g, b, a)` with zero `Type::String` in TIR. Covered by
  `tests/run/color_hex.12am`, `tests/run/color_hex_gpu.12am`,
  `tests/run/color_hex_window.12am`, `tests/fail/color_hex.12am`,
  `tests/fail/color_hex_calls.12am`, `tests/fail/color_hex_palette.12am`,
  and unit tests in `src/check/tests/{typed,diagnostics,images}.rs`.
- **Zero-cost codegen parity (Acceptance Criterion 7):**
  `color_hex_emits_identical_c_and_wgsl_to_same_line_color_constructor` in
  `src/emit/tests/gpu.rs` verifies byte-for-byte identical `emit-c` and
  `emit-wgsl` output between `Color.hex(…)` and same-line `Color(r, g, b, a)`
  across ordinary expressions, constants, field defaults, split loops,
  `gpu system`, and `strict gpu system`.
- **Full suite:** 466 compiler unit tests, 4 `midnight-eval` unit tests,
  95 eval harness tests, 137 integration suite tests, `gpu_programs` (228
  builds of 114 programs), `window_drawn` (200 runs of 25 programs, 272
  captures), `window_frames` (530 captures), `tsan_programs` (165 programs)
  and `tsan_pool_stress`, `skill_is_short_and_works` (`skills/midnight/SKILL.md`
  at 141 lines), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
  and `nix flake check` all pass cleanly.

### Differences from the design

- None.
