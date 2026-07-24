pub mod token;

use crate::errors::{EcoError, EcoResult, Span};
pub use token::{Token, TokenKind};

pub struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Lexer { src: src.as_bytes(), pos: 0, line: 1, col: 1 }
    }

    fn peek(&self) -> u8 {
        *self.src.get(self.pos).unwrap_or(&0)
    }

    fn peek_at(&self, offset: usize) -> u8 {
        *self.src.get(self.pos + offset).unwrap_or(&0)
    }

    fn advance(&mut self) -> u8 {
        let c = self.peek();
        self.pos += 1;
        if c == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        c
    }

    fn at_end(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            match self.peek() {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    self.advance();
                }
                b'/' if self.peek_at(1) == b'/' => {
                    while !self.at_end() && self.peek() != b'\n' {
                        self.advance();
                    }
                }
                _ => break,
            }
        }
    }

    pub fn lex(mut self) -> EcoResult<Vec<Token>> {
        let mut tokens = Vec::new();
        loop {
            self.skip_whitespace_and_comments();
            if self.at_end() {
                tokens.push(Token::new(TokenKind::Eof, self.line, self.col));
                break;
            }
            let line = self.line;
            let col = self.col;
            let c = self.advance();
            let kind = match c {
                b'(' => TokenKind::LParen,
                b')' => TokenKind::RParen,
                b'{' => TokenKind::LBrace,
                b'}' => TokenKind::RBrace,
                b':' => TokenKind::Colon,
                b';' => TokenKind::Semicolon,
                b',' => TokenKind::Comma,
                b'+' => TokenKind::Plus,
                b'-' => {
                    if self.peek() == b'>' {
                        self.advance();
                        TokenKind::Arrow
                    } else {
                        TokenKind::Minus
                    }
                }
                b'*' => TokenKind::Star,
                b'/' => TokenKind::Slash,
                b'=' => {
                    if self.peek() == b'=' {
                        self.advance();
                        TokenKind::EqEq
                    } else {
                        TokenKind::Assign
                    }
                }
                b'!' => {
                    if self.peek() == b'=' {
                        self.advance();
                        TokenKind::NotEq
                    } else {
                        TokenKind::Bang
                    }
                }
                b'<' => {
                    if self.peek() == b'=' {
                        self.advance();
                        TokenKind::LtEq
                    } else {
                        TokenKind::Lt
                    }
                }
                b'>' => {
                    if self.peek() == b'=' {
                        self.advance();
                        TokenKind::GtEq
                    } else {
                        TokenKind::Gt
                    }
                }
                b'"' => self.lex_string(line, col)?,
                b'0'..=b'9' => self.lex_number(),
                c if c.is_ascii_alphabetic() || c == b'_' => self.lex_ident(),
                other => {
                    return Err(EcoError::lex(
                        format!("unexpected character '{}'", other as char),
                        Span::new(line, col),
                    ));
                }
            };
            tokens.push(Token::new(kind, line, col));
        }
        Ok(tokens)
    }

    fn lex_string(&mut self, line: usize, col: usize) -> EcoResult<TokenKind> {
        let mut s = String::new();
        loop {
            if self.at_end() {
                return Err(EcoError::lex("unterminated string literal", Span::new(line, col)));
            }
            let c = self.advance();
            if c == b'"' {
                break;
            }
            s.push(c as char);
        }
        Ok(TokenKind::Str(s))
    }

    fn lex_number(&mut self) -> TokenKind {
        let start = self.pos - 1;
        while self.peek().is_ascii_digit() {
            self.advance();
        }
        if self.peek() == b'.' && self.peek_at(1).is_ascii_digit() {
            self.advance();
            while self.peek().is_ascii_digit() {
                self.advance();
            }
        }
        let text = std::str::from_utf8(&self.src[start..self.pos]).unwrap();
        TokenKind::Number(text.parse().unwrap())
    }

    fn lex_ident(&mut self) -> TokenKind {
        let start = self.pos - 1;
        while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
            self.advance();
        }
        let text = std::str::from_utf8(&self.src[start..self.pos]).unwrap();
        match text {
            "let" => TokenKind::Let,
            "fn" => TokenKind::Fn,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "return" => TokenKind::Return,
            "struct" => TokenKind::Struct,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "buy" => TokenKind::Buy,
            _ => TokenKind::Ident(text.to_string()),
        }
    }
}

pub fn lex(src: &str) -> EcoResult<Vec<Token>> {
    Lexer::new(src).lex()
}
