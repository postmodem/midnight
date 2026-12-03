# Midnight

**A compiled language for games and simulations.**

You write entities, components and systems. Midnight lays the data out as
a careful C programmer would, runs your loops on one core, on every core
or on the GPU, and tells you what it decided and why.

It is written mostly by AI agents and read by agents and people, so it
favors code that says exactly what it does, output that is the same on
every run, and errors that say how to fix them where they can.
[`docs/principles.md`](docs/principles.md) has the whole idea.

Source files end in `.12am`.

## A first look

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

```
Entity(0v1) is at (0.5, 1.0)
Entity(1v1) is at (5.0, 5.0)
Entity(0v1) is at (1.0, 2.0)
Entity(1v1) is at (5.0, 5.0)
Entity(0v1) is at (1.5, 3.0)
Entity(1v1) is at (5.0, 5.0)
```

Entities, components, systems, queries, resources and events are part of
the language, not a library, so the compiler sees all of them. That is
what lets it do the rest of this page.

## What it does

### Data laid out for you

Components live in contiguous arrays, with no per-object headers and
fields as small as you declare them.

The `move` system above compiles to a counted loop over two arrays, which
the C compiler vectorizes.

### Every core

A loop whose runs cannot affect one another, like `move`, runs on every
core of the machine. The compiler finds those loops itself; there is
nothing to annotate.

The program prints exactly what it prints on one thread, every time.
`midnight loops` says where each loop runs, and what keeps one on a
single core.

### The GPU

Mark a system `gpu` and its queries run as compute shaders over those
same arrays. Where there is no GPU, they run on the CPU with the same
meaning.

```ruby
component Body
  x: Float32
  y: Float32
  vx: Float32
  vy: Float32
end

gpu system drift
  every Body do |body|
    body.x += body.vx * Time.dt
    body.y += body.vy * Time.dt
  end
end
```

Data stays on the device between ticks unless the CPU needs it, and
`midnight plan` prints exactly what moves.

A GPU system agrees closely with its CPU run and with other GPUs, but not
to the last bit. Declare it `strict gpu system` and it gives the same bits
on every device and on the CPU, at a cost in speed. `Math.sin`, `Math.cos`,
`Math.tan` and `Math.atan2` are exact in both 64-bit ordinary code and
32-bit GPU systems, so they work in `strict gpu system` too.

### A window, shapes, text, images, keyboard and mouse

![Moths fluttering toward a glowing lantern in Midnight](docs/moths.gif)

