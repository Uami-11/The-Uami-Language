//! AST -> bytecode compiler. Assumes the program has already been type-checked.

use std::rc::Rc;

use crate::ast::{AssignOp, BinOp, Block, Expr, ExprKind, Program, Span, Stmt, StmtKind, Type, UnOp};
use crate::bytecode::{Chunk, Instr};
use crate::checker::SymbolTable;

pub fn compile(program: &Program, symbols: &SymbolTable) -> Chunk {
    let mut c = Compiler {
        chunk: Chunk::new(),
        symbols,
    };
    c.compile_block_stmts(&program.stmts);
    c.emit(Instr::Halt, Span { line: 0, col: 0 });
    c.chunk
}

struct Compiler<'a> {
    chunk: Chunk,
    symbols: &'a SymbolTable,
}

impl<'a> Compiler<'a> {
    fn emit(&mut self, instr: Instr, span: Span) -> usize {
        self.chunk.code.push(instr);
        self.chunk.spans.push(span);
        self.chunk.code.len() - 1
    }

    fn patch(&mut self, at: usize) {
        let target = self.chunk.code.len();
        match &mut self.chunk.code[at] {
            Instr::Jump(t) | Instr::JumpIfFalse(t) => *t = target,
            other => panic!("patch called on non-jump instruction: {other:?}"),
        }
    }

    fn intern_string(&mut self, value: &str) -> usize {
        if let Some((i, _)) = self
            .chunk
            .consts
            .iter()
            .enumerate()
            .find(|(_, s)| s.as_ref() == value)
        {
            return i;
        }
        self.chunk.consts.push(Rc::<str>::from(value));
        self.chunk.consts.len() - 1
    }

