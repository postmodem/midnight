//! The typed program: what the checker produces and the only thing a
//! backend reads.
//!
//! Everything here is resolved. Names are ids, every expression carries its
//! type, every implicit conversion is an explicit node, omitted constructor
//! fields are filled in with their defaults, and syntax that is shorthand
//! for something else has been rewritten:
//!
//! | Source                                 | Here                                   |
//! | -------------------------------------- | -------------------------------------- |
//! | `unless`, `until`, modifiers, `c ? a : b` | [`ExprKind::If`], [`StmtKind::While`] with [`UnOp::Not`] |
//! | `loop do`                              | `While` with a `true` condition        |
//! | `case`                                 | a hidden local holding the subject, then a chain of `If` |
//! | `"a#{b}c"`                             | [`ExprKind::Concat`] of strings, non-strings wrapped in [`Builtin::ToS`] |
//! | `a + b` on a struct with `def +`       | [`ExprKind::Call`]                     |
//! | a field or method of `self` used bare  | a [`PlaceKind::Field`] of the `self` local, or a `Call` |
//! | `Math::PI`, `Math::E`                  | [`ExprKind::Float`]                    |
//! | `spawn Health` with all defaults       | a [`ComponentInit`] with a `Construct` |
//!
//! # Types of expressions and of storage
//!
//! The type of an [`Expr`] is a *value type*: never [`Type::Compact`].
//! Compact types appear only as the declared type of a field
//! ([`Field::ty`]) or as the element of a list type, and in [`Place::ty`],
//! which is the type of the storage the place names. Reading a compact
//! place gives `Int` or `Float`; a backend converts on load and on store.
//! A store of an `Int` into a compact integer place is range-checked at run
//! time (the checker has already rejected constants that can't fit).
//!
//! Wherever a value is stored into something with a declared type (a field
//! in `Construct`, an element in `ListLit`, the value of `Assign`, an
//! argument, a returned value) its expression has the value type of the
//! destination: an `Int` going into a `Float` is wrapped in
//! [`ExprKind::IntToFloat`] by the checker.
//!
//! # Ownership, for backends
//!
//! Strings and lists are reference counted. The checker says nothing about
//! counts; the tree only fixes evaluation order (left to right, the
//! right-hand side of an assignment before the place is written) and which
//! locals belong to which block: a local lives from its `Let` (or from the
//! loop that binds it) to the end of the enclosing [`Block`].
//!
//! # Effects, for backends
//!
//! The checker's last pass works out what code does to the world, and
//! leaves four things here:
//!
//! - every [`Query`] has an [`id`](Query::id), unique in the program;
//! - every function has a [`Summary`] in [`Program::summaries`]: what it
//!   does, directly or through the functions it calls;
//! - every [`StmtKind::Every`] has a [`Run`]: where the loop runs, as
//!   "Several cores" in the reference defines it. For a loop that can be
//!   split across the cores it carries what a backend needs to split it
//!   ([`Cores`]); for one that can't, the first thing in its block that
//!   keeps it on one core ([`Reason`]);
//! - [`Program::capabilities`] records which runtime parts the program uses
//!   (GPU systems, split loops, window, drawing, text).

use crate::source::Span;

macro_rules! id {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
            pub struct $name(pub usize);
        )*
    };
}

id! {
    /// Index into [`Program::records`].
    RecordId,
    /// Index into [`Program::enums`].
    EnumId,
    /// Index into [`Program::components`]. Also the component's id at run time.
    ComponentId,
    /// Index into [`Program::resources`].
    ResourceId,
    /// Index into [`Program::events`]. Also the event's id at run time.
    EventId,
    /// Index into [`Program::consts`].
    ConstId,
    /// Index into [`Program::funcs`].
    FuncId,
    /// Index into the `locals` of the enclosing [`Body`].
    LocalId,
    /// The number of a [`Query`]: of one `each` or one `World.count(…)`
    /// in the source. Counted from 0 through the functions, then the
    /// systems, then the top level, each in source order.
    QueryId,
    /// Index into [`Program::images`]. At run time declarations are numbered
    /// from 1 (`id.0 + 1`), with 0 reserved for the empty image `Image()`.
    ImageId,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    /// No value: a statement used as an expression, or a function that
    /// returns nothing.
    Void,
    Int,
    Float,
    Bool,
    String,
    Entity,
    /// A picture value: a declared image, a frame of a sheet, either mirrored,
    /// or the empty image `Image()`.
    Image,
    /// Storage only. See the module documentation.
    Compact(Compact),
    /// The element is a storage type and may be compact.
    List(Box<Type>),
    /// A struct, a component with fields, or an event.
    Record(RecordId),
    Enum(EnumId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Compact {
    Float32,
    Int8,
    Int16,
    Int32,
    UInt8,
    UInt16,
    UInt32,
}

impl Compact {
    pub fn name(self) -> &'static str {
        match self {
            Compact::Float32 => "Float32",
            Compact::Int8 => "Int8",
            Compact::Int16 => "Int16",
            Compact::Int32 => "Int32",
            Compact::UInt8 => "UInt8",
            Compact::UInt16 => "UInt16",
            Compact::UInt32 => "UInt32",
        }
    }

    /// Smallest and largest `Int` a compact integer type holds.
    /// `None` for `Float32`.
    pub fn int_range(self) -> Option<(i64, i64)> {
        match self {
            Compact::Float32 => None,
            Compact::Int8 => Some((i8::MIN as i64, i8::MAX as i64)),
            Compact::Int16 => Some((i16::MIN as i64, i16::MAX as i64)),
            Compact::Int32 => Some((i32::MIN as i64, i32::MAX as i64)),
            Compact::UInt8 => Some((0, u8::MAX as i64)),
            Compact::UInt16 => Some((0, u16::MAX as i64)),
            Compact::UInt32 => Some((0, u32::MAX as i64)),
        }
    }
}

impl Type {
    /// The type a read of this storage type gives: `Float` for `Float32`,
    /// `Int` for the compact integers, the type itself otherwise.
    pub fn value_type(&self) -> Type {
        match self {
            Type::Compact(Compact::Float32) => Type::Float,
            Type::Compact(_) => Type::Int,
            other => other.clone(),
        }
    }
}

pub struct Program {
    pub records: Vec<Record>,
    pub enums: Vec<Enum>,
    /// Components and tags, in source order.
    pub components: Vec<Component>,
    /// Resources, the built-in `Window` among them in a program with a
    /// window. The built-in `Time` is not listed; see [`PlaceKind::Time`].
    pub resources: Vec<Resource>,
    pub events: Vec<Event>,
    /// In definition order. A constant's `init` may read earlier constants.
    pub consts: Vec<Const>,
    /// Functions and methods.
    pub funcs: Vec<Func>,
    /// One per function, in the order of `funcs`.
    pub summaries: Vec<Summary>,
    /// In the order `World.tick` runs them.
    pub systems: Vec<System>,
    /// The top-level statements, in order.
    pub main: Body,
    /// Set when the program has a window: when it names `Window`, `View`,
    /// `WindowResized`, `WindowClosed`, `Keyboard`, `Mouse`, `Draw` or one
    /// of the events of the keyboard, the mouse and the focus.
    pub window: Option<Window>,
    /// Set when the program names the built-in `Camera2D` value struct.
    pub camera2d: Option<RecordId>,
    /// Set when the program names the built-in `Gradient` value struct,
    /// whose fields are the first color, the second and the direction
    /// (0 down, 1 right, 2 out).
    pub gradient: Option<RecordId>,
    /// Declared images and sheets, in declaration order (files in the order
    /// loaded). At run time they are numbered from 1 (`id.0 + 1`).
    pub images: Vec<ImageDecl>,
    /// What runtime parts the program uses, computed once after checking.
    pub capabilities: Capabilities,
}

/// Whether an image declaration is a single picture or a sheet of frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Image,
    Sheet,
}

