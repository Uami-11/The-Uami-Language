//! Recursive-descent parser. One function per EBNF rule; the Rust call stack
//! is the pushdown stack. Choices are settled by one token of lookahead.

use std::fmt;

use crate::ast::{AssignOp, BinOp, Block, Expr, Program, Span, Stmt, StmtKind, Type, UnOp};
use crate::token::{Keyword, Token, Tokens};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at line {}, column {}",
            self.message, self.line, self.col
        )
    }
}

impl std::error::Error for ParseError {}

type PResult<T> = Result<T, ParseError>;

fn span_of(token: &Token) -> Span {
    Span {
        line: token.line,
        col: token.col,
    }
}

pub struct Parser<'t> {
    tokens: &'t [Token],
    pos: usize,
    trace: bool,
    stack: Vec<&'static str>,
}

impl<'t> Parser<'t> {
    pub fn new(tokens: &'t [Token], trace: bool) -> Self {
        Self {
            tokens,
            pos: 0,
            trace,
            stack: Vec::new(),
        }
    }

    pub fn parse_program(&mut self) -> PResult<Program> {
        self.traced("program", |parser| parser.parse_program_inner())
    }

    // ------------------------------------------------------------------
    // token helpers
    // ------------------------------------------------------------------

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn at(&self, kind: &Tokens) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn at_kw(&self, keyword: Keyword) -> bool {
        matches!(&self.peek().kind, Tokens::Keyword(found) if *found == keyword)
    }

    fn at_ident(&self) -> bool {
        matches!(&self.peek().kind, Tokens::Ident(_))
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if !matches!(token.kind, Tokens::Eof) {
            self.pos += 1;
        }
        token
    }

    fn error(&self, message: impl Into<String>) -> ParseError {
        let token = self.peek();
        ParseError {
            message: message.into(),
            line: token.line,
            col: token.col,
        }
    }

    fn found(&self) -> String {
        let token = self.peek();
        match &token.kind {
            Tokens::Eof => "end of input".to_string(),
            Tokens::Ident(name) => format!("name `{name}`"),
            Tokens::Int(value) => format!("integer `{value}`"),
            Tokens::StringLit(value) => format!("string {value:?}"),
            Tokens::Keyword(keyword) => format!("keyword `{keyword}`"),
            other => match other.terminal() {
                Some(text) => format!("`{text}`"),
                None => other.name().to_string(),
            },
        }
    }

    fn expect(&mut self, kind: Tokens, what: &str) -> PResult<Token> {
        if self.at(&kind) {
            Ok(self.advance())
        } else {
            Err(self.error(format!("expected {what}, found {}", self.found())))
        }
    }

    fn expect_kw(&mut self, keyword: Keyword, what: &str) -> PResult<Token> {
        if self.at_kw(keyword) {
            Ok(self.advance())
        } else {
            Err(self.error(format!("expected {what}, found {}", self.found())))
        }
    }

    fn expect_ident(&mut self) -> PResult<(String, Span)> {
        let token = self.peek().clone();
        if let Tokens::Ident(name) = &token.kind {
            let span = span_of(&token);
            self.advance();
            return Ok((name.clone(), span));
        }
        Err(self.error(format!("expected a name, found {}", self.found())))
    }

    fn traced<T>(
        &mut self,
        rule: &'static str,
        parse: impl FnOnce(&mut Self) -> PResult<T>,
    ) -> PResult<T> {
        self.stack.push(rule);
        if self.trace {
            let depth = self.stack.len() - 1;
            eprintln!(
                "{}> {:<10} next: {}",
                "  ".repeat(depth),
                rule,
                self.found()
            );
        }
        let result = parse(self);
        if self.trace {
            let depth = self.stack.len() - 1;
            match &result {
                Ok(_) => eprintln!("{}< {:<10} ok", "  ".repeat(depth), rule),
                Err(err) => eprintln!(
                    "{}< {:<10} error: {}",
                    "  ".repeat(depth),
                    rule,
                    err.message
                ),
            }
        }
        self.stack.pop();
        result
    }

    // ------------------------------------------------------------------
    // program and statements
    // ------------------------------------------------------------------

