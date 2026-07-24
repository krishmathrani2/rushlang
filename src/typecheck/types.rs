//! The `Type` enum and the unit-system rule table (section 4 of SPEC.md).

use crate::parser::ast::{BinOp, TypeAnn};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Money,
    Percent,
    /// Result of Money / Money — an unrestricted ratio, not spendable currency.
    Float,
    Int,
    Bool,
    String,
    Weapon,
    Armor,
    Team,
    Void,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Type::Money => "Money",
            Type::Percent => "Percent",
            Type::Float => "Float",
            Type::Int => "Int",
            Type::Bool => "Bool",
            Type::String => "String",
            Type::Weapon => "Weapon",
            Type::Armor => "Armor",
            Type::Team => "Team",
            Type::Void => "Void",
        };
        write!(f, "{}", s)
    }
}

impl Type {
    pub fn from_ann(ann: &TypeAnn) -> Option<Type> {
        match ann {
            TypeAnn::Money => Some(Type::Money),
            TypeAnn::Percent => Some(Type::Percent),
            TypeAnn::Weapon => Some(Type::Weapon),
            TypeAnn::Armor => Some(Type::Armor),
            TypeAnn::Team => Some(Type::Team),
            TypeAnn::Int => Some(Type::Int),
            TypeAnn::Bool => Some(Type::Bool),
            TypeAnn::String => Some(Type::String),
            TypeAnn::Named(_) => None,
        }
    }
}

pub const MONEY_MIN: i64 = 0;
pub const MONEY_MAX: i64 = 16000;
pub const ARMOR_KEVLAR_COST: i64 = 650;
pub const RIFLE_WARN_THRESHOLD: i64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponClass {
    Pistol,
    Smg,
    Rifle,
    Awp,
    Utility,
}

impl WeaponClass {
    /// Combat weight used by the round-simulation win-probability formula.
    pub fn weight(&self) -> f64 {
        match self {
            WeaponClass::Pistol => 0.2,
            WeaponClass::Smg => 0.45,
            WeaponClass::Rifle => 0.8,
            WeaponClass::Awp => 1.0,
            WeaponClass::Utility => 0.05,
        }
    }
}

/// (identifier, class, cost) — real-ish CS2 buy-menu prices.
pub const WEAPON_TABLE: &[(&str, WeaponClass, i64)] = &[
    ("Glock", WeaponClass::Pistol, 200),
    ("USP", WeaponClass::Pistol, 200),
    ("P250", WeaponClass::Pistol, 300),
    ("Deagle", WeaponClass::Pistol, 700),
    ("MAC10", WeaponClass::Smg, 1050),
    ("MP9", WeaponClass::Smg, 1250),
    ("AK47", WeaponClass::Rifle, 2700),
    ("M4A4", WeaponClass::Rifle, 3100),
    ("Famas", WeaponClass::Rifle, 2050),
    ("Galil", WeaponClass::Rifle, 1800),
    ("AWP", WeaponClass::Awp, 4750),
    ("Flash", WeaponClass::Utility, 200),
    ("Smoke", WeaponClass::Utility, 300),
    ("HE", WeaponClass::Utility, 300),
    ("Molotov", WeaponClass::Utility, 400),
];

pub fn weapon_info(name: &str) -> Option<(WeaponClass, i64)> {
    WEAPON_TABLE.iter().find(|(n, _, _)| *n == name).map(|(_, c, cost)| (*c, *cost))
}

/// Loss-bonus schedule for consecutive losses 1..=5 (section 7).
pub const LOSS_BONUS_TABLE: [i64; 5] = [1400, 1900, 2400, 2900, 3400];

pub fn loss_bonus(consecutive_losses: i64) -> i64 {
    let idx = (consecutive_losses.max(1) - 1).min(LOSS_BONUS_TABLE.len() as i64 - 1) as usize;
    LOSS_BONUS_TABLE[idx]
}

/// The unit-system rule table: (Left, Op, Right) -> Result, or None if the
/// combination is a static type error. See SPEC.md section 4.
pub fn binop_result(left: &Type, op: BinOp, right: &Type) -> Option<Type> {
    use BinOp::*;
    use Type::*;
    match (left, op, right) {
        (Money, Add, Money) => Some(Money),
        (Money, Sub, Money) => Some(Money),
        (Money, Mul, Percent) => Some(Money),
        (Percent, Mul, Money) => Some(Money),
        (Money, Div, Money) => Some(Float),
        (Money, Add, Percent) => None, // the whole point of the language
        (Percent, Add, Money) => None,
        (Percent, Add, Percent) => Some(Percent),
        (Percent, Sub, Percent) => Some(Percent),
        (Money, Sub, Weapon) => Some(Money), // shorthand for buy(); cost deducted
        (Int, Add, Int) => Some(Int),
        (Int, Sub, Int) => Some(Int),
        (Int, Mul, Int) => Some(Int),
        (Int, Div, Int) => Some(Float),
        (Float, Add, Float) => Some(Float),
        (Float, Sub, Float) => Some(Float),
        (String, Add, String) => Some(String), // flavor-text concatenation

        // comparisons: same-type, numeric-ish or equality-comparable
        (a, Lt | Gt | LtEq | GtEq, b) if a == b && is_orderable(a) => Some(Bool),
        (a, Eq | NotEq, b) if a == b => Some(Bool),

        _ => None,
    }
}

fn is_orderable(t: &Type) -> bool {
    matches!(t, Type::Money | Type::Percent | Type::Int | Type::Float)
}
