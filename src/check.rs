//! Syntax tree to typed program: name resolution, type inference and
//! checking, constant expressions, place and read-only rules, query
//! validation.
//!
//! The checker makes four passes over the program:
//!
//! 1. the name of every declaration is collected, so that anything can be
//!    used before it is defined;
//! 2. field types and function signatures are resolved;
//! 3. constants and field defaults are typed, each when it is first needed;
//! 4. the top level, functions, methods and systems are typed. A function
//!    with no declared return type is typed when it is first called.
//!
//! An expression that fails to check is `None`: its error has been
//! reported, and whatever it feeds into is skipped without a second report.
//! A variable whose first value failed is still declared, with its type
//! unknown, so later uses of it stay quiet.

mod decls;
mod effects;
mod exprs;
mod gpu;
mod images;
mod members;
mod overwrite;
mod render;
mod stmts;
mod util;
mod walk;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use crate::ast;
use crate::diag::Diagnostic;
use crate::source::{FileId, SourceMap, Span};
use crate::tidy::{TextEdit, TidyChange};
use crate::tir::{self, ComponentId, ConstId, EnumId, FuncId, LocalId, RecordId, ResourceId, Type};

/// Checks a whole program. Reports every independent error, in source
/// order.
pub fn check(program: &ast::Program, sources: &SourceMap) -> Result<tir::Program, Vec<Diagnostic>> {
    let mut checker = Checker::new(sources);
    checker.declare(program);
    checker.resolve_signatures();
    checker.check_constants();
    checker.check_bodies();
    checker.finish()
}

/// Checks a whole program and returns verified tidy edits without failing on
/// checker errors.
pub fn check_for_tidy(program: &ast::Program, sources: &SourceMap) -> Vec<TidyChange> {
    let mut checker = Checker::new(sources);
    checker.declare(program);
    checker.resolve_signatures();
    checker.check_constants();
    checker.check_bodies();
    checker.tidy
}

/// Names that are built in and can't be redefined.
const BUILTIN_NAMES: &[&str] = &[
    "Int",
    "Float",
    "Bool",
    "String",
    "Entity",
    "World",
    "Time",
    "Math",
    "Float32",
    "Int8",
    "Int16",
    "Int32",
    "UInt8",
    "UInt16",
    "UInt32",
    "Window",
    "View",
    "Color",
    "Gradient",
    "Blend",
    "Filter",
    "Camera2D",
    "WindowResized",
    "WindowClosed",
    "Key",
    "MouseButton",
    "Keyboard",
    "Mouse",
    "KeyPressed",
    "KeyReleased",
    "MousePressed",
    "MouseReleased",
    "WindowFocused",
    "WindowUnfocused",
    "Draw",
    "Image",
    "Sheet",
];

/// The built-in names that are types.
const BUILTIN_TYPES: &[&str] = &[
    "Int", "Float", "Bool", "String", "Entity", "Image", "Float32", "Int8", "Int16", "Int32",
    "UInt8", "UInt16", "UInt32",
];

/// Built-in functions, called as `name` or `name(…)`.
const BUILTIN_FUNCTIONS: &[&str] = &["min", "max", "rand", "srand", "clock", "sleep", "exit"];

/// The hint on a `Float` where an `Int` is required.
const FLOAT_TO_INT: &str =
    "a `Float` does not convert to `Int`; use `to_i`, `floor`, `ceil` or `round`";

/// What a capitalized name refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Global {
    /// A struct, a component with fields, or an event.
    Record(RecordId),
    Enum(EnumId),
    Tag(ComponentId),
    Resource(ResourceId),
    Const(ConstId),
    Sheet(tir::ImageId),
}

/// Top-level constant or sheet declaration in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConstItem {
    Const(ConstId),
    Sheet(tir::ImageId),
}

/// What a lowercase name refers to outside any body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FnSym {
    Func(FuncId),
    System,
}

struct RecordInfo<'a> {
    name: String,
    kind: tir::RecordKind,
    decl: &'a ast::RecordDecl,
    fields: Vec<FieldInfo<'a>>,
    methods: Vec<(String, FuncId)>,
}

struct FieldInfo<'a> {
    name: String,
    span: Span,
    /// The storage type; `None` when it failed to resolve.
    ty: Option<Type>,
    default: DefaultState<'a>,
}

enum DefaultState<'a> {
    Absent,
    Pending(&'a ast::Expr),
    InProgress,
    /// `None` when the default failed to check.
    Done(Option<tir::Expr>),
}

struct EnumInfo {
    name: String,
    variants: Vec<String>,
}

struct ResourceInfo<'a> {
    name: String,
    decl: &'a ast::RecordDecl,
    fields: Vec<FieldInfo<'a>>,
}

struct ConstInfo<'a> {
    name: String,
    span: Span,
    value: &'a ast::Expr,
    decl_order: usize,
    image_decl: Option<tir::ImageId>,
    state: ConstState,
}

enum ConstState {
    Pending,
    InProgress,
    Done {
        /// `None` when the value failed to check.
        init: Option<tir::Expr>,
        /// The value, when it is an `Int` the checker can compute.
        int: Option<i64>,
    },
}

