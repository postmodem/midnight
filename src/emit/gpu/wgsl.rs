//! The intermediate form as WGSL: one module per block.
//!
//! A module declares, in this order: the uniform words, the types the
//! block uses, its bindings (the uniform words, each outer column, each
//! inner column, the error word if the block can fail, then the two zeros
//! `mn_z` if it is strict), the state of `rand`, the functions the block
//! reaches, and the entry point `main`, which runs one row.
//!
//! A column is an `array<u32>` holding the bytes of the C array. A field
//! is read from the word that holds it by shifting and masking, and a
//! field narrower than a word is written by replacing its bits in that
//! word. In a column the block does not write, a row can be any number of
//! bytes, so the word and the shift of a one- or two-byte field are worked
//! out from the row.

use std::fmt::Write as _;

use super::check;
use super::ir::{
    BinOp, Cell, DrawWord, Expr, Func, MathFn, Stmt, Storage, Ty, UnOp, Uses, closure,
};
use super::layout::gpu_struct;
use super::lower::{Block, INNER_ROW, Lowered, ROW};

/// Rows a dispatch covers along x: MN_GPU_ROW_SPAN.
const ROW_SPAN: u32 = 65535 * 64;

/// Every block's shader, each after a comment line that names it.
pub fn listing(gpu: &Lowered) -> String {
    let mut out = String::new();
    for block in &gpu.blocks {
        if block.id > 0 {
            out.push('\n');
        }
        let _ = writeln!(out, "// system {}, every {}", block.system, block.every);
        out.push_str(&module(gpu, block));
    }
    if gpu.check {
        out.push_str("\n// the strict check\n");
        out.push_str(&check_module(gpu));
    }
    out
}

/// The records a piece of code names, each after the records it holds,
/// and whether any of it holds an entity or an image.
pub fn struct_order(
    gpu: &Lowered,
    records: impl Iterator<Item = usize>,
) -> (Vec<usize>, bool, bool) {
    fn visit(
        gpu: &Lowered,
        record: usize,
        order: &mut Vec<usize>,
        entity: &mut bool,
        image: &mut bool,
    ) {
        if order.contains(&record) {
            return;
        }
        for (_, ty) in gpu_struct(gpu.prog, record).fields {
            match ty {
                Ty::Record(inner) => visit(gpu, inner, order, entity, image),
                Ty::Entity => *entity = true,
                Ty::Image => *image = true,
                _ => {}
            }
        }
        order.push(record);
    }
    let mut order = Vec::new();
    let mut entity = false;
    let mut image = false;
    for record in records {
        visit(gpu, record, &mut order, &mut entity, &mut image);
    }
    (order, entity, image)
}

/// The shader of one block.
pub fn module(gpu: &Lowered, block: &Block) -> String {
    let mut printer = Printer {
        gpu: Some(gpu),
        out: String::new(),
        indent: 0,
        draws: block.draws,
    };
    let p = &mut printer;

    p.line("struct Words {");
    for word in 0..block.uniform_words {
        let ty = p.ty(gpu.uniforms.words[word as usize]);
        p.line(&format!("    w{word}: {ty},"));
    }
    p.line("}");
    let (records, holds_entity, holds_image) =
        struct_order(gpu, block.uses.records.iter().copied());
    if block.uses.entity || holds_entity {
        p.line("struct MnEntity {");
        p.line("    index: u32,");
        p.line("    generation: u32,");
        p.line("}");
    }
    if block.uses.image || holds_image {
        p.line("struct MnImage {");
        p.line("    head: u32,");
        p.line("    frame: u32,");
        p.line("}");
    }
    for record in records {
        let item = gpu_struct(gpu.prog, record);
        p.line(&format!("struct {} {{", item.name));
        for (name, ty) in &item.fields {
            let ty = p.ty(*ty);
            p.line(&format!("    {name}: {ty},"));
        }
        p.line("}");
    }
    p.out.push('\n');

    let mut binding = 0usize;
    let bind = |p: &mut Printer, binding: &mut usize, declaration: &str| {
        p.line(&format!("@group(0) @binding({binding}) {declaration}"));
        *binding += 1;
    };
    bind(p, &mut binding, "var<uniform> u: Words;");
    for (index, column) in block.outer.iter().enumerate() {
        let access = if column.write { "read_write" } else { "read" };
        bind(
            p,
            &mut binding,
            &format!("var<storage, {access}> c{index}: array<u32>;"),
        );
    }
    for index in 0..block.inner.len() {
        bind(
            p,
            &mut binding,
            &format!("var<storage, read> s{index}: array<u32>;"),
        );
    }
    if block.uses.fails {
        bind(
            p,
            &mut binding,
            "var<storage, read_write> g_error: atomic<u32>;",
        );
    }
    if block.uses.opaque {
        bind(p, &mut binding, "var<storage, read> mn_z: array<u32, 2>;");
    } else if block.strict {
        binding += 1;
    }
    if block.draws != 0 {
        bind(
            p,
            &mut binding,
            "var<storage, read_write> records: array<u32>;",
        );
    }
    if block.uses.rand_state {
        p.line("var<private> g_key: u32;");
        p.line("var<private> g_draws: u32;");
    }
    p.out.push('\n');

    for func in &gpu.library.funcs {
        if block.uses.calls.contains(&func.name) {
            p.function(func);
            p.out.push('\n');
        }
    }

    p.line("@compute @workgroup_size(64)");
    p.line("fn main(@builtin(global_invocation_id) gid: vec3<u32>) {");
    p.indent = 1;
    p.line(&format!("let {ROW} = gid.x + gid.y * {ROW_SPAN}u;"));
    p.line(&format!("if ({ROW} >= u.w0) {{"));
    p.line("    return;");
    p.line("}");
    p.stmts(&block.body);
    p.indent = 0;
    p.line("}");
    printer.out
}