    fn compile_block_stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.compile_stmt(stmt);
        }
    }

    fn compile_block(&mut self, block: &Block) {
        self.compile_block_stmts(&block.stmts);
    }

    fn compile_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Decl { name, declared, init } => {
                let slot = self
                    .symbols
                    .slot(name)
                    .unwrap_or_else(|| panic!("undeclared name in compiler: {name}"));
                if let Some(expr) = init {
                    self.compile_expr(expr);
                } else {
                    match declared.unwrap_or(Type::Int) {
                        Type::Int | Type::Bool => {
                            self.emit(Instr::PushInt(0), stmt.span);
                        }
                        Type::Str => {
                            let k = self.intern_string("");
                            self.emit(Instr::PushStr(k), stmt.span);
                        }
                    }
                }
                self.emit(Instr::Store(slot), stmt.span);
            }

            StmtKind::Assign { name, op, value } => {
                let slot = self
                    .symbols
                    .slot(name)
                    .unwrap_or_else(|| panic!("undeclared name in compiler: {name}"));
                match op {
                    AssignOp::Set => {
                        self.compile_expr(value);
                    }
                    AssignOp::Add | AssignOp::Sub | AssignOp::Mul | AssignOp::Div | AssignOp::Rem => {
                        self.emit(Instr::Load(slot), stmt.span);
                        self.compile_expr(value);
                        let var_ty = self.symbols.lookup(name).map(|s| s.ty).unwrap_or(Type::Int);
                        let instr = match op {
                            AssignOp::Add if var_ty == Type::Str => Instr::Concat,
                            AssignOp::Add => Instr::Add,
                            AssignOp::Sub => Instr::Sub,
                            AssignOp::Mul => Instr::Mul,
                            AssignOp::Div => Instr::Div,
                            AssignOp::Rem => Instr::Rem,
                            AssignOp::Set => unreachable!(),
                        };
                        self.emit(instr, value.span);
                    }
                }
                self.emit(Instr::Store(slot), stmt.span);
            }

            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.compile_expr(cond);
                let jump_false = self.emit(Instr::JumpIfFalse(usize::MAX), cond.span);
                self.compile_block(then_block);
                if let Some(else_branch) = else_branch {
                    let jump_end = self.emit(Instr::Jump(usize::MAX), stmt.span);
                    self.patch(jump_false);
                    self.compile_stmt(else_branch);
                    self.patch(jump_end);
                } else {
                    self.patch(jump_false);
                }
            }

            StmtKind::Iterate { init, cond, step, body } => {
                self.compile_stmt(init);
                let loop_start = self.chunk.code.len();
                self.compile_expr(cond);
                let jump_end = self.emit(Instr::JumpIfFalse(usize::MAX), cond.span);
                self.compile_block(body);
                self.compile_stmt(step);
                self.emit(Instr::Jump(loop_start), step.span);
                self.patch(jump_end);
            }

            StmtKind::Print(expr) => {
                let ty = expr.ty.unwrap_or(Type::Int);
                self.compile_expr(expr);
                let instr = match ty {
                    Type::Int => Instr::PrintInt,
                    Type::Bool => Instr::PrintBool,
                    Type::Str => Instr::PrintStr,
                };
                self.emit(instr, stmt.span);
            }

            StmtKind::Block(block) => self.compile_block(block),
        }
    }

    fn compile_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Int(n) => {
                self.emit(Instr::PushInt(*n), expr.span);
            }
            ExprKind::Str(s) => {
                let k = self.intern_string(s);
                self.emit(Instr::PushStr(k), expr.span);
            }
            ExprKind::Bool(b) => {
                self.emit(Instr::PushInt(if *b { 1 } else { 0 }), expr.span);
            }
            ExprKind::Ident(name) => {
                let slot = self
                    .symbols
                    .slot(name)
                    .unwrap_or_else(|| panic!("undeclared name in compiler: {name}"));
                self.emit(Instr::Load(slot), expr.span);
            }
            ExprKind::Unary { op, operand } => {
                self.compile_expr(operand);
                let instr = match op {
                    UnOp::Neg => Instr::Neg,
                    UnOp::Not => Instr::Not,
                };
                self.emit(instr, expr.span);
            }
            ExprKind::Binary { op, left, right } => match op {
                BinOp::And => self.compile_and(left, right, expr.span),
                BinOp::Or => self.compile_or(left, right, expr.span),
                _ => {
                    self.compile_expr(left);
                    self.compile_expr(right);
                    let instr = self.binary_instr(*op, left.ty, right.ty);
                    self.emit(instr, expr.span);
                }
            },
        }
    }

    fn compile_and(&mut self, left: &Expr, right: &Expr, span: Span) {
        // left; if false -> 0 else (right != 0)
        self.compile_expr(left);
        let jump_false = self.emit(Instr::JumpIfFalse(usize::MAX), span);
        self.compile_expr(right);
        self.emit(Instr::PushInt(0), span);
        self.emit(Instr::Ne, span); // bool normalize
        let jump_end = self.emit(Instr::Jump(usize::MAX), span);
        self.patch(jump_false);
        self.emit(Instr::PushInt(0), span);
        self.patch(jump_end);
    }

    fn compile_or(&mut self, left: &Expr, right: &Expr, span: Span) {
        // left; if false -> eval right else 1
        self.compile_expr(left);
        let jump_right = self.emit(Instr::JumpIfFalse(usize::MAX), span);
        self.emit(Instr::PushInt(1), span);
        let jump_end = self.emit(Instr::Jump(usize::MAX), span);
        self.patch(jump_right);
        self.compile_expr(right);
        self.emit(Instr::PushInt(0), span);
        self.emit(Instr::Ne, span); // bool normalize
        self.patch(jump_end);
    }

    fn binary_instr(&self, op: BinOp, left_ty: Option<Type>, _right_ty: Option<Type>) -> Instr {
        match op {
            BinOp::Add => {
                if left_ty == Some(Type::Str) {
                    Instr::Concat
                } else {
                    Instr::Add
                }
            }
            BinOp::Sub => Instr::Sub,
            BinOp::Mul => Instr::Mul,
            BinOp::Div => Instr::Div,
            BinOp::Rem => Instr::Rem,
            BinOp::Lt => Instr::Lt,
            BinOp::Le => Instr::Le,
            BinOp::Gt => Instr::Gt,
            BinOp::Ge => Instr::Ge,
            BinOp::Eq => {
                if left_ty == Some(Type::Str) {
                    Instr::EqS
                } else {
                    Instr::Eq
                }
            }
            BinOp::Ne => {
                if left_ty == Some(Type::Str) {
                    Instr::NeS
                } else {
                    Instr::Ne
                }
            }
            BinOp::And | BinOp::Or => unreachable!("handled separately"),
        }
    }
}