struct FuncInfo<'a> {
    name: String,
    /// The name in the declaration.
    span: Span,
    decl: &'a ast::FuncDecl,
    owner: Option<RecordId>,
    params: Vec<ParamInfo>,
    ret: RetState,
    state: FuncState,
    body: Option<tir::Body>,
    param_locals: Vec<LocalId>,
    /// The "needs a declared return type" error has been reported.
    recursion_reported: bool,
    /// The function returns nothing because its last expression is a call
    /// back into a function whose return type was still being inferred.
    void_by_recursion: bool,
}

struct ParamInfo {
    name: String,
    span: Span,
    ty: Option<Type>,
}

#[derive(Clone)]
enum RetState {
    /// Not declared and not inferred yet.
    Unknown,
    /// `None` when the type failed to resolve or to infer.
    Known(Option<Type>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FuncState {
    Pending,
    InProgress,
    Done,
}

struct SystemInfo<'a> {
    decl: &'a ast::SystemDecl,
    guard: Option<tir::Body>,
    layer: Option<tir::Body>,
    camera: Option<tir::Body>,
    filter: Option<tir::Body>,
    blend: Option<tir::Blend>,
    clause_order: Vec<tir::SystemClauseKind>,
    body: Option<tir::Body>,
}

/// How an expression's result is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// The result is discarded.
    Stmt,
    /// A value is required.
    Value,
    /// The last expression of a function body: a value if it has one.
    Maybe,
}

/// Where a type is written, which decides whether it may be compact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TypeUse {
    Field,
    Element,
    Variable,
    Parameter,
    Return,
}

/// Why something can't be assigned to or modified.
#[derive(Clone, Debug)]
enum ReadOnly {
    Param(String),
    SelfValue,
    SelfField(String),
    Const(String),
    OnParam(String),
    ListParam(String),
    IndexParam(String),
    CountParam(String),
    TimeField(&'static str),
    TimeAlpha,
    WindowField(String),
    ViewField(String),
    MouseField(String),
}

impl ReadOnly {
    fn reason(&self) -> String {
        match self {
            ReadOnly::Param(name) => {
                format!("`{name}` is a parameter, and parameters are read-only")
            }
            ReadOnly::SelfValue => {
                "`self` is read-only: a method can't modify its receiver".to_string()
            }
            ReadOnly::SelfField(name) => {
                format!("`{name}` is a field of `self`, and a method can't modify its receiver")
            }
            ReadOnly::Const(name) => format!("`{name}` is a constant"),
            ReadOnly::OnParam(name) => {
                format!("`{name}` is the parameter of an `on` block, a read-only copy of the event")
            }
            ReadOnly::ListParam(name) => format!(
                "`{name}` is a parameter of a list iteration, a read-only copy; loop over indexes to change the list"
            ),
            ReadOnly::IndexParam(name) => {
                format!("`{name}` is the index of a list iteration, which is read-only")
            }
            ReadOnly::CountParam(name) => {
                format!("`{name}` is the counter of a counting loop, which is read-only")
            }
            ReadOnly::TimeField(name) => {
                format!("`Time.{name}` is read-only; only `Time.dt` can be assigned")
            }
            ReadOnly::TimeAlpha => "only the runtime sets the interpolation fraction".to_string(),
            ReadOnly::WindowField(name) => {
                format!("`Window.{name}` is read-only; only `Window.background` can be assigned")
            }
            ReadOnly::ViewField(name) => {
                format!(
                    "`View.{name}` is read-only; only `View.letterbox` and `View.filter` can be assigned"
                )
            }
            ReadOnly::MouseField(name) => {
                format!("`Mouse.{name}` is read-only: the runtime sets it when a tick begins")
            }
        }
    }
}

/// A place together with whether it may be written.
struct PlaceRef {
    place: tir::Place,
    readonly: Option<ReadOnly>,
}

/// The result of checking an expression that may name a place.
enum Resolved {
    Place(PlaceRef),
    Value(tir::Expr),
}

impl Resolved {
    /// The value type of the result.
    fn ty(&self) -> Type {
        match self {
            Resolved::Place(p) => p.place.ty.value_type(),
            Resolved::Value(v) => v.ty.clone(),
        }
    }

