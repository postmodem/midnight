//! Statements and blocks: variables, assignment, loops, queries, `on`,
//! `return`, and the rules for what may be written.

use crate::ast;
use crate::diag::Diagnostic;
use crate::source::Span;
use crate::tir::{self, BinOp, ExprKind, LocalId, StmtKind, Type};

use super::images;
use super::{
    BUILTIN_NAMES, BodyKind, Checker, FLOAT_TO_INT, Global, Mode, ReadOnly, Resolved, Ret, RetSite,
    TypeUse, is_number, mk, util, walk,
};

/// How a block ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tail {
    /// With a statement, or with an expression that has no value.
    None,
    /// With an expression that failed to check.
    Poison,
    /// With a value, stored in the block's `value`.
    Value,
}

/// A parameter of a `do` block, before it is declared.
struct ParamSpec<'b> {
    name: &'b ast::Ident,
    ty: Option<Type>,
    kind: tir::LocalKind,
    readonly: Option<ReadOnly>,
}

fn is_loop(expr: &ast::Expr) -> bool {
    matches!(expr.kind, ast::ExprKind::Member { block: Some(_), .. })
}

/// The receiver, member and arguments of `Draw.name(…)`.
fn draw_form(expr: &ast::Expr) -> Option<(&ast::Expr, &ast::Ident, &[ast::Arg])> {
    match &expr.kind {
        ast::ExprKind::Member {
            recv,
            name,
            args: Some(args),
            block: None,
            ..
        } if matches!(&recv.kind, ast::ExprKind::Const(owner) if owner == "Draw") => {
            Some((recv, name, args))
        }
        _ => None,
    }
}

/// The arguments of `Window.open(…)` written as a statement.
/// A variable, a constant or a field read: a place with no index in it.
fn plain_place(place: &tir::Place) -> bool {
    match &place.kind {
        tir::PlaceKind::Index { .. } => false,
        tir::PlaceKind::Field { base, .. } => plain_place(base),
        _ => true,
    }
}

fn window_open(expr: &ast::Expr) -> Option<&[ast::Arg]> {
    match &expr.kind {
        ast::ExprKind::Member {
            recv,
            name,
            args: Some(args),
            block: None,
            ..
        } if name.name == "open"
            && matches!(&recv.kind, ast::ExprKind::Const(owner) if owner == "Window") =>
        {
            Some(args)
        }
        _ => None,
    }
}

/// The member name, optional argument list, and optional empty-parens span of
/// `View.fit`, `View.integer`, `View.expand`, or `View.reset` written as a
/// statement.
struct ViewStmtForm<'a> {
    name: &'a ast::Ident,
    args: Option<&'a [ast::Arg]>,
    parens: Option<Span>,
}

fn view_stmt_form(expr: &ast::Expr) -> Option<ViewStmtForm<'_>> {
    match &expr.kind {
        ast::ExprKind::Member {
            recv,
            name,
            args,
            parens,
            block: None,
        } if matches!(&recv.kind, ast::ExprKind::Const(owner) if owner == "View")
            && matches!(name.name.as_str(), "fit" | "integer" | "expand" | "reset") =>
        {
            Some(ViewStmtForm {
                name,
                args: args.as_deref(),
                parens: *parens,
            })
        }
        _ => None,
    }
}

