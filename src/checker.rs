//! Type checker. Fills `Expr.ty` slots and builds a flat symbol table.

use std::collections::HashMap;

use crate::ast::{AssignOp, BinOp, Block, Expr, ExprKind, Program, Span, Stmt, StmtKind, Type, UnOp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub ty: Type,
    pub declared_at: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolTable {
    symbols: Vec<Symbol>,
    index: HashMap<String, usize>,
}

impl SymbolTable {
    pub fn new() -> Self {
        Self {
            symbols: Vec::new(),
            index: HashMap::new(),
        }
    }

    /// Declares a name. On duplicate, returns the earlier declaration span.
    pub fn declare(&mut self, name: String, ty: Type, span: Span) -> Result<usize, Span> {
        if let Some(&slot) = self.index.get(&name) {
            return Err(self.symbols[slot].declared_at);
        }
        let slot = self.symbols.len();
        self.index.insert(name.clone(), slot);
        self.symbols.push(Symbol {
            name,
            ty,
            declared_at: span,
        });
        Ok(slot)
    }

    pub fn lookup(&self, name: &str) -> Option<&Symbol> {
        self.index.get(name).map(|&slot| &self.symbols[slot])
    }

    pub fn slot(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    pub fn symbols(&self) -> &[Symbol] {
        &self.symbols
    }

    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }
}

impl Default for SymbolTable {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub msg: String,
    pub span: Span,
}

impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at line {}, column {}", self.msg, self.span.line, self.span.col)
    }
}

impl std::error::Error for TypeError {}

pub fn check(program: &mut Program) -> Result<SymbolTable, TypeError> {
    let mut checker = Checker {
        symbols: SymbolTable::new(),
    };
    checker.check_block_like(&mut program.stmts)?;
    Ok(checker.symbols)
}

struct Checker {
    symbols: SymbolTable,
}

impl Checker {
    fn check_block_like(&mut self, stmts: &mut [Stmt]) -> Result<(), TypeError> {
        for stmt in stmts {
            self.check_stmt(stmt)?;
        }
        Ok(())
    }

    fn check_block(&mut self, block: &mut Block) -> Result<(), TypeError> {
        self.check_block_like(&mut block.stmts)
    }

