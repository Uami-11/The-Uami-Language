//! Bytecode disassembler.

use std::fmt::Write as _;

use crate::bytecode::{Chunk, Instr};
use crate::checker::SymbolTable;

pub fn disassemble(chunk: &Chunk, symbols: &SymbolTable) -> String {
    let mut out = String::new();
    for (i, instr) in chunk.code.iter().enumerate() {
        let span = chunk.spans.get(i);
        let span_text = span
            .map(|s| format!("{}:{}", s.line, s.col))
            .unwrap_or_else(|| "-:-".to_string());
        let instr_text = format_instr(instr, chunk, symbols);
        let _ = writeln!(out, "{i:>4}  {instr_text:<24} ; {span_text}");
    }
    out
}

fn format_instr(instr: &Instr, chunk: &Chunk, symbols: &SymbolTable) -> String {
    match instr {
        Instr::PushInt(n) => format!("PushInt {n}"),
        Instr::PushStr(k) => {
            let value = chunk
                .consts
                .get(*k)
                .map(|s| s.as_ref())
                .unwrap_or("<bad-const>");
            format!("PushStr {k} ({value:?})")
        }
        Instr::Load(slot) => format!("Load {slot} ({})", slot_name(symbols, *slot)),
        Instr::Store(slot) => format!("Store {slot} ({})", slot_name(symbols, *slot)),
        Instr::Add => "Add".to_string(),
        Instr::Sub => "Sub".to_string(),
        Instr::Mul => "Mul".to_string(),
        Instr::Div => "Div".to_string(),
        Instr::Rem => "Rem".to_string(),
        Instr::Neg => "Neg".to_string(),
        Instr::Lt => "Lt".to_string(),
        Instr::Le => "Le".to_string(),
        Instr::Gt => "Gt".to_string(),
        Instr::Ge => "Ge".to_string(),
        Instr::Eq => "Eq".to_string(),
        Instr::Ne => "Ne".to_string(),
        Instr::EqS => "EqS".to_string(),
        Instr::NeS => "NeS".to_string(),
        Instr::Not => "Not".to_string(),
        Instr::Concat => "Concat".to_string(),
        Instr::Jump(t) => format!("Jump {t}"),
        Instr::JumpIfFalse(t) => format!("JumpIfFalse {t}"),
        Instr::PrintInt => "PrintInt".to_string(),
        Instr::PrintBool => "PrintBool".to_string(),
        Instr::PrintStr => "PrintStr".to_string(),
        Instr::Halt => "Halt".to_string(),
    }
}

fn slot_name(symbols: &SymbolTable, slot: usize) -> &str {
    symbols
        .symbols()
        .get(slot)
        .map(|s| s.name.as_str())
        .unwrap_or("?")
}
