use uami::ast::{walk_exprs, BinOp, Type};
use uami::checker::{self, binary_type, unary_type};
use uami::lexer;
use uami::parser;

fn check_src(src: &str) -> Result<Vec<String>, uami::checker::TypeError> {
    let lexed = lexer::tokenize(src).unwrap_or_else(|err| panic!("lexing {src:?} failed: {err}"));
    let mut program =
        parser::parse_tokens(&lexed.tokens).unwrap_or_else(|err| panic!("parsing {src:?} failed: {err}"));
    let table = checker::check(&mut program)?;

    // Every expression should be typed after a successful check.
    let mut count = 0usize;
    walk_exprs(&program, |expr| {
        assert!(expr.ty.is_some(), "untyped expression at {:?}", expr.span);
        count += 1;
    });
    assert!(count > 0 || src.trim().is_empty());

    Ok(table
        .symbols()
        .iter()
        .map(|s| format!("{}:{}", s.name, s.ty.as_str()))
        .collect())
}

fn err(src: &str) -> uami::checker::TypeError {
    check_src(src).unwrap_err()
}

#[test]
fn valid_programs() {
    let cases = [
        ("u x = 1 && 2;", vec!["x:bool"]),
        ("u s = \"a\" + \"b\";", vec!["s:string"]),
        ("u s = \"a\"; s += \"b\";", vec!["s:string"]),
        ("u b = \"a\" == \"b\";", vec!["b:bool"]),
        ("u b = true == false;", vec!["b:bool"]),
        ("u n = 5; if n { print(n); }", vec!["n:int"]),
        ("u x am int; x = 3;", vec!["x:int"]),
        ("if true { u y = 5; } print(y);", vec!["y:int"]),
        (
            "Iterate (u i = 0; i < 3; i += 1) { } print(i);",
            vec!["i:int"],
        ),
        (
            "u a = 1; Iterate (a = 0; a < 3; a += 1) { }",
            vec!["a:int"],
        ),
        ("u b = !5;", vec!["b:bool"]),
        ("u x am string = \"hi\";", vec!["x:string"]),
    ];

    for (src, expected) in cases {
        let got = check_src(src).unwrap_or_else(|e| panic!("expected ok for {src:?}, got {e}"));
        let expected: Vec<String> = expected.into_iter().map(str::to_string).collect();
        assert_eq!(got, expected, "symbols mismatch for {src:?}");
    }
}

#[test]
fn type_errors() {
    let cases: &[(&str, usize, usize, &str)] = &[
        ("u x = 1 + \"a\";", 1, 9, "cannot apply + to int and string"),
        ("print(\"a\" < \"b\");", 1, 11, "< needs int operands"),
        (
            "u x = 5; x = \"hi\";",
            1,
            14,
            "cannot assign string to x of type int",
        ),
        ("u x = 5; u x = 6;", 1, 10, "x is already declared"),
        ("print(y);", 1, 7, "y is not declared"),
        ("y = 1;", 1, 1, "y is not declared"),
        ("print(y); u y = 1;", 1, 7, "y is not declared"),
        ("u s = \"a\"; if s { }", 1, 15, "condition must be int or bool"),
        (
            "u b = true + 1;",
            1,
            12,
            "cannot apply + to bool and int",
        ),
        (
            "u x = 5; x -= \"a\";",
            1,
            15,
            "cannot apply -= to int and string",
        ),
        ("u s = \"a\"; s -= \"b\";", 1, 17, "-= needs int operands"),
        (
            "u x am int = \"hi\";",
            1,
            14,
            "cannot initialize x of type int with string",
        ),
        ("u x = !\"a\";", 1, 7, "! needs int or bool"),
        ("u x = -\"a\";", 1, 7, "- needs an int"),
        (
            "print(1 == \"a\");",
            1,
            9,
            "cannot compare int and string",
        ),
        ("u x am int; u x am string;", 1, 13, "x is already declared"),
        (
            "u x = 1 && \"a\";",
            1,
            9,
            "&& needs int or bool",
        ),
        (
            "Iterate (u i = 0; \"x\"; i += 1) { }",
            1,
            19,
            "condition must be int or bool",
        ),
    ];

    for (src, line, col, msg) in cases {
        let e = err(src);
        assert_eq!((e.span.line, e.span.col), (*line, *col), "span mismatch for {src:?}: {e}");
        assert_eq!(e.msg, *msg, "message mismatch for {src:?}");
    }
}

#[test]
fn binary_type_table() {
    use BinOp::*;
    use Type::*;
    let all = [Int, Bool, Str];
    let ops = [Add, Sub, Mul, Div, Rem, Lt, Le, Gt, Ge, Eq, Ne, And, Or];

    for op in ops {
        for l in all {
            for r in all {
                let got = binary_type(op, l, r);
                let expected = match (op, l, r) {
                    (Add, Int, Int) => Some(Int),
                    (Add, Str, Str) => Some(Str),
                    (Sub | Mul | Div | Rem, Int, Int) => Some(Int),
                    (Lt | Le | Gt | Ge, Int, Int) => Some(Bool),
                    (Eq | Ne, a, b) if a == b => Some(Bool),
                    (And | Or, a, b) if a != Str && b != Str => Some(Bool),
                    _ => None,
                };
                assert_eq!(
                    got, expected,
                    "mismatch for op={:?} left={:?} right={:?}",
                    op, l, r
                );
            }
        }
    }
}

#[test]
fn unary_type_table() {
    use Type::*;
    assert_eq!(unary_type(uami::ast::UnOp::Not, Int), Some(Bool));
    assert_eq!(unary_type(uami::ast::UnOp::Not, Bool), Some(Bool));
    assert_eq!(unary_type(uami::ast::UnOp::Not, Str), None);
    assert_eq!(unary_type(uami::ast::UnOp::Neg, Int), Some(Int));
    assert_eq!(unary_type(uami::ast::UnOp::Neg, Bool), None);
    assert_eq!(unary_type(uami::ast::UnOp::Neg, Str), None);
}

#[test]
fn every_expr_is_typed_after_check() {
    let src = "u x = 1 + 2 * 3; if x < 10 { print(x); }";
    let lexed = lexer::tokenize(src).unwrap();
    let mut program = parser::parse_tokens(&lexed.tokens).unwrap();
    checker::check(&mut program).unwrap();
    let mut n = 0;
    walk_exprs(&program, |expr| {
        assert!(expr.ty.is_some());
        n += 1;
    });
    assert!(n > 0);
}