    fn into_value(self) -> tir::Expr {
        match self {
            Resolved::Place(p) => read(p.place),
            Resolved::Value(v) => v,
        }
    }
}

/// What a constant expression is the value of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConstUse {
    Constant(ConstId),
    FieldDefault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BodyKind {
    Top,
    System,
    HeaderClause(tir::SystemClauseKind),
    Func(FuncId),
    Const(ConstUse),
}

/// How `return` behaves in the body being checked.
#[derive(Clone)]
enum Ret {
    /// The top level, a system, or a constant expression: no value.
    Nothing,
    /// A declared return type; `None` when it failed to resolve.
    Declared(Option<Type>),
    /// No declared type: every `return` is recorded in `ret_sites`.
    Inferred,
}

struct RetSite {
    /// `None` for a bare `return`.
    ty: Option<Type>,
    span: Span,
}

struct LocalMeta {
    /// The type is unknown because the first value failed to check.
    poisoned: bool,
    readonly: Option<ReadOnly>,
    /// Something was assigned or modified through this local.
    written: bool,
    /// Where the local was created.
    span: Span,
    /// The local is a parameter of a `do` block.
    block_param: bool,
}

/// The variables of one block.
struct Scope {
    names: Vec<(String, LocalId)>,
    /// What the block belongs to, as messages name it: "the `if`". `None`
    /// for the scope of a whole body.
    construct: Option<&'static str>,
}

impl Scope {
    fn new(construct: Option<&'static str>) -> Scope {
        Scope {
            names: Vec::new(),
            construct,
        }
    }
}

/// A variable whose block has ended.
struct Ended {
    name: String,
    local: LocalId,
    /// The construct whose block it belonged to.
    construct: &'static str,
}

/// The state of the body being checked: its locals, scopes and loops.
struct FnCtx {
    kind: BodyKind,
    locals: Vec<tir::Local>,
    meta: Vec<LocalMeta>,
    scopes: Vec<Scope>,
    /// The variables of every block that has ended, oldest first.
    ended: Vec<Ended>,
    /// In a constant expression: its error has been reported.
    const_reported: bool,
    /// In a method: the `self` local and its record.
    self_: Option<(LocalId, RecordId)>,
    /// The number of query `each` bodies around the point being checked.
    query_eaches: u32,
    /// The body is a `gpu system`.
    gpu: bool,
    /// One entry per enclosing loop: whether a `break` targets it.
    loops: Vec<bool>,
    /// Control can't reach the point being checked.
    unreachable: bool,
    ret: Ret,
    ret_sites: Vec<RetSite>,
    /// A `return` whose value failed to check was seen.
    ret_poison: bool,
    /// The body's last expression is a call of this function, whose return
    /// type was still being inferred.
    recursive_tail: Option<(FuncId, Span)>,
}

impl FnCtx {
    fn new(kind: BodyKind) -> FnCtx {
        FnCtx {
            kind,
            locals: Vec::new(),
            meta: Vec::new(),
            scopes: vec![Scope::new(None)],
            ended: Vec::new(),
            const_reported: false,
            self_: None,
            query_eaches: 0,
            gpu: false,
            loops: Vec::new(),
            unreachable: false,
            ret: Ret::Nothing,
            ret_sites: Vec::new(),
            ret_poison: false,
            recursive_tail: None,
        }
    }

    fn lookup(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.names.iter().rev())
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
    }

    fn const_use(&self) -> Option<ConstUse> {
        match self.kind {
            BodyKind::Const(c) => Some(c),
            _ => None,
        }
    }

    /// Every variable name in scope.
    fn names(&self) -> Vec<String> {
        self.scopes
            .iter()
            .flat_map(|scope| scope.names.iter().map(|(n, _)| n.clone()))
            .collect()
    }
}

struct Checker<'a> {
    sources: &'a SourceMap,
    errors: Vec<Diagnostic>,
    tidy: Vec<TidyChange>,
    globals: HashMap<String, (Global, Span)>,
    fn_names: HashMap<String, (FnSym, Span)>,
    records: Vec<RecordInfo<'a>>,
    enums: Vec<EnumInfo>,
    components: Vec<tir::Component>,
    resources: Vec<ResourceInfo<'a>>,
    events: Vec<tir::Event>,
    consts: Vec<ConstInfo<'a>>,
    const_items: Vec<ConstItem>,
    image_decls: Vec<images::ImageDeclInfo<'a>>,
    image_decl_limit_reported: bool,
    funcs: Vec<FuncInfo<'a>>,
    systems: Vec<SystemInfo<'a>>,
    /// The top-level statements, in order.
    top: Vec<&'a ast::Stmt>,
    /// Names of variables created by top-level statements.
    top_vars: HashSet<String>,
    main: Option<tir::Body>,
    cx: FnCtx,
    /// Some call was typed before its function's return type was known.
    deferred_calls: bool,
    /// The file of the built-in declarations, if the program has them.
    builtins: Option<FileId>,
    /// The draw that comes first in the source, and its shape.
    first_draw: Option<(Span, tir::Shape)>,
    /// The program has a `Window.open`.
    opens_window: bool,
}

