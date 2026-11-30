//! The DFA itself. This file is meant to be readable next to the state diagram:
//! `State` lists every state, `CharClass` every input class, and `step` is the
//! total transition function δ. No driver logic and no keyword lookup live here.

use crate::token::{Keyword, Tokens};

/// The 36 states of M = (Q, Σ, δ, S, F).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    // Start
    S,

    // Names and numbers
    Ident,
    Int,

    // Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    Semi,

    // Operator prefixes
    Plus,
    Minus,
    Star,
    Percent,
    Lt,
    Gt,
    Assign,
    Bang,

    // Two-character operators
    PlusEq,
    MinusEq,
    StarEq,
    PercentEq,
    Le,
    Ge,
    Eq,
    Ne,

    // Slash family
    Slash,
    SlashEq,
    Comment,

    // Logical operators
    Amp,
    Pipe,
    And,
    Or,

    // Strings
    StrBody,
    StrEsc,
    StrEnd,

    // Sinks
    Dead,
    Err,
}

impl State {
    pub const ALL: [State; 36] = [
        State::S,
        State::Ident,
        State::Int,
        State::LParen,
        State::RParen,
        State::LBrace,
        State::RBrace,
        State::Semi,
        State::Plus,
        State::Minus,
        State::Star,
        State::Percent,
        State::Lt,
        State::Gt,
        State::Assign,
        State::Bang,
        State::PlusEq,
        State::MinusEq,
        State::StarEq,
        State::PercentEq,
        State::Le,
        State::Ge,
        State::Eq,
        State::Ne,
        State::Slash,
        State::SlashEq,
        State::Comment,
        State::Amp,
        State::Pipe,
        State::And,
        State::Or,
        State::StrBody,
        State::StrEsc,
        State::StrEnd,
        State::Dead,
        State::Err,
    ];

    pub fn name(self) -> &'static str {
        match self {
            State::S => "S",
            State::Ident => "IDENT",
            State::Int => "INT",
            State::LParen => "LPAREN",
            State::RParen => "RPAREN",
            State::LBrace => "LBRACE",
            State::RBrace => "RBRACE",
            State::Semi => "SEMI",
            State::Plus => "PLUS",
            State::Minus => "MINUS",
            State::Star => "STAR",
            State::Percent => "PERCENT",
            State::Lt => "LT",
            State::Gt => "GT",
            State::Assign => "ASSIGN",
            State::Bang => "BANG",
            State::PlusEq => "PLUSEQ",
            State::MinusEq => "MINUSEQ",
            State::StarEq => "STAREQ",
            State::PercentEq => "PERCENTEQ",
            State::Le => "LE",
            State::Ge => "GE",
            State::Eq => "EQ",
            State::Ne => "NE",
            State::Slash => "SLASH",
            State::SlashEq => "SLASHEQ",
            State::Comment => "COMMENT",
            State::Amp => "AMP",
            State::Pipe => "PIPE",
            State::And => "AND",
            State::Or => "OR",
            State::StrBody => "STR_BODY",
            State::StrEsc => "STR_ESC",
            State::StrEnd => "STR_END",
            State::Dead => "DEAD",
            State::Err => "ERR",
        }
    }
}

/// Input alphabet, grouped into classes so `step` stays a table rather than a
/// wall of character literals.
///
/// `N` and `T` are split out of `Letter` because `STR_ESC` needs distinct edges
/// for exactly those two escapes. Everywhere else they count as letters via
/// `is_letter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharClass {
    Letter,
    N,
    T,
    Digit,
    Underscore,
    Quote,
    Backslash,
    Newline,
    Space,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Semi,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Lt,
    Gt,
    Assign,
    Bang,
    Amp,
    Pipe,
    Other,
}

