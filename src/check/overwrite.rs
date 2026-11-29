//! Which query terms are overwritten: the body of the `each` assigns the
//! whole component, in every run, before anything can read it, so the
//! values the column held before are never needed. "The transfer plan" in
//! the reference defines it; [`mark`] sets
//! [`Term::Component::overwritten`](crate::tir::Term) by that definition.
//!
//! A term qualifies when:
//!
//! 1. The body starts with a run of plain statements (declarations of
//!    locals, assignments, calls, output) that assigns the parameter as a
//!    whole, or each field of the component as a whole.
//! 2. No expression in that run, up to the last of those assignments,
//!    reads the parameter. A compound assignment reads, and so does a
//!    store into a list the component holds.
//! 3. In an ordinary `each`, nothing in the whole body can reach the
//!    component another way: no `e[C]`, no query with it as a term whose
//!    parameter is used, no call of a function that has either, directly or
//!    through other functions; and no `break` that leaves this `each` and
//!    no `return`.
//! 4. In a GPU block, the nested `each` does not use the component.

use std::collections::HashMap;

use crate::source::Span;
use crate::tir::{
    Block, CompoundOp, Expr, ExprKind, LocalId, Place, PlaceKind, Program, Stmt, StmtKind, Term,
    visit::{self, Node},
};

fn is_local(place: &Place, local: LocalId) -> bool {
    matches!(place.root().kind, PlaceKind::Local(id) if id == local)
}

/// The component of an `e[C]` that a node uses, and every component of a
/// query whose parameter the body uses.
fn components_used(node: &Node<'_>, out: &mut Vec<usize>) {
    if let Node::Place(place, _) = node
        && let PlaceKind::Component { component, .. } = place.root().kind
    {
        out.push(component.0);
    }
    if let Node::Stmt(Stmt {
        kind: StmtKind::Every { query, .. },
        ..
    }) = node
    {
        for term in &query.terms {
            if let Term::Component {
                component,
                touched: true,
                ..
            } = term
            {
                out.push(component.0);
            }
        }
    }
}

/// The function a node calls, if any.
fn callee(node: &Node<'_>) -> Option<usize> {
    match node {
        Node::Expr(Expr {
            kind: ExprKind::Call { func, .. },
            ..
        })
        | Node::Stmt(Stmt {
            kind:
                StmtKind::CompoundAssign {
                    op: CompoundOp::Method(func),
                    ..
                },
            ..
        }) => Some(func.0),
        _ => None,
    }
}

/// For each function, by component: whether it has an `e[C]` or a query
/// term whose parameter is used, directly or through the functions it
/// calls.
fn reach(program: &Program) -> Vec<Vec<bool>> {
    let components = program.components.len();
    let mut reaches = vec![vec![false; components]; program.funcs.len()];
    let mut calls = vec![Vec::new(); program.funcs.len()];
    for (index, func) in program.funcs.iter().enumerate() {
        let mut used = Vec::new();
        visit::block(&func.body.block, &mut |node| {
            components_used(&node, &mut used);
            if let Some(callee) = callee(&node) {
                calls[index].push(callee);
            }
        });
        for component in used {
            reaches[index][component] = true;
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for (caller, called) in calls.iter().enumerate() {
            for &called in called {
                let gained: Vec<usize> = (0..components)
                    .filter(|&c| reaches[called][c] && !reaches[caller][c])
                    .collect();
                changed |= !gained.is_empty();
                for component in gained {
                    reaches[caller][component] = true;
                }
            }
        }
    }
    reaches
}

/// Whether a statement can leave the enclosing `each` early: a `return`, or
/// a `break` or `next` that targets that `each` (even inside an expression
/// such as `if c then next else 1 end`).
fn leaves_each(stmt: &Stmt) -> bool {
    let mut leaves = false;
    visit::stmt_with_depth(stmt, 0, &mut |node, depth| {
        if let Node::Stmt(s) = node {
            match s.kind {
                StmtKind::Return(_) => leaves = true,
                StmtKind::Break | StmtKind::Next if depth == 0 => leaves = true,
                _ => {}
            }
        }
    });
    leaves
}

/// Whether a statement can be part of the run that starts a body.
fn plain(stmt: &Stmt) -> bool {
    let kind_ok = match &stmt.kind {
        StmtKind::Let { .. }
        | StmtKind::Assign { .. }
        | StmtKind::CompoundAssign { .. }
        | StmtKind::Puts(_)
        | StmtKind::Print(_)
        | StmtKind::Emit { .. } => true,
        StmtKind::Expr(e) => !matches!(e.kind, ExprKind::If { .. } | ExprKind::Block(_)),
        _ => false,
    };
    kind_ok && !leaves_each(stmt)
}

/// Whether a statement of the run reads `param`. The place an assignment
/// stores to is not read, unless the store goes into a list.
fn reads(stmt: &Stmt, param: LocalId) -> bool {
    let mut read = false;
    let mut check = |node: Node<'_>| {
        if let Node::Place(place, _) = node
            && is_local(place, param)
        {
            read = true;
        }
    };
    match &stmt.kind {
        StmtKind::Assign { place, value } => {
            let mut chain = place;
            loop {
                match &chain.kind {
                    PlaceKind::Field { base, .. } => chain = base,
                    PlaceKind::Index { base, index } => {
                        if is_local(base, param) {
                            return true;
                        }
                        visit::expr(index, &mut check);
                        chain = base;
                    }
                    PlaceKind::Component { entity, .. } => {
                        visit::expr(entity, &mut check);
                        break;
                    }
                    _ => break,
                }
            }
            visit::expr(value, &mut check);
        }
        _ => visit::stmt(stmt, &mut check),
    }
    read
}