    fn parse_program_inner(&mut self) -> PResult<Program> {
        let mut stmts = Vec::new();
        while !self.at(&Tokens::Eof) {
            stmts.push(self.parse_statement()?);
        }
        Ok(Program { stmts })
    }

    fn parse_statement(&mut self) -> PResult<Stmt> {
        self.traced("statement", |parser| parser.parse_statement_inner())
    }

    fn parse_statement_inner(&mut self) -> PResult<Stmt> {
        let token = self.peek().clone();
        match &token.kind {
            Tokens::Keyword(Keyword::U) => self.parse_declaration(),
            Tokens::Ident(_) => self.parse_assignment_stmt(),
            Tokens::Keyword(Keyword::If) => self.parse_if(),
            Tokens::Keyword(Keyword::Iterate) => self.parse_iterate(),
            Tokens::Keyword(Keyword::Print) => self.parse_print(),
            Tokens::LBrace => {
                let block = self.parse_block()?;
                Ok(Stmt::new(StmtKind::Block(block.clone()), block.span))
            }
            _ => Err(self.error(format!("expected a statement, found {}", self.found()))),
        }
    }

    fn parse_declaration(&mut self) -> PResult<Stmt> {
        self.traced("declaration", |parser| {
            let decl = parser.parse_decl_core()?;
            parser.expect(Tokens::Semi, "';'")?;
            Ok(decl)
        })
    }

    /// `u IDENT ( '=' expr | 'am' type [ '=' expr ] )`, with no trailing `;`.
    fn parse_decl_core(&mut self) -> PResult<Stmt> {
        self.traced("decl", |parser| {
            let keyword = parser.expect_kw(Keyword::U, "`u`")?;
            let (name, _) = parser.expect_ident()?;

            let (declared, init) = if parser.at(&Tokens::Assign) {
                parser.advance();
                (None, Some(parser.parse_expr()?))
            } else if parser.at_kw(Keyword::Am) {
                parser.advance();
                let ty = parser.parse_type()?;
                let init = if parser.at(&Tokens::Assign) {
                    parser.advance();
                    Some(parser.parse_expr()?)
                } else {
                    None
                };
                (Some(ty), init)
            } else {
                return Err(parser.error(format!(
                    "expected '=' or 'am' after the declared name, found {}",
                    parser.found()
                )));
            };

            Ok(Stmt::new(
                StmtKind::Decl {
                    name,
                    declared,
                    init,
                },
                span_of(&keyword),
            ))
        })
    }

    fn parse_type(&mut self) -> PResult<Type> {
        let token = self.peek().clone();
        match &token.kind {
            Tokens::Keyword(Keyword::Int) => {
                self.advance();
                Ok(Type::Int)
            }
            Tokens::Keyword(Keyword::Bool) => {
                self.advance();
                Ok(Type::Bool)
            }
            Tokens::Keyword(Keyword::String) => {
                self.advance();
                Ok(Type::Str)
            }
            Tokens::Keyword(keyword @ (Keyword::Float | Keyword::Char)) => {
                Err(self.error(format!("`{keyword}` is reserved but not supported yet")))
            }
            _ => Err(self.error(format!("expected a type, found {}", self.found()))),
        }
    }

    fn parse_assignment_stmt(&mut self) -> PResult<Stmt> {
        self.traced("assignment", |parser| {
            let assign = parser.parse_assign_core()?;
            parser.expect(Tokens::Semi, "';'")?;
            Ok(assign)
        })
    }

    /// `IDENT assignOp expr`, with no trailing `;`.
    fn parse_assign_core(&mut self) -> PResult<Stmt> {
        self.traced("assign", |parser| {
            let token = parser.peek().clone();
            let name = match &token.kind {
                Tokens::Ident(name) => name.clone(),
                _ => {
                    return Err(parser.error(format!("expected a name, found {}", parser.found())));
                }
            };
            parser.advance();

            let op_token = parser.peek().clone();
            let op = match &op_token.kind {
                Tokens::Assign => AssignOp::Set,
                Tokens::PlusEq => AssignOp::Add,
                Tokens::MinusEq => AssignOp::Sub,
                Tokens::StarEq => AssignOp::Mul,
                Tokens::SlashEq => AssignOp::Div,
                Tokens::PercentEq => AssignOp::Rem,
                _ => {
                    return Err(parser.error(format!(
                        "expected an assignment operator, found {}",
                        parser.found()
                    )));
                }
            };
            parser.advance();

            let value = parser.parse_expr()?;
            Ok(Stmt::new(
                StmtKind::Assign { name, op, value },
                span_of(&token),
            ))
        })
    }

