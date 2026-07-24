//! Flow-sensitive static analysis (SPEC.md section 5).
//!
//! Walks each function's body tracking a simple per-branch interval for
//! every in-scope `Money` variable, and rejects any `buy()` whose weapon
//! cost isn't guaranteed covered by the *lowest* value the balance could
//! hold on that branch. Not a full SMT solver — just interval arithmetic
//! seeded from `if` comparisons against literals, which is enough to prove
//! (or refute) the `buy_round` example in the spec.

use super::types::{weapon_info, WeaponClass, RIFLE_WARN_THRESHOLD};
use super::{const_eval, TypedExpr, TypedProgram, TypedStmt};
use crate::errors::{EcoError, EcoResult, Span};
use crate::parser::ast::BinOp;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy)]
struct Interval {
    lo: f64,
    hi: f64,
}

impl Interval {
    fn top() -> Self {
        Interval { lo: super::types::MONEY_MIN as f64, hi: super::types::MONEY_MAX as f64 }
    }
    fn exact(v: f64) -> Self {
        Interval { lo: v, hi: v }
    }
    fn union(self, o: Self) -> Self {
        Interval { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }
    fn with_gt(self, v: f64) -> Self {
        Interval { lo: self.lo.max(v + 1.0), hi: self.hi }
    }
    fn with_ge(self, v: f64) -> Self {
        Interval { lo: self.lo.max(v), hi: self.hi }
    }
    fn with_lt(self, v: f64) -> Self {
        Interval { lo: self.lo, hi: self.hi.min(v - 1.0) }
    }
    fn with_le(self, v: f64) -> Self {
        Interval { lo: self.lo, hi: self.hi.min(v) }
    }
}

#[derive(Clone, Copy)]
enum Cmp {
    Lt,
    Gt,
    Le,
    Ge,
}

fn negate(c: Cmp) -> Cmp {
    match c {
        Cmp::Gt => Cmp::Le,
        Cmp::Ge => Cmp::Lt,
        Cmp::Lt => Cmp::Ge,
        Cmp::Le => Cmp::Gt,
    }
}

type Env = HashMap<String, Interval>;
type Constraint = Option<(String, Cmp, f64)>;

fn constraint_from_cond(cond: &TypedExpr) -> (Constraint, Constraint) {
    if let TypedExpr::Binary(l, op, r, _, _) = cond {
        let (ident, cmp, num, flipped) = match (&**l, &**r) {
            (TypedExpr::Ident(name, _, _), TypedExpr::Number(n, _, _)) => (name.clone(), *op, *n, false),
            (TypedExpr::Number(n, _, _), TypedExpr::Ident(name, _, _)) => (name.clone(), *op, *n, true),
            _ => return (None, None),
        };
        let c = match (cmp, flipped) {
            (BinOp::Gt, false) | (BinOp::Lt, true) => Cmp::Gt,
            (BinOp::Lt, false) | (BinOp::Gt, true) => Cmp::Lt,
            (BinOp::GtEq, false) | (BinOp::LtEq, true) => Cmp::Ge,
            (BinOp::LtEq, false) | (BinOp::GtEq, true) => Cmp::Le,
            _ => return (None, None),
        };
        (Some((ident.clone(), c, num)), Some((ident, negate(c), num)))
    } else {
        (None, None)
    }
}

fn apply_constraint(env: &mut Env, c: &Constraint) {
    if let Some((name, cmp, num)) = c {
        let iv = env.entry(name.clone()).or_insert_with(Interval::top);
        *iv = match cmp {
            Cmp::Gt => iv.with_gt(*num),
            Cmp::Ge => iv.with_ge(*num),
            Cmp::Lt => iv.with_lt(*num),
            Cmp::Le => iv.with_le(*num),
        };
    }
}

fn find_money<'a>(env: &'a Env) -> Option<(&'a str, Interval)> {
    if let Some(v) = env.get("money") {
        return Some(("money", *v));
    }
    if env.len() == 1 {
        let (k, v) = env.iter().next().unwrap();
        return Some((k.as_str(), *v));
    }
    None
}