/// One top-level `Image(…)` or `Sheet(…)` declaration.
#[derive(Clone, Debug)]
pub struct ImageDecl {
    /// The constant's name (what `draws`, `to_s` and `midnight assets` print).
    pub name: String,
    /// Where the constant is declared (its name's span, for `FILE:LINE`).
    pub span: Span,
    /// Single image or sheet.
    pub kind: ImageKind,
    /// Path as written in source, or `None` for a written picture.
    pub path: Option<String>,
    /// Full image width in texels (1..=8192).
    pub width: u32,
    /// Full image height in texels (1..=8192).
    pub height: u32,
    /// Width of one frame in texels (`width` for a single image).
    pub cell_width: u32,
    /// Height of one frame in texels (`height` for a single image).
    pub cell_height: u32,
    /// Frames per row (`1` for a single image).
    pub columns: u32,
    /// Total frames (`columns * rows`; `1` for a single image).
    pub frames: u32,
    /// Starting texel index in the concatenated texel buffer (`midnight_images.bin`).
    pub offset: u32,
    /// Decoded RGBA8 texels, rows from top (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

/// Which runtime capabilities a typed program uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// The program declares at least one GPU system.
    pub gpu: bool,
    /// The program declares at least one render system.
    pub render_systems: bool,
    /// Any render system (or function it reaches) reads `Time.alpha`.
    pub render_uses_alpha: bool,
    /// The program has a loop that can be split across threads: a GPU
    /// system or an independent `every`.
    pub threads: bool,
    /// The program has a window.
    pub window: bool,
    /// The program has at least one `Draw.*` statement.
    pub draws: bool,
    /// The program has at least one `Draw.text` statement.
    pub text: bool,
    /// The program has at least one `Draw.image` statement.
    pub images: bool,
    /// A draw's color is a `Gradient`.
    pub gradients: bool,
    /// A render system's `blend:` is `Blend::Add`.
    pub light: bool,
    /// Ordinary C code (constants, resources, functions, non-GPU systems or
    /// top-level code) calls `Math.sin`, `Math.cos`, `Math.tan` or
    /// `Math.atan2`.
    pub ordinary_trig: bool,
}

impl Capabilities {
    /// Computes the program's capabilities in one walk over its bodies.
    pub fn of(program: &Program) -> Capabilities {
        let gpu = program.systems.iter().any(|system| system.gpu);
        let render_systems = program.systems.iter().any(|system| system.render);
        let mut render_uses_alpha = false;
        let mut check_alpha = |node: visit::Node<'_>| match node {
            visit::Node::Place(
                Place {
                    kind: PlaceKind::Time(TimeField::Alpha),
                    ..
                },
                _,
            ) => render_uses_alpha = true,
            visit::Node::Expr(Expr {
                kind: ExprKind::Call { func, .. },
                ..
            })
            | visit::Node::Stmt(Stmt {
                kind:
                    StmtKind::CompoundAssign {
                        op: CompoundOp::Method(func),
                        ..
                    },
                ..
            }) if program.summaries.get(func.0).is_some_and(|summary| {
                summary
                    .effects
                    .iter()
                    .any(|e| e.kind == EffectKind::AlphaRead)
            }) =>
            {
                render_uses_alpha = true;
            }
            _ => {}
        };
        for system in &program.systems {
            if !system.render {
                continue;
            }
            for (_, body) in system.header_bodies() {
                visit::block(&body.block, &mut check_alpha);
            }
            visit::block(&system.body.block, &mut check_alpha);
        }
        let mut caps = Capabilities {
            gpu,
            render_systems,
            render_uses_alpha,
            threads: gpu,
            window: program.window.is_some(),
            draws: false,
            text: false,
            images: false,
            gradients: false,
            light: program
                .systems
                .iter()
                .any(|system| system.render && system.adds_light()),
            ordinary_trig: false,
        };
        visit::program(program, &mut |node| {
            if let visit::Node::Stmt(stmt) = node {
                match &stmt.kind {
                    StmtKind::Every {
                        run: Run::Cores(_), ..
                    } => caps.threads = true,
                    StmtKind::Draw { shape, args, .. } => {
                        caps.draws = true;
                        if program.gradient.is_some_and(|id| {
                            args.last()
                                .is_some_and(|color| color.ty == Type::Record(id))
                        }) {
                            caps.gradients = true;
                        }
                        if *shape == Shape::Text {
                            caps.text = true;
                        }
                        if *shape == Shape::Image {
                            caps.images = true;
                        }
                    }
                    _ => {}
                }
            }
        });
        let mut check_trig = |node: visit::Node<'_>| {
            if let visit::Node::Expr(expr) = node
                && matches!(
                    expr.kind,
                    ExprKind::Builtin {
                        op: Builtin::Sin
                            | Builtin::Cos
                            | Builtin::Tan
                            | Builtin::Atan2
                            | Builtin::Camera2DWorldX
                            | Builtin::Camera2DWorldY
                            | Builtin::Camera2DViewX
                            | Builtin::Camera2DViewY,
                        ..
                    }
                )
            {
                caps.ordinary_trig = true;
            }
        };
        for constant in &program.consts {
            visit::expr(&constant.init, &mut check_trig);
        }
        for resource in &program.resources {
            for field in &resource.fields {
                visit::expr(&field.init, &mut check_trig);
            }
        }
        for func in &program.funcs {
            visit::block(&func.body.block, &mut check_trig);
        }
        for system in &program.systems {
            for (_, body) in system.header_bodies() {
                visit::block(&body.block, &mut check_trig);
            }
            if !system.gpu {
                visit::block(&system.body.block, &mut check_trig);
            }
        }
        visit::block(&program.main.block, &mut check_trig);
        caps
    }
}

/// The built-in declarations of a program with a window. They are
/// ordinary declarations of `enums`, `records`, `resources` and `events`,
/// and a backend handles them as it handles any other; it also hands the
/// two resources and the eight events to the runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// `Window`. Its fields, in order: `width`, `height`, `pixel_width`,
    /// `pixel_height` (`Int`), `background` (`Color`), `open` (`Bool`,
    /// which `Window.open?` reads), `focused` (`Bool`, which
    /// `Window.focused?` reads), and `resizable` (`Bool`, which
    /// `Window.resizable?` reads). The program assigns only `background`;
    /// the runtime assigns the others when a tick begins and in
    /// [`StmtKind::WindowOpen`].
    pub resource: ResourceId,
    /// `View`. Its fields, in order: `width`, `height`, `scale` (`Float`),
    /// `letterbox` (`Color`), and `filter` (`Filter`). The program assigns
    /// `letterbox` and `filter`; the runtime assigns the rest.
    pub view: ResourceId,
    /// The struct `Color`: `r`, `g`, `b`, `a`, each a `UInt8`.
    pub color: RecordId,
    /// The enum `Filter`: `Crisp`, `Pixel`, `Smooth`.
    pub filter: EnumId,
    /// `WindowResized`: `width`, `height`, `pixel_width`, `pixel_height`.
    pub resized: EventId,
    /// `WindowClosed`, with no fields.
    pub closed: EventId,
    /// `Mouse`. Its fields, in order: `x`, `y`, `wheel_x`, `wheel_y`
    /// (`Float`) and `inside` (`Bool`, which `Mouse.inside?` reads). The
    /// runtime assigns them when a tick begins; the program assigns none.
    pub mouse: ResourceId,
    /// The enums `Key` and `MouseButton`.
    pub key: EnumId,
    pub button: EnumId,
    /// `KeyPressed` and `KeyReleased`: `key`.
    pub key_pressed: EventId,
    pub key_released: EventId,
    /// `MousePressed` and `MouseReleased`: `button`, `x`, `y`.
    pub mouse_pressed: EventId,
    pub mouse_released: EventId,
    /// `WindowFocused` and `WindowUnfocused`, with no fields.
    pub focused: EventId,
    pub unfocused: EventId,
}