    fn parse_if(&mut self) -> PResult<Stmt> {
        self.traced("if", |parser| {
            let keyword = parser.expect_kw(Keyword::If, "`if`")?;
            let cond = parser.parse_expr()?;
            let then_block = parser.parse_block()?;

            let else_branch = if parser.at_kw(Keyword::Else) {
                parser.advance();
                if parser.at_kw(Keyword::If) {
                    Some(Box::new(parser.parse_if()?))
                } else if parser.at(&Tokens::LBrace) {
                    let block = parser.parse_block()?;
                    Some(Box::new(Stmt::new(
                        StmtKind::Block(block.clone()),
                        block.span,
                    )))
                } else {
                    return Err(parser.error(format!(
                        "expected `if` or `{{` after `else`, found {}",
                        parser.found()
                    )));
                }
            } else {
                None
            };

            Ok(Stmt::new(
                StmtKind::If {
                    cond,
                    then_block,
                    else_branch,
                },
                span_of(&keyword),
            ))
        })
    }

    fn parse_iterate(&mut self) -> PResult<Stmt> {
        self.traced("iterate", |parser| {
            let keyword = parser.expect_kw(Keyword::Iterate, "`Iterate`")?;
            parser.expect(Tokens::LParen, "'('")?;

            let init = if parser.at_kw(Keyword::U) {
                Box::new(parser.parse_decl_core()?)
            } else if parser.at_ident() {
                Box::new(parser.parse_assign_core()?)
            } else {
                return Err(parser.error(format!(
                    "expected a declaration or assignment in the Iterate header, found {}",
                    parser.found()
                )));
            };

            parser.expect(Tokens::Semi, "';'")?;
            let cond = parser.parse_expr()?;
            parser.expect(Tokens::Semi, "';'")?;
            let step = Box::new(parser.parse_assign_core()?);
            parser.expect(Tokens::RParen, "')'")?;
            let body = parser.parse_block()?;

            Ok(Stmt::new(
                StmtKind::Iterate {
                    init,
                    cond,
                    step,
                    body,
                },
                span_of(&keyword),
            ))
        })
    }

    fn parse_print(&mut self) -> PResult<Stmt> {
        self.traced("print", |parser| {
            let keyword = parser.expect_kw(Keyword::Print, "`print`")?;
            parser.expect(Tokens::LParen, "'('")?;
            let value = parser.parse_expr()?;
            parser.expect(Tokens::RParen, "')'")?;
            parser.expect(Tokens::Semi, "';'")?;
            Ok(Stmt::new(StmtKind::Print(value), span_of(&keyword)))
        })
    }

    fn parse_block(&mut self) -> PResult<Block> {
        self.traced("block", |parser| {
            let lbrace = parser.expect(Tokens::LBrace, "'{'")?;
            let mut stmts = Vec::new();
            while !parser.at(&Tokens::RBrace) {
                if parser.at(&Tokens::Eof) {
                    return Err(parser.error("expected '}', found end of input"));
                }
                stmts.push(parser.parse_statement()?);
            }
            parser.expect(Tokens::RBrace, "'}'")?;
            Ok(Block {
                stmts,
                span: span_of(&lbrace),
            })
        })
    }

    // ------------------------------------------------------------------
    // expressions
    // ------------------------------------------------------------------

    fn parse_expr(&mut self) -> PResult<Expr> {
        self.traced("expr", |parser| parser.parse_or())
    }

    fn parse_or(&mut self) -> PResult<Expr> {
        self.traced("or", |parser| {
            parser.parse_binary(Parser::parse_and, &[(Tokens::Or, BinOp::Or)])
        })
    }

    fn parse_and(&mut self) -> PResult<Expr> {
        self.traced("and", |parser| {
            parser.parse_binary(Parser::parse_equality, &[(Tokens::And, BinOp::And)])
        })
    }

