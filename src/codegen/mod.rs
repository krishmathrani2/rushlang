pub mod bytecode;

use crate::parser::ast::{BinOp, UnOp};
use crate::typecheck::types::{weapon_info, Type};
use crate::typecheck::{TypedExpr, TypedProgram, TypedStmt};
use bytecode::Instr;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct FnMeta {
    pub entry: usize,
    pub params: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CompiledProgram {
    pub code: Vec<Instr>,
    pub functions: HashMap<String, FnMeta>,
}

struct Compiler {
    code: Vec<Instr>,
}

impl Compiler {
    fn compile_stmt(&mut self, stmt: &TypedStmt) {
        match stmt {
            TypedStmt::Let { name, expr, .. } => {
                self.compile_expr(expr);
                self.code.push(Instr::Store(name.clone()));
            }
            TypedStmt::FnDecl { .. } => {
                // Compiled separately into the trailing function region.
            }
            TypedStmt::If { cond, then_block, else_block, .. } => {
                self.compile_expr(cond);
                let jf = self.code.len();
                self.code.push(Instr::JumpIfFalse(usize::MAX));
                for s in then_block {
                    self.compile_stmt(s);
                }
                if let Some(eb) = else_block {
                    let jmp = self.code.len();
                    self.code.push(Instr::Jump(usize::MAX));
                    let else_start = self.code.len();
                    self.code[jf] = Instr::JumpIfFalse(else_start);
                    for s in eb {
                        self.compile_stmt(s);
                    }
                    let end = self.code.len();
                    self.code[jmp] = Instr::Jump(end);
                } else {
                    let end = self.code.len();
                    self.code[jf] = Instr::JumpIfFalse(end);
                }
            }
            TypedStmt::While { cond, body, .. } => {
                let loop_start = self.code.len();
                self.compile_expr(cond);
                let jf = self.code.len();
                self.code.push(Instr::JumpIfFalse(usize::MAX));
                for s in body {
                    self.compile_stmt(s);
                }
                self.code.push(Instr::Jump(loop_start));
                let end = self.code.len();
                self.code[jf] = Instr::JumpIfFalse(end);
            }
            TypedStmt::ExprStmt(e, _) => {
                self.compile_expr(e);
                if *e.ty() != Type::Void {
                    self.code.push(Instr::Pop);
                }
            }
            TypedStmt::Buy { weapon, .. } => {
                self.code.push(Instr::Buy(weapon.clone()));
            }
        }
    }

    fn compile_expr(&mut self, expr: &TypedExpr) {
        match expr {
            TypedExpr::Number(n, ty, _) => {
                let instr = match ty {
                    Type::Money => Instr::PushMoney(*n as i64),
                    Type::Percent => Instr::PushPercent(*n),
                    Type::Float => Instr::PushFloat(*n),
                    _ => Instr::PushInt(*n as i64),
                };
                self.code.push(instr);
            }
            TypedExpr::Str(s, _, _) => self.code.push(Instr::PushStr(s.clone())),
            TypedExpr::Bool(b, _, _) => self.code.push(Instr::PushBool(*b)),
            TypedExpr::Ident(name, ty, _) => {
                if *ty == Type::Weapon {
                    let cost = weapon_info(name).map(|(_, c)| c).unwrap_or(0);
                    self.code.push(Instr::PushMoney(cost));
                } else {
                    self.code.push(Instr::Load(name.clone()));
                }
            }
            TypedExpr::Unary(op, e, _, _) => {
                self.compile_expr(e);
                self.code.push(match op {
                    UnOp::Neg => Instr::Neg,
                    UnOp::Not => Instr::Not,
                });
            }
            TypedExpr::Binary(l, op, r, _, _) => {
                self.compile_expr(l);
                self.compile_expr(r);
                self.code.push(match op {
                    BinOp::Add => Instr::Add,
                    BinOp::Sub => Instr::Sub,
                    BinOp::Mul => Instr::Mul,
                    BinOp::Div => Instr::Div,
                    BinOp::Eq => Instr::Eq,
                    BinOp::NotEq => Instr::NotEq,
                    BinOp::Lt => Instr::Lt,
                    BinOp::Gt => Instr::Gt,
                    BinOp::LtEq => Instr::LtEq,
                    BinOp::GtEq => Instr::GtEq,
                });
            }
            TypedExpr::Call(name, args, _, _) => match name.as_str() {
                "buy_armor" => self.code.push(Instr::Buy("Armor".to_string())),
                "play_round" => self.code.push(Instr::SimulateRound),
                "print" => {
                    self.compile_expr(&args[0]);
                    self.code.push(Instr::Print);
                }
                _ => {
                    for a in args {
                        self.compile_expr(a);
                    }
                    self.code.push(Instr::Call(name.clone(), args.len()));
                }
            },
        }
    }
}

fn collect_fns(stmts: &[TypedStmt], out: &mut Vec<TypedStmt>) {
    for s in stmts {
        match s {
            TypedStmt::FnDecl { body, .. } => {
                out.push(s.clone());
                collect_fns(body, out);
            }
            TypedStmt::If { then_block, else_block, .. } => {
                collect_fns(then_block, out);
                if let Some(eb) = else_block {
                    collect_fns(eb, out);
                }
            }
            TypedStmt::While { body, .. } => collect_fns(body, out),
            _ => {}
        }
    }
}

pub fn compile(prog: &TypedProgram) -> CompiledProgram {
    let mut c = Compiler { code: Vec::new() };
    for s in prog {
        c.compile_stmt(s);
    }
    c.code.push(Instr::Halt);

    let mut functions = HashMap::new();
    let mut fns = Vec::new();
    collect_fns(prog, &mut fns);
    for f in &fns {
        if let TypedStmt::FnDecl { name, params, body, .. } = f {
            let entry = c.code.len();
            for s in body {
                c.compile_stmt(s);
            }
            c.code.push(Instr::Return);
            functions.insert(
                name.clone(),
                FnMeta { entry, params: params.iter().map(|(n, _)| n.clone()).collect() },
            );
        }
    }

    CompiledProgram { code: c.code, functions }
}
