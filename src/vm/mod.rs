pub mod economy;

use crate::codegen::bytecode::Instr;
use crate::codegen::CompiledProgram;
use crate::errors::{EcoError, EcoResult};
use crate::typecheck::types::{loss_bonus, MONEY_MAX, MONEY_MIN};
use economy::Economy;
use rand::rngs::ThreadRng;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Money(i64),
    Percent(f64),
    Float(f64),
    Bool(bool),
    Str(String),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{}", n),
            Value::Money(n) => write!(f, "${}", n),
            Value::Percent(p) => write!(f, "{:.0}%", p * 100.0),
            Value::Float(x) => write!(f, "{:.2}", x),
            Value::Bool(b) => write!(f, "{}", b),
            Value::Str(s) => write!(f, "{}", s),
        }
    }
}

fn as_f64(v: &Value) -> f64 {
    match v {
        Value::Int(n) => *n as f64,
        Value::Money(n) => *n as f64,
        Value::Percent(p) => *p,
        Value::Float(x) => *x,
        Value::Bool(b) => *b as i64 as f64,
        Value::Str(_) => 0.0,
    }
}

struct Frame {
    vars: HashMap<String, Value>,
    return_ip: usize,
}

pub struct Vm {
    pub globals: HashMap<String, Value>,
    pub economy: Economy,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    rng: ThreadRng,
}

impl Vm {
    pub fn new(starting_money: i64) -> Self {
        let mut globals = HashMap::new();
        globals.insert("money".to_string(), Value::Money(starting_money.clamp(MONEY_MIN, MONEY_MAX)));
        Vm {
            globals,
            economy: Economy::new(starting_money),
            stack: Vec::new(),
            frames: Vec::new(),
            rng: rand::thread_rng(),
        }
    }

    fn lookup(&self, name: &str) -> Option<Value> {
        if let Some(frame) = self.frames.last() {
            if let Some(v) = frame.vars.get(name) {
                return Some(v.clone());
            }
        }
        self.globals.get(name).cloned()
    }

    fn store(&mut self, name: &str, value: Value) {
        if let Some(frame) = self.frames.last_mut() {
            frame.vars.insert(name.to_string(), value);
        } else {
            self.globals.insert(name.to_string(), value);
        }
    }

    /// Keeps the language-level `money` variable mirroring the economy's
    /// real wallet, so REPL sessions can `let balance: Money = money;`.
    fn sync_money(&mut self) {
        self.globals.insert("money".to_string(), Value::Money(self.economy.money));
    }

    fn pop(&mut self) -> EcoResult<Value> {
        self.stack.pop().ok_or_else(|| EcoError::runtime("stack underflow"))
    }

