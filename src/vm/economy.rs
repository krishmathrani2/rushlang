//! Round simulation logic (SPEC.md section 7). One clean formula, kept small.

use crate::typecheck::types::{loss_bonus, weapon_info, WeaponClass, MONEY_MAX, MONEY_MIN};
use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmorLevel {
    None,
    Kevlar,
}

impl ArmorLevel {
    pub fn weight(&self) -> f64 {
        match self {
            ArmorLevel::None => 0.0,
            ArmorLevel::Kevlar => 0.35,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Loadout {
    pub weapon_class: WeaponClass,
    pub armor: ArmorLevel,
}

/// SPEC.md section 7's formula, verbatim.
pub fn win_probability(player: &Loadout, bot: &Loadout) -> f64 {
    let base = 0.5;
    let weapon_edge = player.weapon_class.weight() - bot.weapon_class.weight();
    let armor_edge = player.armor.weight() - bot.armor.weight();
    (base + weapon_edge * 0.15 + armor_edge * 0.05).clamp(0.05, 0.95)
}

pub struct RoundOutcome {
    pub won: bool,
    pub win_prob: f64,
    pub consecutive_losses: u32,
    pub bonus_awarded: i64,
    pub money_after: i64,
}

/// Economy-facing VM state: the live wallet, current loadout, and loss
/// streak that persist across REPL rounds.
pub struct Economy {
    pub money: i64,
    pub round: u32,
    pub consecutive_losses: u32,
    pub weapon_class: WeaponClass,
    pub armor: ArmorLevel,
}

impl Economy {
    pub fn new(starting_money: i64) -> Self {
        Economy {
            money: starting_money.clamp(MONEY_MIN, MONEY_MAX),
            round: 0,
            consecutive_losses: 0,
            weapon_class: WeaponClass::Pistol,
            armor: ArmorLevel::None,
        }
    }

    pub fn buy(&mut self, name: &str) -> Result<i64, String> {
        if name == "Armor" {
            let cost = crate::typecheck::types::ARMOR_KEVLAR_COST;
            if self.money < cost {
                return Err(format!("cannot afford armor (${}) with ${}", cost, self.money));
            }
            self.money -= cost;
            self.armor = ArmorLevel::Kevlar;
            return Ok(cost);
        }
        let (class, cost) = weapon_info(name).ok_or_else(|| format!("unknown weapon `{}`", name))?;
        if self.money < cost {
            return Err(format!("cannot afford {} (${}) with ${}", name, cost, self.money));
        }
        self.money -= cost;
        self.weapon_class = class;
        Ok(cost)
    }

    pub fn simulate_round(&mut self, rng: &mut impl Rng) -> RoundOutcome {
        self.round += 1;
        let player = Loadout { weapon_class: self.weapon_class, armor: self.armor };
        // The bot economy roughly tracks the round number — simple stand-in
        // for "the enemy team also buys things".
        let bot_class = match self.round {
            1 => WeaponClass::Pistol,
            2 | 3 => WeaponClass::Smg,
            _ => WeaponClass::Rifle,
        };
        let bot = Loadout { weapon_class: bot_class, armor: ArmorLevel::Kevlar };

        let win_prob = win_probability(&player, &bot);
        let roll: f64 = rng.gen();
        let won = roll < win_prob;

        let mut bonus_awarded = 0;
        if won {
            self.consecutive_losses = 0;
            self.money = (self.money + 3250).clamp(MONEY_MIN, MONEY_MAX); // round win reward
        } else {
            self.consecutive_losses += 1;
            bonus_awarded = loss_bonus(self.consecutive_losses as i64);
            self.money = (self.money + bonus_awarded).clamp(MONEY_MIN, MONEY_MAX);
        }

        RoundOutcome {
            won,
            win_prob,
            consecutive_losses: self.consecutive_losses,
            bonus_awarded,
            money_after: self.money,
        }
    }
}
