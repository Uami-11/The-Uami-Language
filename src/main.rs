use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use uami::ast::Span;
use uami::lexer::TraceEvent;
use uami::token::LexError;
use uami::{checker, compiler, dfa, disasm, grammar, lexer, parser, pda, tm, vm};

fn print_help() {
    println!("usage: uami [command/mode] [file.uami] [options]");
    println!();
    println!("run/build:");
    println!("  run FILE          lex, parse, check, compile, run (default for .uami file)");
    println!("  --check           type-check only");
    println!("  --bytecode        print disassembled bytecode");
    println!("  --trace-vm        run and print a VM trace");
    println!("  --max-steps N     cap VM steps (useful for infinite loops)");
    println!();
    println!("lexer:");
    println!("  --tokens          print the token stream");
    println!("  --trace           print every DFA step, skip, emit and restart");
    println!("  --dot             print the generated Graphviz DFA");
    println!();
    println!("parser:");
    println!("  --ast             print the indented AST");
    println!("  --parse-trace     print rule enter/exit with call-stack depth");
    println!("  --compare         parser verdict vs. full-grammar PDA verdict");
    println!();
    println!("PDA simulator:");
    println!("  --pda bracket \"{{ ( ) }}\"   hand-written bracket matcher");
    println!("  --pda mini \"n + n\"        miniature expression PDA");
    println!("  --pda full [file]         full grammar PDA over lexed tokens");
    println!();
    println!("Turing machine:");
    println!("  --tm increment \"01011\"    run binary-increment TM and print config trace");
    println!();
    println!("with no file, source is read from stdin");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut mode = "run".to_string();
    let mut path: Option<String> = None;
    let mut pda_machine: Option<String> = None;
    let mut pda_input: Option<String> = None;
    let mut tm_machine: Option<String> = None;
    let mut tm_input: Option<String> = None;
    let mut max_steps: Option<usize> = None;
    let mut saw_mode = false;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "run" => {
                mode = "run".to_string();
                saw_mode = true;
                if let Some(file) = args.get(index + 1) {
                    if !file.starts_with("--") {
                        path = Some(file.clone());
                        index += 1;
                    }
                }
            }
            "--tokens" | "--trace" | "--dot" | "--ast" | "--parse-trace" | "--compare"
            | "--check" | "--bytecode" | "--trace-vm" | "--run" => {
                mode = args[index].trim_start_matches('-').to_string();
                if mode == "run" {
                    // keep as run
                }
                saw_mode = true;
            }
            "--max-steps" => {
                index += 1;
                let Some(v) = args.get(index) else {
                    eprintln!("--max-steps needs a number");
                    return ExitCode::from(1);
                };
                match v.parse::<usize>() {
                    Ok(n) => max_steps = Some(n),
                    Err(_) => {
                        eprintln!("--max-steps needs a non-negative integer");
                        return ExitCode::from(1);
                    }
                }
            }
            "--pda" => {
                index += 1;
                match args.get(index).map(String::as_str) {
                    Some("full") => {
                        pda_machine = Some("full".to_string());
                        if let Some(file) = args.get(index + 1) {
                            if !file.starts_with("--") {
                                path = Some(file.clone());
                                index += 1;
                            }
                        }
                    }
                    Some(machine @ ("bracket" | "mini")) => {
                        pda_machine = Some(machine.to_string());
                        pda_input = Some(args[index + 1..].join(" "));
                        index = args.len();
                    }
                    _ => {
                        eprintln!("--pda needs a machine: bracket, mini, or full");
                        return ExitCode::from(1);
                    }
                }
                mode = "pda".to_string();
                saw_mode = true;
            }
            "--tm" => {
                index += 1;
                let machine = args.get(index).cloned();
                match machine.as_deref() {
                    Some("increment") => {
                        tm_machine = Some("increment".to_string());
                        tm_input = Some(args[index + 1..].join(" "));
                        index = args.len();
                    }
                    _ => {
                        eprintln!("--tm needs a machine: increment");
                        return ExitCode::from(1);
                    }
                }
                mode = "tm".to_string();
                saw_mode = true;
            }
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            other if other.starts_with("--") => {
                eprintln!("unknown option: {other}");
                print_help();
                return ExitCode::from(1);
            }
            other => {
                path = Some(other.to_string());
            }
        }
        index += 1;
    }

    // If no explicit mode was given but a file was, default to run.
    if !saw_mode && path.is_some() {
        mode = "run".to_string();
    }
    // If nothing given at all, keep old default of tokens? but help is nicer; keep tokens for stdin.
    if !saw_mode && path.is_none() {
        // preserve old behavior: read stdin and show tokens
        mode = "tokens".to_string();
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

    if mode == "tm" {
        return run_tm(
            tm_machine.as_deref().unwrap_or("increment"),
            tm_input.as_deref().unwrap_or(""),
        );
    }

    let source = match read_source(path.as_deref()) {
        Ok(source) => source,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(1);
        }
    };
    let file = path.as_deref().unwrap_or("<stdin>");

    match mode.as_str() {
        "tokens" | "trace" => run_lexer(&mode, &source, file),
        "ast" | "parse-trace" => run_parser(&mode, &source, file),
        "compare" => run_compare(&source, file),
        "check" => run_check(&source, file),
        "bytecode" => run_bytecode(&source, file),
        "trace-vm" => run_vm(&source, file, max_steps, true),
        "run" => run_vm(&source, file, max_steps, false),
        _ => {
            print_help();
            ExitCode::from(1)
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

fn print_diag(stage: &str, message: &str, span: Span, source: &str, file: &str) {
    eprintln!("error[{stage}]: {message}");
    eprintln!(" --> {file}:{}:{}", span.line, span.col);
    let line = source.lines().nth(span.line.saturating_sub(1)).unwrap_or("");
    let line_no = span.line.to_string();
    let pad = " ".repeat(line_no.len());
    eprintln!("{pad} |");
    eprintln!("{line_no} | {line}");
    let caret_pad = " ".repeat(span.col.saturating_sub(1));
    eprintln!("{pad} | {caret_pad}^");
}

fn lex_failure(err: &LexError, source: &str, file: &str) -> ExitCode {
    print_diag(
        "lex",
        &err.message,
        Span {
            line: err.line,
            col: err.col,
        },
        source,
        file,
    );
    ExitCode::from(1)
}

fn parse_failure(err: &parser::ParseError, source: &str, file: &str) -> ExitCode {
    print_diag(
        "parse",
        &err.message,
        Span {
            line: err.line,
            col: err.col,
        },
        source,
        file,
    );
    ExitCode::from(1)
}

fn check_failure(err: &checker::TypeError, source: &str, file: &str) -> ExitCode {
    print_diag("type", &err.msg, err.span, source, file);
    ExitCode::from(1)
}

fn run_lexer(mode: &str, source: &str, file: &str) -> ExitCode {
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
        Err(err) => lex_failure(&err, source, file),
    }
}

fn run_parser(mode: &str, source: &str, file: &str) -> ExitCode {
    let lexed = match lexer::tokenize(source) {
        Ok(result) => result,
        Err(err) => return lex_failure(&err, source, file),
    };

    let trace = mode == "parse-trace";
    match parser::Parser::new(&lexed.tokens, trace).parse_program() {
        Ok(program) => {
            print!("{}", program.pretty());
            ExitCode::SUCCESS
        }
        Err(err) => parse_failure(&err, source, file),
    }
}

fn run_compare(source: &str, file: &str) -> ExitCode {
    let lexed = match lexer::tokenize(source) {
        Ok(result) => result,
        Err(err) => return lex_failure(&err, source, file),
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
        ExitCode::from(1)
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
                    return ExitCode::from(1);
                }
            };
            let lexed = match lexer::tokenize(&source) {
                Ok(result) => result,
                Err(err) => return lex_failure(&err, &source, path.unwrap_or("<stdin>")),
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
            return ExitCode::from(1);
        }
    };

    let result = machine.run(&symbols, 2_000_000);
    print!("{}", machine.trace_table(&symbols, &result));
    if result.accepted {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn run_tm(machine_name: &str, input: &str) -> ExitCode {
    let Some(machine) = tm::get_machine(machine_name) else {
        eprintln!("unknown TM machine: {machine_name}");
        return ExitCode::from(1);
    };
    let result = machine.run(input, 10_000);
    print!("{}", tm::trace_table(&machine, input, &result));
    if result.accepted {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn compile_pipeline(
    source: &str,
    file: &str,
) -> Result<(uami::ast::Program, checker::SymbolTable, uami::bytecode::Chunk), ExitCode> {
    let lexed = lexer::tokenize(source).map_err(|e| lex_failure(&e, source, file))?;
    let mut program = parser::parse_tokens(&lexed.tokens).map_err(|e| parse_failure(&e, source, file))?;
    let symbols = checker::check(&mut program).map_err(|e| check_failure(&e, source, file))?;
    let chunk = compiler::compile(&program, &symbols);
    Ok((program, symbols, chunk))
}

fn run_check(source: &str, file: &str) -> ExitCode {
    match compile_pipeline(source, file) {
        Ok((_program, symbols, _chunk)) => {
            println!("ok");
            for sym in symbols.symbols() {
                println!("{}: {}", sym.name, sym.ty.as_str());
            }
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

fn run_bytecode(source: &str, file: &str) -> ExitCode {
    match compile_pipeline(source, file) {
        Ok((_program, symbols, chunk)) => {
            print!("{}", disasm::disassemble(&chunk, &symbols));
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

fn run_vm(source: &str, file: &str, max_steps: Option<usize>, trace: bool) -> ExitCode {
    let (_program, symbols, chunk) = match compile_pipeline(source, file) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let mut out = io::stdout();
    let opts = vm::VmOptions { max_steps, trace };
    match vm::run(&chunk, &symbols, &opts, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            print_diag("runtime", &err.msg, err.span, source, file);
            ExitCode::from(2)
        }
    }
}

fn split_symbols(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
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
            TraceEvent::Restart { index, ch } => {
                println!("RESTART at [{index}] with {ch:?}")
            }
            TraceEvent::Eof { token } => {
                println!("EOF at {}:{}", token.line, token.col);
                let _ = token;
            }
        }
    }
}