/// The shader of the strict check, in the layout `MnGpuCheck` gives: the
/// run for row `row` writes the result of each expression over the row's
/// inputs.
/// The WGSL of the strict `/` and `sqrt` of GPU code, `s32_div` and
/// `s32_sqrt`, as every shader that calls them has them: what the 2D
/// renderer paints gradients with. Neither calls another helper or binds
/// anything.
pub fn strict_div_sqrt() -> String {
    let mut library = super::ir::Library::default();
    super::helpers::require(&mut library, super::helpers::DIV_F);
    super::helpers::require(&mut library, super::helpers::SQRT_F);
    let mut printer = Printer {
        gpu: None,
        out: String::new(),
        indent: 0,
        draws: 0,
    };
    for name in [super::helpers::DIV_F, super::helpers::SQRT_F] {
        printer.function(library.get(name));
        printer.out.push('\n');
    }
    printer.out
}

pub fn check_module(gpu: &Lowered) -> String {
    let mut printer = Printer {
        gpu: Some(gpu),
        out: String::new(),
        indent: 0,
        draws: 0,
    };
    let p = &mut printer;
    p.line("@group(0) @binding(0) var<storage, read> mn_in: array<u32>;");
    p.line("@group(0) @binding(1) var<storage, read_write> mn_out: array<u32>;");
    p.line("@group(0) @binding(2) var<storage, read> mn_z: array<u32, 2>;");
    p.out.push('\n');
    let mut direct = Uses::default();
    direct.calls.insert(check::CHECK.to_string());
    let reached = closure(&gpu.library, &direct);
    for func in &gpu.library.funcs {
        if reached.calls.contains(&func.name) {
            p.function(func);
            p.out.push('\n');
        }
    }
    let inputs = check::INPUTS.len();
    let results = check::EXPRESSIONS;
    p.line("@compute @workgroup_size(64)");
    p.line("fn main(@builtin(global_invocation_id) gid: vec3<u32>) {");
    p.line(&format!("    let {ROW} = gid.x;"));
    p.line(&format!("    if ({ROW} >= {inputs}u) {{"));
    p.line("        return;");
    p.line("    }");
    for (index, name) in ["a", "b", "c"].iter().enumerate() {
        p.line(&format!(
            "    let {name} = bitcast<f32>(mn_in[{ROW} * 3u + {index}u]);"
        ));
    }
    p.line(&format!("    for (var k = 0; k < {results}; k++) {{"));
    p.line(&format!(
        "        mn_out[{ROW} * {results}u + u32(k)] = {}(a, b, c, k);",
        check::CHECK
    ));
    p.line("    }");
    p.line("}");
    printer.out
}

/// Where a field's bits start in the word that holds them.
enum Shift {
    Fixed(u32),
    /// An expression: it depends on the row.
    Computed(String),
}

struct Printer<'g, 'a> {
    /// The program's GPU code; `None` while printing helpers alone.
    gpu: Option<&'g Lowered<'a>>,
    out: String,
    indent: usize,
    /// In a block's shader, the number of its draw statements.
    draws: u32,
}

