# 0017 — Single-spelling bare calls and `midnight tidy`

- **Status:** implemented
- **Depends on:** 0016

## Goal

In Midnight 0.16, several constructs accept two spellings for the same
meaning:

- Zero-parameter `def` accepts both `def reset` and `def reset()`.
- Zero-argument calls accept both bare form and empty parentheses:
  `greet` / `greet()`, `rand` / `rand()`, `e.despawn` / `e.despawn()`,
  `World.run` / `World.run()`, `v.length` / `v.length()`,
  `WALK.frames` / `WALK.frames()`, `xs.each do |x|` / `xs.each() do |x|`.
- Commands `puts`, `print`, and `emit` accept both bare form and
  parenthesized form (`puts x` / `puts(x)`), even though the reference
  grammar omits the parenthesized form.
- `spawn` accepts both bare `spawn A, B` and `spawn(A, B)` — and because
  `spawn(…)` appears in the reference for expression-nested spawns,
  parenthesized `spawn(…)` leaks into standalone statements and assignments
  while `return` does not accept bare `spawn A, B`.

Meanwhile, agents carrying habits from C-family languages routinely write
`spawn(…)`, `e.despawn()`, `rand()`, or `def foo()` on a first draft.
Allowing both spellings leaves programs inconsistent; rejecting them
strictly without a mechanical fixer would spend extra compile-fix turns on
purely syntactic habits.

After this spec:

1. **One spelling for bare declarations, calls, and commands.**
   - Zero-parameter `def` takes no parentheses (`def reset`, `def -@ -> Vec2`).
   - Every zero-argument function, method, built-in namespace/sheet member,
     and `do`-block loop call takes no parentheses (`greet`, `rand`,
     `srand`, `clock`, `exit`, `e.despawn`, `World.run`, `World.count`,
     `Entity.none`, `WALK.frames`, `img.flip_x`, `v.length`, `x.round`,
     `xs.pop`, `3.times do |i|`, `xs.each do |x|`).
   - Calls with one or more arguments (`clamp(x, 0, 1)`, `rand(10)`,
     `World.count(Ball)`, `x.round(2)`) and zero-argument type constructors
     (`Image()`, `Vec2()`, `Color()`, `Alert()`) keep their parentheses.
   - `puts`, `print`, `emit`, and `spawn` take no command parentheses.
     Bare `spawn A, B` is accepted in statement position, assignment/
     variable-declaration right-hand sides, and `return` right-hand sides
     (`return spawn Player, Health(10)`), including with postfix
     `if`/`unless`. Bare zero-argument `spawn` remains valid in any
     non-constant expression position. `spawn` with arguments inside a
     larger expression is a compile error directing the author to bind it
     on the line before (`e = spawn …`).
   - Local variables may still shadow top-level user and built-in
     functions; while shadowed by a local, a field of `self`, or a
     zero-parameter method of `self`, a zero-argument function is
     unreachable until the shadowing name is renamed, and writing `name()`
     reports the shadow.
   - All forbidden-parenthesis errors are reported together in one checker
     pass alongside type errors, rather than halting the parser at the
     first slip.

2. **Semantic auto-fixing with `midnight tidy`.**
   - A new command `midnight tidy FILE [--check] [--format text|json]`
     loads the program rooted at `FILE` (including transitive `require`d
     files), runs the checker to collect verified, meaning-preserving
     byte-span edits, and applies them in place without disturbing
     comments, blank lines, indentation, or UTF-8.
   - `midnight tidy` fixes every mechanical parenthesis slip (empty `()`
     on `def`, zero-argument functions/methods/members/fields/`do`-loops,
     `puts()`, `spawn()`, and single-line `puts(…)`/`print(…)`/`emit(…)`/
     command-position `spawn(…)`), while never rewriting missing-argument
     calls (`clamp()`), unknown callees, shadowed zero-argument calls
     (`total = 5; total()`), or nested `spawn(A, B)`.
   - `midnight tidy FILE && midnight check FILE` forms a deterministic
     two-step loop: `tidy` clears mechanical slips in milliseconds and
     exits `0`, then `check` reports any remaining semantic or structural
     errors.

```ruby
def next_wave -> Entity
  return spawn Wave(1), Active
end

system cleanup
  every Enemy, Health do |e, h|
    if h.hp <= 0
      e.despawn
    end
  end
end

puts "ready"
World.run
```

### How this serves the principles

- **Agents write, people review.** Every construct has one canonical
  spelling. Removing `spawn(…)` removes the main source of stylistic drift
  in generated code and keeps side-effecting entity creation on its own
  statement line where a reviewer can read creation order directly.
- **Errors teach.** Every forbidden-parenthesis error is reported in one
  pass with a pinpoint span on the parentheses and a label giving the
  exact bare spelling, and `midnight tidy` fixes mechanical slips
  deterministically before the first full compile.
- **Observable and repeatable.** `midnight tidy` is deterministic,
  idempotent (`tidy(tidy(x)) == tidy(x)`), and supports `--check` and
  `--format json` using the same JSON line contract (`format: 3`) as
  `plan`, `loops`, and `assets`.
- **The syntax is Midnight's own.** Midnight keeps bare zero-argument
  calls where they read cleanly and drops Ruby's optional-parenthesis
  escape hatch so there is one unambiguous form.
- **Built through agentic engineering.** `midnight tidy` works from the
  command line with structured output and clear exit codes that agents and
  CI can compose directly.

Two principles are worked against, and the design answers both: rejecting
`def foo()`, `e.despawn()`, `rand()`, and `spawn(…)` breaks pre-0.17
programs and rejects C-family spellings that agents sometimes write on a
first draft, and adding `midnight tidy` adds a few lines to
`skills/midnight/SKILL.md`. Before 1.0, eliminating duplicate spellings is
worth a breaking change, one-pass diagnostics plus `midnight tidy` keep
the fix cost to a single mechanical step, and `SKILL.md` stays within its
150-line cap.

### Foundational vs. deferrable choices

**Foundational** (locks in user-facing language syntax, semantics, and CLI
contracts):

- Single canonical spelling: zero-parameter `def`, zero-argument calls,
  and commands (`puts`, `print`, `emit`, `spawn`) take no parentheses;
  calls with arguments and zero-argument type constructors (`Type()`,
  `Image()`) require parentheses.
- `spawn` with arguments is a statement/RHS/`return` form only (never
  parenthesized, never nested inside a larger expression); bare zero-arg
  `spawn` works in any non-constant expression.
- Local variables still shadow top-level functions; a zero-argument
  function shadowed by a local, `self` field, or zero-parameter `self`
  method is unreachable until the shadowing name is renamed, and `tidy`
  never strips `()` on a shadowed call.
- `midnight tidy FILE [--check] [--format text|json]` is a standalone
  command (`check` stays read-only) that operates on the whole program
  rooted at `FILE` (root plus transitive `require`d files), edits in place
  by default, exits `0` when tidying succeeds (and `1` on `--check`
  findings or read/write/load/parse errors), and emits JSON lines
  (`tidy_change`, `tidy`) under `format: 3`.

**Deferrable** (can be added in later specs without changing any rule or
JSON contract here):

- Whitespace and indentation formatting (canonical spacing, blank lines,
  line wrapping).
- Idiom rewrites (`x = x + 1` → `x += 1`, `xs[xs.length - 1]` → `xs.last`,
  redundant `else`, static dead `when:` guard warnings).