impl CharClass {
    pub const ALL: [CharClass; 26] = [
        CharClass::Letter,
        CharClass::N,
        CharClass::T,
        CharClass::Digit,
        CharClass::Underscore,
        CharClass::Quote,
        CharClass::Backslash,
        CharClass::Newline,
        CharClass::Space,
        CharClass::LParen,
        CharClass::RParen,
        CharClass::LBrace,
        CharClass::RBrace,
        CharClass::Semi,
        CharClass::Plus,
        CharClass::Minus,
        CharClass::Star,
        CharClass::Slash,
        CharClass::Percent,
        CharClass::Lt,
        CharClass::Gt,
        CharClass::Assign,
        CharClass::Bang,
        CharClass::Amp,
        CharClass::Pipe,
        CharClass::Other,
    ];

    pub fn is_letter(self) -> bool {
        matches!(self, CharClass::Letter | CharClass::N | CharClass::T)
    }

    /// A concrete character for `--dot` edge labels.
    pub fn representative(self) -> char {
        match self {
            CharClass::Letter => 'a',
            CharClass::N => 'n',
            CharClass::T => 't',
            CharClass::Digit => '0',
            CharClass::Underscore => '_',
            CharClass::Quote => '"',
            CharClass::Backslash => '\\',
            CharClass::Newline => '\n',
            CharClass::Space => ' ',
            CharClass::LParen => '(',
            CharClass::RParen => ')',
            CharClass::LBrace => '{',
            CharClass::RBrace => '}',
            CharClass::Semi => ';',
            CharClass::Plus => '+',
            CharClass::Minus => '-',
            CharClass::Star => '*',
            CharClass::Slash => '/',
            CharClass::Percent => '%',
            CharClass::Lt => '<',
            CharClass::Gt => '>',
            CharClass::Assign => '=',
            CharClass::Bang => '!',
            CharClass::Amp => '&',
            CharClass::Pipe => '|',
            CharClass::Other => '@',
        }
    }

    /// Human-readable label; escaped when written into Graphviz output.
    pub fn label(self) -> &'static str {
        match self {
            CharClass::Letter => "letter",
            CharClass::N => "n",
            CharClass::T => "t",
            CharClass::Digit => "digit",
            CharClass::Underscore => "_",
            CharClass::Quote => "\"",
            CharClass::Backslash => "\\",
            CharClass::Newline => "LF",
            CharClass::Space => "space",
            CharClass::LParen => "(",
            CharClass::RParen => ")",
            CharClass::LBrace => "{",
            CharClass::RBrace => "}",
            CharClass::Semi => ";",
            CharClass::Plus => "+",
            CharClass::Minus => "-",
            CharClass::Star => "*",
            CharClass::Slash => "/",
            CharClass::Percent => "%",
            CharClass::Lt => "<",
            CharClass::Gt => ">",
            CharClass::Assign => "=",
            CharClass::Bang => "!",
            CharClass::Amp => "&",
            CharClass::Pipe => "|",
            CharClass::Other => "other",
        }
    }
}

pub fn classify(c: char) -> CharClass {
    use CharClass as C;
    match c {
        'n' => C::N,
        't' => C::T,
        'a'..='z' | 'A'..='Z' => C::Letter,
        '0'..='9' => C::Digit,
        '_' => C::Underscore,
        '"' => C::Quote,
        '\\' => C::Backslash,
        '\n' => C::Newline,
        ' ' | '\t' | '\r' => C::Space,
        '(' => C::LParen,
        ')' => C::RParen,
        '{' => C::LBrace,
        '}' => C::RBrace,
        ';' => C::Semi,
        '+' => C::Plus,
        '-' => C::Minus,
        '*' => C::Star,
        '/' => C::Slash,
        '%' => C::Percent,
        '<' => C::Lt,
        '>' => C::Gt,
        '=' => C::Assign,
        '!' => C::Bang,
        '&' => C::Amp,
        '|' => C::Pipe,
        _ => C::Other,
    }
}