/// What to write for an unknown type or function that names a shape or an
/// image operation from another toolkit: `Circle`, `Rect`, `draw_circle`,
/// `fill_rect`, `draw_image`, `Sprite`, `load_image` and the like.
fn draw_hint(name: &str) -> Option<String> {
    match name {
        "draw_image" | "draw_sprite" | "draw_texture" | "blit" | "spr" => {
            return Some(format!("write `{}`", tir::Shape::Image.form()));
        }
        "Sprite" | "Texture" | "Bitmap" | "Surface" => {
            return Some(format!(
                "write `{}`: an image is drawn by a statement each tick",
                tir::Shape::Image.form()
            ));
        }
        "load_image" | "load_texture" | "load_sprite" => {
            return Some(
                "images are read when the program is built: `HERO = Image(\"hero.png\")` at the top level"
                    .to_string(),
            );
        }
        "deg_to_rad" | "radians" => {
            return Some(
                "angles are in radians: multiply degrees by `Math::PI / 180.0`".to_string(),
            );
        }
        "rad_to_deg" | "degrees" => {
            return Some("angles are in radians: multiply by `180.0 / Math::PI`".to_string());
        }
        "lerp" | "mix" => {
            return Some("write `Math.lerp(a, b, t)`".to_string());
        }
        "lerp_angle" => {
            return Some("write `Math.lerp_angle(from, to, t)`".to_string());
        }
        "Camera" | "Camera2d" => {
            return Some(
                "the 2D camera type is `Camera2D`: write `Camera2D(x: 0, y: 0, zoom: 1.0, angle: 0.0)`"
                    .to_string(),
            );
        }
        _ => {}
    }
    let shape = match name {
        "Text" | "Label" | "print_text" => tir::Shape::Text,
        "Rect" | "Rectangle" => tir::Shape::Rect,
        "Circle" => tir::Shape::Circle,
        "Line" => tir::Shape::Line,
        "Triangle" => tir::Shape::Triangle,
        "Ellipse" => tir::Shape::Ellipse,
        _ => {
            let bare = name
                .strip_prefix("draw_")
                .or_else(|| name.strip_prefix("fill_"))
                .unwrap_or(name);
            tir::Shape::ALL
                .into_iter()
                .find(|shape| *shape != tir::Shape::Image && shape.name() == bare)?
        }
    };
    let what = match shape {
        tir::Shape::Rect => "a rectangle",
        tir::Shape::Circle => "a circle",
        tir::Shape::Line => "a line",
        tir::Shape::Triangle => "a triangle",
        tir::Shape::Text => "text",
        tir::Shape::Image => "an image",
        tir::Shape::Ellipse => "an ellipse",
    };
    Some(format!("{what} is drawn with `{}`", shape.form()))
}

fn mk(kind: tir::ExprKind, ty: Type, span: Span) -> tir::Expr {
    tir::Expr { kind, ty, span }
}

/// A read of a place, as a copy.
fn read(place: tir::Place) -> tir::Expr {
    let ty = place.ty.value_type();
    let span = place.span;
    mk(tir::ExprKind::Read(place), ty, span)
}

fn int_to_float(expr: tir::Expr) -> tir::Expr {
    let span = expr.span;
    mk(tir::ExprKind::IntToFloat(Box::new(expr)), Type::Float, span)
}

fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Float)
}