/// Which logical scaling statement of `View` was called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Fit,
    Integer,
    Expand,
}

impl ViewMode {
    pub fn name(self) -> &'static str {
        match self {
            ViewMode::Fit => "View.fit",
            ViewMode::Integer => "View.integer",
            ViewMode::Expand => "View.expand",
        }
    }

    pub fn deed(self) -> Deed {
        match self {
            ViewMode::Fit => Deed::ViewFit,
            ViewMode::Integer => Deed::ViewInteger,
            ViewMode::Expand => Deed::ViewExpand,
        }
    }
}

/// `Keyboard.down?(key)` and the other queries of the keyboard and the
/// mouse. They answer from what the runtime set when the tick began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputQuery {
    KeyDown,
    KeyPressed,
    KeyReleased,
    ButtonDown,
    ButtonPressed,
    ButtonReleased,
}

impl InputQuery {
    /// The query as the source writes it.
    pub fn name(self) -> &'static str {
        match self {
            InputQuery::KeyDown => "Keyboard.down?",
            InputQuery::KeyPressed => "Keyboard.pressed?",
            InputQuery::KeyReleased => "Keyboard.released?",
            InputQuery::ButtonDown => "Mouse.down?",
            InputQuery::ButtonPressed => "Mouse.pressed?",
            InputQuery::ButtonReleased => "Mouse.released?",
        }
    }
}

/// A struct, a component with fields, or an event: a value with named
/// fields. Records never contain themselves by value (only through a list).
#[derive(Clone, Debug)]
pub struct Record {
    pub name: String,
    /// What the record was declared as. No backend reads it yet.
    #[allow(dead_code)]
    pub kind: RecordKind,
    /// In source order, which is the order of construction and of `to_s`.
    /// An event may have none.
    pub fields: Vec<Field>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    Struct,
    Component(ComponentId),
    Event(EventId),
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    /// A storage type.
    pub ty: Type,
}

#[derive(Clone, Debug)]
pub struct Enum {
    pub name: String,
    /// At least one. The first is the all-zero value.
    pub variants: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Component {
    pub name: String,
    /// `None` for a tag.
    pub record: Option<RecordId>,
}

#[derive(Clone, Debug)]
pub struct Resource {
    pub name: String,
    pub fields: Vec<ResourceField>,
}

#[derive(Clone, Debug)]
pub struct ResourceField {
    pub name: String,
    /// A storage type.
    pub ty: Type,
    /// The default, a constant expression. Evaluated once at program start,
    /// after every constant.
    pub init: Expr,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub name: String,
    pub record: RecordId,
}

#[derive(Clone, Debug)]
pub struct Const {
    pub name: String,
    pub ty: Type,
    /// A constant expression: no locals, no calls to user functions, no
    /// access to the world. Evaluated once at program start, in order.
    pub init: Expr,
}

/// Code with its local variables: a function, a system or the top level.
#[derive(Clone, Debug)]
pub struct Body {
    pub locals: Vec<Local>,
    pub block: Block,
}

#[derive(Clone, Debug)]
pub struct Local {
    /// The source name. Hidden locals made by the checker have names that
    /// start with `$`. Names are not unique within a body.
    pub name: String,
    /// A value type. For a `View`, the component's record.
    pub ty: Type,
    pub kind: LocalKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
    /// An ordinary variable, created by `Let` or bound by a loop.
    Var,
    /// A function or method parameter, `self` included. Never assigned.
    Param,
    /// A component parameter of a query `each`: not a copy but the
    /// entity's component itself, for the current row.
    View,
}

#[derive(Clone, Debug)]
pub struct Func {
    /// The source name: `clamp`, `alive?`, `+`, `-@`.
    pub name: String,
    /// For a method, the record it belongs to. `params[0]` is then `self`.
    pub owner: Option<RecordId>,
    /// Locals of `body` of kind `Param`, in order.
    pub params: Vec<LocalId>,
    /// `Void` when the function returns nothing.
    pub ret: Type,
    /// When `ret` is not `Void`, every path through the block ends in a
    /// `Return` with a value or in the block's `value`.
    pub body: Body,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemClauseKind {
    When,
    Layer,
    Camera,
    Filter,
    /// `blend:`: a constant, held in [`System::blend`]. It has no body and
    /// is never in [`System::clause_order`].
    Blend,
}

impl SystemClauseKind {
    pub fn name(self) -> &'static str {
        match self {
            SystemClauseKind::When => "when",
            SystemClauseKind::Layer => "layer",
            SystemClauseKind::Camera => "camera",
            SystemClauseKind::Filter => "filter",
            SystemClauseKind::Blend => "blend",
        }
    }
}

/// How a render system's draws reach the frame: the variants of the
/// built-in `enum Blend`, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Laid over what is under them, in painter's order.
    Over,
    /// Light: added in linear light, laid onto the frame at the end of the
    /// layer.
    Add,
}

#[derive(Clone, Debug)]
pub struct System {
    pub name: String,
    /// Declared `gpu system` or `gpu render system`. The statements of the
    /// body are then all `Every`, and the checker has applied the rules for
    /// GPU systems.
    pub gpu: bool,
    /// Declared `strict gpu system` or `strict gpu render system`: its `Float`
    /// arithmetic gives the same bits on every device and on the CPU. Never
    /// set without `gpu`.
    pub strict: bool,
    /// Declared `render system`, `gpu render system` or `strict gpu render
    /// system`. Runs during the render phase and is strictly read-only.
    pub render: bool,
    /// Optional `when:` guard, evaluated on the CPU in 64-bit ordinary Midnight
    /// before the system runs. Its block always has a `Bool` tail value.
    pub guard: Option<Body>,
    /// Optional `layer:` expression (`Int`, render systems only).
    pub layer: Option<Body>,
    /// Optional `camera:` expression (`Camera2D`, render systems only).
    pub camera: Option<Body>,
    /// Optional `filter:` expression (`Filter`, render systems only).
    pub filter: Option<Body>,
    /// The value of the `blend:` clause, a constant (render systems only);
    /// `None` without the clause, which means `Blend::Over`.
    pub blend: Option<Blend>,
    /// Present header clauses in written left-to-right source order, but
    /// for `blend:`, which is not evaluated while the program runs.
    pub clause_order: Vec<SystemClauseKind>,
    pub body: Body,
    pub span: Span,
}

impl System {
    /// Whether the system adds light: its `blend:` is `Blend::Add`.
    pub fn adds_light(&self) -> bool {
        self.blend == Some(Blend::Add)
    }

    /// Every present header clause body, in written order (falling back to
    /// canonical order if `clause_order` was left empty by a synthetic tree).
    pub fn header_bodies(&self) -> Vec<(SystemClauseKind, &Body)> {
        let mut out = Vec::new();
        let order: &[SystemClauseKind] = if self.clause_order.is_empty() {
            &[
                SystemClauseKind::When,
                SystemClauseKind::Layer,
                SystemClauseKind::Camera,
                SystemClauseKind::Filter,
            ]
        } else {
            &self.clause_order
        };
        for &kind in order {
            let body = match kind {
                SystemClauseKind::When => self.guard.as_ref(),
                SystemClauseKind::Layer => self.layer.as_ref(),
                SystemClauseKind::Camera => self.camera.as_ref(),
                SystemClauseKind::Filter => self.filter.as_ref(),
                SystemClauseKind::Blend => None,
            };
            if let Some(body) = body {
                out.push((kind, body));
            }
        }
        out
    }

