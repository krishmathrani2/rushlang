pub mod ast;

use crate::errors::{EcoError, EcoResult, Span};
use crate::lexer::{Token, TokenKind};
use ast::*;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn span(&self) -> Span {
        Span::new(self.peek().line, self.peek().col)
    }

    fn advance(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn check(&self, kind: &TokenKind) -> bool {
        self.peek_kind() == kind
    }

    fn eat(&mut self, kind: &TokenKind) -> EcoResult<Token> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            Err(EcoError::parse(
                format!("expected {}, found {}", kind.describe(), self.peek_kind().describe()),
                self.span(),
            ))
        }
    }

    fn eat_ident(&mut self) -> EcoResult<(String, Span)> {
        let span = self.span();
        match self.peek_kind().clone() {
            TokenKind::Ident(name) => {
                self.advance();
                Ok((name, span))
            }
            other => Err(EcoError::parse(
                format!("expected identifier, found {}", other.describe()),
                span,
            )),
        }
    }

    pub fn parse_program(&mut self) -> EcoResult<Program> {
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_type(&mut self) -> EcoResult<TypeAnn> {
        let (name, _) = self.eat_ident()?;
        Ok(TypeAnn::from_name(&name))
    }

    fn parse_block(&mut self) -> EcoResult<Vec<Stmt>> {
        self.eat(&TokenKind::LBrace)?;
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            stmts.push(self.parse_stmt()?);
        }
        self.eat(&TokenKind::RBrace)?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> EcoResult<Stmt> {
        match self.peek_kind().clone() {
            TokenKind::Let => self.parse_let(),
            TokenKind::Fn => self.parse_fn(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::Buy => self.parse_buy(),
            _ => self.parse_expr_stmt(),
        }
    }

    fn parse_let(&mut self) -> EcoResult<Stmt> {
        let span = self.span();
        self.eat(&TokenKind::Let)?;
        let (name, _) = self.eat_ident()?;
        let ty = if self.check(&TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.eat(&TokenKind::Assign)?;
        let expr = self.parse_expr()?;
        self.eat(&TokenKind::Semicolon)?;
        Ok(Stmt::Let { name, ty, expr, span })
    }

    fn parse_fn(&mut self) -> EcoResult<Stmt> {
        let span = self.span();
        self.eat(&TokenKind::Fn)?;
        let (name, _) = self.eat_ident()?;
        self.eat(&TokenKind::LParen)?;
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let (pname, _) = self.eat_ident()?;
                self.eat(&TokenKind::Colon)?;
                let ty = self.parse_type()?;
                params.push(Param { name: pname, ty });
                if self.check(&TokenKind::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.eat(&TokenKind::RParen)?;
        let ret = if self.check(&TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = self.parse_block()?;
        Ok(Stmt::FnDecl { name, params, ret, body, span })
    }

    fn parse_if(&mut self) -> EcoResult<Stmt> {
        let span = self.span();
        self.eat(&TokenKind::If)?;
        self.eat(&TokenKind::LParen)?;
        let cond = self.parse_expr()?;
        self.eat(&TokenKind::RParen)?;
        let then_block = self.parse_block()?;
        let else_block = if self.check(&TokenKind::Else) {
            self.advance();
            Some(self.parse_block()?)
        } else {
            None
        };
        Ok(Stmt::If { cond, then_block, else_block, span })
    }

    fn parse_while(&mut self) -> EcoResult<Stmt> {
        let span = self.span();
        self.eat(&TokenKind::While)?;
        self.eat(&TokenKind::LParen)?;
        let cond = self.parse_expr()?;
        self.eat(&TokenKind::RParen)?;
        let body = self.parse_block()?;
        Ok(Stmt::While { cond, body, span })
    }

    fn parse_buy(&mut self) -> EcoResult<Stmt> {
        let span = self.span();
        self.eat(&TokenKind::Buy)?;
        self.eat(&TokenKind::LParen)?;
        let (weapon, _) = self.eat_ident()?;
        self.eat(&TokenKind::RParen)?;
        self.eat(&TokenKind::Semicolon)?;
        Ok(Stmt::Buy { weapon, span })
    }

    fn parse_expr_stmt(&mut self) -> EcoResult<Stmt> {
        let span = self.span();
        let expr = self.parse_expr()?;
        self.eat(&TokenKind::Semicolon)?;
        Ok(Stmt::ExprStmt(expr, span))
    }

    // ---- Pratt-style expression parsing ----
    // expr -> equality -> comparison -> term -> factor -> unary -> call -> primary

    pub fn parse_expr(&mut self) -> EcoResult<Expr> {
        self.parse_equality()
    }

    fn parse_equality(&mut self) -> EcoResult<Expr> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::NotEq => BinOp::NotEq,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.parse_comparison()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right), span);
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> EcoResult<Expr> {
        let mut left = self.parse_term()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::LtEq => BinOp::LtEq,
                TokenKind::GtEq => BinOp::GtEq,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.parse_term()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right), span);
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> EcoResult<Expr> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.parse_factor()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right), span);
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> EcoResult<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right), span);
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> EcoResult<Expr> {
        let span = self.span();
        match self.peek_kind() {
            TokenKind::Minus => {
                self.advance();
                let e = self.parse_unary()?;
                Ok(Expr::Unary(UnOp::Neg, Box::new(e), span))
            }
            TokenKind::Bang => {
                self.advance();
                let e = self.parse_unary()?;
                Ok(Expr::Unary(UnOp::Not, Box::new(e), span))
            }
            _ => self.parse_call(),
        }
    }

    fn parse_call(&mut self) -> EcoResult<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.check(&TokenKind::LParen) {
                let span = expr.span();
                self.advance();
                let mut args = Vec::new();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        args.push(self.parse_expr()?);
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.eat(&TokenKind::RParen)?;
                let name = match &expr {
                    Expr::Ident(name, _) => name.clone(),
                    _ => {
                        return Err(EcoError::parse("only plain names can be called", span));
                    }
                };
                expr = Expr::Call(name, args, span);
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> EcoResult<Expr> {
        let span = self.span();
        match self.peek_kind().clone() {
            TokenKind::Number(n) => {
                self.advance();
                Ok(Expr::Number(n, span))
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Expr::Str(s, span))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool(true, span))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool(false, span))
            }
            TokenKind::Ident(name) => {
                self.advance();
                Ok(Expr::Ident(name, span))
            }
            TokenKind::LParen => {
                self.advance();
                let e = self.parse_expr()?;
                self.eat(&TokenKind::RParen)?;
                Ok(e)
            }
            other => Err(EcoError::parse(
                format!("unexpected {} while parsing expression", other.describe()),
                span,
            )),
        }
    }
}

pub fn parse(tokens: Vec<Token>) -> EcoResult<Program> {
    Parser::new(tokens).parse_program()
}
