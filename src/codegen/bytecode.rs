#[derive(Debug, Clone, PartialEq)]
pub enum Instr {
    PushInt(i64),
    PushMoney(i64),
    PushPercent(f64),
    PushFloat(f64),
    PushBool(bool),
    PushStr(String),

    Add,
    Sub,
    Mul,
    Div,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    Neg,
    Not,

    Load(String),
    Store(String),

    JumpIfFalse(usize),
    Jump(usize),

    Call(String, usize), // fn name, arg count
    Return,

    Buy(String), // weapon/armor identifier
    SimulateRound,

    Print,
    Pop,
    Halt,
}

impl std::fmt::Display for Instr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

pub fn dump(code: &[Instr]) -> String {
    let mut out = String::new();
    for (i, instr) in code.iter().enumerate() {
        out.push_str(&format!("{:>4}: {}\n", i, instr));
    }
    out
}