    fn check_stmt(&mut self, stmt: &mut Stmt) -> Result<(), TypeError> {
        match &mut stmt.kind {
            StmtKind::Decl {
                name,
                declared,
                init,
            } => {
                // Check initializer before declaring the name, so `u x = x + 1;` fails.
                let init_ty = match init {
                    Some(expr) => Some(self.check_expr(expr)?),
                    None => None,
                };

                let ty = match (*declared, init_ty) {
                    (Some(declared_ty), Some(init_ty)) => {
                        if declared_ty != init_ty {
                            let expr_span = init.as_ref().unwrap().span;
                            return Err(TypeError {
                                msg: format!(
                                    "cannot initialize {} of type {} with {}",
                                    name,
                                    declared_ty.as_str(),
                                    init_ty.as_str()
                                ),
                                span: expr_span,
                            });
                        }
                        declared_ty
                    }
                    (Some(declared_ty), None) => declared_ty,
                    (None, Some(init_ty)) => init_ty,
                    (None, None) => {
                        // Parser currently does not produce this form, but keep it explicit.
                        return Err(TypeError {
                            msg: format!("declaration of {} needs a type or initializer", name),
                            span: stmt.span,
                        });
                    }
                };

                if let Err(_earlier) = self.symbols.declare(name.clone(), ty, stmt.span) {
                    return Err(TypeError {
                        msg: format!("{} is already declared", name),
                        span: stmt.span,
                    });
                }
                Ok(())
            }
            StmtKind::Assign { name, op, value } => {
                let var_ty = self
                    .symbols
                    .lookup(name)
                    .ok_or_else(|| TypeError {
                        msg: format!("{} is not declared", name),
                        span: stmt.span,
                    })?
                    .ty;
                let value_ty = self.check_expr(value)?;
                let value_span = value.span;

                match op {
                    AssignOp::Set => {
                        if var_ty != value_ty {
                            return Err(TypeError {
                                msg: format!(
                                    "cannot assign {} to {} of type {}",
                                    value_ty.as_str(),
                                    name,
                                    var_ty.as_str()
                                ),
                                span: value_span,
                            });
                        }
                    }
                    compound => {
                        let bin_op = match compound {
                            AssignOp::Add => BinOp::Add,
                            AssignOp::Sub => BinOp::Sub,
                            AssignOp::Mul => BinOp::Mul,
                            AssignOp::Div => BinOp::Div,
                            AssignOp::Rem => BinOp::Rem,
                            AssignOp::Set => unreachable!(),
                        };
                        match binary_type(bin_op, var_ty, value_ty) {
                            Some(result_ty) if result_ty == var_ty => {}
                            _ => {
                                let msg = match bin_op {
                                    BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                                        if var_ty == value_ty =>
                                    {
                                        format!("{} needs int operands", compound.as_str())
                                    }
                                    _ => format!(
                                        "cannot apply {} to {} and {}",
                                        compound.as_str(),
                                        var_ty.as_str(),
                                        value_ty.as_str()
                                    ),
                                };
                                return Err(TypeError { msg, span: value_span });
                            }
                        }
                    }
                }
                Ok(())
            }
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                let cond_ty = self.check_expr(cond)?;
                if !is_condition_type(cond_ty) {
                    return Err(TypeError {
                        msg: "condition must be int or bool".to_string(),
                        span: cond.span,
                    });
                }
                self.check_block(then_block)?;
                if let Some(else_branch) = else_branch {
                    self.check_stmt(else_branch)?;
                }
                Ok(())
            }
            StmtKind::Iterate {
                init,
                cond,
                step,
                body,
            } => {
                self.check_stmt(init)?;
                let cond_ty = self.check_expr(cond)?;
                if !is_condition_type(cond_ty) {
                    return Err(TypeError {
                        msg: "condition must be int or bool".to_string(),
                        span: cond.span,
                    });
                }
                self.check_stmt(step)?;
                self.check_block(body)?;
                Ok(())
            }
            StmtKind::Print(expr) => {
                self.check_expr(expr)?;
                Ok(())
            }
            StmtKind::Block(block) => self.check_block(block),
        }
    }

    fn check_expr(&mut self, expr: &mut Expr) -> Result<Type, TypeError> {
        let span = expr.span;
        let ty = match &mut expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::Str(_) => Type::Str,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::Ident(name) => {
                let sym = self.symbols.lookup(name).ok_or_else(|| TypeError {
                    msg: format!("{} is not declared", name),
                    span,
                })?;
                sym.ty
            }
            ExprKind::Unary { op, operand } => {
                let operand_ty = self.check_expr(operand)?;
                unary_type(*op, operand_ty).ok_or_else(|| TypeError {
                    msg: format!(
                        "{} needs {}",
                        op_symbol(*op),
                        unary_expected(*op)
                    ),
                    span,
                })?
            }
            ExprKind::Binary { op, left, right } => {
                let left_ty = self.check_expr(left)?;
                let right_ty = self.check_expr(right)?;
                binary_type(*op, left_ty, right_ty).ok_or_else(|| TypeError {
                    msg: binary_error_message(*op, left_ty, right_ty),
                    span,
                })?
            }
        };
        expr.ty = Some(ty);
        Ok(ty)
    }
}

fn is_condition_type(ty: Type) -> bool {
    matches!(ty, Type::Int | Type::Bool)
}

fn op_symbol(op: UnOp) -> &'static str {
    match op {
        UnOp::Not => "!",
        UnOp::Neg => "-",
    }
}

fn unary_expected(op: UnOp) -> &'static str {
    match op {
        UnOp::Not => "int or bool",
        UnOp::Neg => "an int",
    }
}

pub fn unary_type(op: UnOp, t: Type) -> Option<Type> {
    match (op, t) {
        (UnOp::Not, Type::Int | Type::Bool) => Some(Type::Bool),
        (UnOp::Neg, Type::Int) => Some(Type::Int),
        _ => None,
    }
}

pub fn binary_type(op: BinOp, l: Type, r: Type) -> Option<Type> {
    use BinOp::*;
    use Type::*;
    match (op, l, r) {
        (Add, Int, Int) => Some(Int),
        (Add, Str, Str) => Some(Str),
        (Sub | Mul | Div | Rem, Int, Int) => Some(Int),
        (Lt | Le | Gt | Ge, Int, Int) => Some(Bool),
        (Eq | Ne, a, b) if a == b => Some(Bool),
        (And | Or, a, b) if a != Str && b != Str => Some(Bool),
        _ => None,
    }
}

fn binary_error_message(op: BinOp, l: Type, r: Type) -> String {
    use BinOp::*;
    match op {
        Lt | Le | Gt | Ge => format!("{} needs int operands", op.as_str()),
        And | Or => format!("{} needs int or bool", op.as_str()),
        Eq | Ne => format!("cannot compare {} and {}", l.as_str(), r.as_str()),
        Add | Sub | Mul | Div | Rem => {
            format!("cannot apply {} to {} and {}", op.as_str(), l.as_str(), r.as_str())
        }
    }
}
