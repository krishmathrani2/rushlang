use crate::errors::Span;

#[derive(Debug, Clone, PartialEq)]
pub enum TypeAnn {
    Money,
    Percent,
    Weapon,
    Armor,
    Team,
    Int,
    Bool,
    String,
    /// Unrecognized type name — caught later by the type checker.
    Named(String),
}

impl std::fmt::Display for TypeAnn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TypeAnn::Money => write!(f, "Money"),
            TypeAnn::Percent => write!(f, "Percent"),
            TypeAnn::Weapon => write!(f, "Weapon"),
            TypeAnn::Armor => write!(f, "Armor"),
            TypeAnn::Team => write!(f, "Team"),
            TypeAnn::Int => write!(f, "Int"),
            TypeAnn::Bool => write!(f, "Bool"),
            TypeAnn::String => write!(f, "String"),
            TypeAnn::Named(s) => write!(f, "{}", s),
        }
    }
}

impl TypeAnn {
    pub fn from_name(name: &str) -> Self {
        match name {
            "Money" => TypeAnn::Money,
            "Percent" => TypeAnn::Percent,
            "Weapon" => TypeAnn::Weapon,
            "Armor" => TypeAnn::Armor,
            "Team" => TypeAnn::Team,
            "Int" => TypeAnn::Int,
            "Bool" => TypeAnn::Bool,
            "String" => TypeAnn::String,
            other => TypeAnn::Named(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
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
}

impl std::fmt::Display for BinOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Eq => "==",
            BinOp::NotEq => "!=",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::LtEq => "<=",
            BinOp::GtEq => ">=",
        };
        write!(f, "{}", s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Number(f64, Span),
    Str(String, Span),
    Bool(bool, Span),
    Ident(String, Span),
    Unary(UnOp, Box<Expr>, Span),
    Binary(Box<Expr>, BinOp, Box<Expr>, Span),
    Call(String, Vec<Expr>, Span),
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Number(_, s)
            | Expr::Str(_, s)
            | Expr::Bool(_, s)
            | Expr::Ident(_, s)
            | Expr::Unary(_, _, s)
            | Expr::Binary(_, _, _, s)
            | Expr::Call(_, _, s) => *s,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: TypeAnn,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let { name: String, ty: Option<TypeAnn>, expr: Expr, span: Span },
    FnDecl { name: String, params: Vec<Param>, ret: Option<TypeAnn>, body: Vec<Stmt>, span: Span },
    If { cond: Expr, then_block: Vec<Stmt>, else_block: Option<Vec<Stmt>>, span: Span },
    While { cond: Expr, body: Vec<Stmt>, span: Span },
    ExprStmt(Expr, Span),
    Buy { weapon: String, span: Span },
}


pub type Program = Vec<Stmt>;

// -- Pretty printing for --dump-ast -----------------------------------------

pub fn print_program(prog: &Program) -> String {
    let mut out = String::new();
    for stmt in prog {
        print_stmt(stmt, 0, &mut out);
    }
    out
}

fn indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn print_stmt(stmt: &Stmt, depth: usize, out: &mut String) {
    indent(depth, out);
    match stmt {
        Stmt::Let { name, ty, expr, .. } => {
            out.push_str(&format!(
                "Let {}{} =\n",
                name,
                ty.as_ref().map(|t| format!(": {}", t)).unwrap_or_default()
            ));
            print_expr(expr, depth + 1, out);
        }
        Stmt::FnDecl { name, params, ret, body, .. } => {
            let params_s = params
                .iter()
                .map(|p| format!("{}: {}", p.name, p.ty))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "Fn {}({}){}\n",
                name,
                params_s,
                ret.as_ref().map(|t| format!(" -> {}", t)).unwrap_or_default()
            ));
            for s in body {
                print_stmt(s, depth + 1, out);
            }
        }
        Stmt::If { cond, then_block, else_block, .. } => {
            out.push_str("If\n");
            print_expr(cond, depth + 1, out);
            indent(depth, out);
            out.push_str("Then\n");
            for s in then_block {
                print_stmt(s, depth + 1, out);
            }
            if let Some(eb) = else_block {
                indent(depth, out);
                out.push_str("Else\n");
                for s in eb {
                    print_stmt(s, depth + 1, out);
                }
            }
        }
        Stmt::While { cond, body, .. } => {
            out.push_str("While\n");
            print_expr(cond, depth + 1, out);
            indent(depth, out);
            out.push_str("Do\n");
            for s in body {
                print_stmt(s, depth + 1, out);
            }
        }
        Stmt::ExprStmt(e, _) => {
            out.push_str("ExprStmt\n");
            print_expr(e, depth + 1, out);
        }
        Stmt::Buy { weapon, .. } => {
            out.push_str(&format!("Buy({})\n", weapon));
        }
    }
}

fn print_expr(expr: &Expr, depth: usize, out: &mut String) {
    indent(depth, out);
    match expr {
        Expr::Number(n, _) => out.push_str(&format!("Number({})\n", n)),
        Expr::Str(s, _) => out.push_str(&format!("Str({:?})\n", s)),
        Expr::Bool(b, _) => out.push_str(&format!("Bool({})\n", b)),
        Expr::Ident(name, _) => out.push_str(&format!("Ident({})\n", name)),
        Expr::Unary(op, e, _) => {
            let op_s = match op {
                UnOp::Neg => "-",
                UnOp::Not => "!",
            };
            out.push_str(&format!("Unary({})\n", op_s));
            print_expr(e, depth + 1, out);
        }
        Expr::Binary(l, op, r, _) => {
            out.push_str(&format!("Binary({})\n", op));
            print_expr(l, depth + 1, out);
            print_expr(r, depth + 1, out);
        }
        Expr::Call(name, args, _) => {
            out.push_str(&format!("Call({})\n", name));
            for a in args {
                print_expr(a, depth + 1, out);
            }
        }
    }
}