/// δ: Q × Σ → Q. Total: every pair has an answer, missing edges go to DEAD
/// (token is finished) or ERR (malformed input).
pub fn step(state: State, class: CharClass) -> State {
    use CharClass as C;
    use State as Q;

    match state {
        Q::S => match class {
            c if c.is_letter() => Q::Ident,
            C::Digit => Q::Int,
            C::Quote => Q::StrBody,
            C::LParen => Q::LParen,
            C::RParen => Q::RParen,
            C::LBrace => Q::LBrace,
            C::RBrace => Q::RBrace,
            C::Semi => Q::Semi,
            C::Plus => Q::Plus,
            C::Minus => Q::Minus,
            C::Star => Q::Star,
            C::Percent => Q::Percent,
            C::Lt => Q::Lt,
            C::Gt => Q::Gt,
            C::Assign => Q::Assign,
            C::Bang => Q::Bang,
            C::Slash => Q::Slash,
            C::Amp => Q::Amp,
            C::Pipe => Q::Pipe,
            C::Newline | C::Space => Q::S,
            _ => Q::Err,
        },

        Q::Ident => {
            if class.is_letter() || matches!(class, C::Digit | C::Underscore) {
                Q::Ident
            } else {
                Q::Dead
            }
        }

        // A letter or `_` after digits is a typo, not the start of a new token.
        Q::Int => {
            if class == C::Digit {
                Q::Int
            } else if class.is_letter() || class == C::Underscore {
                Q::Err
            } else {
                Q::Dead
            }
        }

        Q::StrBody => match class {
            C::Quote => Q::StrEnd,
            C::Backslash => Q::StrEsc,
            C::Newline => Q::Err,
            _ => Q::StrBody,
        },

        Q::StrEsc => match class {
            C::N | C::T | C::Quote | C::Backslash => Q::StrBody,
            _ => Q::Err,
        },

        Q::Comment => {
            if class == C::Newline {
                Q::S
            } else {
                Q::Comment
            }
        }

        Q::Amp => {
            if class == C::Amp {
                Q::And
            } else {
                Q::Err
            }
        }

        Q::Pipe => {
            if class == C::Pipe {
                Q::Or
            } else {
                Q::Err
            }
        }

        Q::Plus => {
            if class == C::Assign {
                Q::PlusEq
            } else {
                Q::Dead
            }
        }
        Q::Minus => {
            if class == C::Assign {
                Q::MinusEq
            } else {
                Q::Dead
            }
        }
        Q::Star => {
            if class == C::Assign {
                Q::StarEq
            } else {
                Q::Dead
            }
        }
        Q::Percent => {
            if class == C::Assign {
                Q::PercentEq
            } else {
                Q::Dead
            }
        }
        Q::Lt => {
            if class == C::Assign {
                Q::Le
            } else {
                Q::Dead
            }
        }
        Q::Gt => {
            if class == C::Assign {
                Q::Ge
            } else {
                Q::Dead
            }
        }
        Q::Assign => {
            if class == C::Assign {
                Q::Eq
            } else {
                Q::Dead
            }
        }
        Q::Bang => {
            if class == C::Assign {
                Q::Ne
            } else {
                Q::Dead
            }
        }

        Q::Slash => match class {
            C::Slash => Q::Comment,
            C::Assign => Q::SlashEq,
            _ => Q::Dead,
        },

        Q::LParen
        | Q::RParen
        | Q::LBrace
        | Q::RBrace
        | Q::Semi
        | Q::PlusEq
        | Q::MinusEq
        | Q::StarEq
        | Q::PercentEq
        | Q::Le
        | Q::Ge
        | Q::Eq
        | Q::Ne
        | Q::SlashEq
        | Q::And
        | Q::Or
        | Q::StrEnd => Q::Dead,

        Q::Dead => Q::Dead,
        Q::Err => Q::Err,
    }
}

/// F: 28 accepting states. S, the four partial states, the sinks and COMMENT
/// are the only non-accepting ones.
pub fn accepting(state: State) -> bool {
    !matches!(
        state,
        State::S
            | State::Amp
            | State::Pipe
            | State::Comment
            | State::StrBody
            | State::StrEsc
            | State::Dead
            | State::Err
    )
}