impl Checker<'_> {
    /// Checks the block of a whole body in a scope of its own.
    pub(super) fn block(
        &mut self,
        block: &ast::Block,
        mode: Mode,
        expected: Option<&Type>,
    ) -> (tir::Block, Tail) {
        self.scoped_block(None, block, mode, expected)
    }

    /// Checks a block in a scope of its own. `construct` names what the
    /// block belongs to: "the `if`".
    pub(super) fn scoped_block(
        &mut self,
        construct: Option<&'static str>,
        block: &ast::Block,
        mode: Mode,
        expected: Option<&Type>,
    ) -> (tir::Block, Tail) {
        self.push_scope(construct);
        let result = self.stmts(block.stmts.iter(), mode, expected);
        self.pop_scope();
        result
    }

    /// Checks statements in the current scope. Unless the mode is `Stmt`,
    /// a last statement that is an expression with a value becomes the
    /// block's value.
    pub(super) fn stmts<'b>(
        &mut self,
        stmts: impl ExactSizeIterator<Item = &'b ast::Stmt>,
        mode: Mode,
        expected: Option<&Type>,
    ) -> (tir::Block, Tail) {
        let count = stmts.len();
        let mut out = Vec::new();
        let mut value = None;
        let mut tail = Tail::None;
        for (i, stmt) in stmts.enumerate() {
            if i + 1 == count
                && mode != Mode::Stmt
                && let ast::StmtKind::Expr(e) = &stmt.kind
                && !is_loop(e)
                && window_open(e).is_none()
                && draw_form(e).is_none()
                && view_stmt_form(e).is_none()
            {
                match self.expr(e, mode, expected) {
                    None => tail = Tail::Poison,
                    Some(result) if result.ty == Type::Void => out.push(tir::Stmt {
                        kind: StmtKind::Expr(result),
                        span: stmt.span,
                    }),
                    Some(result) => {
                        value = Some(Box::new(result));
                        tail = Tail::Value;
                    }
                }
            } else if let Some(checked) = self.stmt(stmt) {
                out.push(checked);
            }
        }
        (tir::Block { stmts: out, value }, tail)
    }

    fn stmt(&mut self, stmt: &ast::Stmt) -> Option<tir::Stmt> {
        let span = stmt.span;
        let kind = match &stmt.kind {
            ast::StmtKind::Expr(e) => match (&e.kind, window_open(e)) {
                _ if let Some((recv, name, args)) = draw_form(e) => {
                    self.draw(recv, name, args, e.span)?
                }
                _ if let Some(form) = view_stmt_form(e) => {
                    self.view_stmt(form.name, form.args, form.parens, e.span)?
                }
                (_, Some(args)) => self.window_open(args, e.span)?,
                (
                    ast::ExprKind::Member {
                        recv,
                        name,
                        args,
                        parens,
                        block: Some(block),
                    },
                    None,
                ) => self.loop_stmt(recv, name, args.as_deref(), *parens, block)?,
                _ => StmtKind::Expr(self.expr(e, Mode::Stmt, None)?),
            },
            ast::StmtKind::VarDecl { name, ty, value } => self.var_decl(name, ty, value)?,
            ast::StmtKind::Assign { target, op, value } => self.assign(target, *op, value, span)?,
            ast::StmtKind::Return(value) => self.return_stmt(value.as_ref(), span)?,
            ast::StmtKind::Break => self.jump("break", span).then_some(StmtKind::Break)?,
            ast::StmtKind::Next => self.jump("next", span).then_some(StmtKind::Next)?,
            ast::StmtKind::Puts {
                args,
                parens,
                bare_first_arg,
            } => {
                if let Some(parens) = *parens {
                    self.reject_command_parens("puts", parens, args.is_empty(), *bare_first_arg);
                }
                StmtKind::Puts(self.values(args)?)
            }
            ast::StmtKind::Print {
                args,
                parens,
                bare_first_arg,
            } => {
                if let Some(parens) = *parens {
                    self.reject_command_parens("print", parens, false, *bare_first_arg);
                }
                StmtKind::Print(self.values(args)?)
            }
            ast::StmtKind::Emit {
                event,
                parens,
                bare_first_arg,
            } => {
                if let Some(parens) = *parens {
                    self.reject_command_parens("emit", parens, false, *bare_first_arg);
                }
                self.emit(event)?
            }
            ast::StmtKind::While { cond, negate, body } => {
                let cond = self.condition(cond, *negate);
                let construct = if *negate {
                    "the `until`"
                } else {
                    "the `while`"
                };
                let (_, body, saw_break) = self.loop_body(construct, Vec::new(), body);
                let cond = cond?;
                if matches!(cond.kind, ExprKind::Bool(true)) && !saw_break {
                    self.cx.unreachable = true;
                }
                StmtKind::While { cond, body }
            }
            ast::StmtKind::Loop { body } => {
                let (_, body, saw_break) = self.loop_body("the `loop`", Vec::new(), body);
                if !saw_break {
                    self.cx.unreachable = true;
                }
                StmtKind::While {
                    cond: mk(ExprKind::Bool(true), Type::Bool, span),
                    body,
                }
            }
            ast::StmtKind::Every {
                query,
                params,
                body,
            } => self.every(query, params, body)?,
            ast::StmtKind::On {
                event,
                params,
                body,
            } => self.on(event, params, body)?,
        };
        Some(tir::Stmt { kind, span })
    }

    /// The arguments of `puts` or `print`: any values.
    fn values(&mut self, args: &[ast::Expr]) -> Option<Vec<tir::Expr>> {
        let values: Vec<Option<tir::Expr>> = args.iter().map(|arg| self.value(arg, None)).collect();
        values.into_iter().collect()
    }

    /// `break` or `next`: reports one outside a loop.
    fn jump(&mut self, keyword: &str, span: Span) -> bool {
        let Some(saw_break) = self.cx.loops.last_mut() else {
            self.err_label(
                format!("`{keyword}` outside a loop"),
                span,
                "it belongs in `while`, `until`, `loop`, `every`, `on` or a `do` block",
            );
            return false;
        };
        if keyword == "break" {
            *saw_break = true;
        }
        self.cx.unreachable = true;
        true
    }

    // ----- variables and assignment -----

    /// `name: Type = value`.
    fn var_decl(
        &mut self,
        name: &ast::Ident,
        ty: &ast::TypeExpr,
        value: &ast::Expr,
    ) -> Option<StmtKind> {
        self.plain_name("variable", &name.name, name.span);
        let ty = self.resolve_type(ty, TypeUse::Variable);
        if let Some(kind) = images::is_decl_form(value) {
            let top_level_var = self.cx.kind == BodyKind::Top && self.cx.scopes.len() == 1;
            self.report_misplaced_decl(value, kind, Some(&name.name), top_level_var);
            if self.cx.lookup(&name.name).is_none() && !self.is_self_field(&name.name) {
                self.declare_local(&name.name, name.span, None, tir::LocalKind::Var, None);
            }
            return None;
        }
        let init = self.store_opt(value, ty.as_ref());
        if let Some(existing) = self.cx.lookup(&name.name) {
            let first = self.cx.meta[existing.0].span;
            self.error(
                Diagnostic::new(
                    format!("variable `{}` already exists", name.name),
                    name.span,
                )
                .label("a type is given only where a variable is created")
                .note(format!("`{}` is created here", name.name), first),
            );
            return None;
        }
        if self.is_self_field(&name.name) {
            self.err_label(
                format!("variable `{}` already exists", name.name),
                name.span,
                format!("`{}` is a field of `self`", name.name),
            );
            return None;
        }
        let local = self.declare_local(&name.name, name.span, ty, tir::LocalKind::Var, None);
        Some(StmtKind::Let { local, init: init? })
    }

    fn is_self_field(&self, name: &str) -> bool {
        self.cx
            .self_
            .is_some_and(|(_, record)| self.field_index(record, name).is_some())
    }

    fn assign(
        &mut self,
        target: &ast::Expr,
        op: ast::AssignOp,
        value: &ast::Expr,
        span: Span,
    ) -> Option<StmtKind> {
        if let ast::ExprKind::Var(name) = &target.kind
            && op == ast::AssignOp::Set
            && let Some(kind) = images::is_decl_form(value)
        {
            let top_level_var = self.cx.kind == BodyKind::Top && self.cx.scopes.len() == 1;
            self.report_misplaced_decl(value, kind, Some(name), top_level_var);
            if self.cx.lookup(name).is_none() && !self.is_self_field(name) {
                self.declare_local(name, target.span, None, tir::LocalKind::Var, None);
            }
            return None;
        }
        // The first assignment to a name creates the variable.
        if let ast::ExprKind::Var(name) = &target.kind
            && op == ast::AssignOp::Set
            && self.cx.lookup(name).is_none()
            && !self.is_self_field(name)
        {
            self.plain_name("variable", name, target.span);
            let init = self.value(value, None);
            let ty = init.as_ref().map(|v| v.ty.clone());
            let local = self.declare_local(name, target.span, ty, tir::LocalKind::Var, None);
            return Some(StmtKind::Let { local, init: init? });
        }
        if let ast::ExprKind::Const(name) = &target.kind
            && self.global(name).is_none()
            && !BUILTIN_NAMES.contains(&name.as_str())
        {
            self.err_label(
                format!("constant `{name}` can't be defined here"),
                target.span,
                "a constant is defined by an assignment at the top level",
            );
            self.probe(value);
            return None;
        }

        let Some(resolved) = self.resolve(target, Mode::Value) else {
            self.probe(value);
            return None;
        };
        let described = util::describe(target);
        let Resolved::Place(mut target_place) = resolved else {
            let message = match described {
                Some(text) => format!("can't assign to `{text}`"),
                None => "can't assign to this expression".to_string(),
            };
            self.err_label(
                message,
                target.span,
                "only variables, query parameters, `entity[Component]`, resource fields and their parts can be assigned",
            );
            self.probe(value);
            return None;
        };
        if let Some(readonly) = &target_place.readonly {
            let text = described.unwrap_or_else(|| "this".to_string());
            self.err_label(
                format!("can't assign to `{text}`"),
                target.span,
                readonly.reason(),
            );
            self.probe(value);
            return None;
        }
        self.mark_write(&mut target_place.place);
        let place = target_place.place;
        let ty = place.ty.value_type();

        if op == ast::AssignOp::Set {
            let value = self.value(value, Some(&place.ty))?;
            if let tir::PlaceKind::Local(local) = place.kind
                && value.ty != ty
                && !(value.ty == Type::Int && ty == Type::Float)
            {
                let name = self.cx.locals[local.0].name.clone();
                let first = self.cx.meta[local.0].span;
                let message = format!(
                    "can't assign `{}` to `{name}`, which is `{}`",
                    self.type_name(&value.ty),
                    self.type_name(&ty)
                );
                const KEEPS: &str = "a variable keeps the type of its first value";
                let diagnostic = Diagnostic::new(message, value.span);
                self.error(if value.ty == Type::Float && ty == Type::Int {
                    diagnostic
                        .label(FLOAT_TO_INT)
                        .note(format!("{KEEPS}: `{name}` gets its type here"), first)
                } else {
                    diagnostic
                        .label(KEEPS)
                        .note(format!("`{name}` gets its type here"), first)
                });
                return None;
            }
            let value = self.convert(value, &place.ty, None)?;
            return Some(StmtKind::Assign { place, value });
        }

        let (symbol, bin) = match op {
            ast::AssignOp::Add => ("+", BinOp::Add),
            ast::AssignOp::Sub => ("-", BinOp::Sub),
            ast::AssignOp::Mul => ("*", BinOp::Mul),
            ast::AssignOp::Div => ("/", BinOp::Div),
            _ => ("%", BinOp::Mod),
        };
        let builtin = tir::CompoundOp::Builtin(bin);
        let (compound, value) = match &ty {
            Type::Int => match self.value(value, Some(&Type::Int)) {
                Some(checked) if checked.ty == Type::Float => {
                    // The result of the operator would be a `Float`.
                    let target = described.unwrap_or_else(|| "this".to_string());
                    let operand = match (&value.kind, self.snippet(value.span)) {
                        (
                            ast::ExprKind::Binary { .. } | ast::ExprKind::Ternary { .. },
                            Some(text),
                        ) => {
                            format!("({text})")
                        }
                        (_, Some(text)) => text.to_string(),
                        (_, None) => "…".to_string(),
                    };
                    let mut diagnostic = Diagnostic::new(
                        format!(
                            "can't assign `Float` to `{target}`, which is `{}`",
                            self.type_name(&place.ty)
                        ),
                        span,
                    )
                    .label(format!("`{target} {symbol} {operand}` is a `Float`"));
                    if let tir::PlaceKind::Local(local) = place.kind {
                        let first = self.cx.meta[local.0].span;
                        diagnostic =
                            diagnostic.note(format!("`{target}` gets its type here"), first);
                    }
                    self.error(diagnostic);
                    return None;
                }
                Some(checked) => (builtin, self.convert(checked, &Type::Int, None)),
                None => (builtin, None),
            },
            Type::Float => (builtin, self.store(value, &ty)),
            Type::String if bin == BinOp::Add => (builtin, self.store(value, &Type::String)),
            Type::String | Type::List(_) if bin == BinOp::Mul => {
                (builtin, self.store(value, &Type::Int))
            }
            Type::List(_) if bin == BinOp::Add => (builtin, self.store(value, &ty)),
            Type::Record(record) => {
                let type_name = self.records[record.0].name.clone();
                let Some(func) = self.method(*record, symbol) else {
                    self.err_label(
                        format!("`{type_name}` has no `{symbol}` operator"),
                        span,
                        format!("define it in `{type_name}` with `def {symbol}(other: …)`"),
                    );
                    self.probe(value);
                    return None;
                };
                let param = self.funcs[func.0].params.first().and_then(|p| p.ty.clone());
                let value = self.store_opt(value, param.as_ref());
                let ret = self.ret_type(func, span, Mode::Value)?;
                if ret != ty {
                    let ret = self.type_name(&ret);
                    self.err_label(
                        format!("`{symbol}=` can't store what `{symbol}` returns"),
                        span,
                        format!("`{type_name}`'s `{symbol}` returns `{ret}`, not `{type_name}`"),
                    );
                    return None;
                }
                (tir::CompoundOp::Method(func), value)
            }
            other => {
                let name = self.type_name(other);
                self.err(format!("`{name}` has no `{symbol}` operator"), span);
                self.probe(value);
                return None;
            }
        };
        Some(StmtKind::CompoundAssign {
            place,
            op: compound,
            value: value?,
        })
    }

    fn return_stmt(&mut self, value: Option<&ast::Expr>, span: Span) -> Option<StmtKind> {
        if let BodyKind::HeaderClause(kind) = self.cx.kind {
            let (where_in, want_ty) = match kind {
                tir::SystemClauseKind::When => ("a `when:` guard", "a `Bool`"),
                tir::SystemClauseKind::Layer => ("a `layer:` clause", "an `Int`"),
                tir::SystemClauseKind::Camera => ("a `camera:` clause", "a `Camera2D`"),
                tir::SystemClauseKind::Filter => ("a `filter:` clause", "a `Filter`"),
                tir::SystemClauseKind::Blend => ("a `blend:` clause", "a `Blend`"),
            };
            self.err_label(
                format!("`return` cannot be used in {where_in}"),
                span,
                format!("evaluate to {want_ty} expression, or move the logic into a `def`"),
            );
            if let Some(value) = value {
                self.probe(value);
            }
            self.cx.unreachable = true;
            return None;
        }
        let result = match (self.cx.ret.clone(), value) {
            (Ret::Nothing, None) => Some(StmtKind::Return(None)),
            (Ret::Nothing, Some(value)) => {
                let place = if self.cx.kind == BodyKind::System {
                    "a system returns nothing"
                } else {
                    "the top level returns nothing"
                };
                self.err_label("`return` can't have a value here", value.span, place);
                self.probe(value);
                None
            }
            (Ret::Declared(Some(ty)), Some(value)) => self
                .store(value, &ty)
                .map(|value| StmtKind::Return(Some(value))),
            (Ret::Declared(Some(ty)), None) => {
                let ty = self.type_name(&ty);
                self.err_label(
                    "`return` needs a value",
                    span,
                    format!("this function returns `{ty}`"),
                );
                None
            }
            (Ret::Declared(None), value) => {
                if let Some(value) = value {
                    self.probe(value);
                }
                None
            }
            (Ret::Inferred, Some(value)) => match self.value(value, None) {
                Some(value) => {
                    self.cx.ret_sites.push(RetSite {
                        ty: Some(value.ty.clone()),
                        span: value.span,
                    });
                    Some(StmtKind::Return(Some(value)))
                }
                None => {
                    self.cx.ret_poison = true;
                    None
                }
            },
            (Ret::Inferred, None) => {
                self.cx.ret_sites.push(RetSite { ty: None, span });
                Some(StmtKind::Return(None))
            }
        };
        self.cx.unreachable = true;
        result
    }

    /// `Window.open(title, width, height[, resizable: Bool])`.
    fn window_open(&mut self, args: &[ast::Arg], span: Span) -> Option<StmtKind> {
        self.opens_window = true;
        if self.cx.query_eaches > 0 && !self.cx.gpu {
            self.err_label(
                "`Window.open` is not allowed inside an `every`",
                span,
                "the loop holds the world's rows; call it from top-level code",
            );
        }
        const FORM: &str = "write `Window.open(title, width, height, resizable: false)`";
        if let Some(first_named) = args.iter().position(|arg| arg.name.is_some())
            && args[first_named + 1..].iter().any(|arg| arg.name.is_none())
        {
            let kw = args[first_named].name.as_ref().expect("named");
            self.err_label(
                "named options come after the positional arguments",
                kw.span,
                FORM,
            );
            for arg in args {
                self.probe(&arg.value);
            }
            return None;
        }
        let mut first_resizable: Option<Span> = None;
        for arg in args {
            if let Some(kw) = &arg.name
                && kw.name == "resizable"
            {
                if let Some(prev) = first_resizable {
                    self.error(
                        Diagnostic::new("`resizable` was already given", kw.span)
                            .note("first given here", prev),
                    );
                    for a in args {
                        self.probe(&a.value);
                    }
                    return None;
                }
                first_resizable = Some(kw.span);
            }
        }
        for arg in args {
            if let Some(kw) = &arg.name
                && kw.name != "resizable"
            {
                let opt = kw.name.as_str();
                self.err_label(
                    format!("`Window.open` has no option `{opt}`"),
                    kw.span,
                    FORM,
                );
                for a in args {
                    self.probe(&a.value);
                }
                return None;
            }
        }
        let (pos_args, resizable_arg) = match args.last() {
            Some(last) if last.name.is_some() => (&args[..args.len() - 1], Some(last)),
            _ => (args, None),
        };
        let types = [Type::String, Type::Int, Type::Int];
        let values: Vec<Option<tir::Expr>> = pos_args
            .iter()
            .zip(&types)
            .map(|(arg, ty)| self.store(&arg.value, ty))
            .collect();
        for arg in pos_args.iter().skip(types.len()) {
            self.probe(&arg.value);
        }
        if pos_args.len() != 3 {
            if let Some(r) = resizable_arg {
                self.probe(&r.value);
                self.err_label(
                    format!(
                        "`Window.open` takes 3 arguments before `resizable:`, but {}",
                        util::were_given(pos_args.len())
                    ),
                    span,
                    FORM,
                );
            } else if pos_args.len() > 3 {
                self.err_label(
                    format!(
                        "`Window.open` takes 3 positional arguments, but {}",
                        util::were_given(pos_args.len())
                    ),
                    span,
                    FORM,
                );
            } else {
                self.arity("Window.open", 3, pos_args.len(), span);
            }
            return None;
        }
        let resizable = resizable_arg.map(|arg| self.store(&arg.value, &Type::Bool));
        let mut values = values.into_iter().collect::<Option<Vec<_>>>()?.into_iter();
        let resizable = match resizable {
            Some(Some(expr)) => Some(expr),
            Some(None) => return None,
            None => None,
        };
        Some(StmtKind::WindowOpen {
            title: values.next()?,
            width: values.next()?,
            height: values.next()?,
            resizable,
        })
    }

    /// `View.fit(w, h)`, `View.integer(w, h)`, `View.expand(w, h)`, or `View.reset`.
    fn view_stmt(
        &mut self,
        name: &ast::Ident,
        args: Option<&[ast::Arg]>,
        parens: Option<Span>,
        span: Span,
    ) -> Option<StmtKind> {
        if name.name == "reset" {
            let args = args.unwrap_or(&[]);
            self.no_keywords("View.reset", args);
            if !self.arity("View.reset", 0, args.len(), span) {
                for arg in args {
                    self.probe(&arg.value);
                }
                return None;
            }
            if let Some(parens) = parens {
                self.reject_empty_call_parens(
                    "View.reset",
                    "View.reset",
                    name.span.end,
                    parens,
                    false,
                    Some("View.reset"),
                );
            }
            return Some(StmtKind::ViewReset);
        }
        let mode = match name.name.as_str() {
            "fit" => tir::ViewMode::Fit,
            "integer" => tir::ViewMode::Integer,
            "expand" => tir::ViewMode::Expand,
            _ => unreachable!("checked by view_stmt_form"),
        };
        let method = mode.name();
        let Some(args) = args else {
            self.err_label(
                format!("`{method}` takes 2 arguments, but none were given"),
                span,
                format!("write `{method}(width, height)`"),
            );
            return None;
        };
        self.no_keywords(method, args);
        let width = args.first().and_then(|a| self.store(&a.value, &Type::Int));
        let height = args.get(1).and_then(|a| self.store(&a.value, &Type::Int));
        for arg in args.iter().skip(2) {
            self.probe(&arg.value);
        }
        if !self.arity(method, 2, args.len(), span) {
            return None;
        }
        Some(StmtKind::ViewMode {
            mode,
            width: width?,
            height: height?,
        })
    }

    /// `Draw.rect(…)` and the other shapes, written as a statement.
    fn draw(
        &mut self,
        recv: &ast::Expr,
        name: &ast::Ident,
        args: &[ast::Arg],
        span: Span,
    ) -> Option<StmtKind> {
        let Some(shape) = tir::Shape::ALL
            .into_iter()
            .find(|shape| shape.name() == name.name)
        else {
            self.draw_unknown(name);
            for arg in args {
                self.probe(&arg.value);
            }
            return None;
        };
        let head = recv.span.to(name.span);
        if !matches!(self.cx.kind, BodyKind::HeaderClause(_))
            && self
                .first_draw
                .is_none_or(|(first, _)| (head.file.0, head.start) < (first.file.0, first.start))
        {
            self.first_draw = Some((head, shape));
        }
        let statement = format!("Draw.{}", shape.name());
        let form = format!("`{}`", shape.form());
        let takes_angle = shape.takes_angle();
        let takes_end_width = shape == tir::Shape::Line;
        let angle_form = match shape {
            tir::Shape::Image => "Draw.image(x, y, image, scale, color, angle: a)",
            tir::Shape::Ellipse => "Draw.ellipse(x, y, rx, ry, color, angle: a)",
            _ => "Draw.rect(x, y, width, height, color, angle: a)",
        };
        let opt_form = if takes_angle {
            format!(
                "Draw.{}({}, color, angle: a, z: key)",
                shape.name(),
                shape.params().join(", ")
            )
        } else if takes_end_width {
            "Draw.line(x1, y1, x2, y2, width, color, end_width: w, z: key)".to_string()
        } else {
            format!(
                "Draw.{}({}, color, z: key)",
                shape.name(),
                shape.params().join(", ")
            )
        };
        let color = match self.global("Color") {
            Some(Global::Record(id)) => Type::Record(id),
            _ => unreachable!("a program that names `Draw` has the built-in `Color`"),
        };
        let gradient = self.gradient_id().map(Type::Record);
        let is_paint = |ty: &Type| *ty == color || gradient.as_ref() == Some(ty);

        // Rule 1: named argument before a positional argument.
        if let Some(first_named) = args.iter().position(|arg| arg.name.is_some())
            && args[first_named + 1..].iter().any(|arg| arg.name.is_none())
        {
            let kw = args[first_named].name.as_ref().expect("named");
            self.err_label(
                "named options come after the positional arguments",
                kw.span,
                format!("write `{opt_form}`"),
            );
            for arg in args {
                self.probe(&arg.value);
            }
            return None;
        }
        // Rule 2: duplicate `angle:`, `end_width:` or `z:`.
        let mut first_angle: Option<Span> = None;
        let mut first_end_width: Option<Span> = None;
        let mut first_z: Option<Span> = None;
        for arg in args {
            let Some(kw) = &arg.name else {
                continue;
            };
            let prev = match kw.name.as_str() {
                "angle" if takes_angle => &mut first_angle,
                "end_width" if takes_end_width => &mut first_end_width,
                "z" => &mut first_z,
                _ => continue,
            };
            if let Some(first) = *prev {
                self.error(
                    Diagnostic::new(format!("`{}` was already given", kw.name), kw.span)
                        .note("first given here", first),
                );
                for a in args {
                    self.probe(&a.value);
                }
                return None;
            }
            *prev = Some(kw.span);
        }
        // Rule 3: unknown named option (and `angle:` on shapes that don't rotate).
        for arg in args {
            let Some(kw) = &arg.name else {
                continue;
            };
            let opt = kw.name.as_str();
            if opt == "z"
                || (opt == "angle" && takes_angle)
                || (opt == "end_width" && takes_end_width)
            {
                continue;
            }
            match opt {
                "end_width" => {
                    self.err_label(
                        format!("`{statement}` has no option `end_width`"),
                        kw.span,
                        "taper a line: `Draw.line(x1, y1, x2, y2, width, color, end_width: w)`",
                    );
                }
                "taper" | "width2" | "tip_width" | "to_width" | "end" | "w2" | "width_end"
                    if takes_end_width =>
                {
                    self.err_label(
                        format!("`{statement}` has no option `{opt}`"),
                        kw.span,
                        "write `end_width: w`",
                    );
                }
                "angle" => {
                    let label = match shape {
                        tir::Shape::Circle => "a circle is the same at every angle",
                        tir::Shape::Line => "give the rotated endpoints x1, y1, x2, y2",
                        tir::Shape::Triangle => "give the rotated corners",
                        tir::Shape::Text => "text cannot be rotated",
                        _ => unreachable!("handled above"),
                    };
                    self.err_label(format!("`{statement}` takes no `angle`"), kw.span, label);
                }
                "depth" | "order" | "z_index" | "sort" => {
                    self.err_label(
                        format!("`{statement}` has no option `{opt}`"),
                        kw.span,
                        "use `z:` to order draws within a layer",
                    );
                }
                "blend" => {
                    self.err_label(
                        format!("`{statement}` has no option `blend`"),
                        kw.span,
                        "set it on the header: `render system NAME, blend: Blend::Add`",
                    );
                }
                "layer" => {
                    self.err_label(
                        format!("`{statement}` has no option `layer`"),
                        kw.span,
                        "set the layer on the `render system` header (`layer: N`), or use `z:` per draw",
                    );
                }
                "rotation" | "rot" | "rad" | "radians" if takes_angle => {
                    self.err_label(
                        format!("`{statement}` has no option `{opt}`"),
                        kw.span,
                        "use `angle:` (in radians, clockwise)",
                    );
                }
                "deg" | "degrees" if takes_angle => {
                    self.err_label(
                        format!("`{statement}` has no option `{opt}`"),
                        kw.span,
                        "use `angle:` in radians: `deg * Math::PI / 180.0`",
                    );
                }
                "pivot" | "origin" | "center" | "anchor" if takes_angle => {
                    self.err_label(
                        format!("`{statement}` rotates around its center"),
                        kw.span,
                        "offset `x` and `y` with `Math.cos` and `Math.sin` to rotate around another point",
                    );
                }
                "flip_x" | "flip_y" | "flip" if shape == tir::Shape::Image => {
                    self.err_label(
                        format!("`Draw.image` has no option `{opt}`"),
                        kw.span,
                        "mirror the image value instead: `image.flip_x`",
                    );
                }
                _ => {
                    let label = if takes_angle {
                        format!("only `angle:` and `z:` are given by name: `{opt_form}`")
                    } else if takes_end_width {
                        format!("only `end_width:` and `z:` are given by name: `{opt_form}`")
                    } else {
                        format!("only `z:` is given by name: `{opt_form}`")
                    };
                    self.err_label(
                        format!("`{statement}` has no option `{opt}`"),
                        kw.span,
                        label,
                    );
                }
            }
            for a in args {
                self.probe(&a.value);
            }
            return None;
        }

        // Partition into positional arguments and optional trailing named options.
        let first_named = args
            .iter()
            .position(|arg| arg.name.is_some())
            .unwrap_or(args.len());
        let pos_args = &args[..first_named];
        let named_args = &args[first_named..];
        let mut angle_arg: Option<&ast::Arg> = None;
        let mut end_width_arg: Option<&ast::Arg> = None;
        let mut z_arg: Option<&ast::Arg> = None;
        let mut z_first = false;
        for arg in named_args {
            match arg.name.as_ref().expect("named").name.as_str() {
                "angle" => angle_arg = Some(arg),
                "end_width" => end_width_arg = Some(arg),
                "z" => {
                    if angle_arg.is_none() && end_width_arg.is_none() {
                        z_first = true;
                    }
                    z_arg = Some(arg);
                }
                _ => unreachable!("checked above"),
            }
        }
        if (angle_arg.is_none() && end_width_arg.is_none()) || z_arg.is_none() {
            z_first = false;
        }

        let mut sheet_args: Vec<Option<(String, tir::ImageId, Span)>> = vec![None; pos_args.len()];
        let values: Vec<Option<tir::Expr>> = pos_args
            .iter()
            .enumerate()
            .map(|(i, arg)| {
                if shape == tir::Shape::Image
                    && i <= 2
                    && let Some((sheet_name, img_id)) = self.sheet_arg(&arg.value)
                {
                    sheet_args[i] = Some((sheet_name, img_id, arg.value.span));
                    None
                } else {
                    self.value(&arg.value, None)
                }
            })
            .collect();

        // Rule 4: positional order and arity rules.
        if let Some(Some(first)) = values.first()
            && is_paint(&first.ty)
        {
            self.err_label(
                format!("`{statement}` takes its color last"),
                first.span,
                format!("write {form}"),
            );
            for a in named_args {
                self.probe(&a.value);
            }
            return None;
        }
        if shape == tir::Shape::Text && !self.text_form(&values, &color, span, false) {
            for a in named_args {
                self.probe(&a.value);
            }
            return None;
        }
        if shape == tir::Shape::Image
            && !self.image_form(
                pos_args,
                &values,
                &sheet_args,
                &color,
                span,
                angle_arg.is_none(),
            )
        {
            for a in named_args {
                self.probe(&a.value);
            }
            return None;
        }
        if matches!(shape, tir::Shape::Rect | tir::Shape::Ellipse)
            && angle_arg.is_none()
            && pos_args.len() == 6
            && (values[4].as_ref().is_some_and(|v| is_paint(&v.ty))
                || (values[4].as_ref().is_some_and(|v| is_number(&v.ty))
                    && values[5].as_ref().is_some_and(|v| is_paint(&v.ty))))
        {
            self.err_label(
                format!("`{statement}` takes its angle by name"),
                span,
                format!("write `{angle_form}`"),
            );
            for a in named_args {
                self.probe(&a.value);
            }
            return None;
        }
        let want = shape.params().len() + 1;
        if pos_args.len() != want {
            if let Some(first_opt) = named_args.first() {
                let first_name = first_opt.name.as_ref().expect("named").name.as_str();
                let hint = if first_name == "angle" && z_arg.is_none() {
                    format!("`{angle_form}`")
                } else if first_name == "end_width" && z_arg.is_none() {
                    "`Draw.line(x1, y1, x2, y2, width, color, end_width: w)`".to_string()
                } else {
                    format!("`{opt_form}`")
                };
                self.err_label(
                    format!(
                        "`{statement}` takes {} before `{first_name}:`, but {}",
                        util::count(want, "argument"),
                        util::were_given(pos_args.len())
                    ),
                    span,
                    hint,
                );
                for a in named_args {
                    self.probe(&a.value);
                }
            } else {
                self.err_label(
                    format!(
                        "`{statement}` takes {}, but {}",
                        util::count(want, "argument"),
                        util::were_given(pos_args.len())
                    ),
                    span,
                    form,
                );
            }
            return None;
        }

        // Rule 5: type check positional arguments and optional named options in written order.
        let mut types = shape.param_types();
        types.push(color.clone());
        let color_index = types.len() - 1;
        let mut converted = Vec::new();
        let mut ok = true;
        for (index, (value, ty)) in values.into_iter().zip(&types).enumerate() {
            let value = match value {
                None if shape == tir::Shape::Image && index == 2 => {
                    if let Some((ref sheet_name, img_id, arg_span)) = sheet_args[2]
                        && let Some((_, _, frames)) = self.image_decls[img_id.0].sheet_counts()
                    {
                        let noun = if frames == 1 { "frame" } else { "frames" };
                        self.err_label(
                            format!("`{sheet_name}` is a sheet of {frames} {noun}"),
                            arg_span,
                            format!("draw one: `{sheet_name}[i]`"),
                        );
                    }
                    None
                }
                Some(value) if index == color_index && gradient.as_ref() == Some(&value.ty) => {
                    match shape {
                        tir::Shape::Text => {
                            self.err_label(
                                "`Draw.text` takes a `Color`, not a `Gradient`",
                                value.span,
                                "a gradient paints shapes: give the text a color",
                            );
                            None
                        }
                        tir::Shape::Image => {
                            self.err_label(
                                "`Draw.image` takes a `Color`, not a `Gradient`",
                                value.span,
                                "a gradient paints shapes: tint the image with a color",
                            );
                            None
                        }
                        _ => Some(value),
                    }
                }
                Some(value) if *ty == Type::String => self.text_value(value, &statement),
                Some(value) if *ty == Type::Image => {
                    self.image_draw_value(value, &pos_args[index].value, &form)
                }
                Some(_)
                    if shape == tir::Shape::Image
                        && index == 3
                        && images::is_negative_number_literal(&pos_args[index].value) =>
                {
                    self.err_label(
                        "a scale is greater than zero",
                        pos_args[index].value.span,
                        "mirror with `image.flip_x` or `image.flip_y`",
                    );
                    None
                }
                Some(value) => self.convert(value, ty, Some(form.clone())),
                None => None,
            };
            match value {
                Some(value) => converted.push(value),
                None => ok = false,
            }
        }
        let mut angle_expr: Option<tir::Expr> = None;
        let mut end_width_expr: Option<tir::Expr> = None;
        let mut z_expr: Option<tir::Expr> = None;
        for arg in named_args {
            let slot = match arg.name.as_ref().expect("named").name.as_str() {
                "angle" => &mut angle_expr,
                "end_width" => &mut end_width_expr,
                "z" => &mut z_expr,
                _ => unreachable!("checked above"),
            };
            match self.store(&arg.value, &Type::Float) {
                Some(value) => *slot = Some(value),
                None => ok = false,
            }
        }
        ok.then_some(StmtKind::Draw {
            shape,
            args: converted,
            angle: angle_expr.map(Box::new),
            end_width: end_width_expr.map(Box::new),
            z: z_expr.map(Box::new),
            z_first,
            head,
        })
    }

    /// Rules on the form of `Draw.image`'s positional arguments (after named
    /// args and a `Color` first): an image, sheet or string first or second;
    /// four arguments with a non-`Color` last; six arguments with two numbers
    /// for scale; six positional arguments (without `angle:`) whose 5th is
    /// `Color`. Reports the first that applies and returns false, or returns true.
    fn image_form(
        &mut self,
        args: &[ast::Arg],
        values: &[Option<tir::Expr>],
        sheet_args: &[Option<(String, tir::ImageId, Span)>],
        color: &Type,
        span: Span,
        no_angle: bool,
    ) -> bool {
        let form = tir::Shape::Image.form();
        for i in 0..args.len().min(2) {
            let is_image_like = sheet_args[i].is_some()
                || values[i]
                    .as_ref()
                    .is_some_and(|v| matches!(v.ty, Type::Image | Type::String));
            if is_image_like {
                self.err_label(
                    "`Draw.image` takes its image third",
                    args[i].value.span,
                    format!("write `{form}`"),
                );
                return false;
            }
        }
        if args.len() == 4 && values[3].as_ref().is_some_and(|last| last.ty != *color) {
            self.err_label(
                "`Draw.image` takes a color last",
                span,
                "`Color(255, 255, 255)` draws the image as it is",
            );
            return false;
        }
        if args.len() == 6
            && values[3].as_ref().is_some_and(|v| is_number(&v.ty))
            && values[4].as_ref().is_some_and(|v| is_number(&v.ty))
        {
            self.err_label(
                "`Draw.image` takes one scale",
                span,
                "the size of a texel in points: an image 16 texels wide at a scale of 2 is 32 points wide",
            );
            return false;
        }
        if no_angle && args.len() == 6 && values[4].as_ref().is_some_and(|v| v.ty == *color) {
            self.err_label(
                "`Draw.image` takes its angle by name",
                span,
                "write `Draw.image(x, y, image, scale, color, angle: a)`",
            );
            return false;
        }
        true
    }

    /// The image argument of `Draw.image`, which must be an `Image`.
    fn image_draw_value(
        &mut self,
        value: tir::Expr,
        ast_arg: &ast::Expr,
        form: &str,
    ) -> Option<tir::Expr> {
        if value.ty == Type::Image {
            return Some(value);
        }
        if value.ty == Type::String {
            let path = images::plain_string(ast_arg).unwrap_or_else(|| "…".to_string());
            self.err_label(
                "`Draw.image` takes an `Image` to draw",
                value.span,
                format!("declare the image at the top level, as `HERO = Image(\"{path}\")`, and draw `HERO`"),
            );
            return None;
        }
        if is_number(&value.ty) {
            self.err_label(
                "`Draw.image` takes an `Image` to draw",
                value.span,
                "a frame of a sheet is written `SHEET[n]`",
            );
            return None;
        }
        self.convert(value, &Type::Image, Some(form.to_string()))
    }

    /// The rules on the form of the arguments of `Draw.text` that come
    /// before their count: by name, then a `String` first or second, then a
    /// size left out. Reports the first that applies and returns false, or
    /// returns true.
    fn text_form(
        &mut self,
        values: &[Option<tir::Expr>],
        color: &Type,
        span: Span,
        named: bool,
    ) -> bool {
        if named {
            return false;
        }
        let form = tir::Shape::Text.form();
        if let Some(text) = values
            .iter()
            .take(2)
            .flatten()
            .find(|value| value.ty == Type::String)
        {
            self.err_label(
                "`Draw.text` takes its text third",
                text.span,
                format!("write `{form}`"),
            );
            return false;
        }
        if let [_, _, Some(text), Some(last)] = values
            && text.ty == Type::String
            && last.ty == *color
        {
            self.err_label(
                "`Draw.text` needs a size",
                span,
                format!("write `{form}`: the size is the height of a line in points"),
            );
            return false;
        }
        true
    }

    /// The text of `Draw.text`, which must be a `String`.
    fn text_value(&mut self, value: tir::Expr, statement: &str) -> Option<tir::Expr> {
        if value.ty == Type::String {
            return Some(value);
        }
        let name = match &value.kind {
            tir::ExprKind::Read(place) if plain_place(place) => self.snippet(value.span),
            _ => None,
        }
        .unwrap_or("…")
        .to_string();
        self.err_label(
            format!("`{statement}` takes a `String` to draw"),
            value.span,
            format!("write `\"#{{{name}}}\"` to draw a value"),
        );
        None
    }

    /// Reports a member of `Draw` that is not one of its shapes.
    pub(super) fn draw_unknown(&mut self, name: &ast::Ident) {
        let member = name.name.as_str();
        match member {
            "camera" | "begin_camera" | "end_camera" | "set_camera" => {
                self.err_label(
                    format!("`Draw` has no `{member}`"),
                    name.span,
                    "attach a camera on the `render system` header: `render system name, camera: cam`",
                );
                return;
            }
            "layer" | "set_layer" => {
                self.err_label(
                    format!("`Draw` has no `{member}`"),
                    name.span,
                    "set the layer on the `render system` header (`render system name, layer: N`), or pass `z:` on `Draw.*`",
                );
                return;
            }
            "filter" | "set_filter" => {
                self.err_label(
                    format!("`Draw` has no `{member}`"),
                    name.span,
                    "set `View.filter` or add `filter: Filter::…` to the `render system` header",
                );
                return;
            }
            _ => {}
        }
        let label = match member {
            "gradient" | "rect_gradient" | "gradient_rect" | "circle_gradient" => Some(
                "put a `Gradient` in the color slot: `Draw.rect(x, y, width, height, Gradient.down(top, bottom))`",
            ),
            "polygon" | "poly" | "quad" | "path" => Some(
                "write `Draw.triangle(x1, y1, x2, y2, x3, y3, color)`, or a tapered `Draw.line(…, end_width: w)`",
            ),
            "curve" | "bezier" | "spline" | "arc" => {
                Some("draw a curve as a chain of `Draw.line(…, end_width: w)`")
            }
            "capsule" | "taper" | "stroke" => {
                Some("write `Draw.line(x1, y1, x2, y2, width, color, end_width: w)`")
            }
            "light" | "glow" => {
                Some("draw a `Gradient.out` shape in `render system NAME, blend: Blend::Add`")
            }
            "blend" | "set_blend" | "blend_mode" => {
                Some("set it on the header: `render system NAME, blend: Blend::Add`")
            }
            _ => None,
        };
        if let Some(label) = label {
            self.err_label(format!("`Draw` has no `{member}`"), name.span, label);
            return;
        }
        let write = match member {
            "rectangle" | "square" | "box" => tir::Shape::Rect.form(),
            "disc" => tir::Shape::Circle.form(),
            "oval" | "ellipse_rotated" => tir::Shape::Ellipse.form(),
            "point" | "pixel" => "Draw.rect(x, y, 1, 1, color)".to_string(),
            "print" | "puts" | "string" | "label" | "write" | "fill_text" => {
                tir::Shape::Text.form()
            }
            "sprite" | "texture" | "picture" | "bitmap" | "blit" | "spr" => {
                tir::Shape::Image.form()
            }
            "image_rotated" | "rotated_image" | "sprite_rotated" | "image_ex" | "texture_pro" => {
                "Draw.image(x, y, image, scale, color, angle: a)".to_string()
            }
            "rect_rotated" | "rotated_rect" | "rect_pro" => {
                "Draw.rect(x, y, width, height, color, angle: a)".to_string()
            }
            _ => tir::Shape::ALL
                .into_iter()
                .min_by_key(|shape| util::edit_distance(member, shape.name()))
                .map(tir::Shape::form)
                .expect("there are shapes"),
        };
        self.err_label(
            format!("`Draw` has no `{member}`"),
            name.span,
            format!("write `{write}`"),
        );
    }

    fn emit(&mut self, event: &ast::Expr) -> Option<StmtKind> {
        let kind = self.emit_kind(event)?;
        if let StmtKind::Emit { event: id, .. } = &kind
            && self.is_builtin(self.records[self.events[id.0].record.0].decl.span)
        {
            let name = self.events[id.0].name.clone();
            self.err_label(
                format!("`{name}` is a built-in event and can't be emitted"),
                event.span,
                "the runtime emits it when a tick begins",
            );
            return None;
        }
        Some(kind)
    }

    fn emit_kind(&mut self, event: &ast::Expr) -> Option<StmtKind> {
        // A bare event name, when every field has a default.
        if let ast::ExprKind::Const(name) = &event.kind
            && let Some(Global::Record(record)) = self.global(name)
            && let tir::RecordKind::Event(id) = self.records[record.0].kind
        {
            return match self.construct_defaults(record, event.span) {
                Ok(value) => Some(StmtKind::Emit {
                    event: id,
                    value: value?,
                }),
                Err(missing) => {
                    let fields: Vec<String> = missing.iter().map(|f| format!("{f}: …")).collect();
                    self.err_label(
                        format!("event `{name}` has fields without defaults"),
                        event.span,
                        format!("construct it: `{name}({})`", fields.join(", ")),
                    );
                    None
                }
            };
        }
        let value = self.value(event, None)?;
        if let Type::Record(record) = value.ty
            && let tir::RecordKind::Event(id) = self.records[record.0].kind
        {
            return Some(StmtKind::Emit { event: id, value });
        }
        let found = self.type_name(&value.ty);
        self.err_label(
            format!("`emit` needs an event, found `{found}`"),
            value.span,
            "events are declared with `event`",
        );
        None
    }

    // ----- loops -----

    /// Declares a block parameter, which must not reuse a name in scope.
    fn declare_param(&mut self, spec: ParamSpec<'_>) -> LocalId {
        let name = &spec.name.name;
        let message = format!("block parameter `{name}` reuses a name that is already in scope");
        if let Some(existing) = self.cx.lookup(name) {
            let first = self.cx.meta[existing.0].span;
            self.error(
                Diagnostic::new(message, spec.name.span)
                    .note(format!("`{name}` is defined here"), first),
            );
        } else if self.is_self_field(name) {
            self.err_label(
                message,
                spec.name.span,
                format!("`{name}` is a field of `self`"),
            );
        }
        self.plain_name("block parameter", name, spec.name.span);
        let local = self.declare_local(name, spec.name.span, spec.ty, spec.kind, spec.readonly);
        self.cx.meta[local.0].block_param = true;
        local
    }

    /// Checks the body of a loop with its block parameters in scope.
    /// `construct` names the loop: "the `while`". Returns the parameters'
    /// locals, the body, and whether a `break` leaves the loop.
    fn loop_body(
        &mut self,
        construct: &'static str,
        params: Vec<ParamSpec<'_>>,
        body: &ast::Block,
    ) -> (Vec<LocalId>, tir::Block, bool) {
        let before = self.cx.unreachable;
        self.push_scope(Some(construct));
        let locals: Vec<LocalId> = params
            .into_iter()
            .map(|spec| self.declare_param(spec))
            .collect();
        self.cx.loops.push(false);
        let (block, _) = self.stmts(body.stmts.iter(), Mode::Stmt, None);
        let saw_break = self.cx.loops.pop().unwrap_or(false);
        self.pop_scope();
        self.cx.unreachable = before;
        (locals, block, saw_break)
    }

    /// Reports a block with more parameters than its loop provides.
    fn block_params(&mut self, method: &str, most: usize, block: &ast::DoBlock) -> bool {
        if block.params.len() <= most {
            return true;
        }
        self.err(
            format!(
                "the block of `{method}` takes at most {}, but {}",
                util::count(most, "parameter"),
                util::were_given(block.params.len())
            ),
            block.params[most].span,
        );
        false
    }

    /// A method call with a `do` block: a counting loop or a list
    /// iteration.
    fn loop_stmt(
        &mut self,
        recv: &ast::Expr,
        name: &ast::Ident,
        args: Option<&[ast::Arg]>,
        parens: Option<Span>,
        block: &ast::DoBlock,
    ) -> Option<StmtKind> {
        let method = name.name.as_str();
        let args = args.unwrap_or(&[]);
        match method {
            "times" | "upto" | "downto" => {
                self.no_keywords(method, args);
                let wanted = usize::from(method != "times");
                let arity_ok = self.arity(method, wanted, args.len(), name.span);
                let start = self.store(recv, &Type::Int);
                if method == "times"
                    && arity_ok
                    && start.is_some()
                    && let Some(parens) = parens
                {
                    self.reject_empty_member_parens(recv, name, parens, false);
                }
                let bound = if arity_ok && wanted == 1 {
                    self.store(&args[0].value, &Type::Int)
                } else {
                    for arg in args {
                        self.probe(&arg.value);
                    }
                    None
                };
                let params_ok = self.block_params(method, 1, block);
                let specs = block
                    .params
                    .iter()
                    .map(|param| ParamSpec {
                        name: param,
                        ty: Some(Type::Int),
                        kind: tir::LocalKind::Var,
                        readonly: Some(ReadOnly::CountParam(param.name.clone())),
                    })
                    .collect();
                let (locals, body, _) = self.loop_body("the `do` block", specs, &block.body);
                if !arity_ok || !params_ok {
                    return None;
                }
                let (from, to, inclusive, down) = match method {
                    "times" => (
                        mk(ExprKind::Int(0), Type::Int, recv.span),
                        start?,
                        false,
                        false,
                    ),
                    "upto" => (start?, bound?, true, false),
                    _ => (start?, bound?, true, true),
                };
                Some(StmtKind::Count {
                    var: locals.first().copied(),
                    from,
                    to,
                    inclusive,
                    down,
                    body,
                })
            }
            "each" | "each_with_index" => {
                self.no_keywords(method, args);
                let arity_ok = self.arity(method, 0, args.len(), name.span);
                let list = self.value(recv, None);
                let elem = match &list {
                    Some(tir::Expr {
                        ty: Type::List(elem),
                        ..
                    }) => Some(elem.value_type()),
                    Some(other) => {
                        let found = self.type_name(&other.ty);
                        self.err_label(
                            format!("`{method}` iterates a list, found `{found}`"),
                            other.span,
                            "only lists are iterated with a `do` block",
                        );
                        None
                    }
                    None => None,
                };
                if arity_ok
                    && elem.is_some()
                    && let Some(parens) = parens
                {
                    self.reject_empty_member_parens(recv, name, parens, false);
                }
                let most = if method == "each" { 1 } else { 2 };
                let params_ok = self.block_params(method, most, block);
                let specs = block
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, param)| ParamSpec {
                        name: param,
                        ty: match i {
                            0 => elem.clone(),
                            1 if most == 2 => Some(Type::Int),
                            _ => None,
                        },
                        kind: tir::LocalKind::Var,
                        readonly: Some(if i == 1 {
                            ReadOnly::IndexParam(param.name.clone())
                        } else {
                            ReadOnly::ListParam(param.name.clone())
                        }),
                    })
                    .collect();
                let (locals, body, _) = self.loop_body("the `do` block", specs, &block.body);
                elem.as_ref()?;
                if !arity_ok || !params_ok {
                    return None;
                }
                Some(StmtKind::ListEach {
                    list: list?,
                    elem: locals.first().copied(),
                    index: locals.get(1).copied(),
                    body,
                })
            }
            _ => {
                self.stray_block(name);
                None
            }
        }
    }

    /// A query loop. Each component parameter is a view; whether the body
    /// writes through it is recorded on its term.
    fn every(
        &mut self,
        query: &ast::Query,
        params: &[ast::Ident],
        body: &ast::Block,
    ) -> Option<StmtKind> {
        let checked = self.query(query);
        let mut count_ok = true;
        if !query.terms.is_empty() && params.len() != query.terms.len() {
            let span = match (params.first(), params.last()) {
                (Some(first), Some(last)) => first.span.to(last.span),
                _ => query.span,
            };
            self.err_label(
                format!(
                    "this query has {}, but its block takes {}",
                    util::count(query.terms.len(), "term"),
                    util::count(params.len(), "parameter")
                ),
                span,
                "the block takes one parameter per term, in order",
            );
            count_ok = false;
        }
        let specs = params
            .iter()
            .enumerate()
            .map(|(i, param)| {
                let (ty, kind) = match checked.terms.get(i) {
                    Some(Some(tir::Term::Entity)) => (Some(Type::Entity), tir::LocalKind::Var),
                    Some(Some(tir::Term::Component { component, .. })) => (
                        self.components[component.0].record.map(Type::Record),
                        tir::LocalKind::View,
                    ),
                    _ => (None, tir::LocalKind::Var),
                };
                ParamSpec {
                    name: param,
                    ty,
                    kind,
                    readonly: None,
                }
            })
            .collect();
        self.cx.query_eaches += 1;
        let (locals, mut body, _) = self.loop_body("the `every`", specs, body);
        self.cx.query_eaches -= 1;
        if !count_ok {
            return None;
        }
        let mut query = checked.finish()?;
        let mut named = vec![false; locals.len()];
        walk::block(&mut body, &mut |node| {
            if let walk::Node::Local(id) = node
                && let Some(at) = locals.iter().position(|local| *local == id)
            {
                named[at] = true;
            }
        });
        for ((term, local), named) in query.terms.iter_mut().zip(&locals).zip(named) {
            if let tir::Term::Component { write, touched, .. } = term {
                *write = self.cx.meta[local.0].written;
                *touched = named;
            }
        }
        Some(StmtKind::Every {
            query,
            params: locals,
            body,
            // Decided by the effect analysis.
            run: tir::Run::Inside,
        })
    }

    /// `on Event do |event| … end`.
    fn on(
        &mut self,
        event: &ast::Ident,
        params: &[ast::Ident],
        body: &ast::Block,
    ) -> Option<StmtKind> {
        let name = &event.name;
        let found = match self.global(name) {
            Some(Global::Record(record)) => match self.records[record.0].kind {
                tir::RecordKind::Event(id) => Some((id, record)),
                _ => {
                    let kind = self.global_kind(Global::Record(record));
                    self.err_label(
                        format!("`{name}` is {kind}, not an event"),
                        event.span,
                        "`on` receives events, which are declared with `event`",
                    );
                    None
                }
            },
            Some(global) => {
                let kind = self.global_kind(global);
                self.err_label(
                    format!("`{name}` is {kind}, not an event"),
                    event.span,
                    "`on` receives events, which are declared with `event`",
                );
                None
            }
            None if BUILTIN_NAMES.contains(&name.as_str()) => {
                self.err_label(
                    format!("`{name}` is not an event"),
                    event.span,
                    "`on` receives events, which are declared with `event`",
                );
                None
            }
            None => {
                let candidates: Vec<String> = self.events.iter().map(|e| e.name.clone()).collect();
                self.unknown(
                    format!("unknown event `{name}`"),
                    event.span,
                    name,
                    &candidates,
                );
                None
            }
        };
        let mut params_ok = true;
        if params.len() > 1 {
            self.err(
                format!(
                    "the block of `on` takes at most 1 parameter, but {}",
                    util::were_given(params.len())
                ),
                params[1].span,
            );
            params_ok = false;
        }
        let specs = params
            .iter()
            .enumerate()
            .map(|(i, param)| ParamSpec {
                name: param,
                ty: match (i, found) {
                    (0, Some((_, record))) => Some(Type::Record(record)),
                    _ => None,
                },
                kind: tir::LocalKind::Var,
                readonly: Some(ReadOnly::OnParam(param.name.clone())),
            })
            .collect();
        let (locals, body, _) = self.loop_body("the `on`", specs, body);
        let (event, _) = found?;
        if !params_ok {
            return None;
        }
        Some(StmtKind::On {
            event,
            param: locals.first().copied(),
            body,
        })
    }
}
