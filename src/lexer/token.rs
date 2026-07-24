#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // literals
    Number(f64),
    Str(String),
    Ident(String),

    // keywords
    Let,
    Fn,
    If,
    Else,
    While,
    For,
    Return,
    Struct,
    True,
    False,
    Buy,

    // punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    Colon,
    Semicolon,
    Comma,
    Arrow, // ->

    // operators
    Plus,
    Minus,
    Star,
    Slash,
    Assign, // =
    EqEq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    Bang,

    Eof,
}

impl TokenKind {
    /// Human-readable name for error messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Number(n) => format!("number `{}`", n),
            TokenKind::Str(s) => format!("string \"{}\"", s),
            TokenKind::Ident(s) => format!("identifier `{}`", s),
            TokenKind::Eof => "end of input".to_string(),
            other => format!("`{:?}`", other),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub col: usize,
}

impl Token {
    pub fn new(kind: TokenKind, line: usize, col: usize) -> Self {
        Token { kind, line, col }
    }
}