/// The word of a draw record that holds the four bytes of a `Color` value
/// `color`, red lowest.
fn color_word(color: &str) -> String {
    format!(
        "u32({color}.f_r) | (u32({color}.f_g) << 8u) | (u32({color}.f_b) << 16u) | \
         (u32({color}.f_a) << 24u)"
    )
}

fn symbol(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
    }
}

/// Whether control never reaches the end of these statements.
fn leaves(stmts: &[Stmt]) -> bool {
    matches!(
        stmts.last(),
        Some(Stmt::Break | Stmt::Continue | Stmt::Return(_))
    )
}

/// Rows of the nested `each` per round of its loop.
const UNROLL: u32 = 8;

/// Whether the body of the nested `each` can be printed several times per
/// round: nothing in it leaves the loop, and no `next` sits in a `Once`.
fn unrollable(body: &[Stmt]) -> bool {
    body.iter().all(|stmt| match stmt {
        Stmt::Break | Stmt::Return(_) => false,
        Stmt::If(_, then, else_) => unrollable(then) && unrollable(else_),
        Stmt::Once(inner) => !continues(inner),
        _ => true,
    })
}

/// Whether a `Continue` for the enclosing loop is among these statements.
fn continues(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Continue => true,
        Stmt::If(_, then, else_) => continues(then) || continues(else_),
        Stmt::Once(inner) => continues(inner),
        _ => false,
    })
}

/// The body with each `next` made a `Break` out of a `Once` around the
/// body, or `None` when it has no `next`.
fn without_next(body: &[Stmt]) -> Option<Vec<Stmt>> {
    fn rewrite(stmts: &[Stmt]) -> Vec<Stmt> {
        stmts
            .iter()
            .map(|stmt| match stmt {
                Stmt::Continue => Stmt::Break,
                Stmt::If(cond, then, else_) => {
                    Stmt::If(cond.clone(), rewrite(then), rewrite(else_))
                }
                other => other.clone(),
            })
            .collect()
    }
    continues(body).then(|| rewrite(body))
}

impl<'g, 'a> Printer<'g, 'a> {
    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn lowered(&self) -> &'g Lowered<'a> {
        self.gpu
            .expect("helpers printed alone name no record and no site")
    }

    fn ty(&self, ty: Ty) -> String {
        match ty {
            Ty::Void => unreachable!("no value has no type"),
            Ty::I32 => "i32".to_string(),
            Ty::U32 => "u32".to_string(),
            Ty::F32 => "f32".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Entity => "MnEntity".to_string(),
            Ty::Image => "MnImage".to_string(),
            Ty::Record(id) => gpu_struct(self.lowered().prog, id).name,
        }
    }

    /// An expression as an operand: in parentheses unless it is a name,
    /// a literal or a call.
    fn expr(&self, expr: &Expr) -> String {
        match expr {
            Expr::Unary(..) | Expr::Binary(..) => format!("({})", self.top(expr)),
            _ => self.top(expr),
        }
    }

