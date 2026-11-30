use uami::dfa::{self, CharClass, State};
use uami::lexer::{TraceEvent, tokenize};
use uami::token::{Keyword, Tokens};

fn kinds(src: &str) -> Vec<Tokens> {
    tokenize(src)
        .unwrap_or_else(|err| panic!("lexing {src:?} failed: {err}"))
        .tokens
        .into_iter()
        .map(|token| token.kind)
        .collect()
}

fn described(src: &str) -> Vec<String> {
    tokenize(src)
        .unwrap_or_else(|err| panic!("lexing {src:?} failed: {err}"))
        .tokens
        .iter()
        .map(|token| token.describe())
        .collect()
}

#[test]
fn basic_program_tokens_and_positions() {
    let result = tokenize("u x = 5;").unwrap();
    let got: Vec<_> = result
        .tokens
        .iter()
        .map(|t| (t.kind.clone(), t.lexeme.clone(), t.line, t.col))
        .collect();
    assert_eq!(
        got,
        vec![
            (Tokens::Keyword(Keyword::U), "u".into(), 1, 1),
            (Tokens::Ident("x".into()), "x".into(), 1, 3),
            (Tokens::Assign, "=".into(), 1, 5),
            (Tokens::Int(5), "5".into(), 1, 7),
            (Tokens::Semi, ";".into(), 1, 8),
            (Tokens::Eof, "".into(), 1, 9),
        ]
    );
}

#[test]
fn maximal_munch_comparison() {
    assert_eq!(
        kinds("x<=10;"),
        vec![
            Tokens::Ident("x".into()),
            Tokens::Le,
            Tokens::Int(10),
            Tokens::Semi,
            Tokens::Eof,
        ]
    );
    assert_eq!(
        kinds("x<10;"),
        vec![
            Tokens::Ident("x".into()),
            Tokens::Lt,
            Tokens::Int(10),
            Tokens::Semi,
            Tokens::Eof,
        ]
    );
}

#[test]
fn operators_and_keyword_paths() {
    assert_eq!(
        described("u x am int;"),
        ["KW(u)", "IDENT(x)", "KW(am)", "KW(int)", "SEMI", "EOF"]
    );
    assert_eq!(
        described("a&&b||!c;"),
        [
            "IDENT(a)", "AND", "IDENT(b)", "OR", "NOT", "IDENT(c)", "SEMI", "EOF"
        ]
    );
    assert_eq!(
        described("3-5;"),
        ["INT(3)", "MINUS", "INT(5)", "SEMI", "EOF"]
    );
    assert_eq!(
        described("a/=2;"),
        ["IDENT(a)", "SLASHEQ", "INT(2)", "SEMI", "EOF"]
    );
    assert_eq!(
        described("a/2;"),
        ["IDENT(a)", "DIV", "INT(2)", "SEMI", "EOF"]
    );
}

#[test]
fn every_reserved_word_is_a_keyword() {
    let src = "u am if else Iterate print true false int bool string float char";
    let got = kinds(src);
    assert_eq!(got.len(), 14); // 13 keywords + EOF
    assert!(
        got.iter()
            .all(|k| matches!(k, Tokens::Keyword(_) | Tokens::Eof))
    );
    assert_eq!(
        described("Iterate iterate"),
        ["KW(Iterate)", "IDENT(iterate)", "EOF"]
    );
}

#[test]
fn strings_decode_escapes() {
    assert_eq!(
        kinds("\"hi\\n\""),
        vec![Tokens::StringLit("hi\n".into()), Tokens::Eof]
    );
    assert_eq!(
        kinds("\"a\\tb\\\"c\\\\d\""),
        vec![Tokens::StringLit("a\tb\"c\\d".into()), Tokens::Eof]
    );
    assert_eq!(described("\"\\n\""), ["STRING(\"\\n\")", "EOF"]);
}

#[test]
fn every_accepting_state_produces_its_token() {
    // 28 cases, one per accepting state.
    let cases: &[(&str, Tokens)] = &[
        ("abc", Tokens::Ident("abc".into())),
        ("5", Tokens::Int(5)),
        ("\"hi\"", Tokens::StringLit("hi".into())),
        ("(", Tokens::LParen),
        (")", Tokens::RParen),
        ("{", Tokens::LBrace),
        ("}", Tokens::RBrace),
        (";", Tokens::Semi),
        ("+", Tokens::Plus),
        ("-", Tokens::Minus),
        ("*", Tokens::Star),
        ("%", Tokens::Percent),
        ("<", Tokens::Lt),
        (">", Tokens::Gt),
        ("=", Tokens::Assign),
        ("!", Tokens::Not),
        ("+=", Tokens::PlusEq),
        ("-=", Tokens::MinusEq),
        ("*=", Tokens::StarEq),
        ("%=", Tokens::PercentEq),
        ("<=", Tokens::Le),
        (">=", Tokens::Ge),
        ("==", Tokens::Eq),
        ("!=", Tokens::Ne),
        ("/", Tokens::Slash),
        ("/=", Tokens::SlashEq),
        ("&&", Tokens::And),
        ("||", Tokens::Or),
    ];
    assert_eq!(cases.len(), 28);
    for (src, expected) in cases {
        assert_eq!(kinds(src), vec![expected.clone(), Tokens::Eof], "{src:?}");
    }
}