impl<'a> Checker<'a> {
    fn new(sources: &'a SourceMap) -> Checker<'a> {
        Checker {
            sources,
            errors: Vec::new(),
            tidy: Vec::new(),
            globals: HashMap::new(),
            fn_names: HashMap::new(),
            records: Vec::new(),
            enums: Vec::new(),
            components: Vec::new(),
            resources: Vec::new(),
            events: Vec::new(),
            consts: Vec::new(),
            const_items: Vec::new(),
            image_decls: Vec::new(),
            image_decl_limit_reported: false,
            funcs: Vec::new(),
            systems: Vec::new(),
            top: Vec::new(),
            top_vars: HashSet::new(),
            main: None,
            cx: FnCtx::new(BodyKind::Top),
            deferred_calls: false,
            builtins: None,
            first_draw: None,
            opens_window: false,
        }
    }

    /// The built-in declarations of the window, when the program has them.
    fn window(&self) -> Option<tir::Window> {
        let record = |name: &str| match self.globals.get(name) {
            Some((Global::Record(id), _)) => Some(*id),
            _ => None,
        };
        let event = |name: &str| match self.records[record(name)?.0].kind {
            tir::RecordKind::Event(id) => Some(id),
            _ => None,
        };
        let resource = |name: &str| match self.globals.get(name) {
            Some((Global::Resource(id), span)) if self.is_builtin(*span) => Some(*id),
            _ => None,
        };
        let enumeration = |name: &str| match self.globals.get(name) {
            Some((Global::Enum(id), _)) => Some(*id),
            _ => None,
        };
        Some(tir::Window {
            resource: resource("Window")?,
            view: resource("View")?,
            color: record("Color")?,
            filter: enumeration("Filter")?,
            resized: event("WindowResized")?,
            closed: event("WindowClosed")?,
            mouse: resource("Mouse")?,
            key: enumeration("Key")?,
            button: enumeration("MouseButton")?,
            key_pressed: event("KeyPressed")?,
            key_released: event("KeyReleased")?,
            mouse_pressed: event("MousePressed")?,
            mouse_released: event("MouseReleased")?,
            focused: event("WindowFocused")?,
            unfocused: event("WindowUnfocused")?,
        })
    }

    /// The built-in `Camera2D` record id, when the program names it.
    fn camera2d_id(&self) -> Option<RecordId> {
        match self.globals.get("Camera2D") {
            Some((Global::Record(id), span)) if self.is_builtin(*span) => Some(*id),
            _ => None,
        }
    }

    /// The built-in `Gradient` record id, when the program names it.
    fn gradient_id(&self) -> Option<RecordId> {
        match self.globals.get("Gradient") {
            Some((Global::Record(id), span)) if self.is_builtin(*span) => Some(*id),
            _ => None,
        }
    }

    /// The built-in `Blend` enum id, when the program names it.
    fn blend_id(&self) -> Option<EnumId> {
        match self.globals.get("Blend") {
            Some((Global::Enum(id), span)) if self.is_builtin(*span) => Some(*id),
            _ => None,
        }
    }

    /// The built-in `Color` record id, when the program names it.
    fn color_id(&self) -> Option<RecordId> {
        match self.globals.get("Color") {
            Some((Global::Record(id), span)) if self.is_builtin(*span) => Some(*id),
            _ => None,
        }
    }

    /// Whether a declaration is one of the built-in ones.
    fn is_builtin(&self, span: Span) -> bool {
        self.builtins == Some(span.file)
    }

    fn error(&mut self, diagnostic: Diagnostic) {
        self.errors.push(diagnostic);
    }

    fn err(&mut self, message: impl Into<String>, span: Span) {
        self.error(Diagnostic::new(message, span));
    }

    fn err_label(&mut self, message: impl Into<String>, span: Span, label: impl Into<String>) {
        self.error(Diagnostic::new(message, span).label(label));
    }

    /// Builds a deletion edit for empty `()` (and any immediately preceding
    /// ASCII horizontal whitespace back to `before_end`). Skips built-in files
    /// and empty parentheses containing a `#` comment.
    fn empty_parens_edit(&self, before_end: u32, parens: Span) -> Option<TextEdit> {
        if self.is_builtin(parens) {
            return None;
        }
        let bytes = self.sources.file(parens.file).text.as_bytes();
        let start = parens.start as usize;
        let end = parens.end as usize;
        if start + 2 > end || end > bytes.len() {
            return None;
        }
        if bytes[start + 1..end - 1].contains(&b'#') {
            return None;
        }
        let before = before_end as usize;
        let delete_start = if before <= start
            && bytes[before..start]
                .iter()
                .all(|b| matches!(b, b' ' | b'\t'))
        {
            before_end
        } else {
            parens.start
        };
        Some(TextEdit {
            file: parens.file,
            start: delete_start,
            end: parens.end,
            replacement: String::new(),
        })
    }

    /// Rejects empty `()` on a zero-parameter `def` and records a `def_parens`
    /// tidy change when safe.
    pub(super) fn reject_empty_def_parens(&mut self, name: &ast::Ident, parens: Span) {
        self.err_label(
            format!("`{}` takes no parameters", name.name),
            parens,
            format!("write `def {}` without parentheses", name.name),
        );
        if let Some(edit) = self.empty_parens_edit(name.span.end, parens) {
            self.tidy.push(TidyChange {
                rule: "def_parens",
                message: format!("removed `()` on `def {}`", name.name),
                place: parens,
                edits: vec![edit],
            });
        }
    }

    /// Rejects empty `()` on a resolved zero-argument call or member and
    /// records a `call_parens` tidy change when safe.
    pub(super) fn reject_empty_call_parens(
        &mut self,
        callee_label: &str,
        tidy_label: &str,
        callee_end: u32,
        parens: Span,
        optional_args: bool,
        bare_hint: Option<&str>,
    ) {
        let message = if optional_args {
            format!("`{callee_label}` with no arguments takes no parentheses")
        } else {
            format!("`{callee_label}` takes no arguments")
        };
        let label = match bare_hint {
            Some(hint) => format!("write `{hint}` without parentheses"),
            None => "call it without parentheses".to_string(),
        };
        self.err_label(message, parens, label);
        if let Some(edit) = self.empty_parens_edit(callee_end, parens) {
            self.tidy.push(TidyChange {
                rule: "call_parens",
                message: format!("removed `()` on `{tidy_label}`"),
                place: parens,
                edits: vec![edit],
            });
        }
    }

    /// Rejects empty `()` on a resolved zero-argument method or `do`-block loop
    /// using `util::describe(recv)` for the bare hint and tidy label when
    /// available.
    pub(super) fn reject_empty_member_parens(
        &mut self,
        recv: &ast::Expr,
        name: &ast::Ident,
        parens: Span,
        optional_args: bool,
    ) {
        let described = util::describe(recv).map(|r| format!("{r}.{}", name.name));
        let tidy_label = described.as_deref().unwrap_or(&name.name);
        self.reject_empty_call_parens(
            &name.name,
            tidy_label,
            name.span.end,
            parens,
            optional_args,
            described.as_deref(),
        );
    }

    /// Records a `call_parens` tidy change for a field or query called with
    /// empty `()` (its existing diagnostic was already reported by the caller).
    pub(super) fn record_field_empty_parens_tidy(
        &mut self,
        label: &str,
        name_end: u32,
        parens: Span,
    ) {
        if let Some(edit) = self.empty_parens_edit(name_end, parens) {
            self.tidy.push(TidyChange {
                rule: "call_parens",
                message: format!("removed `()` on `{label}`"),
                place: parens,
                edits: vec![edit],
            });
        }
    }

    /// Rejects command parentheses on `puts`, `print`, `emit`, or `spawn`, and
    /// records a `command_parens` tidy change when safe.
    pub(super) fn reject_command_parens(
        &mut self,
        keyword: &str,
        parens: Span,
        empty: bool,
        bare_first_arg: bool,
    ) {
        let (message, label) = if empty {
            let msg = if keyword == "spawn" {
                "`spawn` with no arguments takes no parentheses".to_string()
            } else {
                format!("`{keyword}` takes no parentheses")
            };
            (msg, format!("write `{keyword}` without parentheses"))
        } else {
            let label = if bare_first_arg {
                format!("write `{keyword} …` without parentheses")
            } else {
                format!("write `{keyword} (…)` with a space or bind the value first")
            };
            (format!("`{keyword}` takes no parentheses"), label)
        };
        self.err_label(message, parens, label);

        if self.is_builtin(parens) {
            return;
        }
        let bytes = self.sources.file(parens.file).text.as_bytes();
        let start = parens.start as usize;
        let end = parens.end as usize;
        if start + 2 > end || end > bytes.len() {
            return;
        }
        if empty {
            if bytes[start + 1..end - 1].contains(&b'#') {
                return;
            }
            if keyword == "spawn" {
                let after = &bytes[end..];
                let ws = after
                    .iter()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
                if ws > 0 && after.get(ws) == Some(&b'[') {
                    return;
                }
            }
            self.tidy.push(TidyChange {
                rule: "command_parens",
                message: format!("removed `()` on `{keyword}`"),
                place: parens,
                edits: vec![TextEdit {
                    file: parens.file,
                    start: parens.start,
                    end: parens.end,
                    replacement: String::new(),
                }],
            });
            return;
        }
        if !bare_first_arg || bytes[start..end].iter().any(|b| matches!(b, b'\n' | b'\r')) {
            return;
        }
        let mut arg_start = start + 1;
        while arg_start < end - 1 && matches!(bytes[arg_start], b' ' | b'\t') {
            arg_start += 1;
        }
        let mut arg_end = end - 1;
        while arg_end > arg_start && matches!(bytes[arg_end - 1], b' ' | b'\t') {
            arg_end -= 1;
        }
        self.tidy.push(TidyChange {
            rule: "command_parens",
            message: format!("removed parentheses on `{keyword}`"),
            place: parens,
            edits: vec![
                TextEdit {
                    file: parens.file,
                    start: parens.start,
                    end: arg_start as u32,
                    replacement: " ".to_string(),
                },
                TextEdit {
                    file: parens.file,
                    start: arg_end as u32,
                    end: parens.end,
                    replacement: String::new(),
                },
            ],
        });
    }

    /// Reports an unknown name, suggesting the closest candidate.
    fn unknown(&mut self, message: String, span: Span, name: &str, candidates: &[String]) {
        let mut diagnostic = Diagnostic::new(message, span);
        if let Some(close) = util::closest(name, candidates.iter().map(String::as_str)) {
            diagnostic = diagnostic.label(format!("did you mean `{close}`?"));
        }
        self.error(diagnostic);
    }

    fn mismatch(&mut self, expected: &Type, found: &Type, span: Span, label: Option<String>) {
        let message = format!(
            "expected `{}`, found `{}`",
            self.type_name(expected),
            self.type_name(found)
        );
        let label = label.or_else(|| {
            (*expected == Type::Int && *found == Type::Float).then(|| FLOAT_TO_INT.to_string())
        });
        let mut diagnostic = Diagnostic::new(message, span);
        if let Some(label) = label {
            diagnostic = diagnostic.label(label);
        }
        self.error(diagnostic);
    }

    /// The source text of a span, when it is short and on one line.
    fn snippet(&self, span: Span) -> Option<&str> {
        let text = &self.sources.file(span.file).text;
        let text = text.get(span.start as usize..span.end as usize)?;
        (text.chars().count() <= 40 && !text.contains('\n')).then_some(text)
    }

    /// Reports a name that ends in `?` or `!` where only function and
    /// method names may. `what` is "variable", "parameter", …
    fn plain_name(&mut self, what: &str, name: &str, span: Span) {
        if let Some(mark) = name.chars().last().filter(|c| matches!(c, '?' | '!')) {
            self.err_label(
                format!("{what} name `{name}` can't end in `{mark}`"),
                span,
                "only function and method names can",
            );
        }
    }

    /// Opens the scope of a block. `construct` names what the block
    /// belongs to: "the `if`".
    fn push_scope(&mut self, construct: Option<&'static str>) {
        self.cx.scopes.push(Scope::new(construct));
    }

    /// Closes the innermost scope and remembers its variables, so that a
    /// later use of one can be explained.
    fn pop_scope(&mut self) {
        let Some(scope) = self.cx.scopes.pop() else {
            return;
        };
        if let Some(construct) = scope.construct {
            for (name, local) in scope.names {
                self.cx.ended.push(Ended {
                    name,
                    local,
                    construct,
                });
            }
        }
    }

    /// A type as it is written in source.
    fn type_name(&self, ty: &Type) -> String {
        match ty {
            Type::Void => "nothing".to_string(),
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::String => "String".to_string(),
            Type::Entity => "Entity".to_string(),
            Type::Image => "Image".to_string(),
            Type::Compact(c) => c.name().to_string(),
            Type::List(elem) => format!("[{}]", self.type_name(elem)),
            Type::Record(id) => self.records[id.0].name.clone(),
            Type::Enum(id) => self.enums[id.0].name.clone(),
        }
    }

    /// "a struct", "a tag", … for a capitalized name that is defined.
    fn global_kind(&self, global: Global) -> &'static str {
        match global {
            Global::Record(id) => match self.records[id.0].kind {
                tir::RecordKind::Struct => "a struct",
                tir::RecordKind::Component(_) => "a component",
                tir::RecordKind::Event(_) => "an event",
            },
            Global::Enum(_) => "an enum",
            Global::Tag(_) => "a tag",
            Global::Resource(_) => "a resource",
            Global::Const(_) => "a constant",
            Global::Sheet(_) => "a sheet",
        }
    }