    fn parse_equality(&mut self) -> PResult<Expr> {
        self.traced("equality", |parser| {
            parser.parse_binary(
                Parser::parse_comparison,
                &[(Tokens::Eq, BinOp::Eq), (Tokens::Ne, BinOp::Ne)],
            )
        })
    }

    fn parse_comparison(&mut self) -> PResult<Expr> {
        self.traced("comparison", |parser| {
            parser.parse_binary(
                Parser::parse_additive,
                &[
                    (Tokens::Lt, BinOp::Lt),
                    (Tokens::Le, BinOp::Le),
                    (Tokens::Gt, BinOp::Gt),
                    (Tokens::Ge, BinOp::Ge),
                ],
            )
        })
    }

    fn parse_additive(&mut self) -> PResult<Expr> {
        self.traced("additive", |parser| {
            parser.parse_binary(
                Parser::parse_term,
                &[(Tokens::Plus, BinOp::Add), (Tokens::Minus, BinOp::Sub)],
            )
        })
    }

    fn parse_term(&mut self) -> PResult<Expr> {
        self.traced("term", |parser| {
            parser.parse_binary(
                Parser::parse_unary,
                &[
                    (Tokens::Star, BinOp::Mul),
                    (Tokens::Slash, BinOp::Div),
                    (Tokens::Percent, BinOp::Rem),
                ],
            )
        })
    }

    /// Shared loop for every left-associative level. Folding to the left here
    /// is what turns `1 - 2 - 3` into `(1 - 2) - 3`.
    fn parse_binary(
        &mut self,
        next: fn(&mut Self) -> PResult<Expr>,
        operators: &[(Tokens, BinOp)],
    ) -> PResult<Expr> {
        let mut left = next(self)?;
        loop {
            let token = self.peek().clone();
            let Some(op) = operators
                .iter()
                .find(|(kind, _)| {
                    std::mem::discriminant(kind) == std::mem::discriminant(&token.kind)
                })
                .map(|(_, op)| *op)
            else {
                break;
            };
            self.advance();
            let right = next(self)?;
            left = Expr::binary(op, left, right, span_of(&token));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        self.traced("unary", |parser| {
            let token = parser.peek().clone();
            match &token.kind {
                Tokens::Not => {
                    parser.advance();
                    let operand = parser.parse_unary()?;
                    Ok(Expr::unary(UnOp::Not, operand, span_of(&token)))
                }
                Tokens::Minus => {
                    parser.advance();
                    let operand = parser.parse_unary()?;
                    Ok(Expr::unary(UnOp::Neg, operand, span_of(&token)))
                }
                _ => parser.parse_primary(),
            }
        })
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        self.traced("primary", |parser| {
            let token = parser.peek().clone();
            match &token.kind {
                Tokens::Int(value) => {
                    parser.advance();
                    Ok(Expr::int(*value, span_of(&token)))
                }
                Tokens::StringLit(value) => {
                    parser.advance();
                    Ok(Expr::string(value.clone(), span_of(&token)))
                }
                Tokens::Keyword(Keyword::True) => {
                    parser.advance();
                    Ok(Expr::bool(true, span_of(&token)))
                }
                Tokens::Keyword(Keyword::False) => {
                    parser.advance();
                    Ok(Expr::bool(false, span_of(&token)))
                }
                Tokens::Ident(name) => {
                    parser.advance();
                    Ok(Expr::ident(name.clone(), span_of(&token)))
                }
                Tokens::LParen => {
                    parser.advance();
                    let inner = parser.parse_expr()?;
                    parser.expect(Tokens::RParen, "')'")?;
                    // No parenthesis node: grouping is already the tree shape.
                    Ok(inner)
                }
                _ => Err(parser.error(format!("expected an expression, found {}", parser.found()))),
            }
        })
    }
}

pub fn parse_tokens(tokens: &[Token]) -> Result<Program, ParseError> {
    Parser::new(tokens, false).parse_program()
}

pub fn parse_tokens_traced(tokens: &[Token]) -> Result<Program, ParseError> {
    Parser::new(tokens, true).parse_program()
}