    /// Calls `f` on every present header clause body in written order.
    pub fn visit_header_bodies_mut(&mut self, mut f: impl FnMut(SystemClauseKind, &mut Body)) {
        let order: Vec<SystemClauseKind> = if self.clause_order.is_empty() {
            vec![
                SystemClauseKind::When,
                SystemClauseKind::Layer,
                SystemClauseKind::Camera,
                SystemClauseKind::Filter,
            ]
        } else {
            self.clause_order.clone()
        };
        for kind in order {
            let body = match kind {
                SystemClauseKind::When => self.guard.as_mut(),
                SystemClauseKind::Layer => self.layer.as_mut(),
                SystemClauseKind::Camera => self.camera.as_mut(),
                SystemClauseKind::Filter => self.filter.as_mut(),
                SystemClauseKind::Blend => None,
            };
            if let Some(body) = body {
                f(kind, body);
            }
        }
    }
}

/// Statements, then optionally a value.
#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// The block's value: present when the block is used for one (a function
    /// body that returns its last expression, or a branch of an `If` whose
    /// type is not `Void`) and does not leave early.
    pub value: Option<Box<Expr>>,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    /// Evaluate and discard.
    Expr(Expr),
    /// Create a local of kind `Var` with its first value.
    Let {
        local: LocalId,
        init: Expr,
    },
    /// `place = value`.
    Assign {
        place: Place,
        value: Expr,
    },
    /// `place op= value`, which means `place = place op value`. The
    /// operands of the place (an entity, indexes) are evaluated once, then
    /// the place is read, then `value` is evaluated, and the result is
    /// written to the place.
    CompoundAssign {
        place: Place,
        op: CompoundOp,
        value: Expr,
    },
    /// The value is present exactly when the function returns one.
    /// In a system or at the top level it is absent; at the top level
    /// `return` ends the program normally.
    Return(Option<Expr>),
    /// Leave the nearest enclosing `While`, `Count`, `ListEach`, `Each` or
    /// `On`.
    Break,
    /// Skip to the next iteration of that loop.
    Next,
    While {
        cond: Expr,
        body: Block,
    },
    /// `n.times`, `a.upto(b)`, `a.downto(b)`. `from` and `to` are `Int`s
    /// evaluated once, `from` first. Counts up from `from` while below `to`
    /// (or up to and including it when `inclusive`); with `down`, counts
    /// down from `from` to `to`.
    Count {
        var: Option<LocalId>,
        from: Expr,
        to: Expr,
        inclusive: bool,
        down: bool,
        body: Block,
    },
    /// `list.each` and `list.each_with_index`: walks the list as it was
    /// when the loop started. `elem` gets a copy of each element (its type
    /// is the element's value type) and `index` its position.
    ListEach {
        list: Expr,
        elem: Option<LocalId>,
        index: Option<LocalId>,
        body: Block,
    },
    /// A query loop. `params` has one local per term, in order: a `Var` of
    /// type `Entity` for [`Term::Entity`], a `View` for a component.
    /// Structural changes made while the loop runs are deferred until the
    /// outermost `Every` is left.
    Every {
        query: Query,
        params: Vec<LocalId>,
        body: Block,
        /// Where the loop runs.
        run: Run,
    },
    /// Runs the body for each event this site has not seen yet. `param`
    /// gets a copy of the event. Each `On` in the tree is one site with its
    /// own position in the event stream.
    On {
        event: EventId,
        param: Option<LocalId>,
        body: Block,
    },
    /// Write each argument's `to_s`, each followed by a newline; a single
    /// newline when there are none. Arguments may have any value type.
    Puts(Vec<Expr>),
    /// Write each argument's `to_s`.
    Print(Vec<Expr>),
    /// Send an event. `value` has the type of the event's record.
    Emit {
        event: EventId,
        value: Expr,
    },
    /// `Window.open(title, width, height[, resizable: Bool])`: a `String`, two
    /// `Int`s, and an optional `Bool` (defaulting to `true`), evaluated in that
    /// order. Never inside an `every` or a GPU system.
    WindowOpen {
        title: Expr,
        width: Expr,
        height: Expr,
        resizable: Option<Expr>,
    },
    /// `View.fit(w, h)`, `View.integer(w, h)`, or `View.expand(w, h)`: two
    /// `Int`s evaluated left to right.
    ViewMode {
        mode: ViewMode,
        width: Expr,
        height: Expr,
    },
    /// `View.reset`: restores the default window-native view mode.
    ViewReset,
    /// `Draw.rect(…)`, the other shapes and `Draw.text(…)`: `args` holds the
    /// positional arguments in source order, of the types of
    /// [`Shape::param_types`] and then a `Color`, or a `Gradient` for every
    /// shape but text and images; `angle`
    /// (`Rect`/`Image`/`Ellipse` only), `end_width` (`Line` only) and `z`
    /// (any shape, CPU render systems only) follow in written order
    /// (`z_first` distinguishes `z:, angle:` from `angle:, z:`, and likewise
    /// for `end_width:`; [`draw_options`] lists them in that order). In a
    /// GPU block it is a shape without `z:`, never text, and stands directly in
    /// the block or in a branch of it, never in a loop, the nested `each` or a
    /// function.
    Draw {
        shape: Shape,
        args: Vec<Expr>,
        angle: Option<Box<Expr>>,
        end_width: Option<Box<Expr>>,
        z: Option<Box<Expr>>,
        z_first: bool,
        /// `Draw.rect` as written, for messages.
        head: Span,
    },
}

/// The named options of a draw in written order: `angle:` or `end_width:`
/// (a shape takes one of the two at most), and `z:`.
pub fn draw_options<'a>(
    angle: Option<&'a Expr>,
    end_width: Option<&'a Expr>,
    z: Option<&'a Expr>,
    z_first: bool,
) -> Vec<&'a Expr> {
    let other = angle.or(end_width);
    if z_first {
        z.into_iter().chain(other).collect()
    } else {
        other.into_iter().chain(z).collect()
    }
}

/// The shapes of `Draw`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rect,
    Circle,
    Line,
    Triangle,
    /// `Draw.text`, which takes a `String` third.
    Text,
    /// `Draw.image`, which takes an `Image` third.
    Image,
    Ellipse,
}

impl Shape {
    pub const ALL: [Shape; 7] = [
        Shape::Rect,
        Shape::Circle,
        Shape::Line,
        Shape::Triangle,
        Shape::Text,
        Shape::Image,
        Shape::Ellipse,
    ];

