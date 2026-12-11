use std::fmt;

/// Reserved words. Keywords are decided after an identifier has been read,
/// never inside the DFA itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyword {
    U,
    Am,
    If,
    Else,
    Iterate,
    Print,
    True,
    False,
    Int,
    Bool,
    String,
    Float,
    Char,
}

impl Keyword {
    pub fn lookup(text: &str) -> Option<Self> {
        Some(match text {
            "u" => Self::U,
            "am" => Self::Am,
            "if" => Self::If,
            "else" => Self::Else,
            "Iterate" => Self::Iterate,
            "print" => Self::Print,
            "true" => Self::True,
            "false" => Self::False,
            "int" => Self::Int,
            "bool" => Self::Bool,
            "string" => Self::String,
            "float" => Self::Float,
            "char" => Self::Char,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::U => "u",
            Self::Am => "am",
            Self::If => "if",
            Self::Else => "else",
            Self::Iterate => "Iterate",
            Self::Print => "print",
            Self::True => "true",
            Self::False => "false",
            Self::Int => "int",
            Self::Bool => "bool",
            Self::String => "string",
            Self::Float => "float",
            Self::Char => "char",
        }
    }
}

impl fmt::Display for Keyword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The token classes produced by the lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum Tokens {
    Ident(String),
    Int(i64),
    StringLit(String),
    Keyword(Keyword),

    Plus,
    Minus,
    Star,
    Slash,
    Percent,

    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,

    And,
    Or,
    Not,

    Assign,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,

    LParen,
    RParen,
    LBrace,
    RBrace,
    Semi,

    Eof,
}

impl Tokens {
    /// Short name used by `--tokens` and `--trace`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Ident(_) => "IDENT",
            Self::Int(_) => "INT",
            Self::StringLit(_) => "STRING",
            Self::Keyword(_) => "KW",
            Self::Plus => "PLUS",
            Self::Minus => "MINUS",
            Self::Star => "STAR",
            Self::Slash => "DIV",
            Self::Percent => "PERCENT",
            Self::Lt => "LT",
            Self::Le => "LE",
            Self::Gt => "GT",
            Self::Ge => "GE",
            Self::Eq => "EQ",
            Self::Ne => "NE",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Not => "NOT",
            Self::Assign => "ASSIGN",
            Self::PlusEq => "PLUSEQ",
            Self::MinusEq => "MINUSEQ",
            Self::StarEq => "STAREQ",
            Self::SlashEq => "SLASHEQ",
            Self::PercentEq => "PERCENTEQ",
            Self::LParen => "LPAREN",
            Self::RParen => "RPAREN",
            Self::LBrace => "LBRACE",
            Self::RBrace => "RBRACE",
            Self::Semi => "SEMI",
            Self::Eof => "EOF",
        }
    }

    /// The grammar terminal this token stands for, or `None` for `EOF`.
    /// This is the bridge between the lexer and the grammar-as-data.
    pub fn terminal(&self) -> Option<&'static str> {
        Some(match self {
            Self::Ident(_) => "IDENT",
            Self::Int(_) => "INT",
            Self::StringLit(_) => "STRING",
            Self::Keyword(keyword) => keyword.as_str(),
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Percent => "%",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::And => "&&",
            Self::Or => "||",
            Self::Not => "!",
            Self::Assign => "=",
            Self::PlusEq => "+=",
            Self::MinusEq => "-=",
            Self::StarEq => "*=",
            Self::SlashEq => "/=",
            Self::PercentEq => "%=",
            Self::LParen => "(",
            Self::RParen => ")",
            Self::LBrace => "{",
            Self::RBrace => "}",
            Self::Semi => ";",
            Self::Eof => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: Tokens,
    /// Raw source text of the token, including quotes for strings.
    pub lexeme: String,
    /// 1-based line.
    pub line: usize,
    /// 1-based column, counted in characters (not bytes).
    pub col: usize,
}

impl Token {
    /// e.g. `IDENT(x)`, `KW(u)`, `INT(5)`, `STRING("hi\n")`, `SEMI`.
    pub fn describe(&self) -> String {
        match &self.kind {
            Tokens::Ident(s) => format!("IDENT({s})"),
            Tokens::Int(n) => format!("INT({n})"),
            Tokens::StringLit(s) => format!("STRING({s:?})"),
            Tokens::Keyword(k) => format!("KW({k})"),
            other => other.name().to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at line {}, column {}",
            self.message, self.line, self.col
        )
    }
}

impl std::error::Error for LexError {}
