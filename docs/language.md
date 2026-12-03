# The Midnight language

This is Midnight 0.19.

Midnight is a compiled, statically typed language for games and
simulations, built around the entity-component-system (ECS) pattern. Its
syntax borrows from Ruby. Source files end in `.12am`.

This document is the reference for what a program means. Where the
compiler and this document disagree, one of them has a bug.

## Contents

- [A first program](#a-first-program) · [The model](#the-model) · [Lexical structure](#lexical-structure) · [Types](#types) · [Variables and values](#variables-and-values) · [Expressions](#expressions) · [Control flow](#control-flow) · [Functions](#functions) · [Declaring data](#declaring-data)
- [Entities](#entities) · [Queries](#queries) · [Structural changes inside `every`](#structural-changes-inside-every) · [Systems and ticks](#systems-and-ticks) · [Events](#events) · [Built-ins](#built-ins) · [Programs and files](#programs-and-files)
- [Driving](#driving) · [The window](#the-window) · [The view](#the-view) · [Drawing](#drawing) · [Keyboard and mouse](#keyboard-and-mouse)
- [GPU systems](#gpu-systems) · [Several cores](#several-cores) · [What things cost](#what-things-cost)
- [Errors](#errors) · [Grammar](#grammar) · [Not in 0.19](#not-in-019) · [Specs](#specs)

## A first program

```ruby
component Position
  x: Float
  y: Float
end

component Velocity
  dx: Float
  dy: Float
end

tag Frozen

system move
  every Position, Velocity, without: Frozen do |pos, vel|
    pos.x += vel.dx * Time.dt
    pos.y += vel.dy * Time.dt
  end
end

system report
  every Entity, Position do |e, pos|
    puts "#{e} is at (#{pos.x}, #{pos.y})"
  end
end

spawn Position(0, 0), Velocity(1, 2)
spawn Position(5, 5), Velocity(-1, 0), Frozen

Time.dt = 0.5
3.times do
  World.tick
end
```

The top-level statements run once, in order. Each `World.tick` runs every
system once, in the order the systems appear in the source.

## The model

A running program has one **world**. The world holds:

- **Entities.** An entity is an identity and nothing else. A value of type
  `Entity` is a handle to one.
- **Components.** A component is a piece of plain data attached to an entity.
  An entity has at most one component of each type. A **tag** is a component
  with no data.
- **Resources.** A resource is a single, global instance of a data type.
- **Events.** An event is a message that systems emit and other systems
  receive.

Behavior lives in **systems** and **functions**. A system is a named block of
code that the world runs once per tick. Systems find the data they work on with
**queries**: "every entity that has a `Position` and a `Velocity`".

Two rules shape the rest of the language:

1. **Everything is a value.** Numbers, strings, lists, structs and components
   are all copied on assignment. There are no object references, no `nil`, and
   no garbage collector.
2. **An `Entity` is the only way to refer to something.** To point at a thing,
   store its `Entity` handle. A handle can outlive its entity; `alive?` says
   whether it has.

There are no classes. Data is declared with `struct` and `component`; behavior
is written in `def` and `system`.

## Lexical structure

Source is UTF-8. A newline ends a statement, except:

- inside `(` … `)` and `[` … `]`,
- after a binary operator, a comma, `=`, or a compound assignment operator,
- when the next line begins with `.` (a method chain).

A `#` starts a comment that runs to the end of the line.

**Identifiers.** Names of variables, functions, systems, methods and fields
begin with a lowercase letter or `_`, followed by letters, digits and `_`.
Function and method names may end in `?` or `!`. Names of types and constants
begin with an uppercase letter.

A `?` or `!` directly after an identifier is part of the identifier, with one
exception: a `!` followed by `=` is not, so `a!=b` is `a != b`. Write the
conditional operator with spaces: `ok ? 1 : 2`.

**Keywords.** These words are reserved:

```
break case component def do else elsif emit end enum event every false gpu
if loop next on print puts render require resource return self spawn strict
struct system tag then true unless until when while
```

`gpu`, `strict` and `render` are used before `system`: see
[Systems and ticks](#systems-and-ticks) and [GPU systems](#gpu-systems).

The names `Int`, `Float`, `Bool`, `String`, `Entity`, `World`, `Time`,
`Math`, `Window`, `Color`, `Image`, `Sheet`, `WindowResized`,
`WindowClosed`, `Key`, `MouseButton`, `Keyboard`, `Mouse`, `KeyPressed`,
`KeyReleased`, `MousePressed`, `MouseReleased`, `WindowFocused`,
`WindowUnfocused` and `Draw`, and the compact type names (`Float32`,
`Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32`), are built in and
can't be redefined.

**Literals.**

| Kind    | Examples                                  |
| ------- | ----------------------------------------- |
| `Int`   | `42`, `1_000_000`, `0xff`, `0b1010`       |
| `Float` | `3.14`, `1_000.5`, `1e-3`, `2.5e6`        |
| `Bool`  | `true`, `false`                           |
| String  | `"hello"`, `'raw'`                        |
| List    | `[1, 2, 3]`, `[]`                         |

A double-quoted string supports the escapes `\n`, `\t`, `\r`, `\0`, `\e`,
`\\`, `\"` and `\#`, and interpolation: `"#{expr}"` inserts `expr.to_s`. A
single-quoted string is taken as written; only `\'` and `\\` are escapes.

## Types

| Type        | Description                                              |
| ----------- | -------------------------------------------------------- |
| `Int`       | 64-bit signed integer. Arithmetic wraps on overflow.     |
| `Float`     | 64-bit IEEE 754 floating point.                          |
| `Bool`      | `true` or `false`.                                       |
| `String`    | Immutable UTF-8 text.                                    |
| `Entity`    | A handle to an entity.                                   |
| `Image`     | A picture to draw: a declared image, a frame of a sheet, either mirrored or turned by quarter turns, or empty. |
| `[T]`       | A list of `T`, for any value type `T`.                   |
| struct      | Declared with `struct`.                                  |
| component   | Declared with `component`.                               |
| event       | Declared with `event`.                                   |
| enum        | Declared with `enum`.                                    |

These are the **value types**: any of them can be the type of a variable, a
field, a parameter or a list element. Tags, sheets and resources are not
value types.

Every expression has a type known at compile time. Types are written out in
three places only: fields, function parameters, and (optionally) function
return values. Local variables take the type of the value they are first
assigned.

**Int to Float.** An `Int` converts to `Float` wherever a `Float` is
expected: in arithmetic with a `Float`, when assigned to a `Float` variable or
field, when passed as a `Float` argument, and when returned from a function
that returns `Float`. Nothing else converts implicitly. To go the other way,
use `to_i`, `floor`, `ceil` or `round`.

**No truthiness.** A condition must be a `Bool`.

**In a GPU system** `Int` and `Float` are 32 bits wide. See
[Arithmetic at 32 bits](#arithmetic-at-32-bits).

### Compact field types

A field or a list element can be stored in less space than an `Int` or a
`Float` takes:

| Type      | Stored as                | Reads as | Range                          |
| --------- | ------------------------ | -------- | ------------------------------ |
| `Float32` | 32-bit IEEE 754          | `Float`  | about 7 significant digits     |
| `Int8`    | 8-bit signed integer     | `Int`    | -128 to 127                    |
| `Int16`   | 16-bit signed integer    | `Int`    | -32,768 to 32,767              |
| `Int32`   | 32-bit signed integer    | `Int`    | about ±2.1 billion             |
| `UInt8`   | 8-bit unsigned integer   | `Int`    | 0 to 255                       |
| `UInt16`  | 16-bit unsigned integer  | `Int`    | 0 to 65,535                    |
| `UInt32`  | 32-bit unsigned integer  | `Int`    | 0 to about 4.3 billion         |

```ruby
component Position
  x: Float32
  y: Float32
end

component Health
  hp: UInt8 = 100
end
```

Compact types describe storage, not arithmetic. They are allowed as the type
of a field (in a struct, component, resource or event) and as the element
type of a list, and nowhere else: variables, parameters and return values are
always `Int` or `Float`. Reading a compact field gives an `Int` or a `Float`,
and all arithmetic happens at 64 bits (at 32 in a GPU system). So
`pos.x += vel.dx * Time.dt` is written the same way whatever the fields'
storage types.

Writing converts back:

- A `Float` stored as `Float32` is rounded to the nearest representable
  value.
- An `Int` stored in a compact integer type must fit. A constant that does
  not fit is a compile error; a computed value that does not fit is a runtime
  error.

`[Float32]` and `[Float]` are different list types and do not convert to each
other. A list literal takes its element type from where it is used.

## Variables and values

A variable is created by its first assignment and keeps that type:

```ruby
count = 0            # Int
name = "midnight"     # String
ratio: Float = 1     # annotated; the Int converts
scores: [Int] = []   # an empty list needs a type from somewhere
```

A variable belongs to the block it was created in (a function body, a branch
of an `if`, a loop body, a `do` block) and to blocks nested inside that one.
To use a value after an `if`, create the variable before it. Block parameters
must not reuse a name that is already in scope.

Assignment copies the value. After `b = a`, changing `b` does not change `a`,
whatever the type:

```ruby
a = [1, 2, 3]
b = a
b.push(4)
puts a.length   # 3
```

Copies of strings and lists are cheap: storage is shared until one copy is
modified.

### What can be modified

Something that can be assigned to or modified in place is a **place**:

- a local variable,
- a block parameter of a query `every` (see [Queries](#queries)),
- a component of an entity, written `entity[Component]`,
- a field of a resource, written `Resource.field`,
- a field or list element of any place: `pos.x`, `path.points[0].x`.

These are read-only: function and method parameters, `self`, constants, and
the block parameters of `on`, of list iteration and of counting loops.
Assigning to one, or to a part of one, is a compile error.

The parameters of a query `every` are the only variables that are views into
the world. Anything else read out of the world is a copy:

```ruby
health = target[Health]    # a copy
health.hp -= 10            # changes the copy only
target[Health].hp -= 10    # changes the component
```

## Expressions

Operators, from tightest to loosest:

| Operators                       | Notes                                   |
| ------------------------------- | --------------------------------------- |
| `f(x)`, `x.name`, `x[i]`, `A::B` | calls, members, indexing, enum variants |
| `!`                             | logical not                             |
| `**`                            | power, right-associative                |
| unary `-`                       | `-2 ** 2` is `-4`                       |
| `*`, `/`, `%`                   |                                         |
| `+`, `-`                        |                                         |
| `<`, `<=`, `>`, `>=`            | do not chain                            |
| `==`, `!=`                      |                                         |
| `&&`                            | short-circuit                           |
| `\|\|`                          | short-circuit                           |
| `c ? a : b`                     | conditional                             |

Assignment (`=`, `+=`, `-=`, `*=`, `/=`, `%=`) is a statement, not an
expression. `a += b` means `a = a + b` with the place `a` located once, for
every type that has `+`: numbers, strings, lists, and structs that define it.
The other compound forms follow the same rule.

A `-` directly before a number literal is part of the literal, so `-1.abs` is
`1` and `-1.upto(1)` counts from `-1`. The one exception is `**`, which binds
tighter: `-2 ** 2` is `-4`.

**Arithmetic.** `+`, `-`, `*`, `/`, `%` and `**` work on `Int` and `Float`.
If either operand is a `Float`, so is the result. Integer division rounds
toward negative infinity and `%` takes the sign of the divisor, as in Ruby:
`-7 / 2` is `-4` and `-7 % 3` is `2`. Integer division or modulo by zero is a
runtime error. `Int ** Int` is an `Int` and a negative exponent is a runtime
error. `x ** 2.0` is `x * x`. A program gives the same `Float` results in a
release build and in a debug build.

`+` also joins two strings or two lists. `*` repeats a string or a list:
`"-" * 20`, `[0] * 64`.

**Comparison.** `==` and `!=` compare any two values of the same type (or an
`Int` with a `Float`), by content: strings by their bytes, lists element by
element, structs field by field, entities by identity, and images by
declaration, frame and orientation. `<`, `<=`, `>` and `>=` work on numbers
and on strings.

**Evaluation order.** Operands and arguments are evaluated left to right. The
right-hand side of an assignment is evaluated before the place on the left is
written.

**`if`, `unless` and `case` are expressions** when every branch ends in a
value of the same type (after `Int` to `Float` conversion) and, for `if`, an
`else` is present:

```ruby
label = if hp > 50 then "healthy" else "hurt" end
```

## Control flow

```ruby
if hp <= 0
  puts "dead"
elsif hp < 20
  puts "hurt"
else
  puts "fine"
end

unless ready
  puts "waiting"
end

puts "low" if hp < 20          # modifier form
return unless target.alive?    # works with `unless` too

while n > 0
  n -= 1
end

until done
  done = step
end

loop do
  break if finished?
end
```

`then` lets a branch share the line: `if a then b else c end`.

**`case`** compares one value against candidates with `==`. The value may be
an `Int`, a `String`, a `Bool` or an enum; an `Image` can't be one, as a
struct can't.

```ruby
case team
when Team::Red then puts "red"
when Team::Blue, Team::Green
  puts "cool colors"
end
```

When the value is an enum and there is no `else`, every variant must be
covered; the compiler names the missing ones.

**Counting loops and list iteration** use `do` blocks:

```ruby
3.times do |i|            # 0, 1, 2; the parameter is optional
  puts i
end

1.upto(3) do |i| ... end      # 1, 2, 3
3.downto(1) do |i| ... end    # 3, 2, 1

names.each do |name| ... end
names.each_with_index do |name, i| ... end
```

List iteration walks the list as it was when the loop started; changing the
list inside the loop does not affect the walk. To update elements in place,
loop over indexes: `xs.length.times do |i| xs[i] *= 2 end`.

`break` leaves the nearest enclosing loop and `next` skips to its next
iteration. This holds for every loop form, including `every` and `on`. The
one exception is the `every` of a [GPU system](#gpu-systems), which `break`
cannot leave.

Blocks are not values. `do |…| … end` is accepted only by the loop
forms in this document.

## Functions

```ruby
def clamp(v: Float, lo: Float, hi: Float) -> Float
  return lo if v < lo
  return hi if v > hi
  v
end

def greet
  puts "hello"
end
```

- Parameter types are required. Parameters are read-only.
- The value of the last expression is the return value. `return` exits early.
- The return type may be left out; it is then inferred from the body. A
  function whose value depends on a call to itself, directly or through
  other functions, must declare it.
- A function with no parameters is declared without parentheses (`def greet`,
  `def -@ -> Vec2`), and every zero-argument function, method, built-in
  member, or `do`-block loop is called without parentheses (`greet`, `rand`,
  `e.despawn`, `World.run`, `v.length`, `3.times do |i|`). Calls with one or
  more arguments use parentheses (`clamp(x, 0, 1)`, `rand(10)`), and
  zero-argument type constructors keep parentheses (`Vec2()`, `Color()`,
  `Image()`). Writing empty `()` on a zero-parameter `def` or a
  zero-argument call is a compile error.
- A local variable, parameter, or block parameter may share a name with a
  top-level user function or built-in function, and hides it when the name is
  used bare. While a local variable, a field of `self`, or a zero-parameter
  method of `self` hides a zero-argument function, that function cannot be
  called by name until the shadowing name is renamed (calling it with `()`
  reports the shadow). Functions that take arguments (`clamp(x, 0, 1)`,
  `rand(10)`) and methods of `self` (`self.m`) remain callable.
- Functions may be used before they are defined, and may do anything a system
  can: query, spawn, emit, and read or write resources. A function that a
  GPU system calls is held to the rules of [GPU systems](#gpu-systems).

There is no overloading: each function name is defined once.

## Declaring data

### Structs

A struct is a plain value with named fields and, optionally, methods.

```ruby
struct Vec2
  x: Float = 0
  y: Float = 0

  def +(other: Vec2) -> Vec2
    Vec2(x + other.x, y + other.y)
  end

  def *(k: Float) -> Vec2
    Vec2(x * k, y * k)
  end

  def length -> Float
    Math.sqrt(x * x + y * y)
  end
end
```

**Construction.** `Vec2(3, 4)` gives the fields in order. `Vec2(y: 4, x: 3)`
names them, in any order. The two forms don't mix. A field with a default may
be left out: by name in the keyword form, or from the end in the positional
form. `Vec2()` uses every default.

**Defaults** are constant expressions: literals, constants, enum variants,
operators, constructors, `Color.hex(…)`, the color helpers `c.scale(f)`,
`Color.lerp(a, b, t)` and `c.with_alpha(a)`, `Gradient.down`, `Gradient.right`
and `Gradient.out`, list literals, `Entity.none`, `Image()`, constant
expressions of images and sheets, and `Math` functions and constants.

**Methods.** Inside a method, the fields of the receiver are in scope by name
and `self` is the whole value. Methods cannot modify the receiver; a method
that computes a changed value returns it. Call a zero-parameter method as
`value.name` (without parentheses) and a method that takes arguments as
`value.name(args)`.

A method named `+`, `-`, `*`, `/` or `%` defines that operator for the struct
on the left-hand side: `a + b` calls `a.+(b)`. `-@` defines unary minus.
`==` and `to_s` are provided for every struct and can't be redefined.

A struct can't contain itself, except through a list.

### Enums

```ruby
enum Team
  Red
  Blue
  Green
end
```

Variants are written `Team::Red`. Enums support `==`, `!=`, `case` and
`to_s` (which gives `"Red"`).

### Components and tags

```ruby
component Health
  hp: Int
  max: Int = 100
end

tag Player
```

A `component` is declared, constructed and used like a struct, methods
included, and has at least one field. In addition, it can be attached to
entities and named in queries.

A `tag` has no fields. It is attached to and removed from entities like any
component, and filters queries, but has no value: it can't be constructed,
stored in a variable or read from an entity.

### Resources

```ruby
resource Score
  points: Int = 0
  best: Int = 0
end

Score.points += 10
```

A resource is one global instance. Every field needs a default. Fields are
read and written as `Score.points`, from anywhere. A resource as a whole is
not a value.

### Events

```ruby
event Hit
  target: Entity
  damage: Int
end
```

An event is declared and constructed like a struct. See [Events](#events) for
how it is sent and received. An event with no fields is written with an empty
body.

### Constants

```ruby
GRAVITY = 9.81
ORIGIN = Vec2(0, 0)
HERO = Image("art/hero.png")
WALK = Sheet("art/walk.png", 16, 16)
JUMP = WALK[8]
```

A top-level assignment to a capitalized name defines a constant. Its value is
a constant expression that may use constants defined above it, or one of the
three image and sheet declaration forms: `Image(path)`,
`Sheet(path, cell_width, cell_height)` and `Image(width, height, colors, rows)`
(see [Images](#images)). Those three forms stand as the whole value of a
top-level constant and nowhere else.

Constant expressions also include `Color.hex(…)`, the color helpers
(`c.scale(f)`, `Color.lerp(a, b, t)` and `c.with_alpha(a)`) and the
constructors of a `Gradient` (`Gradient.down(a, b)`, `right`, `out`) when
their arguments are constant expressions, `Image()`, an image constant, `SHEET[i]` with a constant-expression index, `SHEET.first` and
`SHEET.last`, mirrors (`.flip_x`, `.flip_y`) and quarter turns (`.turn_cw`,
`.turn_ccw`, `.turn_180`) of any of these, a sheet's `frames`, `columns` and
`rows`, and `width` or `height` of any of them. Indexing a list constant is
not a constant expression. Constants are visible everywhere and can't be
changed.

## Entities

```ruby
player = spawn Position(0, 0), Health(hp: 50), Player
```

`spawn` creates an entity with the listed components and returns its handle.
Each argument is a component value, or a bare type name: a tag, or a
component whose fields all have defaults. Listing a type twice is a compile
error. `spawn` alone creates an entity with no components.

`spawn`, like `puts`, `print`, `emit` and `require`, takes its arguments
without command parentheses; writing `(` directly after `puts`, `print`,
`emit` or `spawn` is a compile error (writing `(` after whitespace starts a
grouped expression as the first argument, as in `puts (1 + 2) * 3`).

- Bare `spawn` with no arguments creates an entity with no components and is
  valid in any non-constant expression (`e = spawn`, `units.push(spawn)`,
  `[spawn, spawn]`, `return spawn`).
- `spawn` with arguments (`spawn A, B`) is valid in four command positions,
  each also allowing a trailing `if` or `unless` modifier: as a standalone
  statement (`spawn Player, Health(10)`), on the right-hand side of an
  assignment (`e = spawn Player, Health(10)`), on the right-hand side of a
  typed variable declaration (`e: Entity = spawn Player, Health(10)`), or on
  the right-hand side of `return` (`return spawn Player, Health(10)`).
  Writing `spawn` with arguments inside a larger expression (bare or
  parenthesized) is a compile error: bind it on the line before
  (`e = spawn …`).

| Operation              | Meaning                                                    |
| ---------------------- | ---------------------------------------------------------- |
| `e[Health]`            | The entity's `Health`, as a place: `e[Health].hp -= 1`.    |
| `e[Health] = Health(5)` | Replace the component's value. The entity must have one.  |
| `e.has?(Health)`       | Whether the entity has the component or tag.               |
| `e.add(Health(5), Player)` | Attach components. One that is already present is replaced. |
| `e.remove(Health, Player)` | Detach components. Absent ones are ignored.            |
| `e.despawn`            | Destroy the entity and its components.                     |
| `e.alive?`             | Whether the handle still refers to a living entity.        |
| `Entity.none`          | A handle that is never alive.                              |

Handles are safe to keep. When an entity is destroyed, every handle to it
stops being alive, and a new entity never revives an old handle.

Operations on a dead handle are forgiving where they can be: `has?` is
`false`, and `add`, `remove` and `despawn` do nothing. Reading or writing
`e[C]` when `e` is dead or has no `C` is a runtime error, because there is no
value to give. Check with `alive?` and `has?` first when unsure.

## Queries

```ruby
every Position, Velocity do |pos, vel|
  pos.x += vel.dx
end

every Entity, Health, with: Player, without: [Dead, Frozen] do |e, health|
  puts "#{e} has #{health.hp} hp"
end
```

`every` runs its block once for every entity that matches. The block takes one
parameter per term, in order.

- A **term** is a component type or `Entity`. The entity must have every
  component listed. A component parameter is a view of that entity's
  component: assigning to it or to its fields changes the world. An `Entity`
  parameter is the entity's handle.
- **`with:`** adds types the entity must have, without binding them.
  **`without:`** lists types the entity must not have. Each takes one type or
  a bracketed list. Tags go here; they are not terms.
- There is at least one term. `every Entity do |e|` visits every entity.

Queries are checked at compile time: every name must be a component or tag,
no type may appear twice, and the number of block parameters must match the
number of terms.

The order in which entities are visited is not specified, but it is
deterministic: the same program with the same input visits them in the same
order. A loop that runs on [several cores](#several-cores) gives what
visiting the entities in that order gives, and what it queues, emits and
draws is in that order.

`every` can be used anywhere statements can: in systems, in functions and at
the top level. Queries nest, which is how pairs of entities are compared.

`World.count(…)` takes the same terms and filters and returns the number of
matching entities without visiting them. `World.count` with no arguments is
the number of living entities.

## Structural changes inside `every`

`spawn`, `despawn`, `add` and `remove` change which entities a query matches.
Outside a query they take effect immediately. **Inside an `every` block they
are queued, and applied in order when the outermost `every` finishes.** This
includes code in functions called from the block.

While changes are queued:

- An entity returned by `spawn` is alive but has no components yet.
- A despawned entity is still alive, and removed components are still
  present.
- `has?`, `e[C]` and other queries see the world as it was before the queued
  changes.

Writing to component fields is not a structural change and always takes
effect at once.

```ruby
system reap
  every Entity, Health do |e, health|
    e.despawn if health.hp <= 0    # applied when this loop ends
  end
end
```

`break`, `next` and `return` inside `every` behave as usual; queued changes are
applied when the outermost `every` is left, however it is left.

The changes a loop on [several cores](#several-cores) queues are applied in
the order one thread makes them in.

## Systems and ticks

```ruby
system move
  every Position, Velocity do |pos, vel|
    pos.x += vel.dx * Time.dt
  end
end
```

A system is a named block of statements with no parameters. It has its own
local variables, and `return` ends it early. Systems are not called by name.
System names share a namespace with functions. There are two kinds of system:

- **Simulation systems** (`system`, `gpu system`, `strict gpu system`) update
  world state. Each simulation tick runs every simulation system once, in
  source order (see [Programs and files](#programs-and-files) for the order
  across files).
- **Render systems** (`render system`, `gpu render system`,
  `strict gpu render system`) draw frames from read-only world state. Each
  render pass runs every render system once, in source order. Modifiers must
  appear in the order `[strict] [gpu] [render] system` (`strict` applies only
  to `gpu` systems).

Systems declared with `gpu` run their queries on the GPU and follow rules of
their own; see [GPU systems](#gpu-systems). Render systems are strictly
read-only and are the only place `Draw.*` statements and `Time.alpha` may be
used (directly or through helper `def`s reachable only from render systems);
see [Drawing](#drawing).

### System header clauses (`when:`, `layer:`, `camera:`, `filter:`, `blend:`)

Any system declaration—simulation or render, CPU or GPU—may carry optional
comma-separated clauses after the system name:

```ruby
gpu system sim_particles, when: Game.mode == Mode::Playing && World.count(Particle) > 0
  every Particle do |p|
    p.x += p.dx * Time.dt
  end
end

render system draw_title, when: Game.mode == Mode::Title, layer: 10, filter: Filter::Crisp
  Draw.text(120, 90, "PRESS SPACE", 24, Color(255, 255, 255))
end

render system draw_world, layer: 0, camera: world_cam, filter: Filter::Pixel
  Draw.circle(0, 0, 12, Color(255, 220, 80))
end

render system sun_glow, layer: 1, blend: Blend::Add
  Draw.circle(380, 60, 90, Gradient.out(Color(255, 236, 190, 150), Color(255, 236, 190, 0)))
end
```

- **Simulation systems** accept `, when: EXPR` (`Bool`) only. Writing `layer:`,
  `camera:`, `filter:` or `blend:` on a simulation system is a compile error.
- **Render systems** (`render system`, `gpu render system`,
  `strict gpu render system`) accept any subset of `, when: EXPR` (`Bool`),
  `, layer: EXPR` (`Int`), `, camera: EXPR` (`Camera2D`), `, filter: EXPR`
  (`Filter`) and `, blend: EXPR` (`Blend`), in any order, at most one of each.
- **`blend:`** takes a constant expression of the built-in enum `Blend`:
  `Blend::Add`, `Blend::Over`, or a constant that holds one; anything else,
  a call or a variable included, is the error `` `blend:` takes a constant ``. It is
  not evaluated while the program runs: the system has its blend before its
  `when:` runs. `blend: Blend::Over` means what leaving the clause out
  means, and compiles to the same code. A system whose blend is `Add` is a
  **light system** and each of its draws a **light draw**: it adds light at
  the end of its layer (see [Light](#light)). `blend` is a clause name only
  where `:` follows, so a variable or field named `blend` still compiles.
- **A light system draws shapes, without `z:`.** In a light system, and in
  a render-only helper `def` while a light system calls it (directly or
  through other `def`s), a draw with `z:`, `Draw.text` and `Draw.image` are
  compile errors at the draw, with a note naming the light system and the
  call that reaches the `def`: a light adds after every draw of its layer,
  so it has no place among them to sort into. A `def` that a light system
  and a system without light both call is an error for the light system's
  calls only. A light system may use `when:`, `layer:`, `camera:` and
  `filter:`, every shape statement with a `Color` or a `Gradient`, `angle:`
  and `end_width:`, and `every` loops on several cores or on the GPU.
- Every clause begins with a comma after the system name (and between clauses)
  on the system header line; a clause's expression may span lines inside
  parentheses or after a binary operator, as everywhere.
- **Evaluation order and short-circuiting:** `when:` is always evaluated first
  at that system's turn in source order (during each simulation tick for
  simulation systems; during each render pass for render systems). When `when:`
  is `false`, the remaining clauses (`layer:`, `camera:`, `filter:`) and the
  system body are skipped completely—launching zero GPU dispatches, uploads, or
  downloads and leaving pending events untouched. When `when:` is `true` (or
  absent), any `layer:`, `camera:`, and `filter:` clauses evaluate left to right
  in source order before the body runs; omitted clauses reset to their defaults
  (`layer: 0`, screen/view space, `View.filter`, `Blend::Over`) on every
  render system.
- Every header clause runs on the CPU in 64-bit ordinary Midnight, even on
  `gpu system`, `strict gpu system`, `gpu render system`, and `strict gpu
  render system`—so `World.count`, `Keyboard.*`, `Mouse.*`, `Window.*`,
  `View.*`, strings, lists, `e[C]`, and 64-bit `Math.*` are all allowed.
- Every header clause—and transitively every `def` it calls—is strictly
  read-only: it cannot modify resources (including `Window.background`,
  `View.letterbox`, `View.filter`, or `View.fit`/`integer`/`expand`/`reset`),
  components, or `Time.dt`, perform structural ECS operations (`spawn`, `add`,
  `remove`, `despawn`), use `emit` or `on`, advance random state (`rand`,
  `srand`), write output (`puts`, `print`), call `clock`, `sleep`, `exit`,
  `World.stop`, `World.tick`, `World.run`, or `Window.open`, or call `Draw.*`.
  `return` is not allowed directly inside a header clause expression.
- Reading `Time.alpha` is allowed in any header clause of a render system
  (directly or through a helper `def`, enabling smooth camera interpolation in
  `camera:`) and forbidden in a simulation system's `when:` guard.

- `World.tick` runs one simulation tick. When a window is open, shown and not
  driven, `World.tick` paces to `Time.dt` and then runs one render pass at
  `Time.alpha = 1.0` and presents the frame (skipped when hidden).
- `World.run` runs repeatedly until `World.stop` is called during a tick. When
  a window is open, shown and not driven, `World.run` decouples simulation from
  rendering with a fixed-timestep accumulator loop: simulation ticks consume
  exact `Time.dt` intervals while render passes run at the display's refresh
  rate with `Time.alpha` in `[0.0, 1.0)`. Headless, driven, and windowless runs
  execute unpaced simulation ticks (and headless runs render lazily on demand).
- `World.stop` asks `World.run` to return. It has no effect outside
  `World.run`.

`World.tick` and `World.run` are called from top-level code, outside any
`every`. Calling either while a tick is in progress, or inside the body of an
`every`, is an error: a compile error where the call stands in the body, a
run-time error where it is reached through a function.

The built-in resource `Time` describes the clock of the simulation:

| Field          | Type    | Meaning                                              |
| -------------- | ------- | ---------------------------------------------------- |
| `Time.tick`    | `Int`   | Ticks completed. `0` during the first tick. Read-only. |
| `Time.dt`      | `Float` | Simulated seconds per tick. Starts at `1.0 / 60`. Writable. |
| `Time.elapsed` | `Float` | Simulated seconds completed. Read-only.              |
| `Time.alpha`   | `Float` | Interpolation fraction for rendering (`[0.0, 1.0)` in decoupled `World.run`, `1.0` in manual `World.tick` and default headless/driven renders, or the explicit `ALPHA` of `render ALPHA`). Read-only; readable only in render systems and render-only helper `def`s. |

At the end of each simulation tick, `Time.tick` goes up by one and
`Time.elapsed` by `Time.dt` (so render systems observe the completed tick
count). Ticks run as fast as they can; nothing waits for real time, unless a
window is open: see [The window](#the-window).

## Driving

`MIDNIGHT_DRIVE=FILE` gives any program its **commands**: one to a line,
read from a file or a named pipe, or, with `MIDNIGHT_DRIVE=-`, from
standard input, which puts the program in a [session](#a-session). A
line that is empty or begins with `#` is skipped, and the spaces around a
command are. With commands a program is **driven**, and it runs no tick
that a command did not let run: before each tick begins, window open or
not, the runtime carries out commands until one lets the tick run. So
the same program and the same commands give the same answers on every
machine: a file of commands is a test or a replay, and a session is a
conversation with a program that stays where it is between commands.

| Command | Meaning |
| ------- | ------- |
| `tick`, `tick N` | Let the next tick, or the next `N` ticks, run. |
| `query TERMS`, `query TERMS from N` | Print the entities an `every` with these terms would visit, and their components. |
| `resource NAME` | Print a resource the program declares. |
| `quit` | End the program where it stands. |

The commands of a window are in [Without a display](#without-a-display)
and [Commands for the keyboard and the mouse](#commands-for-the-keyboard-and-the-mouse);
they need an open window.

- Commands are carried out between ticks, so `query` and `resource` see
  the world as the last tick and the top-level code after it left it,
  every queued change applied.
- When the commands of a file run out, ticks run freely; an open window
  is closed as by `close`, and so is a window opened later, in its first
  tick. A program whose `World.run` ends only by `World.stop` runs until
  it calls it, or until a `quit` ends the file.
- When the program ends by its last statement or by `exit`, the commands
  up to the next `tick` are carried out. After `exit` they see the world
  as it was where `exit` was called, part way through a tick if it was
  called in a system, with `Time.tick` the tick in progress, and, if it
  was called inside an `every`, without the changes that loop queued.
- **`quit`** takes nothing and is answered `midnight: drive: quit`; the
  program carries out no other command. Before the program's end it ends
  as `exit` would between ticks: standard output written out, an open
  window closed without a tick, the last `stats` line written, status 0.
  After the program's end, `quit` lets the end go on as the end of a
  file's commands does: an open window is closed, the last `stats` line
  is written, a debug build checks its buffers, and the status is the
  one the program ended with.
- A run-time error, an error of the device or the window, or a wrong
  command in a file ends the program at once: a pending `tick` is not
  answered and no further command is carried out. In a session a wrong
  command is refused instead.
- Each command is answered on standard error, when it has been carried
  out: `midnight: drive: ` and the command as it was written, and more
  for some. For `tick` the line comes when its last tick has finished,
  and says how many ticks have run if the program ended first:

  ```
  midnight: drive: tick 3
  midnight: drive: tick 5: the program ended after 2 ticks
  ```

**`query`** takes the terms of an `every`: one or more terms, each a
component or `Entity`, then `with:` and `without:` as
[Queries](#queries) has them, each at most once, then `from N` if given,
`N` a whole number from 0 up. Its answer lists the entities that match,
in the order an `every` with these terms visits them, from row `N` (or
0), at most 100. A row is two spaces, the entity, and each component
term in the order written, as `to_s` prints it; tags are not listed. The
first line says the command, `Time.tick` as `N ticks`, the number of
entities that match as `N rows`, and, when the rows that follow are not
all of them, the first and last listed, or `none from N` when none is:

```
midnight: drive: query Body, without: Frozen: 4 ticks, 100000 rows, 0 to 99
midnight: drive:   Entity(0v1) Body(x: 12.5, y: 40.25, vx: 1.0, vy: 0.5)
…
midnight: drive: query Body from 200000: 4 ticks, 100000 rows, none from 200000
midnight: drive: query Ghost: 4 ticks, 0 rows
```

**`resource`** takes the name of a resource the program declares; the
built-in `Time`, `Window`, `Keyboard` and `Mouse` are not read. Its answer
is the command, the ticks, and the resource as `to_s` would print a
struct of its fields, `Flags()` for one with none:

```
midnight: drive: resource Score: 3 ticks, Score(points: 30, best: 30)
```

In both, a `Float32` is written with the fewest digits that read back as
the same 32-bit value, read either as a 32-bit or as a 64-bit number
rounded to 32 bits; `to_s` of a `Float32` writes its 64-bit value. An
`Image` field prints as `to_s` prints it (`MOTH[2].flip_x`, `ROAD.turn_cw`,
`Image()`).

A query of a component that a GPU system keeps on the device reads it as
top-level code would: the column is brought back, and `stats` counts it
in the line of the last tick that ended. Afterwards the copy on the CPU
is current too, so later `stats` lines can differ from those of a run
without the query. What the program prints does not change.

These stop the program with status 1 and a line that names the file and
the line number, or are refused in a session; when more than one
applies, the first in the line, left to right, is reported:

```
query: `NAME` is not a component or tag of this program; it has NAMES
query: tag `NAME` can't be a term; filter with `with: NAME`
query: `Entity` can't be a filter
query: `NAME` appears twice
query: at least one component or `Entity` comes before `with:` and `without:`
query: `from` takes a row number from 0 up
`query` takes the terms of an `every`
resource: `NAME` is not a resource of this program; it has NAMES
resource: `NAME` is built in; `resource` reads the program's own resources
`resource` takes the name of a resource
unknown command `NAME`
`tick` takes a number of ticks from 1 up, or nothing
`quit` takes nothing
can't `COMMAND`: no window is open
```

The last of the `query` and `resource` groups is for a line that cannot
be read as the command at all. `NAMES` lists what the program has, in
the order it declares them, a required file's where its `require` is,
all on the one line: for `query` its components and tags together, a tag
followed by ` (tag)`; for `resource` its resources, the built-in ones
left out; `none` when there are none.

```
query: `Bal` is not a component or tag of this program; it has Ball, Paddle, Frozen (tag)
resource: `Average` is not a resource of this program; it has Score, Stats
```

A command of the window while
`Window.open?` is false stops the program with ``can't `COMMAND`: no
window is open``, `COMMAND` as written (`capture` and `draws` say ``can't
capture: no window is open`` and ``can't list the draws: no window is
open``), before anything else about the command is judged; between a
`close` and the tick it takes effect in, the window is open. A file of
commands that cannot be opened stops the program with status 1 when the
first command is wanted.

```
midnight: drive: steps.drive:4: query: `Postion` is not a component or tag of this program; it has Position, Velocity, Frozen (tag)
```

`MIDNIGHT_FORMAT=json` writes each answer and error as a JSON object;
[JSON output](json.md) describes them.

### A session

With `MIDNIGHT_DRIVE=-` the program reads its commands from standard
input and is **in a session**. Everything above holds: the same
commands, the same answers, the same tick rule. Four rules differ.

1. **A wrong command is refused.** Every command error that stops a
   program driven by a file, of this section, of the window and of the
   keyboard and the mouse, `capture` with no device among them, instead
   writes `midnight: drive: refused: ` and the error's message, without
   the file and the line, and the program goes on to the next command:

   ```
   midnight: drive: refused: a frame of 16000x40 pixels is larger than 8192 by 8192
   ```

   A refused command changes nothing in the program: no tick runs, no
   input is given, no window changes size or scale, and the commands
   before and after it are carried out as if it had not been sent. A
   `capture` refused because its file cannot be written may have created
   or emptied that file, opened a headless window's device (and printed
   its `info` line), and counted a submission and a wait in the next
   `stats` line. A run-time error, an error of the device or the window,
   and running out of memory still end the program at once.

2. **A `ready` line each time the program waits for a command.** Before
   it reads the first line, and after each line it reads, the program
   writes a `ready` line, unless it ends while carrying the line out:
   after `quit`, a run-time error, an error of the device or the window,
   or running out of memory none follows, and the end of standard error
   is the end of the answer. It gives `Time.tick`, the number of bytes
   the program has written to standard output since it started, and
   whether the program has ended; `1 tick` and `1 byte out` for one:

   ```
   midnight: drive: ready: 10 ticks, 117 bytes out
   midnight: drive: ready: 64 ticks, 2048 bytes out, the program has ended
   ```

   Standard output is written out before it. A line that is empty or a
   comment gets its `ready` too. What the program writes while it
   carries out a line (its output, the answers, `info` lines) comes
   before that line's `ready`. A `stats` line comes where a file has it:
   the line of a tick with the command that lets the next tick run, or
   with `quit` or the end of input. So a client that writes a line and
   reads up to the next `ready`, or to the end of standard error, never
   waits for nothing, and the count of bytes splits standard output,
   read on a pipe of its own, exactly between the lines.

3. **At its end, a program in a session waits.** When the program ends
   by its last statement or by `exit`, a pending `tick` is answered as in
   a file, and the program then carries out commands until `quit` or the
   end of input: `query`, `resource`, `draws` and `capture` see the world
   as a file's end commands do. A `tick` is answered `tick: the program
   ended after 0 ticks` (`tick 5: …` for `tick 5`) and changes nothing.
   Its `ready` lines say `the program has ended`.

4. **The end of input ends the program** as `quit` does, without writing
   a line: at once when the program is waiting for a command, and
   otherwise when the `tick` it is carrying out has run its ticks. A last
   line without a line break is carried out first. A program whose
   standard output or error has no reader left may end earlier, by
   `SIGPIPE`.

Commands are read between ticks only: a `tick N` that is running is not
interrupted. A program in a session may show its window, but the window
is not serviced while the program waits for a command: a resize or close
at the desktop is seen when the next tick begins. With
`MIDNIGHT_THREADS` set to `awake` every thread keeps polling while the
program waits.

The commands of a session without its refused ones, up to its first
`tick` after the program's end, make a file of commands that gives the
same standard output and answers, the line numbers of the JSON form
aside.

`midnight session start` holds a program in a session for commands sent
one call at a time with `midnight drive`; [Running](running.md#sessions)
describes them.

## The window

```ruby
Window.background = Color(16, 16, 32)
Window.open("Drift", 800, 600)

system report
  on WindowResized do |size|
    puts "#{size.width} by #{size.height}"
  end
end

World.run
puts "closed after #{Time.tick} ticks"
```

A program can open a window, keep real time while it is open, learn that
it was resized or closed, and show a frame at the end of every tick. A
frame is the window's background color with the shapes, text and images the
tick drew over it: see [Drawing](#drawing).

The names `Window`, `View`, `Camera2D`, `Filter`, `Color`, `Gradient`,
`Blend`, `Image`, `Sheet`, `WindowResized` and `WindowClosed` are built in
and can't be declared by a program. A program that names `Window`, `View`,
one of the two events, `Draw`, or something of the
[keyboard and the mouse](#keyboard-and-mouse) other than the enums `Key` and
`MouseButton` **has a window**. `Color`, `Gradient`, `Camera2D`, `Filter`
and `Blend` alone are plain value types (as `Key` and `MouseButton` are), and
`Image` and `Sheet` alone do not give a program a window either; a `Draw.image`
statement does, as every draw does. A name counts where it stands for the
built-in: an enum variant spelled the same, declared in an `enum` or written
after `::`, does not count.

**`Color`** is a struct, as if declared

```ruby
struct Color
  r: UInt8 = 0
  g: UInt8 = 0
  b: UInt8 = 0
  a: UInt8 = 255
end
```

Its components are the bytes of an sRGB color, the numbers a paint
program or a style sheet shows: `Color(255, 128, 0)` is orange. It is a
plain value with the rules of any struct, and may be a field of a
component. A component out of range is the error it is for any `UInt8`.

`Color.hex("…")` constructs a `Color` from a compile-time plain string
literal (single- or double-quoted, with no interpolation) in any of the
four hex forms, with a required leading `#`, case-insensitive ASCII hex
digits, and no whitespace:

- `#RGB` — each nibble is duplicated, `a = 255` (`Color.hex("#f80")` == `Color(255, 136, 0, 255)`)
- `#RGBA` — each nibble is duplicated (`Color.hex("#f80c")` == `Color(255, 136, 0, 204)`)
- `#RRGGBB` — `r`, `g`, `b` byte pairs, `a = 255` (`Color.hex("#102030")` == `Color(16, 32, 48, 255)`)
- `#RRGGBBAA` — `r`, `g`, `b`, `a` byte pairs (`Color.hex("#ff880080")` == `Color(255, 136, 0, 128)`)

`Color.hex(…)` is checked and lowered to `Color(r, g, b, a)` at compile
time, so it is a constant expression and works everywhere `Color(…)`
works: standalone programs without a window, constants, field defaults,
written picture palettes, split loops on several cores, and GPU systems
(strict and non-strict).

**Color helpers** make a color from colors:

| Expression | Type | Meaning |
| --- | --- | --- |
| `c.scale(f)` | `Color` | `r`, `g` and `b` each multiplied by `f` (`Float`), rounded and limited to 0..255; `a` kept. |
| `Color.lerp(a, b, t)` | `Color` | Each of `r`, `g`, `b` and `a` is `Math.lerp` of the two colors' bytes (as `Float`s) by `t` (`Float`), rounded and limited to 0..255. |
| `c.with_alpha(a)` | `Color` | `c` with its `a` set to `a` (`Int`) limited to 0..255. |

- "Rounded" is `x.round`: to the nearest whole number, halves away from
  zero. "Limited" is a clamp to 0..255. A product or an interpolation that
  is NaN gives 0. So `Color(10, 20, 30, 40).scale(0.5)` is
  `Color(5, 10, 15, 40)`, `Color(255, 0, 0).scale(2.0)` is
  `Color(255, 0, 0, 255)`, and
  `Color.lerp(Color(0, 0, 0), Color(255, 255, 255), 0.5)` is
  `Color(128, 128, 128, 255)` (127.5 rounds up).
- `t` is not limited before `Math.lerp`: `Color.lerp(a, b, 1.5)`
  extrapolates, then each byte is limited.
- The arithmetic is that of the code they stand in: 64-bit in ordinary
  code and constants, 32-bit in a GPU block, under the strict rules in a
  strict GPU system. None of the three can fail, so in a GPU block they
  never make the block wait, unlike a `Color(…)` built from numbers the
  compiler cannot bound.
- All three are constant expressions when their arguments are, and work in
  split loops on several cores, header clauses, render systems and GPU
  blocks. `c.with_alpha` takes an `Int`: alpha is a byte from 0 to 255.
- `c.scale(0.7)` darkens and keeps alpha;
  `Color.lerp(c, Color(255, 255, 255, c.a), 0.3)` lightens and keeps alpha.

**`Gradient`** is a plain value that paints a shape with two colors, made
only by its three constructors, which cannot fail:

```ruby
SKY = Gradient.down(Color(70, 110, 180), Color(220, 220, 230))
GLOW = Gradient.out(Color(255, 236, 190, 150), Color(255, 236, 190, 0))
FADE = Gradient.right(Color(0, 0, 0, 200), Color(0, 0, 0, 0))
```

| Constructor | First color | Second color |
| --- | --- | --- |
| `Gradient.down(top, bottom)` | at the top of the shape's box | at the bottom |
| `Gradient.right(left, right)` | at the left of the box | at the right |
| `Gradient.out(center, edge)` | at the center of the box | at its edge |

- A `Gradient` may be a constant, a local, a field of a struct, component,
  resource or event, a list element, a parameter or a result, and in a GPU
  block it follows the rules of `Color` (built, held in locals, read from a
  component, a constant or a resource field).
- `==` and `!=` compare both colors and the direction. `to_s` writes the
  constructor with each color as `to_s` writes a `Color`:
  `Gradient.down(Color(r: 70, g: 110, b: 180, a: 255), Color(r: 220, g: 220, b: 230, a: 255))`.
- Its fields cannot be read by name (``unknown field `from` for `Gradient` ``:
  keep the colors it is made from in constants), and `Gradient(…)` is an
  error naming the three constructors. All-zero bytes are
  `Gradient.down(Color(0, 0, 0, 0), Color(0, 0, 0, 0))`, which paints
  nothing.
- A `Gradient` stands only as the color of `Draw.rect`, `Draw.circle`,
  `Draw.ellipse`, `Draw.line` and `Draw.triangle`. `Draw.text`,
  `Draw.image`, `Window.background` and `View.letterbox` take a `Color`.
  How a shape is painted with one is in [Gradients](#gradients).

**`Blend`** is the built-in enum of the `blend:` header clause of a render
system, as if declared

```ruby
enum Blend
  Over
  Add
end
```

`Over`, the default and the value of all-zero bytes, lays each draw over
what is under it; `Add` makes the system's draws add light (see
[Light](#light)). `Gradient` and `Blend` are put into a program only when
its source names them (or, for `Blend`, writes a `blend:` clause).

**`Window`** is a resource with one instance, like `Time`:

| Member                 | Type    | Meaning                                         |
| ---------------------- | ------- | ----------------------------------------------- |
| `Window.open(title, width, height)` | | Opens the window. `title` is a `String`; `width` and `height` are `Int`, in points. Takes an optional trailing named `resizable: Bool` (defaults to `true`); `resizable: false` requests a fixed-size window. A statement: it has no value. |
| `Window.open?`         | `Bool`  | Whether a window is open. Read-only.            |
| `Window.resizable?`    | `Bool`  | Whether the window was opened resizable (`true` before open and after close for default; reflects the last `Window.open`'s `resizable:` option while open). Read-only. |
| `Window.width`         | `Int`   | Width in points. Read-only.                     |
| `Window.height`        | `Int`   | Height in points. Read-only.                    |
| `Window.pixel_width`   | `Int`   | Width of a frame in pixels. Read-only.          |
| `Window.pixel_height`  | `Int`   | Height of a frame in pixels. Read-only.         |
| `Window.background`    | `Color` | What a frame is filled with. Starts as `Color(0, 0, 0)`. Its `a` is ignored: a window is opaque. |
| `Window.focused?`      | `Bool`  | Keys go to the window. Read-only. See [Keyboard and mouse](#keyboard-and-mouse). |

A **point** is the unit a desktop measures windows in. On most displays a
point is a pixel; on a display with a scale of 2 a window of 800 by 600
points has frames of 1600 by 1200 pixels. A program asks for a size in
points, so a window is the same size to the eye on every display, and
reads the pixel size where it needs the exact grid.

Before a window is opened the four sizes are 0. After one is closed they
keep their last values. The fields are read wherever a resource field is,
in a GPU system too. Assigning to any member but `background` is a compile
error.

**`Window.open`** follows the rule of `World.tick`: it is called from
top-level code; it is a compile error in the body of an `every` and in a
GPU system, and a run-time error while a tick is in progress or when it is
reached through a function inside an `every`. It is also a run-time error
when a window is already open, when `width` or `height` is less than 1 or
more than 8192, and when no window can be shown (see
[Without a display](#without-a-display)). When it returns, the window is
open, shows a frame of the background color, and the four sizes hold what
the desktop gave it, which need not be what was asked for. A window may be
opened again after it was closed.

**Events.** What happens to the window reaches the program when a tick
begins, before the first system runs, as events:

```ruby
event WindowResized
  width: Int
  height: Int
  pixel_width: Int
  pixel_height: Int
end

event WindowClosed
end
```

- `WindowResized` is emitted when any of the four sizes has changed since
  the last tick began, once, with the sizes the window has now. The fields
  of `Window` change at the same moment and at no other: during a tick
  they do not change.
- `WindowClosed` is emitted when the person at the desktop has closed the
  window. The window is gone when the tick begins: `Window.open?` is
  false.

They are received with `on`, by the rules of every event: emitted at the
start of a tick, they are seen by every `on` of that tick. Emitting one of
them is a compile error.

**Closing the window ends `World.run`.** In the tick that begins with
`WindowClosed`, the runtime also calls `World.stop`. So a program whose
last statement is `World.run` ends when its window is closed, having run
one last tick in which it can react, and a program that ticks in a loop of
its own writes

```ruby
while Window.open?
  World.tick
end
```

When a program ends, by its last statement, `exit` or a run-time error,
its window closes.

**Ticks keep real time while a window is open.** In a shown, undriven window:

- **`World.run`** runs a fixed-timestep accumulator loop in integer
  nanoseconds:
  - Simulation systems consume exact `Time.dt` quanta (with conservative ±0.2 ms
    interval snapping to eliminate 59.94 Hz vs. 60 Hz phase-wrap stutters and
    at most 8 catch-up ticks per frame; if persistently overloaded, the
    accumulator clears so the simulation degrades cleanly to smooth slow motion).
  - Render systems run at the display's refresh rate with `Time.alpha` in
    `[0.0, 1.0)` (skipped on 0-tick frames when no render system reads
    `Time.alpha` and no new tick has run, or during an interactive resize until
    the next tick emits `WindowResized`).
  - Surface presentation prefers `Mailbox`, then `Fifo`, then `Immediate`.
    Non-blocking modes (and skipped `Fifo` frames) pace to the display's
    refresh period queried from SDL 3 (falling back to 60 Hz).
  - A window that is hidden, minimized or on another workspace skips rendering
    and surface acquisition completely while keeping simulation ticks running at
    their `Time.dt` pace (polling SDL events at least every 16.67 ms so unhide
    and close respond promptly).
- **Manual `World.tick`** keeps a 1:1 loop: each tick waits until `Time.dt`
  real seconds after the tick before it began (the first after `Window.open`
  begins at once), runs all simulation systems, and then runs all render
  systems at `Time.alpha = 1.0` and presents the frame (skipped when hidden).

Nothing about simulation depends on real time or display refresh rate.
`Time.tick`, `Time.dt` and `Time.elapsed` are the simulated values they always
were, `Time.alpha` cannot be read from simulation code, and a program with no
window open, a headless one, or a driven one ticks as fast as it can.

**A frame for each render pass.** Each render pass runs every render system in
source order and produces a **frame**: the window's size and background as they
are then, and the list of what the render systems drew (see
[Drawing](#drawing)). Its picture is `Window.pixel_width` by
`Window.pixel_height` pixels of the background with the draws over it, in
order. A frame is first a list, and its picture is made from the list on the
device that GPU systems use. Headless capture requires `MIDNIGHT_GPU_FLAGS`
only (no SDL 3); showing a window on the desktop also requires
`MIDNIGHT_WINDOW_FLAGS`.

**Determinism.** A window brings its sizes, its closing, its focus and the
keyboard and the mouse into a program from outside, and all of them enter
only when a tick begins. A headless run takes all of them from its
commands alone, so it prints the same output on every machine and for
every run; a driven window on the desktop takes its focus, the keyboard
and the mouse from its commands too. Everything the desktop can tell a program of the keyboard and
the mouse is something a command can say. A frame's list of draws is
part of what a program computes and follows the same rules. Its picture
is the same on every device but where
[Determinism of a frame](#determinism-of-a-frame) allows a difference:
the background and every opaque draw give exactly their bytes, and each
byte of the background is cleared as that byte divided by 255.

### Without a display

`MIDNIGHT_WINDOW` is a comma-separated list of words, read when the
program starts, by programs with a window only:

| Word       | Meaning                                                       |
| ---------- | ------------------------------------------------------------- |
| `headless` | Show no window. `Window.open` gives a window of exactly the size asked for, at a scale of 1, that exists in the program only. Ticks are not held to real time. |
| `info`     | Print one line to standard error when a window opens: its sizes, and where it is shown (`wayland`, `x11` or `cocoa`) and how frames reach it (`mailbox`, `immediate` or `fifo`), or `headless`, plus `, fixed` when opened with `resizable: false`. A driven window adds `midnight: window: input from commands`. A shown window that is not driven prints `midnight: window: focused` each time it gains the focus and `midnight: window: pointer inside` each time the pointer enters it. |

A word that is not in the table is reported once, when the program starts.
A headless window touches no desktop, and no device until a frame is
captured. Nothing closes a headless window but its commands: without
`MIDNIGHT_DRIVE`, a program that waits for it with `World.run` runs until
it is stopped from outside.

Without `headless`, a program that cannot show a window stops at
`Window.open` with a run-time error that says why and names
`MIDNIGHT_WINDOW=headless`:

```
drift.12am:2: runtime error: Window.open: no window can be shown: no display was found; set MIDNIGHT_WINDOW=headless to run without one
```

The reasons are: `the program was built without the window flags`,
`` MIDNIGHT_GPU has `off` ``, `no display was found`, `no device can draw
to the desktop`, `DEVICE can't draw to the desktop`, and failures of the
window system that name what failed. On Linux a display is found only
through `WAYLAND_DISPLAY`, `WAYLAND_SOCKET` or `DISPLAY`; Wayland is tried
before X11.

A driven window, as [Driving](#driving) describes, is not held to real
time, headless or not, and takes its keyboard, mouse and focus from its
commands alone. The table below has the commands of the window; those of
the keyboard and the mouse are in
[Commands for the keyboard and the mouse](#commands-for-the-keyboard-and-the-mouse).
Each needs an open window.

| Command        | Meaning                                                    |
| -------------- | ---------------------------------------------------------- |
| `resize W H`   | The window becomes `W` by `H` points, each from 1 to 8192, as if resized at the desktop. Headless only. |
| `scale S`      | A point becomes `S` pixels, a decimal number from 0.5 to 4 with at most six places; a pixel size is the size in points times `S`, halves rounded up. Headless only. |
| `close`        | The window is closed, as if at the desktop.                |
| `render`, `render ALPHA` | Run the program's render systems at `Time.alpha = 1.0` (or `ALPHA`, a non-negative decimal number from `0` to `1` with at most eight decimal places) to build the current frame, and present it when the window is shown. |
| `capture FILE` | Write the last frame to `FILE` as a PNG.                   |
| `draws`, `draws from N` | Print the last frame as text: its size, its background and its draws, in order, at most 100. See [The command `draws`](#the-command-draws). |

- **Lazy headless rendering:** In headless mode, simulation ticks do not run
  render systems automatically. Instead, `draws` or `capture` lazily runs the
  render systems once at `Time.alpha = 1.0` if a new tick has completed since
  the last render (and reuses that frame for subsequent `draws`/`capture` calls
  until the next `tick` or `render`). On a shown driven window, the final tick
  of `tick` or `tick N` renders and presents synchronously at `Time.alpha = 1.0`
  before answering `tick`.
- `render` and `render ALPHA` run the render systems immediately against the
  current world state without advancing simulation ticks or mutating any
  simulation state, including at tick 0 right after `Window.open`. Calling
  `render` after `exit` ran mid-tick is an error (`can't \`render\`: the program
  exited during a tick`).
- `resize`, `scale` and `close` take effect in the tick that begins next,
  through the events above. `close` is carried out in its place among the
  commands of the keyboard and the mouse: in the tick it closes, what
  those commands do after it reaches no window. A program that ticks
  before `Window.open`, or between a close and another `Window.open`,
  takes `tick` commands for those ticks too.
- The last frame is the frame of the last tick that ended while the window
  was open, or, before such a tick, the one `Window.open` showed.
  `capture` writes it as a PNG of 8 bits each of red, green, blue and
  alpha, `Window.pixel_width` by `Window.pixel_height`, alpha 255. The
  same pixels always give the same file.
- The answer to `capture` adds the value `Time.tick` had when the frame
  was made, its size in pixels and the CRC-32 of its pixels, four bytes
  each, rows from the top:

  ```
  midnight: drive: capture after.png: 3 ticks, 320x200, crc 5f1d02c9
  ```

- A command of the window with the wrong arguments, a `resize` or `scale`
  in a program that is not headless or that would make a frame larger
  than 8192 pixels on a side, and a `capture` that cannot be made (no
  device, the file cannot be written) stop the program with status 1 and
  a line that names the file and the line number, or are refused in a
  [session](#a-session). `resize` and `scale` check the frame's size
  before they change the window:

  ```
  midnight: drive: steps.drive:4: `resize` needs MIDNIGHT_WINDOW=headless
  midnight: drive: steps.drive:9: can't capture: no window is open
  ```

`MIDNIGHT_GPU=off` means what it says for frames as well: the program uses
no device, so it shows no window and captures nothing. Its frames are
still made as lists, and `draws` prints them. A window that is
shown uses the device the program's GPU systems use, or, in a program
without one, asks for an adapter that can draw to it; a headless window
opens the device at its first `capture`. A failure of the window or its
surface after `Window.open` has returned prints `midnight: window error:
…` and ends the program with status 70, as an error from the device does;
so does a window the desktop makes larger than 8192 pixels on a side.

## The view

```ruby
Window.background = Color(16, 16, 32)
View.letterbox = Color(4, 4, 10)
View.integer(320, 200)
View.filter = Filter::Pixel
Window.open("View", 640, 400, resizable: false)
```

A program with a window draws in **view coordinates**. By default the view
matches the window (`Window.width` by `Window.height` points, `Filter::Crisp`),
so programs that never mention `View` behave identically to drawing in window
points. Naming `View` lets a program choose a fixed or expanding logical
coordinate space, configure letterboxing and default 2D filtering, and use
`Camera2D` transforms in render systems.

**`Filter`** is a built-in enum available to every program:

```ruby
enum Filter
  Crisp
  Pixel
  Smooth
end
```

- `Filter::Crisp` (the default): binary pixel-center coverage and point-sampled
  texels/glyphs with no edge smoothing (`±0` opaque, `±1` per translucent draw).
- `Filter::Pixel`: analytic anti-aliased edges on shapes and silhouettes, with
  sharp-bilinear 2×2 filtering on images and bitmap text (razor-sharp texel
  interiors at integer scale, smooth 1-pixel transitions across texel edges at
  fractional HiDPI scales, camera zoom, or rotation).
- `Filter::Smooth`: analytic anti-aliased edges on shapes and silhouettes,
  bilinear 2×2 premultiplied filtering on images, and sharp-bilinear filtering
  on bitmap text.

**`View`** is a built-in resource with one instance (like `Window`; refused by
`MIDNIGHT_DRIVE` `resource View`):

| Member | Type | Meaning |
| ------ | ---- | ------- |
| `View.fit(width, height)` | | Letterboxed logical canvas of `width` by `height` (`Int`, 1..8192). Scales uniformly to fit the framebuffer, centered; draws clip strictly to the viewport, and `View.letterbox` fills any bars. |
| `View.integer(width, height)` | | Whole-pixel scaled canvas of `width` by `height` (`Int`, 1..8192). Scales by the largest integer physical pixel factor `k >= 1` that fits, centered; falls back to `fit` when the framebuffer is smaller than `width` by `height` pixels. |
| `View.expand(width, height)` | | Expanding aspect canvas with minimum size `width` by `height` (`Int`, 1..8192). Fills the entire framebuffer with zero bars; the narrower axis stays `width` or `height` and the wider axis expands proportionally. |
| `View.reset` | | Returns to the default window mode (`View.width == Window.width`, `View.height == Window.height`, zero bars). Bare call (no `()`). |
| `View.width` | `Float` | Active logical view width (`0.0` before `Window.open` in default mode; configured width under `fit`/`integer`/`expand`). Read-only. |
| `View.height` | `Float` | Active logical view height. Read-only. |
| `View.scale` | `Float` | Active physical pixels per logical view unit (`0.0` before `Window.open`). Read-only. |
| `View.letterbox` | `Color` | Bar color outside the viewport under `fit` and `integer`. Starts as `Color(0, 0, 0)`. Its `a` is ignored. Writable in simulation/top-level code. |
| `View.filter` | `Filter` | Frame-wide default filter. Starts as `Filter::Crisp`. Writable in simulation/top-level code. |

- `View.fit`, `View.integer`, `View.expand`, and `View.reset` are statements
  callable from top-level code (before or after `Window.open`) and simulation
  systems. Calling them or assigning to `View.letterbox`/`View.filter` inside a
  render system, system header clause, or GPU system is a compile error.
- Passing `width` or `height` outside `1..8192` to `View.fit`, `View.integer`,
  or `View.expand` is a runtime error. Changing `View` mode updates
  `View.width`, `View.height`, `View.scale`, and `Mouse` mapping immediately
  while the window is open, and recomputes automatically on `WindowResized` and
  HiDPI `scale` changes.

**`Camera2D`** is a built-in value struct available to every program:

```ruby
struct Camera2D
  x: Float = 0.0
  y: Float = 0.0
  zoom: Float = 1.0
  angle: Float = 0.0
end
```

A `Camera2D` centers world point `(x, y)` in the middle of the active viewport,
scales world units by `zoom`, and rotates the camera by `angle` radians
clockwise (so a positive `angle` turns the viewed scene counter-clockwise). A
camera passed to a render system's `, camera: EXPR` header clause transforms
every draw in that system from world coordinates to the viewport; when `zoom <=
0` or any field is non-finite, the system's draws cover zero pixels without
panicking.

`Camera2D` provides four exact 64-bit coordinate conversion methods on the CPU
(using Midnight's exact 64-bit `Math.cos`/`Math.sin`, safe on several cores,
forbidden in GPU blocks):

| Method | Type | Meaning |
| ------ | ---- | ------- |
| `cam.world_x(vx, vy)` | `Float` | World `x` corresponding to view-space `(vx, vy)` (e.g. `Mouse.x, Mouse.y`). |
| `cam.world_y(vx, vy)` | `Float` | World `y` corresponding to view-space `(vx, vy)`. |
| `cam.view_x(wx, wy)` | `Float` | View-space `x` corresponding to world `(wx, wy)`. |
| `cam.view_y(wx, wy)` | `Float` | View-space `y` corresponding to world `(wx, wy)`. |

Calling any of these four methods with `cam.zoom <= 0` is a runtime error; any
non-finite field or argument returns `NaN`. `Camera2D` is a 64-bit struct and
cannot be stored in a component queried by a GPU system.

## Drawing

```ruby
component Ball
  x: Float32
  y: Float32
  prev_x: Float32
  prev_y: Float32
  dx: Float32
  dy: Float32
end

system move
  every Ball do |ball|
    ball.prev_x = ball.x
    ball.prev_y = ball.y
    ball.x += ball.dx
    ball.y += ball.dy
    ball.dx = -ball.dx if ball.x < 4.0 || ball.x > 316.0
    ball.dy = -ball.dy if ball.y < 4.0 || ball.y > 196.0
  end
end

render system show
  Draw.rect(0, 190, 320, 10, Color(40, 40, 60))
  every Ball do |ball|
    rx = Math.lerp(ball.prev_x, ball.x, Time.alpha)
    ry = Math.lerp(ball.prev_y, ball.y, Time.alpha)
    Draw.circle(rx, ry, 4, Color(255, 200, 0))
  end
end

Window.background = Color(16, 16, 32)
Window.open("Balls", 320, 200)
spawn Ball(20, 30, 20, 30, 2, 1.5)
spawn Ball(200, 90, 200, 90, -1, 2)
World.run
```

A program draws with statements inside `render system` (and `gpu render system`
/ `strict gpu render system`). Render systems may carry comma-separated header
clauses `when:`, `layer:`, `camera:`, `filter:` and `blend:` (see
[System header clauses (`when:`, `layer:`, `camera:`, `filter:`, `blend:`)](#system-header-clauses-when-layer-camera-filter-blend));
any render system header clause may read `Time.alpha` (which prevents decoupled
`World.run` from skipping 0-tick frames) but may not call `Draw.*`. `Draw.rect`,
`Draw.circle`, `Draw.ellipse`, `Draw.line`, `Draw.triangle`, `Draw.text` and
`Draw.image` each add one shape, text or image to the current render pass's
frame. Nothing is drawn that the source does not draw, and each render system
starts with its own explicit or default `(layer, camera, filter, blend)` state
rather than inheriting state from an earlier system.

`Draw` is a built-in name and can't be declared by a program. A program
that names it has a window (see [The window](#the-window)). `Draw` is not
a value and has no fields. Its members are seven statements:

| Statement | Draws |
| --------- | ----- |
| `Draw.rect(x, y, width, height, color)` | The rectangle whose top left corner is at `x`, `y`, `width` wide and `height` high; takes optional trailing `angle: a` and/or `z: key`. |
| `Draw.circle(x, y, radius, color)` | The disc around `x`, `y`; takes optional trailing `z: key`. |
| `Draw.ellipse(x, y, rx, ry, color)` | The ellipse centered at `x`, `y`, `rx` across and `ry` down from its center; takes optional trailing `angle: a` (around its center) and/or `z: key`. |
| `Draw.line(x1, y1, x2, y2, width, color)` | The line from `x1`, `y1` to `x2`, `y2`, `width` thick, with round ends; takes optional trailing `end_width: w` and/or `z: key`. |
| `Draw.triangle(x1, y1, x2, y2, x3, y3, color)` | The triangle with those corners, in either direction; takes optional trailing `z: key`. |
| `Draw.text(x, y, text, size, color)` | The text whose first character's cell has its top left corner at `x`, `y`, in lines `size` high; takes optional trailing `z: key` (see [Text](#text)). |
| `Draw.image(x, y, image, scale, color)` | The image whose top left corner is at `x`, `y`, each texel `scale` square, multiplied by `color`; takes optional trailing `angle: a` and/or `z: key` (see [Images](#images)). |

- Every positional argument of a shape but the last is a `Float`; `Draw.text`
  takes a `String` third, and `Draw.image` takes an `Image` third. `color` is
  a `Color`, or, for the five shapes, a `Gradient` (see
  [Gradients](#gradients)). All seven statements accept an optional trailing
  named `z:` (`Float`, stored as 32-bit `Float` for sorting within the draw's
  layer; CPU render systems without `blend: Blend::Add` only); `Draw.rect`,
  `Draw.ellipse` and `Draw.image` also accept `angle:` (`Float`), and
  `Draw.line` accepts `end_width:` (`Float`), each in either order with `z:`.
  An `Int` converts to `Float` as everywhere.
- **The tapered line.** `Draw.line(x1, y1, x2, y2, width, color, end_width: w)`
  draws a disc of diameter `width` around the first end, a disc of diameter
  `w` around the second, and everything between the lines that touch both,
  as one shape with one coverage test, so a branch drawn with it has no
  seam. An end whose width is 0 ends in a point. It is a shape of its own
  even when `w` equals `width`; the line without `end_width:` is the line
  of 0.18 exactly.
- **The ellipse.** `Draw.ellipse` with `rx` equal to `ry` is an ellipse,
  tested by the ellipse's formula; it may differ from `Draw.circle` at a
  pixel whose center lies within a rounding step of the rim.
- Positions and sizes are in **view coordinates** (or world coordinates inside
  a render system with `, camera:`), `x` to the right and `y` down: the space
  of `Mouse.x`, `Mouse.y`, `View.width` and `View.height`. A shape or image
  lying partly or wholly outside the viewport is clipped strictly to the
  viewport rectangle.
- Each is a statement: it has no value. It is written with its
  parentheses and every positional argument by position; only `angle:` (on
  `Draw.rect`, `Draw.ellipse` and `Draw.image`), `end_width:` (on
  `Draw.line`) and `z:` (on all seven) are given by name after the
  positional arguments, each at most once, evaluated strictly in written
  order.
- A `width`, a `height`, a `radius`, a `size` or a `scale` that is not
  greater than zero draws nothing, and so do an ellipse whose `rx` or `ry`
  is not greater than zero, a tapered line whose `width` or `end_width` is
  below zero or both of them zero, the empty image, a draw
  with a NaN among its numbers, a `Draw.rect`, `Draw.ellipse` or
  `Draw.image` whose `angle` is `NaN`, `Infinity` or `-Infinity`, and a draw
  whose `z:` is `NaN`.
  None is an error while the program runs; a `scale` written as a number
  literal below zero is a compile error that says to mirror with `flip_x` or
  `flip_y`.
- The numbers of a draw, `angle`, `end_width` and `z` included, are kept as
  32-bit `Float`s, each rounded to the nearest when the statement runs.

**Rotation.** `Draw.rect`, `Draw.ellipse` and `Draw.image` take an optional
trailing named argument `angle:`:

```ruby
Draw.rect(x, y, width, height, color, angle: a)
Draw.ellipse(x, y, rx, ry, color, angle: a)
Draw.image(x, y, image, scale, color, angle: a)
```

- `angle` is in **radians**, rotating **clockwise on screen**, matching
  Midnight's y-down coordinate system: `(Math.cos(a), Math.sin(a))` points
  right at `0`, down at `Math::PI / 2`, left at `Math::PI` and up at
  `-Math::PI / 2`, so `Math.atan2(dy, dx)` passes straight to `angle:`.
- `(x, y)` keeps its upright meaning: the top left corner of the upright box
  (`width` by `height` for `Draw.rect`, `image.width * scale` by
  `image.height * scale` for `Draw.image`). Rotation pivots around the center
  of that box: `(x + width * 0.5, y + height * 0.5)` for `Draw.rect`, and
  `(x + image.width * scale * 0.5, y + image.height * scale * 0.5)` for
  `Draw.image`. An entity stored by its center subtracts half the box size:
  `Draw.image(e.x - img.width * scale * 0.5, e.y - img.height * scale * 0.5, img, scale, WHITE, angle: e.angle)`.
  An ellipse is centered already and turns around `(x, y)`.
- Quarter turns and `angle:` are orthogonal: `Draw.image(x, y, BAR.turn_cw, 2, WHITE, angle: a)`
  places the turned box (`BAR.height * 2` wide by `BAR.width * 2` high) at
  `(x, y)` and rotates that box around its center.
- Arguments evaluate left to right: the five positional arguments first, then
  `angle`. A runtime error in an earlier argument (such as an out-of-range
  sheet index in `image`) stops the program before `angle` is evaluated.
- Rotated `Draw.rect`, `Draw.ellipse` and `Draw.image`, and tapered lines,
  are allowed everywhere the other draws are: `render system`s, render-only
  helper `def`s, independent loops on several cores inside `render system`s,
  and `gpu render system`s (strict and non-strict).
- `angle: 0`, `angle: -0.0` and a subnormal `angle` draw identically to the
  upright statement. A non-finite `angle` (`NaN`, `Infinity` or `-Infinity`)
  covers no pixels and is not a runtime error.
- `Draw.circle`, `Draw.line`, `Draw.triangle` and `Draw.text` take no
  `angle:` (a compile error), and only `Draw.line` takes `end_width:`.

**Where and read-only rules.** `Draw.*` statements and `Time.alpha` may appear
only inside a render system (`render system`, `gpu render system`,
`strict gpu render system`) or a helper `def` reachable solely from render
systems. Writing a `Draw.*` statement or reading `Time.alpha` in a simulation
`system`, `gpu system`, or top-level code (directly or through a helper `def`)
is a compile error.

Render systems are strictly **read-only** over simulation state (checked
transitively across all called `def`s):

- Allowed: reading component fields (`every`, `e[C]`, `e.has?(C)`, `e.alive?`,
  `World.count`), constants, resource fields, `Time.tick`, `Time.dt`,
  `Time.elapsed`, `Time.alpha`, `Window.*`, `Keyboard.*`, `Mouse.*`, local
  variables (including mutating local lists), pure helper functions, and
  `Draw.*` (subject to GPU rules in `gpu render system`).
- Forbidden (compile error): writing any component field (`pos.x =`, `e[C] =`,
  list mutators on component fields), writing any resource field (including
  `Window.background =`, which must be set at top level or in a simulation
  system), writing `Time.dt`, `spawn`, `despawn`, `add`, `remove`, `emit`,
  `on`, `rand`, `rand(n)`, `srand`, `puts`, `print`, `clock`, `sleep`, `exit`,
  `World.stop`, `World.tick`, `World.run`, and `Window.open`.

In a `gpu render system`, draws also follow the rules of
[Draws in a GPU system](#draws-in-a-gpu-system).

**Interpolation.** To render smoothly at higher refresh rates than the
simulation tick rate, store the previous tick's pose on components (for
example `prev_x`, `prev_y`, `prev_angle`), copy the current pose into `prev_*`
at the start of the simulation system before integrating, and interpolate in
the render system with `Math.lerp(prev, curr, Time.alpha)` and
`Math.lerp_angle(prev_angle, angle, Time.alpha)`.

**The frame.** Each render pass starts a fresh list, runs every render system
in source order, and snapshots the list with the window's size and background
as the new frame. `Window.open` begins with an empty frame of the background
color. Nothing of a previous frame is carried into the next.

**Order, layers, and `z:` sorting.** A frame renders in ascending **painter's
order**:

1. **Coarse `layer:`** (an `Int`, default `0`): every render system's draws
   belong to its `layer:` (`layer: -10` draws behind `layer: 0`, which draws
   behind `layer: 10`). Systems targeting the same `layer:` keep their source
   order.
2. **Per-draw `z:`** (an optional `Float`, rounded to 32-bit `Float`, default
   `0.0` when omitted in a layer where any draw specifies `z:`): within a layer,
   draws sort stably in ascending `z:` order (`-Infinity < negative < -0.0 ==
   +0.0 < positive < +Infinity < NaN`). Ties preserve emission order (render
   systems in source order, statements in theirs, `every` entities in visiting
   order). `-0.0` sorts equal to `+0.0` while keeping `-0.0` in `draws` text
   and JSON. Draws with `z: NaN` sort last, still appear in `draws`, and cover
   zero pixels.
3. **GPU spans:** `gpu render system` supports `layer:`, `camera:`, and
   `filter:` with zero CPU–GPU downloads; `z:` on a draw inside a `gpu render
   system` is a compile error. When a GPU span shares a `layer:` with
   `z:`-sorted CPU draws, the GPU span stays whole on the device and interleaves
   at `z = 0.0` by its emission order relative to CPU draws.
4. **Split loops:** CPU `every` loops drawing with `z:` remain independent and
   run on several cores (`cores` in `midnight loops`), producing bit-identical
   order to one thread.
5. **Light:** the draws of a light system take their place in this order like
   any draw (at `z: 0.0` in a layer where a draw has `z:`), but their light is
   laid onto the frame at the end of their layer, after every other draw of
   it (see [Light](#light)).

A draw is added when its arguments have been evaluated (strictly left to right
in written order, including `angle:`, `end_width:` and `z:`): in `Draw.rect(f, 0, 8, 8, c)`,
what `f` draws comes before the rectangle.

The visiting order of a query is deterministic and not specified (see
[Queries](#queries)), and it changes when an entity is despawned: two
shapes of one `every` that overlap can change which is on top unless ordered by
separate statements, `layer:`, or `z:`:

```ruby
render system show
  every Position, with: Floor do |pos|
    Draw.rect(pos.x, pos.y, 16, 16, Color(60, 60, 60))
  end
  every Position, with: Player do |pos|
    Draw.circle(pos.x + 8, pos.y + 8, 6, Color(255, 255, 255), z: pos.y)
  end
end
```

**A program that draws or declares a render system opens a window.** A program
that declares a render system or has a `Draw` statement and no `Window.open`
anywhere is a compile error:

```
error: nothing opens a window for `Draw.rect` to draw in
  --> balls.12am:18:3
   |
18 |   Draw.rect(0, 190, 320, 10, Color(40, 40, 60))
   |   ^^^^^^^^^ open one with `Window.open(title, width, height)`
```

The compiler knows the names other toolkits give these calls. `Draw.rectangle`,
`Draw.oval`, `Draw.ellipse_rotated`, `Draw.sprite`, `Draw.rect_rotated`,
`Draw.rotated_rect`, `Draw.rect_pro`, `Draw.image_rotated`,
`Draw.rotated_image`, `Draw.sprite_rotated`, `Draw.image_ex`,
`Draw.texture_pro`, `Draw.polygon`, `Draw.poly`, `Draw.quad`, `Draw.path`,
`Draw.curve`, `Draw.bezier`, `Draw.spline`, `Draw.arc`, `Draw.capsule`,
`Draw.taper`, `Draw.stroke`, `Draw.gradient` and its kin, `Draw.light`,
`Draw.glow`, `Draw.blend` and its kin, `draw_circle`, `fill_rect`,
`load_image`, and a `Circle` or `Sprite` that is constructed or spawned are
errors that name the statement, value or clause to write (see [Text](#text)
and [Images](#images) for the rest). So are passing a sixth positional
argument for the angle instead of `angle:`, putting a named option before a
positional argument, writing options such as `rotation:`, `rot:`,
`degrees:`, `deg:`, `pivot:`, `origin:`, `center:`, `anchor:` or `flip_x:`,
giving `angle:` on `Draw.circle`, `Draw.line`, `Draw.triangle` or
`Draw.text`, giving `end_width:` on any draw but `Draw.line`, writing a
second width as `taper:`, `width2:`, `tip_width:`, `to_width:`, `end:`,
`w2:` or `width_end:`, writing `blend:` on a draw, and giving a color first,
which says the color goes last:

```
error: `Draw.circle` takes its color last
  --> balls.12am:20:17
   |
20 |     Draw.circle(Color(255, 200, 0), ball.x, ball.y, 4)
   |                 ^^^^^^^^^^^^^^^^^^ write `Draw.circle(x, y, radius, color)`
```

### Which pixels a shape covers

A frame has `Window.pixel_width` by `Window.pixel_height` pixels. When logical
`View` scaling is active, draws are mapped into the centered viewport rectangle
`(vp_x, vp_y, vp_w, vp_h)` and clipped strictly to it; `View.letterbox` fills
pixels outside the viewport under `View.fit` and `View.integer`. Inside a
render system with `, camera:`, world coordinates map through the camera's
`(x, y, zoom, angle)` into the viewport.

- **Under `Filter::Crisp` (the default):** Each pixel center `(i + 0.5, j + 0.5)`
  maps back to view or world coordinates in 32-bit operations (for default
  unscaled window mode, `((i + 0.5) * (width / pixel_width), (j + 0.5) *
  (height / pixel_height))`). **A shape covers the pixels whose centers are
  inside it.** A pixel is covered or it is not; no edge is smoothed.
- **Under `Filter::Pixel` and `Filter::Smooth`:** Shapes compute pixel-space
  analytic coverage in `[0, 1]` directly from the physical pixel center (box
  area for upright and rotated rectangles, radial coverage for circles and
  capsule lines, exact Sutherland-Hodgman polygon area for triangles, and
  the forms of [Smoothed ellipses and tapered lines](#smoothed-ellipses-and-tapered-lines)),
  and composite via premultiplied alpha-over. Images sample a 2×2 premultiplied
  neighborhood clamped strictly to the image or sheet cell (preventing sprite
  sheet bleed and dark transparent halos) with sharp-bilinear weights under
  `Filter::Pixel` and bilinear weights under `Filter::Smooth`, multiplied by
  1-pixel outer silhouette coverage. `Draw.text` uses sharp-bilinear 2×2
  filtering under both `Filter::Pixel` and `Filter::Smooth`. Two separate
  shapes sharing a fractional or diagonal edge composite via alpha-over
  (`0.5` over `0.5` = `0.75`), allowing up to 25% background bleed along the
  shared seam; aligned upright rectangles have zero seam, and `Filter::Crisp`
  has zero seams on all touching triangles and rectangles.

- **Rectangle.** A center `(px, py)` is inside when `x <= px < x + width`
  and `y <= py < y + height`. When `angle:` is given, `(px, py)` is first
  rotated back around the rectangle's center by `angle`, and the rotated
  center is tested against the upright rectangle.
- **Circle.** Inside when the center is nearer to `x`, `y` than `radius`.
- **Triangle.** Inside when the center is on the inner side of all three
  edges. A center exactly on an edge is inside when that edge is a left
  edge, one with the triangle to its right, or a top edge, one that is
  level with the triangle below it. An edge's test is computed from its two
  ends in one order, whichever triangle it belongs to, so two triangles
  that share an edge, with the same numbers for its two ends, cover each
  pixel along it once. A triangle with no area covers nothing.
- **Line.** The pixels of the rectangle that is `width` thick and runs
  along the line from end to end, a center exactly on one of its two long
  edges counting for the left or the top one of the two, and the pixels of
  a circle of radius `width / 2` around each end. A line whose ends are
  the same point is that circle.
- **Ellipse.** Inside when the center, taken relative to `x`, `y` and,
  with `angle:`, turned back by `angle`, lies inside the ellipse of
  semi-axes `rx` and `ry`.
- **Tapered line.** Inside when the center is in the disc of diameter
  `width` around the first end, in the disc of diameter `end_width` around
  the second, or between them: in the union of the discs around the points
  of the line, each point's radius going evenly from the first to the
  second. When one disc holds the other the larger disc alone is the shape,
  and a tapered line whose ends are the same point is the larger disc.

So at a scale of 1 `Draw.rect(10, 20, 30, 5, c)` covers exactly columns 10
to 39 of rows 20 to 24. Two rectangles of which the second's `x` is the
32-bit sum of the first's `x` and `width`, as with whole numbers and halves
it always is, neither overlap nor leave a gap. And
`Draw.line(0, 10, 100, 10, 1, c)` is one row of pixels, columns 0 to 99 of
row 9, whose centers lie at 9.5 on the upper of its two long edges.

**The tests, exactly.** Every step is one 32-bit `Float` operation, rounded
on its own, on the numbers as the draw keeps them. `(px, py)` is the
center.

- **Nothing.** A draw covers no pixel when one of its numbers is a NaN (a
  gradient's colors are bytes, not numbers); when a rotated `Draw.rect`,
  `Draw.ellipse` or `Draw.image` has an `angle` that is `NaN`, `Infinity` or
  `-Infinity`; when a rectangle's `width` or `height`, a circle's `radius`,
  an ellipse's `rx` or `ry`, a line's `width`, a text's `size` or an image's
  `scale` is not greater than zero; when a tapered line's `width` or
  `end_width` is below zero, or both are zero; when a triangle's `w`, below,
  is zero; when a text is empty; and when an image is empty. Which pixels the characters of
  a text cover is in [Text](#text), and which pixels an image covers is in
  [Images](#images). The tests that follow are for the others.
- **Rectangle:** `x <= px`, `px < x + width`, `y <= py` and
  `py < y + height`.
- **Rotated rectangle:**
  - **Zero-angle identity:** when `angle` is zero (`+0.0` or `-0.0`) or
    subnormal (its 32-bit exponent bits are zero, `(bits & 0x7f800000) == 0`,
    matching [`docs/trig.md`](trig.md)), `(qx, qy) = (px, py)` with no pivot
    arithmetic, so `angle: 0`, `angle: -0.0` and subnormal angles cover the
    exact same pixels as the upright rectangle at every position and scale.
  - **Non-zero finite `angle`:** compute pivot `cx = x + width * 0.5`,
    `cy = y + height * 0.5`, compute `(s, c) = sincos_f32(angle)` by
    Midnight's exact 32-bit algorithm ([`docs/trig.md`](trig.md)), and
    inverse-rotate `(px, py)` around `(cx, cy)`:

    ```
    dx = px - cx
    dy = py - cy
    rx = (dx * c) + (dy * s)
    ry = (dy * c) - (dx * s)
    qx = cx + rx
    qy = cy + ry
    ```

    Every `+`, `-` and `*` is one 32-bit IEEE 754 operation, rounded to
    nearest on its own, never fused and never reassociated. Then test
    `(qx, qy)` by the upright rectangle rule: `x <= qx`, `qx < x + width`,
    `y <= qy` and `qy < y + height`.
- **Circle:** with `dx = px - x` and `dy = py - y`:
  `dx * dx + dy * dy < radius * radius`.
- **Triangle:** `w = (x2 - x1) * (y3 - y1) - (y2 - y1) * (x3 - x1)`. When
  `w` is negative, corners 2 and 3 change places. Then for each edge from a
  corner `a` to the next corner `b` (1 to 2, 2 to 3, 3 to 1), with `l` the
  end of the edge that has the smaller `x`, or the smaller `y` when the
  `x`s are equal, and `h` the other end:
  `e = (hx - lx) * (py - ly) - (hy - ly) * (px - lx)`, negated when `l` is
  `b`. The center is inside when every `e` is positive, or zero on an edge
  with `by < ay` (a left edge) or with `by == ay` and `bx > ax` (a top
  edge).
- **Line:** with `d` the vector from the first end to the second and `q`
  the vector from the first end to the center:
  `t = q.x * d.x + q.y * d.y`, `s = q.x * d.y - q.y * d.x` and
  `l = d.x * d.x + d.y * d.y`. The center is in the body when `l > 0`,
  `0 <= t`, `t <= l`, and `(4 * s) * s` is less than `(width * width) * l`,
  or equal to it with `s > 0` and `d` pointing up or level to the right
  (`d.y < 0`, or `d.y == 0` and `d.x > 0`), or equal to it with `s < 0` and
  `d` pointing down or level to the left (`d.y > 0`, or `d.y == 0` and
  `d.x < 0`). It is in an end when, with `h = width * 0.5` and `e` the
  vector from that end to the center, `e.x * e.x + e.y * e.y < h * h`.
- **Ellipse:** with `dx = px - x` and `dy = py - y`: when there is no
  `angle:`, or `angle` is zero or subnormal, `ex = dx` and `ey = dy`;
  otherwise, with `(s, c) = sincos_f32(angle)`,
  `ex = (dx * c) + (dy * s)` and `ey = (dy * c) - (dx * s)`. Then with
  `a = ex * ry`, `b = ey * rx` and `k = rx * ry`, the center is inside when
  `(a * a) + (b * b) < k * k`.
- **Tapered line:** with `r1 = width * 0.5`, `r2 = end_width * 0.5`,
  `dx = x2 - x1`, `dy = y2 - y1`, `qx = px - x1`, `qy = py - y1`,
  `ex = px - x2`, `ey = py - y2` and `w = r2 - r1`:

  ```
  A = ((dx * dx) + (dy * dy)) - (w * w)
  B = ((qx * dx) + (qy * dy)) + (r1 * w)
  C = ((qx * qx) + (qy * qy)) - (r1 * r1)
  ```

  The center is inside when `(qx * qx) + (qy * qy) < r1 * r1` (the first
  disc), or `(ex * ex) + (ey * ey) < r2 * r2` (the second), or `A > 0`,
  `B > 0`, `B < A` and `A * C < B * B` (between them). `B / A` is where
  along the line the disc nearest to the center lies; when `A` is not above
  zero, one disc holds the other and the two disc tests alone decide.

#### Smoothed ellipses and tapered lines

Under `Filter::Pixel` and `Filter::Smooth` a tapered line's coverage is
`clamp(min(0.5, -g) + min(0.5, g + 2 * r), 0, 1)`, with `g` the signed
distance in pixels from the pixel center to the edge of the hull of its two
discs and `r` the half width in pixels at the pixel's place along it: the
box filter across a band, as for the line, so a twig thinner than a pixel
fades in proportion to its width and a pixel deep inside is covered
exactly 1. An ellipse's is `clamp(0.5 - g, 0, 1) * min(1, 2 * min(ax, ay))`,
with `ax`, `ay` its semi-axes in pixels and `g` its implicit function over
its gradient (`(U * U + V * V - 1) / (2 * sqrt((U / ax)^2 + (V / ay)^2))`
with `U`, `V` the pixel's offsets over the semi-axes), never less than the
signed distance to the ellipse's own box: coverage is zero more than half a
pixel outside the box, and an ellipse thinner than a pixel fades as a
circle does. Shapes laid over compute these in plain 32-bit arithmetic,
light draws under the strict rules (see [Light](#light)).

A tapered line is one shape, so a branch drawn with it has no seam. Drawn
with overlapping round ends, an opaque chain of tapered lines has no seam
through its interior either: inside a joint one of the two shapes covers
each pixel fully.

### Color

- A draw whose color has an `a` of 255 gives each pixel it covers its
  `r`, `g` and `b`.
- With an `a` from 1 to 254 the color is laid over what the pixel holds.
  For each of red, green and blue, with `c` the byte of the color and `d`
  the byte the pixel holds, the pixel becomes

  ```
  (a * c + (255 - a) * d) / 255, rounded to the nearest whole number
  ```

  The arithmetic is on the bytes as they are: `Color(255, 255, 255, 128)`
  over black is 128.
- An `a` of 0 changes nothing.
- For an image, a pixel it covers gets the color `m` made from the texel
  `t` and the draw's color `k`, each of the four bytes on its own:

  ```
  m = (t * k + 127) / 255, the whole number part
  ```

  Then `m` is laid on the pixel by the rules above: with an `a` of 255 it
  replaces the pixel's `r`, `g` and `b`; with an `a` of 0 nothing changes;
  in between it is laid over what the pixel holds. With `k` white and
  opaque (`Color(255, 255, 255)`), `m` is `t` exactly, and a clear texel
  changes nothing whatever `k` is. Alpha is not multiplied into a texel's
  colors beforehand.
- A frame stays opaque: `capture` writes an alpha of 255 for every pixel.
  The `a` of `Window.background` changes nothing.

#### Gradients

A shape whose color is a [`Gradient`](#the-window) is painted, at each
pixel it covers, with a color computed from a number `t`, from 0 (the first
color) to 1 (the second). `t` comes from the pixel center's point
`(px, py)` in the draw's own coordinates, computed exactly as the
`Filter::Crisp` test computes it, under every filter: the gradient turns
with the shape's `angle:` and moves with the system's camera.

A rectangle, a rotated rectangle, a circle, an ellipse and a triangle each
define a box by its half sizes `hx`, `hy` and the pixel's offsets
`(lx, ly)` from its center along its own axes:

| Shape | `hx`, `hy` | `lx`, `ly` |
| --- | --- | --- |
| `Draw.rect`, `angle:` absent, zero or subnormal | `width * 0.5`, `height * 0.5` | `px - (x + hx)`, `py - (y + hy)` |
| `Draw.rect` with a non-zero finite `angle:` | `width * 0.5`, `height * 0.5` | `rx`, `ry` of the rotated rectangle's test |
| `Draw.circle` | `radius`, `radius` | `px - x`, `py - y` |
| `Draw.ellipse`, `angle:` absent, zero or subnormal | `rx`, `ry` | `px - x`, `py - y` |
| `Draw.ellipse` with a non-zero finite `angle:` | `rx`, `ry` | `ex`, `ey` of the ellipse's test |
| `Draw.triangle` | `(xmax - xmin) * 0.5`, `(ymax - ymin) * 0.5` | `px - (xmin + hx)`, `py - (ymin + hy)` |

where `xmin`, `xmax`, `ymin`, `ymax` are the least and greatest of the
triangle's three `x`s and `y`s. Then, with `ix = 1 / hx` and `iy = 1 / hy`
computed once for the draw:

```
U = lx * ix
V = ly * iy
down:   t = (V + 1) * 0.5
right:  t = (U + 1) * 0.5
out:    t = sqrt((U * U) + (V * V))
```

So `down` and `right` run edge to edge of the box, and `out` runs from the
center to the ellipse that touches the middle of each side: the rim of an
ellipse or a circle, the inscribed ellipse of a rectangle, whose corners
take the second color.

A line, with or without `end_width:`, has the box of the line drawn
pointing right from its first end: `right` runs along it from the first
end to the second, `down` across it from its left side to its right, and
`out` from its center line to both sides, which shades a branch round:

```
dx = x2 - x1          qx = px - x1
dy = y2 - y1          qy = py - y1
l  = (dx * dx) + (dy * dy)
h1 = width * 0.5
h2 = end_width * 0.5          (h1 for a line without end_width:)
il = 1 / l                    once for the draw
iL = 1 / sqrt(l)              once for the draw
a  = lim(((qx * dx) + (qy * dy)) * il)
r  = h1 + (a * (h2 - h1))
right:  t = a
down:   e = ((qy * dx) - (qx * dy)) * iL
        t = ((e / r) + 1) * 0.5
out:    fx = qx - (a * dx)
        fy = qy - (a * dy)
        t = sqrt((fx * fx) + (fy * fy)) / r
```

`a` is the position along the line, limited to 0..1, so a round end takes
the color of its end; `r` is the half width there and `e` the signed
distance from the line through the two ends. A line whose `l` counts as
zero takes the circle's rule around `(x1, y1)` with the radius
`max(h1, h2)`.

Every step is one 32-bit operation under the rules of
[Strict GPU systems](#strict-gpu-systems): an operand or result below
2 ** -126 in magnitude counts as zero; `+`, `-` and `*` are rounded on
their own, never fused or rearranged; `/` and `sqrt` are correctly rounded.
`lim(v)` is `v` limited to 0..1, and 0 for a NaN. A box whose half size
counts as zero gives a `t` that is NaN or infinite, and paints the first or
the second color.

From `t` and the two colors `(r0, g0, b0, a0)` and `(r1, g1, b1, a1)`, the
paint is four bytes, exactly:

1. **Quantize.** `tq = floor(lim(t) * 65536)`, from 0 to 65536.
2. **Interpolate premultiplied**, in unsigned 32-bit integers, which no
   step overflows: `A = a0 * (65536 - tq) + a1 * tq` and
   `Pr = (r0 * a0) * (65536 - tq) + (r1 * a1) * tq`, and `Pg`, `Pb`
   likewise.
3. **Unpremultiply to 16 fraction bits.** When `A` is 0 every byte is 0.
   Otherwise, for each `P`: `q0 = P / A`, `s0 = P % A`,
   `q1 = (s0 * 256) / A`, `s1 = (s0 * 256) % A`, `q2 = (s1 * 256) / A` and
   `V = q0 * 65536 + q1 * 256 + q2`, which is `floor(P * 65536 / A)`.
4. **Store to 8 bits** with the pixel's threshold `T` (below):
   `red = (V + T) >> 16` for each of red, green and blue, and
   `alpha = (A + T) >> 16`.

The draw then lays that color down by the rules above, exactly as a draw
of that solid color would; under `Filter::Pixel` and `Filter::Smooth` its
alpha is multiplied by the coverage. So an opaque gradient's bytes are
exact, equal stops paint exactly their color, a stop whose `a` is 0 adds no
color (`Gradient.out(c, c.with_alpha(0))` and
`Gradient.out(c, Color(0, 0, 0, 0))` paint the same), and at `tq` 0 and
65536 the bytes are the stop's own.

#### Storing a color to 8 bits

A pixel at column `i` and row `j` of the frame (physical pixels from 0 at
its top left, letterbox bars included) has the threshold

```
x = i & 7
y = j & 7
u = x ^ y
M = ((u & 1) << 5) | ((y & 1) << 4) | ((u & 2) << 2) | ((y & 2) << 1) | ((u & 4) >> 1) | ((y & 4) >> 2)
T = M * 1024 + 512
```

`M` is the 8×8 Bayer matrix, each of 0 to 63 once in every 8×8 block (its
first row is 0 32 8 40 2 34 10 42), and `T` runs from 512 to 65,024, on
average rounding to nearest. Storing to 8 bits happens in exactly two
places, both with `T`: the paint of a gradient (step 4 above, all four
bytes) and the light step's encode (red, green and blue). Nothing else is
dithered: a solid color, an image, text, a smoothed edge's coverage and
the device's blending are not. Because `T` depends only on `(i, j)`, a
dithered byte is as exact as any other.

### Light

```ruby
render system sun_glow, layer: 1, blend: Blend::Add
  Draw.circle(380, 60, 90, Gradient.out(Color(255, 236, 190, 150), Color(255, 236, 190, 0)))
end
```

The draws of a light system (a render system with `, blend: Blend::Add`)
add light instead of being laid over. For each layer that has at least one
light draw in the frame:

1. The layer's light draws add into a **light target** of 16-bit floats
   the size of the frame, cleared to zero for the layer. A light draw
   covering a pixel with paint bytes `(r, g, b, a)` (its color, or its
   gradient's bytes at the pixel) and coverage `cov` (1 under
   `Filter::Crisp`) adds, on each of red, green and blue,
   `D[r] * ((a * cov) * (1 / 255))`, each product one 32-bit operation,
   where `D` is the decode table of [`docs/srgb.md`](srgb.md), the linear
   light of each sRGB byte, and `1 / 255` the 32-bit float nearest to it.
   Under `Filter::Pixel` and `Filter::Smooth` a light draw's coverage is
   the shape's smoothed coverage with every step under the strict rules
   (`length(v)` as `sqrt((v.x * v.x) + (v.y * v.y))`, `/` and `sqrt`
   correctly rounded, `min`, `max`, `abs` and `clamp` on the bits), so the
   value it adds is the same 32-bit number on every device that keeps the
   strict rules. The device rounds it to a half float and adds it with its
   own rounding. Light is never clamped while it adds up.
2. Every other draw of the layer is laid on the frame as usual, in
   painter's order, whatever its place among the light draws.
3. At the end of the layer, before any draw of a higher layer, each frame
   pixel `d` (a byte, red, green and blue on their own) with light `L`
   becomes `enc(d, L)` by the rule of [`docs/srgb.md`](srgb.md):

   ```
   v  = D[d] + L                       one 32-bit addition
   lo = the largest k in 0..255 with D[k] <= v
   if lo == 255: the byte is 255
   else:         the byte is lo + 1 when (v - D[lo]) >= (D[lo + 1] - D[lo]) * ((127 - 2 * M) / 128),
                 and lo otherwise
   ```

   with `M` the pixel's Bayer index of
   [Storing a color to 8 bits](#storing-a-color-to-8-bits), each step one
   32-bit operation, never fused. A sum of 1 or more gives 255; a channel
   whose `L` is zero keeps its byte, and a pixel whose light is zero in all
   three is not written.
4. Pixels outside the viewport (letterbox bars) receive no light.

So light commutes: the light draws of a layer add up to the same sum in
any order, apart from half-float rounding. Light lands at the end of its
layer: a light drawn in layer 1 lies on everything of layer 1, even what a
later system of layer 1 drew, and under everything of layer 2, so a light
that must lie under something gets a `layer:` of its own. Light is linear:
two lights that each add a quarter of full white add half, and a faint
light spread over many draws adds up instead of rounding away. Where a
layer's light is zero, no byte changes.

### Draws in a GPU system

```ruby
gpu render system show
  every Body do |body|
    rx = Math.lerp(body.prev_x, body.x, Time.alpha)
    ry = Math.lerp(body.prev_y, body.y, Time.alpha)
    Draw.circle(rx, ry, 1.5, Color(255, 255, 255))
  end
end
```

A draw may stand directly in a `gpu render system` (or `strict gpu render
system`) block: in the block itself, in an arm of an `if`, `unless` or `case`
inside it, or before a modifier `if` or `unless`. It is a compile error in a
loop inside the block, in the nested `every`, and in a function a GPU system
calls, with the hint to draw from the block itself. A run thus makes each of
the block's draws once at most.

```
error: a draw can't stand in a loop inside a GPU block
  --> swarm.12am:19:7
   |
19 |       Draw.line(spot.x, i, 0, 0, 1, Color(1, 1, 1))
   |       ^^^^^^^^^ draw from the block itself: each run makes a draw once at most
```

- The arguments are computed by the rules of the block: 32-bit, and under
  the strict rules in a strict GPU system. `Color`, `Gradient` and `Image`
  are plain, and may be built or read from a component, a constant or a
  resource field; a block may index a sheet or take its `first` or `last`,
  mirror or quarter-turn an image, compare two, assign an `Image` to a field
  of its own components, use the color helpers, and draw `Draw.ellipse`,
  tapered lines, gradients, and `Draw.rect`, `Draw.ellipse` and
  `Draw.image` with `angle:`, in both plain and strict GPU systems; neither
  a gradient nor a color helper makes the block wait. A block may be a
  light system. Indexing a sheet is an operation that
  can fail unless the compiler can bound the index within `-frames` to
  `frames - 1` (see [Images](#images) and
  [Runtime errors in a GPU system](#runtime-errors-in-a-gpu-system)).
- The draws of a GPU block take the place in the frame that the draws of
  an ordinary `every` would: entity after entity in visiting order, the
  draws of one entity in the order its run made them. A draw that a run
  does not reach, in an arm not taken or after a `next`, is not made.
- On a device the shapes and images are recorded in GPU memory and the
  frame is made from there: a draw moves nothing between CPU and GPU
  memory, and `midnight plan` has no line for it. Where the block runs on
  the CPU it adds the same draws to the list.
- A draw is not one of the things a block assigns. A block that only draws
  writes no component.
- A GPU system draws shapes and images: `Draw.text` is a compile error
  there (see [Text](#text)).

### Text

```ruby
resource Score
  points: Int = 0
  missed: Int = 0
end

render system show
  points = Score.points.to_s.rjust(5, "0")
  Draw.text(8, 8, "SCORE #{points}", 24, Color(255, 255, 255))
  if Score.missed >= 3
    message = "GAME OVER"
    Draw.text((Window.width - message.length * 12) / 2, 88, message, 24, Color(255, 80, 80))
  end
end
```

`Draw.text(x, y, text, size, color)` draws `text` with the one font built
into Midnight, monogram, whose characters all take a cell of the same
size.

| Argument | Type | Meaning |
| -------- | ---- | ------- |
| `x`, `y` | `Float` | The top left corner of the first character's cell, in points. |
| `text`   | `String` | What is drawn. |
| `size`   | `Float` | The height of a line, in points. |
| `color`  | `Color` | The color of the characters. Nothing is drawn behind them. |

- It follows every rule of the four shapes: a statement with no value,
  every argument given by position, an `Int` converting to `Float`,
  allowed wherever a statement can stand but in a GPU system, its numbers
  kept as 32-bit `Float`s, and a draw while no window is open dropped
  after its arguments are evaluated. Its arguments are evaluated in the
  order written.
- `size` is the height of a line, from the top of one line to the top of
  the next; the space between lines is part of it. It is not a "font
  size" in the sense of other toolkits.
- A `size` that is not greater than zero draws nothing, and so does a
  draw with a NaN among its numbers. Neither is an error. An empty string
  draws nothing.

**Lines and cells.** The text is read as characters (Unicode code
points), left to right. `"\n"` ends a line: the next character's cell is
at `x` again, one line lower. Every other character takes one cell, the
next to the right. A pixel of the font is `u = size / 12` points square,
a cell is 6 of them wide and 12 high, and a line is 12 high:

- a line of `n` characters, `"\n"` not counted, lies within the
  rectangle from `x`, `y` to `x + (6 * n) * u`, `y + 12 * u`;
- the line `i`, counting from 0, begins at `y + (12 * i) * u`.

When `size` is a whole multiple of 3, `u` is exact, and these are
`n * size / 2` points wide, `size` high, and `y + i * size`: what a
program computes from `length`. Use a `size` of 24 or a multiple of it,
which also keeps the font's pixels even (below):

```ruby
title = "MIDNIGHT"
Draw.text((Window.width - title.length * 24) / 2, 40, title, 48, Color(255, 255, 255))
```

**What a cell shows.**

- A character of the font shows its glyph. The font has the 95 printable
  characters of ASCII (`" "` to `"~"`) and the characters U+00A0 to
  U+00FF but U+00AD: letters with accents, `£`, `°`, `±`, `×` and the
  rest.
- A space and U+00A0 show nothing.
- Every other character shows the **replacement glyph**, a hollow box:
  U+00AD, control characters such as `"\t"`, `"\r"` and `"\e"`, and every
  character beyond U+00FF. So `"\r\n"` ends a line with the replacement
  glyph in the cell before the break. A character the font lacks is never
  an error and never moves the characters after it.

**Even pixels.** On a window whose scale is `s`, a pixel of the font
covers `size / 12 * s` pixels of the frame, and the font's pixels are all
the same size only when that is a whole number. Text at a `size` that is
a multiple of 24 looks even at scales of 1, 1.5 and 2, and a multiple of
48 at 1.25 as well; a multiple of 12, at scales of 1 and 2. Other sizes
are drawn by the same rule and are as exact, but some of the font's rows
and columns are a pixel wider than others.

**The font.** The font is monogram by Vinícius Menézio
(<https://datagoblin.itch.io/monogram>), released under CC0 1.0: it can
be used, changed and shipped by anyone, in any program, with no notice.
The file `runtime/font.txt` in Midnight's repository is the definition of
every glyph: for each character of the font, and for the replacement
glyph, 12 rows of 6 pixels, `#` for a set pixel and `.` for a clear one.
Capital letters stand in rows 3 to 9 counted from 0 at the top, accents
over capitals reach row 0, and descenders reach row 11. Glyphs are 5
pixels wide with column 5 clear, but for `ð`, whose stroke reaches column
5. The replacement glyph is the outline of the capital letters' box, rows
3 to 9 and columns 0 to 4.

**Which pixels text covers.** This extends
[Which pixels a shape covers](#which-pixels-a-shape-covers), with its
pixel centers and its 32-bit steps. `u = size / 12` is one 32-bit
division. For the line `i` of the text, counting from 0, and the cell `k`
of that line, the font's pixel in column `j` (0 to 5) and row `r` (0 to
11) of the cell's glyph covers the rectangle

```
from x + c * u        to x + (c + 1) * u,     c = 6 * k + j
from y + R * u        to y + (R + 1) * u,     R = 12 * i + r
```

each bound computed as the product of the whole number (`c`, `c + 1`,
`R` or `R + 1`, converted to the nearest 32-bit `Float`) and `u`,
rounded, then the sum, rounded. A pixel of the frame is covered when its
center is in a rectangle of a set pixel of a glyph, by the rectangle
test: `left <= px < right` and `top <= py < bottom`.

- Every bound is computed from the start of the text, not from the cell:
  two pixels of the font side by side, in one glyph or in two, share the
  bound between them, so text has no gap and no overlap between its
  characters or its lines, whatever the numbers.
- The whole numbers are exact as 32-bit `Float`s below 16,777,216: up to
  2,796,202 characters a line and 1,398,101 lines.
- At a scale of 1, `Draw.text(10, 20, "A", 12, c)` puts each pixel of the
  font on one pixel of the frame: the cell covers columns 10 to 15 and
  rows 20 to 31, and the letter's pixels lie in columns 10 to 14 and rows
  23 to 29.

**In a GPU system.** `Draw.text` in a GPU block, anywhere in it, or in a
function a GPU system calls, is a compile error at the statement: a GPU
system has no strings.

```
error: `Draw.text` can't stand in a GPU system
  --> stars.12am:14:5
   |
14 |     Draw.text(star.x, star.y, "*", 12, Color(255, 255, 0))
   |     ^^^^^^^^^ draw text in a `render system`: a GPU system has no strings
```

It is the one error the statement gets there: its text is not checked
further, and neither is where in the block it stands. Its other arguments
are checked as GPU code.

**Mistakes the compiler explains.** A string given first or second (as
in `Draw.text("SCORE", 8, 8, 24, c)`), four arguments with the size left
out, and a number given as the text are each an error that says what to
write:

```
error: `Draw.text` takes a `String` to draw
  --> score.12am:9:19
   |
 9 |   Draw.text(8, 8, Score.points, 24, Color(255, 255, 255))
   |                   ^^^^^^^^^^^^ write `"#{Score.points}"` to draw a value
```

So are `Draw.print`, `Draw.puts`, `Draw.string`, `Draw.label`,
`Draw.write` and `Draw.fill_text`, functions named `text`, `draw_text`,
`print_text` and `fill_text`, and a `Text` or a `Label` constructed or
spawned, where the program declares none by that name.

### Images

```ruby
WHITE = Color(255, 255, 255)
MOTH = Sheet("art/moth.png", 16, 16)

component Moth
  x: Float32
  y: Float32
  dx: Float32
end

render system show
  every Moth do |moth|
    wings = MOTH[(Time.tick / 6) % MOTH.frames]
    wings = wings.flip_x if moth.dx < 0
    Draw.image(moth.x, moth.y, wings, 2, WHITE)
  end
end
```

A program declares its pictures as top-level constants and draws them with
`Draw.image`. The compiler reads every file when the program is built, so a
compiled program never fails for a missing file or a wrong size.

**Declaring an image.** Three forms make an image or a sheet. Each is the
whole value of a top-level constant and stands nowhere else:

| Form | Declares |
| ---- | -------- |
| `Image(path)` | The picture in the PNG file at `path`. |
| `Sheet(path, cell_width, cell_height)` | The PNG file at `path` cut into cells `cell_width` texels wide and `cell_height` high. |
| `Image(width, height, colors, rows)` | The picture written in `rows` (below). |

- `path` is a string literal, of either kind, with no interpolation, under
  the rules of [Programs and files](#programs-and-files).
- `cell_width`, `cell_height`, `width` and `height` are each a whole number
  the compiler knows (a literal, an `Int` constant made from literals and
  other such constants with `+`, `-`, `*`, `/`, `%` and `**`, or arithmetic
  on those), greater than zero.
- Arguments go by position. An argument given by name is a compile error.
- The constant's name is the image's name: what `draws`, `to_s` and
  `midnight assets` print. A **texel** is one pixel of a picture as its
  file or its rows hold it.
- The file is read when the program is compiled, by every command that
  compiles (`check`, `build`, `run`, `plan`, `loops`, `emit-c`, `emit-wgsl`,
  `assets` and `session start`). The file's own bytes say what it is, not
  its name's extension.
- The same file may be declared by more than one constant, as an image and
  as a sheet or with different cells; each declaration is its own image or
  sheet.
- The three forms are not expressions: written anywhere else (in a system,
  a function, an argument, a field's default, a list, inside a larger
  expression, or assigned to a lowercase name) each is a compile error.
  `Image()` alone, the empty image, is an expression and may stand anywhere.
- `Image` and `Sheet` are built-in names and can't be declared by a program;
  an enum's variant may be spelled the same. Naming them does not give a
  program a window, as with `Color`; a `Draw.image` statement does.

**Sheets.** A sheet's width must be a whole multiple of `cell_width` and
its height of `cell_height`; anything else is a compile error. The cells
are the sheet's **frames**, numbered from 0 at the top left, left to right,
then the next row down. A sheet is used by its name, and only so:

| Written | Type | Meaning |
| ------- | ---- | ------- |
| `WALK[i]` | `Image` | Frame `i`, an `Int`. A negative index counts from the end, as a list's does. |
| `WALK.first`, `WALK.last` | `Image` | The first frame and the last, as a list's. |
| `WALK.frames` | `Int` | How many frames it has. |
| `WALK.columns` | `Int` | How many frames are in a row. |
| `WALK.rows` | `Int` | How many rows it has. |

- `frames`, `columns` and `rows` are numbers the compiler knows: they may
  stand wherever such a number is expected, in a constant's value, and in a
  GPU system.
- An index is in range from `-frames` to `frames - 1`. An index the compiler
  knows is checked at compile time; any other is checked when evaluated and
  out of range is a runtime error (in a constant's value, when the program
  starts at the constant's line).
- A sheet is not a value, and `Sheet` is not a type: a sheet's name alone,
  as an argument, assigned to a variable or constant, or as the type of a
  field, parameter or list is a compile error. Hold a frame (`Image`) or the
  frame's number (`Int`) instead.

**Constants of images.** A constant's value may be an image constant,
`SHEET[i]` with any constant-expression index, `SHEET.first`, `SHEET.last`,
a mirror or quarter turn of any of these, a sheet's `frames`, `columns` or
`rows`, and `width` or `height` of any of them:

```ruby
JUMP = WALK[8]
RUN = [WALK[4], WALK[5], WALK[6], WALK[7]]
```

Such a constant is a value, not a declaration: it prints as the image it
holds, and `midnight assets` does not list it. Indexing a list constant
(`RUN[0]`) is not a constant expression.

**A picture written in the source.** Small pictures can be written directly
in a `.12am` file:

```ruby
GREENS = [Color(20, 90, 40), Color(40, 170, 60), Color(250, 250, 250)]

SLIME = Image(8, 6, GREENS, [
  "..0000..",
  ".011110.",
  "01211210",
  "01111110",
  "01111110",
  ".000000."
])
```

- `rows` is a list literal of `height` string literals, of either kind, with
  no escape and no interpolation, each of exactly `width` characters, top
  row first.
- `.` is a clear texel (`Color(0, 0, 0, 0)`). Digits `0` to `9` select
  colors 0 to 9 in `colors`, and lowercase `a` to `f` select 10 to 15.
- `colors` is a list literal, or the name of a constant defined above (in
  any file loaded before) written as such a list literal, with 1 to 16
  elements. Each element is `Color(r, g, b)` or `Color(r, g, b, a)` with
  whole-number literals from 0 to 255 given by position, `Color.hex("…")`,
  or the name of a constant defined above written as one of those two
  forms. Nothing else is accepted here: no arithmetic, no name of a name,
  no named arguments.
- Rows and columns are counted from 0 in diagnostics. Nothing in the form is
  computed at runtime.

Write a picture in the source when it is small, up to 16 by 16 texels and
24 at most; beyond that, counting rows and characters goes wrong, for people
and for agents. Draw larger things with shapes or use a PNG file, and
inspect a written picture with `midnight assets --write` before trusting it.

**The type `Image`.** `Image` is a built-in plain value type. A value of it
is a declared image, a frame of a sheet, either of them mirrored or turned by
quarter turns, or the empty image. It may be a field of a struct, component,
resource or event, a variable, a parameter, a return value or a list element,
and it may be read, compared, mirrored, quarter-turned and drawn in a GPU
system and in split loops on several cores.

`Image()` is the **empty image**: 0 by 0, no texels, draws nothing, and the
default to write for a field with no picture (`picture: Image = Image()`).

| Member | Type | Meaning |
| ------ | ---- | ------- |
| `image.width` | `Int` | Its width in texels: the cell's width for a frame, 0 for `Image()`. Swapped by `.turn_cw` and `.turn_ccw`. |
| `image.height` | `Int` | Its height in texels. Swapped by `.turn_cw` and `.turn_ccw`. |
| `image.flip_x` | `Image` | The same picture mirrored left to right. |
| `image.flip_y` | `Image` | The same picture mirrored top to bottom. |
| `image.turn_cw` | `Image` | The picture turned 90 degrees clockwise. |
| `image.turn_ccw` | `Image` | The picture turned 90 degrees counter-clockwise (270 degrees clockwise). |
| `image.turn_180` | `Image` | The picture turned 180 degrees (equal to `image.flip_x.flip_y`). |

- Each mirror and quarter turn acts on the image's current oriented picture.
  `.turn_cw` and `.turn_ccw` swap `.width` and `.height` (a 16 by 8 image
  turned 90 degrees is 8 wide and 16 high); `.flip_x`, `.flip_y` and
  `.turn_180` leave `.width` and `.height` unchanged. On `Image()`, every
  mirror and quarter turn returns `Image()`.
- Mirrors and 90-degree turns do not commute:
  `img.flip_x.turn_cw == img.turn_cw.flip_y`, while
  `img.flip_x.turn_cw != img.turn_cw.flip_x`. Every chain of mirrors and
  quarter turns reduces to one of the eight grid orientations (the dihedral
  group D4): `.turn_cw.turn_ccw` and `.turn_ccw.turn_cw` return the original
  image, `.turn_cw.turn_cw == .turn_180 == .flip_x.flip_y`,
  `.turn_cw.turn_cw.turn_cw == .turn_ccw`, and four 90-degree turns return
  the original image.
- `==` and `!=` are true when two images are the same declared image or the
  same frame of the same sheet in the same orientation, or both empty
  (`WALK[-1] == WALK.last`, `HERO.turn_180 == HERO.flip_x.flip_y`,
  `HERO.flip_x.turn_cw == HERO.turn_cw.flip_y`). Two declarations of one
  file are different images. An `Image` can't be the value of a `case`.
- `to_s` prints an image in canonical **flips-first, then optional quarter
  turn** form as source that makes it: the declared name, `[n]` for a frame
  from 0, then `.flip_x` and `.flip_y` (or `.flip_x` followed by `.turn_cw`
  or `.turn_ccw`, or `.turn_cw` or `.turn_ccw` alone), or `Image()` for the
  empty image. The eight orientations of `HERO` print as `HERO`,
  `HERO.flip_x`, `HERO.flip_y`, `HERO.flip_x.flip_y` (including
  `HERO.turn_180`), `HERO.turn_cw`, `HERO.turn_ccw`, `HERO.flip_x.turn_cw`
  and `HERO.flip_x.turn_ccw`.
- `SHEET[i].width` and `SHEET[i].height`, and those of any mirror or quarter
  turn of one, are numbers the compiler knows whatever `i` is; `i` is still
  evaluated and checked.
- In a GPU system, and in a function while one calls it, `width` and
  `height` may be read only of an image the compiler knows: a constant of
  type `Image`, `SHEET[i]`, `SHEET.first`, `SHEET.last`, `Image()`, and
  mirrors and quarter turns of these. Reading them on any other expression
  is a compile error.

**The statement.**

```ruby
Draw.image(x, y, image, scale, color)
Draw.image(x, y, image, scale, color, angle: a)
```

| Argument | Type | Meaning |
| -------- | ---- | ------- |
| `x`, `y` | `Float` | The top left corner of the upright box, in points. |
| `image`  | `Image` | What is drawn. |
| `scale`  | `Float` | The width and height of a texel, in points. |
| `color`  | `Color` | Multiplies every texel. `Color(255, 255, 255)` draws the image as it is. |
| `angle`  | `Float` | Optional named argument: clockwise rotation in radians around the box's center. |

- It follows the rules of the other draws: a statement with no value, five
  positional arguments followed by optional named `angle:`, `Int` converting
  to `Float`, numbers (including `angle`) kept as 32-bit `Float`s, allowed
  wherever a statement can stand (including GPU systems and split loops),
  and dropped after evaluating its arguments while no window is open.
  Arguments evaluate left to right — the five positional arguments first,
  then `angle` — so an out-of-range sheet index inside `image` stops the
  program before `angle` is evaluated.
- The upright box from `(x, y)` is `image.width * scale` points wide and
  `image.height * scale` high. A mirror does not move it; `.turn_cw` and
  `.turn_ccw` swap `image.width` and `image.height`, and `angle:` rotates
  that box around its center `(x + image.width * scale * 0.5, y + image.height * scale * 0.5)`.
- A `scale` not greater than zero, `Image()`, a NaN among the numbers, or a
  non-finite `angle` (`NaN`, `Infinity` or `-Infinity`) draws nothing and is
  not a runtime error. `angle: 0` draws identically to the upright statement.
  A `scale` written as a number literal below zero is a compile error that
  says to mirror with `flip_x` or `flip_y`; a literal `0` is not an error.
- `color` multiplies each of a texel's four bytes (see [Color](#color)): its
  `r`, `g` and `b` tint the picture and its `a` fades it.

**Even texels and rotated pixel art.** On a window whose scale is `s`, a
texel covers `scale * s` pixels of the frame, and texels are all the same
size only when that is a whole number. A `scale` of 2 looks even at window
scales of 1, 1.5 and 2 (and matches the size of a pixel of the font in text
of size 24); a `scale` of 4 at 1.25 as well; a `scale` of 1 at 1 and 2.
Other scales follow the same rule and are as exact, but some rows and columns
of texels are a pixel wider than others.

Hard-edged rotated pixel art reads cleanly at larger scales (such as 4 or
more pixels per texel), while at 1 pixel per texel single-texel lines break
up and shimmer. Use `.turn_cw`, `.turn_ccw` and `.turn_180` for crisp
90-degree pixel-art rotations.

**Animation** is arithmetic. `start + (Time.tick / ticks) % count` shows
`count` frames from `start`, each for `ticks` ticks; an entity that starts
its own sequence stores its starting tick in a component. A list constant
of frames (`RUN[i]`) works for an out-of-order sequence and keeps its `every`
on one core as any list does.

**Which pixels an image covers.** This extends
[Which pixels a shape covers](#which-pixels-a-shape-covers), with its pixel
centers `(px, py)` and its 32-bit steps. Let the source picture be `W` texels
wide and `H` high, and let the image's orientation have bits `(fx, fy, sw)`,
where `sw` is set when turned 90 degrees (`.turn_cw`, `.turn_ccw`,
`.flip_x.turn_cw` or `.flip_x.turn_ccw`). Its oriented grid is `G = sw ? H : W`
(`image.width`) columns wide and `R = sw ? W : H` (`image.height`) rows high.
Drawn at `x`, `y` with scale `u`:

- **Zero-angle identity.** When `angle:` is omitted, or when `angle` is zero
  (`+0.0` or `-0.0`) or subnormal (`(bits & 0x7f800000) == 0`, matching
  [`docs/trig.md`](trig.md)), `(qx, qy) = (px, py)` directly, with no pivot
  arithmetic. A draw with `angle: 0`, `angle: -0.0` or a subnormal `angle`
  therefore covers the exact same pixels as the upright draw at every
  position and window scale.
- **Non-zero finite `angle`.** Compute `bw = f32(G) * u`, `bh = f32(R) * u`,
  pivot `cx = x + bw * 0.5`, `cy = y + bh * 0.5`, and
  `(s, c) = sincos_f32(angle)` by Midnight's exact 32-bit algorithm
  ([`docs/trig.md`](trig.md)), then inverse-rotate `(px, py)` around
  `(cx, cy)`:

  ```
  dx = px - cx
  dy = py - cy
  rx = (dx * c) + (dy * s)
  ry = (dy * c) - (dx * s)
  qx = cx + rx
  qy = cy + ry
  ```

  where every `+`, `-` and `*` is one 32-bit IEEE 754 operation, rounded to
  nearest on its own, never fused and never reassociated.
- **Texel test.** Display column `c` (0 to `G - 1`) and row `r` (0 to `R - 1`)
  cover the rectangle

  ```
  from x + c * u        to x + (c + 1) * u
  from y + r * u        to y + (r + 1) * u
  ```

  each bound computed as the product of the whole number (`c`, `c + 1`, `r`
  or `r + 1`, converted to the nearest 32-bit `Float`) and `u`, rounded, then
  the sum, rounded. A pixel of the frame is covered when `(qx, qy)` is in a
  texel's rectangle (`left <= qx < right` and `top <= qy < bottom`), and that
  texel gives it its color.

- Every bound is computed from `x` and `y`: neighboring texels share their
  bound, so there is no gap and no overlap between texels — upright or
  rotated — and at most one texel covers any pixel, keeping a rotated image
  one draw for translucent blending. Bounds never decrease as `c` and `r`
  grow; where two bounds are equal, the texel between them covers nothing.
- `u` is `scale` itself; nothing is divided. The whole numbers are exact as
  32-bit `Float`s up to the 8192-texel limit.
- When `scale` is a binary-exact number (such as 1, 2 or 0.5),
  `Draw.image(x, y, img, scale, WHITE, angle: a)` of an opaque image covers
  the exact same pixels as
  `Draw.rect(x, y, img.width * scale, img.height * scale, c, angle: a)`.
- At a window scale of 1, `Draw.image(10, 20, HERO, 1, WHITE)` of a 16 by 16
  image puts each texel on one pixel: columns 10 to 25, rows 20 to 35. At
  `scale` 2, each texel is a square of four pixels.
- **Which texel.** For display column `c` and row `r`, the 3-bit orientation
  `(fx, fy, sw)` maps to source column `tc` and row `tr`:

  ```
  gc = fx ? (G - 1 - c) : c
  gr = fy ? (R - 1 - r) : r
  tc = sw ? gr : gc
  tr = sw ? gc : gr
  ```

  For frame `f` of a sheet with `n` frames in a row, the source picture is
  the cell whose top left texel is in column `(f % n) * cell_width` and row
  `(f / n) * cell_height` of the file.
- **Nothing.** An image covers no pixel when one of its numbers is a NaN,
  when `scale` is not greater than zero, when the image is empty, or when a
  rotated image's `angle` is `NaN`, `Infinity` or `-Infinity`.

**Reading a PNG file.** Every PNG color type and bit depth the PNG
specification pairs is read, interlaced or not. The file's bytes are taken
as sRGB colors with nothing converted; 16-bit samples are rounded to the
nearest byte; an animated PNG is its still picture; and each side is at most
8192 texels. Other image formats (JPEG, GIF, BMP, WebP, QOI) and damaged
files are compile errors. [`docs/png.md`](png.md) is the exact definition of
how a PNG file is read.

**Limits.** A declared image has from 1 to 8192 texels on a side. A
program's images and sheets hold at most 33,554,432 texels in all (128 MiB
at four bytes a texel, counting every declaration drawn or not, each with
its whole file, and a file declared twice counted twice). A program has at
most 65,535 declarations of images and sheets. Every program within these
limits builds and draws on every device.

**Mistakes the compiler explains.** Putting an image, sheet or string first
or second in `Draw.image`, leaving off `color` (four arguments), giving two
scales or a positional sixth angle (six arguments), writing named options
such as `rotation:`, `degrees:`, `pivot:`, `origin:`, `center:`, `anchor:` or
`flip_x:`, passing a `String`, number or sheet directly as the image, or
writing a negative literal `scale` are each an error that says what to write.
So are `Draw.sprite`, `Draw.texture`, `Draw.picture`, `Draw.bitmap`,
`Draw.blit`, `Draw.spr`, `Draw.image_rotated`, `Draw.rotated_image`,
`Draw.sprite_rotated`, `Draw.image_ex` and `Draw.texture_pro`, functions
named `draw_image`, `draw_sprite`, `draw_texture`, `blit`, `spr`,
`load_image`, `load_texture` and `load_sprite`, `Image.load`, `Image.open`,
`Image.new`, `Sprite`, `Texture`, `Bitmap` and `Surface` constructed or
spawned, `.flip_h`, `.flip_v`, `.flipped`, `.mirror`, `.flip(…)`,
`.rotate_90`, `.rot90`, `.turn_right`, `.rotate_cw`, `.cw`, `.rotate_270`,
`.turn_left`, `.rotate_ccw`, `.ccw`, `.rotate_180`, `.rotate(…)`, `.turn(…)`,
`.transpose`, `.flip_diag`, `.w` and `.h` on an image, `.frame(i)`,
`.cell(i)`, `.get(i)`, `.sub(…)`, `.turn_cw`, `.turn_ccw`, `.turn_180`,
`.width`, `.height`, `.length`, `.size` and `.count` on a sheet, and `.next`,
`.prev` and `.previous` on either, where the program defines nothing by that
name.

### Draws on several cores

A draw of a shape or an image (upright or rotated, solid or with a
gradient, laid over or as light) gives an `every` no reason to stay on one
core: it is one of the queued changes, events and draws of rule 5 of
[Independent loops](#several-cores). `Image` and `Gradient` are plain
values under rule 1, and the color helpers run on several cores; indexing a sheet, `first`, `last`, mirrors, quarter turns and `width`
or `height` of an image all run on several cores, and `midnight loops` has no
reason for an image or a draw (a list constant of frames keeps its `every` on
one core as any list does). The draws of a loop that is split are collected
for each piece and joined in visiting order when the loop ends, which is the
order one thread makes them in. A split loop whose sheet index fails stops
with the error of the earliest failing row. A draw weighs what an `emit`
does: its arguments and 8 (see
[What several cores cost](#what-several-cores-cost)).

Text is the exception that follows from what strings are: every
expression of type `String` keeps an `every` on one core (rule 1 of
[Independent loops](#several-cores)), so an `every` that draws text runs on
one core, and `midnight loops` gives the reason it gives for any string,
``uses a `String` at line N``. A label drawn for each entity of a
component that a GPU system keeps in GPU memory brings that component's
array back in every tick, as any ordinary system that reads it does. Draw
labels for a few entities, or from a loop over a component the CPU keeps.

### Determinism of a frame

- **The list of draws** is part of what a program computes, and follows
  the rules of everything else it computes: the same on every run and for
  every number of threads, and the same on every machine wherever the
  numbers drawn are. A number that a non-strict GPU system computed (outside
  its exact operations), or ordinary `Math.exp`, `Math.log` or non-square
  `**`, can differ between machines as it does in a program's other output.
- **Which pixels a shape covers** is defined above. A device may differ
  from it only at a pixel for which the two sides of one of the tests,
  computed as above, are equal or one 32-bit step apart, and for a shape
  with a number that is infinite, or below about 1.18e-38 in magnitude and
  not zero, or whose test overflows. For text the same holds of each of
  its font's pixels, and a device may also differ for a text whose `size`
  is below about 1.41e-37 and not zero (its `u` is then below 1.18e-38),
  and for a text with a line of more than 2,796,202 characters or more
  than 1,398,101 lines. For an image the same holds of each texel's
  rectangle, with the same allowance for infinite, subnormal or overflowing
  values. Rotated rectangles, rotated images and rotated ellipses require
  no further pixel-difference allowance beyond this rule:
  `sincos_f32(angle)` is bit-exact on every device and every step of the
  inverse rotation is rounded on its own. The products of degree four in
  the tests of the ellipse and the tapered line overflow for coordinates
  beyond about 10^9. The tapered line's test between its two discs loses
  precision along a long line: more than about `3000 * sqrt(2 * r + 1)`
  draw units from its first end (`r` its half width there), a pixel more
  than a pixel outside the shape can test inside, and a device may differ
  at such pixels.
- **A gradient's paint** is exact: a draw of a gradient falls under the
  rules below for a draw of the color it paints at that pixel. A device may
  differ only for a draw with a number that is infinite or subnormal, for
  one any of whose steps of `t` overflows or has an operand or result
  below 2 ** -126 in magnitude, and on a device that fails the start-up
  check of [Strict GPU systems](#strict-gpu-systems), which the renderer
  does not run. The same allowance holds for a light draw's strict
  coverage.
- **A color with an `a` of 255** (for an image under `Filter::Crisp`, a
  covering texel whose multiplied color `m` has an `a` of 255; under
  `Filter::Pixel` / `Filter::Smooth`, a fully opaque interior pixel with
  `cov == 1.0`, `a == 255`, and unblended image weights) gives **exact (`±0`)**
  bytes on every device and resets that pixel's tolerance to `0`.
- **A translucent draw under `Filter::Crisp`** (`a` from 1 to 254, or covering
  texel with `m.a` from 1 to 254) may differ by at most **`±1` per draw** on
  each of R, G, B since the last opaque draw over that pixel.
- **A smoothed edge or filtered pixel under `Filter::Pixel` or `Filter::Smooth`**
  (partial analytic coverage `0 < cov < 1`, translucent draw, or filtered 2×2
  image/text sample) may differ from the reference formula by at most **`±2`
  per draw** on each of R, G, B. Uncovered exterior pixels (`cov == 0.0`)
  change nothing (`±0`).
- **Light** is added in linear light and laid onto the frame by the table
  and the rule of [`docs/srgb.md`](srgb.md). A pixel may differ from the
  reference by at most **`±1` per light draw** that covers it, on each of
  R, G and B, since the last opaque draw over it. The light draws of a
  layer count at the end of the layer, where their light is laid down, so
  an opaque draw later in the same layer does not reset them. The light
  step adds nothing to the tolerance of a pixel that no light draw covers,
  and changes none of its bytes. The allowance comes from the half-float
  target alone, whose additions devices round differently.
- **A program cannot read a frame.** What is drawn never reaches what a
  program computes, so a difference between two devices' pictures is never
  a difference in a program's output.

### The command `draws`

| Command | Meaning |
| ------- | ------- |
| `draws` | Print the last frame as text: its size, its background and its first 100 draws, in order. |
| `draws from N` | The same, from draw `N`, a whole number from 0 up. |

It is answered on standard error, like every command of
[Without a display](#without-a-display), and, as `query` is, with more
than one line: one for the frame, one for the background and one for
each draw listed. Every line begins `midnight: drive: `, and the lines
after the first go on with two spaces:

```
midnight: drive: draws: 3 ticks, 320x200, 3 draws
midnight: drive:   Window.background = Color(16, 16, 32, 255)
midnight: drive:   Draw.rect(0.0, 190.0, 320.0, 10.0, Color(40, 40, 60, 255))
midnight: drive:   Draw.circle(26.0, 34.5, 4.0, Color(255, 200, 0, 255))
midnight: drive:   Draw.circle(197.0, 96.0, 4.0, Color(255, 200, 0, 255))
```

- The last frame is the one `capture` would write. The first line gives
  the command, the value `Time.tick` had when the frame was made, the
  window's size in points, and the number of draws in the frame: `1
  tick` and `1 draw` for one.
- At most 100 draws are listed, as `query` lists rows. Draws are numbered
  from 0 among those `draws` lists, so the count, `N` and the range are
  all over draws listed. When the draws that follow are not all of them,
  the first line ends with the first and last listed, or `none from N`
  when none is. The background is printed on every page:

  ```
  midnight: drive: draws: 3 ticks, 320x200, 960 draws, 0 to 99
  midnight: drive: draws from 900: 3 ticks, 320x200, 960 draws, 900 to 959
  midnight: drive: draws from 2000: 3 ticks, 320x200, 960 draws, none from 2000
  ```
- The background is printed with the `a` the program gave it, which
  changes nothing in the picture. When logical `View` scaling is active,
  `  View.fit(W, H)`, `  View.integer(W, H)`, or `  View.expand(W, H)` follows
  the background on every page (with `  View.letterbox = Color(...)` under
  `fit` and `integer`). When `View.filter` is not `Filter::Crisp`,
  `  View.filter = Filter::Pixel` or `Filter::Smooth` follows on every page.
- Draws are printed in final painter's order (ascending `layer:`, then stably
  sorted ascending `z:` within `z:`-active layers) with coordinates in their
  authored space. Each page starts from the frame's default state
  `(layer: 0, screen, View.filter, Blend::Over)` and prints a
  `  View.state(layer: L[, camera: …][, filter: …][, blend: …])`
  line whenever a listed draw's state differs from the current page state
  (with `camera: screen` when returning from a camera to view space,
  `blend: Blend::Add` before the draws of a light system and
  `blend: Blend::Over` when returning from one, and omitting zero-draw
  spans). Light draws are listed in painter's order like every draw, at
  `z: 0.0` in a layer where a draw has `z:`, though their light lands at
  the end of the layer.
- A draw is printed as the statement that made it, with the numbers it
  keeps: each with the fewest digits that read back as the same 32-bit
  value, read either as a 32-bit or as a 64-bit number rounded to 32
  bits, in the form `to_s` gives a `Float`, and the color with its four
  bytes. A text is printed with its string written as `to_s` writes a
  `String` inside a struct: quoted; `\n`, `\t`, `\r`, `\0`, `\e`, `\\` and
  `\"` escaped; `\#` before `{`; every other byte below 0x20 as `\x` and
  two upper-case hexadecimal digits; everything else as itself. So every
  draw is one line, and a string of any length is printed whole:
  `Draw.text(8.0, 8.0, "SCORE 00040\nLIVES 3", 24.0, Color(255, 255, 255, 255))`.
  An image is printed with its canonical `to_s` (including quarter turns):
  `Draw.image(40.0, 52.5, ROAD.turn_cw, 2.0, Color(255, 255, 255, 255))`.
  A gradient is printed as its constructor, each color with its four
  bytes, in the place of the color (its value, not the name of a constant
  that holds it):
  `Draw.rect(0.0, 0.0, 480.0, 236.0, Gradient.down(Color(70, 110, 180, 255), Color(220, 220, 230, 255)))`.
  A `Draw.rect`, `Draw.ellipse` or `Draw.image` written with `angle:`
  prints `, angle: ` and its 32-bit `Float` text form after the color,
  whenever `angle:` was written (even `0.0`, `-0.0`, `NaN`, `Infinity` or
  `-Infinity`):
  `Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)` and
  `Draw.image(40.0, 52.5, CAR.flip_x.turn_cw, 2.0, Color(255, 255, 255, 255), angle: -0.25)`.
  A tapered line prints `, end_width: ` and its 32-bit `Float` after the
  color:
  `Draw.line(240.0, 236.0, 240.0, 190.0, 14.0, Color(78, 56, 40, 255), end_width: 8.68)`.
  Any draw written with `z:` appends `, z: ` and its 32-bit `Float` text form
  after the color (and after `, angle: …` or `, end_width: …`). Draws
  written without these print unchanged.
  A draw that covers nothing is printed like any other. `draws`
  prints the 32-bit number; `puts` of a `Float32` field holding the same
  value prints it as the 64-bit `Float` it is read as.
- `draws` needs no device and works with `MIDNIGHT_GPU=off`. Where the
  draws of a GPU block are in GPU memory they are brought back for each
  page, behind one wait. A page checks its words before it brings
  anything back.
- It is an error, as for `capture`, when no window is open: `can't list
  the draws: no window is open`. ``draws: `from` takes a draw number from
  0 up`` is the error for `from` with no number after it, or one that is
  not all digits, and
  `` `draws` takes nothing, or `from` and a draw number `` for anything
  else after `draws`.
- It writes no file.

What drawing costs, and what follows from it, is in
[What a draw costs](#what-a-draw-costs).

## Keyboard and mouse

```ruby
Window.open("Steer", 640, 480)

resource Ship
  x: Float = 320
end

system steer
  Ship.x -= 4 if Keyboard.down?(Key::A)
  Ship.x += 4 if Keyboard.down?(Key::D)
  World.stop if Keyboard.pressed?(Key::Escape)
end

system aim
  on MousePressed do |click|
    puts "#{click.button} at #{click.x}, #{click.y}" if click.button == MouseButton::Left
  end
end

World.run
```

A program with a window reads the state of the keyboard and the mouse
from two built-in resources, `Keyboard` and `Mouse`, and receives what a
person did as events. What happens at the desktop enters a program only
when a tick begins, as the window's sizes do, so a tick sees one fixed
state of the keyboard and the mouse. Keys are named by where they are on
the keyboard, not by what the layout prints on them.

The names `Key`, `MouseButton`, `Keyboard`, `Mouse`, `KeyPressed`,
`KeyReleased`, `MousePressed`, `MouseReleased`, `WindowFocused` and
`WindowUnfocused` are built in and can't be declared by a program. A
program that names any of them but `Key` and `MouseButton` has a window,
with everything this section and [The window](#the-window) declare. A
program that names `Key` or `MouseButton` alone has those two enums and
nothing else, as `Color` alone gives the struct.

**`Key`** is an enum with a variant for each key below. A variant names a
**position** on the keyboard: the key that is there on a US keyboard,
spelled as the W3C's `KeyboardEvent.code` spells it, without the `Key`
before a letter. `Key::W` is the key above `Key::S`, whatever the layout
prints on it: on a French keyboard it is the key that types Z, and WASD
lies under the same fingers on every layout.

| Group | Variants |
| ----- | -------- |
| Letters | `A` to `Z` |
| Digits | `Digit0` to `Digit9` |
| Punctuation | `Backquote`, `Minus`, `Equal`, `BracketLeft`, `BracketRight`, `Backslash`, `Semicolon`, `Quote`, `Comma`, `Period`, `Slash`, `IntlBackslash` |
| Whitespace and editing | `Space`, `Enter`, `Tab`, `Backspace`, `Escape`, `Insert`, `Delete` |
| Modifiers and locks | `ShiftLeft`, `ShiftRight`, `ControlLeft`, `ControlRight`, `AltLeft`, `AltRight`, `MetaLeft`, `MetaRight`, `CapsLock`, `NumLock`, `ScrollLock` |
| Navigation | `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight`, `Home`, `End`, `PageUp`, `PageDown` |
| Function | `F1` to `F12`, `PrintScreen`, `Pause`, `ContextMenu` |
| Numeric keypad | `Numpad0` to `Numpad9`, `NumpadAdd`, `NumpadSubtract`, `NumpadMultiply`, `NumpadDivide`, `NumpadDecimal`, `NumpadEnter` |

That is 105 keys, those of a full-size ISO keyboard. The enum declares
them in the order of their USB usage numbers, as if written

```ruby
enum Key
  A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z
  Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0
  Enter, Escape, Backspace, Tab, Space, Minus, Equal, BracketLeft, BracketRight
  Backslash, Semicolon, Quote, Backquote, Comma, Period, Slash, CapsLock
  F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12
  PrintScreen, ScrollLock, Pause, Insert, Home, PageUp, Delete, End, PageDown
  ArrowRight, ArrowLeft, ArrowDown, ArrowUp
  NumLock, NumpadDivide, NumpadMultiply, NumpadSubtract, NumpadAdd, NumpadEnter
  Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9
  Numpad0, NumpadDecimal, IntlBackslash, ContextMenu
  ControlLeft, ShiftLeft, AltLeft, MetaLeft
  ControlRight, ShiftRight, AltRight, MetaRight
end
```

A key the table does not have never reaches a program. Modifiers are keys
like any other: Shift held is
`Keyboard.down?(Key::ShiftLeft) || Keyboard.down?(Key::ShiftRight)`.

**`MouseButton`** is an enum: `Left`, `Middle`, `Right`, `Back`, `Forward`,
in that order.

**`Keyboard`** is a resource with one instance and no fields. Its members
are three queries:

| Member | Type | Meaning |
| ------ | ---- | ------- |
| `Keyboard.down?(key)` | `Bool` | The key was held when the tick began. |
| `Keyboard.pressed?(key)` | `Bool` | The key went down at least once between the last tick's beginning and this one's. |
| `Keyboard.released?(key)` | `Bool` | The key came up at least once between the last tick's beginning and this one's. |

**`Mouse`** is a resource with one instance:

| Member | Type | Meaning |
| ------ | ---- | ------- |
| `Mouse.x` | `Float` | Points from the left edge of the window. Read-only. |
| `Mouse.y` | `Float` | Points from the top edge of the window. Read-only. |
| `Mouse.inside?` | `Bool` | The pointer is over the window. Read-only. |
| `Mouse.wheel_x` | `Float` | Notches scrolled to the right between the last tick's beginning and this one's. Read-only. |
| `Mouse.wheel_y` | `Float` | Notches scrolled up between the last tick's beginning and this one's. Read-only. |
| `Mouse.down?(button)` | `Bool` | The button was held when the tick began. |
| `Mouse.pressed?(button)` | `Bool` | The button went down at least once between the last tick's beginning and this one's. |
| `Mouse.released?(button)` | `Bool` | The button came up at least once between the last tick's beginning and this one's. |

The argument of a query is any expression of type `Key` or `MouseButton`.
A query is written with its parentheses; `Mouse.inside?` and
`Window.focused?` are written without them. `Keyboard` and `Mouse` are not
values, and assigning to a field of `Mouse` or to `Window.focused?` is a
compile error.

- The position (`Mouse.x`, `Mouse.y`, and `MousePressed`/`MouseReleased` `x`/`y`)
  is in **view coordinates** (`View.width` by `View.height`), mapped by the
  exact 64-bit inverse of the active viewport rectangle (when no `View` scaling
  is active, that is window points `Window.width` by `Window.height`). Under
  `View.fit` and `View.integer`, clicks inside letterbox bars still emit
  `MousePressed`/`MouseReleased` with unclamped view coordinates (negative or
  beyond `View.width`/`View.height`).
- `Mouse.inside?` is true when the last thing the pointer did was move,
  not leave, and its view position lies inside the active viewport:
  `0 <= x < View.width` and `0 <= y < View.height` (`false` in letterbox bars).
- Before `Window.open` and before the first pointer motion after `Window.open`,
  `Mouse.x` and `Mouse.y` are `0.0` (`inside?` is `false`); after `WindowClosed`
  they keep their last values.
- When the pointer leaves the window, the position keeps the last value
  the desktop gave, at the window's edge. While a button is held the
  desktop goes on reporting the pointer outside the window, so the
  position can be negative or larger than the window, and `inside?` is
  false.
- The wheel's notches are those of a wheel that clicks; a smooth wheel or
  a touchpad gives fractions of one. The sign is the one the desktop gives
  after the person's own setting: `wheel_y` is positive when the person
  asks to see what is above, whichever movement of the hand their setting
  makes that.

**Events.** What a person did between the last tick's beginning and this
one's reaches the program when the tick begins, before the first system
runs:

```ruby
event KeyPressed
  key: Key
end

event KeyReleased
  key: Key
end

event MousePressed
  button: MouseButton
  x: Float
  y: Float
end

event MouseReleased
  button: MouseButton
  x: Float
  y: Float
end

event WindowFocused
end

event WindowUnfocused
end
```

- The events of one type are in the order they happened. Events of
  different types are received by different `on` blocks, so their order
  relative to each other is that of the program's `on` blocks.
- A key or a button pressed and released between two ticks gives both
  events, and in that tick `pressed?` and `released?` are true and `down?`
  is false. Nothing a person does is lost, however short.
- The position of `MousePressed` and `MouseReleased` is where the pointer
  was at that moment; `Mouse.x` and `Mouse.y` are where it was last.
- A key held down gives one `KeyPressed`, however long it is held. The
  presses a desktop repeats while a key is held do not reach a program.
- **Focus.** When the window loses keyboard focus every key and button
  that is held is released, keys in the order of `Key`, then buttons in
  the order of `MouseButton`: their `KeyReleased` and `MouseReleased` are
  among the tick's events, `released?` is true for them, `WindowUnfocused`
  arrives and `focused?` is false. When the focus comes back,
  `WindowFocused` arrives; a key that is still held is not down until it
  is pressed again, except that the desktop may report a held Shift,
  Control, Alt or Meta key as pressed at that moment. The pointer goes on
  moving over a window without focus.
- **Opening.** A window opens without the focus, with the pointer outside
  it at 0, 0 and nothing held: until a tick begins, `Window.focused?` and
  `Mouse.inside?` are false. A headless or driven window is given the
  focus as the first thing that happens to it, so its first tick begins
  with `WindowFocused` and `focused?` true. A window on the desktop that
  is not driven gets the focus when the desktop gives it. The click that
  gives it the focus reaches the program.
- **Closing.** In the tick that begins with `WindowClosed`, everything
  held is released, as on a loss of focus, and `focused?` and `inside?`
  are false; no `WindowUnfocused` is emitted. `Mouse.x` and `Mouse.y` keep
  their last values until a window opens again.
- At the beginning of every tick, whether a window is open or not, what
  was pressed and released and the wheel are cleared. Before a window is
  opened, and in the ticks after the one that begins with `WindowClosed`,
  nothing is held, pressed or released, and the wheel is 0.
- The fields and the queries change when a tick begins and at no other
  time: during a tick they do not change.
- Emitting one of these events is a compile error.

**Where they can be read.** The queries and the fields are read wherever a
resource field is, in an independent `every` on
[several cores](#several-cores) too: they give a loop no reason to stay on
one core, and their argument is judged as any expression. The fields of
`Mouse` and `Window.focused?` are read in a GPU system; a query there, or
in a function a GPU system calls, is a compile error. Answer it in an
ordinary system and copy it into a resource field:

```ruby
resource Held
  boost: Bool = false
end

system keys
  Held.boost = Keyboard.down?(Key::Space)
end

gpu system move
  every Ship do |ship|
    ship.x += Held.boost ? 8.0 : 4.0
  end
end
```

### Commands for the keyboard and the mouse

A driven program, with a window on the desktop or headless, takes its
keyboard, mouse and focus from the commands of `MIDNIGHT_DRIVE` alone:
keys, buttons, motion, the wheel and changes of focus at the desktop do
not reach it. Resizes and closes at the desktop still reach a driven
window that is shown. A headless program without commands has no input.

| Command | Meaning |
| ------- | ------- |
| `key down K` | The key `K` goes down. |
| `key up K` | The key `K` comes up. |
| `key K` | The key `K` goes down and comes up. |
| `mouse move X Y` | The pointer moves to `X`, `Y` in points. |
| `mouse down B` | The button `B` goes down where the pointer is. |
| `mouse up B` | The button `B` comes up where the pointer is. |
| `mouse B` | The button `B` goes down and comes up where the pointer is. |
| `mouse leave` | The pointer leaves the window and keeps its position. Buttons stay as they are. |
| `scroll DX DY` | The wheel turns `DX` notches to the right and `DY` up. |
| `blur` | The window loses keyboard focus. |
| `focus` | The window gets keyboard focus. |

- `K` is the name of a `Key` variant and `B` that of a `MouseButton`
  variant, as the source writes them after `::`.
- A number is an optional `-`, one or more digits, and optionally a point
  followed by one to eight digits. It is read as its digits, as a whole
  number, divided by the power of ten of its places, which gives the
  `Float` nearest to it on every machine; `-0` and its like are 0.0. `X`
  and `Y` are from -8192 to 8192, `DX` and `DY` from -1000 to 1000.
  `scroll 0 0` is allowed and changes nothing.
- A command is carried out, and answered with `midnight: drive: ` and the
  command as it was written, when it is read, as `resize` is; what it
  does reaches the program when the next tick begins, in the order of the
  file.
- A command is judged against the state the commands before it leave, in
  the order of the file: after `key down A`, `key up A` is right before
  the same tick. A headless or driven window begins as "Opening" says,
  with the focus already given; `blur` and `close` leave nothing held for
  the commands after them, and after `close` the window has no focus and
  the pointer is not over it. The commands carried out after the program
  ends are judged the same way.

These stop the program with status 1 and a line that names the file and
the line number, as a wrong command of the window does, or are refused
in a [session](#a-session), and are judged in this order when more than
one applies:

1. any of these while no window is open: ``can't `COMMAND`: no window is
   open``, as [Driving](#driving) says;
2. a name that is not a key or a button, or a number that is not as
   above or out of range;
3. a `key` command while the window does not have the focus;
4. `key down` of a key that is down, `key up` of a key that is up, and
   the same for buttons;
5. `mouse move` outside the window while no button is held: the desktop
   reports such a pointer as having left, so the line names `mouse leave`;
6. `mouse down` or `mouse B` while the pointer is not over the window and
   no button is held;
7. `mouse leave` while the pointer is not over the window;
8. `blur` without the focus and `focus` with it.

```
midnight: drive: steer.drive:3: `key A` while the window does not have the focus
midnight: drive: steer.drive:7: `mouse move 700 20` is outside the window of 640x480 points while no button is held; a pointer that leaves is `mouse leave`
```

## GPU systems

```ruby
component Body
  x: Float32
  y: Float32
  vx: Float32
  vy: Float32
  mass: Float32
end

SOFTENING = 0.01

gpu system gravity
  every Body do |a|
    ax = 0.0
    ay = 0.0
    every Body do |b|
      dx = b.x - a.x
      dy = b.y - a.y
      d2 = dx * dx + dy * dy + SOFTENING
      pull = b.mass / (d2 * Math.sqrt(d2))
      ax += dx * pull
      ay += dy * pull
    end
    a.vx += ax * Time.dt
    a.vy += ay * Time.dt
    a.x += a.vx * Time.dt
    a.y += a.vy * Time.dt
  end
end
```

A system declared with `gpu system` (or `gpu render system`, `strict gpu
system`, `strict gpu render system`) runs its queries on the GPU, as compute
shaders over the same component data the rest of the program uses. It is
written in ordinary Midnight and takes its turn in the simulation tick (or
render pass, for `gpu render system`) like any other system. The compiler
checks that it is data-parallel: that the block of each `every` can run for
every entity at once. Where no GPU can be used, the same system runs on the
CPU and means the same thing.

The body of a GPU system is one or more `every` statements and nothing else.
Each of them is a **GPU block**, and one execution of a block, for one
entity, is a **run**. A GPU system may also carry an optional `when:` guard in
its header; the guard runs on the CPU in 64-bit ordinary Midnight before any
GPU block executes, and when it evaluates to `false` no GPU passes, uploads, or
downloads are triggered by that system (see [System guards
(`when:`)](#system-guards-when)).

### What a GPU block may contain

A value is **plain** when it is a number, a `Bool`, an enum, an `Entity`,
an `Image`, or a struct or component whose fields are all plain: no string
and no list, at any depth. A GPU block works on plain values only. Inside
one, these are allowed:

- local variables, arithmetic, comparison, `&&`, `||` and `!`;
- `if`, `unless`, `case` and the conditional operator;
- `while`, `until`, `loop` and the counting loops, with `break` and `next`;
- constructing structs and components, reading and assigning their fields,
  and calling their methods and operators;
- reading constants, resource fields and `Time` (`Time.alpha` in a
  `gpu render system` only);
- everything under [Numbers](#numbers) (including `Math.lerp` and
  `Math.lerp_angle`), and `rand` and `rand(n)` (in simulation `gpu system`s
  only; forbidden in `gpu render system`);
- `==` and `!=` on plain values, `Entity.none`, `Image()`, indexing a sheet
  (`SHEET[i]`, `SHEET.first`, `SHEET.last`), `.flip_x`, `.flip_y`,
  `.turn_cw`, `.turn_ccw`, `.turn_180`, and `.width` or `.height` of an
  image the compiler knows (see [Images](#images));
- calling functions that follow the rules below;
- one nested `every`, directly inside the block: not inside a loop or a
  branch, and with no `every` inside it;
- draws of shapes and images, directly in the block of a `gpu render system`
  (including `Draw.rect` and `Draw.image` with `angle:`, in both plain and
  strict GPU render systems): see [Draws in a GPU system](#draws-in-a-gpu-system).

Everything else is a compile error that names the construct and gives the
reason: strings and lists in any form, `to_s`, `puts` and `print`, `spawn`,
`despawn`, `add` and `remove`, `emit` and `on`, `e[C]`, `has?` and `alive?`,
`World.count`, `World.tick`, `World.run` and `World.stop`, `srand`, `clock`,
`sleep`, `exit`, `Draw.text`, and `.width` or `.height` of an image the
compiler does not know.

**`next`, `break` and `return`.** `next` directly inside a GPU block ends the
run for that entity and keeps what the run has assigned so far. `break`
directly inside a GPU block, and `return` anywhere in one, are errors: runs
have no order, so there is nothing to stop. In a loop inside the block, the
nested `every` included, `break` and `next` belong to that loop as usual. The
nested `every` visits entities in the order an ordinary `every` would.

### What a GPU system may touch

- **Query terms.** The terms of a GPU block's `every`, and of its nested
  `every`, are `Entity` or components whose fields are `Float32`, `Int32`,
  `Int16`, `Int8`, `UInt32`, `UInt16`, `UInt8`, `Bool`, enums, `Entity`,
  `Image`, or structs of these. A component with a `Float` or `Int` field, at any depth,
  is an error with the hint to declare the field `Float32` or `Int32`. So is
  one with a string or a list. A `UInt32` field may be there, but the block
  cannot use it, as described below. Types named in `with:` and `without:`
  are not restricted.
- **Writes.** A GPU block assigns to its own local variables and to the
  component parameters of its `every`, and to nothing else. A draw is not
  an assignment: a block that only draws writes no component. The parameters of
  the nested `every`, every `Entity` parameter, resources and `Time` are
  read-only.
- **Reads.** The constants and resource fields it reads are plain.
- **Functions.** A function called from a GPU block takes and returns plain
  values, does not recurse, directly or through other functions, and
  contains no `every` and nothing else that a GPU block may not contain. It
  may use `return`, and it may read constants, resource fields and `Time`.
  The methods and operators of a struct are functions in this sense. Such
  a function does not draw. A diagnostic inside such a function carries a note that names the GPU system
  and the call that reaches it.
- **`UInt32`.** A `UInt32` field itself cannot be used in GPU code: the
  32-bit `Int` there is signed and cannot hold every value of one. In a GPU
  system, and in a function called from one, it is an error to read a
  `UInt32` field, to assign to one, and to construct a struct that has one
  among its own fields, also when the constructor is the default of another
  struct's field. The hint is to declare the field `Int32`. A struct that
  has a `UInt32` field is otherwise a value like any other, and the field
  keeps its value: such a struct can be read from a constant or a resource
  field, copied, passed to a function and returned, compared with `==`, and
  put inside another struct, and its other fields can be read and assigned.
  `Config.cell.age` is fine when `Cell` also has a `UInt32` field `mask`,
  and `Config.cell.mask` is the error. The same holds for a query term: a
  component with a `UInt32` field can be one, the block reads and assigns
  its other fields and may copy a struct inside it whole, and the `UInt32`
  field of an entity keeps its value while a GPU block works on the rest.

### Snapshot semantics

The block of a GPU `every` runs once for every matching entity, as if all the
runs happened at once.

- A run reads and writes the components of its own entity through the
  parameters of the block's `every`, and sees its own writes.
- The parameters of the nested `every` show every matching entity, the run's
  own included, as it was when the block began.
- Resource fields and `Time` are read once, when the block begins.
- The GPU blocks of one system run in order. Each sees what the ones before
  it wrote.

So the result does not depend on the order in which entities are processed.

```ruby
component Cell
  value: Int32
end

gpu system sum_all
  every Cell do |cell|
    total = 0
    every Cell do |other|
      total += other.value
    end
    cell.value = total
  end
end
```

With three cells holding 1, 2 and 3, every cell holds 6 after one tick. As
an ordinary system the same code would leave 6, 11 and 20, because each
entity would see what the ones before it wrote.

`World.tick` returns when the GPU has finished the computing the tick gave
it, so a program that times its ticks with `clock` measures that work. The
frame of a window is handed to the device after that, and `World.tick`
does not wait for its picture to be made: see
[What a draw costs](#what-a-draw-costs).

### Arithmetic at 32 bits

In a GPU block, and in a function while a GPU block calls it, `Float` is a
32-bit IEEE 754 number and `Int` is a 32-bit signed integer that wraps on
overflow. The source does not change: the same `def` computes at 64 bits
when ordinary code calls it and at 32 bits when a GPU block does.

- **Literals.** A `Float` literal is rounded to 32 bits, and one beyond the
  range is an infinity. An `Int` literal outside -2,147,483,648 to
  2,147,483,647 is a compile error, in a GPU block, in a function one calls,
  and in a field default that a constructor there uses, except where a
  `Float` is expected: there it is a `Float` literal.
- **Values from outside.** Constants, resource fields and `Time` are
  converted as they are read. A `Float` is rounded to 32 bits. An `Int`
  must fit in 32 bits:
  - An `Int` constant that does not fit is a compile error where GPU code
    reads it.
  - An `Int` resource field, and each `Int` field of a struct read from a
    resource field or a constant, is checked when the `every` begins. One
    that does not fit is a runtime error; see
    [Runtime errors in a GPU system](#runtime-errors-in-a-gpu-system).
    A field declared `Int32` or smaller always fits.
  - `Time.tick` is the exception: it wraps.
- **`Float` to `Int`.** `to_i`, `floor`, `ceil` and `round` give the nearest
  32-bit `Int` when the `Float` is out of range, and 0 for NaN.
- **Storing.** Every `Int` fits an `Int32` field. A value stored in an
  `Int8`, `Int16`, `UInt8` or `UInt16` field must fit, as in ordinary code.
- **`/` and `%` on `Int`** round toward negative infinity and take the sign
  of the divisor, as at 64 bits. The smallest `Int` divided by -1 wraps to
  itself, with remainder 0.
- **`**` on `Int`** wraps.
- **`**` on `Float`.** Anything to the power 0 is 1, and so is 1 to any
  power and -1 to an infinite one. A square, `x ** 2.0`, is `x * x`. A
  positive base uses the power function of the GPU, or of C on the CPU,
  which need not be exact: `6.0 ** 3.0` may be 215.99994 on a GPU. A zero base gives 0 for a
  positive exponent and `Infinity` for a negative one. A negative base gives
  NaN unless the exponent is a whole number; then the result is the power of
  the base without its sign, negated when the exponent is odd.
- **`%` on `Float`** is `a - b * trunc(a / b)`, to which `b` is added when
  the result is not zero and its sign differs from the sign of `b`. It is
  NaN when `b` is zero. Every step is rounded to 32 bits, so this is not the
  exact remainder that `%` gives at 64 bits. The product `b * trunc(a / b)`
  is close to `a` and is rounded like `a`, to about one part in 16 million,
  which need not be small beside `b`: with `a` 1000000.3125 and `b` 0.1 the
  product rounds to `a` and the result is 0.0, where the exact remainder is
  about 0.098. Once `a / b` reaches 16,777,216 the quotient has no
  fractional part left to cut off and the result carries no information. A
  GPU may also combine the multiplication and the subtraction, which gives
  the exact remainder in the example, or round the division differently,
  which can move a result by one `b` when `a / b` is close to a whole
  number.

### Runtime errors in a GPU system

The operations that can fail in ordinary code can fail in a GPU system: `/`
and `%` by zero on `Int`, an `Int` raised to a negative power, `rand(n)`
with `n <= 0`, storing an `Int` that does not fit in an `Int8`, `Int16`,
`UInt8` or `UInt16` field, and indexing a sheet out of range.

A run cannot stop the others. A run that fails keeps going, with 0 as the
result of the failed operation (a failed store keeps the low bits of the
value, and a failed sheet index gives `Image()`), and every other run
finishes. The program then stops, when the block ends, with the usual form
of message and status 1. Nothing after the block runs: not the next block
of the system, not the next system.

When several operations fail, in one run or in different ones, the error
reported is that of the operation that comes first in the source text: by
file, in the order the files were loaded, then by position in the file. An
operation in a function counts where the function is written, not where it
is called. The message has the file and line and names neither the entity
nor the value:

```
swarm.12am:41: runtime error: value does not fit in UInt8
```

The messages are `division by zero`, `modulo by zero`, `negative exponent`,
`rand: the argument must be positive`, `value does not fit in` followed by
the field's type, and `index out of range for` followed by the sheet's name.

One error comes before any run. When an `every` begins, every `Int` the block
reads from outside, itself or through the functions it calls, must fit in
32 bits: a resource field, and each `Int` field of a struct read from a
resource field or a constant, whichever of the struct's fields the block
uses. If one does not, the program stops there with status 1, before the
block has run for any entity, and whether or not a run would have used the
value. The message has the line of the `every` and names the value:

```
swarm.12am:38: runtime error: Config.limit is 5000000000, which does not fit in the 32-bit Int of a GPU system
```

### Random numbers in a GPU system

`rand` and `rand(n)` in a GPU system do not use the generator of the rest of
the program, and drawing them does not advance it. Every run has a sequence
of its own, which depends on the seed, the block, the tick, the entity, and
how many numbers the run has drawn so far, in the block and in the functions
it calls. A run therefore draws the same numbers whatever order the runs
happen in, on a GPU and on the CPU.

All of it is arithmetic on unsigned 32-bit integers that wrap. With `L` the
integer hash known as lowbias32:

```
L(x):     x ^= x >> 16;  x *= 0x7feb352d
          x ^= x >> 15;  x *= 0x846ca68b
          x ^= x >> 16
key     = L(L(L(L(L(seed) ^ block) ^ tick) ^ index) ^ generation)
h       = L(key ^ k)        for the run's draw number k, counted from 0
rand    = (h >> 8) / 16777216
rand(n) = h % n
```

- `seed` is the seed last given to `srand`, or the one the program starts
  with, as its low 32 bits exclusive-or its high 32 bits. It is read when
  the block begins.
- `block` is the number of the GPU block. The GPU blocks of a program are
  numbered from 0 in the order they run in a tick.
- `tick` is `Time.tick`.
- `index` and `generation` are the entity's, as `to_s` shows them:
  `Entity(3v1)` has index 3 and generation 1.

`rand(n)` takes a remainder, so its values are not exactly equally likely
unless `n` divides 4,294,967,296. A `rand(n)` that fails draws no number.

### Determinism

- On the CPU a GPU system gives the same result on every run, in release
  and in debug builds, and for every number of threads.
- A GPU gives the same result from run to run on the same machine and
  driver.
- A strict GPU system gives the same results on every device and on the
  CPU, in both build modes, to the last bit. See
  [Strict GPU systems](#strict-gpu-systems). The rest of this list is about
  GPU systems that are not strict.
- Between a GPU and the CPU, or between two different GPUs, `Float` results
  agree closely but not to the last bit. `+`, `-` and `*` on their own
  are rounded as on the CPU. Beyond that, a GPU may:
  - compute `/`, `Math.sqrt` and `1.0 / Math.sqrt(x)` to within 2 units
    in the last place, and `Math.exp`, `Math.log` and non-square `**` less
    exactly still;
  - combine a multiplication and an addition or subtraction into one
    operation with a single rounding, and in a sum of products choose
    which product to combine;
  - rearrange arithmetic as exact algebra allows, for example computing
    `a * b + b * c` as `b * (a + c)`;
  - treat a subnormal number, one of magnitude below about 1.18e-38, as
    zero of the same sign, whether it is a value the block reads, a
    result it stores or a step in between: with `x` equal to 1.0e-20,
    `x * x * 1.0e20` may be 0.0 on a GPU and 1.0e-20 on the CPU;
  - give 0 for a division by a number of magnitude 2 ** 126 (about
    8.5e37) or more, and NaN for an infinity divided by one.

  Compare such results with a tolerance. Where a result is the difference
  of nearly equal values, such as `a * b - c` with `a * b` close to `c`,
  the two sides may differ by as much as the rounding of the values that
  were subtracted, which can be far larger than the result itself.
- `Int` arithmetic, `rand`, `rand(n)`, and `Math.sin`, `Math.cos`,
  `Math.tan` and `Math.atan2` give the same bits everywhere, strict or not:
  the four trigonometric functions run Midnight's exact 32-bit pure-integer
  algorithm ([`docs/trig.md`](trig.md)), within 0.53 ULP across the whole
  finite `Float32` range, with subnormals treated as zero.
- A GPU system that is not strict draws with the numbers it computes,
  so its draws may differ between devices as its other `Float` results
  do: in their numbers and, where a `Float` decides whether a draw is
  reached, in whether it is made. The draws of a strict GPU system are the
  same bits on every device and on the CPU.
- On a GPU, a comparison with NaN and a `Math` function outside its domain
  (`Math.sqrt` of a negative number, `Math.log` of zero or less) may give
  any result: for a NaN, `x != x` is true on the CPU and may be false on a
  GPU. `nan?` is reliable everywhere.

### Strict GPU systems

```ruby
strict gpu system gravity
  every Body do |a|
    # the block of the gravity example above
  end
end
```

A GPU system declared with `strict gpu system` gives the same bits on every
device it runs on and on the CPU. Everything a GPU system may and may not
contain still holds. `strict system name` without `gpu` is an error with the
hint ``write `strict gpu system name` ``.

In a strict GPU system, and in a function while one calls it, `Float` is
the 32-bit `Float` of [Arithmetic at 32 bits](#arithmetic-at-32-bits) with
these rules:

- **Subnormals count as zero.** An operand of `+`, `-`, `*`, `/`, `%`,
  `Math.sqrt`, `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2`, a comparison
  or a conversion whose magnitude is below 2 ** -126 (about 1.18e-38) is zero
  with its sign. A result of `+`, `-`, `*`, `/`, `Math.sqrt`, `Math.sin`,
  `Math.cos`, `Math.tan` or `Math.atan2` is rounded to 24 bits first; if it
  is then below 2 ** -126 in magnitude, it is zero with its sign. So a
  product whose exact value lies just below 2 ** -126 and rounds to it is
  2 ** -126, and `1.0e-30 * 1.0e-10` is 0.0. A value that is only copied,
  stored, passed or returned keeps its bits, and so do `-x` and `x.abs`,
  which change only the sign.
- **`+`, `-` and `*`** are each rounded to nearest, ties to even, on their
  own. They are never combined into one operation with a single rounding,
  and never rearranged: `a * b + b * c` is two products and a sum, and
  `x - x` is NaN when `x` is an infinity.
- **`/` and `Math.sqrt`** are correctly rounded, for every operand.
- **`Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2`** run Midnight's
  exact 32-bit pure-integer algorithm ([`docs/trig.md`](trig.md)), giving
  the same bits on every GPU and CPU across the entire finite `Float32`
  range (within 0.51 ULP for `sin` and `cos`, and 0.53 ULP for `tan` and
  `atan2`), with subnormals treated as zero.
- **`%`** is the formula of [Arithmetic at 32 bits](#arithmetic-at-32-bits),
  every step under these rules, and so is `x.round(digits)`.
- **Comparisons** are IEEE: with a NaN, `==`, `<`, `<=`, `>` and `>=` are
  false and `!=` is true. `-0.0 == 0.0`, and a subnormal equals zero.
  `min`, `max` and `clamp` follow from them.
- **`n.to_f`** is correctly rounded, ties to even. `to_i`, `floor`, `ceil`
  and `round` are as at 32 bits, with a subnormal operand counting as zero.
- **`x ** 2.0`** is `x * x`. Every other `**` with a `Float` result is an
  error, and so are `Math.exp` and `Math.log`, whose results differ between
  devices:

  ```
  error: `Math.exp` cannot be used in a strict GPU system
  ```

  In a function the message says `in a function called from a strict GPU
  system` and carries the usual note naming the GPU system and the call.
- **Images and rotated draws.** Quarter turns (`.turn_cw`, `.turn_ccw`,
  `.turn_180`) and rotated `Draw.rect` and `Draw.image` (`angle:`) are
  allowed in strict GPU systems and produce the same bits on every device
  and on the CPU.
- **NaN.** Which NaN a result is cannot be seen, as everywhere.

A function called from a strict GPU system and from one that is not means
the strict thing in the first and the ordinary thing in the second, as the
same `def` already computes at 64 bits in ordinary code and at 32 in a GPU
block. Ordinary code, and GPU systems that are not strict, keep subnormals
on the CPU.

**When to use it.** `strict` trades speed for results that do not depend on
the machine. Use it for a GPU system when:

- the program must replay a run exactly on another machine: a simulation
  stepped in lockstep over a network, a recorded run played back, a saved
  world that must evolve the same way when loaded elsewhere;
- the GPU run must match the CPU run, because the same program may run
  without a GPU, or because a machine without one checks the results;
- the system is chaotic, as gravity among many bodies is, so that a
  difference in the last bit grows until the runs no longer look alike;
- a test compares the output exactly: a program whose GPU systems are all
  strict needs no tolerance.

Leave it off when the results only need to agree closely: motion, particles
and other effects whose small differences nobody sees, and statistics read
with a tolerance. Leave it off when the system needs `Math.exp`, `Math.log`
or a `**` other than a square, which strict code cannot use.

Things to know when writing one:

- The guarantee covers what strict code computes from the same inputs. A
  value a non-strict GPU system wrote, or one an ordinary system computed
  with `Math.exp`, `Math.log` or non-square `**`, can differ between
  machines, and a strict system that reads it carries the difference on.
  Make every GPU system strict that writes the state which must agree, and
  keep ordinary code that writes it to `+`, `-`, `*`, `/`, `Math.sqrt`,
  `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2` and comparisons.
- Ordinary code computes at 64 bits and keeps subnormals; the strict
  system's results are 32-bit values with subnormals flushed. A strict
  system and ordinary code that compute the same formula do not give the
  same bits.
- Numbers below about 1.18e-38 are zero in strict code. Scale quantities so
  that they stay well above that.
- It costs time. On a discrete GPU, gravity among 16,384 bodies takes 7.2 ms
  per tick as a strict GPU system and 0.83 ms as an ordinary one. Most of
  the difference is `/` and `Math.sqrt`, which strict code computes as
  integer arithmetic; a system that only adds and multiplies costs much
  less extra. A smaller GPU pays a larger factor. On the CPU a strict
  block takes about 1.6 times as long as one that is not strict, and the
  start-up check adds a few milliseconds to starting the GPU.

**The start-up check.** The rules rest on how drivers compile shaders, which
no specification promises. So a program with a strict GPU system checks the
device when it opens it: it runs a fixed piece of strict code, chosen to
fail where a driver fuses, rearranges, folds or rounds differently, on the
device and on the CPU, and compares the bits. When they differ, every
strict block runs on the CPU, with the same results, and the other GPU
systems still use the device. See [Without a GPU](#without-a-gpu).

### Without a GPU

A GPU system does not need a GPU. When the program finds no device it can
use, every GPU block runs on the CPU instead, split across the cores (see
[Several cores](#several-cores)), and means what this section says: the
snapshot, the 32-bit arithmetic, the random numbers and the errors are the
same. A single block
also runs on the CPU when it does not fit the device, for example when one
of its columns, or the records of its draws for a table, is larger than
the largest buffer the device binds. The
blocks of strict GPU systems run on the CPU when the device fails the
start-up check of [Strict GPU systems](#strict-gpu-systems), and follow the
strict rules there, subnormals included. [Running programs](running.md)
says how the device is chosen and how to see where each block runs.

### The transfer plan

The data of a component that some GPU block names as a term can be in two
places, CPU memory and GPU memory, and at any moment one copy or both are
current, table by table. A GPU block needs the GPU copy of every component
whose query parameter it uses, in the tables its queries reach, and leaves
the ones it writes current on the GPU only. Ordinary code needs the CPU
copy, and leaves what it writes current on the CPU only. A term whose
parameter the body never uses only picks the tables. `with:` and `without:`
filters, `has?` and `World.count` need neither copy.

When the copy that is needed is not current, the data is copied first: an
**upload** to GPU memory or a **download** from it. How much is copied
depends on what the code does:

| Ordinary code                                       | Needs in CPU memory        | Moves, when only the GPU copy is current |
| --------------------------------------------------- | -------------------------- | ---------------------------------------- |
| A query term whose parameter is read                | the array, in each table   | a download of the array                  |
| A query term whose parameter is assigned            | the array                  | the download; the array is uploaded later only if an assignment ran |
| A query term whose parameter is overwritten         | nothing                    | nothing                                  |
| `e[C]`, read                                        | the entity's row           | one row down                             |
| `e[C].f = v`, `e[C].f += v`                         | the entity's row           | one row down, and one row up for the next block |
| `e[C] = v`, and `e.add(C(v))` when `e` has a `C`    | nothing                    | one row up for the next block            |
| `spawn`                                             | nothing                    | the new row up                           |
| `despawn`                                           | nothing                    | at most one row up per component         |
| `add`, `remove` that move the entity to another table | the entity's row         | one row down, the row up in its new table, at most one more row up, per component |

A row up is also what an `e[C]` write, a `spawn` and the others cost when
both copies are current. When rows would cost more than the array, the
array moves instead: see [What a GPU system costs](#what-a-gpu-system-costs).
Reading an array leaves both copies current. Bringing back rows does not:
the GPU copy is still the only current one, and the next query term that
reads the component downloads the array.

**Overwritten.** A parameter of an `every` is overwritten when the block
begins by assigning it whole, or by assigning every one of its fields,
before anything can read it:

```ruby
every Force do |force|
  force = Force(0.0, 0.0)
end

every Position, Screen do |pos, screen|
  scale = Config.scale
  screen.x = pos.x * scale
  screen.y = pos.y * scale
end
```

Exactly:

1. The body starts with a run of plain statements (declarations of locals,
   assignments, calls) that are not inside a branch or a loop. Among them
   the parameter is assigned as a whole, or each field of the component is
   assigned as a whole. `p.v.x = 1` assigns part of the field `v` and does
   not count.
2. No expression in that run, up to the last of those assignments, reads
   the parameter. A compound assignment reads.
3. In an ordinary `every`, nothing in the whole body can reach the component
   another way: no `e[C]` with that component, no query with it as a term
   whose parameter is used, and no call of a function that contains either,
   directly or through other functions. The body has no `break` that leaves
   this `every` and no `return`: the entities not visited would keep values
   that were never brought back.
4. In a GPU block, the nested `every` does not use the component.

What the component held before is then never needed: a GPU block that
overwrites it needs no upload, and an ordinary loop no download. This is a
rule about cost; a program means the same whether or not a parameter is
overwritten.

**The plan.** Systems run in a fixed order — simulation systems in source order,
then render systems in source order, then top-level code — so the transfers
follow from the source. `midnight plan FILE` prints the transfers of one steady
state tick plus render pass, one line per transfer in the order they happen
(labeling render stages `render NAME` or `strict render NAME`, and keeping data
written by a `gpu system` and read by a `gpu render system` on the GPU with no
transfer):

```ruby
component Position
  x: Float32
  y: Float32
end

component Velocity
  dx: Float32
  dy: Float32
end

component Age
  ticks: Int
end

gpu system move
  every Position, Velocity do |pos, vel|
    pos.x += vel.dx * Time.dt
    pos.y += vel.dy * Time.dt
  end
end

system reap
  every Entity, Age do |e, age|
    age.ticks += 1
    e.despawn if age.ticks > 3
  end
end

system report
  every Position do |pos|
    puts pos.x
  end
end

spawn Position(0.0, 0.0), Velocity(1.0, 1.0), Age(0)
5.times do
  World.tick
end
```

```
upload    Velocity  reap -> move     rows on despawn
download  Position  move -> report
```

A line gives the direction, the component, and two systems: the one that
left the other copy as the only current one, or left rows to send, and the
one that needs the copy. A strict GPU system is named `strict name`. A line
stands for one transfer per table that both systems reach.

- **A line with no mark** copies the whole array, in every tick. Here
  `report` reads what `move` wrote.
- **A line marked `rows`** moves only the rows concerned: the row an `e[C]`
  names, the rows a structural change adds or moves. It moves the whole
  array when that is cheaper, and nothing in a tick where no row changed.
- **`rows on spawn`, `rows on add`, `rows on remove`, `rows on despawn`**
  are `rows` lines that happen only in a tick where that operation ran.
  Every line a structural change causes is a `rows` line. When a system
  makes several kinds of structural change, the mark names the first that
  touches the component.
- **`top level`** stands for top-level code that runs between ticks: the
  body of a loop that calls `World.tick` or `World.run`. It is the last
  step of a tick. Code before and after such a loop runs once and is no
  part of a tick.

Here `reap` despawns. `Position` is current only on the GPU, so the row
that takes the despawned entity's place is moved in GPU memory and nothing
travels. `Velocity` is current on both sides: the row is moved in CPU
memory and that one row is sent with the next `move`. `report` downloads
`Position` in every tick. `Age` has no GPU copy and never appears.

An empty plan means that the data the GPU systems use stays in GPU memory.
The plan has no upload of a component a GPU block overwrites and no
download of one an ordinary loop overwrites.

The plan has limits:

- Every statement of every system is taken to run, so a transfer that an
  `if` makes rare is listed like one that happens in every tick. When the
  program runs, an `if` makes every kind of transfer rare: an `e[C]` or a
  structural change that does not run moves nothing, and a query `every`
  causes an upload only after a tick in which an assignment through the
  parameter ran.
- It is worked out for two ticks, one in which no structural change runs
  and one in which every structural change runs. A tick in which only some
  of them run is not listed.
- Top-level code counts only inside a loop that ticks. Ticks written out
  one after another, with code between them, are not followed.
- The tables are those the program's `spawn`s make and its `add`s and
  `remove`s make of them; a query reaches a table through its terms and its
  `with:` and `without:`. Two queries that can share no table transfer
  nothing between them. At run time only the tables that have rows, or
  whose rows changed, transfer anything.
- The first ticks, in which everything a GPU block needs is uploaded for
  the first time, are not listed. Neither are the entity handles a block
  needs for an `Entity` term or for `rand`, or the copy the nested `every`
  reads, which is made in GPU memory.
- It describes a program that runs on a GPU. On the CPU nothing is
  transferred.
- A draw is not a transfer and has no line: the draws of a GPU block are
  recorded in GPU memory and the frame is made from there. What the
  command `draws` brings back is not in the plan either; it is for looking
  and for tests.

## Several cores

```ruby
system age
  every Entity, Life do |e, life|
    life.left -= Time.dt
    if life.left <= 0.0
      Stats.expired += 1
      e.despawn
    end
  end
end
```

A program uses the cores of the machine for two kinds of loop: a GPU block
that runs on the CPU, and an ordinary `every` whose runs cannot affect one
another, such as the one above. The compiler decides which loops those are.
Nothing in the source says so, and no construct changes its meaning.

**The guarantee.** A program's output, its exit status and the runtime
error it stops with, if any, do not depend on the number of threads. A loop
that runs on several cores gives the result this document defines for it:
for an ordinary `every`, what visiting the entities one after another gives;
for a GPU block, what [Snapshot semantics](#snapshot-semantics) says. Which
loops are split, into how many pieces, and on how many threads, are matters
of cost, as the [transfer plan](#the-transfer-plan) is.

**Words.** A loop is **split** when its rows are divided into **pieces**,
runs of consecutive rows in visiting order, and the pieces are run by
several threads at once. Only a loop that is not inside another loop's run
is split: a GPU block, or an `every` reached when no other `every` is running.
An `every` nested in a block, or in a function called from one, runs where it
is reached, inside the piece.

**GPU blocks.** When a GPU block runs on the CPU (see
[Without a GPU](#without-a-gpu)), it is split. Its meaning already makes
every run separate from every other: a run writes only its own entity's
components, reads the snapshot, draws random numbers from a sequence of its
own, and an error is the earliest in the source text whichever run meets it.

**Independent loops.** An ordinary `every` is split when it is
**independent**: when no run of its block can see what another run does.
Exactly, the block, together with every function it calls, directly or
through other functions, keeps to all of these:

1. **Plain values.** It reads, builds and assigns only plain values, as
   [GPU systems](#what-a-gpu-block-may-contain) defines them. A component
   with a string or a list among its fields can be a term, and a variable
   of the code around the loop can hold one; the block then uses their
   other fields.
2. **Its own rows.** It assigns to the component parameters of this `every`
   and to variables created inside the block. It assigns nothing else,
   apart from rules 4 and 5: no `e[C]`, no parameter of a nested `every`, in
   the block or in a function it calls, no resource field, no `Time.dt`, no
   variable of the code around the loop.
3. **Nothing another run writes.** A component the block reads by `e[C]`,
   or through a parameter of a nested `every`, is not one that this `every`
   assigns through its own parameters.
4. **Sums of whole numbers.** `R.f += x` and `R.f -= x`, where `f` is an
   `Int` field of a resource, and `v += x` and `v -= x`, where `v` is an
   `Int` variable of the code around the loop, are allowed when they stand
   in the block itself, its loops and nested `every` loops included, and nothing
   the block reaches reads that field or variable, `x` included, or assigns
   it in any other way. A sum is written with `+=` or `-=`:
   `R.f = R.f + x` is an assignment under rule 2. Several sums into one
   field are fine. `Int` addition wraps, so the total is the same in any
   order.
5. **Queued changes, events and draws.** `despawn`, `add` and `remove`, on
   any entity, `emit`, and the draws of `Draw`. They are collected per piece
   and joined in visiting order when the loop ends, which is the order one
   thread makes them in.
   A component that is added, and an event, are plain values under rule 1.
6. **None of these:** `spawn`; `on`; `rand`, `rand(n)` and `srand`; `puts`
   and `print`; `clock`, `sleep` and `exit`; `World.stop`; `World.tick`,
   `World.run` and `Window.open`, which a function may hold and which stop
   the program when reached inside an `every`; a `break` that leaves this
   `every`; and a
   `return` anywhere in the block, loops inside it included. A `return` in
   a called function belongs to that function.
7. **Device memory.** A component that some GPU block names as a term is
   reached only through this `every`'s own parameters: the block has no
   `e[C]` of it and no nested `every` that uses it through a parameter.

An independent `every` may read its parameters, constants, `Time`, resource
fields, the queries of `Keyboard` and `Mouse`, variables of the code around
it, `e[C]`, `has?`, `alive?`, `World.count`, and the parameters of nested
`every` loops, to any depth; it may
use `next`, loops and branches, and call functions, recursive ones
included.

These are rules about cost. A program means the same whether or not a loop
is independent, and a loop that is not independent runs on one core.

```ruby
resource Stats
  expired: Int = 0
  drift: Float = 0.0
end

system move                         # independent
  every Position, Velocity do |pos, vel|
    pos.x += vel.dx * Time.dt
    pos.y += vel.dy * Time.dt
  end
end

system flee                         # independent: reads Position, writes Velocity
  every Position, Velocity, with: Prey do |pos, vel|
    every Position, with: Hunter do |hunter|
      vel.dx += (pos.x - hunter.x) * 0.01
      vel.dy += (pos.y - hunter.y) * 0.01
    end
  end
end

system drift                        # one core: a `Float` sum
  every Velocity do |vel|
    Stats.drift += vel.dx
  end
end

system jitter                       # one core: `rand`
  every Velocity do |vel|
    vel.dx += rand - 0.5
  end
end
```

**When a loop is split.** Each time the loop runs, by the work it has: the
number of rows, times the compiler's estimate of one run. A loop with
little work runs on the thread that reached it, and so does every loop when
the program has one thread. The numbers are fixed, not measured when the
program runs, and the size of a piece depends on the loop and on its rows,
never on the number of threads: a program makes the same pieces on every
machine. [What several cores cost](#what-several-cores-cost) has the
numbers.

**`midnight loops FILE`** prints one line for each `every` that is not
written inside another `every`, in source order:

```
swarm.12am:35  gpu system steer  every Boid                gpu
swarm.12am:41  system age        every Entity, Life        cores
swarm.12am:51  system flee       every Position, Velocity  cores
swarm.12am:60  system drift      every Velocity            one core: `Stats.drift += …` at line 61 is a `Float` sum
swarm.12am:66  system jitter     every Velocity            one core: `rand` at line 67
swarm.12am:72  def nearest       every Position            one core: `return` at line 73
swarm.12am:78  top level         every Entity, Position    one core: `puts` at line 79
```

A line gives the place of the `every`, what it stands in, its terms, and
where it runs. What it stands in is `system name`, `gpu system name`,
`strict gpu system name`, `def name`, `def Type.name` for a method, or
`top level`. Where it runs is one of:

- **`gpu`**: a GPU block. It runs on the device, and in pieces on the
  cores when it runs on the CPU.
- **`cores`**: independent. An `every` in a function is split when the
  function is called from outside any `every`.
- **`one core`**, with the first thing in the block, in source order, that
  breaks a rule, and its line. Where that is in a function, the line names
  the function it is written in and the call in the block that leads
  there: ``one core: `rand` in `pick` (line 120), called at line 68``.

The reasons, one for each way of breaking a rule. Each is printed with its
place, `at line N` or ``in `f` (line N), called at line K``:

| Reason | Rule |
| --- | --- |
| ``uses a `String` `` / ``uses a list`` | 1 |
| ``assigns `e[C]` ``, with the `e[C]` as the source writes it, or `…[C]` when that is long | 2 |
| ``assigns `C` through the nested `every` `` | 2 |
| ``assigns `R.f` `` / ``assigns `Time.dt` `` / ``assigns `v` `` | 2 |
| ``assigns `R.f` at line N; write `R.f += …` for a sum``, where an `Int` field or variable is assigned itself plus or minus something | 2 |
| ``reads `C`, which this loop assigns, by `e[C]` `` / ``… in the nested `every` `` | 3 |
| `` `R.f += …` at line N is a `Float` sum`` / ``… is a sum into a compact field`` | 4 |
| `` `R.f` is summed and also read`` / ``… and also assigned`` | 4 |
| `` `R.f += …` is in a called function: `f` (line N), called at line K`` | 4 |
| `` `spawn` ``, `` `on` ``, `` `rand` ``, `` `srand` ``, `` `puts` ``, `` `print` ``, `` `clock` ``, `` `sleep` ``, `` `exit` ``, `` `World.stop` ``, `` `World.tick` ``, `` `World.run` ``, `` `Window.open` ``, `` `break` ``, `` `return` `` | 6 |
| ``reads `C`, which the GPU system `name` uses, by `e[C]` `` / ``… in the nested `every` `` | 7 |

A sum written with `-=` is printed as `+= …` too. For a nested `every` the
line is that of the nested `every`. The output is the same on every machine
and for every number of threads.

**Threads.** A program with a loop that can be split uses up to one thread
for each processor core it is allowed to run on, the thread that runs the
rest of the program among them. The other threads are created when a loop
is first split. `MIDNIGHT_THREADS=N` sets the number; with 1 no thread is
created and no loop is split. A program with no GPU system and no
independent `every` has no threads and does not read the variable.
[Running programs](running.md) describes the variable and its other words.

**Runtime errors.** An independent block can fail as any ordinary code
can: `e[C]` on a dead entity or one without the component, a sheet index out
of range, division by zero, a value that does not fit a compact field, a
negative exponent. When a split loop fails, the program stops with the error
of the earliest failing row in visiting order, with the message that row
produces: the error the loop stops with on one thread. Rows after it may
have run; nothing they did can be seen, since the program ends. Errors in a
GPU block follow
[Runtime errors in a GPU system](#runtime-errors-in-a-gpu-system), as
on one thread.

## Events

```ruby
system combat
  every Entity, Attack do |e, attack|
    emit Hit(attack.target, attack.power)
  end
end

system damage
  on Hit do |hit|
    next unless hit.target.alive? && hit.target.has?(Health)
    hit.target[Health].hp -= hit.damage
  end
end
```

`emit` sends an event. It takes effect at once, inside `every` too. The
events a loop on [several cores](#several-cores) emits are in the order one
thread emits them in.

`on` runs its block once for each event of that type that this `on` has not
seen yet, oldest first. The parameter is a read-only copy.

- Every `on` in the source keeps its own position, so each `on` sees each
  event exactly once.
- An `on` that runs after the `emit` sees the event in the same tick. One that
  runs before it sees the event in the next tick.
- An event is discarded at the end of the tick after the one it was emitted
  in. Events emitted from top-level code count as emitted in the next tick.
- Events emitted while an `on` block is running are left for the next time
  that `on` runs. `break` skips the rest of the current batch.

`on` is a loop over pending events, not a callback: it runs when control
reaches it.

## Built-ins

### Output

`puts a, b` writes each argument's `to_s` followed by a newline. `puts` alone
writes an empty line. `print` writes its arguments with nothing added. Both
take their arguments without command parentheses.

Every value has `to_s`:

| Type          | `to_s`                                                  |
| ------------- | ------------------------------------------------------- |
| `Int`         | `42`                                                    |
| `Float`       | The shortest text that reads back as the same number, always with a fractional part: `1.0`, `0.1`, `1e+20`. Exponent form is used below `0.00001` and from `1e+16` up. Also `Infinity`, `-Infinity`, `NaN`. |
| `Bool`        | `true`, `false`                                         |
| `String`      | The string itself.                                      |
| `Entity`      | `Entity(3v1)`: index and generation. `Entity(none)`.    |
| `Image`       | Source that makes it: `HERO`, `WALK[8]`, `WALK[23].flip_x.flip_y`, `ROAD.turn_cw`, `CAR.flip_x.turn_cw`, `Image()`. |
| enum          | `Red`                                                   |
| struct, component, event | `Vec2(x: 1.0, y: 2.0)`                       |
| list          | `[1, 2, 3]`                                             |

A string inside a struct or list is shown quoted, with escapes.

### Numbers

| Expression                 | Result                                            |
| -------------------------- | ------------------------------------------------- |
| `n.abs`, `x.abs`           | Absolute value.                                   |
| `n.to_f`                   | `Int` to `Float`.                                 |
| `x.to_i`                   | `Float` to `Int`, toward zero.                    |
| `x.floor`, `x.ceil`, `x.round` | `Float` to `Int`.                             |
| `x.round(digits)`          | `Float` rounded to that many decimal places.      |
| `x.nan?`                   | Whether a `Float` is NaN.                         |
| `v.clamp(lo, hi)`          | `v` limited to the range, for `Int` or `Float`.   |
| `min(a, b)`, `max(a, b)`   | `Int` if both are `Int`, otherwise `Float`.       |

`x.round` gives the nearest whole number, halves away from zero: `2.5.round`
is 3, `-2.5.round` is -3 and `0.5.round` is 1. `x.round(digits)` rounds the
value scaled by `10 ** digits` the same way. The same holds in GPU systems.

`Math.sqrt`, `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2(y, x)`,
`Math.exp`, `Math.log`, `Math.lerp(a, b, t)` and
`Math.lerp_angle(from, to, t)` take and return `Float`; angles are in radians.
`Math::PI` and `Math::E` are constants.

- **`Math.lerp(a, b, t)`** computes exact linear interpolation between `a` and
  `b` by fraction `t` (no FMA; exact endpoints `Math.lerp(a, b, 0.0) == a` and
  `Math.lerp(a, b, 1.0) == b`, exact stationary identity `Math.lerp(a, a, t) ==
  a` for finite values, monotonic on `[0, 1]`, extrapolates outside `[0, 1]`).
  Works in ordinary 64-bit code, constants, split loops, plain GPU systems and
  `strict gpu` systems.
- **`Math.lerp_angle(from, to, t)`** computes shortest-arc linear interpolation
  between angles `from` and `to` (in radians) by fraction `t`, wrapping across
  `±Math::PI` (breaking exact `±Math::PI` ties in the positive direction,
  keeping full precision for deltas in `(-π, π]`, and returning `NaN` for
  non-finite `from`/`to` or `NaN` `t`). Works everywhere `Math.lerp` works.
  `Math.mix`, `Math.angle_lerp`, `Math.slerp_angle`, and bare `lerp`, `mix`
  and `lerp_angle` (where the program defines none) are compile errors naming
  `Math.lerp` or `Math.lerp_angle`.

In ordinary code (top-level code, constants, functions, ordinary systems and
independent loops on several cores), `Math.sin`, `Math.cos`, `Math.tan` and
`Math.atan2` are **exact**: each returns the exact mathematical value rounded
to the nearest 64-bit IEEE 754 `Float`, ties to even (IEEE 754-2019, at most
0.5 ULP), across the entire finite `Float` domain, preserving subnormals.
They produce identical bits across operating systems, C libraries, CPU
architectures, compilers, build modes and thread counts, and are safe in
split loops on several cores. In GPU systems (both `gpu system` and
`strict gpu system`) and in rotated draws, the four functions run Midnight's
exact 32-bit pure-integer algorithm (within 0.53 ULP across the whole finite
`Float32` range, with subnormals treated as zero), giving identical bits on
every GPU and CPU. [`docs/trig.md`](trig.md) is the exact definition of both.

`Math.radians`, `Math.rad`, `Math.deg_to_rad`, `Math.to_radians`,
`Math.degrees`, `Math.deg`, `Math.rad_to_deg`, `Math.to_degrees`, and bare
`radians`, `deg_to_rad`, `degrees` and `rad_to_deg` (where the program
defines none) are compile errors reminding that angles are in radians.

### Strings

| Expression                  | Result                                           |
| --------------------------- | ------------------------------------------------ |
| `s.length`                  | Number of characters (Unicode code points).      |
| `s.bytesize`                | Number of bytes.                                 |
| `s.empty?`                  | Whether the length is zero.                      |
| `s.upcase`, `s.downcase`    | ASCII letters converted; others unchanged.       |
| `s.include?(t)`, `s.start_with?(t)`, `s.end_with?(t)` | `Bool`.                |
| `s.ljust(n)`, `s.rjust(n)`  | Padded with spaces to at least `n` characters.   |
| `s.ljust(n, pad)`, `s.rjust(n, pad)` | Padded with `pad`, repeated and cut after a whole character, to at least `n` characters: `"42".rjust(5, "0")` is `"00042"`, `"ab".ljust(7, "xy")` is `"abxyxyx"`. An empty `pad` is a runtime error. |
| `s.to_i`, `s.to_f`          | The number at the start of the string, or zero.  |
| `s + t`, `s * n`            | Concatenation and repetition.                    |

### Lists

| Expression                  | Result                                           |
| --------------------------- | ------------------------------------------------ |
| `xs.length`, `xs.empty?`    |                                                  |
| `xs[i]`, `xs[i] = v`        | Element at an index. A negative index counts from the end. |
| `xs.first`, `xs.last`       |                                                  |
| `xs.push(v)`                | Append.                                          |
| `xs.pop`                    | Remove and return the last element.              |
| `xs.delete_at(i)`           | Remove and return the element at an index.       |
| `xs.clear`                  | Remove every element.                            |
| `xs.include?(v)`            | Whether any element `== v`.                      |
| `xs + ys`, `xs * n`         | Concatenation and repetition.                    |
| `xs.each`, `xs.each_with_index` | Iteration; see [Control flow](#control-flow). |

The elements of a list literal share one type; an `Int` among `Float`s
converts. `[]` takes its type from where it is used and is an error where
nothing supplies one. `push`, `pop`, `delete_at`, `clear` and `xs[i] = v`
need a list that is a place.

### Random numbers, time and exit

| Expression     | Result                                                       |
| -------------- | ------------------------------------------------------------ |
| `rand`         | A `Float` in `[0, 1)`.                                       |
| `rand(n)`      | An `Int` in `[0, n)`. `n` must be positive.                  |
| `srand(seed)`  | Seed the generator with an `Int`.                            |
| `srand`        | Seed the generator from the system clock.                    |
| `clock`        | Real seconds since the program started, as a `Float`.        |
| `sleep(secs)`  | Pause for that many real seconds.                            |
| `exit`, `exit(code)` | End the program with that status (default `0`).        |

The generator starts from the same seed in every run, so a program that does
not call `srand` produces the same output each time. In a GPU system `rand`
and `rand(n)` follow the seed but draw from sequences of their own; see
[Random numbers in a GPU system](#random-numbers-in-a-gpu-system).

## Programs and files

A program is one root file, the files it requires, and the image files they
declare. A file contains declarations and statements, in any mix.

- **Declarations** (`struct`, `enum`, `component`, `tag`, `resource`,
  `event`, `def`, `system`) are visible throughout the program, before and
  after the point of definition, in every file. All files share one
  namespace.
- **Top-level statements** run once, in order, when the program starts. The
  program ends when the last one finishes. Top-level variables are local to
  the top level: functions and systems can't see them. State that systems
  need belongs in a resource or on an entity.

`require "physics"` loads `physics.12am`, found relative to the file
containing the `require`. It is allowed at the top level only. A file is
loaded at most once; its declarations join the program and its top-level
statements run at the point of the first `require`. Systems are ordered the
same way: a required file's systems come where its `require` appears.

**Paths.** Every path written in source, of a `require`, an `Image(path)` or
a `Sheet(path, cell_width, cell_height)`, names a file by the same rules:

- It is relative to the directory of the file it is written in.
- Its parts are separated by `/`. A part is made of ASCII letters, digits,
  `_`, `-`, `.` and spaces; it is not empty, does not begin or end with a
  space, and does not end with a `.`. So a path is never absolute, never
  has `.` or `..` as a part, and can be written on every system.
- The **program's directory** is the directory that holds the root file,
  found after every symbolic link in the path the root file was named by,
  the file's own included, is resolved. Every file named in source must lie
  in the program's directory or below it once its own symbolic links, the
  last part's included, are resolved.
- Every part must match the entry on disk byte for byte, so letter case
  never decides whether a program builds.
- An image or sheet path names the file with its extension; a `require`
  path omits `.12am`.

## What things cost

Midnight stores data so that the common case, a system visiting every entity
with certain components, is a walk over contiguous memory. Knowing the layout
is part of using the language well.

**Layout.** Entities with exactly the same set of components are stored
together in a table. Within a table, each component type has its own array,
and an entity is a row across those arrays. A query visits the tables that
match it and reads only the arrays of the components named as terms.

**Memory per entity** is the size of its components plus 20 bytes. A
component's size is the size of its fields, which the compiler orders to
minimize padding (construction and `to_s` keep the declared order). `Bool`
and enum fields take one byte. Tags take none. `Image` takes 8 bytes (quarter
turns add no space and no rendering cost).
Strings and lists take 8 bytes in the component and keep their contents
elsewhere. The size of a component that a GPU block writes is rounded up to
a multiple of 4 bytes, wherever the program runs: a GPU stores whole 32-bit
words, and two entities must not share one. A component that GPU blocks only
read keeps its size. Ordinary 64-bit trigonometry (`runtime/midnight_trig.c`)
is compiled and linked into a program only when ordinary code calls
`Math.sin`, `Math.cos`, `Math.tan` or `Math.atan2`.

| Operation                                   | Cost                                    |
| ------------------------------------------- | --------------------------------------- |
| Visiting entities with `every`               | A pass over arrays. The fastest thing in the language. |
| `with:` and `without:` filters              | Decided once per table, not per entity. |
| Reading and writing fields of a query parameter | A memory access.                    |
| `World.count`                               | Adds up table sizes. No entities are visited. |
| `emit`                                      | An append.                              |
| A draw in ordinary code                     | An append of 32 bytes to the frame's list. See [What a draw costs](#what-a-draw-costs). |
| `e[C]`, `e.has?(C)`, `e.alive?`             | Constant time, but each use is a lookup that can land anywhere in memory. |
| `spawn`, `despawn`                          | Constant time per component.            |
| `add`, `remove`                             | Moves the entity's row to another table, copying every component it has. |
| A query nested in a query                   | The product of the two.                 |
| A GPU block                                 | A fixed cost for each table its query matches, whatever the number of entities; less for each further block that runs before ordinary code does. |
| An upload or a download                     | A copy of a whole array, for each table that holds the component. |
| A row moved on its own between CPU and GPU memory | About as much as 25,000 bytes of an array copied whole. |
| Anything brought back from the GPU          | A wait for the GPU, about as much as 400,000 bytes of an array copied whole; everything one loop needs comes back behind one wait. |
| An operation that can fail, in a GPU block  | One word read back from the GPU, and a wait, each time the block runs. |
| An independent `every`, or a GPU block on the CPU, with enough work | Split across the cores. Handing the pieces out costs a few microseconds, more when the threads have been idle. |
| The same, with little work                  | Runs on the thread that reached it, at no cost. |

What follows from this:

- **Keep hot components plain.** A component made only of numbers, `Bool`s,
  enums, entities and structs of those is stored inline, and a loop over it
  can use SIMD. A string or list field puts a pointer in the row.
- **Use compact types for data that exists in bulk.** Halving a field's size
  halves the memory a loop over it must pull through the cache.
- **Split components by use.** Fields that systems read together belong in
  one component; a field that only one rare system needs belongs in its own,
  so the common loops do not carry it.
- **Prefer a query term to `e[C]` inside loops** where the choice exists.
- **Toggle state with a field, not a tag, when it flips often.** Adding and
  removing a tag moves the entity each time. Tags suit state that changes
  occasionally and that queries filter on.

### What a GPU system costs

A GPU does a great deal of arithmetic at once, but the work has to be handed
to it and the data has to be where the work is. Handing over a GPU block
costs about the same for a thousand entities as for a million. A transfer
costs in proportion to the bytes moved. An array that a GPU block names also
takes its size again in GPU memory, and a program with a GPU system spends a
fraction of a second starting the GPU before its first statement runs.

Three kinds of work are worth that:

- heavy arithmetic per entity;
- entity-against-entity work, a nested `every`, where the GPU's advantage
  grows with the number of entities;
- data that stays in GPU memory from tick to tick.

A light system whose components ordinary code also uses in every tick is
not: moving the data costs more than the arithmetic saves.

Measured on a discrete GPU beside a sixteen-core CPU:

- A GPU block costs about 0.02 ms each time it runs, whatever the number of
  entities up to a million, and each further block before ordinary code
  runs about 0.003 ms. A block with an operation that can fail costs about
  0.03 ms.
- A transfer costs about 0.04 to 0.06 ms per megabyte, an upload a little
  more than a download. Anything brought back costs a wait of about
  0.02 ms besides.
- One `e[C]` read and one write, one `spawn`, one `despawn` or one `add` of
  a tag a tick, on a table of a million entities that a GPU block keeps in
  GPU memory, adds 0.003 to 0.03 ms to the tick. An ordinary loop that
  reads two components over 64 tables of 100 entities brings back all 128
  arrays behind one wait: 0.15 ms a tick.
- Moving entities (`pos.x += vel.dx * Time.dt`, on two pairs of `Float32`)
  is faster on the GPU than on one CPU thread from roughly 200,000 entities
  when the data stays there: a million take 0.10 ms per tick on one CPU
  thread and 0.03 ms on the GPU. On the sixteen cores a million take
  0.02 ms, which is as fast as the GPU. When an ordinary system reads the
  result in every tick the GPU is slower at every number of entities
  measured, up to four million: a million then take 0.82 ms per tick,
  against 0.51 ms for the same two systems on one CPU thread and 0.44 ms
  on the sixteen cores, where the system that reads adds up a `Float` and
  stays on one.
- Gravity among 16,384 bodies, every body against every other, takes 0.84 ms
  per tick on the GPU, 354 ms on one CPU thread and 24 ms on the sixteen
  cores; among 65,536 bodies, 3.7 ms on the GPU.
- The same gravity as a strict GPU system takes 7.2 ms per tick on the GPU,
  573 ms on one CPU thread and 40 ms on the sixteen cores.

`nix run .#bench-gpu` measures these, and the other costs it lists, on the
machine it runs on; with `MIDNIGHT_THREADS=1` its CPU timings are those of
one thread. [What several cores cost](#what-several-cores-cost) has more
timings on all cores.

**Rows or the array.** Between two blocks that use a column, ordinary code
moves its rows one at a time until they would cost more than the array:
each row moved, and each of the two copies of a row moved inside GPU
memory, counts as 25,000 bytes, each wait that brings rows of the column
back as 400,000, and when the total would pass the size of the array in
that table, the array moves whole instead. So an array under 25,000 bytes
always moves whole, and a row comes back on its own only from an array of
at least 425,000 bytes. The numbers are fixed, not measured when the
program runs: a program moves the same things on every machine. The rows a
table gains count nothing: they are sent in one piece, however many.

What follows from this:

- **Read the plan.** Every unmarked line of `midnight plan` is a copy of
  whole arrays in every tick, and every `rows` download is a wait for the
  GPU. See [The transfer plan](#the-transfer-plan).
- **Split components by side.** A field that ordinary code needs in every
  tick belongs in a component of its own, so that only its array travels.
- **Look at a few entities with `e[C]`, at many with a query.** A query
  term brings back the whole array of every table it reaches; `e[C]` brings
  back one row, behind a wait of its own. So `e[C]` is the cheaper way to
  look at a few entities of a large table, and the query term the cheaper
  way to look at many.
- **Assign a component whole when you compute it.** A loop that overwrites
  a parameter, as [The transfer plan](#the-transfer-plan) defines it,
  needs nothing from the other side, whichever side runs it.
- **Keep operations that can fail out of blocks that run in every tick.**
  Reading the result back makes the program wait for the block. `Float`
  arithmetic cannot fail, and neither can a store into an `Int32` field, a
  store of a value the compiler knows fits the field, an index of a sheet
  that the compiler can bound within `-frames` to `frames - 1`, or an
  operation whose right-hand number the compiler knows: `/` or `%` by one
  that is not zero, `**` with an exponent that is not negative, `rand(n)`
  with a positive `n`. The compiler knows a literal, an `Int` constant made
  from literals and other such constants with `+`, `-`, `*`, `/`, `%` and
  `**`, a sheet's `frames`, `columns` and `rows`, `width` and `height` of
  an image it knows, and arithmetic on those. It does not know a resource
  field, a field of a struct constant, or a constant made by a call.
  A value fits a compact field, or a sheet's range, when the compiler can
  bound it: from literals and known constants, the compact fields it reads,
  and `+`, `-`, `*`, `/` by a positive number, `%` by a number of one sign,
  `clamp`, `min`, `max`, `abs`, unary `-`, `rand(n)` and a conditional's
  two values, when no step can wrap. `(c.small + 1).clamp(-128, 127)` and
  `(c.wide + 1) % 65536` fit, and `i % SHEET.frames` is always in range for
  a sheet (since `%` takes the sign of the divisor); `c.small + 1` does not,
  and the value of a local variable is not followed: write the bounded
  expression directly inside the brackets or store.
- **Leave small worlds on the CPU.** For a light system on few entities, the
  fixed cost of a block is more than the loop it replaces.
- **A nested `every` reads a copy** of the arrays it names, made in GPU memory
  when their contents have changed. No copy is needed when the query matches
  one table and the block does not write that component. When it matches
  several tables and the component's size is not a multiple of 4 bytes, the
  copy is put together in CPU memory instead.
- **GPU trigonometry needs no extra storage-buffer binding.** `Math.sin`,
  `Math.cos`, `Math.tan` and `Math.atan2` run as pure 32-bit integer
  arithmetic with no lookup tables and no branch divergence.

### What several cores cost

A loop that is split finishes sooner by about the number of cores it uses,
as long as the work is arithmetic and not waiting for memory. Splitting has
a price of its own: the pieces have to be handed to threads, which takes a
few microseconds, and more when the threads have been idle for a while. So
a loop is split only when it has enough work to pay for that.

**How a loop is divided.** The compiler gives every independent `every` and
every GPU block a **weight**, an estimate of the work of one run, in
operations:

- 1 for an arithmetic operation, a comparison, `&&`, `||`, `!`, a read of
  a field of a component or a struct, a store into anything but a whole
  variable, `has?`, `alive?`, the simple methods of numbers (`abs`,
  `min`, `max`, `clamp`, `floor`, `ceil`, `round`, `to_i`, `nan?`),
  indexing a sheet (besides its index), a sheet's `first` or `last`, a
  mirror (`.flip_x`, `.flip_y`) or quarter turn (`.turn_cw`, `.turn_ccw`,
  `.turn_180`), and `width` or `height` of an image value;
- nothing for reading a variable, a constant, a resource field, a field
  of `Time`, or `width` or `height` of an image the compiler knows, and
  nothing for assigning a whole variable;
- 4 for `e[C]`, `World.count` and `Math.lerp`;
- 8 for `/`, `%`, `**` and other `Math` functions (including `Math.lerp_angle`,
  `Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2` in both ordinary and GPU
  code), and for `despawn`, `add`, `remove`, `emit` and a draw (upright or
  rotated shapes and images alike);
- for a branch, its condition and the heaviest of its arms;
- for a loop that is not a query, 8 times its body;
- for a call, the weight of the function, and 64 for one that recurses;
- for a nested `every`, the weight of its block times the rows its query
  has when the loop begins, wherever in the block it stands. In a GPU block
  those are the rows of the snapshot.

A weight is never less than 1. A GPU block is weighed in the same way, on
the form it is compiled to for the CPU, so its numbers differ a little:
every field of its own row that it reads or assigns counts once for the
run, and an `Int` `/` or `%`, or a sheet index that can fail, counts what
its check costs. The
**work** of a loop is its rows times its weight; sums and products stop at
2 ** 62. Each time a loop runs:

- A piece has as many rows as 25,000 divided by the weight, and at least
  one. The rows of a query are numbered through its tables in visiting
  order, and a piece may cross from one table into the next.
- The loop is split when its work is at least 800,000, it has two rows or
  more and the program has more than one thread.
- One thread takes part for every 200,000 of work: at least two, and at
  most the number of threads and the number of pieces.

The `move` of [Several cores](#several-cores) has a weight of 10: its
pieces are 2,500 rows, and it is split from 80,000 rows. A loop of
thirty-one runs that each visit a million rows of a nested `every` is split
too, into thirty-one pieces. These numbers are fixed, not measured when the
program runs: a program makes the same pieces on every machine.

Measured on a sixteen-core CPU, per tick:

| Loop                                                           | One thread | Sixteen cores |
| -------------------------------------------------------------- | ---------- | ------------- |
| Gravity among 16,384 bodies, a GPU block on the CPU            | 354 ms     | 23.9 ms       |
| The same as a strict GPU system                                | 573 ms     | 39.9 ms       |
| 100,000 entities that each look at 64 others, a nested `every`  | 1.25 ms    | 0.085 ms      |
| `move`, an ordinary `every` over a million entities             | 0.287 ms   | 0.030 ms      |
| The same `move` as a GPU block on the CPU                      | 0.103 ms   | 0.019 ms      |
| A million entities age and a thousand of them are despawned    | 0.25 ms    | 0.066 ms      |
| `move` over 6,400 entities in 64 tables, which is not split    | 0.0020 ms  | 0.0020 ms     |

A discrete GPU takes 0.84 ms for the gravity of the first row.
`nix run .#bench-cores` measures these on the machine it runs on.

What follows from this:

- **Read `midnight loops`.** A `one core` line on a loop over many
  entities names the one thing to move out of it.
- **Keep the loop that computes apart from the loop that reports.** A
  `puts`, a `Float` total or a draw from `rand` keeps a whole loop on one
  core; in a second, small loop it costs nothing.
- **Count with `Int`.** A count or a whole-number total into a resource is
  free on several cores; a `Float` total is not.
- **Random numbers per entity belong in a GPU system**, whose `rand` is
  made for runs that happen at once.
- **Read what you do not write.** A loop that reads other entities'
  `Position` and assigns its own `Velocity` is independent. One that reads
  and assigns `Position` is not: split the component, or compute into a
  second component and copy.
- **Queued changes are applied by one thread.** What a split loop queues
  is applied when it ends, one change after another. The loop over a
  million entities in the table above takes 0.023 ms on sixteen cores when
  nothing expires; despawning a thousand adds about 0.04 ms, so the tick
  is 4 times as fast as on one thread, not 10. With a hundred it is 7
  times as fast.
- **Cores do not help a loop that waits for memory.** A light loop over
  arrays larger than the processor's cache runs at the speed of memory on
  one core, and on sixteen.
- **A GPU is still far ahead where it applies.** Gravity among 16,384
  bodies on sixteen cores takes about 30 times as long as on a discrete GPU.

### What a draw costs

- A draw of a shape or an image in ordinary code (upright or rotated) appends
  32 bytes to the frame's list, and a tapered line with a gradient or a
  triangle with a gradient appends 64. A window that is shown sends the list
  to the device once a frame, after its render systems have run.
- Each draw statement of a GPU block has a record of 32 bytes among every
  run's records, used or not, and a tapered line with a gradient or a
  triangle with a gradient has 64: a block with three draws keeps 96 bytes
  for each entity. On a device they are written there and nothing travels.
- A draw of text in ordinary code appends 32 bytes and the bytes of its
  string to the frame's list.
- A circle and an upright rectangle cost the device a test for every pixel
  of the smallest upright rectangle that holds them, made one pixel larger,
  covered or not. A line, a tapered line, an ellipse, a rotated rectangle, a
  rotated image and a triangle cost a test for every pixel of a
  quadrilateral around them, at most 1.5 pixels wider on every side than
  their own box: the box along a line, an ellipse's or a rotated shape's
  turned box, a triangle's box along its longest edge. A 400-pixel branch
  at 45 degrees, 12 pixels wide, tests about 6,000 pixels.
- A gradient adds, for each pixel it covers, the integer interpolation and
  the dither, and `Gradient.out`, and `down` and `out` on a line, a
  correctly rounded square root or division done in integers. A rectangle
  that fills the sky with a gradient is that work for every pixel of the
  frame.
- A layer with light costs, once a frame, a clear of the light target, its
  light draws (the same shapes, adding into pixels of 8 bytes), a copy of
  the viewport and the composite over it. Under `Filter::Pixel` and
  `Filter::Smooth` a light draw computes its coverage under the strict
  rules, with a correctly rounded square root or division done in integers
  for each pixel it tests where a shape laid over uses one plain operation.
  A program with light keeps 12 bytes for each pixel of the frame from the
  first frame that has light (8 for the light target, 4 for the copy):
  24 MiB at 1920 by 1080, 768 MiB at 8192 by 8192. A program without light
  keeps nothing and does nothing for it. Since the blend is part of a
  draw's state, a light system between two systems of the same layer,
  camera and filter adds the uploads of the spans it splits.
- An upright image costs the device a test for every pixel of the image's
  rectangle, made one pixel larger, and one texel read for each pixel
  covered. Quarter turns on an image have zero extra rendering cost over
  upright images. Which images a frame draws, and in what order, costs
  nothing: every draw of a frame is in one pass whatever its image.
- A rotated `Draw.rect` or `Draw.image` stays 32 bytes per record (weight 8
  plus its arguments). The vertex shader computes `sin` and `cos` once per
  draw and passes them flat to the fragment shader, which inverse-rotates
  each tested pixel center, over the turned quadrilateral above.
- When a frame is rendered, the CPU writes 32 bytes for each character of
  a text that shows a glyph, and the device tests every pixel of each such
  character's cell, made one pixel larger, as for a small rectangle.
- A headless window makes no picture until a frame is captured. A window
  that is hidden makes none.
- A frame is handed to the device once its render systems have run. The
  ordinary code of the next tick and of the next frame's render systems
  runs while the device draws it, and the next frame is not handed over
  until the device has finished the one before, so a program whose frames
  take the device longer than a tick runs slow, as one whose systems do. `World.tick` returns without waiting for its own
  frame: a program that times its ticks with `clock` does not measure it.

Measured beside a sixteen-core CPU, what a frame of 1920 by 1080 pixels
with shapes of about 16 by 16 pixels, the four kinds in turn, drawn by an
`every` of a `render system`, adds to a tick:

| Shapes    | Discrete GPU | Integrated GPU | `llvmpipe`, 32 threads |
| --------- | -------- | ----------------- | ---------------------- |
| none      | 0.15 ms  | 0.19 ms           | 0.86 ms                |
| 10,000    | 0.19 ms  | 1.4 ms            | 5.4 ms                 |
| 100,000   | 0.35 ms  | 11 ms             | 44 ms                  |
| 1,000,000 | 4.6 ms   | 107 ms            | 380 ms                 |

Making the list of a million draws takes the CPU about 2.6 ms of that
with its loop on every core, and about 1.6 ms on one thread; a tick that
makes no frame runs no render system and spends nothing on it. The same
shapes drawn by a `gpu render system` with four draw statements, one of
which each run reaches, cost the discrete GPU the same up to 100,000 and less
than half at a million (no list is made, and the records never travel
from the CPU), the integrated GPU about 15% more and `llvmpipe` 50% to 70% more:
the three records left unused are handed to the device too.

Text at 24 points, in lines of 40 characters of which 34 show a glyph,
drawn by a `render system`, adds to a tick:

| Characters | Discrete GPU | Integrated GPU | `llvmpipe`, 32 threads |
| ---------- | -------- | ----------------- | ---------------------- |
| none       | 0.15 ms  | 0.20 ms           | 0.87 ms                |
| 10,000     | 0.18 ms  | 1.8 ms            | 5.6 ms                 |
| 100,000    | 0.37 ms  | 16 ms             | 42 ms                  |

A glyph's cell at 24 points is 12 by 24 pixels, a little larger than the
shapes above. Copying the text into the list costs the CPU about 0.01 ms
a frame for 100,000 characters.

Opaque images of 16 by 16 pixels, drawn by an `every` of a
`render system`, add to a tick:

| Images                          | Discrete GPU | Integrated GPU | `llvmpipe`, 32 threads |
| ------------------------------- | -------- | ----------------- | ---------------------- |
| none                            | 0.15 ms  | 0.20 ms           | 0.87 ms                |
| 10,000                          | 0.21 ms  | 4.2 ms            | 7.1 ms                 |
| 100,000                         | 0.54 ms  | 39 ms             | 55 ms                  |
| 1,000,000                       | 4.8 ms   | 382 ms            | 411 ms                 |
| 10,000 over a 1920 by 1080 image | 0.22 ms  | 6.2 ms            | 8.6 ms                 |

Making the list of a million image draws takes the CPU about 1.8 ms of
that. Drawn by a `gpu render system` with one draw statement, a million
16 by 16 images take 3.2 ms on the discrete GPU (no list is made, and the
records never travel from the CPU) and the same as a `render system` on
the integrated GPU and `llvmpipe`.

Rotated 16 by 16 rectangles and rotated 16 by 16 opaque images (across a
range of angles), drawn by an `every` of a `render system`, add to a
tick:

| Rotated draws (16 by 16) | Discrete GPU | Integrated GPU | `llvmpipe`, 32 threads |
| ------------------------ | -------- | ----------------- | ---------------------- |
| 10,000 rectangles        | 0.19 ms  | 1.8 ms            | 6.5 ms                 |
| 100,000 rectangles       | 0.39 ms  | 15 ms             | 51 ms                  |
| 10,000 images            | 0.21 ms  | 5.4 ms            | 8.5 ms                 |
| 100,000 images           | 0.63 ms  | 51 ms             | 66 ms                  |

Ellipses, tapered lines and gradients of about 16 by 16 pixels, drawn by
an `every` of a `render system`, add to a tick, on the same three devices:

| Draws (about 16 by 16) | Discrete GPU | Integrated GPU | `llvmpipe` |
| --- | --- | --- | --- |
| 10,000 turned ellipses | 0.18 ms | 1.2 ms | 6.0 ms |
| 100,000 turned ellipses | 0.34 ms | 9.9 ms | 49 ms |
| 10,000 tapered lines | 0.18 ms | 1.3 ms | 5.5 ms |
| 100,000 tapered lines | 0.34 ms | 10 ms | 44 ms |
| 10,000 rectangles, `Gradient.down` | 0.22 ms | 8.1 ms | 9.6 ms |
| 100,000 rectangles, `Gradient.down` | 0.70 ms | 78 ms | 69 ms |
| 10,000 rectangles, `Gradient.out` | 0.23 ms | 9.8 ms | 11 ms |
| 100,000 rectangles, `Gradient.out` | 0.78 ms | 95 ms | 77 ms |
| 10,000 tapered lines, `Gradient.out` (64 bytes each) | 0.23 ms | 7.0 ms | 9.4 ms |
| 10,000 lines of 400 pixels at 45 degrees, 12 wide | 0.35 ms | 25 ms | 26 ms |

A pixel painted with a gradient costs the integrated GPU and `llvmpipe`
several times a pixel of a solid color: a gradient that fills a frame of
1920 by 1080 costs them about 6 ms. A million circles painted with
`Gradient.out` take 5.4 ms on the discrete GPU drawn by a
`gpu render system` and 6.2 ms by a `render system`, and about 920 ms and
560 ms on the other two either way. The 45-degree lines tested their
upright boxes before the oriented quadrilaterals, and took 2.0 ms, 268 ms
and 154 ms.

A layer of light, drawn by a system with `blend: Blend::Add` over a frame
of 1920 by 1080, beside the same draws laid over:

| Light (a layer of its own) | Discrete GPU | Integrated GPU | `llvmpipe` |
| --- | --- | --- | --- |
| 1,000 circles of radius 32, laid over, `Filter::Crisp` | 0.17 ms | 1.4 ms | 2.4 ms |
| the same as light, `Filter::Crisp` | 0.20 ms | 3.4 ms | 4.8 ms |
| 1,000 circles of radius 32, laid over, `Filter::Smooth` | 0.17 ms | 1.8 ms | 2.8 ms |
| the same as light, `Filter::Smooth` | 0.23 ms | 11 ms | 9.0 ms |
| one rectangle that fills the frame, laid over | 0.16 ms | 0.89 ms | 1.5 ms |
| the same as light | 0.20 ms | 4.0 ms | 5.3 ms |

The clear, the copy and the composite of a lit layer cost about 0.04 ms,
3 ms and 4 ms a frame on the three devices. With the strict coverage of
light draws under `Filter::Smooth`, the 1,000 light circles cost the
integrated GPU about six times what the same circles laid over cost, and
`llvmpipe` about three times.

`bench/draws.sh` measures these on the machine it runs on.

What follows from this:

- **Draw from the system that has the data.** A draw in an ordinary system
  of a component that a GPU system keeps in GPU memory brings the array
  back in every tick: `midnight plan` lists the download. The same draw in
  the GPU system moves nothing.
- **Keep the draw statements of a GPU block few.** Each costs 32 bytes for
  every entity, reached or not, and some devices spend time on a record
  that is not used.
- **Build a GPU block's colors from numbers the compiler can bound.** A
  `Color` built from a number it cannot bound is a store that can fail,
  and makes the block wait as any operation that can fail does: vary a
  color with `c.scale(f)`, `Color.lerp(a, b, t)` and `c.with_alpha(a)`,
  which never fail, `clamp` each number to 0 and 255, or read the color
  from a component, a constant or a resource field.
- **Paint with gradients, not with many draws.** One `Gradient.down`
  rectangle is a sky without bands, where stacked translucent rectangles
  band and cost a draw each; one `Gradient.out` circle in a light system
  is a glow without rings.
- **Give light a layer, and keep lit layers few.** Each lit layer costs a
  clear, a copy and a composite of the frame, whatever its light draws
  cover.
- **Keep sheet indexes in GPU blocks bounded.** Indexing a sheet with an
  index the compiler cannot bound is an operation that can fail and makes
  the block wait as any such operation does: write the bounded expression
  (such as `i % SHEET.frames`) directly inside the brackets.
- **Draw text from loops the CPU keeps.** A loop that draws text runs on
  one core, and labels for the entities of a component a GPU system keeps
  in GPU memory bring its array back every tick (see
  [Draws on several cores](#draws-on-several-cores)).
- **`draws` is for looking and for tests.** On a device it brings a GPU
  block's records back behind a wait, all of them for every page: a
  frame of 100,000 draws listed whole is 1,000 pages, and as many
  downloads of every record.

## Errors

**Compile-time errors** stop the build. Each one names the file, line and
column, shows the source line with the offending part marked, and where it
can, suggests a fix:

```
error: unknown component `Postion`
  --> move.12am:14:9
   |
14 |   every Postion, Velocity do |pos, vel|
   |         ^^^^^^^ did you mean `Position`?
```

`midnight tidy FILE` fixes mechanical parenthesis slips across `FILE` and its
`require`d files in place—removing empty `()` on zero-parameter `def` and
zero-argument calls, and single-line command parentheses on `puts`, `print`,
`emit` and command-position `spawn`—without disturbing comments, blank lines
or indentation. `--check` reports needed changes without modifying files.

The names other toolkits give colors, paint and light are errors that name
the form to write: `Color.mix`, `c.lighten`, `c.darken`, `c.fade`, `c * f`,
`c + d` and their kin name the [color helpers](#the-window);
`Gradient.linear`, `Gradient.radial`, `Gradient.up`, `Gradient.conic`,
`Gradient(…)` and their kin name the three constructors; `Draw.polygon`,
`Draw.curve`, `Draw.oval`, `Draw.capsule`, `Draw.gradient`, `Draw.glow`
and `Draw.blend` and their kin name a statement, a gradient or the `blend:`
clause; and `light:`, `additive:`, `blend_mode:`, `composite:` and `mode:`
clauses, `blend:` on a draw, and `Blend::Additive`, `Blend::Normal`,
`Blend::Multiply` and their kin name `blend:` and its two values.

**Runtime errors** print a message with the source location to standard error
and end the program with status 1:

```
battle.12am:41: runtime error: Entity(7v1) has no Health
```

The runtime errors are:

- reading or writing `e[C]` when the entity is dead or has no `C`,
- a list index out of range, or `pop`, `first` or `last` on an empty list,
- a sheet index out of range,
- integer division or modulo by zero,
- storing an `Int` that does not fit in a compact integer field or element,
- an `Int` raised to a negative power,
- `rand(n)` with `n <= 0`,
- `World.tick`, `World.run` or `Window.open` called while a tick is in
  progress, or from a function called inside the body of an `every`,
- `Window.open` while a window is open, with a width or height less than 1
  or more than 8192, or when no window can be shown,
- `ljust` or `rjust` given an empty padding string, whatever `n` is,
- an `Int` that does not fit in 32 bits where a GPU system reads it from a
  resource field or a constant.

The commands of `MIDNIGHT_DRIVE` stop a program with errors of their own,
which a [session](#a-session) refuses instead; see [Driving](#driving),
[Without a display](#without-a-display) and
[Commands for the keyboard and the mouse](#commands-for-the-keyboard-and-the-mouse).

In a GPU system an error is reported when the `every` it happened in ends,
and its message names no value; the last error in the list is reported
when the `every` begins. See
[Runtime errors in a GPU system](#runtime-errors-in-a-gpu-system).

A loop that runs on several cores stops with the error it stops with on
one thread: that of the earliest failing row in visiting order. See
[Several cores](#several-cores).

Drawing itself adds no runtime error: a shape or image of no size, an empty
image, a draw with a NaN among its numbers, or a rotated rectangle, ellipse
or image with a non-finite `angle` draws nothing, a gradient and a color
helper cannot fail, and a draw while no window is open is dropped. (Indexing a sheet out of range in a draw's argument is still a
runtime error.)

A program that runs out of memory stops with `midnight: out of memory`,
and so does one whose frame has text that would not fit in 2^32 - 1
bytes.

There are no exceptions to catch.

## Grammar

`NL` is a statement-ending newline. Keywords and punctuation are quoted.

```
program      = { item NL }
item         = declaration | require | constant | statement
require      = "require" STRING
constant     = CONST "=" expr

declaration  = struct | enum | component | tag | resource | event | def | system
struct       = "struct" TYPE NL { field NL | def NL } "end"
component    = "component" TYPE NL { field NL | def NL } "end"
resource     = "resource" TYPE NL { field NL } "end"
event        = "event" TYPE NL { field NL } "end"
enum         = "enum" TYPE NL { TYPE { "," TYPE } NL } "end"
tag          = "tag" TYPE
field        = IDENT ":" type [ "=" expr ]
def          = "def" (IDENT | OPERATOR) [ "(" param { "," param } ")" ]
               [ "->" type ] NL block "end"
param        = IDENT ":" type
system       = [ "strict" ] [ "gpu" ] [ "render" ] "system" IDENT { "," sys_clause } NL block "end"
sys_clause   = ("when" | "layer" | "camera" | "filter" | "blend") ":" expr
type         = TYPE | "[" type "]"

block        = { statement NL }
statement    = simple [ ("if" | "unless") expr ]
             | if | unless | case | while | until | loop | every | on
simple       = IDENT ":" type "=" command_expr
             | place ASSIGN_OP command_expr
             | "return" [ command_expr ] | "break" | "next"
             | "puts" [ expr { "," expr } ] | "print" expr { "," expr } | "emit" expr
             | command_expr
command_expr = "spawn" expr { "," expr } | expr

if           = "if" expr then block { "elsif" expr then block }
               [ "else" block ] "end"
unless       = "unless" expr then block [ "else" block ] "end"
case         = "case" expr NL { "when" expr { "," expr } then block }
               [ "else" block ] "end"
then         = NL | "then"
while        = "while" expr NL block "end"
until        = "until" expr NL block "end"
loop         = "loop" do_block
every        = "every" query do_block
on           = "on" TYPE do_block
query        = term { "," term } { "," filter }
term         = TYPE
filter       = ("with" | "without") ":" ( TYPE | "[" TYPE { "," TYPE } "]" )
do_block     = "do" [ "|" IDENT { "," IDENT } "|" ] NL block "end"

expr         = ternary
ternary      = or [ "?" expr ":" expr ]
or           = and { "||" and }
and          = equality { "&&" equality }
equality     = compare { ("==" | "!=") compare }
compare      = additive { ("<" | "<=" | ">" | ">=") additive }
additive     = multiply { ("+" | "-") multiply }
multiply     = unary { ("*" | "/" | "%") unary }
unary        = "-" unary | power
power        = not [ "**" unary ]
not          = "!" not | postfix
postfix      = primary { "." NAME [ "(" args ")" ] [ do_block ]
                       | "[" expr "]" | "::" TYPE }
primary      = INT | FLOAT | STRING | "true" | "false" | "self"
             | IDENT [ "(" args ")" ]
             | TYPE [ "(" [ args ] ")" ]
             | "spawn"
             | "[" [ expr { "," expr } ] "]"
             | "(" expr ")"
             | if | unless | case
args         = arg { "," arg }
arg          = [ IDENT ":" ] expr
place        = postfix
```

`IDENT` is a lowercase name, `TYPE` and `CONST` are capitalized names, and
`NAME` is any name, keywords included. `OPERATOR` is one of `+ - * / % -@`
and `ASSIGN_OP` is one of `= += -= *= /= %=`. A place that is a bare `IDENT`
not yet in scope creates the variable.
A `do_block` after a call is accepted only for the loop forms listed in this
document. A draw, `Draw.rect(…)` and the other six, is a `simple`
statement written in the form of a call, with its parentheses and every
positional argument by position, plus optional trailing named `angle:` (on
`Draw.rect`, `Draw.ellipse` and `Draw.image`), `end_width:` (on `Draw.line`) and `z:` (on all seven); it is not an expression. A call argument may also be
named `end:`, which no call takes. The `NL` after `do |…|`, and the one after the last statement of a
block, may be left out when the block goes on along the same line:
`xs.length.times do |i| xs[i] *= 2 end`.

## Not in 0.19

These are deliberately absent from this version: optional values and `nil`,
maps and sets, ranges and slices, string indexing, user-defined generics,
blocks as values, modules and namespaces, libraries found by name and shared
directories of files, exceptions, input (standard input, files, command-line
arguments), arithmetic at 32 bits outside GPU systems, inverse trigonometric
functions (`Math.asin`, `Math.acos`, `Math.atan`), `unless:` system guards,
grouped system guards, lifecycle transition hooks (`on_enter`, `on_exit`),
system ordering constraints, running several systems at the same time,
relationships between entities, and calling C libraries.

A window leaves these out: sound, models and fonts as assets;
more than one window at a time; closing, resizing, moving or renaming the
window from the program, full screen and an icon; refusing a close the
user asked for; user VSync or frame-rate cap knobs; explicit `World.render`
for manual loops; automatic `prev` tracking or mutable render-only state;
split-screen or sub-window viewports; and `Draw.clear`.

Drawing leaves these out: loading or making pictures while a program runs;
stretching an image to a separate width and height, custom rotation pivots
(`pivot:`, `origin:`), drawing a sub-rectangle chosen at the draw, tiling an
image over an area, nine-slice scaling, and mipmaps or MSAA;
image color effects other than multiplication (silhouettes, flashes, palette
swaps at the draw); sheets with margins, spacing or unequal cells, packed
atlases, paint-program files (Aseprite, Photoshop) and image formats other
than PNG; options of a declaration written by name; sheets as values, sheets
made of written pictures, animation constructs, tile maps, controlling when
pictures enter or leave memory, and a contact sheet or commands that show an
image in a window; fonts other than the
built-in one, fonts as values, and text whose characters differ in width;
a call that measures text, alignment, wrapping, rotated `Draw.text`, outlines
and shadows of text; characters outside the font drawn as themselves,
combining marks, right-to-left text and shaping; outlines, rounded
rectangles, arcs, polygons of more than three corners, curves and paths,
and joins without seams between separate shapes; a depth buffer or per-draw
`z:` inside a `gpu render system`; gradients with more than two stops, on
text or images, or placed in absolute coordinates; blend modes other than
over and add, light maps, shadows, bloom and blur, text and images in light
systems, and a `blend:` computed while the program runs; dithering of
anything but gradients and light; drawing into anything but the window's
frame, and keeping a frame's pixels for the next one; reading a frame's
pixels in a program, and commands that look at pixels; named options on
draws other than `angle:` (on `Draw.rect`, `Draw.ellipse` and
`Draw.image`), `end_width:` (on `Draw.line`) and `z:`; three dimensions;
code written in Midnight that runs for each pixel; and lines for draws in
`midnight plan`.

Driving leaves these out: interrupting a `tick N` that is running;
servicing a shown window while a session waits for a command; frames
sent over the pipe instead of written to a file; capturing a frame at
every tick by one command; changing the world from commands, commands
that wait for a condition, and looking at the world after a run-time
error; pending events, single fields, filters on values and the
built-in resources in `query` and `resource`.

The keyboard and the mouse leave these out: text input (characters, the
layout's names for keys, dead keys, input methods), key repeat and the
clipboard; lock states other than as keys going down and up; hiding or
changing the cursor, locking the pointer, motion that is not a change of
position, and grabbing the keyboard; double clicks as such, which a
program counts in ticks; touch, pens and controllers, and touch and pens
acting as a mouse; queries of the keyboard and the mouse in a GPU system;
and recording what a person does at the desktop as a file of commands.

A loop on several cores leaves these out: `Float` sums, strings and lists,
`spawn`, `rand` and output. A loop that has one of them runs on one core.

GPU systems leave these out: structural changes, events, output, strings,
lists, `e[C]`, `has?`, `alive?` and `World.count` inside one; collecting a
result across entities, such as a sum or a minimum, into a resource; spatial
structures, so a nested `every` visits every pair; `Math.exp`, `Math.log` and
`**` other than a square in a strict GPU system; a draw in a loop inside a
GPU block, in its nested `every` and in a function a GPU system calls;
`Draw.text`; and the use of more than one GPU.

## Specs

Each change to the language starts from a spec in [`specs/`](../specs/),
which says what the change is for, how it was tested and measured, and
where it ended up differing from its design. This document holds the
language as those specs left it.
