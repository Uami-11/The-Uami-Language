//! Bytecode instruction set and runtime value/container types.

use std::rc::Rc;

use crate::ast::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instr {
    PushInt(i64),
    PushStr(usize),
    Load(usize),
    Store(usize),

    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,

    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    EqS,
    NeS,

    Not,
    Concat,

    Jump(usize),
    JumpIfFalse(usize),

    PrintInt,
    PrintBool,
    PrintStr,
    Halt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Str(Rc<str>),
}

impl Value {
    pub fn as_int(&self) -> i64 {
        match self {
            Value::Int(n) => *n,
            Value::Str(_) => unreachable!("expected int value"),
        }
    }

    pub fn as_str(&self) -> &Rc<str> {
        match self {
            Value::Str(s) => s,
            Value::Int(_) => unreachable!("expected string value"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub code: Vec<Instr>,
    pub consts: Vec<Rc<str>>,
    pub spans: Vec<Span>,
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            consts: Vec::new(),
            spans: Vec::new(),
        }
    }
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}