    /// The member of `Draw`.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Rect => "rect",
            Shape::Circle => "circle",
            Shape::Line => "line",
            Shape::Triangle => "triangle",
            Shape::Text => "text",
            Shape::Image => "image",
            Shape::Ellipse => "ellipse",
        }
    }

    /// The names of its arguments before the color, in order.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Shape::Rect => &["x", "y", "width", "height"],
            Shape::Circle => &["x", "y", "radius"],
            Shape::Line => &["x1", "y1", "x2", "y2", "width"],
            Shape::Triangle => &["x1", "y1", "x2", "y2", "x3", "y3"],
            Shape::Text => &["x", "y", "text", "size"],
            Shape::Image => &["x", "y", "image", "scale"],
            Shape::Ellipse => &["x", "y", "rx", "ry"],
        }
    }

    /// Whether the shape takes `angle:`.
    pub fn takes_angle(self) -> bool {
        matches!(self, Shape::Rect | Shape::Image | Shape::Ellipse)
    }

    /// The types of its arguments before the color, in order: `Float`
    /// but for the text of `Draw.text` (`String`) and the image of
    /// `Draw.image` (`Image`).
    pub fn param_types(self) -> Vec<Type> {
        self.params()
            .iter()
            .map(|&param| match (self, param) {
                (Shape::Text, "text") => Type::String,
                (Shape::Image, "image") => Type::Image,
                _ => Type::Float,
            })
            .collect()
    }

    /// The kind word of its record: `MN_DRAW_RECT` and the others.
    pub fn kind(self) -> u32 {
        match self {
            Shape::Rect => 1,
            Shape::Circle => 2,
            Shape::Line => 3,
            Shape::Triangle => 4,
            Shape::Text => 5,
            Shape::Image => 7,
            Shape::Ellipse => 10,
        }
    }

    /// The kind word of a draw of the shape with `angle:` (8, 9 or 11) or
    /// with `end_width:` (12), or its plain kind.
    pub fn kind_with(self, angle: bool, end_width: bool) -> u32 {
        match (self, angle, end_width) {
            (Shape::Image, true, _) => 8,
            (Shape::Rect, true, _) => 9,
            (Shape::Ellipse, true, _) => 11,
            (Shape::Line, _, true) => 12,
            _ => self.kind(),
        }
    }

    /// Whether a draw of the shape with a `Gradient` keeps the second stop
    /// in a continuation record, its `n[5]` holding a number: a triangle,
    /// and a line with `end_width:`.
    pub fn continues(self, end_width: bool) -> bool {
        matches!(
            (self, end_width),
            (Shape::Triangle, _) | (Shape::Line, true)
        )
    }

    /// The statement as the reference writes it:
    /// `Draw.circle(x, y, radius, color)`.
    pub fn form(self) -> String {
        format!("Draw.{}({}, color)", self.name(), self.params().join(", "))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompoundOp {
    /// A built-in operator. `value` has the type that [`ExprKind::Binary`]
    /// would require of its right operand when the left is a read of the
    /// place.
    Builtin(BinOp),
    /// An operator method of the place's record: `place = place.op(value)`.
    Method(FuncId),
}

#[derive(Clone, Debug)]
pub struct Query {
    /// Which query of the program this is.
    pub id: QueryId,
    pub terms: Vec<Term>,
    /// Further components the entity must have. Tags go here.
    pub with: Vec<ComponentId>,
    /// Components the entity must not have.
    pub without: Vec<ComponentId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Term {
    Entity,
    Component {
        component: ComponentId,
        /// Whether the body assigns through this term's parameter. A term
        /// that is only read can be a `const` column.
        write: bool,
        /// Whether the body names this term's parameter at all. The column
        /// of a term that is not touched is neither made current nor
        /// transferred: the term only picks the tables.
        touched: bool,
        /// Whether the body assigns the whole component, in every run,
        /// before anything can read it, as "The transfer plan" in the
        /// reference defines it: the column's earlier values are never
        /// needed. Only an outer term of a GPU block or a term of an
        /// ordinary `each` can be.
        overwritten: bool,
    },
}

/// Where an `each` runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    /// Written inside another `each`: it runs where it is reached, as part
    /// of a run of that loop.
    Inside,
    /// A block of a GPU system: on the device, and in pieces on the cores
    /// when it runs on the CPU.
    Gpu,
    /// Independent: no run of the block can see what another run does, so
    /// the rows can be divided among the cores.
    Cores(Cores),
    /// On the thread that reaches it, one row after another.
    OneCore(Reason),
}

/// What a backend needs to split an independent `each`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cores {
    /// The whole-number totals the block adds to with `+=` and `-=`, in
    /// the order of their first sum. A `CompoundAssign` in the block, loops
    /// and `each`es inside it included, whose place is one of these is a
    /// sum, and nothing else the block reaches reads or assigns one.
    pub sums: Vec<Target>,
    /// The work of one run. Its first term has no rows and is at least 1.
    pub weight: Weight,
    /// Every other query the block can reach: the `each`es and
    /// `World.count(…)` inside the block and in every function it calls,
    /// directly or through other functions. Ascending.
    pub queries: Vec<QueryId>,
}

/// A resource field or a variable that a loop adds to or assigns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A field of a user resource, by index into [`Resource::fields`].
    Field(ResourceId, usize),
    /// A variable of the code around the loop: a local of the [`Body`] the
    /// `each` stands in.
    Local(LocalId),
}

/// An estimate of work, in operations: the sum of its terms. The terms
/// are ordered by `rows`, fewer first, and no two have the same `rows`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub terms: Vec<WeightTerm>,
}

/// `factor` times the number of rows of each query in `rows`, as they are
/// when the loop begins. `factor` is at least 1 and at most
/// [`Weight::LIMIT`]. `rows` is ascending and may name a query twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeightTerm {
    pub factor: u64,
    pub rows: Vec<QueryId>,
}

impl Weight {
    /// Where factors stop growing. A backend's sums and products of
    /// weights stop here too.
    pub const LIMIT: u64 = 1 << 62;
}

/// The first thing in an `each`'s block, in source order, that keeps the
/// loop on one core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    pub kind: ReasonKind,
    /// Where the thing is. For a nested `each`, the `each`.
    pub span: Span,
    /// Set when the thing is not in the block but in a function it calls.
    pub via: Option<Via>,
}

/// How a block reaches something in a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Via {
    /// The function the thing is in.
    pub func: FuncId,
    /// The call in the block that leads there, directly or through other
    /// functions.
    pub call: Span,
}

/// The ways of breaking the rules of an independent `each`. The number is
/// the rule's in "Several cores".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasonKind {
    /// 1: an expression or a place that is a `String`, or a record with
    /// one inside.
    UsesString,
    /// 1: the same for a list.
    UsesList,
    /// 2: an assignment to, or through, `e[C]`. `span` is the `e[C]`.
    AssignsRow(ComponentId),
    /// 2: a nested `each` assigns through its parameter for this
    /// component.
    AssignsNested(ComponentId),
    /// 2: an assignment to a resource field, or to a variable of the code
    /// around the loop. `spelled_out` when an `Int` target is assigned
    /// itself plus or minus something, which `+=` or `-=` would make a
    /// sum.
    Assigns { target: Target, spelled_out: bool },
    /// 2: an assignment to `Time.dt`.
    AssignsDt,
    /// 3: a read, by `e[C]` or (`nested`) through a parameter of a nested
    /// `each`, of a component the loop assigns through its own parameters.
    ReadsAssigned {
        component: ComponentId,
        nested: bool,
    },
    /// 4: `+=` or `-=` on a `Float` target.
    FloatSum(Target),
    /// 4: `+=` or `-=` on a compact integer field.
    CompactSum(Target),
    /// 4: something reads a total of the loop.
    SummedAndRead(Target),
    /// 4: something assigns a total of the loop otherwise than by a sum
    /// in the block.
    SummedAndAssigned(Target),
    /// 4: `+=` or `-=` on an `Int` resource field in a called function.
    /// `via` is always set.
    SumInFunction(Target),
    /// 6
    Does(Deed),
    /// 7: a read, by `e[C]` or (`nested`) through a parameter of a nested
    /// `each`, of a component that a GPU block names as a term. `system`
    /// indexes [`Program::systems`]: the first GPU system that names it.
    ReadsGpu {
        component: ComponentId,
        system: usize,
        nested: bool,
    },
}

impl ReasonKind {
    /// The number of the rule broken, as "Several cores" in the reference
    /// numbers them.
    pub fn rule(self) -> u8 {
        match self {
            ReasonKind::UsesString | ReasonKind::UsesList => 1,
            ReasonKind::AssignsRow(_)
            | ReasonKind::AssignsNested(_)
            | ReasonKind::Assigns { .. }
            | ReasonKind::AssignsDt => 2,
            ReasonKind::ReadsAssigned { .. } => 3,
            ReasonKind::FloatSum(_)
            | ReasonKind::CompactSum(_)
            | ReasonKind::SummedAndRead(_)
            | ReasonKind::SummedAndAssigned(_)
            | ReasonKind::SumInFunction(_) => 4,
            ReasonKind::Does(_) => 6,
            ReasonKind::ReadsGpu { .. } => 7,
        }
    }
}

