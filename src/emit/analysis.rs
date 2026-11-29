//! Questions the emitter asks about typed code before generating it.

use crate::tir::{
    BinOp, Block, Body, CompoundOp, Expr, ExprKind, Place, PlaceKind, Stmt, StmtKind, TimeField,
    Type, UnOp,
    visit::{self, Node, Use},
};

/// Whether evaluating the expression can neither run user code nor change
/// any place. It may still read anything and stop the program.
pub fn inert(expr: &Expr) -> bool {
    let mut ok = true;
    visit::expr(expr, &mut |node| match node {
        Node::Stmt(_) => ok = false,
        Node::Expr(expr) => {
            if matches!(
                expr.kind,
                ExprKind::Call { .. }
                    | ExprKind::Spawn(_)
                    | ExprKind::Add { .. }
                    | ExprKind::Remove { .. }
                    | ExprKind::Despawn(_)
                    | ExprKind::ListPush { .. }
                    | ExprKind::ListPop { .. }
                    | ExprKind::ListDeleteAt { .. }
                    | ExprKind::ListClear { .. }
                    | ExprKind::WorldTick
                    | ExprKind::WorldRun
            ) {
                ok = false;
            }
        }
        Node::Place(..) => {}
    });
    ok
}

/// Whether evaluating the expression leaves the locals of the enclosing
/// body as they are. Functions it calls can't reach them.
pub fn local_safe(expr: &Expr) -> bool {
    let mut ok = true;
    visit::expr(expr, &mut |node| match node {
        Node::Stmt(_) => ok = false,
        Node::Expr(expr) => {
            if matches!(
                expr.kind,
                ExprKind::ListPush { .. }
                    | ExprKind::ListPop { .. }
                    | ExprKind::ListDeleteAt { .. }
                    | ExprKind::ListClear { .. }
            ) {
                ok = false;
            }
        }
        Node::Place(..) => {}
    });
    ok
}

/// Which locals of a body are used, by local id.
pub struct LocalUse {
    /// The local's value is read somewhere.
    pub read: Vec<bool>,
    /// The local appears in some place, read or written.
    pub touched: Vec<bool>,
}

pub fn local_use(body: &Body) -> LocalUse {
    let mut usage = LocalUse {
        read: vec![false; body.locals.len()],
        touched: vec![false; body.locals.len()],
    };
    visit::block(&body.block, &mut |node| {
        if let Node::Place(place, how) = node
            && let PlaceKind::Local(id) = place.root().kind
        {
            usage.touched[id.0] = true;
            if how == Use::Read {
                usage.read[id.0] = true;
            }
        }
    });
    usage
}

/// Whether nothing in the body of an `each` can reach the columns except
/// its own parameters: no user function runs, no `e[C]` is used, no other
/// query is nested in it and no tick runs.
pub fn vector_ok(body: &Block) -> bool {
    let mut ok = true;
    visit::block(body, &mut |node| match node {
        Node::Stmt(stmt) => {
            if matches!(
                stmt.kind,
                StmtKind::Every { .. }
                    | StmtKind::CompoundAssign {
                        op: CompoundOp::Method(_),
                        ..
                    }
            ) {
                ok = false;
            }
        }
        Node::Expr(expr) => {
            if matches!(
                expr.kind,
                ExprKind::Call { .. } | ExprKind::WorldTick | ExprKind::WorldRun
            ) {
                ok = false;
            }
        }
        Node::Place(place, _) => {
            if matches!(place.root().kind, PlaceKind::Component { .. }) {
                ok = false;
            }
        }
    });
    ok
}

/// Whether the block uses a local for which `pick` is true.
pub fn touches_local(body: &Block, pick: &dyn Fn(usize) -> bool) -> bool {
    let mut found = false;
    visit::block(body, &mut |node| {
        if let Node::Place(place, _) = node
            && let PlaceKind::Local(id) = place.root().kind
            && pick(id.0)
        {
            found = true;
        }
    });
    found
}

/// A resource field or `Time` field that can be loaded once before a loop.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HoistKey {
    Resource(usize, usize),
    Time(u8),
}

pub fn time_key(field: TimeField) -> HoistKey {
    HoistKey::Time(match field {
        TimeField::Tick => 0,
        TimeField::Dt => 1,
        TimeField::Elapsed => 2,
        TimeField::Alpha => 3,
    })
}

/// The resource fields and `Time` fields the block reads and never writes,
/// in the order they are first read.
pub fn hoistable(body: &Block) -> Vec<HoistKey> {
    let mut read = Vec::new();
    let mut written = Vec::new();
    visit::block(body, &mut |node| {
        let Node::Place(place, how) = node else {
            return;
        };
        let key = match place.root().kind {
            PlaceKind::ResourceField(resource, field) => HoistKey::Resource(resource.0, field),
            PlaceKind::Time(field) => time_key(field),
            _ => return,
        };
        let list = if how == Use::Read {
            &mut read
        } else {
            &mut written
        };
        if !list.contains(&key) {
            list.push(key);
        }
    });
    read.retain(|key| !written.contains(key));
    read
}

/// The value of a constant that is known at compile time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Folded {
    Int(i64),
    Float(f64),
    Bool(bool),
    /// `(head, frame)` of an `MnImage`: low 16 bits of `head` are declaration
    /// id from 1 (0 for empty), bit 16 `flip_x`, bit 17 `flip_y`.
    Image(u32, u32),
}