    fn global(&self, name: &str) -> Option<Global> {
        self.globals.get(name).map(|(global, _)| *global)
    }

    fn field_index(&self, record: RecordId, name: &str) -> Option<usize> {
        self.records[record.0]
            .fields
            .iter()
            .position(|f| f.name == name)
    }

    fn method(&self, record: RecordId, name: &str) -> Option<FuncId> {
        self.records[record.0]
            .methods
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
    }

    /// Creates a local in the innermost scope. With no type it is poisoned:
    /// uses of it check as failed expressions.
    fn declare_local(
        &mut self,
        name: &str,
        span: Span,
        ty: Option<Type>,
        kind: tir::LocalKind,
        readonly: Option<ReadOnly>,
    ) -> LocalId {
        let id = self.hidden_local(name, ty.clone().unwrap_or(Type::Void), kind);
        let meta = &mut self.cx.meta[id.0];
        meta.poisoned = ty.is_none();
        meta.readonly = readonly;
        meta.span = span;
        self.cx
            .scopes
            .last_mut()
            .expect("a body always has a scope")
            .names
            .push((name.to_string(), id));
        id
    }

    /// Creates a local that no name in scope refers to.
    fn hidden_local(&mut self, name: &str, ty: Type, kind: tir::LocalKind) -> LocalId {
        let id = LocalId(self.cx.locals.len());
        self.cx.locals.push(tir::Local {
            name: name.to_string(),
            ty,
            kind,
        });
        self.cx.meta.push(LocalMeta {
            poisoned: false,
            readonly: None,
            written: false,
            span: Span::new(crate::source::FileId(0), 0, 0),
            block_param: false,
        });
        id
    }