/// What rule 6 of an independent `each` leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Deed {
    Spawn,
    On,
    /// `rand` and `rand(n)`.
    Rand,
    /// `srand` with and without a seed.
    Srand,
    Puts,
    Print,
    Clock,
    Sleep,
    Exit,
    WorldStop,
    WorldTick,
    WorldRun,
    WindowOpen,
    ViewFit,
    ViewInteger,
    ViewExpand,
    ViewReset,
    /// A `break` that leaves the `each`. Never in a [`Summary`].
    Break,
    /// A `return` in the block. Never in a [`Summary`].
    Return,
}

impl Deed {
    /// The word as the source writes it.
    pub fn word(self) -> &'static str {
        match self {
            Deed::Spawn => "spawn",
            Deed::On => "on",
            Deed::Rand => "rand",
            Deed::Srand => "srand",
            Deed::Puts => "puts",
            Deed::Print => "print",
            Deed::Clock => "clock",
            Deed::Sleep => "sleep",
            Deed::Exit => "exit",
            Deed::WorldStop => "World.stop",
            Deed::WorldTick => "World.tick",
            Deed::WorldRun => "World.run",
            Deed::WindowOpen => "Window.open",
            Deed::ViewFit => "View.fit",
            Deed::ViewInteger => "View.integer",
            Deed::ViewExpand => "View.expand",
            Deed::ViewReset => "View.reset",
            Deed::Break => "break",
            Deed::Return => "return",
        }
    }
}

/// What a function does, directly or through the functions it calls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Each kind of effect once, with the place of its first use: in the
    /// order a reader of the body meets them, a call standing for
    /// everything its function does.
    pub effects: Vec<Effect>,
    /// The function can call itself, directly or through others.
    pub recursive: bool,
    /// The work of one call: 64 for a function that recurses.
    pub weight: Weight,
    /// Every query the function can reach: its own `each`es and
    /// `World.count(…)` and those of the functions it calls. Ascending.
    pub queries: Vec<QueryId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub kind: EffectKind,
    /// The function the effect is written in.
    pub func: FuncId,
    /// Where in that function. For `TermUse` and `TermWrite`, the `each`;
    /// for `RowRead` and `RowWrite`, the `e[C]`.
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectKind {
    /// A read of `e[C]`.
    RowRead(ComponentId),
    /// An assignment to, or through, `e[C]`.
    RowWrite(ComponentId),
    /// An `each` has the component as a term and its block uses the
    /// parameter.
    TermUse(ComponentId),
    /// The block of an `each` assigns through the parameter of this term.
    TermWrite(ComponentId),
    /// A read of a resource field.
    FieldRead(ResourceId, usize),
    /// An assignment to a resource field, or to part of it, that is not a
    /// `FieldSum`.
    FieldWrite(ResourceId, usize),
    /// `R.f += x` or `R.f -= x` with a built-in operator.
    FieldSum(ResourceId, usize),
    /// An assignment to `Time.dt`.
    DtWrite,
    /// A read of `Time.alpha`.
    AlphaRead,
    Despawn,
    Add,
    Remove,
    Emit(EventId),
    /// A draw.
    Draw,
    /// `spawn`, `on`, output, random numbers, the clock, `exit` and the
    /// `World` methods other than `count`.
    Does(Deed),
    /// A value that is a `String`, or a record with one inside.
    UsesString,
    /// The same for a list.
    UsesList,
}

/// Something that can be read and, unless the checker ruled it out,
/// assigned or modified in place.
#[derive(Clone, Debug)]
pub struct Place {
    pub kind: PlaceKind,
    /// The storage type: may be compact for a field or a list element.
    pub ty: Type,
    pub span: Span,
}

