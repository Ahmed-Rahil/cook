use crate::span::Span;

#[derive(Debug, Clone)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

impl Stmt {
    pub fn new(kind: StmtKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug, Clone)]
pub enum BindingPattern {
    Ident(String),
    List(Vec<String>),
    Map(Vec<(String, String)>), // (key, local_binding)
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub type_ann: Option<String>,
    pub default: Option<Expr>,
    pub rest: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct MethodDef {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<String>,
    pub is_async: bool,
    pub is_static: bool,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ImportKind {
    Default { alias: Option<String> },
    Named { items: Vec<(String, Option<String>)> },
}

#[derive(Debug, Clone)]
pub enum ExportKind {
    Stmt(Box<Stmt>),
    Names(Vec<String>),
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    VarDecl {
        pattern: BindingPattern,
        is_const: bool,
        type_ann: Option<String>,
        init: Expr,
    },
    FnDecl {
        name: String,
        params: Vec<Param>,
        return_type: Option<String>,
        is_async: bool,
        body: Vec<Stmt>,
    },
    BlueprintDecl {
        name: String,
        fields: Vec<Param>,
        parent: Option<String>,
        methods: Vec<MethodDef>,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_ifs: Vec<(Expr, Vec<Stmt>)>,
        else_body: Option<Vec<Stmt>>,
    },
    ForIn {
        index_var: Option<String>,
        item_var: String,
        iterable: Expr,
        body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    Throw(Expr),
    TryCatch {
        try_body: Vec<Stmt>,
        catch_var: Option<String>,
        catch_body: Option<Vec<Stmt>>,
        finally_body: Option<Vec<Stmt>>,
    },
    Import {
        source: String,
        kind: ImportKind,
    },
    Export(ExportKind),
    Block(Vec<Stmt>),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    Await,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
    In,
    Nullish,
    Pipe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    AddSet,
    SubSet,
    MulSet,
    DivSet,
    ModSet,
}

#[derive(Debug, Clone)]
pub enum ListItem {
    Expr(Expr),
    Spread(Expr),
}

#[derive(Debug, Clone)]
pub enum MapEntry {
    Pair { key: String, value: Expr },
    Spread(Expr),
}

#[derive(Debug, Clone)]
pub enum InterpPart {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub patterns: Vec<MatchPattern>,
    pub guard: Option<Expr>,
    pub body: MatchBody,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum MatchPattern {
    Wildcard,
    Literal(Expr),
    Range { start: Expr, end: Expr, inclusive: bool },
    Bind(String),
}

#[derive(Debug, Clone)]
pub enum MatchBody {
    Expr(Expr),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    Ghost,
    Str(String),
    InterpStr(Vec<InterpPart>),
    Ident(String),
    Me,
    List(Vec<ListItem>),
    Map(Vec<MapEntry>),
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Ternary {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },
    Assign {
        target: Box<Expr>,
        op: AssignOp,
        value: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<ListItem>,
    },
    Member {
        object: Box<Expr>,
        name: String,
        optional: bool,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
        optional: bool,
    },
    Fn {
        params: Vec<Param>,
        return_type: Option<String>,
        is_async: bool,
        body: Vec<Stmt>,
    },
    Match {
        subject: Box<Expr>,
        arms: Vec<MatchArm>,
    },
}