    /// Turns the collected declarations into the typed program, or returns
    /// the errors in source order.
    fn finish(mut self) -> Result<tir::Program, Vec<Diagnostic>> {
        if !self.errors.is_empty() {
            let mut errors = std::mem::take(&mut self.errors);
            errors.sort_by_key(|d| (d.span.file.0, d.span.start, d.span.end));
            errors.dedup_by(|a, b| a.span == b.span && a.message == b.message);
            return Err(errors);
        }

        const CHECKED: &str = "a program without errors is fully typed";
        let window = self.window();
        let camera2d = self.camera2d_id();
        let gradient = self.gradient_id();
        let rets: Vec<Type> = self
            .funcs
            .iter()
            .map(|f| match &f.ret {
                RetState::Known(Some(ty)) => ty.clone(),
                _ => panic!("{CHECKED}"),
            })
            .collect();

        let mut funcs: Vec<tir::Func> = Vec::new();
        for (f, ret) in self.funcs.into_iter().zip(&rets) {
            funcs.push(tir::Func {
                name: f.name,
                owner: f.owner,
                params: f.param_locals,
                ret: ret.clone(),
                body: f.body.expect(CHECKED),
                span: f.decl.span,
            });
        }
        let system_decls: Vec<&ast::SystemDecl> = self.systems.iter().map(|s| s.decl).collect();
        let mut systems: Vec<tir::System> = self
            .systems
            .into_iter()
            .map(|s| {
                let has = |kind: ast::SystemClauseKind| {
                    s.decl.clauses.iter().any(|clause| clause.kind == kind)
                };
                tir::System {
                    name: s.decl.name.name.clone(),
                    gpu: s.decl.gpu,
                    strict: s.decl.gpu && s.decl.strict.is_some(),
                    render: s.decl.render,
                    guard: has(ast::SystemClauseKind::When).then(|| s.guard.expect(CHECKED)),
                    layer: has(ast::SystemClauseKind::Layer).then(|| s.layer.expect(CHECKED)),
                    camera: has(ast::SystemClauseKind::Camera).then(|| s.camera.expect(CHECKED)),
                    filter: has(ast::SystemClauseKind::Filter).then(|| s.filter.expect(CHECKED)),
                    blend: s.blend,
                    clause_order: s.clause_order,
                    body: s.body.expect(CHECKED),
                    span: s.decl.span,
                }
            })
            .collect();
        let mut main = self.main.expect(CHECKED);

        if self.deferred_calls {
            let mut set_call_type = |node: walk::Node<'_>| {
                if let walk::Node::Expr(expr) = node
                    && let tir::ExprKind::Call { func, .. } = &expr.kind
                {
                    expr.ty = rets[func.0].clone();
                }
            };
            for func in &mut funcs {
                walk::block(&mut func.body.block, &mut set_call_type);
            }
            for system in &mut systems {
                system.visit_header_bodies_mut(|_, body| {
                    walk::block(&mut body.block, &mut set_call_type);
                });
                walk::block(&mut system.body.block, &mut set_call_type);
            }
            walk::block(&mut main.block, &mut set_call_type);
        }

