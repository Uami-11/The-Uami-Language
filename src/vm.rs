//! Bytecode VM.

use std::fmt::Write as _;
use std::io::Write;

use crate::ast::{Span, Type};
use crate::bytecode::{Chunk, Instr, Value};
use crate::checker::SymbolTable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    pub msg: String,
    pub span: Span,
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} at line {}, column {}",
            self.msg, self.span.line, self.span.col
        )
    }
}

impl std::error::Error for RuntimeError {}

#[derive(Debug, Clone, Default)]
pub struct VmOptions {
    pub max_steps: Option<usize>,
    pub trace: bool,
}

pub fn run(
    chunk: &Chunk,
    symbols: &SymbolTable,
    opt: &VmOptions,
    out: &mut dyn Write,
) -> Result<(), RuntimeError> {
    let mut slots: Vec<Value> = symbols
        .symbols()
        .iter()
        .map(|s| match s.ty {
            Type::Int | Type::Bool => Value::Int(0),
            Type::Str => Value::Str("".into()),
        })
        .collect();

    let mut stack: Vec<Value> = Vec::new();
    let mut ip: usize = 0;
    let mut steps: usize = 0;

    loop {
        if ip >= chunk.code.len() {
            return Err(RuntimeError {
                msg: "instruction pointer out of range".to_string(),
                span: Span { line: 0, col: 0 },
            });
        }

        if let Some(max) = opt.max_steps {
            if steps >= max {
                let span = chunk.spans.get(ip).copied().unwrap_or(Span { line: 0, col: 0 });
                return Err(RuntimeError {
                    msg: "step limit reached".to_string(),
                    span,
                });
            }
        }

        let instr = chunk.code[ip].clone();
        let span = chunk.spans.get(ip).copied().unwrap_or(Span { line: 0, col: 0 });

        if opt.trace {
            let mut line = String::new();
            let _ = write!(line, "{steps:>5}  {ip:>4}  {:<18}", format_instr_short(&instr));
            let _ = write!(line, " stack={}", format_stack(&stack));
            let _ = write!(line, " slots={}", format_slots(&slots, symbols));
            let _ = writeln!(out, "{line}");
        }

        ip += 1;
        steps += 1;

        match instr {
            Instr::PushInt(n) => stack.push(Value::Int(n)),
            Instr::PushStr(k) => {
                let s = chunk.consts.get(k).cloned().ok_or_else(|| RuntimeError {
                    msg: "bad string constant index".to_string(),
                    span,
                })?;
                stack.push(Value::Str(s));
            }
            Instr::Load(slot) => {
                let v = slots.get(slot).cloned().ok_or_else(|| RuntimeError {
                    msg: "bad slot".to_string(),
                    span,
                })?;
                stack.push(v);
            }
            Instr::Store(slot) => {
                let v = pop(&mut stack, span)?;
                if let Some(cell) = slots.get_mut(slot) {
                    *cell = v;
                } else {
                    return Err(RuntimeError {
                        msg: "bad slot".to_string(),
                        span,
                    });
                }
            }

            Instr::Add => bin_int(&mut stack, span, |a, b| a.checked_add(b))?,
            Instr::Sub => bin_int(&mut stack, span, |a, b| a.checked_sub(b))?,
            Instr::Mul => bin_int(&mut stack, span, |a, b| a.checked_mul(b))?,
            Instr::Div => {
                let b = pop_int(&mut stack, span)?;
                let a = pop_int(&mut stack, span)?;
                if b == 0 {
                    return Err(RuntimeError {
                        msg: "division by zero".to_string(),
                        span,
                    });
                }
                let r = a.checked_div(b).ok_or_else(|| RuntimeError {
                    msg: "integer overflow".to_string(),
                    span,
                })?;
                stack.push(Value::Int(r));
            }
            Instr::Rem => {
                let b = pop_int(&mut stack, span)?;
                let a = pop_int(&mut stack, span)?;
                if b == 0 {
                    return Err(RuntimeError {
                        msg: "division by zero".to_string(),
                        span,
                    });
                }
                let r = a.checked_rem(b).ok_or_else(|| RuntimeError {
                    msg: "integer overflow".to_string(),
                    span,
                })?;
                stack.push(Value::Int(r));
            }
            Instr::Neg => {
                let a = pop_int(&mut stack, span)?;
                let r = a.checked_neg().ok_or_else(|| RuntimeError {
                    msg: "integer overflow".to_string(),
                    span,
                })?;
                stack.push(Value::Int(r));
            }

            Instr::Lt => cmp_int(&mut stack, span, |a, b| a < b)?,
            Instr::Le => cmp_int(&mut stack, span, |a, b| a <= b)?,
            Instr::Gt => cmp_int(&mut stack, span, |a, b| a > b)?,
            Instr::Ge => cmp_int(&mut stack, span, |a, b| a >= b)?,
            Instr::Eq => cmp_int(&mut stack, span, |a, b| a == b)?,
            Instr::Ne => cmp_int(&mut stack, span, |a, b| a != b)?,
            Instr::EqS => {
                let b = pop_str(&mut stack, span)?;
                let a = pop_str(&mut stack, span)?;
                stack.push(Value::Int(if a.as_ref() == b.as_ref() { 1 } else { 0 }));
            }
            Instr::NeS => {
                let b = pop_str(&mut stack, span)?;
                let a = pop_str(&mut stack, span)?;
                stack.push(Value::Int(if a.as_ref() != b.as_ref() { 1 } else { 0 }));
            }

            Instr::Not => {
                let a = pop_int(&mut stack, span)?;
                stack.push(Value::Int(if a == 0 { 1 } else { 0 }));
            }
            Instr::Concat => {
                let b = pop_str(&mut stack, span)?;
                let a = pop_str(&mut stack, span)?;
                let mut s = String::with_capacity(a.len() + b.len());
                s.push_str(&a);
                s.push_str(&b);
                stack.push(Value::Str(s.into()));
            }

            Instr::Jump(target) => {
                ip = target;
            }
            Instr::JumpIfFalse(target) => {
                let c = pop_int(&mut stack, span)?;
                if c == 0 {
                    ip = target;
                }
            }

            Instr::PrintInt => {
                let v = pop_int(&mut stack, span)?;
                writeln!(out, "{v}").map_err(|e| RuntimeError {
                    msg: format!("output error: {e}"),
                    span,
                })?;
            }
            Instr::PrintBool => {
                let v = pop_int(&mut stack, span)?;
                let text = if v == 0 { "false" } else { "true" };
                writeln!(out, "{text}").map_err(|e| RuntimeError {
                    msg: format!("output error: {e}"),
                    span,
                })?;
            }
            Instr::PrintStr => {
                let v = pop_str(&mut stack, span)?;
                writeln!(out, "{v}").map_err(|e| RuntimeError {
                    msg: format!("output error: {e}"),
                    span,
                })?;
            }
            Instr::Halt => return Ok(()),
        }
    }
}