/// Evaluates a constant expression made of number, `Bool` and `Image`
/// literals, arithmetic that can't fail, and constants already folded.
pub fn fold(expr: &Expr, known: &[Option<Folded>]) -> Option<Folded> {
    match &expr.kind {
        ExprKind::Int(value) => Some(Folded::Int(*value)),
        ExprKind::Float(value) => Some(Folded::Float(*value)),
        ExprKind::Bool(value) => Some(Folded::Bool(*value)),
        ExprKind::ImageEmpty => Some(Folded::Image(0, 0)),
        ExprKind::ImageDecl(id) => Some(Folded::Image((id.0 + 1) as u32, 0)),
        ExprKind::SheetFrame { image, frame } => Some(Folded::Image((image.0 + 1) as u32, *frame)),
        ExprKind::Builtin { op, args }
            if matches!(
                op,
                crate::tir::Builtin::ImageFlipX
                    | crate::tir::Builtin::ImageFlipY
                    | crate::tir::Builtin::ImageTurnCw
                    | crate::tir::Builtin::ImageTurnCcw
                    | crate::tir::Builtin::ImageTurn180
            ) =>
        {
            let [inner] = args.as_slice() else {
                return None;
            };
            let Folded::Image(head, frame) = fold(inner, known)? else {
                return None;
            };
            if head & 0xffff == 0 {
                return Some(Folded::Image(0, 0));
            }
            let o = (head >> 16) & 7;
            let fx = o & 1;
            let fy = (o >> 1) & 1;
            let sw = (o >> 2) & 1;
            let no = match op {
                crate::tir::Builtin::ImageFlipX => o ^ 1,
                crate::tir::Builtin::ImageFlipY => o ^ 2,
                crate::tir::Builtin::ImageTurn180 => o ^ 3,
                crate::tir::Builtin::ImageTurnCw => (fy ^ 1) | (fx << 1) | ((sw ^ 1) << 2),
                crate::tir::Builtin::ImageTurnCcw => fy | ((fx ^ 1) << 1) | ((sw ^ 1) << 2),
                _ => unreachable!(),
            };
            Some(Folded::Image((head & 0xffff) | (no << 16), frame))
        }
        ExprKind::Read(Place {
            kind: PlaceKind::Const(id),
            ..
        }) => known.get(id.0).copied().flatten(),
        ExprKind::IntToFloat(inner) => match fold(inner, known)? {
            Folded::Int(value) => Some(Folded::Float(value as f64)),
            _ => None,
        },
        ExprKind::Unary { op, expr } => match (op, fold(expr, known)?) {
            (UnOp::Neg, Folded::Int(value)) => Some(Folded::Int(value.wrapping_neg())),
            (UnOp::Neg, Folded::Float(value)) => Some(Folded::Float(-value)),
            (UnOp::Not, Folded::Bool(value)) => Some(Folded::Bool(!value)),
            _ => None,
        },
        ExprKind::Binary { op, lhs, rhs } => match (fold(lhs, known)?, fold(rhs, known)?) {
            (Folded::Int(a), Folded::Int(b)) => fold_int(*op, a, b).map(Folded::Int),
            (Folded::Float(a), Folded::Float(b)) => match op {
                BinOp::Add => Some(Folded::Float(a + b)),
                BinOp::Sub => Some(Folded::Float(a - b)),
                BinOp::Mul => Some(Folded::Float(a * b)),
                BinOp::Div => Some(Folded::Float(a / b)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// `Int` arithmetic that can't fail, with the result the runtime gives:
/// `+`, `-`, `*` and `**` wrap, `/` rounds toward negative infinity and
/// `%` takes the sign of the divisor. `None` for a zero divisor and for a
/// negative exponent.
pub fn fold_int(op: BinOp, a: i64, b: i64) -> Option<i64> {
    match op {
        BinOp::Add => Some(a.wrapping_add(b)),
        BinOp::Sub => Some(a.wrapping_sub(b)),
        BinOp::Mul => Some(a.wrapping_mul(b)),
        BinOp::Div if b != 0 => {
            let quotient = a.wrapping_div(b);
            let remainder = a.wrapping_rem(b);
            if remainder != 0 && (remainder < 0) != (b < 0) {
                Some(quotient.wrapping_sub(1))
            } else {
                Some(quotient)
            }
        }
        BinOp::Mod if b != 0 => {
            let remainder = a.wrapping_rem(b);
            if remainder != 0 && (remainder < 0) != (b < 0) {
                Some(remainder.wrapping_add(b))
            } else {
                Some(remainder)
            }
        }
        BinOp::Pow if b >= 0 => {
            let mut result: i64 = 1;
            let mut factor = a;
            let mut left = b;
            while left != 0 {
                if left & 1 != 0 {
                    result = result.wrapping_mul(factor);
                }
                factor = factor.wrapping_mul(factor);
                left >>= 1;
            }
            Some(result)
        }
        _ => None,
    }
}

/// Whether a statement always leaves the block it is in.
pub fn leaves(stmt: &Stmt) -> bool {
    matches!(
        stmt.kind,
        StmtKind::Return(_) | StmtKind::Break | StmtKind::Next
    )
}

/// Whether the block ends by leaving: nothing after it in the same scope
/// can run.
pub fn block_leaves(block: &Block) -> bool {
    block.value.is_none() && block.stmts.last().is_some_and(leaves)
}

/// Whether a constant of this type can be folded.
pub fn foldable_type(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Float | Type::Bool | Type::Image)
}
