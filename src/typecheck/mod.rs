pub mod flow;
pub mod types;

use crate::errors::{EcoError, EcoResult, Span};
use crate::parser::ast::{self as ast, BinOp, Expr, Stmt, UnOp};
use std::collections::HashMap;
use types::*;

// Every variant carries a Span for uniform source-location tracking, mirroring
// ast::Expr. Number's span is read directly (range-check error messages in
// check_expr); the rest are unread today but kept for the same reason, and to
// keep pattern-matching across TypedExpr variants uniform.
#[derive(Debug, Clone)]
pub enum TypedExpr {
    Number(f64, Type, Span),
    Str(String, Type, #[allow(dead_code)] Span),
    Bool(bool, Type, #[allow(dead_code)] Span),
    Ident(String, Type, #[allow(dead_code)] Span),
    Unary(UnOp, Box<TypedExpr>, Type, #[allow(dead_code)] Span),
    Binary(Box<TypedExpr>, BinOp, Box<TypedExpr>, Type, #[allow(dead_code)] Span),
    Call(String, Vec<TypedExpr>, Type, #[allow(dead_code)] Span),
}

impl TypedExpr {
    pub fn ty(&self) -> &Type {
        match self {
            TypedExpr::Number(_, t, _)
            | TypedExpr::Str(_, t, _)
            | TypedExpr::Bool(_, t, _)
            | TypedExpr::Ident(_, t, _)
            | TypedExpr::Unary(_, _, t, _)
            | TypedExpr::Binary(_, _, _, t, _)
            | TypedExpr::Call(_, _, t, _) => t,
        }
    }

}

// FnDecl/If/While carry a span for the same reason every other variant does
// (uniform source-location tracking for future diagnostics), but nothing
// reads it yet since today's error messages point at the failing sub-expr
// instead. Keep the field rather than dropping the invariant that every
// TypedStmt variant is locatable.
#[derive(Debug, Clone)]
pub enum TypedStmt {
    Let { name: String, ty: Type, expr: TypedExpr, #[allow(dead_code)] span: Span },
    FnDecl {
        name: String,
        params: Vec<(String, Type)>,
        ret: Type,
        body: Vec<TypedStmt>,
        #[allow(dead_code)]
        span: Span,
    },
    If {
        cond: TypedExpr,
        then_block: Vec<TypedStmt>,
        else_block: Option<Vec<TypedStmt>>,
        #[allow(dead_code)]
        span: Span,
    },
    While {
        cond: TypedExpr,
        body: Vec<TypedStmt>,
        #[allow(dead_code)]
        span: Span,
    },
    ExprStmt(TypedExpr, Span),
    Buy { weapon: String, cost: i64, span: Span },
}

pub type TypedProgram = Vec<TypedStmt>;

#[derive(Debug, Clone)]
pub struct FnSig {
    pub params: Vec<(String, Type)>,
    pub ret: Type,
}

/// A single lexical scope: variable types plus constant-propagated Money
/// values (used for the concrete, non-branching affordability checks).
#[derive(Debug, Clone, Default)]
pub struct Scope {
    pub vars: HashMap<String, Type>,
    pub known_money: HashMap<String, i64>,
}

/// Persists across REPL lines so the checker keeps seeing the live wallet.
#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    pub global: Scope,
    pub fns: HashMap<String, FnSig>,
}

impl SymbolTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Called by the REPL driver after a line executes, so the next line's
    /// static checks see the wallet's real current value.
    pub fn sync_known_money(&mut self, name: &str, value: i64) {
        self.global.known_money.insert(name.to_string(), value);
        self.global.vars.insert(name.to_string(), Type::Money);
    }
}

pub struct Checker<'a> {
    table: &'a mut SymbolTable,
    scopes: Vec<Scope>,
    pub warnings: Vec<String>,
    in_function: bool,
}

impl<'a> Checker<'a> {
    pub fn new(table: &'a mut SymbolTable) -> Self {
        Checker { table, scopes: Vec::new(), warnings: Vec::new(), in_function: false }
    }

    fn push_scope(&mut self) {
        self.scopes.push(Scope::default());
    }
    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare_var(&mut self, name: &str, ty: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.vars.insert(name.to_string(), ty);
        } else {
            self.table.global.vars.insert(name.to_string(), ty);
        }
    }

    fn set_known_money(&mut self, name: &str, value: Option<i64>) {
        if let Some(scope) = self.scopes.last_mut() {
            match value {
                Some(v) => scope.known_money.insert(name.to_string(), v),
                None => scope.known_money.remove(name),
            };
        } else {
            match value {
                Some(v) => self.table.global.known_money.insert(name.to_string(), v),
                None => self.table.global.known_money.remove(name),
            };
        }
    }

    fn lookup_var(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(t) = scope.vars.get(name) {
                return Some(t.clone());
            }
        }
        self.table.global.vars.get(name).cloned()
    }

    /// Find the nearest in-scope Money variable with a statically known
    /// concrete value. By convention there is one live wallet variable in
    /// scope at a time (named `money` in every example in SPEC.md).
    fn known_money_var(&self) -> Option<(String, i64)> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.known_money.get("money") {
                return Some(("money".to_string(), *v));
            }
        }
        if let Some(v) = self.table.global.known_money.get("money") {
            return Some(("money".to_string(), *v));
        }
        // Fall back to any single known Money variable if `money` isn't used.
        for scope in self.scopes.iter().rev() {
            if scope.known_money.len() == 1 {
                let (k, v) = scope.known_money.iter().next().unwrap();
                return Some((k.clone(), *v));
            }
        }
        None
    }

