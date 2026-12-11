use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use uami::lexer::TraceEvent;
use uami::token::LexError;
use uami::{dfa, grammar, lexer, parser, pda};

fn print_help() {
    println!("usage: uami [MODE] [file.uami]");
    println!();
    println!("lexer:");
    println!("  --tokens       print the token stream (default)");
    println!("  --trace        print every DFA step, skip, emit and restart");
    println!("  --dot          print the generated Graphviz DFA");
    println!();
    println!("parser:");
    println!("  --ast          print the indented AST");
    println!("  --parse-trace  print rule enter/exit with call-stack depth");
    println!("  --compare      parser verdict vs. full-grammar PDA verdict");
    println!();
    println!("PDA simulator:");
    println!("  --pda bracket \"{{ ( ) }}\"   hand-written bracket matcher");
    println!("  --pda mini \"n + n\"        miniature expression PDA");
    println!("  --pda full [file]         full grammar PDA over lexed tokens");
    println!();
    println!("with no file, source is read from stdin");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut mode = "tokens".to_string();
    let mut path: Option<String> = None;
    let mut pda_machine: Option<String> = None;
    let mut pda_input: Option<String> = None;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--tokens" | "--trace" | "--dot" | "--ast" | "--parse-trace" | "--compare" => {
                mode = args[index].trim_start_matches('-').to_string();
            }
            "--pda" => {
                index += 1;
                match args.get(index).map(String::as_str) {
                    Some("full") => {
                        pda_machine = Some("full".to_string());
                        if let Some(file) = args.get(index + 1) {
                            path = Some(file.clone());
                            index += 1;
                        }
                    }
                    Some(machine @ ("bracket" | "mini")) => {
                        pda_machine = Some(machine.to_string());
                        pda_input = Some(args[index + 1..].join(" "));
                        index = args.len();
                    }
                    _ => {
                        eprintln!("--pda needs a machine: bracket, mini, or full");
                        return ExitCode::FAILURE;
                    }
                }
                mode = "pda".to_string();
            }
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
        index += 1;
    }

    if mode == "dot" {
        print!("{}", dfa::to_dot());
        return ExitCode::SUCCESS;
    }

    if mode == "pda" {
        return run_pda(
            pda_machine.as_deref().unwrap_or("bracket"),
            pda_input.as_deref(),
            path.as_deref(),
        );
    }

    let source = match read_source(path.as_deref()) {
        Ok(source) => source,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    match mode.as_str() {
        "tokens" | "trace" => run_lexer(&mode, &source),
        "ast" | "parse-trace" => run_parser(&mode, &source),
        "compare" => run_compare(&source),
        _ => {
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn read_source(path: Option<&str>) -> Result<String, String> {
    match path {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|err| format!("cannot read {path}: {err}"))
        }
        None => {
            let mut source = String::new();
            io::stdin()
                .read_to_string(&mut source)
                .map_err(|err| format!("cannot read stdin: {err}"))?;
            Ok(source)
        }
    }
}

fn run_lexer(mode: &str, source: &str) -> ExitCode {
    match lexer::tokenize(source) {
        Ok(result) => {
            if mode == "trace" {
                print_trace(&result.trace);
            } else {
                for token in &result.tokens {
                    println!("{:>4}:{:<3} {}", token.line, token.col, token.describe());
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => lex_failure(&err, source),
    }
}

fn run_parser(mode: &str, source: &str) -> ExitCode {
    let lexed = match lexer::tokenize(source) {
        Ok(result) => result,
        Err(err) => return lex_failure(&err, source),
    };

    let trace = mode == "parse-trace";
    match parser::Parser::new(&lexed.tokens, trace).parse_program() {
        Ok(program) => {
            print!("{}", program.pretty());
            ExitCode::SUCCESS
        }
        Err(err) => {
            print_caret(&err.message, err.line, err.col, source);
            ExitCode::FAILURE
        }
    }
}

fn run_compare(source: &str) -> ExitCode {
    let lexed = match lexer::tokenize(source) {
        Ok(result) => result,
        Err(err) => return lex_failure(&err, source),
    };

    let terminals: Vec<String> = lexed
        .tokens
        .iter()
        .filter_map(|token| token.kind.terminal().map(str::to_string))
        .collect();

    let parsed = parser::parse_tokens(&lexed.tokens);
    let machine = pda::pda_from_cfg(&grammar::full());
    let run = machine.run(&terminals, 2_000_000);
    let parser_ok = parsed.is_ok();

    println!("parser: {}", if parser_ok { "accept" } else { "reject" });
    if let Err(err) = &parsed {
        println!("        {}", err.message);
    }
    println!("pda:    {}", if run.accepted { "accept" } else { "reject" });

    let matched = parser_ok == run.accepted;
    println!("match:  {}", if matched { "yes" } else { "NO" });
    if matched {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_pda(machine: &str, input: Option<&str>, path: Option<&str>) -> ExitCode {
    let (machine, symbols) = match machine {
        "bracket" => (pda::bracket_pda(), split_symbols(input.unwrap_or_default())),
        "mini" => (
            pda::pda_from_cfg(&grammar::mini()),
            split_symbols(input.unwrap_or_default()),
        ),
        "full" => {
            let source = match read_source(path) {
                Ok(source) => source,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::FAILURE;
                }
            };
            let lexed = match lexer::tokenize(&source) {
                Ok(result) => result,
                Err(err) => return lex_failure(&err, &source),
            };
            let symbols: Vec<String> = lexed
                .tokens
                .iter()
                .filter_map(|token| token.kind.terminal().map(str::to_string))
                .collect();
            (pda::pda_from_cfg(&grammar::full()), symbols)
        }
        other => {
            eprintln!("unknown PDA machine: {other}");
            return ExitCode::FAILURE;
        }
    };

    let result = machine.run(&symbols, 2_000_000);
    print!("{}", machine.trace_table(&symbols, &result));
    if result.accepted {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn split_symbols(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

fn lex_failure(err: &LexError, source: &str) -> ExitCode {
    print_caret(&err.message, err.line, err.col, source);
    ExitCode::FAILURE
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

fn print_caret(message: &str, line: usize, col: usize, source: &str) {
    let line_text = source.lines().nth(line.saturating_sub(1)).unwrap_or("");
    let display: String = line_text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect();
    let pad = " ".repeat(col.saturating_sub(1));

    eprintln!("error: {message}");
    eprintln!("  --> {line}:{col}");
    eprintln!("   |");
    eprintln!("{line} | {display}");
    eprintln!("   | {pad}^");
}