        let records = self
            .records
            .into_iter()
            .map(|r| tir::Record {
                name: r.name,
                kind: r.kind,
                fields: r
                    .fields
                    .into_iter()
                    .map(|f| tir::Field {
                        name: f.name,
                        ty: f.ty.expect(CHECKED),
                    })
                    .collect(),
            })
            .collect();
        let enums = self
            .enums
            .into_iter()
            .map(|e| tir::Enum {
                name: e.name,
                variants: e.variants,
            })
            .collect();
        let resources = self
            .resources
            .into_iter()
            .map(|r| tir::Resource {
                name: r.name,
                fields: r
                    .fields
                    .into_iter()
                    .map(|f| tir::ResourceField {
                        name: f.name,
                        ty: f.ty.expect(CHECKED),
                        init: match f.default {
                            DefaultState::Done(Some(init)) => init,
                            _ => panic!("{CHECKED}"),
                        },
                    })
                    .collect(),
            })
            .collect();
        let known_ints: Vec<Option<i64>> = self
            .consts
            .iter()
            .map(|c| match c.state {
                ConstState::Done { int, .. } => int,
                _ => None,
            })
            .collect();
        let consts = self
            .consts
            .into_iter()
            .map(|c| match c.state {
                ConstState::Done {
                    init: Some(init), ..
                } => tir::Const {
                    name: c.name,
                    ty: init.ty.clone(),
                    init,
                },
                _ => panic!("{CHECKED}"),
            })
            .collect();

        let images = self
            .image_decls
            .into_iter()
            .map(|decl| match decl.state {
                images::ImageState::HeaderOk {
                    path,
                    width,
                    height,
                    cell_width,
                    cell_height,
                    columns,
                    frames,
                    offset,
                    rgba,
                    ..
                } => tir::ImageDecl {
                    name: decl.name,
                    span: decl.span,
                    kind: decl.kind,
                    path,
                    width,
                    height,
                    cell_width,
                    cell_height,
                    columns,
                    frames,
                    offset,
                    rgba,
                },
                _ => panic!("{CHECKED}"),
            })
            .collect();

        let mut program = tir::Program {
            records,
            enums,
            components: self.components,
            resources,
            events: self.events,
            consts,
            funcs,
            summaries: Vec::new(),
            systems,
            main,
            window,
            camera2d,
            gradient,
            images,
            capabilities: tir::Capabilities::default(),
        };
        let mut errors = Vec::new();
        if !self.opens_window {
            if let Some((span, shape)) = self.first_draw {
                errors.push(
                    Diagnostic::new(
                        format!(
                            "nothing opens a window for `Draw.{}` to draw in",
                            shape.name()
                        ),
                        span,
                    )
                    .label("open one with `Window.open(title, width, height)`"),
                );
            } else if let Some((system, decl)) = program
                .systems
                .iter()
                .zip(&system_decls)
                .find(|(system, _)| system.render)
            {
                let header = match (system.strict, system.gpu) {
                    (true, true) => "strict gpu render system",
                    (false, true) => "gpu render system",
                    _ => "render system",
                };
                errors.push(
                    Diagnostic::new(
                        format!(
                            "nothing opens a window for `{header} {}` to draw in",
                            system.name
                        ),
                        decl.name.span,
                    )
                    .label("open one with `Window.open(title, width, height)`"),
                );
            }
        }
        errors.extend(render::check(&program));
        errors.extend(render::check_light(&program));
        errors.extend(gpu::check(&mut program, &system_decls, &known_ints));
        if errors.is_empty() {
            overwrite::mark(&mut program);
            effects::analyze(&mut program);
            program.capabilities = tir::Capabilities::of(&program);
            Ok(program)
        } else {
            errors.sort_by_key(|d| (d.span.file.0, d.span.start, d.span.end));
            errors.dedup_by(|a, b| a.span == b.span && a.message == b.message);
            Err(errors)
        }
    }
}