- `--diff` output mode and stdin/stdout filtering (`midnight tidy -`).
- Opt-in rule filtering or multi-root directory arguments.

### What this must not preclude

- **Future `midnight tidy` rules.** The `tidy_change` JSON `rule` field is
  an extensible string member under `docs/json.md`'s Stability rules, and
  the byte-span edit + bounded fixpoint engine generalizes directly to
  idiom rewrites and formatting passes without breaking CLI flags, exit
  codes, or JSON consumers.
- **Whole-file formatting.** Because `midnight tidy` works on the full
  `SourceFile.text` per file inside `SourceMap`, a later formatting pass
  can run before or after semantic span edits using the same `--check`
  and in-place write pipeline.
- **Standalone `--diff` flag.** Keeping the in-memory `before` and `after`
  strings per file makes adding `--diff` later a pure presentation layer.
- **First-class functions or closures.** Requiring bare zero-argument
  calls does not preclude closures with explicit syntax (e.g., `|x| …` or
  `do |x| … end`) or explicit function references if Midnight ever adds
  them.

---

## Language Rules

### 1. Zero-parameter `def`

A function or method with no parameters is declared without parentheses:

```ruby
def reset
  Score.points = 0
end

def next_id -> Int
  Score.points + 1
end

struct Vec2
  x: Float
  y: Float

  def length -> Float
    Math.sqrt(x * x + y * y)
  end

  def -@ -> Vec2
    Vec2(-x, -y)
  end
end
```

Writing empty parentheses (`def reset()`, `def reset () -> Int`,
`def -@() -> Vec2`) is a compile error. Writing parameters keeps
parentheses (`def add(a: Int, b: Int) -> Int`).

Operator methods that require a parameter (such as `def +()`) keep their
existing operator-arity diagnostic and are not treated as empty-paren
declarations.

### 2. Zero-argument calls

A call that passes zero arguments is written without parentheses:

| Category | Valid (bare) | Rejected |
| --- | --- | --- |
| User zero-param function | `greet`, `seven`, `open?`, `reset!` | `greet()`, `seven()`, `open?()`, `reset!()` |
| Built-in zero-arg / optional-arg function | `rand`, `srand`, `clock`, `exit` | `rand()`, `srand()`, `clock()`, `exit()` |
| User zero-param method | `v.length`, `self.length`, `length` (on `self`) | `v.length()`, `self.length()` |
| Built-in namespace / sheet member | `World.tick`, `World.run`, `World.stop`, `World.count`, `Entity.none`, `WALK.first`, `WALK.last`, `WALK.frames`, `WALK.columns`, `WALK.rows` | `World.tick()`, `World.run()`, `World.stop()`, `World.count()`, `Entity.none()`, `WALK.frames()`, … |
| Built-in value method | `x.to_s`, `n.abs`, `n.to_f`, `f.abs`, `f.to_i`, `f.floor`, `f.ceil`, `f.round`, `f.nan?`, `s.length`, `s.bytesize`, `s.empty?`, `s.upcase`, `s.downcase`, `s.to_i`, `s.to_f`, `xs.length`, `xs.empty?`, `xs.first`, `xs.last`, `xs.pop`, `xs.clear`, `e.alive?`, `e.despawn`, `img.width`, `img.height`, `img.flip_x`, `img.flip_y`, `img.turn_cw`, `img.turn_ccw`, `img.turn_180` | `x.to_s()`, `e.despawn()`, `xs.pop()`, `f.round()`, `img.flip_x()`, … |
| Built-in `do`-block loop (0 args) | `3.times do \|i\|`, `xs.each do \|x\|`, `xs.each_with_index do \|x, i\|` | `3.times() do \|i\|`, `xs.each() do \|x\|`, `xs.each_with_index() do \|x, i\|` |
| Built-in & user fields / queries (already rejected) | `Time.tick`, `Time.dt`, `Time.elapsed`, `Time.alpha`, `Window.width`, `Window.open?`, `Window.focused?`, `Mouse.x`, `Mouse.inside?`, `Score.points`, `p.x` | `Time.tick()`, `Time.alpha()`, `Window.open?()`, `Mouse.inside?()`, `Score.points()`, `p.x()` |

This applies equally in compile-time constant expressions and image/sheet
declaration size expressions (`ICON = Image(HERO.width, HERO.height, …)`,
`S = Sheet("a.png", WALK.columns, 16)`, `F = WALK.first`,
`M = HERO.flip_x`, `NONE = Entity.none`): writing `HERO.width()` or
`WALK.frames()` there is also rejected (and tidied).

This also applies inside `when:` system guards (`system move when:
active?()`, `gpu system sim when: World.count() > 0`, `render system show
when: Time.alpha() >= 0.5`). Inside a `when:` guard, `spawn(A)` parses as
a nested expression (`command_root == false`) and is rejected without
tidying.

**What keeps parentheses:**

- Every call that passes one or more arguments: `clamp(x, 0, 1)`,
  `rand(10)`, `srand(42)`, `exit(1)`, `World.count(Ball)`, `f.round(2)`,
  `xs.push(1)`, `1.upto(5) do |i|`, `Draw.rect(…)`, `Math.sin(a)`,
  `Keyboard.down?(Key::A)`.
- Every zero-argument type constructor: `Image()`, `Vec2()`, `Color()`,
  `Alert()`, `Counter()`. A bare capitalized name denotes a type (valid
  only in type annotations, `e[Comp]`, `e.has?(Comp)`, `e.remove(Comp)`,
  `e.add(Comp)`, `spawn Comp`, and `emit Event`), never a constructed
  value in a general expression.

**Calls that require arguments called with `()`:**

If a function, method, namespace member, or `do`-block loop requires at
least one argument (for example `clamp()`, `Math.sin()`, `Color.hex()`,
`xs.push()`, `Keyboard.down?()`, `Draw.rect()`, `Window.open()`,
`1.upto() do |i|`),
calling it with `()` keeps its existing arity diagnostic (`` `clamp` takes
3 arguments, but none were given ``) and is not reported as an empty-paren
slip or modified by `midnight tidy`. Likewise, calling an unknown name
(`missing()`), a system (`move()`), or a non-constant expression inside a
constant (`X = greet()`, `X = spawn()`, `X = spawn(A)`) keeps its existing
diagnostic and is not tidied.

### 3. Commands: `puts`, `print`, `emit`, and `spawn`

#### `puts`, `print`, and `emit`

`puts`, `print`, and `emit` take their arguments without command
parentheses:

- `puts`, `puts x`, `puts a, b`
- `print x`, `print a, b`
- `emit Hit(1)`, `emit Ping`

Writing `(` directly after the keyword with no intervening whitespace
(`puts()`, `puts(x)`, `puts(a, b)`, `print(x)`, `emit(Hit(1))`) is a
compile error.

Writing `(` after whitespace starts a grouped subexpression as the first
argument and remains valid: `puts (1 + 2) * 3`, `puts (a), b`,
`print (x + y) * 2`.

Arity errors on `print()` (0 arguments), `emit()` (0 arguments), and
`emit(A, B)` (>1 argument) remain parse errors as before and are not
rewritten by `midnight tidy`.

#### `spawn`

`spawn` never takes parentheses:

