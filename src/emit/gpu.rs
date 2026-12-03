//! GPU systems. Each `each` of a `gpu system` is a GPU block, which
//! becomes a C function, a WGSL compute shader with the same meaning, and
//! the `MnGpuBlock` that describes both to the runtime.
//!
//! [`lower`] walks the typed tree once and produces the intermediate form
//! in [`ir`]; [`c`] and [`wgsl`] print it. Code in a GPU block, and in a
//! function while it is called from one, computes at 32 bits, so the
//! functions a block reaches are lowered again, apart from their ordinary
//! 64-bit form.
//!
//! | Thing                              | Name                          |
//! | ---------------------------------- | ----------------------------- |
//! | 32-bit form of record `Vec2`       | `G_Vec2`                      |
//! | its field `x`                      | `f_x`                         |
//! | 32-bit form of function `F_clamp`  | `GF_clamp`                    |
//! | equality of two `G_Vec2`           | `Geq_Vec2`                    |
//! | helpers                            | `g32_div`, `g32_rand`, …      |
//! | block 0 and what belongs to it     | `Gb0`, `Gb0_cpu`, `Gb0_fill`, `Gb0_wgsl`, `Gb0_outer`, `Gb0_inner` |
//! | outer and inner columns            | `c0`, `c1`, … and `s0`, `s1`, … |
//! | the run's row, the snapshot's row  | `row`, `j`                    |
//! | uniform word 5                     | `u.w5` in a shader; in C `u5` in a block and `g->u[5]` in a function |
//! | the state of `rand`, the error word | `g_key`, `g_draws`, `g_error` in a shader; `g->key`, `g->draws`, `g->error` in C |
//! | temporaries                        | `t0`, `k1`, …                 |
//!
//! Locals keep the names they have in ordinary code (`pos_3`); the id at
//! the end keeps them apart from the names made up here and from the words
//! either target reserves. Every field has the prefix `f_` because WGSL
//! reserves many plain words (`target`, `filter`, `mod`).

pub(super) mod c;
mod check;
mod helpers;
pub(super) mod ir;
pub(super) mod layout;
mod lower;
mod trig;
mod weight;
pub(super) mod wgsl;

use crate::tir::{
    Program, StmtKind, Term,
    visit::{self, Node},
};

pub(super) use lower::lower;

/// What the GPU systems of a program mean for the code of everything
/// else.
pub(super) struct Plan {
    /// By component: some GPU block has it as a query term, so its
    /// columns can have a GPU copy.
    pub named: Vec<bool>,
    /// By record: it is the record of a component some GPU block writes.
    /// Its alignment is raised to 4, which makes every row whole words.
    pub wide: Vec<bool>,
}

