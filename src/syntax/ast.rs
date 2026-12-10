use crate::source::SourceSpan;

use super::DurationUnit;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModuleKind {
    Entry,
    Library,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub imports: Vec<ImportDecl>,
    pub declarations: Vec<ModuleTopDecl>,
    pub render: Option<RenderDecl>,
    pub span: SourceSpan,
    pub token_count: usize,
    pub node_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModuleTopDecl {
    pub exported: bool,
    pub declaration: TopDecl,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportDecl {
    pub path: ModulePathLiteral,
    pub alias: Identifier,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModulePathLiteral {
    pub value: String,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub declarations: Vec<TopDecl>,
    pub render: RenderDecl,
    pub span: SourceSpan,
}

impl Program {
    pub fn bindings(&self) -> Vec<&LetDecl> {
        self.declarations
            .iter()
            .filter_map(|declaration| {
                let TopDecl::Let(binding) = declaration else {
                    return None;
                };
                Some(binding)
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TopDecl {
    Let(LetDecl),
    Function(FunctionDecl),
}

impl TopDecl {
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Let(binding) => binding.span,
            Self::Function(function) => function.span,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LetDecl {
    pub name: Identifier,
    pub annotation: Option<TypeAnnotation>,
    pub value: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionDecl {
    pub name: Identifier,
    pub parameters: Vec<Parameter>,
    pub result: TypeAnnotation,
    pub body: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: Identifier,
    pub annotation: TypeAnnotation,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderDecl {
    pub negative: bool,
    pub duration: DurationLiteral,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Identifier {
    pub name: String,
    pub span: SourceSpan,
    pub member_span: SourceSpan,
    pub namespace: Option<Box<Identifier>>,
}

impl Identifier {
    pub fn new(name: impl Into<String>, span: SourceSpan) -> Self {
        Self {
            name: name.into(),
            span,
            member_span: span,
            namespace: None,
        }
    }

    pub fn qualified(namespace: Self, name: Self, span: SourceSpan) -> Self {
        debug_assert!(namespace.namespace.is_none());
        Self {
            name: name.name,
            span,
            member_span: name.span,
            namespace: Some(Box::new(namespace)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeAnnotation {
    pub kind: TypeName,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TypeName {
    Float,
    Sig,
    Stereo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DurationLiteral {
    pub value: f64,
    pub unit: DurationUnit,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: SourceSpan,
    depth: usize,
}

impl Expr {
    pub fn new(kind: ExprKind, span: SourceSpan) -> Self {
        let depth = Self::kind_depth(&kind).unwrap_or(usize::MAX);
        Self { kind, span, depth }
    }

    pub const fn depth(&self) -> usize {
        self.depth
    }

    pub(crate) fn kind_depth(kind: &ExprKind) -> Option<usize> {
        let maximum_child = match kind {
            ExprKind::Number(_) | ExprKind::Identifier(_) => return Some(0),
            ExprKind::Call { arguments, .. } => {
                arguments.iter().map(Self::depth).max().unwrap_or(0)
            }
            ExprKind::Unary { operand, .. } | ExprKind::Group(operand) => operand.depth(),
            ExprKind::Binary { left, right, .. } => left.depth().max(right.depth()),
            ExprKind::Block { bindings, result } => bindings
                .iter()
                .map(|binding| binding.value.depth())
                .max()
                .unwrap_or(0)
                .max(result.depth()),
            ExprKind::Feedback { initial, body, .. } => initial.depth().max(body.depth()),
        };

        maximum_child.checked_add(1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Number(f64),
    Identifier(Identifier),
    Call {
        callee: Identifier,
        arguments: Vec<Expr>,
    },
    Unary {
        operator: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        operator: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Group(Box<Expr>),
    Block {
        bindings: Vec<LetDecl>,
        result: Box<Expr>,
    },
    Feedback {
        name: Identifier,
        initial: Box<Expr>,
        body: Box<Expr>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnaryOp {
    Negate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
}