- **Zero-argument `spawn`:** `spawn` creates an empty entity and is valid
  in any non-constant expression position (`e = spawn`,
  `units.push(spawn)`, `[spawn, spawn]`, `puts spawn.alive?`,
  `return spawn`, `spawn if ok`). Writing `spawn()` in any non-constant
  position is a compile error; inside a constant or field default it keeps
  `"not a constant expression"` and is not tidied.
- **`spawn` with arguments:** `spawn A, B` is valid in four command
  positions (each also allowing a trailing `if` or `unless` modifier):
  1. Standalone statement: `spawn Player, Health(10)`
  2. Assignment right-hand side: `e = spawn Player, Health(10)`
  3. Typed variable declaration right-hand side:
     `e: Entity = spawn Player, Health(10)`
  4. `return` right-hand side (**new**): `return spawn Player, Health(10)`
     (including as the tail expression of a block, which is already a
     standalone statement)

  (A constant declaration right-hand side parses via `command_expr()` and
  is rejected by the checker as `"not a constant expression"` before
  checking `spawn`, matching `X = greet()`, and is not tidied.)
- **Parenthesized `spawn(…)`** in any of the four non-constant command
  positions (not wrapped in outer grouping parentheses, and not followed
  by postfix or binary operators) is a compile error (`spawn` takes no
  parentheses) that `midnight tidy` fixes when single-line and
  `bare_first_arg == true`.
- **`spawn` with arguments inside a larger expression** — whether written
  bare (`puts spawn Player`) or with parentheses
  (`units.push(spawn(Unit(i), Odd))`, `[spawn(A)]`, `spawn(A).add(B)`,
  `puts spawn(A)[Health].hp`, `(spawn(A))`) — is a compile error directing
  the author to bind it on the line before (`e = spawn …`). `midnight
  tidy` does not rewrite nested `spawn(A, B)`.

Note on `require` and `return`: `return` parses its optional expression
with `command_expr()` followed by `check_no_do_block(&value)`, matching
variable declarations and assignments. A bare `return` followed by a
newline, closer, or postfix `if`/`unless` continues to parse as
`Return(None)`. `require("…")` is already a parse error (the parser
requires a string literal directly after `require`), and `return()` is
already a parse error; `return(x)` parses `(x)` as a grouped
subexpression (like `if(x)` or `while(x)`) and is unchanged.

### 4. Local variables and `self` members shadowing zero-argument functions

A local variable, parameter, or block parameter may still share a name
with a top-level user function or a built-in function (for example,
`clock = 0.0`, `exit = false`, `total = 5`).

- Bare `name` resolves in the existing order: local → field of `self` →
  zero-argument method of `self` → top-level function → built-in function.
- While a local variable, field of `self`, or zero-parameter method of
  `self` hides a zero-argument function, that zero-argument function
  cannot be called by name until the shadowing local/field/method is
  renamed. Functions that take arguments (`clamp(x, 0, 1)`, `rand(10)`)
  and methods of `self` (`self.m`) remain callable.
- Writing `name()` when `name` is in scope as a local variable, a field of
  `self`, or a zero-parameter method of `self` AND also names a
  zero-argument top-level function or zero-argument built-in (`rand`,
  `srand`, `clock`, `exit`) produces a dedicated shadowing error and is
  **never** auto-fixed by `midnight tidy` (because stripping `()` would
  silently turn the call into a read of the local/field or a call to
  `self.name`).
- Writing `name()` when `name` is a local variable with no matching
  function keeps the existing error (``unknown function `name` `` /
  `` `name` is a variable; `name(…)` always calls a function ``).
- Inside a method of a record, writing `m()` when `m` is a zero-parameter
  method of `self` and not a top-level or built-in function updates the
  existing hint from ``the method is `self.m(…)` `` to
  ``the method is `self.m` ``.

### 5. Grammar (`docs/language.md`)

Updated productions in the reference grammar:

```ebnf
def          = "def" (IDENT | OPERATOR) [ "(" param { "," param } ")" ] [ "->" type ] NL block "end"
simple       = IDENT ":" type "=" command_expr
             | place ASSIGN_OP command_expr
             | "return" [ command_expr ] | "break" | "next"
             | "puts" [ expr { "," expr } ] | "print" expr { "," expr } | "emit" expr
             | command_expr
command_expr = "spawn" expr { "," expr } | expr
postfix      = primary { "." NAME [ "(" args ")" ] [ do_block ] | "[" expr "]" | "::" TYPE }
primary      = ...
             | IDENT [ "(" args ")" ]
             | TYPE [ "(" [ args ] ")" ]
             | "spawn"
```

where `args` is one or more comma-separated arguments (non-empty),
`TYPE [ "(" [ args ] ")" ]` keeps optional empty `()` for constructors,
and `command_expr` allows bare `"spawn"` with arguments at statement
start, variable/assignment right-hand sides, and `return` right-hand
sides.

---

## Diagnostics

All forbidden-parenthesis diagnostics follow Midnight's style (one line,
lower case, backticks around source names, no trailing period, Unicode
`…` in hints) and are accumulated in `Checker::errors` so every slip in
the program is reported in a single `midnight check` pass alongside type
errors.