    pub fn check_program(&mut self, prog: &ast::Program) -> EcoResult<TypedProgram> {
        self.register_fn_sigs(prog)?;
        let mut out = Vec::new();
        for stmt in prog {
            out.push(self.check_stmt(stmt)?);
        }
        Ok(out)
    }

    fn register_fn_sigs(&mut self, prog: &ast::Program) -> EcoResult<()> {
        for stmt in prog {
            if let Stmt::FnDecl { name, params, ret, span, .. } = stmt {
                let sig = Self::build_fn_sig(params, ret, *span)?;
                self.table.fns.insert(name.clone(), sig);
            }
        }
        Ok(())
    }

    fn build_fn_sig(params: &[ast::Param], ret: &Option<ast::TypeAnn>, span: Span) -> EcoResult<FnSig> {
        let mut typed_params = Vec::new();
        for p in params {
            let t = Type::from_ann(&p.ty)
                .ok_or_else(|| EcoError::ty(format!("unknown type `{}` for parameter `{}`", p.ty, p.name), span))?;
            typed_params.push((p.name.clone(), t));
        }
        let ret_t = match ret {
            Some(t) => {
                Type::from_ann(t).ok_or_else(|| EcoError::ty(format!("unknown return type `{}`", t), span))?
            }
            None => Type::Void,
        };
        Ok(FnSig { params: typed_params, ret: ret_t })
    }