    pub fn run(&mut self, program: &CompiledProgram) -> EcoResult<Vec<String>> {
        let mut ip = 0usize;
        let mut output = Vec::new();

        while ip < program.code.len() {
            let instr = program.code[ip].clone();
            match instr {
                Instr::Halt => break,
                Instr::PushInt(n) => {
                    self.stack.push(Value::Int(n));
                    ip += 1;
                }
                Instr::PushMoney(n) => {
                    self.stack.push(Value::Money(n));
                    ip += 1;
                }
                Instr::PushPercent(p) => {
                    self.stack.push(Value::Percent(p));
                    ip += 1;
                }
                Instr::PushFloat(x) => {
                    self.stack.push(Value::Float(x));
                    ip += 1;
                }
                Instr::PushBool(b) => {
                    self.stack.push(Value::Bool(b));
                    ip += 1;
                }
                Instr::PushStr(s) => {
                    self.stack.push(Value::Str(s));
                    ip += 1;
                }
                Instr::Load(name) => {
                    let v = self
                        .lookup(&name)
                        .ok_or_else(|| EcoError::runtime(format!("undefined variable `{}`", name)))?;
                    self.stack.push(v);
                    ip += 1;
                }
                Instr::Store(name) => {
                    let v = self.pop()?;
                    // A top-level `let money: Money = N;` re-seeds the real
                    // wallet that Buy/SimulateRound operate on.
                    if name == "money" && self.frames.is_empty() {
                        if let Value::Money(n) = v {
                            self.economy.money = n.clamp(MONEY_MIN, MONEY_MAX);
                        }
                    }
                    self.store(&name, v);
                    ip += 1;
                }
                Instr::Add => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(self.apply_add(l, r)?);
                    ip += 1;
                }
                Instr::Sub => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(self.apply_sub(l, r)?);
                    ip += 1;
                }
                Instr::Mul => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(self.apply_mul(l, r)?);
                    ip += 1;
                }
                Instr::Div => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(self.apply_div(l, r)?);
                    ip += 1;
                }
                Instr::Eq => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(Value::Bool(values_eq(&l, &r)));
                    ip += 1;
                }
                Instr::NotEq => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(Value::Bool(!values_eq(&l, &r)));
                    ip += 1;
                }
                Instr::Lt => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(Value::Bool(as_f64(&l) < as_f64(&r)));
                    ip += 1;
                }
                Instr::Gt => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(Value::Bool(as_f64(&l) > as_f64(&r)));
                    ip += 1;
                }
                Instr::LtEq => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(Value::Bool(as_f64(&l) <= as_f64(&r)));
                    ip += 1;
                }
                Instr::GtEq => {
                    let r = self.pop()?;
                    let l = self.pop()?;
                    self.stack.push(Value::Bool(as_f64(&l) >= as_f64(&r)));
                    ip += 1;
                }
                Instr::Neg => {
                    let v = self.pop()?;
                    let out = match v {
                        Value::Int(n) => Value::Int(-n),
                        Value::Money(n) => Value::Money(-n),
                        Value::Percent(p) => Value::Percent(-p),
                        Value::Float(x) => Value::Float(-x),
                        _ => return Err(EcoError::runtime("cannot negate this value")),
                    };
                    self.stack.push(out);
                    ip += 1;
                }
                Instr::Not => {
                    let v = self.pop()?;
                    match v {
                        Value::Bool(b) => self.stack.push(Value::Bool(!b)),
                        _ => return Err(EcoError::runtime("cannot apply `!` to a non-Bool value")),
                    }
                    ip += 1;
                }
                Instr::JumpIfFalse(target) => {
                    let v = self.pop()?;
                    match v {
                        Value::Bool(b) => {
                            if !b {
                                ip = target;
                            } else {
                                ip += 1;
                            }
                        }
                        _ => return Err(EcoError::runtime("condition did not evaluate to Bool")),
                    }
                }
                Instr::Jump(target) => {
                    ip = target;
                }
                Instr::Call(name, argc) => {
                    if name == "loss_bonus" {
                        let n = self.pop()?;
                        let n = as_f64(&n) as i64;
                        self.stack.push(Value::Money(loss_bonus(n)));
                        ip += 1;
                    } else {
                        let meta = program
                            .functions
                            .get(&name)
                            .ok_or_else(|| EcoError::runtime(format!("undefined function `{}`", name)))?;
                        let mut args = Vec::with_capacity(argc);
                        for _ in 0..argc {
                            args.push(self.pop()?);
                        }
                        args.reverse();
                        let mut vars = HashMap::new();
                        for (pname, val) in meta.params.iter().zip(args.into_iter()) {
                            vars.insert(pname.clone(), val);
                        }
                        self.frames.push(Frame { vars, return_ip: ip + 1 });
                        ip = meta.entry;
                    }
                }
                Instr::Return => {
                    let frame = self.frames.pop().ok_or_else(|| EcoError::runtime("`return` outside of a function"))?;
                    ip = frame.return_ip;
                }
                Instr::Buy(weapon) => {
                    self.economy.buy(&weapon).map_err(EcoError::runtime)?;
                    self.sync_money();
                    ip += 1;
                }
                Instr::SimulateRound => {
                    let outcome = self.economy.simulate_round(&mut self.rng);
                    self.sync_money();
                    let verdict = if outcome.won { "WON" } else { "lost" };
                    let mut msg = format!(
                        "round {}: {} (win prob {:.0}%) — money: ${}",
                        self.economy.round,
                        verdict,
                        outcome.win_prob * 100.0,
                        outcome.money_after
                    );
                    if !outcome.won {
                        msg.push_str(&format!(
                            ", loss bonus ${} ({} in a row)",
                            outcome.bonus_awarded, outcome.consecutive_losses
                        ));
                    }
                    output.push(msg);
                    self.stack.push(Value::Bool(outcome.won));
                    ip += 1;
                }
                Instr::Print => {
                    let v = self.pop()?;
                    output.push(format!("{}", v));
                    ip += 1;
                }
                Instr::Pop => {
                    self.pop()?;
                    ip += 1;
                }
            }
        }
        Ok(output)
    }

    fn apply_add(&self, l: Value, r: Value) -> EcoResult<Value> {
        Ok(match (l, r) {
            (Value::Money(a), Value::Money(b)) => Value::Money((a + b).clamp(MONEY_MIN, MONEY_MAX)),
            (Value::Percent(a), Value::Percent(b)) => Value::Percent(a + b),
            (Value::Int(a), Value::Int(b)) => Value::Int(a + b),
            (Value::Float(a), Value::Float(b)) => Value::Float(a + b),
            (Value::Str(a), Value::Str(b)) => Value::Str(a + &b),
            (a, b) => return Err(EcoError::runtime(format!("cannot add {} + {}", a, b))),
        })
    }

    fn apply_sub(&self, l: Value, r: Value) -> EcoResult<Value> {
        Ok(match (l, r) {
            (Value::Money(a), Value::Money(b)) => Value::Money((a - b).clamp(MONEY_MIN, MONEY_MAX)),
            (Value::Percent(a), Value::Percent(b)) => Value::Percent(a - b),
            (Value::Int(a), Value::Int(b)) => Value::Int(a - b),
            (Value::Float(a), Value::Float(b)) => Value::Float(a - b),
            (a, b) => return Err(EcoError::runtime(format!("cannot subtract {} - {}", a, b))),
        })
    }

    fn apply_mul(&self, l: Value, r: Value) -> EcoResult<Value> {
        Ok(match (l, r) {
            (Value::Money(a), Value::Percent(b)) => {
                Value::Money(((a as f64 * b).round() as i64).clamp(MONEY_MIN, MONEY_MAX))
            }
            (Value::Percent(a), Value::Money(b)) => {
                Value::Money(((a * b as f64).round() as i64).clamp(MONEY_MIN, MONEY_MAX))
            }
            (Value::Int(a), Value::Int(b)) => Value::Int(a * b),
            (Value::Float(a), Value::Float(b)) => Value::Float(a * b),
            (a, b) => return Err(EcoError::runtime(format!("cannot multiply {} * {}", a, b))),
        })
    }

    fn apply_div(&self, l: Value, r: Value) -> EcoResult<Value> {
        if as_f64(&r) == 0.0 {
            return Err(EcoError::runtime("division by zero"));
        }
        Ok(match (l, r) {
            (Value::Money(a), Value::Money(b)) => Value::Float(a as f64 / b as f64),
            (Value::Int(a), Value::Int(b)) => Value::Float(a as f64 / b as f64),
            (Value::Float(a), Value::Float(b)) => Value::Float(a / b),
            (a, b) => return Err(EcoError::runtime(format!("cannot divide {} / {}", a, b))),
        })
    }
}

fn values_eq(l: &Value, r: &Value) -> bool {
    match (l, r) {
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        _ => as_f64(l) == as_f64(r),
    }
}