| Construct | Span | Message | Label | Notes |
| --- | --- | --- | --- | --- |
| `def foo()` / `def -@()` | `parens` (`()`) | `` `foo` takes no parameters `` | ``write `def foo` without parentheses`` | — |
| `foo()` (0-param user `def`) | `parens` (`()`) | `` `foo` takes no arguments `` | ``write `foo` without parentheses`` | — |
| `clock()` (0-arg built-in) | `parens` (`()`) | `` `clock` takes no arguments `` | ``write `clock` without parentheses`` | — |
| `rand()` / `srand()` / `exit()` (optional-arg built-in, 0 args) | `parens` (`()`) | `` `rand` with no arguments takes no parentheses `` | ``write `rand` without parentheses`` | — |
| `total()` shadowed by local `total` | whole call `span` | `` `total` is shadowed by a local variable `` | ``rename the local to call `total`, or write `total` for the variable`` | `` `total` is defined here `` (at local's `span`) |
| `x()` shadowed by `self` field `x` | whole call `span` | `` `x` is shadowed by a field of `self` `` | ``write `x` for the field, or rename the function to call it here`` | `` `x` is defined here `` (at field's `span`) |
| `m()` shadowed by zero-param method `m` of `self` | whole call `span` | `` `m` is shadowed by a method of `self` `` | ``write `self.m` for the method, or rename it to call top-level `m` `` | `` `m` is defined here `` (at method's `name.span`) |
| `v.length()` / `e.despawn()` / `World.run()` / `Entity.none()` / `WALK.frames()` / `xs.each() do` | `parens` (`()`) | `` `NAME` takes no arguments `` (`World.run`, `WALK.frames`, `length`, `despawn`, `each`, …) | ``write `…` without parentheses`` (``write `v.length` without parentheses`` when receiver has a simple name via `util::describe`, else `call it without parentheses`) | — |
| `World.count()` / `f.round()` (optional-arg member, 0 args) | `parens` (`()`) | `` `NAME` with no arguments takes no parentheses `` | ``write `…` without parentheses`` (or `call it without parentheses`) | — |
| `p.x()` / `Time.tick()` / `Time.alpha()` / `Window.open?()` / `Mouse.inside?()` / `Score.points()` | unchanged (`name.span`) | unchanged existing field/query message | unchanged (`read it without parentheses`) | — |
| `puts()` | `parens` (`()`) | `` `puts` takes no parentheses `` | ``write `puts` without parentheses`` | — |
| `puts(x)` / `print(x)` / `emit(E)` | `parens` (`(…)`) | `` `puts` takes no parentheses `` (or `print`, `emit`) | ``write `puts …` without parentheses`` (or when `bare_first_arg` is `false`, e.g. `puts(if c then 1 else 2 end)`: ``write `puts (…)` with a space or bind the value first``) | — |
| `spawn()` (any non-constant position) | `parens` (`()`) | `` `spawn` with no arguments takes no parentheses `` | ``write `spawn` without parentheses`` | — |
| `spawn(A, B)` in command position | `parens` (`(…)`) | `` `spawn` takes no parentheses `` | ``write `spawn …` without parentheses`` (or when `bare_first_arg` is `false`: ``write `spawn (…)` with a space or bind the value first``) | — |
| `spawn(A, B)` or bare `spawn A, B` inside a larger expression | whole `spawn(…)` `span` (in checker); `spawn` keyword `span` (in parser for bare `spawn A, B`) | `` `spawn` with arguments can't appear inside a larger expression `` | ``bind it on the line before: `e = spawn …` `` | — |

**Non-cascading continuation:** When the checker reports a forbidden-paren
diagnostic on an otherwise resolved `def`, call, member, field, `do`-loop,
`puts`/`print`/`emit`, or `spawn`, it still checks the body/arguments and
returns the resolved TIR expression/statement (except for shadowed calls
like `total()`, which return `None`, and fields/queries called with
non-empty arguments like `p.x(foo())`, which probe their argument
expressions and return `None`). This ensures chained calls like
`a.b().c().to_s()`, nested calls like `puts(e.despawn())`, and real type
errors on the same line are all checked and reported in one pass, and
their safe edits are collected in one `midnight tidy` pass. Because
`Checker::errors` is non-empty, `check`/`build`/`run` still fail cleanly.

---

## `midnight tidy`

### CLI Interface

```text
midnight tidy FILE [--check] [--format text|json]
```

- `FILE` is required; missing `FILE`, extra positional arguments, unknown
  flags, or duplicate `--check` / `--format` exit with status `2` (usage
  error).
- `--check`: inspect without modifying any file on disk.
- `--format text|json`: text (the default) or JSON lines (`docs/json.md`).
- `midnight check` remains strictly read-only and takes no `--fix` flag.

### Exit Statuses

| Outcome | Default (`midnight tidy FILE`) | With `--check` (`midnight tidy --check FILE`) |
| --- | --- | --- |
| Program loads/parses cleanly; 0 changes needed | `0` | `0` |
| Program loads/parses cleanly; ≥1 changes applied / needed | `0` (files written) | `1` (no files written) |
| File cannot be read, or load/parse/re-parse error | `1` (no files written) | `1` (no files written) |
| File cannot be written (`cant_write`) | `1` (aborts on first write error) | — |
| CLI usage error | `2` | `2` |

In default mode, `midnight tidy FILE` exits `0` even if unrelated type
errors or unfixable constructs (such as nested `units.push(spawn(A))` or
shadowed `total()`) remain in the program. Those errors belong to
`midnight check`, so `midnight tidy FILE && midnight check FILE` runs
cleanly as a single command.

### File Scope

`midnight tidy FILE` loads `FILE` and every transitively `require`d file
via `source::load` (the exact same program graph as `check`, `plan`,
`loops`, and `assets`). Required files may reference types, constants, or
functions declared in the root file and therefore need whole-program
checking for semantic resolution.

- The synthetic `<built-in>` file (`program.builtins`) is never edited.
- Only files whose final text differs from their initial text on disk are
  written (untouched files are never rewritten and keep their mtime).
- If any file fails to load or parse on the initial pass, no files are
  modified and the load/parse diagnostics are printed to stderr.

### Rewrite Rules and Safety Guarantees

Every tidy fix is a logical `TidyChange` with a `rule` identifier, a
human-readable `message`, a `place: Span` (the reported line/column), and
one or two disjoint byte-range `TextEdit { file, start, end, replacement }`
anchored to the current pass's `SourceFile.text`.

1. **`def_parens`** — empty `()` on a resolved zero-parameter `def`
   (top-level function, record method, or `def -@`):
   - Precondition: `text[parens.start + 1 .. parens.end - 1]` contains no
     `#` byte (no comment inside `()`).
   - Edit: if `text[name.span.end .. parens.start]` consists only of ASCII
     horizontal whitespace (`' '` or `'\t'`), delete
     `name.span.end .. parens.end` (`""`); otherwise delete
     `parens.start .. parens.end` (`""`).
   - Message: ``removed `()` on `def NAME` ``.

2. **`call_parens`** — empty `()` on a resolved zero-argument user
   function, built-in function (`rand`, `srand`, `clock`, `exit`), user
   method, built-in method, built-in namespace/sheet member, field/query
   (`Time.tick()`, `Time.alpha()`, `Window.open?()`, `Mouse.inside?()`,
   `Score.points()`, `p.x()`), compile-time image/sheet member
   (`HERO.width()`, `WALK.frames()`), or zero-argument `do`-block loop
   (`times()`, `each()`, `each_with_index()`):
   - Preconditions:
     - `text[parens.start + 1 .. parens.end - 1]` contains no `#` byte.
     - Not shadowed by a local variable, a field of `self`, or a
       zero-parameter method of `self`.
     - Not a call that requires ≥1 argument, not a constructor, not a
       system, not an unknown name, not a non-constant expression error.
   - Edit: if `text[callee_end .. parens.start]` consists only of ASCII
     horizontal whitespace (`' '` or `'\t'`), delete
     `callee_end .. parens.end` (`""`); otherwise delete
     `parens.start .. parens.end` (`""`).
   - Message: ``removed `()` on `LABEL` `` (e.g., ``removed `()` on `e.despawn` ``,
     ``removed `()` on `World.run` ``, ``removed `()` on `rand` ``,
     ``removed `()` on `each` ``).

3. **`command_parens`** — parentheses on `puts`, `print`, `emit`, or
   `spawn`:
   - **Empty `puts()` or `spawn()`** (any non-constant position for
     `spawn()`):
     - Preconditions:
       - `text[parens.start + 1 .. parens.end - 1]` contains no `#` byte.
       - For `spawn()`: the bytes immediately following `parens.end` do
         not consist of one or more ASCII horizontal whitespace bytes
         (`' '` / `'\t'`) followed by `'['` (otherwise removing `()` would
         turn `spawn() [C]` from indexing into `spawn [C]`, where
         `starts_spawn_args` treats `[` after space as a spawn argument).
     - Edit: delete `parens.start .. parens.end` (`""`).
     - Message: ``removed `()` on `puts` `` / ``removed `()` on `spawn` ``.
   - **Non-empty `puts(…)`, `print(…)`, `emit(…)`, or `command_root`
     `spawn(…)`**:
     - Preconditions:
       - **Single-line:** `text[parens.start .. parens.end]` contains
         neither `\n` nor `\r` (guarantees no newline previously suppressed
         by `nesting > 0` can become a statement terminator, and no `#`
         comment can exist before `)` — while still allowing `#` inside
         string literals such as `puts("#hello")` or `puts("#{x}")`).
       - For non-empty `puts(…)`, `print(…)`, and `emit(…)`:
         `bare_first_arg == true` (the first token after `(` is not `if`
         or `unless`, so `puts(if c then 1 else 2 end)` is skipped rather
         than turned into a broken postfix modifier).
       - For `spawn(…)`: `command_root == true` AND `bare_first_arg ==
         true` (the first token after `(` satisfies `starts_spawn_args`
         with `space_before = true`, so `spawn((A), B)` tidies safely to
         `spawn (A), B`, whereas `spawn(-1)`, `spawn(if c then A else B
         end)`, or nested `units.push(spawn(A))` is skipped).
     - Edits (two strictly disjoint byte edits, leaving argument bytes
       untouched so nested edits like `puts(e.despawn())` or
       `spawn(Health(hp()))` apply in the same pass):
       - Replace `parens.start .. arg_start` with `" "`, where `arg_start`
         advances from `parens.start + 1` past any ASCII `' '` / `'\t'`.
       - Replace `arg_end .. parens.end` with `""`, where `arg_end`
         rewinds from `parens.end - 1` past any ASCII `' '` / `'\t'`.
     - Message: ``removed parentheses on `puts` `` (or `print`, `emit`,
       `spawn`).

### Edit Application and Bounded Fixpoint

1. Collect all `TidyChange`s from `check::check_for_tidy(&program,
   &sources)`.
2. Order files by `FileId` (root file first, then transitively `require`d
   files in first-`require` order, matching `Checker::finish()`). Within
   each file, sort candidate changes deterministically by
   `(min_start, max_end, place.start, place.end, rule)` and deduplicate
   identical `(file, edits)` entries.
3. Accept a change atomically only if **all** of its `TextEdit`s are
   disjoint from every already-accepted `TextEdit` in that file (skip
   conflicting changes for this pass).
4. Apply all accepted `TextEdit`s per file in sorted offset order to build
   the updated UTF-8 `String` (every edit boundary is verified on a UTF-8
   char boundary). When an edit replaces its span with `""`, inspect the
   last byte already written to the output buffer (`prev`) and the next
   surviving byte after skipping any immediately adjacent `""` edits
   (`next`, and `next_next` if present): emit `" "` instead of `""` if:
   - `prev` is an ASCII word byte (`a-z`, `A-Z`, `0-9`, `_`) and `next` is
     an ASCII word byte, `'?'`, or `'!'` not followed by `'='`, OR
   - `prev` is `'?'`, `'!'`, `'@'`, `'"'`, or `'\''` and `next` is an
     ASCII word byte.

   This prevents adjacent tokens from merging across deletions (for
   example `flag()? 1 : 2` → `flag ? 1 : 2`, `xs.each()do` → `xs.each do`,
   `def foo()end` → `def foo end`, `def -@()end` → `def -@ end`,
   `ready?()if c` → `ready? if c`, and nested `puts(foo())if c` →
   `puts foo if c`), while keeping `flag()!= true`, `ready?().to_s`, and
   `"#{foo()}"` unspaced.
5. Re-load (from the updated in-memory texts — never re-reading disk)
   after every pass that applies ≥1 edit (verifying the parse-safety
   invariant even after pass `MAX_PASSES = 4`), stopping early as soon as
   a pass produces 0 changes. Each accepted change records its
   `(file.name, line, column, rule, message)` against the pass text in
   which it applied; output emits changes in pass order and
   `(FileId, place.start, place.end)` order within each pass (for all
   rules in this spec, every non-conflicting change applies in pass 1, so
   reported coordinates are always original-file coordinates in
   `(FileId, line, column)` order).
   - **Parse-safety invariant:** If a post-edit re-parse ever fails
     (defensive guard against any unexpected grammar interaction), abort
     without writing any file to disk, report the re-parse diagnostics
     prefixed with an internal-error notice on stderr (under `--format
     json`, write `first_line` plus the re-parse `error` and `errors`
     lines on stderr), and exit with status `1`.
   - Because a clean final pass produces 0 edits, `midnight tidy` is
     idempotent: running `midnight tidy` a second time makes 0 changes.
6. Unless `--check`, write changed files in `FileId` order (skipping files
   whose final text equals their initial text). On the first write
   failure, report `cant_write` on stderr and exit `1`.

### Text and JSON Output

Output goes to **stdout** (matching `plan`, `loops`, and `assets`). Any
read, load, parse, re-parse, or write error goes to **stderr**.

#### Text (`--format text`, default)

- When 0 changes are found: prints nothing to stdout.
- When ≥1 changes are found: prints one line per logical change in pass
  and `(FileId, source)` order (padding each `file:line:column` prefix in
  Unicode scalar columns to the widest prefix, followed by two spaces,
  matching `midnight loops` and `midnight assets`), followed by a summary
  line:

```text
move.12am:4:10   removed `()` on `def reset`
move.12am:18:14  removed `()` on `e.despawn`
move.12am:25:6   removed parentheses on `spawn`
tidied 1 file, 3 changes
```

With `--check`:

```text
move.12am:4:10   removed `()` on `def reset`
move.12am:18:14  removed `()` on `e.despawn`
move.12am:25:6   removed parentheses on `spawn`
1 file would change, 3 changes
```

Singular/plural counts use `"1 file"` / `"N files"` and `"1 change"` /
`"N changes"`.

#### JSON (`--format json`)

JSON `format` remains `3` (adding `tidy_change` and `tidy` kinds is
backward-compatible under `docs/json.md` Stability).

Under `--format json`, `first_line` is written to **stdout** first
(matching `plan`, `loops`, and `assets`, and `docs/json.md`). On success,
zero or more `tidy_change` lines follow in output order, followed always
by one `tidy` summary line:

```json
{"kind":"midnight","format":3,"version":"0.17.0"}
{"kind":"tidy_change","file":"move.12am","line":4,"column":10,"rule":"def_parens","message":"removed `()` on `def reset`"}
{"kind":"tidy_change","file":"move.12am","line":18,"column":14,"rule":"call_parens","message":"removed `()` on `e.despawn`"}
{"kind":"tidy_change","file":"move.12am","line":25,"column":6,"rule":"command_parens","message":"removed parentheses on `spawn`"}
{"kind":"tidy","check":false,"files":1,"changes":3,"written":true}
```

| Kind | Members |
| --- | --- |
| `tidy_change` | `file` (file name as in diagnostics), `line` (1-based), `column` (1-based scalar column of the edit site), `rule` (`"def_parens"`, `"call_parens"`, or `"command_parens"`), `message` (same text as text mode) |
| `tidy` | `check` (`bool`), `files` (integer count of changed/would-change files), `changes` (integer count of logical changes), `written` (`bool`: `true` iff `!check && files > 0`) |

When read, load, parse, post-edit re-parse, or write fails, `first_line`
plus `cant_read` / `error`+`errors` / `cant_write` are written to
**stderr**, and no `tidy_change` or `tidy` lines are written to stdout
(stdout holds `first_line` alone).

---

## Compiler and Runtime Architecture

No changes to `src/tir.rs`, `src/emit.rs`, `src/emit/gpu.rs`, `src/plan.rs`,
`src/loops.rs`, or the C runtime (`runtime/*`). Generated C and WGSL for
valid programs are unchanged (apart from the version string `"0.17.0"` in
`MnProgram`).

### 1. `src/ast.rs`
- `FuncDecl`: add `pub empty_parens: Option<Span>` (`Some(open.to(close))`
  when `params.is_empty()` and `()` was written).
- `StmtKind`:
  ```rust
  Puts { args: Vec<Expr>, parens: Option<Span>, bare_first_arg: bool },
  Print { args: Vec<Expr>, parens: Option<Span>, bare_first_arg: bool },
  Emit { event: Expr, parens: Option<Span>, bare_first_arg: bool },
  ```
- `ExprKind::Call`: add `pub parens: Span`.
- `ExprKind::Member`: add `pub parens: Option<Span>` (invariant:
  `parens.is_some() == args.is_some()`).
- `ExprKind::Spawn`: change from tuple variant `Spawn(Vec<Expr>)` to:
  ```rust
  Spawn {
      args: Vec<Expr>,
      parens: Option<Span>,
      command_root: bool,
      bare_first_arg: bool,
  }
  ```

### 2. `src/parser.rs`
- `def()`: when `self.at(T::LParen)` and `params.is_empty()`, record
  `empty_parens = Some(open.to(close))`.
- `command_args()`: return `(Vec<Expr>, Option<Span>, bool)`, recording
  `Some(open.to(close))` when `next.kind == T::LParen && !next.space_before`,
  with `bare_first_arg` `true` unless the first token after `(` is
  `T::Kw(Kw::If | Kw::Unless)` (which `at_statement_end()` treats as a
  postfix modifier when unparenthesized).
- `simple_kind()`:
  - `Kw::Return`: when not `at_statement_end()`, parse `let value =
    self.command_expr()?; self.check_no_do_block(&value)?;`.
  - `Kw::Puts`, `Kw::Print`, `Kw::Emit`: store `parens` and
    `bare_first_arg` from `command_args()`. Keep existing `print` (0 args)
    and `emit` (!= 1 arg) parse errors.
- `command_expr()`:
  - For bare `spawn A, B`: construct `ExprKind::Spawn { args, parens:
    None, command_root: true, bare_first_arg: true }`.
  - Otherwise record `let at_spawn = self.at_kw(Kw::Spawn);` and parse
    `let mut expr = self.expr()?;`. If `at_spawn` is `true` (so not
    wrapped in outer `(`…`)`) and `expr.kind` is `ExprKind::Spawn {
    parens: Some(_), .. }` (so no postfix `.`/`[`/`::` or binary/ternary
    operator attached), set `command_root = true`.
- `primary()`:
  - `Kw::Spawn` followed by `LParen` with `!space_before`: peek the token
    after `(` to compute `bare_first_arg` (using `starts_spawn_args` with
    `LParen | LBracket` treated as `true`), parse `expr_list`, and produce
    `ExprKind::Spawn { args, parens: Some(open.to(close)), command_root:
    false, bare_first_arg }`.
  - `Kw::Spawn` followed by `starts_spawn_args(next)` (bare `spawn A`
    inside a larger expression): update the existing diagnostic to
    `` `spawn` with arguments can't appear inside a larger expression ``
    with label ``bind it on the line before: `e = spawn …` ``.
  - Bare `Kw::Spawn`: `ExprKind::Spawn { args: Vec::new(), parens: None,
    command_root: false, bare_first_arg: false }`.
  - `Ident` + `LParen`: record `parens: open.to(close)` on `ExprKind::Call`.
- `postfix_ops()`:
  - When `self.at(T::LParen)`: record `parens: Some(open.to(close))` on
    `ExprKind::Member`.
- `args()` / `expr_list()`: return `(Vec<…>, Span)` (where `Span` is
  `open.to(close)`) or expose the closing token span.

### 3. `src/source.rs`
- Expose read-only iteration over loaded files on `SourceMap` (e.g.,
  `pub fn len(&self) -> usize` and `pub fn file_ids(&self) -> impl
  Iterator<Item = FileId>`).
- Add `source::load_with_overrides(sources, root, overrides)` keyed by
  canonical path (`fs::canonicalize`, falling back to the uncanonicalized
  `PathBuf` when `canonicalize` fails in synthetic tests). On re-load
  passes, `load_file` reads from `overrides` when present instead of
  `std::fs::read_to_string(&resolved.disk)` so symlinked files and
  transitive `require`s always re-parse the updated in-memory buffers.
- When writing changed files, write directly to `file.path` with
  `std::fs::write` (following any in-program symlink without replacing the
  link itself).

### 4. `src/check.rs` and submodules (`decls.rs`, `stmts.rs`, `exprs.rs`, `members.rs`, `images.rs`)
- Add `pub struct TidyChange` and `pub struct TextEdit` (in `src/tidy.rs`,
  imported by `check` and `main`), and a field `tidy: Vec<TidyChange>` on
  `Checker`, returned by `pub fn check_for_tidy(program: &ast::Program,
  sources: &SourceMap) -> Vec<TidyChange>` which runs passes 1–4 without
  failing on `self.errors`.
- Shared helper methods on `Checker`:
  - `reject_empty_def_parens(&mut self, name: &ast::Ident, parens: Span)`
  - `reject_empty_call_parens(&mut self, callee_label: &str, callee_end: u32, parens: Span, optional_args: bool, bare_hint: Option<&str>)`
  - `record_field_empty_parens_tidy(&mut self, label: &str, name_end: u32, parens: Span)`
  - `reject_command_parens(&mut self, keyword: &str, parens: Span, empty: bool, allow_tidy: bool)`
- Careful preservation of `parens` and checks across delegations:
  - `entity_method` (`src/check/members.rs`) and `image_method`
    (`src/check/members.rs`) must pass the original `args`/`parens` to
    `builtin_method` (not synthesized `Some(args)`).
  - `window_member` and `mouse_member` (`src/check/members.rs`), when
    continuing after empty `()` on `Window.open?()`, `Window.focused?()`,
    or `Mouse.inside?()`, must record the field tidy edit once and
    delegate to `self.resource_field(id, &field, None, None, span)` so
    `resource_field` does not emit a second error exposing the hidden
    field names `open`, `focused`, or `inside`. When non-empty arguments
    are given (`Window.open?(1)`, `Mouse.inside?(1)`), probe the argument
    expressions and return `None` without tidying.
  - In `image_method` (`width` / `height`), check `known_image_size` and
    `const_use` before `reject_empty_call_parens`, so a non-constant image
    size inside a constant keeps `"not a constant expression"` without
    tidying.
  - In `eval_known_int` and `eval_known_image_ast` (`src/check/images.rs`),
    call `reject_empty_call_parens` on `Member` nodes (`frames`,
    `columns`, `rows`, `width`, `height`, `first`, `last`, `flip_x`,
    `flip_y`, `turn_cw`, `turn_ccw`, `turn_180`) only after confirming the
    receiver is an earlier-declared valid sheet or known image, then
    continue returning the known value.
  - `constant_form` (`src/check/exprs.rs`) already allows those member
    forms, so `X = WALK.frames()`, `X = HERO.flip_x()`, and
    `X = Entity.none()` flow into `member()` and get both the error and
    the tidy edit.

### 5. `src/tidy.rs` and `src/main.rs`
- `src/tidy.rs`: implements the fixpoint loop, disjoint edit merging,
  token-gluing boundary guard, in-memory re-loading, file writing, text
  rendering, and JSON rendering (`tidy_change`, `tidy`).
- `src/main.rs`: wire up `tidy FILE [--check] [--format text|json]` in
  `USAGE` (including the `--format` command list), `parse_args`, and `run`.

### 6. Documentation, Skill, and Existing Test Corpus
- Bump version to `0.17.0` in `Cargo.toml` and `0.17` at the top of
  `docs/language.md` (updating `## Not in 0.16` → `## Not in 0.17` and its
  TOC link) and in `README.md` (`0.17` and `[Not in 0.17]`).
- Update `docs/language.md`:
  - Remove optional `()` from zero-parameter `def`, zero-argument calls,
    `puts`/`print`/`emit`, and `spawn`.
  - Document `return spawn …` and the single-spelling rule for `spawn`.
  - Update the local-shadows-function paragraph (shadowed zero-arg
    functions are unreachable until the shadowing name is renamed).
  - Fix the `Draw.rect(f(), …)` example line and grammar productions.
  - Mention `midnight tidy` under `## Errors`.
- Update `README.md` (`## The compiler` and `--format json` list) and
  `AGENTS.md` (Commands table) to include `midnight tidy FILE [--check]`.
- Update `docs/json.md`: document `midnight tidy --format json`,
  `tidy_change`, and `tidy` (keeping `format: 3`).
- Update `skills/midnight/SKILL.md` (staying ≤150 lines): include
  `midnight tidy FILE` in "The loop" and note bare zero-arg calls and
  bare `spawn`.
- Update `tests/COVERAGE.md` and migrate the affected tracked tests:
  - 3 non-fail `def name()` tests (`input_focus`, `window_fields`,
    `window_gpu`) and 3 fail tests (`image_decls_place`, `input_in_gpu`,
    `window_open_in_gpu`).
  - 1 non-fail `expr.method()` test (`struct_methods`).
  - 7 `tests/run/` zero-arg `func()` tests (`clock_sleep`,
    `fn_no_paren_calls`, `fn_question_bang_names`, `lex_names`,
    `rand_properties`, `rand_srand`, and `fn_local_shadows_function` —
    update `fn_local_shadows_function.12am` to verify bare local shadowing
    and move `total()` rejection to `tests/fail/`), 1 `tests/panic/` test
    (`tests/panic/draw_image_angle_order.12am`), and 2 `tests/fail/` tests
    (`push_not_a_place`, `void_in_expression`). (`tests/fail/window_unknown_member.12am`
    and `tests/fail/input_unknown_member.12am` already test `Window.open?()`,
    `Window.focused?()`, and `Mouse.inside?()` and remain unchanged.)
  - 9 non-fail `spawn(…)` tests (6 statement/RHS files migrate to bare
    `spawn …`; 3 nested files — `cores_queued`, `cores_reads`,
    `entity_spawn_forms` — bind `u = spawn …` before pushing/indexing).
  - Rust unit and integration tests (`src/parser/tests.rs`,
    `src/check/tests/typed.rs`, `src/check/tests/diagnostics.rs`
    `a_variable_is_not_called`, and `tests/suite.rs` `--format text`
    parity loop).

---

## Tests

- **Parser & AST unit tests (`src/parser/tests.rs`):** paren metadata on
  `def foo()`, `def -@()`, `puts(…)`, `print(…)`, `emit(…)`, `foo()`,
  `a.b()`, `spawn()`, `spawn(A, B)` (command root vs nested vs
  `(spawn(A))` vs `spawn(A).add(B)`), `bare_first_arg` for `puts(if …)` /
  `spawn(if …)` / `spawn(-1)` / `spawn((A), B)`, grouped `puts (1 + 2) * 3`,
  and `return spawn A, B` (with and without postfix `if`/`unless`).
- **Checker & `tests/run/` + `tests/fail/` tests:**
  - Zero-param `def` rejection (`def foo()`, `def foo () -> Int`,
    `def -@()`) and preserved `def +()` operator-arity error.
  - Zero-arg call rejection across user functions/methods, optional-arg
    built-ins (`rand`, `srand`, `clock`, `exit`, `World.count`,
    `Float.round`), `World.*`, `Entity.none`, `SHEET.*`, scalar/list/
    entity/image methods (including `.to_s()` on every type), fields/
    queries (`Time.tick()`, `Time.alpha()`, `Window.open?()`,
    `Mouse.inside?()`, `Score.points()`, `p.x()`), compile-time image/
    sheet size expressions (`Image(HERO.width(), …)`), `do`-block loops
    (`times()`, `each()`, `each_with_index()`), and `when:` guards.
  - Preserved `()` forms: ≥1-arg calls, `Image()` / `Vec2()` / `Color()` /
    `Alert()` constructors, `puts (1 + 2) * 3`, `return(x)`, and arity/
    unknown/system/non-constant diagnostics (`clamp()`, `X = greet()`,
    `X = spawn(A)`).
  - Shadowing diagnostics for local variables, `self` fields, and
    zero-parameter `self` methods (with definition notes).
  - `return spawn A, B` runtime test and nested `spawn(A, B)` / bare
    `spawn A, B` rejection diagnostics.
  - Single-pass multi-error reporting across chained calls (`a.b().c()`),
    nested `puts(e.despawn())`, `def foo()`, `spawn(A)`, and a real type
    error.
- **`midnight tidy` unit & CLI integration tests (`src/tidy.rs`, `tests/suite.rs`):**
  - Every rule (`def_parens`, `call_parens`, `command_parens`), including
    `#{foo()}` interpolations, `puts("#hello")`, `spawn((A), B)`,
    `Time.tick()`, `Time.alpha()`, `Window.open?()`, `HERO.width()`, and
    `when:` guards.
  - Token-gluing boundary tests: `flag()? 1 : 2` → `flag ? 1 : 2`,
    `xs.each()do |x| end` → `xs.each do |x| end`, `def foo()end` →
    `def foo end`, `def -@()end` → `def -@ end`, `ready?()if c` →
    `ready? if c`, `puts(foo())if c` → `puts foo if c`, `flag()!= true` →
    `flag!= true`.
  - Safety skip tests: `clamp()`, `unknown()`, `Image()`, `Vec2()`,
    shadowed `total()` (local, `self` field, zero-param `self` method),
    multiline `puts(…)`/`spawn(…)`, `puts(if c then 1 else 2 end)`,
    `spawn(if c then A else B end)`, `spawn(-1)`, `spawn() [Health]`,
    nested `units.push(spawn(A))`, `(spawn(A))`, comments inside
    `foo(\n # c\n)`, `X = greet()`, `X = spawn(A)`, and files with parse
    errors.
  - Multi-file `require` (including symlinks and untouched-file mtime
    preservation), idempotency (`tidy` twice), `--check` exit codes,
    `midnight tidy FILE && midnight check FILE` with remaining type errors,
    text alignment formatting, and `--format json` stdout/stderr contract
    (success, clean, `--check`, parse error, `cant_read`, `cant_write`).

---

## Acceptance Criteria

1. **Zero-parameter `def`:** `def foo()`, `def foo () -> Int`, and
   `def -@()` are rejected by `midnight check` with pinpoint diagnostics;
   `def foo`, `def foo -> Int`, and `def -@ -> Vec2` compile cleanly;
   `def +()` keeps its operator-arity error.
2. **Zero-argument calls:** Empty `()` is rejected on user zero-param
   functions/methods, `rand`/`srand`/`clock`/`exit`, `World.tick`/`run`/
   `stop`/`count`, `Entity.none`, `SHEET.first`/`last`/`frames`/`columns`/
   `rows`, `Time.*` (including `Time.alpha()` in render systems and render
   `when:` guards), `Window.*`/`Mouse.*` fields and queries, all zero-arg
   `Int`/`Float`/`String`/`List`/`Entity`/`Image` methods (including
   `Float.round` and `.to_s()` on every value type), compile-time image/
   sheet size expressions (`Image(HERO.width(), …)`), `times()`/`each()`/
   `each_with_index()` `do`-block loops, and `when:` system guards.
3. **Preserved `()` forms:** Calls with ≥1 argument (`rand(10)`,
   `World.count(Ball)`, `f.round(2)`, `clamp(x, 0, 1)`), zero-arg type
   constructors (`Image()`, `Vec2()`, `Color()`, `Alert()`), and grouped
   command arguments after whitespace (`puts (1 + 2) * 3`, `puts (a), b`)
   compile cleanly and are never modified by `midnight tidy`.
4. **Commands & `spawn`:** `puts()`, `puts(x)`, `print(x)`, `emit(E)`,
   `spawn()`, and `spawn(A, B)` are rejected everywhere (keeping `"not a
   constant expression"` inside constants/defaults). Bare `spawn A, B`
   works in statements, assignments, typed declarations, and `return
   spawn A, B` (including with postfix `if`/`unless`). Bare zero-arg
   `spawn` works in any non-constant expression position. Nested
   `spawn(A, B)` and bare `spawn A, B` inside larger expressions report a
   clear error directing the author to bind a local first.
5. **Shadowing:** Local variables may still shadow top-level user and
   built-in functions. Writing `name()` while `name` is shadowed by a
   local variable, a field of `self`, or a zero-parameter method of `self`
   produces the shadowing error with a note on the shadowing declaration,
   and `midnight tidy` leaves it untouched.
6. **Single-pass reporting:** A file containing multiple forbidden-paren
   slips (including chained calls like `a.b().c()`, nested calls like
   `puts(e.despawn())`, `def foo()`, `spawn(A)`) and a real type error
   reports all of them in a single `midnight check` run.
7. **`midnight tidy` correctness & safety:**
   - Fixes every supported mechanical slip across `FILE` and its
     transitive `require`d files, writing only changed files in `FileId`
     order.
   - Preserves all comments, blank lines, indentation, line endings, and
     UTF-8 strings (including `puts("#hello")` and `#{foo()}`
     interpolations), and never glues adjacent tokens across deletions
     (`flag()? 1 : 2` → `flag ? 1 : 2`, `puts(foo())if c` →
     `puts foo if c`, `xs.each()do` → `xs.each do`, `def foo()end` →
     `def foo end`).
   - Never alters missing-arg calls (`clamp()`), unknown callees,
     constructors (`Image()`, `Vec2()`), shadowed calls (local, `self`
     field, or zero-param `self` method), multiline `puts(…)`/`spawn(…)`,
     `puts(if …)`/`print(if …)`/`emit(if …)`, `spawn(if …)`, `spawn(-1)`,
     `spawn() [C]`, comments inside `foo(\n # c\n)`, nested `spawn(A, B)`,
     `(spawn(A))`, non-constant `X = greet()` / `X = spawn(A)`, or files
     with parse errors.
   - Is idempotent: a second `midnight tidy` on a tidied program reports 0
     changes and `--check` exits `0`.
   - Exits `0` in default mode even when unrelated type errors or
     unfixable nested `spawn(…)` remain (so `midnight tidy FILE &&
     midnight check FILE` surfaces the remaining errors); `--check` exits
     `1` when changes are needed and `0` when clean without modifying
     files; read/load/parse/re-parse errors exit `1` without writing;
     write errors report `cant_write` and exit `1`; usage errors exit `2`.
8. **JSON output:** `midnight tidy --format json` and `midnight tidy
   --check --format json` conform to `docs/json.md` (`format: 3`,
   `first_line` + `tidy_change` + `tidy` on stdout; on failure `first_line`
   alone on stdout and `first_line` + `cant_read`/`error`+`errors`/
   `cant_write` on stderr).
9. **Tests & checks:** `nix flake check` passes cleanly (all unit tests,
   run/fail/panic/plan/loops/json/session suites, clippy with `-D
   warnings`, rustfmt, nixfmt, GPU tests, TSan, window tests, and eval
   harness). `skills/midnight/SKILL.md` stays at or under 150 lines.
10. **No codegen regression:** For valid programs, `emit-wgsl` is
    byte-for-byte identical and `emit-c` differs only in the compiler
    version string (`"0.17.0"`).

---

## Outcome

Implemented in Midnight **0.17.0** (JSON `format` stays `3`).

### Verification

- **AST, parser, and source loading:**
  Added parenthesis and command-root metadata to `FuncDecl`, `StmtKind::{Puts,
  Print, Emit}`, and `ExprKind::{Call, Member, Spawn}` in `src/ast.rs`,
  recorded it in `src/parser.rs` (including bare `return spawn …` via
  `command_expr()` and updated nested bare `spawn` diagnostics), and added
  `SourceMap::len`, `SourceMap::file_ids`, `source::canonical_key`, and
  `source::load_with_overrides` in `src/source.rs`.
- **Single-pass checker diagnostics and `TidyChange` collection:**
  Implemented `check::check_for_tidy`, empty-paren diagnostics and tidy rules
  for zero-parameter `def` (preserving `def +()` operator-arity errors),
  zero-argument functions/methods/members/fields/`do`-loops/compile-time
  image and sheet expressions/`when:` guards, command parentheses on
  `puts`/`print`/`emit`/`spawn`, nested `spawn(A, B)` rejection, shadowing
  diagnostics with definition notes (local variable, `self` field, and
  zero-parameter `self` method), and non-cascading continuation so chained
  calls, nested commands, and unrelated type errors report in a single pass.
- **`midnight tidy` engine and CLI:**
  Added `src/tidy.rs` (bounded fixpoint up to 4 passes, atomic disjoint edit
  selection, token-gluing boundary guard, UTF-8 char-boundary checks,
  in-memory re-parse safety guard via `load_with_overrides`, untouched-file
  skipping, aligned text output, and `tidy_change`/`tidy` JSON lines) and
  wired `midnight tidy FILE [--check] [--format text|json]` in `src/main.rs`.
- **Documentation, skill, and tests:**
  Updated `Cargo.toml` (`0.17.0`), `docs/language.md`, `docs/json.md`,
  `docs/running.md`, `docs/testing.md`, `README.md`, `AGENTS.md`,
  `skills/midnight/SKILL.md` (149 lines), and `tests/COVERAGE.md`; migrated
  affected tests and added `tests/run/bare_calls_and_return_spawn.12am`,
  9 `tests/fail/` diagnostic programs, and 5 `tidy_*` CLI/JSON integration
  tests plus `json_lines::tidy_text`.
- **Codegen parity:** 587/587 valid programs match `0.16.0` on `emit-c`
  (differing only in `"0.16.0"` → `"0.17.0"`) and 164/164 match byte for byte
  on `emit-wgsl` (0 mismatches).
- **Full suite:** 490 compiler unit tests, 5 `midnight-eval` unit tests, 96
  eval harness tests, 146 integration suite tests, `skill_is_short_and_works`,
  `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
  `nix flake check` (all 11 checks: `package`, `clippy`, `rustfmt`, `nixfmt`,
  `evals`, `gpu` 13/13, `tsan` 2/2, `window` 9/9 + smoke), and
  `nix run .#gpu-test` (13/13) all pass cleanly.

### Differences from the design

None.