#[test]
fn full_program_token_stream() {
    let src = "\
u total = 0;
Iterate (u i = 1; i <= 10; i += 1) {
    total += i;
}
print(total);
";
    assert_eq!(
        described(src),
        [
            "KW(u)",
            "IDENT(total)",
            "ASSIGN",
            "INT(0)",
            "SEMI",
            "KW(Iterate)",
            "LPAREN",
            "KW(u)",
            "IDENT(i)",
            "ASSIGN",
            "INT(1)",
            "SEMI",
            "IDENT(i)",
            "LE",
            "INT(10)",
            "SEMI",
            "IDENT(i)",
            "PLUSEQ",
            "INT(1)",
            "RPAREN",
            "LBRACE",
            "IDENT(total)",
            "PLUSEQ",
            "IDENT(i)",
            "SEMI",
            "RBRACE",
            "KW(print)",
            "LPAREN",
            "IDENT(total)",
            "RPAREN",
            "SEMI",
            "EOF",
        ]
    );
}

#[test]
fn whitespace_and_comments_are_skipped() {
    assert_eq!(kinds(""), vec![Tokens::Eof]);
    assert_eq!(kinds(" \t\r\n \n"), vec![Tokens::Eof]);
    assert_eq!(kinds("5 // note\n"), vec![Tokens::Int(5), Tokens::Eof]);

    // Suggested resolution: a comment at EOF needs no trailing newline.
    assert_eq!(kinds("5//note"), vec![Tokens::Int(5), Tokens::Eof]);
    let result = tokenize("5//note").unwrap();
    let eof = result.tokens.last().unwrap();
    assert_eq!((eof.line, eof.col), (1, 8));

    let result = tokenize("5//note\n").unwrap();
    let eof = result.tokens.last().unwrap();
    assert_eq!((eof.line, eof.col), (2, 1));
}

#[test]
fn operator_at_end_of_input_is_not_an_error() {
    assert_eq!(
        kinds("x<"),
        vec![Tokens::Ident("x".into()), Tokens::Lt, Tokens::Eof]
    );
    assert_eq!(
        kinds("a/"),
        vec![Tokens::Ident("a".into()), Tokens::Slash, Tokens::Eof]
    );
    assert_eq!(kinds("!"), vec![Tokens::Not, Tokens::Eof]);
}

#[test]
fn lexical_errors() {
    let cases: &[(&str, &str)] = &[
        ("a&b", "lone '&'"),
        ("a|b", "lone '|'"),
        ("12abc", "cannot follow digits"),
        ("12_", "cannot follow digits"),
        ("_x", "unexpected character '_'"),
        ("\"abc", "unterminated string"),
        ("\"abc\n", "newline inside a string"),
        ("\"a\\q\"", "unknown escape sequence"),
        ("@", "unexpected character '@'"),
        ("#", "unexpected character '#'"),
        ("999999999999999999999999", "too large"),
    ];
    for (src, message) in cases {
        let err = tokenize(src).unwrap_err();
        assert!(
            err.message.contains(message),
            "{src:?}: expected {message:?}, got {:?}",
            err.message
        );
    }

    let err = tokenize("12abc").unwrap_err();
    assert_eq!((err.line, err.col), (1, 3));
    let err = tokenize("_x").unwrap_err();
    assert_eq!((err.line, err.col), (1, 1));
}

#[test]
fn trace_shows_maximal_munch() {
    let result = tokenize("x<=10").unwrap();
    let steps: Vec<_> = result
        .trace
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Step { ch, from, to, .. } => Some((*ch, *from, *to)),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            ('x', State::S, State::Ident),
            ('<', State::Ident, State::Dead),
            ('<', State::S, State::Lt),
            ('=', State::Lt, State::Le),
            ('1', State::Le, State::Dead),
            ('1', State::S, State::Int),
            ('0', State::Int, State::Int),
        ]
    );

    let emits: Vec<_> = result
        .trace
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Emit { token } => Some(token.describe()),
            _ => None,
        })
        .collect();
    assert_eq!(emits, ["IDENT(x)", "LE", "INT(10)"]);
    assert!(matches!(result.trace.last(), Some(TraceEvent::Eof { .. })));
}

#[test]
fn alphabet_and_transition_function_are_total() {
    assert_eq!(State::ALL.len(), 36);
    assert_eq!(CharClass::ALL.len(), 26);
    assert_eq!(
        State::ALL.iter().filter(|s| dfa::accepting(**s)).count(),
        28
    );

    for state in State::ALL {
        for class in CharClass::ALL {
            let _ = dfa::step(state, class); // always returns a State
        }
    }
}

#[test]
fn escapes_are_letters_everywhere_except_str_esc() {
    assert_eq!(dfa::classify('n'), CharClass::N);
    assert_eq!(dfa::classify('t'), CharClass::T);
    assert!(CharClass::N.is_letter() && CharClass::T.is_letter());
    assert_eq!(dfa::step(State::S, CharClass::N), State::Ident);
    assert_eq!(dfa::step(State::StrEsc, CharClass::N), State::StrBody);
    assert_eq!(dfa::step(State::StrEsc, CharClass::Letter), State::Err);
}

#[test]
fn dot_is_generated_from_the_transition_table() {
    let dot = dfa::to_dot();
    assert!(dot.starts_with("digraph uami_dfa {"));
    for state in State::ALL {
        assert!(
            dot.contains(&format!("{} [shape=", state.name())),
            "missing node {}",
            state.name()
        );
    }
    assert!(dot.contains("IDENT -> DEAD"));
    assert!(dot.contains("LT -> LE"));
    assert!(dot.contains("STR_BODY -> STR_ESC"));
}