    fn check_block(&mut self, block: &[Stmt]) -> EcoResult<Vec<TypedStmt>> {
        self.push_scope();
        let mut out = Vec::new();
        for stmt in block {
            match self.check_stmt(stmt) {
                Ok(s) => out.push(s),
                Err(e) => {
                    self.pop_scope();
                    return Err(e);
                }
            }
        }
        self.pop_scope();
        Ok(out)
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> EcoResult<TypedStmt> {
        match stmt {
            Stmt::Let { name, ty, expr, span } => {
                let expected = ty.as_ref().and_then(Type::from_ann);
                if ty.is_some() && expected.is_none() {
                    return Err(EcoError::ty(
                        format!("unknown type `{}`", ty.as_ref().unwrap()),
                        *span,
                    ));
                }
                let texpr = self.check_expr(expr, expected.as_ref())?;
                let final_ty = match &expected {
                    Some(t) => {
                        if t != texpr.ty() {
                            return Err(EcoError::ty(
                                format!("cannot assign {} to `{}: {}`", texpr.ty(), name, t),
                                *span,
                            ));
                        }
                        t.clone()
                    }
                    None => texpr.ty().clone(),
                };
                self.declare_var(name, final_ty.clone());
                if final_ty == Type::Money {
                    let known = const_eval(&texpr);
                    self.set_known_money(name, known.map(|v| v.round() as i64));
                } else {
                    self.set_known_money(name, None);
                }
                Ok(TypedStmt::Let { name: name.clone(), ty: final_ty, expr: texpr, span: *span })
            }
            Stmt::FnDecl { name, params, ret, body, span } => {
                let sig = match self.table.fns.get(name).cloned() {
                    Some(s) => s,
                    None => {
                        let s = Self::build_fn_sig(params, ret, *span)?;
                        self.table.fns.insert(name.clone(), s.clone());
                        s
                    }
                };
                self.push_scope();
                let was_in_fn = self.in_function;
                self.in_function = true;
                for (pname, pty) in &sig.params {
                    self.scopes.last_mut().unwrap().vars.insert(pname.clone(), pty.clone());
                }
                let mut typed_body = Vec::new();
                for s in body {
                    match self.check_stmt(s) {
                        Ok(t) => typed_body.push(t),
                        Err(e) => {
                            self.in_function = was_in_fn;
                            self.pop_scope();
                            return Err(e);
                        }
                    }
                }
                self.in_function = was_in_fn;
                self.pop_scope();
                let _ = params;
                let _ = ret;
                Ok(TypedStmt::FnDecl {
                    name: name.clone(),
                    params: sig.params.clone(),
                    ret: sig.ret.clone(),
                    body: typed_body,
                    span: *span,
                })
            }
            Stmt::If { cond, then_block, else_block, span } => {
                let tcond = self.check_expr(cond, Some(&Type::Bool))?;
                if *tcond.ty() != Type::Bool {
                    return Err(EcoError::ty(
                        format!("if condition must be Bool, found {}", tcond.ty()),
                        cond.span(),
                    ));
                }
                let tthen = self.check_block(then_block)?;
                let telse = match else_block {
                    Some(b) => Some(self.check_block(b)?),
                    None => None,
                };
                Ok(TypedStmt::If { cond: tcond, then_block: tthen, else_block: telse, span: *span })
            }
            Stmt::While { cond, body, span } => {
                let tcond = self.check_expr(cond, Some(&Type::Bool))?;
                if *tcond.ty() != Type::Bool {
                    return Err(EcoError::ty(
                        format!("while condition must be Bool, found {}", tcond.ty()),
                        cond.span(),
                    ));
                }
                let tbody = self.check_block(body)?;
                Ok(TypedStmt::While { cond: tcond, body: tbody, span: *span })
            }
            Stmt::ExprStmt(e, span) => {
                let te = self.check_expr(e, None)?;
                Ok(TypedStmt::ExprStmt(te, *span))
            }
            Stmt::Buy { weapon, span } => {
                let (class, cost) = weapon_info(weapon)
                    .ok_or_else(|| EcoError::ty(format!("unknown weapon `{}`", weapon), *span))?;
                if !self.in_function {
                    if let Some((mvar, known)) = self.known_money_var() {
                        if known < cost {
                            return Err(EcoError::ty(
                                format!("cannot afford {} (${}) with ${}", weapon, cost, known),
                                *span,
                            ));
                        }
                        if class == WeaponClass::Rifle && known < RIFLE_WARN_THRESHOLD {
                            self.warnings.push(format!(
                                "warning: buying {} with only ${} on hand ({}) — bad economy, but legal",
                                weapon, known, span
                            ));
                        }
                        // Deplete the tracked balance so a later buy() in the
                        // same block is checked against what's left.
                        self.set_known_money(&mvar, Some(known - cost));
                    } else {
                        return Err(EcoError::ty(
                            "buy() requires a Money balance in scope (expected a variable named `money`)",
                            *span,
                        ));
                    }
                }
                // Inside a function body, affordability is deferred to the
                // flow-sensitive pass (section 5), which reasons per-branch.
                Ok(TypedStmt::Buy { weapon: weapon.clone(), cost, span: *span })
            }
        }
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Type>) -> EcoResult<TypedExpr> {
        match expr {
            Expr::Number(n, span) => {
                let ty = match expected {
                    Some(Type::Money) => {
                        check_money_range(*n, *span)?;
                        Type::Money
                    }
                    Some(Type::Percent) => {
                        check_percent_range(*n, *span)?;
                        Type::Percent
                    }
                    Some(Type::Float) => Type::Float,
                    _ => Type::Int,
                };
                Ok(TypedExpr::Number(*n, ty, *span))
            }
            Expr::Str(s, span) => Ok(TypedExpr::Str(s.clone(), Type::String, *span)),
            Expr::Bool(b, span) => Ok(TypedExpr::Bool(*b, Type::Bool, *span)),
            Expr::Ident(name, span) => {
                if let Some(ty) = self.lookup_var(name) {
                    Ok(TypedExpr::Ident(name.clone(), ty, *span))
                } else if weapon_info(name).is_some() {
                    Ok(TypedExpr::Ident(name.clone(), Type::Weapon, *span))
                } else {
                    Err(EcoError::ty(format!("unknown identifier `{}`", name), *span))
                }
            }
            Expr::Unary(op, e, span) => {
                let te = self.check_expr(e, None)?;
                let ty = match (op, te.ty()) {
                    (UnOp::Neg, Type::Money | Type::Int | Type::Percent | Type::Float) => te.ty().clone(),
                    (UnOp::Not, Type::Bool) => Type::Bool,
                    (op, t) => {
                        return Err(EcoError::ty(
                            format!("cannot apply unary `{}` to {}", if *op == UnOp::Neg { "-" } else { "!" }, t),
                            *span,
                        ));
                    }
                };
                Ok(TypedExpr::Unary(*op, Box::new(te), ty, *span))
            }
            Expr::Binary(l, op, r, span) => {
                let mut tl = self.check_expr(l, None)?;
                let mut tr = self.check_expr(r, None)?;
                if binop_result(tl.ty(), *op, tr.ty()).is_none() {
                    // Rust-style literal coercion: a bare Int literal takes on
                    // the unit type of the other operand (`money - 100`).
                    if let TypedExpr::Number(n, Type::Int, nspan) = &tl {
                        if matches!(tr.ty(), Type::Money | Type::Percent | Type::Float) {
                            tl = retype_literal(*n, tr.ty(), *nspan)?;
                        }
                    } else if let TypedExpr::Number(n, Type::Int, nspan) = &tr {
                        if matches!(tl.ty(), Type::Money | Type::Percent | Type::Float) {
                            tr = retype_literal(*n, tl.ty(), *nspan)?;
                        }
                    }
                }
                let result = binop_result(tl.ty(), *op, tr.ty()).ok_or_else(|| {
                    EcoError::ty(format!("no rule for {} {} {}", tl.ty(), op, tr.ty()), *span)
                })?;
                if *op == BinOp::Sub && *tl.ty() == Type::Money && *tr.ty() == Type::Money {
                    if let (Some(a), Some(b)) = (const_eval(&tl), const_eval(&tr)) {
                        if a - b < 0.0 {
                            return Err(EcoError::ty(
                                format!("Money subtraction would go negative ({} - {} < 0)", a, b),
                                *span,
                            ));
                        }
                    }
                }
                Ok(TypedExpr::Binary(Box::new(tl), *op, Box::new(tr), result, *span))
            }
            Expr::Call(name, args, span) => self.check_call(name, args, *span),
        }
    }

    fn check_call(&mut self, name: &str, args: &[Expr], span: Span) -> EcoResult<TypedExpr> {
        match name {
            "buy_armor" => {
                if !args.is_empty() {
                    return Err(EcoError::ty("buy_armor() takes no arguments", span));
                }
                if !self.in_function {
                    if let Some((mvar, known)) = self.known_money_var() {
                        if known < ARMOR_KEVLAR_COST {
                            return Err(EcoError::ty(
                                format!("cannot afford armor (${}) with ${}", ARMOR_KEVLAR_COST, known),
                                span,
                            ));
                        }
                        self.set_known_money(&mvar, Some(known - ARMOR_KEVLAR_COST));
                    } else {
                        return Err(EcoError::ty(
                            "buy_armor() requires a Money balance in scope (expected a variable named `money`)",
                            span,
                        ));
                    }
                }
                Ok(TypedExpr::Call(name.to_string(), Vec::new(), Type::Void, span))
            }
            "play_round" => {
                if !args.is_empty() {
                    return Err(EcoError::ty("play_round() takes no arguments", span));
                }
                Ok(TypedExpr::Call(name.to_string(), Vec::new(), Type::Bool, span))
            }
            "loss_bonus" => {
                if args.len() != 1 {
                    return Err(EcoError::ty("loss_bonus(n) takes exactly one argument", span));
                }
                let targ = self.check_expr(&args[0], Some(&Type::Int))?;
                if *targ.ty() != Type::Int {
                    return Err(EcoError::ty(
                        format!("loss_bonus(n) expects Int, found {}", targ.ty()),
                        span,
                    ));
                }
                Ok(TypedExpr::Call(name.to_string(), vec![targ], Type::Money, span))
            }
            "print" => {
                if args.len() != 1 {
                    return Err(EcoError::ty("print(x) takes exactly one argument", span));
                }
                let targ = self.check_expr(&args[0], None)?;
                Ok(TypedExpr::Call(name.to_string(), vec![targ], Type::Void, span))
            }
            _ => {
                let sig = self
                    .table
                    .fns
                    .get(name)
                    .cloned()
                    .ok_or_else(|| EcoError::ty(format!("unknown function `{}`", name), span))?;
                if args.len() != sig.params.len() {
                    return Err(EcoError::ty(
                        format!(
                            "{}() expects {} argument(s), found {}",
                            name,
                            sig.params.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                let mut targs = Vec::new();
                for (arg, (pname, pty)) in args.iter().zip(sig.params.iter()) {
                    let ta = self.check_expr(arg, Some(pty))?;
                    if ta.ty() != pty {
                        return Err(EcoError::ty(
                            format!(
                                "argument `{}` to {}() expects {}, found {}",
                                pname,
                                name,
                                pty,
                                ta.ty()
                            ),
                            arg.span(),
                        ));
                    }
                    targs.push(ta);
                }
                // The grammar has no `return` statement, so a user function
                // never actually produces a value at runtime — its `-> Type`
                // is documentary only. Typing the call as Void here (rather
                // than `sig.ret`) keeps codegen's stack bookkeeping honest:
                // Instr::Return never pushes anything, so nothing here may
                // claim a stack slot that Instr::Pop would try to discard.
                Ok(TypedExpr::Call(name.to_string(), targs, Type::Void, span))
            }
        }
    }
}

fn retype_literal(n: f64, target: &Type, span: Span) -> EcoResult<TypedExpr> {
    match target {
        Type::Money => {
            check_money_range(n, span)?;
            Ok(TypedExpr::Number(n, Type::Money, span))
        }
        Type::Percent => {
            check_percent_range(n, span)?;
            Ok(TypedExpr::Number(n, Type::Percent, span))
        }
        Type::Float => Ok(TypedExpr::Number(n, Type::Float, span)),
        _ => Ok(TypedExpr::Number(n, Type::Int, span)),
    }
}

fn check_money_range(n: f64, span: Span) -> EcoResult<()> {
    if n < MONEY_MIN as f64 || n > MONEY_MAX as f64 {
        return Err(EcoError::ty(
            format!("Money literal {} out of range {}-{}", n, MONEY_MIN, MONEY_MAX),
            span,
        ));
    }
    Ok(())
}

fn check_percent_range(n: f64, span: Span) -> EcoResult<()> {
    if !(0.0..=1.0).contains(&n) {
        return Err(EcoError::ty(format!("Percent literal {} out of range 0.0-1.0", n), span));
    }
    Ok(())
}

/// Constant-folds a TypedExpr to a concrete number when every leaf is a
/// literal (used for the Money-range / non-negative-subtraction checks and
/// for propagating a `let`'s known value into the symbol table).
pub fn const_eval(expr: &TypedExpr) -> Option<f64> {
    match expr {
        TypedExpr::Number(n, _, _) => Some(*n),
        TypedExpr::Unary(UnOp::Neg, e, _, _) => const_eval(e).map(|v| -v),
        TypedExpr::Binary(l, op, r, _, _) => {
            let a = const_eval(l)?;
            let b = const_eval(r)?;
            match op {
                BinOp::Add => Some(a + b),
                BinOp::Sub => Some(a - b),
                BinOp::Mul => Some(a * b),
                BinOp::Div if b != 0.0 => Some(a / b),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Entry point used by the CLI / REPL. Returns the typed AST plus any
/// non-fatal warnings (e.g. "bad buy" rifle warnings).
pub fn check(prog: &ast::Program, table: &mut SymbolTable) -> EcoResult<(TypedProgram, Vec<String>)> {
    let mut checker = Checker::new(table);
    let typed = checker.check_program(prog)?;
    let mut warnings = checker.warnings;
    let flow_warnings = flow::analyze(&typed)?;
    warnings.extend(flow_warnings);
    Ok((typed, warnings))
}