`Window.open` shows a window (with optional `resizable: false`), `View` handles
logical scaling (`View.fit`, `View.integer`, `View.expand`), letterboxing, and
filtering (`Filter::Crisp`, `Filter::Pixel`, `Filter::Smooth`), and read-only
`render system`s draw each frame at the display's refresh rate—with optional
`when:`, `layer:`, `camera:` (`Camera2D`), `filter:` and `blend:` header
clauses and `Time.alpha` interpolation (`Math.lerp`, `Math.lerp_angle`). Seven
statements draw: five shapes (`Draw.rect`, `Draw.circle`, `Draw.ellipse`,
`Draw.line`, which tapers with `end_width:` into a branch with no seam, and
`Draw.triangle`), `Draw.text` in a built-in pixel font,
[monogram](https://datagoblin.itch.io/monogram), whose characters all have
one width so a score is centered with arithmetic, and `Draw.image` for PNG
images, sprite sheets (`Image`, `Sheet`) and small inline pictures declared
at the top level and checked when the program is built. Images support
mirrors and quarter turns (`.turn_cw`, `.turn_ccw`, `.turn_180`), `Draw.image`,
`Draw.rect` and `Draw.ellipse` accept an optional `angle:` in radians clockwise
around the center, and every `Draw.*` statement accepts an optional `z:` sort
key on the CPU. A shape can be painted with a `Gradient` instead of a `Color`
(a sky with no bands, a branch shaded round), exactly and dithered, and a
system with `blend: Blend::Add` adds light, so a sun glows without rings.
Shapes and images work in `gpu render system`s too (including `layer:`,
`camera:`, `filter:` and `blend:`), where nothing travels back to the CPU.

```ruby
render system show
  Draw.rect(0, 190, 320, 10, Color(40, 40, 60))
  every Ball do |ball|
    rx = Math.lerp(ball.prev_x, ball.x, Time.alpha)
    ry = Math.lerp(ball.prev_y, ball.y, Time.alpha)
    Draw.circle(rx, ry, 4, Color(255, 200, 0))
  end
  Draw.text(8, 8, "SCORE #{Score.points.to_s.rjust(5, "0")}", 24, Color(255, 255, 255))
end
```

The keyboard and the mouse are the built-in resources `Keyboard` and
`Mouse`, as they were when the tick began, with an event for each press
and release. Windows come from [SDL 3](https://libsdl.org) and are drawn
on the same device as GPU systems.

### Headless, and driven by commands

Any program with a window also runs with no display at all. A file of
commands steps any program a tick at a time and prints its entities and
resources between ticks; with a window it also gives it keys and clicks,
prints its frames as text and captures them as PNG files.

A driven program runs no tick a command did not let run, so the same
commands give the same output on every machine, and an agent can check a
game the way it checks any other program. A session holds a program
between commands sent one at a time from a shell: a wrong command is
refused and changes nothing, and a name that does not exist is answered
with those that do. The compiler and programs also write JSON lines,
for tools that read what they say.

## Try it

Everything runs through [Nix](https://nixos.org) with flakes enabled.
Nothing else needs to be installed, not even a C compiler.

```sh
# Programs that print
nix run . -- run examples/hello.12am
nix run . -- run examples/battle.12am
nix run . -- run --debug examples/life.12am
nix run . -- build examples/move.12am -o move && ./move

# What the compiler sees
nix run . -- check examples/bounce.12am
nix run . -- loops examples/bounce.12am
nix run . -- plan tests/plan/reader.12am
nix run . -- assets examples/moths.12am

# The GPU: gravity among bodies
nix run . -- run examples/nbody.12am

# Windows: 100,000 points moved and drawn on the GPU, a mode-gated spark
# fountain using `when:` guards, a window whose color follows the pointer,
# moths drawn toward a lamp following the mouse, cars drifting around a course
# with turned tiles and angled skid marks, a tree swaying in the wind under a
# glowing sun, and a game: catch falling stars with the arrow keys (Escape
# ends each)
nix run . -- run examples/flock.12am
nix run . -- run examples/sparks.12am
nix run . -- run examples/input.12am
nix run . -- run examples/moths.12am
nix run . -- run examples/drift.12am
nix run . -- run examples/tree.12am
nix run . -- run examples/catch.12am

# The same kind of program headless: each frame printed as the
# statements that drew it, and saved as shapes.png and shapes-cloud.png
MIDNIGHT_WINDOW=headless MIDNIGHT_DRIVE=examples/shapes.drive nix run . -- run examples/shapes.12am

# Any program, a tick at a time: its entities after two ticks
printf 'tick 2\nquery Position, Velocity\n' > look.drive
MIDNIGHT_DRIVE=look.drive nix run . -- run examples/move.12am

# The game held in a session: steer, look, capture a frame, stop
nix run . -- session start examples/catch.12am
nix run . -- drive 'key down ArrowLeft' 'tick 10' 'key up ArrowLeft'
nix run . -- drive 'query Star' 'resource Score' 'capture now.png'
nix run . -- session stop

# The same in JSON, and the compiler's errors in JSON
MIDNIGHT_DRIVE=look.drive nix run . -- run examples/move.12am --format json
nix run . -- check tests/fail/unknown_component_query_suggest.12am --format json
```

[`examples/`](examples/) has them all, each with its expected output.

## The compiler

```
midnight build FILE [-o OUT] [--debug]   compile to an executable
midnight run FILE [--debug]              compile to a temporary directory and run
midnight check FILE                      report errors without generating code
midnight tidy FILE [--check]             fix mechanical parenthesis slips in place
midnight plan FILE                       print the CPU-GPU transfers of one tick
midnight loops FILE                      print where each loop runs
midnight assets FILE [--write DIR [--scale N]]
                                         list declared images and sheets, or write them as PNGs
midnight emit-c FILE                     print the generated C
midnight emit-wgsl FILE                  print the shader of every GPU block
midnight session start FILE [--name NAME] [--debug] [--idle MINUTES]
                                         build FILE and hold it in a session
midnight session stop [NAME]             end a session
midnight session list                    list the sessions
midnight drive [--session NAME] COMMAND...
                                         send commands to a session, or with
                                         `-` each line of standard input
midnight --version | --help
```

`build`, `run`, `check`, `tidy`, `plan`, `loops`, `assets`, `session` and
`drive` take `--format json`, which writes their diagnostics and output as
JSON lines; [`docs/json.md`](docs/json.md) describes them.
[`docs/running.md`](docs/running.md#sessions) describes sessions.

`build` names the executable after the file, without its extension,
unless `-o` says otherwise. `run` exits with the program's status. The
compiler exits 0 on success, 1 when the program has errors and 2 on a
usage error.

Errors come with the source line and, where possible, a suggestion:

```
error: unknown component `Postion`
  --> move.12am:14:9
   |
14 |   every Postion, Velocity do |pos, vel|
   |         ^^^^^^^ did you mean `Position`?
```

The compiler is Rust with no dependencies beyond the standard library. It
emits C11, which a C compiler builds together with a small runtime, and a
WGSL shader for each loop of a GPU system, which runs through
[`wgpu-native`](https://github.com/gfx-rs/wgpu-native).

## Documentation

| Read this                                      | For                                                   |
| ---------------------------------------------- | ----------------------------------------------------- |
| [`docs/language.md`](docs/language.md)         | The language reference, with what each construct costs |
| [`docs/principles.md`](docs/principles.md)     | What Midnight is for, and how it is built             |
| [`docs/running.md`](docs/running.md)           | Choosing the device and threads; running headless and driven |
| [`docs/json.md`](docs/json.md)                 | The JSON lines of the compiler and of programs        |
| [`docs/building.md`](docs/building.md)         | Build modes, C flags, and what a program links against |
| [`docs/png.md`](docs/png.md)                   | How declared PNG files are read                       |
| [`docs/trig.md`](docs/trig.md)                 | Exact 64-bit and 32-bit trigonometry                  |
| [`docs/development.md`](docs/development.md)   | Working on Midnight: the repository and its tests     |
| [`docs/testing.md`](docs/testing.md)           | Detailed test suites, fixtures, and test modes        |
| [`bench/README.md`](bench/README.md)           | The benchmarks                                        |
| [`specs/`](specs/)                             | One spec per change, with its acceptance criteria and outcome |
| [`skills/midnight/`](skills/midnight/SKILL.md) | A short guide for agents that write and drive Midnight programs |

The guide is an Agent Skill: copy or link `skills/midnight/` into a project's
`.claude/skills/` or `.agents/skills/` (or globally into `~/.claude/skills/`
or `~/.gemini/config/skills/`), and an agent loads it when it works with
Midnight.

The evals measure how well agents work with Midnight from its
documentation and tools alone. They run only when a spec asks them a question, and its Outcome
says what they showed. [`evals/README.md`](evals/README.md) says how to
run them.

## Status

Midnight is at 0.19 and young. Until 1.0 a better syntax is worth a
breaking change, and every spec that changes the language raises the
minor version.

There is no sound or 3D yet, and no files or command-line arguments.
[Not in 0.19](docs/language.md#not-in-019) lists everything the language
leaves out.

It is tested on `x86_64-linux`: GPU systems on an NVIDIA device, on an AMD
iGPU through Mesa's RADV and on Mesa's software Vulkan, and the window on
Wayland. The flake also offers `aarch64-linux`, `x86_64-darwin` and
`aarch64-darwin`, which evaluate but have not been run.

## License

MIT. See [`LICENSE`](LICENSE).