    /// An expression where nothing surrounds it.
    fn top(&self, expr: &Expr) -> String {
        match expr {
            Expr::I32(i32::MIN) => "(-2147483647i - 1i)".to_string(),
            Expr::I32(value) if *value < 0 => format!("({value}i)"),
            Expr::I32(value) => format!("{value}i"),
            Expr::U32(value) => format!("{value}u"),
            Expr::Hex(value) => format!("{value:#x}u"),
            Expr::F32(value) if value.is_sign_negative() => format!("({value:?}f)"),
            Expr::F32(value) => format!("{value:?}f"),
            Expr::F32Bits(bits) => format!("bitcast<f32>({bits:#x}u)"),
            Expr::Bool(value) => value.to_string(),
            Expr::Var(name) => name.clone(),
            Expr::Field(base, name) => format!("{}.{name}", self.expr(base)),
            Expr::Uniform(word, _) => format!("u.w{word}"),
            Expr::Key => "g_key".to_string(),
            Expr::Draws => "g_draws".to_string(),
            Expr::Site(site) => format!("{}u", self.lowered().site_index[*site]),
            Expr::Load(cell) => self.load(cell),
            Expr::Unary(op, inner) => {
                let symbol = match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                };
                format!("{symbol}{}", self.expr(inner))
            }
            Expr::Binary(op, lhs, rhs) => {
                format!("{} {} {}", self.expr(lhs), symbol(*op), self.expr(rhs))
            }
            Expr::Select { cond, then, else_ } => format!(
                "select({}, {}, {})",
                self.top(else_),
                self.top(then),
                self.top(cond)
            ),
            Expr::Cast(ty, inner) => format!("{}({})", self.ty(*ty), self.top(inner)),
            Expr::Bits(ty, inner) => format!("bitcast<{}>({})", self.ty(*ty), self.top(inner)),
            Expr::Math(function, args) => {
                let name = match function {
                    MathFn::Sqrt => "sqrt",
                    MathFn::Exp => "exp",
                    MathFn::Log => "log",
                    MathFn::Pow => "pow",
                    MathFn::Abs => "abs",
                    MathFn::Floor => "floor",
                    MathFn::Ceil => "ceil",
                    MathFn::Trunc => "trunc",
                    MathFn::Clz => "countLeadingZeros",
                };
                format!("{name}({})", self.args(args))
            }
            Expr::Call(name, args) => format!("{name}({})", self.args(args)),
            Expr::Construct(ty, args) => format!("{}({})", self.ty(*ty), self.args(args)),
            Expr::Opaque(side, inner) => format!(
                "bitcast<f32>(bitcast<u32>({}) ^ mn_z[{side}])",
                self.top(inner)
            ),
        }
    }

    fn args(&self, args: &[Expr]) -> String {
        let list: Vec<String> = args.iter().map(|arg| self.top(arg)).collect();
        list.join(", ")
    }

    /// The element of the column's array that holds the byte `extra`
    /// bytes into a field, and where in that word the byte is.
    fn locate(&self, cell: &Cell, extra: u32) -> (String, Shift) {
        let row = if cell.inner { INNER_ROW } else { ROW };
        let array = if cell.inner { "s" } else { "c" };
        let offset = cell.offset + extra;
        if cell.row_size.is_multiple_of(4) {
            let index = match (cell.row_size / 4, offset / 4) {
                (1, 0) => row.to_string(),
                (1, word) => format!("{row} + {word}u"),
                (words, 0) => format!("{row} * {words}u"),
                (words, word) => format!("{row} * {words}u + {word}u"),
            };
            return (
                format!("{array}{}[{index}]", cell.column),
                Shift::Fixed(offset % 4 * 8),
            );
        }
        let byte = match (cell.row_size, offset) {
            (1, 0) => row.to_string(),
            (size, 0) => format!("{row} * {size}u"),
            (size, offset) => format!("{row} * {size}u + {offset}u"),
        };
        (
            format!("{array}{}[({byte}) >> 2u]", cell.column),
            Shift::Computed(format!("(({byte}) & 3u) << 3u")),
        )
    }

    /// The value of a field, as the type its storage loads as.
    fn load(&self, cell: &Cell) -> String {
        let (word, shift) = self.locate(cell, 0);
        if cell.storage.bytes() >= 4 {
            assert!(
                matches!(shift, Shift::Fixed(0)),
                "a field of whole words starts at a word"
            );
        }
        // The field's bits at the bottom of a word, under whatever
        // follows it.
        let low = match &shift {
            Shift::Fixed(0) => word.clone(),
            Shift::Fixed(bits) => format!("({word} >> {bits}u)"),
            Shift::Computed(bits) => format!("({word} >> ({bits}))"),
        };
        match cell.storage {
            Storage::F32 => format!("bitcast<f32>({word})"),
            Storage::I32 | Storage::U32 => format!("bitcast<i32>({word})"),
            Storage::Enum(4) => word,
            Storage::U8 => format!("i32({low} & 0xffu)"),
            Storage::U16 => format!("i32({low} & 0xffffu)"),
            Storage::I8 => format!("(i32({low} << 24u) >> 24u)"),
            Storage::I16 => format!("(i32({low} << 16u) >> 16u)"),
            Storage::Bool => format!("(({low} & 0xffu) != 0u)"),
            Storage::Enum(1) => format!("({low} & 0xffu)"),
            Storage::Enum(_) => format!("({low} & 0xffffu)"),
            Storage::Entity => {
                let (second, _) = self.locate(cell, 4);
                format!("MnEntity({word}, {second})")
            }
            Storage::Image => {
                let (second, _) = self.locate(cell, 4);
                format!("MnImage({word}, {second})")
            }
        }
    }

    /// Writes a field. The column's rows are whole words.
    fn store(&mut self, cell: &Cell, value: &Expr) {
        let (word, shift) = self.locate(cell, 0);
        let Shift::Fixed(shift) = shift else {
            unreachable!("a column a block writes has rows of whole words");
        };
        let (mask, bits) = match cell.storage {
            Storage::F32 | Storage::I32 | Storage::U32 => {
                let value = self.top(value);
                self.line(&format!("{word} = bitcast<u32>({value});"));
                return;
            }
            Storage::Enum(4) => {
                let value = self.top(value);
                self.line(&format!("{word} = {value};"));
                return;
            }
            Storage::Entity => {
                let (second, _) = self.locate(cell, 4);
                let value = self.expr(value);
                self.line(&format!("{word} = {value}.index;"));
                self.line(&format!("{second} = {value}.generation;"));
                return;
            }
            Storage::Image => {
                let (second, _) = self.locate(cell, 4);
                let value = self.expr(value);
                self.line(&format!("{word} = {value}.head;"));
                self.line(&format!("{second} = {value}.frame;"));
                return;
            }
            Storage::I8 | Storage::U8 => (0xffu32, format!("bitcast<u32>({})", self.top(value))),
            Storage::I16 | Storage::U16 => {
                (0xffffu32, format!("bitcast<u32>({})", self.top(value)))
            }
            Storage::Bool => (0xff, format!("u32({})", self.top(value))),
            Storage::Enum(1) => (0xff, self.expr(value)),
            Storage::Enum(_) => (0xffff, self.expr(value)),
        };
        let keep = !(mask << shift);
        let placed = if shift == 0 {
            format!("({bits} & {mask:#x}u)")
        } else {
            format!("(({bits} & {mask:#x}u) << {shift}u)")
        };
        self.line(&format!("{word} = ({word} & {keep:#x}u) | {placed};"));
    }

    fn block(&mut self, stmts: &[Stmt]) {
        self.indent += 1;
        self.stmts(stmts);
        self.indent -= 1;
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { name, ty, init, .. } => {
                let ty = self.ty(*ty);
                match init {
                    Some(init) => {
                        let init = self.top(init);
                        self.line(&format!("var {name}: {ty} = {init};"));
                    }
                    None => self.line(&format!("var {name}: {ty};")),
                }
            }
            Stmt::Assign(target, value) => {
                let line = format!("{} = {};", self.top(target), self.top(value));
                self.line(&line);
            }
            Stmt::Store(cell, value) => self.store(cell, value),
            Stmt::If(..) => {
                let mut current = stmt;
                let mut keyword = "if";
                while let Stmt::If(cond, then, else_) = current {
                    let cond = self.top(cond);
                    self.line(&format!("{keyword} ({cond}) {{"));
                    self.block(then);
                    match else_.as_slice() {
                        [] => break,
                        [next @ Stmt::If(..)] => {
                            keyword = "} else if";
                            current = next;
                        }
                        _ => {
                            self.line("} else {");
                            self.block(else_);
                            break;
                        }
                    }
                }
                self.line("}");
            }
            Stmt::While(cond, body) => {
                let cond = self.top(cond);
                self.line(&format!("while ({cond}) {{"));
                self.block(body);
                self.line("}");
            }
            Stmt::Loop(body) => {
                self.line("loop {");
                self.block(body);
                self.line("}");
            }
            Stmt::Once(body) => {
                self.line("loop {");
                self.block(body);
                if !leaves(body) {
                    self.line("    break;");
                }
                self.line("}");
            }
            Stmt::For {
                var,
                ty,
                from,
                op,
                to,
                down,
                guard: Some(last),
                body,
            } => {
                let one = if *ty == Ty::U32 { "1u" } else { "1i" };
                let step = if *down { "-" } else { "+" };
                let to = self.expr(to);
                self.line("{");
                self.indent += 1;
                let line = format!("var {var}: {} = {};", self.ty(*ty), self.top(from));
                self.line(&line);
                self.line(&format!("var {last}: bool = {var} {} {to};", symbol(*op)));
                self.line("loop {");
                self.line(&format!("    if !{last} {{"));
                self.line("        break;");
                self.line("    }");
                // The step after the last round wraps; the counter is not
                // read after it.
                self.block(body);
                self.line("    continuing {");
                self.line(&format!("        {last} = {var} != {to};"));
                self.line(&format!("        {var} = {var} {step} {one};"));
                self.line("    }");
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            Stmt::For {
                var,
                ty,
                from,
                op,
                to,
                down,
                guard: None,
                body,
            } if var == INNER_ROW && unrollable(body) => {
                // The nested `each`: eight rows per round, then the rest
                // one at a time, in the same order.
                let to = self.expr(to);
                self.line("{");
                self.indent += 1;
                self.line(&format!(
                    "var {var}: {} = {};",
                    self.ty(*ty),
                    self.top(from)
                ));
                self.line(&format!("let {var}_whole = {to} & ~{}u;", UNROLL - 1));
                self.line(&format!("for (; {var} < {var}_whole; ) {{"));
                self.indent += 1;
                let copy = without_next(body);
                for _ in 0..UNROLL {
                    match &copy {
                        Some(copy) => self.stmt(&Stmt::Once(copy.clone())),
                        None => {
                            self.line("{");
                            self.block(body);
                            self.line("}");
                        }
                    }
                    self.line(&format!("{var} = {var} + 1u;"));
                }
                self.indent -= 1;
                self.line("}");
                self.line(&format!("for (; {var} < {to}; {var} = {var} + 1u) {{"));
                self.block(body);
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            Stmt::For {
                var,
                ty,
                from,
                op,
                to,
                down,
                guard: None,
                body,
            } => {
                let one = if *ty == Ty::U32 { "1u" } else { "1i" };
                let step = if *down { "-" } else { "+" };
                let line = format!(
                    "for (var {var}: {} = {}; {var} {} {}; {var} = {var} {step} {one}) {{",
                    self.ty(*ty),
                    self.top(from),
                    symbol(*op),
                    self.expr(to),
                );
                self.line(&line);
                self.block(body);
                self.line("}");
            }
            Stmt::Break => self.line("break;"),
            Stmt::Continue => self.line("continue;"),
            Stmt::Return(None) => self.line("return;"),
            Stmt::Return(Some(value)) => {
                let value = self.top(value);
                self.line(&format!("return {value};"));
            }
            Stmt::Call(call) => {
                let call = self.top(call);
                self.line(&format!("{call};"));
            }
            Stmt::Discard(value) => {
                let value = self.top(value);
                self.line(&format!("_ = {value};"));
            }
            Stmt::Fail(site) => {
                let site = self.top(site);
                self.line(&format!("atomicMin(&g_error, {site});"));
            }
            Stmt::Undraw(slot) => {
                let word = self.record_word(*slot, 0);
                self.line(&format!("{word} = 0u;"));
            }
            Stmt::Draw {
                slot,
                kind,
                words,
                color,
                paint,
            } => {
                let word = self.record_word(*slot, 0);
                match paint {
                    Some(paint) => {
                        let way = self.expr(&paint.way);
                        self.line(&format!("{word} = {kind}u | ((u32({way}) + 1u) << 8u);"));
                    }
                    None => self.line(&format!("{word} = {kind}u;")),
                }
                let stop = paint
                    .as_ref()
                    .map(|paint| (self.expr(&paint.stop), paint.more));
                for index in 0..6 {
                    let word = self.record_word(*slot, 1 + index as u32);
                    let value = match (index, &stop, words.get(index)) {
                        (5, Some((stop, false)), _) => color_word(stop),
                        (_, _, Some(DrawWord::F32(num))) => {
                            format!("bitcast<u32>({})", self.top(num))
                        }
                        (_, _, Some(DrawWord::U32(num))) => self.top(num),
                        (_, _, None) => "0u".to_string(),
                    };
                    self.line(&format!("{word} = {value};"));
                }
                let word = self.record_word(*slot, 7);
                let color = self.expr(color);
                self.line(&format!("{word} = {};", color_word(&color)));
                if let Some((stop, true)) = &stop {
                    let word = self.record_word(slot + 1, 0);
                    self.line(&format!("{word} = 13u;"));
                    for index in 1..7 {
                        let word = self.record_word(slot + 1, index);
                        self.line(&format!("{word} = 0u;"));
                    }
                    let word = self.record_word(slot + 1, 7);
                    self.line(&format!("{word} = {};", color_word(stop)));
                }
            }
        }
    }

    /// Word `word` of the run's record for draw statement `slot`: a
    /// record is eight words.
    fn record_word(&self, slot: u32, word: u32) -> String {
        format!(
            "records[({ROW} * {}u + {slot}u) * 8u + {word}u]",
            self.draws
        )
    }

    fn function(&mut self, func: &Func) {
        let params: Vec<String> = func
            .params
            .iter()
            .map(|param| format!("{}: {}", param.name, self.ty(param.ty)))
            .collect();
        let ret = match func.ret {
            Ty::Void => String::new(),
            ty => format!(" -> {}", self.ty(ty)),
        };
        self.line(&format!("fn {}({}){ret} {{", func.name, params.join(", ")));
        self.block(&func.body);
        self.line("}");
    }
}
