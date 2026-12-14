//! The frozen AST. The parser sets every `ty` to `None`; the type checker
//! fills it in later.

use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    Str,
}

impl Type {
    pub fn as_str(self) -> &'static str {
        match self {
            Type::Int => "int",
            Type::Bool => "bool",
            Type::Str => "string",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Not,
    Neg,
}

impl UnOp {
    pub fn as_str(self) -> &'static str {
        match self {
            UnOp::Not => "!",
            UnOp::Neg => "neg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Or => "||",
            BinOp::And => "&&",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl AssignOp {
    pub fn as_str(self) -> &'static str {
        match self {
            AssignOp::Set => "=",
            AssignOp::Add => "+=",
            AssignOp::Sub => "-=",
            AssignOp::Mul => "*=",
            AssignOp::Div => "/=",
            AssignOp::Rem => "%=",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// Parser leaves this `None`; the type checker fills it in.
    pub ty: Option<Type>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(i64),
    Str(String),
    Bool(bool),
    Ident(String),
    Unary {
        op: UnOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}

impl Expr {
    fn new(kind: ExprKind, span: Span) -> Self {
        Self {
            kind,
            span,
            ty: None,
        }
    }

    pub fn int(value: i64, span: Span) -> Self {
        Self::new(ExprKind::Int(value), span)
    }

    pub fn string(value: impl Into<String>, span: Span) -> Self {
        Self::new(ExprKind::Str(value.into()), span)
    }

    pub fn bool(value: bool, span: Span) -> Self {
        Self::new(ExprKind::Bool(value), span)
    }

    pub fn ident(name: impl Into<String>, span: Span) -> Self {
        Self::new(ExprKind::Ident(name.into()), span)
    }

    pub fn unary(op: UnOp, operand: Expr, span: Span) -> Self {
        Self::new(
            ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
            span,
        )
    }

    pub fn binary(op: BinOp, left: Expr, right: Expr, span: Span) -> Self {
        Self::new(
            ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
        )
    }

    /// Compact S-expression used by tests and `--compare`.
    pub fn sexpr(&self) -> String {
        match &self.kind {
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Str(s) => format!("{s:?}"),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Ident(name) => name.clone(),
            ExprKind::Unary { op, operand } => format!("({} {})", op.as_str(), operand.sexpr()),
            ExprKind::Binary { op, left, right } => {
                format!("({} {} {})", op.as_str(), left.sexpr(), right.sexpr())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Decl {
        name: String,
        declared: Option<Type>,
        init: Option<Expr>,
    },
    Assign {
        name: String,
        op: AssignOp,
        value: Expr,
    },
    If {
        cond: Expr,
        then_block: Block,
        else_branch: Option<Box<Stmt>>,
    },
    Iterate {
        init: Box<Stmt>,
        cond: Expr,
        step: Box<Stmt>,
        body: Block,
    },
    Print(Expr),
    Block(Block),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

impl Stmt {
    pub fn new(kind: StmtKind, span: Span) -> Self {
        Self { kind, span }
    }

    pub fn sexpr(&self) -> String {
        match &self.kind {
            StmtKind::Decl {
                name,
                declared,
                init,
            } => {
                let ty = declared.map(Type::as_str).unwrap_or("_");
                let value = init
                    .as_ref()
                    .map(Expr::sexpr)
                    .unwrap_or_else(|| "_".to_string());
                format!("(decl {name} {ty} {value})")
            }
            StmtKind::Assign { name, op, value } => {
                format!("(assign {} {name} {})", op.as_str(), value.sexpr())
            }
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                let mut out = format!("(if {} {}", cond.sexpr(), then_block.sexpr());
                if let Some(else_branch) = else_branch {
                    out.push(' ');
                    out.push_str(&else_branch.sexpr());
                }
                out.push(')');
                out
            }
            StmtKind::Iterate {
                init,
                cond,
                step,
                body,
            } => format!(
                "(iterate {} {} {} {})",
                init.sexpr(),
                cond.sexpr(),
                step.sexpr(),
                body.sexpr()
            ),
            StmtKind::Print(expr) => format!("(print {})", expr.sexpr()),
            StmtKind::Block(block) => block.sexpr(),
        }
    }

    fn pretty_into(&self, out: &mut String, depth: usize) {
        let indent = "  ".repeat(depth);
        match &self.kind {
            StmtKind::Decl {
                name,
                declared,
                init,
            } => {
                let _ = write!(out, "{indent}decl {name}");
                if let Some(ty) = declared {
                    let _ = write!(out, " : {}", ty.as_str());
                }
                if let Some(expr) = init {
                    let _ = write!(out, " = {}", expr.sexpr());
                }
                out.push('\n');
            }
            StmtKind::Assign { name, op, value } => {
                let _ = writeln!(
                    out,
                    "{indent}assign {name} {} {}",
                    op.as_str(),
                    value.sexpr()
                );
            }
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                let _ = writeln!(out, "{indent}if {}", cond.sexpr());
                let _ = writeln!(out, "{indent}  then:");
                then_block.pretty_into(out, depth + 2);
                if let Some(else_branch) = else_branch {
                    let _ = writeln!(out, "{indent}  else:");
                    else_branch.pretty_into(out, depth + 2);
                }
            }
            StmtKind::Iterate {
                init,
                cond,
                step,
                body,
            } => {
                let _ = writeln!(out, "{indent}iterate");
                let _ = writeln!(out, "{indent}  init:");
                init.pretty_into(out, depth + 2);
                let _ = writeln!(out, "{indent}  cond: {}", cond.sexpr());
                let _ = writeln!(out, "{indent}  step:");
                step.pretty_into(out, depth + 2);
                let _ = writeln!(out, "{indent}  body:");
                body.pretty_into(out, depth + 2);
            }
            StmtKind::Print(expr) => {
                let _ = writeln!(out, "{indent}print {}", expr.sexpr());
            }
            StmtKind::Block(block) => {
                let _ = writeln!(out, "{indent}block");
                block.pretty_into(out, depth + 1);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

impl Block {
    pub fn sexpr(&self) -> String {
        let mut out = String::from("(block");
        for stmt in &self.stmts {
            out.push(' ');
            out.push_str(&stmt.sexpr());
        }
        out.push(')');
        out
    }

    fn pretty_into(&self, out: &mut String, depth: usize) {
        for stmt in &self.stmts {
            stmt.pretty_into(out, depth);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

impl Program {
    pub fn sexpr(&self) -> String {
        let mut out = String::from("(program");
        for stmt in &self.stmts {
            out.push(' ');
            out.push_str(&stmt.sexpr());
        }
        out.push(')');
        out
    }

    pub fn pretty(&self) -> String {
        let mut out = String::from("program\n");
        for stmt in &self.stmts {
            stmt.pretty_into(&mut out, 1);
        }
        out
    }
}

/// Visits every expression in the program in source order.
pub fn walk_exprs(program: &Program, mut f: impl FnMut(&Expr)) {
    fn walk_block(block: &Block, f: &mut impl FnMut(&Expr)) {
        for stmt in &block.stmts {
            walk_stmt(stmt, f);
        }
    }
    fn walk_stmt(stmt: &Stmt, f: &mut impl FnMut(&Expr)) {
        match &stmt.kind {
            StmtKind::Decl { init, .. } => {
                if let Some(expr) = init {
                    walk_expr(expr, f);
                }
            }
            StmtKind::Assign { value, .. } => walk_expr(value, f),
            StmtKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                walk_expr(cond, f);
                walk_block(then_block, f);
                if let Some(else_branch) = else_branch {
                    walk_stmt(else_branch, f);
                }
            }
            StmtKind::Iterate {
                init,
                cond,
                step,
                body,
            } => {
                walk_stmt(init, f);
                walk_expr(cond, f);
                walk_stmt(step, f);
                walk_block(body, f);
            }
            StmtKind::Print(expr) => walk_expr(expr, f),
            StmtKind::Block(block) => walk_block(block, f),
        }
    }
    fn walk_expr(expr: &Expr, f: &mut impl FnMut(&Expr)) {
        match &expr.kind {
            ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Bool(_) | ExprKind::Ident(_) => {}
            ExprKind::Unary { operand, .. } => walk_expr(operand, f),
            ExprKind::Binary { left, right, .. } => {
                walk_expr(left, f);
                walk_expr(right, f);
            }
        }
        f(expr);
    }

    for stmt in &program.stmts {
        walk_stmt(stmt, &mut f);
    }
}
