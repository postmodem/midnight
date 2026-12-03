//! Render-phase rules and read-only isolation, checked on the typed program.
//!
//! - `Draw.*` statements and `Time.alpha` reads are valid only inside
//!   `render system`, `gpu render system` and `strict gpu render system`
//!   declarations, and inside `def`s reachable only from render systems.
//! - Render systems and every `def` they call are strictly read-only over
//!   simulation state: no writes to components, resources or `Time.dt`, no
//!   structural ECS operations, no `emit` or `on`, no `rand` or `srand`, no
//!   `puts` or `print`, and no wall-clock or lifecycle calls.
//! - Any `def` (even uncalled) that directly or transitively combines a
//!   render-only construct with a render-forbidden effect is rejected.

use std::collections::VecDeque;

use crate::diag::Diagnostic;
use crate::source::Span;
use crate::tir::{
    Block, Builtin, ComponentId, CompoundOp, Expr, ExprKind, FuncId, Local, LocalKind, Place,
    PlaceKind, Program, ResourceId, Shape, Stmt, StmtKind, SystemClauseKind, TimeField, Type,
};

use super::util;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RenderOnlyKind {
    Draw(Shape),
    TimeAlpha,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForbiddenKind {
    ComponentWrite(ComponentId),
    ResourceWrite(ResourceId),
    TimeDtWrite,
    Spawn,
    Add,
    Remove,
    Despawn,
    Emit,
    On,
    Rand,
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
}

impl ForbiddenKind {
    fn diagnostic(self, program: &Program) -> (String, String) {
        match self {
            ForbiddenKind::ComponentWrite(id) => (
                format!(
                    "a `render system` cannot modify component `{}`",
                    program.components[id.0].name
                ),
                "render systems are read-only; move state changes into a `system`".to_string(),
            ),
            ForbiddenKind::ResourceWrite(id) => {
                let name = &program.resources[id.0].name;
                let label = if program.window.is_some_and(|w| w.resource == id) {
                    "set `Window.background` at top level or in a `system`"
                } else if program.window.is_some_and(|w| w.view == id) {
                    "set `View.letterbox` and `View.filter` at top level or in a `system`"
                } else {
                    "render systems are read-only; move state changes into a `system`"
                };
                (
                    format!("a `render system` cannot modify resource `{name}`"),
                    label.to_string(),
                )
            }
            ForbiddenKind::TimeDtWrite => (
                "a `render system` cannot modify `Time.dt`".to_string(),
                "render systems are read-only; set `Time.dt` at top level or in a `system`"
                    .to_string(),
            ),
            ForbiddenKind::Spawn => (
                "`spawn` cannot be used in a `render system`".to_string(),
                "render systems are read-only; move structural changes into a `system`".to_string(),
            ),
            ForbiddenKind::Add => (
                "`add` cannot be used in a `render system`".to_string(),
                "render systems are read-only; move structural changes into a `system`".to_string(),
            ),
            ForbiddenKind::Remove => (
                "`remove` cannot be used in a `render system`".to_string(),
                "render systems are read-only; move structural changes into a `system`".to_string(),
            ),
            ForbiddenKind::Despawn => (
                "`despawn` cannot be used in a `render system`".to_string(),
                "render systems are read-only; move structural changes into a `system`".to_string(),
            ),
            ForbiddenKind::Emit => (
                "`emit` cannot be used in a `render system`".to_string(),
                "render systems are read-only; emit events in a `system`".to_string(),
            ),
            ForbiddenKind::On => (
                "`on` cannot be used in a `render system`".to_string(),
                "handle events in a `system` and store state in components or resources"
                    .to_string(),
            ),
            ForbiddenKind::Rand => (
                "`rand` cannot be used in a `render system`".to_string(),
                "compute random values in a `system` so rendering stays repeatable".to_string(),
            ),
            ForbiddenKind::Srand => (
                "`srand` cannot be used in a `render system`".to_string(),
                "seed random numbers at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::Puts => (
                "`puts` cannot be used in a `render system`".to_string(),
                "render systems cannot write output; print from a `system`".to_string(),
            ),
            ForbiddenKind::Print => (
                "`print` cannot be used in a `render system`".to_string(),
                "render systems cannot write output; print from a `system`".to_string(),
            ),
            ForbiddenKind::Clock => (
                "`clock` cannot be used in a `render system`".to_string(),
                "read `Time` for simulation time instead".to_string(),
            ),
            ForbiddenKind::Sleep => (
                "`sleep` cannot be used in a `render system`".to_string(),
                "render systems cannot pause the program".to_string(),
            ),
            ForbiddenKind::Exit => (
                "`exit` cannot be used in a `render system`".to_string(),
                "end the program at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::WorldStop => (
                "`World.stop` cannot be used in a `render system`".to_string(),
                "control the world at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::WorldTick => (
                "`World.tick` cannot be used in a `render system`".to_string(),
                "control the world at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::WorldRun => (
                "`World.run` cannot be used in a `render system`".to_string(),
                "control the world at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::WindowOpen => (
                "`Window.open` cannot be used in a `render system`".to_string(),
                "open the window from top-level code".to_string(),
            ),
            ForbiddenKind::ViewFit => (
                "`View.fit` cannot be used in a `render system`".to_string(),
                "set the view at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::ViewInteger => (
                "`View.integer` cannot be used in a `render system`".to_string(),
                "set the view at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::ViewExpand => (
                "`View.expand` cannot be used in a `render system`".to_string(),
                "set the view at top level or in a `system`".to_string(),
            ),
            ForbiddenKind::ViewReset => (
                "`View.reset` cannot be used in a `render system`".to_string(),
                "set the view at top level or in a `system`".to_string(),
            ),
        }
    }

    fn clause_diagnostic(self, clause: SystemClauseKind, program: &Program) -> (String, String) {
        let (in_clause, role) = match clause {
            SystemClauseKind::When => ("a `when:` guard".to_string(), "system guards"),
            _ => (
                format!("a `{}:` clause", clause.name()),
                "system header clauses",
            ),
        };
        match self {
            ForbiddenKind::ComponentWrite(id) => (
                format!(
                    "{in_clause} cannot modify component `{}`",
                    program.components[id.0].name
                ),
                format!("{role} are read-only; move state changes into a system body"),
            ),
            ForbiddenKind::ResourceWrite(id) => (
                format!(
                    "{in_clause} cannot modify resource `{}`",
                    program.resources[id.0].name
                ),
                format!("{role} are read-only; move state changes into a system body"),
            ),
            ForbiddenKind::TimeDtWrite => (
                format!("{in_clause} cannot modify `Time.dt`"),
                format!("{role} are read-only; move state changes into a system body"),
            ),
            ForbiddenKind::Spawn => (
                format!("`spawn` cannot be used in {in_clause}"),
                format!("{role} are read-only; make structural changes in a system body"),
            ),
            ForbiddenKind::Add => (
                format!("`add` cannot be used in {in_clause}"),
                format!("{role} are read-only; make structural changes in a system body"),
            ),
            ForbiddenKind::Remove => (
                format!("`remove` cannot be used in {in_clause}"),
                format!("{role} are read-only; make structural changes in a system body"),
            ),
            ForbiddenKind::Despawn => (
                format!("`despawn` cannot be used in {in_clause}"),
                format!("{role} are read-only; make structural changes in a system body"),
            ),
            ForbiddenKind::Emit => (
                format!("`emit` cannot be used in {in_clause}"),
                format!("{role} are read-only; handle events in a system body"),
            ),
            ForbiddenKind::On => (
                format!("`on` cannot be used in {in_clause}"),
                format!("{role} are read-only; handle events in a system body"),
            ),
            ForbiddenKind::Rand => (
                format!("`rand` cannot be used in {in_clause}"),
                format!("{role} must not advance random state"),
            ),
            ForbiddenKind::Srand => (
                format!("`srand` cannot be used in {in_clause}"),
                format!("{role} must not advance random state"),
            ),
            ForbiddenKind::Puts => (
                format!("`puts` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::Print => (
                format!("`print` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::Clock => (
                format!("`clock` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::Sleep => (
                format!("`sleep` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::Exit => (
                format!("`exit` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::WorldStop => (
                format!("`World.stop` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::WorldTick => (
                format!("`World.tick` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::WorldRun => (
                format!("`World.run` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::WindowOpen => (
                format!("`Window.open` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::ViewFit => (
                format!("`View.fit` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::ViewInteger => (
                format!("`View.integer` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::ViewExpand => (
                format!("`View.expand` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
            ForbiddenKind::ViewReset => (
                format!("`View.reset` cannot be used in {in_clause}"),
                format!("{role} must be read-only"),
            ),
        }
    }

    fn note_phrase(self, program: &Program) -> String {
        match self {
            ForbiddenKind::ComponentWrite(id) => {
                format!("modifies component `{}`", program.components[id.0].name)
            }
            ForbiddenKind::ResourceWrite(id) => {
                format!("modifies resource `{}`", program.resources[id.0].name)
            }
            ForbiddenKind::TimeDtWrite => "modifies `Time.dt`".to_string(),
            ForbiddenKind::Spawn => "uses `spawn`".to_string(),
            ForbiddenKind::Add => "uses `add`".to_string(),
            ForbiddenKind::Remove => "uses `remove`".to_string(),
            ForbiddenKind::Despawn => "uses `despawn`".to_string(),
            ForbiddenKind::Emit => "uses `emit`".to_string(),
            ForbiddenKind::On => "uses `on`".to_string(),
            ForbiddenKind::Rand => "uses `rand`".to_string(),
            ForbiddenKind::Srand => "uses `srand`".to_string(),
            ForbiddenKind::Puts => "uses `puts`".to_string(),
            ForbiddenKind::Print => "uses `print`".to_string(),
            ForbiddenKind::Clock => "uses `clock`".to_string(),
            ForbiddenKind::Sleep => "uses `sleep`".to_string(),
            ForbiddenKind::Exit => "uses `exit`".to_string(),
            ForbiddenKind::WorldStop => "uses `World.stop`".to_string(),
            ForbiddenKind::WorldTick => "uses `World.tick`".to_string(),
            ForbiddenKind::WorldRun => "uses `World.run`".to_string(),
            ForbiddenKind::WindowOpen => "uses `Window.open`".to_string(),
            ForbiddenKind::ViewFit => "uses `View.fit`".to_string(),
            ForbiddenKind::ViewInteger => "uses `View.integer`".to_string(),
            ForbiddenKind::ViewExpand => "uses `View.expand`".to_string(),
            ForbiddenKind::ViewReset => "uses `View.reset`".to_string(),
        }
    }
}

#[derive(Clone, Copy)]
enum Event {
    RenderOnly(RenderOnlyKind, Span),
    Forbidden(ForbiddenKind, Span),
    Call(FuncId, Span),
}

#[derive(Clone, PartialEq, Eq)]
struct RenderOnlyHit {
    kind: RenderOnlyKind,
    origin: FuncId,
    span: Span,
    /// Functions called from the summarized function down to `origin`
    /// (empty when `origin` is the summarized function itself).
    path: Vec<FuncId>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ForbiddenHit {
    kind: ForbiddenKind,
    origin: FuncId,
    span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReachKind {
    RenderSystem,
    Clause(SystemClauseKind),
}

#[derive(Clone)]
struct ReadOnlyReach<'p> {
    kind: ReachKind,
    system: &'p str,
    call: Span,
    path: Vec<FuncId>,
}

fn func_name(program: &Program, id: FuncId) -> String {
    let func = &program.funcs[id.0];
    match func.owner {
        Some(owner) => format!("{}.{}", program.records[owner.0].name, func.name),
        None => func.name.clone(),
    }
}

fn hit_note(program: &Program, callee: FuncId, hit: &RenderOnlyHit, note_what: &str) -> String {
    let callee_name = func_name(program, callee);
    let origin_name = func_name(program, hit.origin);
    if hit.path.is_empty() {
        format!("`{origin_name}` {note_what}")
    } else if hit.path.len() == 1 {
        format!("`{callee_name}` calls `{origin_name}`, which {note_what}")
    } else {
        let through: Vec<String> = hit.path[..hit.path.len() - 1]
            .iter()
            .map(|f| func_name(program, *f))
            .collect();
        format!(
            "`{callee_name}` reaches `{origin_name}` through {}, which {note_what}",
            util::name_list(&through)
        )
    }
}

/// Checks render-phase reachability and read-only purity across render systems,
/// `when:` guards, and the typed program.
pub(super) fn check(program: &Program) -> Vec<Diagnostic> {
    let direct: Vec<Vec<Event>> = program
        .funcs
        .iter()
        .map(|f| scan_block(program, &f.body.locals, &f.body.block))
        .collect();

    let func_render_only = compute_render_only(&direct, |_| true);
    let func_draws = compute_render_only(&direct, |k| matches!(k, RenderOnlyKind::Draw(_)));
    let func_alpha = compute_render_only(&direct, |k| matches!(k, RenderOnlyKind::TimeAlpha));
    let func_forbidden = compute_forbidden(&direct);

    let mut errors = Vec::new();
    let mut readonly_reached = vec![false; program.funcs.len()];

    // 1. Simulation systems and top-level code: forbid Draw.* and Time.alpha
    //    directly and transitively through called functions.
    for system in &program.systems {
        if !system.render {
            let events = scan_block(program, &system.body.locals, &system.body.block);
            check_sim_events(program, &events, &func_render_only, &mut errors);
        }
    }
    let main_events = scan_block(program, &program.main.locals, &program.main.block);
    check_sim_events(program, &main_events, &func_render_only, &mut errors);

    // 2. System header clauses (`when:`, `layer:`, `camera:`, `filter:`) and
    //    render systems (plus every function they reach): forbid simulation
    //    mutations and effects; in header clauses, also forbid `Draw.*`
    //    everywhere and `Time.alpha` on simulation systems.
    let mut queue: VecDeque<(FuncId, ReadOnlyReach<'_>)> = VecDeque::new();
    for system in &program.systems {
        for (clause_kind, clause_body) in system.header_bodies() {
            let in_clause = match clause_kind {
                SystemClauseKind::When => "a `when:` guard".to_string(),
                _ => format!("a `{}:` clause", clause_kind.name()),
            };
            let events = scan_block(program, &clause_body.locals, &clause_body.block);
            for event in events {
                match event {
                    Event::Forbidden(kind, span) => {
                        let (msg, label) = kind.clause_diagnostic(clause_kind, program);
                        errors.push(Diagnostic::new(msg, span).label(label));
                    }
                    Event::RenderOnly(RenderOnlyKind::Draw(shape), span) => {
                        errors.push(
                            Diagnostic::new(
                                format!("`Draw.{}` cannot be used in {in_clause}", shape.name()),
                                span,
                            )
                            .label("move drawing into the body of a `render system`"),
                        );
                    }
                    Event::RenderOnly(RenderOnlyKind::TimeAlpha, span) if !system.render => {
                        errors.push(
                            Diagnostic::new(
                                "`Time.alpha` can only be read in a `render system`",
                                span,
                            )
                            .label("interpolation `Time.alpha` is only available during rendering"),
                        );
                    }
                    Event::RenderOnly(RenderOnlyKind::TimeAlpha, _) => {}
                    Event::Call(callee, call_span) => {
                        if let Some(hit) = &func_draws[callee.0] {
                            let callee_name = func_name(program, callee);
                            let note = hit_note(program, callee, hit, "draws here");
                            errors.push(
                                Diagnostic::new(
                                    format!(
                                        "`{callee_name}` draws and cannot be called from {in_clause}"
                                    ),
                                    call_span,
                                )
                                .label(format!("called from {in_clause} here"))
                                .note(note, hit.span),
                            );
                        }
                        if !system.render
                            && let Some(hit) = &func_alpha[callee.0]
                        {
                            let callee_name = func_name(program, callee);
                            let note = hit_note(program, callee, hit, "reads `Time.alpha` here");
                            errors.push(
                                Diagnostic::new(
                                    format!(
                                        "`{callee_name}` reads `Time.alpha` and can only be called from a `render system`"
                                    ),
                                    call_span,
                                )
                                .label("called from simulation code here")
                                .note(note, hit.span),
                            );
                        }
                        if !readonly_reached[callee.0] {
                            readonly_reached[callee.0] = true;
                            queue.push_back((
                                callee,
                                ReadOnlyReach {
                                    kind: ReachKind::Clause(clause_kind),
                                    system: &system.name,
                                    call: call_span,
                                    path: vec![callee],
                                },
                            ));
                        }
                    }
                }
            }
        }
        if !system.render {
            continue;
        }
        let events = scan_block(program, &system.body.locals, &system.body.block);
        for event in events {
            match event {
                Event::Forbidden(kind, span) => {
                    let (msg, label) = kind.diagnostic(program);
                    errors.push(Diagnostic::new(msg, span).label(label));
                }
                Event::Call(callee, call_span) => {
                    if !readonly_reached[callee.0] {
                        readonly_reached[callee.0] = true;
                        queue.push_back((
                            callee,
                            ReadOnlyReach {
                                kind: ReachKind::RenderSystem,
                                system: &system.name,
                                call: call_span,
                                path: vec![callee],
                            },
                        ));
                    }
                }
                Event::RenderOnly(..) => {}
            }
        }
    }
    while let Some((func_id, reach)) = queue.pop_front() {
        for &event in &direct[func_id.0] {
            match event {
                Event::Forbidden(kind, span) => {
                    let (msg, label) = match reach.kind {
                        ReachKind::RenderSystem => kind.diagnostic(program),
                        ReachKind::Clause(clause) => kind.clause_diagnostic(clause, program),
                    };
                    let mut diag = Diagnostic::new(msg, span).label(label);
                    let (last, through) = reach.path.split_last().expect("a path has a function");
                    let name = func_name(program, *last);
                    let origin = match reach.kind {
                        ReachKind::RenderSystem => format!("render system `{}`", reach.system),
                        ReachKind::Clause(SystemClauseKind::When) => {
                            format!("`when:` guard of `{}`", reach.system)
                        }
                        ReachKind::Clause(clause) => {
                            format!("`{}:` clause of `{}`", clause.name(), reach.system)
                        }
                    };
                    let note = if through.is_empty() {
                        format!("{origin} calls `{name}` here")
                    } else {
                        let names: Vec<String> =
                            through.iter().map(|f| func_name(program, *f)).collect();
                        format!(
                            "{origin} reaches `{name}` from here, through {}",
                            util::name_list(&names)
                        )
                    };
                    diag = diag.note(note, reach.call);
                    errors.push(diag);
                }
                Event::Call(callee, _) => {
                    if !readonly_reached[callee.0] {
                        readonly_reached[callee.0] = true;
                        let mut next = reach.clone();
                        next.path.push(callee);
                        queue.push_back((callee, next));
                    }
                }
                Event::RenderOnly(..) => {}
            }
        }
    }

    // 3. Functions (even uncalled) that combine a render-only construct with a
    //    render-forbidden effect can never be called from either phase.
    for (i, func) in program.funcs.iter().enumerate() {
        if readonly_reached[i] {
            continue;
        }
        let (Some(ro), Some(forb)) = (&func_render_only[i], &func_forbidden[i]) else {
            continue;
        };
        let id = FuncId(i);
        // Skip wrappers whose render-only and forbidden effects both come from
        // the same already-contradictory callee.
        if ro.origin != id && forb.origin != id && ro.origin == forb.origin {
            continue;
        }
        let name = func_name(program, id);
        let ro_what = match ro.kind {
            RenderOnlyKind::Draw(_) => "draws",
            RenderOnlyKind::TimeAlpha => "reads `Time.alpha`",
        };
        let ro_note = format!("`{}` {ro_what} here", func_name(program, ro.origin));
        let forb_note = format!(
            "`{}` {} here",
            func_name(program, forb.origin),
            forb.kind.note_phrase(program)
        );
        errors.push(
            Diagnostic::new(
                format!("`{name}` both {ro_what} and cannot run in a `render system`"),
                func.span,
            )
            .label("a function that draws or reads `Time.alpha` must be read-only")
            .note(ro_note, ro.span)
            .note(forb_note, forb.span),
        );
    }

    errors
}

/// A draw a light system may not make, and a call, in one body.
enum LightEvent {
    /// The message, label and place of the error.
    Offense(&'static str, &'static str, Span),
    Call(FuncId, Span),
}

/// The draws a light system may not make (`z:`, `Draw.text`, `Draw.image`)
/// and the calls, in written order.
fn light_events(block: &Block) -> Vec<LightEvent> {
    let mut events = Vec::new();
    crate::tir::visit::block(block, &mut |node| match node {
        crate::tir::visit::Node::Stmt(Stmt {
            kind: StmtKind::Draw { shape, z, head, .. },
            ..
        }) => match shape {
            Shape::Text => events.push(LightEvent::Offense(
                "`Draw.text` can't be drawn in a `blend: Blend::Add` system",
                "light is drawn with shapes: draw the text in a system without `blend:`",
                *head,
            )),
            Shape::Image => events.push(LightEvent::Offense(
                "`Draw.image` can't be drawn in a `blend: Blend::Add` system",
                "light is drawn with shapes: draw the image in a system without `blend:`",
                *head,
            )),
            _ => {
                if let Some(z) = z {
                    events.push(LightEvent::Offense(
                        "`z:` can't be used in a `blend: Blend::Add` system",
                        "light adds after every draw of its layer: give the system its own `layer:`",
                        z.span,
                    ));
                }
            }
        },
        crate::tir::visit::Node::Stmt(Stmt {
            kind:
                StmtKind::CompoundAssign {
                    op: CompoundOp::Method(func),
                    ..
                },
            span,
        }) => events.push(LightEvent::Call(*func, *span)),
        crate::tir::visit::Node::Expr(Expr {
            kind: ExprKind::Call { func, .. },
            span,
            ..
        }) => events.push(LightEvent::Call(*func, *span)),
        _ => {}
    });
    events
}

/// The draws of light systems that a light system cannot make: `z:`,
/// `Draw.text` and `Draw.image`, in the system or in a `def` it reaches,
/// where a note names the light system and the call. Each draw is reported
/// once.
pub(super) fn check_light(program: &Program) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    if !program.systems.iter().any(|s| s.render && s.adds_light()) {
        return errors;
    }
    let direct: Vec<Vec<LightEvent>> = program
        .funcs
        .iter()
        .map(|f| light_events(&f.body.block))
        .collect();
    let mut reported: std::collections::HashSet<Span> = std::collections::HashSet::new();
    for system in program
        .systems
        .iter()
        .filter(|s| s.render && s.adds_light())
    {
        let mut reached = vec![false; program.funcs.len()];
        let mut queue: VecDeque<(FuncId, Span, Vec<FuncId>)> = VecDeque::new();
        for event in light_events(&system.body.block) {
            match event {
                LightEvent::Offense(message, label, span) => {
                    if reported.insert(span) {
                        errors.push(Diagnostic::new(message, span).label(label));
                    }
                }
                LightEvent::Call(callee, call) => {
                    if !reached[callee.0] {
                        reached[callee.0] = true;
                        queue.push_back((callee, call, vec![callee]));
                    }
                }
            }
        }
        while let Some((func, call, path)) = queue.pop_front() {
            for event in &direct[func.0] {
                match *event {
                    LightEvent::Offense(message, label, span) => {
                        if !reported.insert(span) {
                            continue;
                        }
                        let (last, through) = path.split_last().expect("a path has a function");
                        let name = func_name(program, *last);
                        let origin = format!("light system `{}`", system.name);
                        let note = if through.is_empty() {
                            format!("{origin} calls `{name}` here")
                        } else {
                            let names: Vec<String> =
                                through.iter().map(|f| func_name(program, *f)).collect();
                            format!(
                                "{origin} reaches `{name}` from here, through {}",
                                util::name_list(&names)
                            )
                        };
                        errors.push(Diagnostic::new(message, span).label(label).note(note, call));
                    }
                    LightEvent::Call(callee, _) => {
                        if !reached[callee.0] {
                            reached[callee.0] = true;
                            let mut next = path.clone();
                            next.push(callee);
                            queue.push_back((callee, call, next));
                        }
                    }
                }
            }
        }
    }
    errors
}

fn check_sim_events(
    program: &Program,
    events: &[Event],
    func_render_only: &[Option<RenderOnlyHit>],
    errors: &mut Vec<Diagnostic>,
) {
    for &event in events {
        match event {
            Event::RenderOnly(RenderOnlyKind::Draw(shape), span) => {
                errors.push(
                    Diagnostic::new(
                        format!(
                            "`Draw.{}` can only be used in a `render system`",
                            shape.name()
                        ),
                        span,
                    )
                    .label("move drawing into a `render system` or `gpu render system`"),
                );
            }
            Event::RenderOnly(RenderOnlyKind::TimeAlpha, span) => {
                errors.push(
                    Diagnostic::new("`Time.alpha` can only be read in a `render system`", span)
                        .label("interpolation `Time.alpha` is only available during rendering"),
                );
            }
            Event::Call(callee, span) => {
                let Some(hit) = &func_render_only[callee.0] else {
                    continue;
                };
                let callee_name = func_name(program, callee);
                let (what, note_what) = match hit.kind {
                    RenderOnlyKind::Draw(_) => ("draws", "draws here"),
                    RenderOnlyKind::TimeAlpha => ("reads `Time.alpha`", "reads `Time.alpha` here"),
                };
                let note = hit_note(program, callee, hit, note_what);
                errors.push(
                    Diagnostic::new(
                        format!(
                            "`{callee_name}` {what} and can only be called from a `render system`"
                        ),
                        span,
                    )
                    .label("called from simulation code here")
                    .note(note, hit.span),
                );
            }
            Event::Forbidden(..) => {}
        }
    }
}

fn compute_render_only(
    direct: &[Vec<Event>],
    matches_kind: impl Fn(RenderOnlyKind) -> bool,
) -> Vec<Option<RenderOnlyHit>> {
    let mut found: Vec<Option<RenderOnlyHit>> = vec![None; direct.len()];
    let mut settled = 0;
    while settled <= direct.len() {
        let mut changed = false;
        let mut grew = false;
        for (i, events) in direct.iter().enumerate() {
            let me = FuncId(i);
            let mut first: Option<RenderOnlyHit> = None;
            for &event in events {
                match event {
                    Event::RenderOnly(kind, span) if matches_kind(kind) => {
                        first = Some(RenderOnlyHit {
                            kind,
                            origin: me,
                            span,
                            path: Vec::new(),
                        });
                        break;
                    }
                    Event::RenderOnly(..) => {}
                    Event::Call(callee, _) => {
                        if let Some(hit) = &found[callee.0]
                            && hit.origin != me
                            && !hit.path.contains(&me)
                        {
                            let mut path = Vec::with_capacity(hit.path.len() + 1);
                            path.push(callee);
                            path.extend_from_slice(&hit.path);
                            first = Some(RenderOnlyHit {
                                kind: hit.kind,
                                origin: hit.origin,
                                span: hit.span,
                                path,
                            });
                            break;
                        }
                    }
                    Event::Forbidden(..) => {}
                }
            }
            if first != found[i] {
                changed = true;
                grew |= found[i].is_none() && first.is_some();
                found[i] = first;
            }
        }
        if !changed {
            break;
        }
        if !grew {
            settled += 1;
        }
    }
    found
}

fn compute_forbidden(direct: &[Vec<Event>]) -> Vec<Option<ForbiddenHit>> {
    let mut found: Vec<Option<ForbiddenHit>> = vec![None; direct.len()];
    let mut settled = 0;
    while settled <= direct.len() {
        let mut changed = false;
        let mut grew = false;
        for (i, events) in direct.iter().enumerate() {
            let me = FuncId(i);
            let mut first: Option<ForbiddenHit> = None;
            for &event in events {
                match event {
                    Event::Forbidden(kind, span) => {
                        first = Some(ForbiddenHit {
                            kind,
                            origin: me,
                            span,
                        });
                        break;
                    }
                    Event::Call(callee, _) => {
                        if let Some(hit) = found[callee.0] {
                            first = Some(hit);
                            break;
                        }
                    }
                    Event::RenderOnly(..) => {}
                }
            }
            if first != found[i] {
                changed = true;
                grew |= found[i].is_none() && first.is_some();
                found[i] = first;
            }
        }
        if !changed {
            break;
        }
        if !grew {
            settled += 1;
        }
    }
    found
}

struct Scanner<'a> {
    program: &'a Program,
    locals: &'a [Local],
    events: Vec<Event>,
}

fn scan_block(program: &Program, locals: &[Local], block: &Block) -> Vec<Event> {
    let mut scanner = Scanner {
        program,
        locals,
        events: Vec::new(),
    };
    scanner.block(block);
    scanner.events
}

impl Scanner<'_> {
    fn block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.stmt(stmt);
        }
        if let Some(value) = &block.value {
            self.expr(value);
        }
    }

    fn write_place(&mut self, place: &Place, span: Span) {
        match place.root().kind {
            PlaceKind::Local(id) if self.locals[id.0].kind == LocalKind::View => {
                if let Type::Record(record) = self.locals[id.0].ty
                    && let crate::tir::RecordKind::Component(comp) =
                        self.program.records[record.0].kind
                {
                    self.events
                        .push(Event::Forbidden(ForbiddenKind::ComponentWrite(comp), span));
                }
            }
            PlaceKind::Component { component, .. } => {
                self.events.push(Event::Forbidden(
                    ForbiddenKind::ComponentWrite(component),
                    span,
                ));
            }
            PlaceKind::ResourceField(resource, _) => {
                self.events.push(Event::Forbidden(
                    ForbiddenKind::ResourceWrite(resource),
                    span,
                ));
            }
            PlaceKind::Time(_) => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::TimeDtWrite, span));
            }
            _ => {}
        }
        self.place_operands(place);
    }

    fn place_operands(&mut self, place: &Place) {
        match &place.kind {
            PlaceKind::Local(_)
            | PlaceKind::Const(_)
            | PlaceKind::ResourceField(..)
            | PlaceKind::Time(_) => {}
            PlaceKind::Component { entity, .. } => self.expr(entity),
            PlaceKind::Field { base, .. } => self.place_operands(base),
            PlaceKind::Index { base, index } => {
                self.place_operands(base);
                self.expr(index);
            }
        }
    }

    fn read_place(&mut self, place: &Place) {
        if let PlaceKind::Time(TimeField::Alpha) = place.root().kind {
            self.events
                .push(Event::RenderOnly(RenderOnlyKind::TimeAlpha, place.span));
        }
        self.place_operands(place);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        let span = stmt.span;
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::Let { init: e, .. } => self.expr(e),
            StmtKind::Assign { place, value } => {
                self.write_place(place, span);
                self.expr(value);
            }
            StmtKind::CompoundAssign { place, op, value } => {
                self.write_place(place, span);
                self.expr(value);
                if let CompoundOp::Method(func) = op {
                    self.events.push(Event::Call(*func, span));
                }
            }
            StmtKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            StmtKind::Break | StmtKind::Next => {}
            StmtKind::While { cond, body } => {
                self.expr(cond);
                self.block(body);
            }
            StmtKind::Count { from, to, body, .. } => {
                self.expr(from);
                self.expr(to);
                self.block(body);
            }
            StmtKind::ListEach { list, body, .. } => {
                self.expr(list);
                self.block(body);
            }
            StmtKind::Every { body, .. } => self.block(body),
            StmtKind::On { body, .. } => {
                self.events.push(Event::Forbidden(ForbiddenKind::On, span));
                self.block(body);
            }
            StmtKind::Puts(args) => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::Puts, span));
                for arg in args {
                    self.expr(arg);
                }
            }
            StmtKind::Print(args) => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::Print, span));
                for arg in args {
                    self.expr(arg);
                }
            }
            StmtKind::Emit { value, .. } => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::Emit, span));
                self.expr(value);
            }
            StmtKind::WindowOpen {
                title,
                width,
                height,
                resizable,
            } => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::WindowOpen, span));
                self.expr(title);
                self.expr(width);
                self.expr(height);
                if let Some(resizable) = resizable {
                    self.expr(resizable);
                }
            }
            StmtKind::ViewMode {
                mode,
                width,
                height,
            } => {
                let kind = match mode {
                    crate::tir::ViewMode::Fit => ForbiddenKind::ViewFit,
                    crate::tir::ViewMode::Integer => ForbiddenKind::ViewInteger,
                    crate::tir::ViewMode::Expand => ForbiddenKind::ViewExpand,
                };
                self.events.push(Event::Forbidden(kind, span));
                self.expr(width);
                self.expr(height);
            }
            StmtKind::ViewReset => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::ViewReset, span));
            }
            StmtKind::Draw {
                shape,
                args,
                angle,
                end_width,
                z,
                head,
                ..
            } => {
                self.events
                    .push(Event::RenderOnly(RenderOnlyKind::Draw(*shape), *head));
                for arg in args {
                    self.expr(arg);
                }
                if let Some(angle) = angle {
                    self.expr(angle);
                }
                if let Some(end_width) = end_width {
                    self.expr(end_width);
                }
                if let Some(z) = z {
                    self.expr(z);
                }
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::EnumVariant(_)
            | ExprKind::EntityNone
            | ExprKind::ImageEmpty
            | ExprKind::ImageDecl(_)
            | ExprKind::SheetFrame { .. }
            | ExprKind::WorldCount(_) => {}
            ExprKind::SheetIndex { index, .. } => self.expr(index),
            ExprKind::Read(place) => self.read_place(place),
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            ExprKind::ListLit(items) | ExprKind::Construct(items) | ExprKind::Concat(items) => {
                for item in items {
                    self.expr(item);
                }
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::IntToFloat(inner)
            | ExprKind::Has { entity: inner, .. }
            | ExprKind::Alive(inner)
            | ExprKind::Input { arg: inner, .. } => self.expr(inner),
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::And { lhs, rhs }
            | ExprKind::Or { lhs, rhs } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Call { func, args } => {
                for arg in args {
                    self.expr(arg);
                }
                self.events.push(Event::Call(*func, span));
            }
            ExprKind::Builtin { op, args } => {
                let forbidden = match op {
                    Builtin::Rand | Builtin::RandInt => Some(ForbiddenKind::Rand),
                    Builtin::Srand | Builtin::SrandClock => Some(ForbiddenKind::Srand),
                    Builtin::Clock => Some(ForbiddenKind::Clock),
                    Builtin::Sleep => Some(ForbiddenKind::Sleep),
                    Builtin::Exit => Some(ForbiddenKind::Exit),
                    _ => None,
                };
                if let Some(kind) = forbidden {
                    self.events.push(Event::Forbidden(kind, span));
                }
                for arg in args {
                    self.expr(arg);
                }
            }
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                self.block(else_);
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::Spawn(components) => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::Spawn, span));
                for init in components {
                    if let Some(value) = &init.value {
                        self.expr(value);
                    }
                }
            }
            ExprKind::Add { entity, components } => {
                self.events.push(Event::Forbidden(ForbiddenKind::Add, span));
                self.expr(entity);
                for init in components {
                    if let Some(value) = &init.value {
                        self.expr(value);
                    }
                }
            }
            ExprKind::Remove { entity, .. } => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::Remove, span));
                self.expr(entity);
            }
            ExprKind::Despawn(entity) => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::Despawn, span));
                self.expr(entity);
            }
            ExprKind::ListPush { list, value } => {
                self.write_place(list, span);
                self.expr(value);
            }
            ExprKind::ListPop { list } | ExprKind::ListClear { list } => {
                self.write_place(list, span);
            }
            ExprKind::ListDeleteAt { list, index } => {
                self.write_place(list, span);
                self.expr(index);
            }
            ExprKind::WorldTick => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::WorldTick, span));
            }
            ExprKind::WorldRun => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::WorldRun, span));
            }
            ExprKind::WorldStop => {
                self.events
                    .push(Event::Forbidden(ForbiddenKind::WorldStop, span));
            }
        }
    }
}