/// λ: turn an accepting state plus its lexeme into a token. Fallible cases
/// (integer overflow, bad escape) are returned as errors for the driver to
/// place at the right line/column.
pub fn token_for(state: State, lexeme: &str) -> Option<Result<Tokens, String>> {
    use State as Q;

    let kind = match state {
        Q::Ident => match Keyword::lookup(lexeme) {
            Some(keyword) => Tokens::Keyword(keyword),
            None => Tokens::Ident(lexeme.to_string()),
        },
        Q::Int => return Some(parse_int(lexeme).map(Tokens::Int)),
        Q::StrEnd => return Some(decode_string(lexeme).map(Tokens::StringLit)),

        Q::LParen => Tokens::LParen,
        Q::RParen => Tokens::RParen,
        Q::LBrace => Tokens::LBrace,
        Q::RBrace => Tokens::RBrace,
        Q::Semi => Tokens::Semi,

        Q::Plus => Tokens::Plus,
        Q::Minus => Tokens::Minus,
        Q::Star => Tokens::Star,
        Q::Slash => Tokens::Slash,
        Q::Percent => Tokens::Percent,
        Q::Lt => Tokens::Lt,
        Q::Gt => Tokens::Gt,
        Q::Assign => Tokens::Assign,
        Q::Bang => Tokens::Not,

        Q::PlusEq => Tokens::PlusEq,
        Q::MinusEq => Tokens::MinusEq,
        Q::StarEq => Tokens::StarEq,
        Q::PercentEq => Tokens::PercentEq,
        Q::Le => Tokens::Le,
        Q::Ge => Tokens::Ge,
        Q::Eq => Tokens::Eq,
        Q::Ne => Tokens::Ne,
        Q::SlashEq => Tokens::SlashEq,
        Q::And => Tokens::And,
        Q::Or => Tokens::Or,

        _ => return None,
    };

    Some(Ok(kind))
}

pub fn parse_int(lexeme: &str) -> Result<i64, String> {
    lexeme
        .parse::<i64>()
        .map_err(|_| format!("integer literal is too large: {lexeme}"))
}

/// Strip the surrounding quotes and decode `\n`, `\t`, `\"` and `\\`.
pub fn decode_string(lexeme: &str) -> Result<String, String> {
    if lexeme.len() < 2 {
        return Err("malformed string literal".to_string());
    }
    let inner = &lexeme[1..lexeme.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                return Err(format!("unknown escape sequence '\\{other}'"));
            }
            None => return Err("unknown escape sequence at end of string".to_string()),
        }
    }
    Ok(out)
}

fn dot_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// Generate Graphviz straight from `step`, so the rendered diagram is produced
/// by the same table the lexer runs. Edges are grouped by source and target;
/// sink edges are dashed so δ stays visible without becoming unreadable.
pub fn to_dot() -> String {
    let mut out = String::from("digraph uami_dfa {\n  rankdir=LR;\n");

    for state in State::ALL {
        let shape = if accepting(state) {
            "doublecircle"
        } else {
            "circle"
        };
        let sink_style = if matches!(state, State::Dead | State::Err) {
            ", style=dashed, color=gray"
        } else {
            ""
        };
        out.push_str(&format!(
            "  {} [shape={}{}];\n",
            state.name(),
            shape,
            sink_style
        ));
    }

    for state in State::ALL {
        let mut groups: Vec<(State, Vec<&'static str>)> = Vec::new();
        for class in CharClass::ALL {
            let next = step(state, class);
            match groups.iter_mut().find(|(target, _)| *target == next) {
                Some((_, labels)) => labels.push(class.label()),
                None => groups.push((next, vec![class.label()])),
            }
        }

        for (target, labels) in groups {
            let style = if matches!(target, State::Dead | State::Err) {
                " style=dashed color=gray"
            } else {
                ""
            };
            let label = dot_escape(&labels.join(", "));
            out.push_str(&format!(
                "  {} -> {} [label=\"{}\"{}];\n",
                state.name(),
                target.name(),
                label,
                style
            ));
        }
    }

    out.push_str("}\n");
    out
}
