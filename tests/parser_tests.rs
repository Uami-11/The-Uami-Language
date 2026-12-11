use uami::ast::Program;
use uami::grammar;
use uami::lexer;
use uami::parser::{self, ParseError};
use uami::pda;

fn parse(src: &str) -> Program {
    parse_result(src).unwrap_or_else(|err| panic!("parsing {src:?} failed: {err}"))
}

fn parse_result(src: &str) -> Result<Program, ParseError> {
    let lexed = lexer::tokenize(src).unwrap_or_else(|err| panic!("lexing {src:?} failed: {err}"));
    parser::parse_tokens(&lexed.tokens)
}

fn sexpr(src: &str) -> String {
    parse(src).sexpr()
}

fn parse_error(src: &str) -> ParseError {
    parse_result(src).unwrap_err()
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_eq!(
        sexpr("u y = 1 + 2 * 3;"),
        "(program (decl y _ (+ 1 (* 2 3))))"
    );
}

#[test]
fn subtraction_is_left_associative() {
    assert_eq!(
        sexpr("print(1 - 2 - 3);"),
        "(program (print (- (- 1 2) 3)))"
    );
}

#[test]
fn parentheses_regroup_without_a_node() {
    assert_eq!(
        sexpr("print((1 + 2) * 3);"),
        "(program (print (* (+ 1 2) 3)))"
    );
    assert_eq!(sexpr("print(((7)));"), "(program (print 7))");
}

#[test]
fn full_precedence_ladder() {
    assert_eq!(
        sexpr("print(1 + 2 < 3 && 4 != 5 || !false);"),
        "(program (print (|| (&& (< (+ 1 2) 3) (!= 4 5)) (! false))))"
    );
}

#[test]
fn all_declaration_forms() {
    assert_eq!(
        sexpr("u a = 5; u b am int; u c am int = 7;"),
        "(program (decl a _ 5) (decl b int _) (decl c int 7))"
    );
    assert_eq!(
        sexpr("u s am string = \"hi\";"),
        "(program (decl s string \"hi\"))"
    );
}

#[test]
fn all_assignment_operators() {
    assert_eq!(
        sexpr("x = 1; x += 2; x -= 3; x *= 4; x /= 5; x %= 6;"),
        "(program (assign = x 1) (assign += x 2) (assign -= x 3) \
         (assign *= x 4) (assign /= x 5) (assign %= x 6))"
    );
}

#[test]
fn unary_operators() {
    assert_eq!(
        sexpr("print(-5); print(!ok); print(-!x);"),
        "(program (print (neg 5)) (print (! ok)) (print (neg (! x))))"
    );
}

#[test]
fn if_else_if_else_chain() {
    let src = r#"
u n = 15;
if n % 15 == 0 {
    print("fizzbuzz");
} else if n % 3 == 0 {
    print("fizz");
} else {
    print("number");
}
"#;
    assert_eq!(
        sexpr(src),
        "(program (decl n _ 15) \
         (if (== (% n 15) 0) (block (print \"fizzbuzz\")) \
         (if (== (% n 3) 0) (block (print \"fizz\")) (block (print \"number\")))))"
    );
}

#[test]
fn iterate_sum_loop() {
    let src = "\
u total = 0;
Iterate (u i = 1; i <= 10; i += 1) {
    total += i;
}
print(total);
";
    assert_eq!(
        sexpr(src),
        "(program (decl total _ 0) \
         (iterate (decl i _ 1) (<= i 10) (assign += i 1) (block (assign += total i))) \
         (print total))"
    );
}

#[test]
fn iterate_initializer_may_be_an_assignment() {
    let src = "u i = 0; Iterate (i = 1; i <= 3; i += 1) { print(i); }";
    assert_eq!(
        sexpr(src),
        "(program (decl i _ 0) \
         (iterate (assign = i 1) (<= i 3) (assign += i 1) (block (print i))))"
    );
}

#[test]
fn nested_blocks_are_statements() {
    assert_eq!(
        sexpr("{ u x = 1; { u y = 2; } }"),
        "(program (block (decl x _ 1) (block (decl y _ 2))))"
    );
}

