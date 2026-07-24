//! Shared error types + pretty printing for every compiler stage.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub fn new(line: usize, col: usize) -> Self {
        Span { line, col }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}, col {}", self.line, self.col)
    }
}

#[derive(Debug, Clone)]
pub enum EcoError {
    Lex { msg: String, span: Span },
    Parse { msg: String, span: Span },
    Type { msg: String, span: Span },
    Flow { msg: String, span: Span },
    Runtime { msg: String },
}

impl EcoError {
    pub fn lex(msg: impl Into<String>, span: Span) -> Self {
        EcoError::Lex { msg: msg.into(), span }
    }
    pub fn parse(msg: impl Into<String>, span: Span) -> Self {
        EcoError::Parse { msg: msg.into(), span }
    }
    pub fn ty(msg: impl Into<String>, span: Span) -> Self {
        EcoError::Type { msg: msg.into(), span }
    }
    pub fn flow(msg: impl Into<String>, span: Span) -> Self {
        EcoError::Flow { msg: msg.into(), span }
    }
    pub fn runtime(msg: impl Into<String>) -> Self {
        EcoError::Runtime { msg: msg.into() }
    }

    pub fn kind_str(&self) -> &'static str {
        match self {
            EcoError::Lex { .. } => "lex error",
            EcoError::Parse { .. } => "parse error",
            EcoError::Type { .. } => "type error",
            EcoError::Flow { .. } => "static analysis error",
            EcoError::Runtime { .. } => "runtime error",
        }
    }
}

impl fmt::Display for EcoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EcoError::Lex { msg, span }
            | EcoError::Parse { msg, span }
            | EcoError::Type { msg, span }
            | EcoError::Flow { msg, span } => {
                write!(f, "{}: {} ({})", self.kind_str(), msg, span)
            }
            EcoError::Runtime { msg } => write!(f, "runtime error: {}", msg),
        }
    }
}

impl std::error::Error for EcoError {}

pub type EcoResult<T> = Result<T, EcoError>;