impl Place {
    /// The place a chain of fields and indexes starts from.
    pub fn root(&self) -> &Place {
        let mut current = self;
        loop {
            match &current.kind {
                PlaceKind::Field { base, .. } | PlaceKind::Index { base, .. } => current = base,
                _ => return current,
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum PlaceKind {
    Local(LocalId),
    /// Read-only.
    Const(ConstId),
    /// A field of a user resource, by index into [`Resource::fields`].
    ResourceField(ResourceId, usize),
    /// A field of the built-in `Time`. Only `Dt` is ever written.
    Time(TimeField),
    /// `entity[Component]`. A run-time error if the entity is dead or lacks
    /// the component. Never a tag.
    Component {
        entity: Box<Expr>,
        component: ComponentId,
        /// Whether this use writes the component.
        write: bool,
    },
    /// A field of a record place, by index into [`Record::fields`].
    Field {
        base: Box<Place>,
        field: usize,
    },
    /// An element of a list place. `index` is an `Int`; negative counts
    /// from the end; out of range is a run-time error.
    Index {
        base: Box<Place>,
        index: Box<Expr>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeField {
    /// `Int`
    Tick,
    /// `Float`
    Dt,
    /// `Float`
    Elapsed,
    /// `Float` (render systems only)
    Alpha,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    /// A value type.
    pub ty: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    /// A string literal: its bytes, escapes decoded.
    Str(String),
    /// The type is the `Enum`; the number indexes [`Enum::variants`].
    EnumVariant(usize),
    /// `Entity.none`
    EntityNone,
    /// `Image()`, the empty image.
    ImageEmpty,
    /// A declared single image (`HERO`), unmirrored, frame 0.
    ImageDecl(ImageId),
    /// A frame of a sheet known at compile time (`WALK[2]`, `WALK.first`,
    /// `WALK.last`), normalized to `0..frames`.
    SheetFrame {
        image: ImageId,
        frame: u32,
    },
    /// `SHEET[i]` for a runtime `Int` index `i`: negative counts from the
    /// end; out of range is a run-time error.
    SheetIndex {
        image: ImageId,
        index: Box<Expr>,
    },

    /// The current value of a place, as a copy. Any read whose base is a
    /// place is expressed this way, so `pos.x` on a query parameter is a
    /// `Read` of a `Field` of a `Local`.
    Read(Place),
    /// A field of a record that is not a place, such as a call's result.
    Field {
        base: Box<Expr>,
        field: usize,
    },
    /// An element of a list that is not a place. Checked like
    /// [`PlaceKind::Index`].
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },

    /// A list literal. The type is the list type; each element has the
    /// value type of the list's element.
    ListLit(Vec<Expr>),
    /// A record value. One expression per field, in source order, each with
    /// the field's value type. The type is the `Record`.
    Construct(Vec<Expr>),
    /// Strings joined in order. Every part is a `String`.
    Concat(Vec<Expr>),

    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    /// A built-in operator. See [`BinOp`] for the operand types.
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// `&&`: `rhs` is evaluated only when `lhs` is true.
    And {
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// `||`: `rhs` is evaluated only when `lhs` is false.
    Or {
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// An `Int` expression converted to `Float`.
    IntToFloat(Box<Expr>),

    /// A call of a user function or method. For a method the receiver is
    /// the first argument.
    Call {
        func: FuncId,
        args: Vec<Expr>,
    },
    /// A built-in function or method that does not modify its receiver.
    Builtin {
        op: Builtin,
        args: Vec<Expr>,
    },

    /// When the type is not `Void`, both blocks have a value of that type.
    /// When it is `Void`, neither has a value.
    If {
        cond: Box<Expr>,
        then: Block,
        else_: Block,
    },
    /// Statements followed by a value, with locals of its own. The checker
    /// uses it for `case`. The block's value is present unless the type is
    /// `Void`.
    Block(Block),

    /// `spawn`. The type is `Entity`.
    Spawn(Vec<ComponentInit>),
    /// `e.add(…)`. `Void`.
    Add {
        entity: Box<Expr>,
        components: Vec<ComponentInit>,
    },
    /// `e.remove(…)`. `Void`.
    Remove {
        entity: Box<Expr>,
        components: Vec<ComponentId>,
    },
    /// `e.despawn`. `Void`.
    Despawn(Box<Expr>),
    /// `e.has?(C)`. `Bool`.
    Has {
        entity: Box<Expr>,
        component: ComponentId,
    },
    /// `e.alive?`. `Bool`.
    Alive(Box<Expr>),
    /// A query of the keyboard or the mouse. `Bool`. `arg` is a `Key` for
    /// the keyboard's and a `MouseButton` for the mouse's.
    Input {
        query: InputQuery,
        arg: Box<Expr>,
    },

    /// `xs.push(v)`. `Void`. `value` has the element's value type.
    ListPush {
        list: Place,
        value: Box<Expr>,
    },
    /// `xs.pop`. The element's value type.
    ListPop {
        list: Place,
    },
    /// `xs.delete_at(i)`. The element's value type.
    ListDeleteAt {
        list: Place,
        index: Box<Expr>,
    },
    /// `xs.clear`. `Void`.
    ListClear {
        list: Place,
    },

    /// `World.tick`. `Void`.
    WorldTick,
    /// `World.run`. `Void`.
    WorldRun,
    /// `World.stop`. `Void`.
    WorldStop,
    /// `World.count(…)`, or with `None` the number of living entities.
    /// `Int`. Terms are never marked as written.
    WorldCount(Option<Query>),
}

/// One component in a `spawn` or `add`.
#[derive(Clone, Debug)]
pub struct ComponentInit {
    pub component: ComponentId,
    /// `None` for a tag; otherwise a value of the component's record.
    pub value: Option<Expr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    /// On `Int` or `Float`.
    Neg,
    /// On `Bool`.
    Not,
}

/// Built-in binary operators. The operand types are one of:
///
/// | Operators              | `lhs`, `rhs`                    | Result      |
/// | ---------------------- | ------------------------------- | ----------- |
/// | `Add Sub Mul Div Mod Pow` | `Int, Int` or `Float, Float` | same        |
/// | `Add`                  | `String, String`; `[T], [T]`    | same        |
/// | `Mul`                  | `String, Int`; `[T], Int`       | `lhs`'s     |
/// | `Eq Ne`                | any value type, twice           | `Bool`      |
/// | `Lt Le Gt Ge`          | `Int`, `Float` or `String`, twice | `Bool`    |
///
/// `Int` `Div` and `Mod` floor, and are run-time errors when `rhs` is zero.
/// `Float` `Mod` takes the sign of the divisor too. `Int` `Pow` with a
/// negative `rhs` is a run-time error. `Int` arithmetic wraps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Built-in functions and methods. The comment gives the argument types
/// (the receiver first) and the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    /// (any value type) -> String
    ToS,

    /// (Int) -> Int
    IntAbs,
    /// (Int v, Int lo, Int hi) -> Int
    IntClamp,
    /// (Int, Int) -> Int
    IntMin,
    /// (Int, Int) -> Int
    IntMax,

    /// (Float) -> Float
    FloatAbs,
    /// (Float) -> Int, toward zero
    FloatToI,
    /// (Float) -> Int
    FloatFloor,
    /// (Float) -> Int
    FloatCeil,
    /// (Float) -> Int, halves away from zero
    FloatRound,
    /// (Float, Int digits) -> Float
    FloatRoundDigits,
    /// (Float) -> Bool
    FloatNan,
    /// (Float v, Float lo, Float hi) -> Float
    FloatClamp,
    /// (Float, Float) -> Float
    FloatMin,
    /// (Float, Float) -> Float
    FloatMax,

    /// (Float) -> Float
    Sqrt,
    /// (Float) -> Float
    Sin,
    /// (Float) -> Float
    Cos,
    /// (Float) -> Float
    Tan,
    /// (Float y, Float x) -> Float
    Atan2,
    /// (Float) -> Float
    Exp,
    /// (Float) -> Float
    Log,
    /// (Float a, Float b, Float t) -> Float
    Lerp,
    /// (Float from, Float to, Float t) -> Float
    LerpAngle,

    /// (String) -> Int, in code points
    StrLength,
    /// (String) -> Int
    StrBytesize,
    /// (String) -> Bool
    StrEmpty,
    /// (String) -> String
    StrUpcase,
    /// (String) -> String
    StrDowncase,
    /// (String, String) -> Bool
    StrInclude,
    /// (String, String) -> Bool
    StrStartWith,
    /// (String, String) -> Bool
    StrEndWith,
    /// (String, Int) -> String
    StrLjust,
    /// (String, Int) -> String
    StrRjust,
    /// (String, Int, String) -> String; an empty padding string is a
    /// run-time error
    StrLjustPad,
    /// (String, Int, String) -> String; as `StrLjustPad`
    StrRjustPad,
    /// (String) -> Int
    StrToI,
    /// (String) -> Float
    StrToF,

    /// ([T]) -> Int
    ListLength,
    /// ([T]) -> Bool
    ListEmpty,
    /// ([T]) -> T's value type; a run-time error on an empty list
    ListFirst,
    /// ([T]) -> T's value type; a run-time error on an empty list
    ListLast,
    /// ([T], T's value type) -> Bool
    ListInclude,

    /// () -> Float in [0, 1)
    Rand,
    /// (Int n) -> Int in [0, n); a run-time error unless n > 0
    RandInt,
    /// (Int seed) -> Void
    Srand,
    /// () -> Void: seed from the system clock
    SrandClock,
    /// () -> Float
    Clock,
    /// (Float seconds) -> Void
    Sleep,
    /// (Int status) -> Void; does not return
    Exit,

    /// (Image) -> Int; width in texels (0 for empty). Only emitted for
    /// runtime `Image` values; known images fold to `ExprKind::Int`.
    ImageWidth,
    /// (Image) -> Int; height in texels (0 for empty).
    ImageHeight,
    /// (Image) -> Image; mirrored left to right (empty stays empty).
    ImageFlipX,
    /// (Image) -> Image; mirrored top to bottom (empty stays empty).
    ImageFlipY,
    /// (Image) -> Image; turned 90 degrees clockwise (empty stays empty).
    ImageTurnCw,
    /// (Image) -> Image; turned 90 degrees counter-clockwise (empty stays empty).
    ImageTurnCcw,
    /// (Image) -> Image; turned 180 degrees (empty stays empty).
    ImageTurn180,

    /// (Camera2D, Float vx, Float vy) -> Float; CPU-only exact 64-bit conversion.
    Camera2DWorldX,
    /// (Camera2D, Float vx, Float vy) -> Float; CPU-only exact 64-bit conversion.
    Camera2DWorldY,
    /// (Camera2D, Float wx, Float wy) -> Float; CPU-only exact 64-bit conversion.
    Camera2DViewX,
    /// (Camera2D, Float wx, Float wy) -> Float; CPU-only exact 64-bit conversion.
    Camera2DViewY,

    /// (Color c, Float f) -> Color: `r`, `g` and `b` each times `f`,
    /// rounded halves away from zero and limited to 0..255 (0 for a NaN);
    /// `a` kept.
    ColorScale,
    /// (Color a, Color b, Float t) -> Color: each byte `Lerp` of the two
    /// colors' bytes by `t`, rounded and limited as `ColorScale`.
    ColorLerp,
    /// (Color c, Int a) -> Color: `c` with its `a` set to `a` limited to
    /// 0..255.
    ColorWithAlpha,
}

/// Shared immutable traversal over a typed program, parents first.
pub mod visit {
    use super::{Block, Expr, ExprKind, Place, PlaceKind, Program, Stmt, StmtKind};

    /// How a place is used where it appears.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Use {
        Read,
        Write,
        /// Read and written: a compound assignment or a list mutator.
        Modify,
    }

    pub enum Node<'a> {
        Stmt(&'a Stmt),
        Expr(&'a Expr),
        /// A whole place, outermost first; its operands follow as `Expr`s.
        Place(&'a Place, Use),
    }

    /// Calls `f` for every statement, expression and place in `program`'s
    /// functions, systems and top-level body.
    pub fn program<'a>(program: &'a Program, f: &mut dyn FnMut(Node<'a>)) {
        for func in &program.funcs {
            block(&func.body.block, f);
        }
        for system in &program.systems {
            for (_, body) in system.header_bodies() {
                block(&body.block, f);
            }
            block(&system.body.block, f);
        }
        block(&program.main.block, f);
    }

    /// Calls `f` for every statement, expression and place in `b`, nested
    /// blocks included.
    pub fn block<'a>(b: &'a Block, f: &mut dyn FnMut(Node<'a>)) {
        block_with_depth(b, 0, &mut |node, _| f(node));
    }

    pub fn stmt<'a>(s: &'a Stmt, f: &mut dyn FnMut(Node<'a>)) {
        stmt_with_depth(s, 0, &mut |node, _| f(node));
    }

    pub fn expr<'a>(e: &'a Expr, f: &mut dyn FnMut(Node<'a>)) {
        expr_with_depth(e, 0, &mut |node, _| f(node));
    }

    /// Calls `f` with each node and how many loops (`while`, `count`, list
    /// `each`, ECS `each`, `on`) enclose it inside the starting block.
    pub fn block_with_depth<'a>(b: &'a Block, depth: usize, f: &mut dyn FnMut(Node<'a>, usize)) {
        for s in &b.stmts {
            stmt_with_depth(s, depth, f);
        }
        if let Some(value) = &b.value {
            expr_with_depth(value, depth, f);
        }
    }

    pub fn stmt_with_depth<'a>(s: &'a Stmt, depth: usize, f: &mut dyn FnMut(Node<'a>, usize)) {
        f(Node::Stmt(s), depth);
        match &s.kind {
            StmtKind::Expr(e) | StmtKind::Let { init: e, .. } | StmtKind::Emit { value: e, .. } => {
                expr_with_depth(e, depth, f)
            }
            StmtKind::Assign { place, value } => {
                place_with_depth(place, Use::Write, depth, f);
                expr_with_depth(value, depth, f);
            }
            StmtKind::CompoundAssign { place, value, .. } => {
                place_with_depth(place, Use::Modify, depth, f);
                expr_with_depth(value, depth, f);
            }
            StmtKind::Return(value) => {
                if let Some(value) = value {
                    expr_with_depth(value, depth, f);
                }
            }
            StmtKind::Break | StmtKind::Next => {}
            StmtKind::While { cond, body } => {
                expr_with_depth(cond, depth, f);
                block_with_depth(body, depth + 1, f);
            }
            StmtKind::Count { from, to, body, .. } => {
                expr_with_depth(from, depth, f);
                expr_with_depth(to, depth, f);
                block_with_depth(body, depth + 1, f);
            }
            StmtKind::ListEach { list, body, .. } => {
                expr_with_depth(list, depth, f);
                block_with_depth(body, depth + 1, f);
            }
            StmtKind::Every { body, .. } | StmtKind::On { body, .. } => {
                block_with_depth(body, depth + 1, f)
            }
            StmtKind::Puts(args) | StmtKind::Print(args) => {
                for arg in args {
                    expr_with_depth(arg, depth, f);
                }
            }
            StmtKind::WindowOpen {
                title,
                width,
                height,
                resizable,
            } => {
                expr_with_depth(title, depth, f);
                expr_with_depth(width, depth, f);
                expr_with_depth(height, depth, f);
                if let Some(resizable) = resizable {
                    expr_with_depth(resizable, depth, f);
                }
            }
            StmtKind::ViewMode { width, height, .. } => {
                expr_with_depth(width, depth, f);
                expr_with_depth(height, depth, f);
            }
            StmtKind::ViewReset => {}
            StmtKind::Draw {
                args,
                angle,
                end_width,
                z,
                z_first,
                ..
            } => {
                for arg in args {
                    expr_with_depth(arg, depth, f);
                }
                for option in super::draw_options(
                    angle.as_deref(),
                    end_width.as_deref(),
                    z.as_deref(),
                    *z_first,
                ) {
                    expr_with_depth(option, depth, f);
                }
            }
        }
    }

    pub fn expr_with_depth<'a>(e: &'a Expr, depth: usize, f: &mut dyn FnMut(Node<'a>, usize)) {
        f(Node::Expr(e), depth);
        match &e.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::EnumVariant(_)
            | ExprKind::EntityNone
            | ExprKind::ImageEmpty
            | ExprKind::ImageDecl(_)
            | ExprKind::SheetFrame { .. }
            | ExprKind::WorldTick
            | ExprKind::WorldRun
            | ExprKind::WorldStop
            | ExprKind::WorldCount(_) => {}
            ExprKind::SheetIndex { index, .. } => expr_with_depth(index, depth, f),
            ExprKind::Read(place) => place_with_depth(place, Use::Read, depth, f),
            ExprKind::Field { base, .. } => expr_with_depth(base, depth, f),
            ExprKind::Index { base, index } => {
                expr_with_depth(base, depth, f);
                expr_with_depth(index, depth, f);
            }
            ExprKind::ListLit(items) | ExprKind::Construct(items) | ExprKind::Concat(items) => {
                for item in items {
                    expr_with_depth(item, depth, f);
                }
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::IntToFloat(inner)
            | ExprKind::Despawn(inner)
            | ExprKind::Alive(inner)
            | ExprKind::Input { arg: inner, .. }
            | ExprKind::Remove { entity: inner, .. }
            | ExprKind::Has { entity: inner, .. } => expr_with_depth(inner, depth, f),
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::And { lhs, rhs }
            | ExprKind::Or { lhs, rhs } => {
                expr_with_depth(lhs, depth, f);
                expr_with_depth(rhs, depth, f);
            }
            ExprKind::Call { args, .. } | ExprKind::Builtin { args, .. } => {
                for arg in args {
                    expr_with_depth(arg, depth, f);
                }
            }
            ExprKind::If { cond, then, else_ } => {
                expr_with_depth(cond, depth, f);
                block_with_depth(then, depth, f);
                block_with_depth(else_, depth, f);
            }
            ExprKind::Block(b) => block_with_depth(b, depth, f),
            ExprKind::Spawn(components) => {
                for init in components {
                    if let Some(value) = &init.value {
                        expr_with_depth(value, depth, f);
                    }
                }
            }
            ExprKind::Add { entity, components } => {
                expr_with_depth(entity, depth, f);
                for init in components {
                    if let Some(value) = &init.value {
                        expr_with_depth(value, depth, f);
                    }
                }
            }
            ExprKind::ListPush { list, value } => {
                place_with_depth(list, Use::Modify, depth, f);
                expr_with_depth(value, depth, f);
            }
            ExprKind::ListPop { list } | ExprKind::ListClear { list } => {
                place_with_depth(list, Use::Modify, depth, f);
            }
            ExprKind::ListDeleteAt { list, index } => {
                place_with_depth(list, Use::Modify, depth, f);
                expr_with_depth(index, depth, f);
            }
        }
    }

    pub fn place_with_depth<'a>(
        p: &'a Place,
        usage: Use,
        depth: usize,
        f: &mut dyn FnMut(Node<'a>, usize),
    ) {
        f(Node::Place(p, usage), depth);
        place_operands(p, depth, f);
    }

    fn place_operands<'a>(p: &'a Place, depth: usize, f: &mut dyn FnMut(Node<'a>, usize)) {
        match &p.kind {
            PlaceKind::Local(_)
            | PlaceKind::Const(_)
            | PlaceKind::ResourceField(..)
            | PlaceKind::Time(_) => {}
            PlaceKind::Component { entity, .. } => expr_with_depth(entity, depth, f),
            PlaceKind::Field { base, .. } => place_operands(base, depth, f),
            PlaceKind::Index { base, index } => {
                place_operands(base, depth, f);
                expr_with_depth(index, depth, f);
            }
        }
    }
}