#[test]
fn syntax_errors_have_positions() {
    let err = parse_error("u x = 5");
    assert!(err.message.contains("expected ';'"), "{}", err.message);
    assert_eq!((err.line, err.col), (1, 8));

    let err = parse_error("{ u x = 1;");
    assert!(err.message.contains("expected '}'"), "{}", err.message);

    let err = parse_error("print(1));");
    assert!(err.message.contains("expected ';'"), "{}", err.message);

    let err = parse_error("u x am float;");
    assert!(err.message.contains("reserved"), "{}", err.message);

    let err = parse_error("1 + 2;");
    assert!(
        err.message.contains("expected a statement"),
        "{}",
        err.message
    );

    let err = parse_error("if x { } else u y = 1;");
    assert!(
        err.message.contains("expected `if` or `{`"),
        "{}",
        err.message
    );
}

#[test]
fn deep_nesting_parses() {
    let depth = 100;
    let src = format!("print({}1{});", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(sexpr(&src), "(program (print 1))");
}

#[test]
fn grammar_counts_match_the_document() {
    let full = grammar::full();
    assert_eq!(full.production_count(), 74);
    assert_eq!(full.variable_count(), 36);
    assert_eq!(full.terminal_count(), 39);

    let mini = grammar::mini();
    assert_eq!(mini.production_count(), 8);
    assert_eq!(mini.variable_count(), 5);
    assert_eq!(mini.terminal_count(), 5);
}

#[test]
fn full_grammar_is_ll1() {
    let full = grammar::full();
    let conflicts = full.ll1_conflicts();
    assert!(conflicts.is_empty(), "{conflicts:#?}");

    let follow = full.follow_sets();
    for terminal in [";", ")", "{"] {
        assert!(
            follow["Expr"].contains(terminal),
            "FOLLOW(Expr) is missing {terminal:?}: {:?}",
            follow["Expr"]
        );
    }
}

#[test]
fn bracket_pda_accepts_and_rejects() {
    let machine = pda::bracket_pda();
    let accepts = |text: &str| {
        let input: Vec<String> = text.split_whitespace().map(str::to_string).collect();
        machine.run(&input, 10_000).accepted
    };

    assert!(accepts("{ ( ) }"));
    assert!(accepts(""));
    assert!(!accepts("( { ) }"));
    assert!(!accepts("( ) )"));
    assert!(!accepts("( "));
}

#[test]
fn mini_expression_pda() {
    let machine = pda::pda_from_cfg(&grammar::mini());
    let accepts = |text: &str| {
        let input: Vec<String> = text.split_whitespace().map(str::to_string).collect();
        machine.run(&input, 100_000).accepted
    };

    assert!(accepts("n + n"));
    assert!(accepts("n * n + n"));
    assert!(!accepts("n +"));
}

#[test]
fn full_grammar_pda_accepts_a_declaration() {
    let machine = pda::pda_from_cfg(&grammar::full());
    let input: Vec<String> = ["u", "IDENT", "=", "INT", ";"]
        .iter()
        .map(|symbol| symbol.to_string())
        .collect();
    assert!(machine.run(&input, 200_000).accepted);

    let bad: Vec<String> = ["u", "IDENT", "=", ";"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(!machine.run(&bad, 200_000).accepted);
}

fn parser_and_pda_agree(src: &str) -> bool {
    let lexed = lexer::tokenize(src).expect("source should lex");
    let parser_ok = parser::parse_tokens(&lexed.tokens).is_ok();
    let terminals: Vec<String> = lexed
        .tokens
        .iter()
        .filter_map(|token| token.kind.terminal().map(str::to_string))
        .collect();
    let pda_ok = pda::pda_from_cfg(&grammar::full())
        .run(&terminals, 2_000_000)
        .accepted;
    assert_eq!(
        parser_ok, pda_ok,
        "parser and PDA disagree on {src:?}: parser={parser_ok} pda={pda_ok}"
    );
    parser_ok
}

#[test]
fn compare_accepts_valid_program() {
    let src = "\
u total = 0;
Iterate (u i = 1; i <= 10; i += 1) {
    total += i;
}
print(total);
";
    assert!(parser_and_pda_agree(src));
}

#[test]
fn compare_rejects_invalid_program() {
    assert!(!parser_and_pda_agree("u x = 5 print(x);"));
}