fn check_afford(
    env: &mut Env,
    weapon: &str,
    cost: i64,
    span: Span,
    warnings: &mut Vec<String>,
    is_armor: bool,
) -> EcoResult<()> {
    let (mvar, interval) = find_money(env).ok_or_else(|| {
        EcoError::flow("buy requires a Money balance in scope (expected a variable named `money`)", span)
    })?;
    let mvar = mvar.to_string();
    if interval.lo < cost as f64 {
        let desc = if interval.lo == interval.hi {
            format!("${}", interval.lo as i64)
        } else {
            format!("as low as ${}", interval.lo as i64)
        };
        return Err(EcoError::flow(
            format!("cannot prove {} (${}) is affordable on this branch — `{}` may be {}", weapon, cost, mvar, desc),
            span,
        ));
    }
    if !is_armor {
        if let Some((class, _)) = weapon_info(weapon) {
            if class == WeaponClass::Rifle && interval.lo < RIFLE_WARN_THRESHOLD as f64 {
                warnings.push(format!(
                    "warning: buying {} may be a bad buy on this branch (`{}` could be as low as ${}) ({})",
                    weapon, mvar, interval.lo as i64, span
                ));
            }
        }
    }
    // Deplete the tracked interval so a later buy() on the same branch is
    // checked against what's left.
    env.insert(mvar, Interval { lo: interval.lo - cost as f64, hi: interval.hi - cost as f64 });
    Ok(())
}

fn analyze_block(stmts: &[TypedStmt], env: &mut Env, warnings: &mut Vec<String>) -> EcoResult<()> {
    for stmt in stmts {
        match stmt {
            TypedStmt::Let { name, ty, expr, .. } => {
                if *ty == super::types::Type::Money {
                    match const_eval(expr) {
                        Some(v) => {
                            env.insert(name.clone(), Interval::exact(v));
                        }
                        None => {
                            env.insert(name.clone(), Interval::top());
                        }
                    }
                }
            }
            TypedStmt::If { cond, then_block, else_block, .. } => {
                let (then_c, else_c) = constraint_from_cond(cond);

                let mut then_env = env.clone();
                apply_constraint(&mut then_env, &then_c);
                analyze_block(then_block, &mut then_env, warnings)?;

                let mut else_env = env.clone();
                apply_constraint(&mut else_env, &else_c);
                if let Some(eb) = else_block {
                    analyze_block(eb, &mut else_env, warnings)?;
                }

                let keys: HashSet<&String> = then_env.keys().chain(else_env.keys()).collect();
                let mut merged = Env::new();
                for k in keys {
                    let a = then_env.get(k).copied().unwrap_or_else(Interval::top);
                    let b = else_env.get(k).copied().unwrap_or_else(Interval::top);
                    merged.insert(k.clone(), a.union(b));
                }
                *env = merged;
            }
            TypedStmt::While { body, .. } => {
                let mut loop_env = env.clone();
                analyze_block(body, &mut loop_env, warnings)?;
                for (k, v) in loop_env {
                    env.entry(k).and_modify(|e| *e = e.union(v)).or_insert(v);
                }
            }
            TypedStmt::Buy { weapon, cost, span } => {
                check_afford(env, weapon, *cost, *span, warnings, false)?;
            }
            TypedStmt::ExprStmt(e, span) => {
                if let TypedExpr::Call(name, _, _, _) = e {
                    if name == "buy_armor" {
                        check_afford(env, "Armor", super::types::ARMOR_KEVLAR_COST, *span, warnings, true)?;
                    }
                }
            }

            TypedStmt::FnDecl { .. } => {} // nested fns analyzed independently
        }
    }
    Ok(())
}

pub fn analyze(prog: &TypedProgram) -> EcoResult<Vec<String>> {
    let mut warnings = Vec::new();
    for stmt in prog {
        walk_for_fns(stmt, &mut warnings)?;
    }
    Ok(warnings)
}

fn walk_for_fns(stmt: &TypedStmt, warnings: &mut Vec<String>) -> EcoResult<()> {
    match stmt {
        TypedStmt::FnDecl { params, body, .. } => {
            let mut env = Env::new();
            for (name, ty) in params {
                if *ty == super::types::Type::Money {
                    env.insert(name.clone(), Interval::top());
                }
            }
            analyze_block(body, &mut env, warnings)?;
            for s in body {
                walk_for_fns(s, warnings)?;
            }
        }
        TypedStmt::If { then_block, else_block, .. } => {
            for s in then_block {
                walk_for_fns(s, warnings)?;
            }
            if let Some(eb) = else_block {
                for s in eb {
                    walk_for_fns(s, warnings)?;
                }
            }
        }
        TypedStmt::While { body, .. } => {
            for s in body {
                walk_for_fns(s, warnings)?;
            }
        }
        _ => {}
    }
    Ok(())
}