/// Rules 1 and 2: the run of plain statements that starts `body` assigns
/// the whole of `param`, of a component with `fields` fields, before it
/// reads it.
fn run_overwrites(body: &Block, param: LocalId, fields: usize) -> bool {
    if fields == 0 {
        return false;
    }
    let mut assigned = vec![false; fields];
    for stmt in &body.stmts {
        if !plain(stmt) || reads(stmt, param) {
            return false;
        }
        if let StmtKind::Assign { place, .. } = &stmt.kind {
            match &place.kind {
                PlaceKind::Local(id) if *id == param => return true,
                PlaceKind::Field { base, field } if matches!(base.kind, PlaceKind::Local(id) if id == param) =>
                {
                    assigned[*field] = true;
                    if assigned.iter().all(|&done| done) {
                        return true;
                    }
                }
                _ => {}
            }
        }
    }
    false
}

/// Rule 3: whether anything in an ordinary `each`'s body other than its
/// parameter can reach `component`, or the body can be left before every
/// entity has been visited.
fn reached_otherwise(body: &Block, component: usize, reaches: &[Vec<bool>]) -> bool {
    let mut found = false;
    visit::block_with_depth(body, 0, &mut |node, depth| {
        let mut used = Vec::new();
        components_used(&node, &mut used);
        let leaves = match &node {
            Node::Stmt(s) => match s.kind {
                StmtKind::Return(_) => true,
                StmtKind::Break => depth == 0,
                _ => false,
            },
            Node::Expr(_) | Node::Place(..) => false,
        };
        if leaves
            || used.contains(&component)
            || callee(&node).is_some_and(|func| reaches[func][component])
        {
            found = true;
        }
    });
    found
}

/// Rule 4: whether a nested `each` of a GPU block uses `component`.
fn nested_uses(body: &Block, component: usize) -> bool {
    let mut found = false;
    visit::block(body, &mut |node| {
        if let Node::Stmt(Stmt {
            kind: StmtKind::Every { .. },
            ..
        }) = &node
        {
            let mut used = Vec::new();
            components_used(&node, &mut used);
            found |= used.contains(&component);
        }
    });
    found
}

/// The overwritten flag of each term of an `each`, by the rules above.
fn flags(
    program: &Program,
    reaches: &[Vec<bool>],
    query_terms: &[Term],
    params: &[LocalId],
    body: &Block,
    gpu: bool,
) -> Vec<bool> {
    query_terms
        .iter()
        .zip(params)
        .map(|(term, &param)| {
            let Term::Component {
                component,
                touched: true,
                ..
            } = *term
            else {
                return false;
            };
            let Some(record) = program.components[component.0].record else {
                return false;
            };
            let fields = program.records[record.0].fields.len();
            run_overwrites(body, param, fields)
                && if gpu {
                    !nested_uses(body, component.0)
                } else {
                    !reached_otherwise(body, component.0, reaches)
                }
        })
        .collect()
}

/// Sets the overwritten flag of every outer term of a GPU block and every
/// term of an ordinary `each`, in a program without errors.
pub(super) fn mark(program: &mut Program) {
    let reaches = reach(program);
    // The flags of each `each`, by the span of its statement.
    let mut found: HashMap<Span, Vec<bool>> = HashMap::new();
    {
        let program = &*program;
        let ordinary = |block: &Block, found: &mut HashMap<Span, Vec<bool>>| {
            visit::block(block, &mut |node| {
                if let Node::Stmt(Stmt {
                    kind:
                        StmtKind::Every {
                            query,
                            params,
                            body,
                            ..
                        },
                    span,
                }) = node
                {
                    let flags = flags(program, &reaches, &query.terms, params, body, false);
                    found.insert(*span, flags);
                }
            });
        };
        for func in &program.funcs {
            ordinary(&func.body.block, &mut found);
        }
        for system in &program.systems {
            if !system.gpu {
                ordinary(&system.body.block, &mut found);
                continue;
            }
            for stmt in &system.body.block.stmts {
                if let StmtKind::Every {
                    query,
                    params,
                    body,
                    ..
                } = &stmt.kind
                {
                    let flags = flags(program, &reaches, &query.terms, params, body, true);
                    found.insert(stmt.span, flags);
                }
            }
        }
        ordinary(&program.main.block, &mut found);
    }

    let mut apply = |block: &mut Block| {
        super::walk::block(block, &mut |node| {
            if let super::walk::Node::Stmt(Stmt {
                kind: StmtKind::Every { query, .. },
                span,
            }) = node
                && let Some(flags) = found.remove(span)
            {
                for (term, flag) in query.terms.iter_mut().zip(flags) {
                    if let Term::Component { overwritten, .. } = term {
                        *overwritten = flag;
                    }
                }
            }
        });
    };
    for func in &mut program.funcs {
        apply(&mut func.body.block);
    }
    for system in &mut program.systems {
        apply(&mut system.body.block);
    }
    apply(&mut program.main.block);
}