fn pop(stack: &mut Vec<Value>, span: Span) -> Result<Value, RuntimeError> {
    stack.pop().ok_or(RuntimeError {
        msg: "stack underflow".to_string(),
        span,
    })
}

fn pop_int(stack: &mut Vec<Value>, span: Span) -> Result<i64, RuntimeError> {
    match pop(stack, span)? {
        Value::Int(n) => Ok(n),
        Value::Str(_) => Err(RuntimeError {
            msg: "internal type error: expected int".to_string(),
            span,
        }),
    }
}

fn pop_str(stack: &mut Vec<Value>, span: Span) -> Result<std::rc::Rc<str>, RuntimeError> {
    match pop(stack, span)? {
        Value::Str(s) => Ok(s),
        Value::Int(_) => Err(RuntimeError {
            msg: "internal type error: expected string".to_string(),
            span,
        }),
    }
}

fn bin_int(
    stack: &mut Vec<Value>,
    span: Span,
    f: impl FnOnce(i64, i64) -> Option<i64>,
) -> Result<(), RuntimeError> {
    let b = pop_int(stack, span)?;
    let a = pop_int(stack, span)?;
    let r = f(a, b).ok_or_else(|| RuntimeError {
        msg: "integer overflow".to_string(),
        span,
    })?;
    stack.push(Value::Int(r));
    Ok(())
}

fn cmp_int(
    stack: &mut Vec<Value>,
    span: Span,
    f: impl FnOnce(i64, i64) -> bool,
) -> Result<(), RuntimeError> {
    let b = pop_int(stack, span)?;
    let a = pop_int(stack, span)?;
    stack.push(Value::Int(if f(a, b) { 1 } else { 0 }));
    Ok(())
}

fn format_instr_short(instr: &Instr) -> String {
    match instr {
        Instr::PushInt(n) => format!("PushInt {n}"),
        Instr::PushStr(k) => format!("PushStr {k}"),
        Instr::Load(s) => format!("Load {s}"),
        Instr::Store(s) => format!("Store {s}"),
        Instr::Jump(t) => format!("Jump {t}"),
        Instr::JumpIfFalse(t) => format!("JumpIfFalse {t}"),
        other => format!("{other:?}"),
    }
}

fn format_stack(stack: &[Value]) -> String {
    let mut s = String::from("[");
    for (i, v) in stack.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        match v {
            Value::Int(n) => {
                let _ = write!(s, "{n}");
            }
            Value::Str(vs) => {
                let _ = write!(s, "{:?}", vs.as_ref());
            }
        }
    }
    s.push(']');
    s
}

fn format_slots(slots: &[Value], symbols: &SymbolTable) -> String {
    let mut s = String::from("[");
    for (i, v) in slots.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let name = symbols
            .symbols()
            .get(i)
            .map(|sym| sym.name.as_str())
            .unwrap_or("?");
        match v {
            Value::Int(n) => {
                let _ = write!(s, "{name}={n}");
            }
            Value::Str(vs) => {
                let _ = write!(s, "{name}={:?}", vs.as_ref());
            }
        }
    }
    s.push(']');
    s
}