impl Plan {
    pub fn new(prog: &Program) -> Plan {
        let mut plan = Plan {
            named: vec![false; prog.components.len()],
            wide: vec![false; prog.records.len()],
        };
        for system in prog.systems.iter().filter(|system| system.gpu) {
            visit::block(&system.body.block, &mut |node| {
                let Node::Stmt(stmt) = node else {
                    return;
                };
                let StmtKind::Every { query, .. } = &stmt.kind else {
                    return;
                };
                for term in &query.terms {
                    let Term::Component {
                        component, write, ..
                    } = term
                    else {
                        continue;
                    };
                    plan.named[component.0] = true;
                    if *write && let Some(record) = prog.components[component.0].record {
                        plan.wide[record.0] = true;
                    }
                }
            });
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;

    use crate::source::{FileId, SourceMap, Span};
    use crate::tir::{
        BinOp, Block, Body, Builtin, Capabilities, Compact, Component, ComponentId, Const, ConstId,
        Expr, ExprKind, Field, ImageDecl, ImageId, ImageKind, Local, LocalId, LocalKind, Place,
        PlaceKind, Program, Query, QueryId, Record, RecordId, RecordKind, Resource, ResourceField,
        ResourceId, Run, Shape, Stmt, StmtKind, System, Term, TimeField, Type,
    };

    use super::super::Cx;
    use super::{lower, wgsl};

    const RUNTIME_H: &str = include_str!("../../runtime/midnight_rt.h");

    fn span() -> Span {
        Span {
            file: FileId(0),
            start: 0,
            end: 1,
        }
    }

    fn test_sources() -> SourceMap {
        let mut sources = SourceMap::new();
        sources.add(
            "test.12am".to_string(),
            PathBuf::from("test.12am"),
            "first\nsecond\nthird\n".to_string(),
        );
        sources
    }

    fn check_c(name: &str, c: &str) {
        let Ok(cc) = std::env::var("MIDNIGHT_CC") else {
            return;
        };
        let dir =
            std::env::temp_dir().join(format!("midnight-gpu-image-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        std::fs::write(dir.join("midnight_rt.h"), RUNTIME_H).expect("write runtime header");
        std::fs::write(dir.join("program.c"), c).expect("write generated C");
        let output = Command::new(cc)
            .args(["-std=c11", "-fsyntax-only", "-Wall", "-Wextra", "-Werror"])
            .arg("-Wno-unused-command-line-argument")
            .arg(dir.join("program.c"))
            .output()
            .expect("run C compiler");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            output.status.success(),
            "{name}: C compiler rejected generated code\n{}\n{c}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn color_record() -> Record {
        Record {
            name: "Color".to_string(),
            kind: RecordKind::Struct,
            fields: ["r", "g", "b", "a"]
                .into_iter()
                .map(|name| Field {
                    name: name.to_string(),
                    ty: Type::Compact(Compact::UInt8),
                })
                .collect(),
        }
    }

    fn white_expr(color: RecordId) -> Expr {
        Expr {
            kind: ExprKind::Construct(
                [255, 255, 255, 255]
                    .into_iter()
                    .map(|v| Expr {
                        kind: ExprKind::Int(v),
                        ty: Type::Int,
                        span: span(),
                    })
                    .collect(),
            ),
            ty: Type::Record(color),
            span: span(),
        }
    }

    fn image_decl(name: &str, kind: ImageKind, frames: u32) -> ImageDecl {
        ImageDecl {
            name: name.to_string(),
            span: span(),
            kind,
            path: None,
            width: 16 * frames,
            height: 16,
            cell_width: 16,
            cell_height: 16,
            columns: frames,
            frames,
            offset: 0,
            rgba: Vec::new(),
        }
    }

    fn empty_program() -> Program {
        Program {
            records: Vec::new(),
            enums: Vec::new(),
            components: Vec::new(),
            resources: Vec::new(),
            events: Vec::new(),
            consts: Vec::new(),
            funcs: Vec::new(),
            summaries: Vec::new(),
            systems: Vec::new(),
            main: Body {
                locals: Vec::new(),
                block: Block {
                    stmts: Vec::new(),
                    value: None,
                },
            },
            window: None,
            camera2d: None,
            gradient: None,
            images: Vec::new(),
            capabilities: Capabilities::default(),
        }
    }

    fn finish_program(mut prog: Program) -> Program {
        prog.capabilities = Capabilities::of(&prog);
        prog
    }

    fn field_place(local: LocalId, rec: RecordId, field: usize, ty: Type) -> Place {
        Place {
            kind: PlaceKind::Field {
                base: Box::new(Place {
                    kind: PlaceKind::Local(local),
                    ty: Type::Record(rec),
                    span: span(),
                }),
                field,
            },
            ty,
            span: span(),
        }
    }

    #[test]
    fn image_component_and_draw_image_lower_to_wgsl_and_c() {
        let mut prog = empty_program();
        let color_id = RecordId(0);
        prog.records.push(color_record());
        let sprite_rec = RecordId(1);
        let sprite_comp = ComponentId(0);
        prog.records.push(Record {
            name: "Sprite".to_string(),
            kind: RecordKind::Component(sprite_comp),
            fields: vec![
                Field {
                    name: "x".to_string(),
                    ty: Type::Compact(Compact::Float32),
                },
                Field {
                    name: "y".to_string(),
                    ty: Type::Compact(Compact::Float32),
                },
                Field {
                    name: "pic".to_string(),
                    ty: Type::Image,
                },
                Field {
                    name: "scale".to_string(),
                    ty: Type::Compact(Compact::Float32),
                },
            ],
        });
        prog.components.push(Component {
            name: "Sprite".to_string(),
            record: Some(sprite_rec),
        });
        prog.images.push(image_decl("HERO", ImageKind::Image, 1));
        prog.images.push(image_decl("WALK", ImageKind::Sheet, 4));

        let s_local = LocalId(0);
        let body = Block {
            stmts: vec![
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(s_local, sprite_rec, 2, Type::Image),
                        value: Expr {
                            kind: ExprKind::SheetFrame {
                                image: ImageId(1),
                                frame: 2,
                            },
                            ty: Type::Image,
                            span: span(),
                        },
                    },
                    span: span(),
                },
                Stmt {
                    kind: StmtKind::Draw {
                        shape: Shape::Image,
                        args: vec![
                            Expr {
                                kind: ExprKind::Read(field_place(
                                    s_local,
                                    sprite_rec,
                                    0,
                                    Type::Compact(Compact::Float32),
                                )),
                                ty: Type::Float,
                                span: span(),
                            },
                            Expr {
                                kind: ExprKind::Read(field_place(
                                    s_local,
                                    sprite_rec,
                                    1,
                                    Type::Compact(Compact::Float32),
                                )),
                                ty: Type::Float,
                                span: span(),
                            },
                            Expr {
                                kind: ExprKind::Read(field_place(
                                    s_local,
                                    sprite_rec,
                                    2,
                                    Type::Image,
                                )),
                                ty: Type::Image,
                                span: span(),
                            },
                            Expr {
                                kind: ExprKind::Read(field_place(
                                    s_local,
                                    sprite_rec,
                                    3,
                                    Type::Compact(Compact::Float32),
                                )),
                                ty: Type::Float,
                                span: span(),
                            },
                            white_expr(color_id),
                        ],
                        angle: None,
                        z: None,
                        end_width: None,
                        z_first: false,
                        head: span(),
                    },
                    span: span(),
                },
                Stmt {
                    kind: StmtKind::Draw {
                        shape: Shape::Image,
                        args: vec![
                            Expr {
                                kind: ExprKind::Float(1.0),
                                ty: Type::Float,
                                span: span(),
                            },
                            Expr {
                                kind: ExprKind::Float(2.0),
                                ty: Type::Float,
                                span: span(),
                            },
                            Expr {
                                kind: ExprKind::ImageEmpty,
                                ty: Type::Image,
                                span: span(),
                            },
                            Expr {
                                kind: ExprKind::Float(1.0),
                                ty: Type::Float,
                                span: span(),
                            },
                            white_expr(color_id),
                        ],
                        angle: None,
                        z: None,
                        end_width: None,
                        z_first: false,
                        head: span(),
                    },
                    span: span(),
                },
            ],
            value: None,
        };
        prog.systems.push(System {
            name: "draw_sprites".to_string(),
            gpu: true,
            strict: false,
            render: false,
            guard: None,
            layer: None,
            camera: None,
            filter: None,
            blend: None,
            clause_order: Vec::new(),
            body: Body {
                locals: vec![Local {
                    name: "s".to_string(),
                    ty: Type::Record(sprite_rec),
                    kind: LocalKind::View,
                }],
                block: Block {
                    stmts: vec![Stmt {
                        kind: StmtKind::Every {
                            query: Query {
                                id: QueryId(0),
                                terms: vec![Term::Component {
                                    component: sprite_comp,
                                    write: true,
                                    touched: true,
                                    overwritten: false,
                                }],
                                with: Vec::new(),
                                without: Vec::new(),
                            },
                            params: vec![s_local],
                            body,
                            run: Run::Gpu,
                        },
                        span: span(),
                    }],
                    value: None,
                },
            },
            span: span(),
        });
        let prog = finish_program(prog);
        let sources = test_sources();
        let cx = Cx::new(&prog, &sources);
        let lowered = lower(&prog, &cx.folded, cx.gpu.wide.clone());
        assert_eq!(lowered.blocks.len(), 1);
        assert!(!lowered.blocks[0].uses.fails);
        assert_eq!(lowered.blocks[0].draws, 2);

        let shader = wgsl::module(&lowered, &lowered.blocks[0]);
        assert!(
            shader.contains("struct MnImage {\n    head: u32,\n    frame: u32,\n}"),
            "{shader}"
        );
        assert!(shader.contains("MnImage(2u, 2u)"), "{shader}");
        assert!(shader.contains("MnImage(0u, 0u)"), "{shader}");
        assert!(shader.contains("= 7u;"), "{shader}");
        assert!(shader.contains("s_0.f_pic.head;"), "{shader}");
        assert!(shader.contains("s_0.f_pic.frame;"), "{shader}");
        assert!(
            shader.contains("c0[row * 5u + 2u] = s_0.f_pic.head;"),
            "{shader}"
        );
        assert!(
            shader.contains("c0[row * 5u + 3u] = s_0.f_pic.frame;"),
            "{shader}"
        );

        let c_code = crate::emit::emit(&prog, &sources);
        assert!(
            c_code.contains("_Static_assert(sizeof(T_Sprite) == 20,"),
            "{c_code}"
        );
        assert!(
            c_code.contains("_Static_assert(offsetof(T_Sprite, pic) == 8,"),
            "{c_code}"
        );
        assert!(c_code.contains(".kind = 7;"), "{c_code}");
        assert!(
            c_code.contains("memcpy(&records[(size_t)row * 2u + 0u].n[3], &(uint32_t){s_0.f_pic.head}, sizeof(uint32_t));"),
            "{c_code}"
        );
        assert!(
            c_code.contains("memcpy(&records[(size_t)row * 2u + 0u].n[4], &(uint32_t){s_0.f_pic.frame}, sizeof(uint32_t));"),
            "{c_code}"
        );
        assert!(c_code.contains(".n[5] = 0.0f;"), "{c_code}");
        check_c("image_component_and_draw", &c_code);
    }

    #[test]
    fn bounded_sheet_index_is_not_fallible() {
        let mut prog = empty_program();
        let anim_rec = RecordId(0);
        let anim_comp = ComponentId(0);
        prog.records.push(Record {
            name: "Anim".to_string(),
            kind: RecordKind::Component(anim_comp),
            fields: vec![
                Field {
                    name: "i".to_string(),
                    ty: Type::Compact(Compact::Int32),
                },
                Field {
                    name: "a".to_string(),
                    ty: Type::Image,
                },
                Field {
                    name: "b".to_string(),
                    ty: Type::Image,
                },
                Field {
                    name: "c".to_string(),
                    ty: Type::Image,
                },
            ],
        });
        prog.components.push(Component {
            name: "Anim".to_string(),
            record: Some(anim_rec),
        });
        prog.images.push(image_decl("MOTH", ImageKind::Sheet, 4));
        prog.images.push(image_decl("WALK", ImageKind::Sheet, 6));

        let a_local = LocalId(0);
        let read_i = || Expr {
            kind: ExprKind::Read(field_place(
                a_local,
                anim_rec,
                0,
                Type::Compact(Compact::Int32),
            )),
            ty: Type::Int,
            span: span(),
        };
        let mod_4 = Expr {
            kind: ExprKind::Binary {
                op: BinOp::Mod,
                lhs: Box::new(read_i()),
                rhs: Box::new(Expr {
                    kind: ExprKind::Int(4),
                    ty: Type::Int,
                    span: span(),
                }),
            },
            ty: Type::Int,
            span: span(),
        };
        let mod_6 = Expr {
            kind: ExprKind::Binary {
                op: BinOp::Mod,
                lhs: Box::new(Expr {
                    kind: ExprKind::Read(Place {
                        kind: PlaceKind::Time(TimeField::Tick),
                        ty: Type::Int,
                        span: span(),
                    }),
                    ty: Type::Int,
                    span: span(),
                }),
                rhs: Box::new(Expr {
                    kind: ExprKind::Int(6),
                    ty: Type::Int,
                    span: span(),
                }),
            },
            ty: Type::Int,
            span: span(),
        };
        let clamped_neg = Expr {
            kind: ExprKind::Builtin {
                op: Builtin::IntClamp,
                args: vec![
                    read_i(),
                    Expr {
                        kind: ExprKind::Int(-4),
                        ty: Type::Int,
                        span: span(),
                    },
                    Expr {
                        kind: ExprKind::Int(3),
                        ty: Type::Int,
                        span: span(),
                    },
                ],
            },
            ty: Type::Int,
            span: span(),
        };
        let body = Block {
            stmts: vec![
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(a_local, anim_rec, 1, Type::Image),
                        value: Expr {
                            kind: ExprKind::SheetIndex {
                                image: ImageId(0),
                                index: Box::new(mod_4),
                            },
                            ty: Type::Image,
                            span: span(),
                        },
                    },
                    span: span(),
                },
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(a_local, anim_rec, 2, Type::Image),
                        value: Expr {
                            kind: ExprKind::SheetIndex {
                                image: ImageId(1),
                                index: Box::new(mod_6),
                            },
                            ty: Type::Image,
                            span: span(),
                        },
                    },
                    span: span(),
                },
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(a_local, anim_rec, 3, Type::Image),
                        value: Expr {
                            kind: ExprKind::SheetIndex {
                                image: ImageId(0),
                                index: Box::new(clamped_neg),
                            },
                            ty: Type::Image,
                            span: span(),
                        },
                    },
                    span: span(),
                },
            ],
            value: None,
        };
        prog.systems.push(System {
            name: "step".to_string(),
            gpu: true,
            strict: false,
            render: false,
            guard: None,
            layer: None,
            camera: None,
            filter: None,
            blend: None,
            clause_order: Vec::new(),
            body: Body {
                locals: vec![Local {
                    name: "a".to_string(),
                    ty: Type::Record(anim_rec),
                    kind: LocalKind::View,
                }],
                block: Block {
                    stmts: vec![Stmt {
                        kind: StmtKind::Every {
                            query: Query {
                                id: QueryId(0),
                                terms: vec![Term::Component {
                                    component: anim_comp,
                                    write: true,
                                    touched: true,
                                    overwritten: false,
                                }],
                                with: Vec::new(),
                                without: Vec::new(),
                            },
                            params: vec![a_local],
                            body,
                            run: Run::Gpu,
                        },
                        span: span(),
                    }],
                    value: None,
                },
            },
            span: span(),
        });
        let prog = finish_program(prog);
        let sources = test_sources();
        let cx = Cx::new(&prog, &sources);
        let lowered = lower(&prog, &cx.folded, cx.gpu.wide.clone());
        assert!(!lowered.blocks[0].uses.fails);
        assert!(lowered.sites.is_empty());

        let shader = wgsl::module(&lowered, &lowered.blocks[0]);
        assert!(!shader.contains("g_error"), "{shader}");
        assert!(!shader.contains("atomicMin"), "{shader}");
        assert!(
            shader.contains("MnImage(1u, u32(a_0.f_i & 3i))"),
            "{shader}"
        );
        assert!(
            shader.contains("MnImage(2u, u32(g32_mod(u.w4, 6i)))"),
            "{shader}"
        );
        assert!(shader.contains("+ 4i"), "{shader}");

        let c_code = crate::emit::emit(&prog, &sources);
        assert!(c_code.contains(".fallible = false,"), "{c_code}");
        assert!(c_code.contains(".sites = NULL,"), "{c_code}");
        check_c("bounded_sheet_index", &c_code);
    }

    #[test]
    fn unbounded_sheet_index_is_fallible_with_site_message() {
        let mut prog = empty_program();
        let anim_rec = RecordId(0);
        let anim_comp = ComponentId(0);
        prog.records.push(Record {
            name: "Anim".to_string(),
            kind: RecordKind::Component(anim_comp),
            fields: vec![
                Field {
                    name: "i".to_string(),
                    ty: Type::Compact(Compact::Int32),
                },
                Field {
                    name: "pic".to_string(),
                    ty: Type::Image,
                },
            ],
        });
        prog.components.push(Component {
            name: "Anim".to_string(),
            record: Some(anim_rec),
        });
        prog.images.push(image_decl("WALK", ImageKind::Sheet, 24));

        let a_local = LocalId(0);
        let body = Block {
            stmts: vec![Stmt {
                kind: StmtKind::Assign {
                    place: field_place(a_local, anim_rec, 1, Type::Image),
                    value: Expr {
                        kind: ExprKind::SheetIndex {
                            image: ImageId(0),
                            index: Box::new(Expr {
                                kind: ExprKind::Read(field_place(
                                    a_local,
                                    anim_rec,
                                    0,
                                    Type::Compact(Compact::Int32),
                                )),
                                ty: Type::Int,
                                span: span(),
                            }),
                        },
                        ty: Type::Image,
                        span: span(),
                    },
                },
                span: span(),
            }],
            value: None,
        };
        prog.systems.push(System {
            name: "step".to_string(),
            gpu: true,
            strict: false,
            render: false,
            guard: None,
            layer: None,
            camera: None,
            filter: None,
            blend: None,
            clause_order: Vec::new(),
            body: Body {
                locals: vec![Local {
                    name: "a".to_string(),
                    ty: Type::Record(anim_rec),
                    kind: LocalKind::View,
                }],
                block: Block {
                    stmts: vec![Stmt {
                        kind: StmtKind::Every {
                            query: Query {
                                id: QueryId(0),
                                terms: vec![Term::Component {
                                    component: anim_comp,
                                    write: true,
                                    touched: true,
                                    overwritten: false,
                                }],
                                with: Vec::new(),
                                without: Vec::new(),
                            },
                            params: vec![a_local],
                            body,
                            run: Run::Gpu,
                        },
                        span: span(),
                    }],
                    value: None,
                },
            },
            span: span(),
        });
        let prog = finish_program(prog);
        let sources = test_sources();
        let cx = Cx::new(&prog, &sources);
        let lowered = lower(&prog, &cx.folded, cx.gpu.wide.clone());
        assert!(lowered.blocks[0].uses.fails);
        assert_eq!(lowered.sites.len(), 1);
        assert_eq!(lowered.sites[0].message, "index out of range for WALK");

        let shader = wgsl::module(&lowered, &lowered.blocks[0]);
        assert!(shader.contains("g_error: atomic<u32>;"), "{shader}");
        assert!(shader.contains("atomicMin(&g_error, 0u);"), "{shader}");
        assert!(shader.contains("(-24i)"), "{shader}");
        assert!(shader.contains("24i"), "{shader}");
        assert!(
            shader.contains("select(a_0.f_i, a_0.f_i + 24i, a_0.f_i < 0i)"),
            "{shader}"
        );

        let c_code = crate::emit::emit(&prog, &sources);
        assert!(c_code.contains(".fallible = true,"), "{c_code}");
        assert!(
            c_code.contains("\"index out of range for WALK\""),
            "{c_code}"
        );
        assert!(c_code.contains("g32_fail(g, 0u);"), "{c_code}");
        check_c("unbounded_sheet_index", &c_code);
    }

    #[test]
    fn image_flip_eq_ne_if_and_uniforms_lower_cleanly() {
        let mut prog = empty_program();
        let sprite_rec = RecordId(0);
        let sprite_comp = ComponentId(0);
        prog.records.push(Record {
            name: "Sprite".to_string(),
            kind: RecordKind::Component(sprite_comp),
            fields: vec![
                Field {
                    name: "pic".to_string(),
                    ty: Type::Image,
                },
                Field {
                    name: "same".to_string(),
                    ty: Type::Bool,
                },
                Field {
                    name: "diff".to_string(),
                    ty: Type::Bool,
                },
            ],
        });
        prog.components.push(Component {
            name: "Sprite".to_string(),
            record: Some(sprite_rec),
        });
        prog.images.push(image_decl("HERO", ImageKind::Image, 1));
        prog.consts.push(Const {
            name: "HERO".to_string(),
            ty: Type::Image,
            init: Expr {
                kind: ExprKind::ImageDecl(ImageId(0)),
                ty: Type::Image,
                span: span(),
            },
        });
        prog.resources.push(Resource {
            name: "Art".to_string(),
            fields: vec![ResourceField {
                name: "pic".to_string(),
                ty: Type::Image,
                init: Expr {
                    kind: ExprKind::ImageEmpty,
                    ty: Type::Image,
                    span: span(),
                },
            }],
        });

        let s_local = LocalId(0);
        let read_pic = || Expr {
            kind: ExprKind::Read(field_place(s_local, sprite_rec, 0, Type::Image)),
            ty: Type::Image,
            span: span(),
        };
        let flip_xy = Expr {
            kind: ExprKind::Builtin {
                op: Builtin::ImageFlipY,
                args: vec![Expr {
                    kind: ExprKind::Builtin {
                        op: Builtin::ImageFlipX,
                        args: vec![read_pic()],
                    },
                    ty: Type::Image,
                    span: span(),
                }],
            },
            ty: Type::Image,
            span: span(),
        };
        let const_hero = Expr {
            kind: ExprKind::Read(Place {
                kind: PlaceKind::Const(ConstId(0)),
                ty: Type::Image,
                span: span(),
            }),
            ty: Type::Image,
            span: span(),
        };
        let res_pic = Expr {
            kind: ExprKind::Read(Place {
                kind: PlaceKind::ResourceField(ResourceId(0), 0),
                ty: Type::Image,
                span: span(),
            }),
            ty: Type::Image,
            span: span(),
        };
        let body = Block {
            stmts: vec![
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(s_local, sprite_rec, 0, Type::Image),
                        value: Expr {
                            kind: ExprKind::If {
                                cond: Box::new(Expr {
                                    kind: ExprKind::Read(field_place(
                                        s_local,
                                        sprite_rec,
                                        1,
                                        Type::Bool,
                                    )),
                                    ty: Type::Bool,
                                    span: span(),
                                }),
                                then: Block {
                                    stmts: Vec::new(),
                                    value: Some(Box::new(flip_xy)),
                                },
                                else_: Block {
                                    stmts: Vec::new(),
                                    value: Some(Box::new(res_pic)),
                                },
                            },
                            ty: Type::Image,
                            span: span(),
                        },
                    },
                    span: span(),
                },
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(s_local, sprite_rec, 1, Type::Bool),
                        value: Expr {
                            kind: ExprKind::Binary {
                                op: BinOp::Eq,
                                lhs: Box::new(read_pic()),
                                rhs: Box::new(const_hero.clone()),
                            },
                            ty: Type::Bool,
                            span: span(),
                        },
                    },
                    span: span(),
                },
                Stmt {
                    kind: StmtKind::Assign {
                        place: field_place(s_local, sprite_rec, 2, Type::Bool),
                        value: Expr {
                            kind: ExprKind::Binary {
                                op: BinOp::Ne,
                                lhs: Box::new(read_pic()),
                                rhs: Box::new(const_hero),
                            },
                            ty: Type::Bool,
                            span: span(),
                        },
                    },
                    span: span(),
                },
            ],
            value: None,
        };
        prog.systems.push(System {
            name: "flip_and_cmp".to_string(),
            gpu: true,
            strict: false,
            render: false,
            guard: None,
            layer: None,
            camera: None,
            filter: None,
            blend: None,
            clause_order: Vec::new(),
            body: Body {
                locals: vec![Local {
                    name: "s".to_string(),
                    ty: Type::Record(sprite_rec),
                    kind: LocalKind::View,
                }],
                block: Block {
                    stmts: vec![Stmt {
                        kind: StmtKind::Every {
                            query: Query {
                                id: QueryId(0),
                                terms: vec![Term::Component {
                                    component: sprite_comp,
                                    write: true,
                                    touched: true,
                                    overwritten: false,
                                }],
                                with: Vec::new(),
                                without: Vec::new(),
                            },
                            params: vec![s_local],
                            body,
                            run: Run::Gpu,
                        },
                        span: span(),
                    }],
                    value: None,
                },
            },
            span: span(),
        });
        let prog = finish_program(prog);
        let sources = test_sources();
        let cx = Cx::new(&prog, &sources);
        let lowered = lower(&prog, &cx.folded, cx.gpu.wide.clone());
        assert!(!lowered.blocks[0].uses.fails);

        let shader = wgsl::module(&lowered, &lowered.blocks[0]);
        assert!(shader.contains("struct MnImage {"), "{shader}");
        assert!(shader.contains("0x10000u"), "{shader}");
        assert!(shader.contains("0x20000u"), "{shader}");
        assert!(shader.contains("0xffffu"), "{shader}");
        assert!(
            shader.contains("fn g32_eq_image(a: MnImage, b: MnImage) -> bool"),
            "{shader}"
        );
        assert!(shader.contains("g32_eq_image("), "{shader}");
        assert!(shader.contains("!g32_eq_image("), "{shader}");
        assert!(shader.contains("MnImage(u.w8, u.w9)"), "{shader}");
        assert!(shader.contains("MnImage(1u, 0u)"), "{shader}");
        assert!(shader.contains("if (s_0.f_same) {"), "{shader}");

        // Validate GPU C section directly (ordinary const/resource init for
        // Image is handled outside src/emit/gpu).
        let mut cx = Cx::new(&prog, &sources);
        let gpu_c = super::c::section(&lowered, &mut cx);
        assert!(
            gpu_c.contains("static bool g32_eq_image(MnImage a, MnImage b)"),
            "{gpu_c}"
        );
        assert!(gpu_c.contains("R_Art.pic.head;"), "{gpu_c}");
        assert!(gpu_c.contains("R_Art.pic.frame;"), "{gpu_c}");
        assert!(gpu_c.contains("0x10000u"), "{gpu_c}");
        assert!(gpu_c.contains("0x20000u"), "{gpu_c}");
        let full_c = format!(
            "#include \"midnight_rt.h\"\n\
             static const char src0[] = \"test.12am\";\n\
             typedef struct T_Sprite {{ MnImage pic; bool same; bool diff; }} T_Sprite;\n\
             static struct {{ MnImage pic; }} R_Art;\n\
             static MnQuery q0;\n\
             {gpu_c}\n\
             int main(void) {{ mn_gpu_run(&Gb0); return 0; }}\n"
        );
        check_c("image_flip_eq_ne_if_and_uniforms", &full_c);
    }

    #[test]
    fn program_without_image_emits_no_image_struct_or_helper() {
        let mut prog = empty_program();
        let color_id = RecordId(0);
        prog.records.push(color_record());
        let pos_rec = RecordId(1);
        let pos_comp = ComponentId(0);
        prog.records.push(Record {
            name: "Pos".to_string(),
            kind: RecordKind::Component(pos_comp),
            fields: vec![
                Field {
                    name: "x".to_string(),
                    ty: Type::Compact(Compact::Float32),
                },
                Field {
                    name: "y".to_string(),
                    ty: Type::Compact(Compact::Float32),
                },
            ],
        });
        prog.components.push(Component {
            name: "Pos".to_string(),
            record: Some(pos_rec),
        });
        let p_local = LocalId(0);
        prog.systems.push(System {
            name: "draw_rects".to_string(),
            gpu: true,
            strict: false,
            render: false,
            guard: None,
            layer: None,
            camera: None,
            filter: None,
            blend: None,
            clause_order: Vec::new(),
            body: Body {
                locals: vec![Local {
                    name: "p".to_string(),
                    ty: Type::Record(pos_rec),
                    kind: LocalKind::View,
                }],
                block: Block {
                    stmts: vec![Stmt {
                        kind: StmtKind::Every {
                            query: Query {
                                id: QueryId(0),
                                terms: vec![Term::Component {
                                    component: pos_comp,
                                    write: false,
                                    touched: true,
                                    overwritten: false,
                                }],
                                with: Vec::new(),
                                without: Vec::new(),
                            },
                            params: vec![p_local],
                            body: Block {
                                stmts: vec![Stmt {
                                    kind: StmtKind::Draw {
                                        shape: Shape::Rect,
                                        args: vec![
                                            Expr {
                                                kind: ExprKind::Read(field_place(
                                                    p_local,
                                                    pos_rec,
                                                    0,
                                                    Type::Compact(Compact::Float32),
                                                )),
                                                ty: Type::Float,
                                                span: span(),
                                            },
                                            Expr {
                                                kind: ExprKind::Read(field_place(
                                                    p_local,
                                                    pos_rec,
                                                    1,
                                                    Type::Compact(Compact::Float32),
                                                )),
                                                ty: Type::Float,
                                                span: span(),
                                            },
                                            Expr {
                                                kind: ExprKind::Float(10.0),
                                                ty: Type::Float,
                                                span: span(),
                                            },
                                            Expr {
                                                kind: ExprKind::Float(10.0),
                                                ty: Type::Float,
                                                span: span(),
                                            },
                                            white_expr(color_id),
                                        ],
                                        angle: None,
                                        z: None,
                                        end_width: None,
                                        z_first: false,
                                        head: span(),
                                    },
                                    span: span(),
                                }],
                                value: None,
                            },
                            run: Run::Gpu,
                        },
                        span: span(),
                    }],
                    value: None,
                },
            },
            span: span(),
        });
        let prog = finish_program(prog);
        let sources = test_sources();
        let cx = Cx::new(&prog, &sources);
        let lowered = lower(&prog, &cx.folded, cx.gpu.wide.clone());
        let shader = wgsl::module(&lowered, &lowered.blocks[0]);
        assert!(!shader.contains("MnImage"), "{shader}");
        assert!(!shader.contains("GImage"), "{shader}");
        assert!(!shader.contains("g32_eq_image"), "{shader}");
        assert!(shader.contains("bitcast<u32>(p_0.f_x)"), "{shader}");

        let c_code = crate::emit::emit(&prog, &sources);
        assert!(!c_code.contains("g32_eq_image"), "{c_code}");
        assert!(!c_code.contains("memcpy(&records"), "{c_code}");
        assert!(c_code.contains(".n[0] = p_0.f_x;"), "{c_code}");
        check_c("no_image_gpu", &c_code);
    }
}
