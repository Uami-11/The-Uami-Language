use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use uami::dfa;
use uami::lexer::{self, TraceEvent};
use uami::token::LexError;

fn print_help() {
    println!("usage: uami [--tokens | --trace | --dot] [file.uami]");
    println!("  --tokens  print the token stream (default)");
    println!("  --trace   print every DFA step, skip, emit and restart");
    println!("  --dot     print the generated Graphviz DFA");
    println!("with no file, source is read from stdin");
}

fn main() -> ExitCode {
    let mut mode = "--tokens".to_string();
    let mut path: Option<String> = None;

    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--tokens" | "--trace" | "--dot" => mode = arg,
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            other if other.starts_with("--") => {
                eprintln!("unknown option: {other}");
                print_help();
                return ExitCode::FAILURE;
            }
            other => path = Some(other.to_string()),
        }
    }

    if mode == "--dot" {
        print!("{}", dfa::to_dot());
        return ExitCode::SUCCESS;
    }

    let source = match path {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(err) => {
                eprintln!("cannot read {path}: {err}");
                return ExitCode::FAILURE;
            }
        },
        None => {
            let mut source = String::new();
            if let Err(err) = io::stdin().read_to_string(&mut source) {
                eprintln!("cannot read stdin: {err}");
                return ExitCode::FAILURE;
            }
            source
        }
    };

    match lexer::tokenize(&source) {
        Ok(result) => {
            if mode == "--trace" {
                print_trace(&result.trace);
            } else {
                for token in &result.tokens {
                    println!("{:>4}:{:<3} {}", token.line, token.col, token.describe());
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            print_error(&err, &source);
            ExitCode::FAILURE
        }
    }
}

fn print_trace(trace: &[TraceEvent]) {
    for event in trace {
        match event {
            TraceEvent::Step {
                index,
                ch,
                from,
                to,
                line,
                col,
            } => println!(
                "STEP [{index:>3}] {line}:{col} {ch:?}: {} -> {}",
                from.name(),
                to.name()
            ),
            TraceEvent::Skip { index, ch } => println!("SKIP [{index:>3}] {ch:?}"),
            TraceEvent::Emit { token } => {
                println!("EMIT {} at {}:{}", token.describe(), token.line, token.col)
            }
            TraceEvent::Restart { index, ch } => match ch {
                Some(ch) => println!("RESTART at [{index}] on {ch:?}"),
                None => println!("RESTART at [{index}] (end of input)"),
            },
            TraceEvent::Eof { token } => {
                println!("EOF at {}:{}", token.line, token.col)
            }
        }
    }
}

fn print_error(err: &LexError, source: &str) {
    let line_text = source.lines().nth(err.line.saturating_sub(1)).unwrap_or("");
    let display: String = line_text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect();
    let pad = " ".repeat(err.col.saturating_sub(1));

    eprintln!("error: {}", err.message);
    eprintln!("  --> {}:{}", err.line, err.col);
    eprintln!("   |");
    eprintln!("{} | {}", err.line, display);
    eprintln!("   | {pad}^");
}
