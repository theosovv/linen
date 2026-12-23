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
pub struct TypeDecl {
    pub name: Identifier,
    pub kind: TypeDeclKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeDeclKind {
    Record(Vec<FieldDecl>),
    Variant(Vec<VariantDecl>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct VariantDecl {
    pub name: Identifier,
    pub fields: Option<Vec<FieldDecl>>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDecl {
    pub name: Identifier,
    pub annotation: TypeAnnotation,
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
    Type(TypeDecl),
    Event(EventDecl),
}

impl TopDecl {
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Let(binding) => binding.span,
            Self::Function(function) => function.span,
            Self::Type(declaration) => declaration.span,
            Self::Event(declaration) => declaration.span,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventDirection {
    Input,
    Output,
    Stream,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventDecl {
    pub direction: EventDirection,
    pub name: Identifier,
    pub annotation: TypeAnnotation,
    pub span: SourceSpan,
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
    pub generic_parameters: Vec<GenericParameter>,
    pub parameters: Vec<Parameter>,
    pub result: TypeAnnotation,
    pub body: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenericParameter {
    pub name: Identifier,
    pub kind: GenericParameterKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GenericParameterKind {
    Type,
    Const(TypeAnnotation),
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

#[derive(Clone, Debug, Eq, PartialEq)]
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

#[derive(Clone, Debug, PartialEq)]
pub enum TypeName {
    Float,
    Sig,
    Sig64,
    U64,
    Bool,
    EventId,
    Stereo,
    Named(Identifier),
    InlineFunction {
        parameters: Vec<TypeAnnotation>,
        result: Box<TypeAnnotation>,
    },
    Applied {
        name: Identifier,
        arguments: Vec<TypeArgument>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeArgument {
    pub kind: TypeArgumentKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeArgumentKind {
    Type(TypeAnnotation),
    Value(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DurationLiteral {
    pub value: f64,
    pub unit: DurationUnit,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldValue {
    pub name: Identifier,
    pub value: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Expr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldPattern {
    pub name: Identifier,
    pub pattern: Pattern,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: SourceSpan,
    depth: usize,
}

impl Pattern {
    pub fn new(kind: PatternKind, span: SourceSpan) -> Self {
        let depth = Self::kind_depth(&kind).unwrap_or(usize::MAX);
        Self { kind, span, depth }
    }

    pub const fn depth(&self) -> usize {
        self.depth
    }

    fn kind_depth(kind: &PatternKind) -> Option<usize> {
        match kind {
            PatternKind::Wildcard | PatternKind::Binding(_) => Some(0),
            PatternKind::OptionSome(pattern) => pattern.depth().checked_add(1),
            PatternKind::Constructor { fields, .. } => fields
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|field| field.pattern.depth())
                .max()
                .unwrap_or(0)
                .checked_add(1),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    Wildcard,
    Binding(Identifier),
    OptionSome(Box<Pattern>),
    Constructor {
        path: Identifier,
        fields: Option<Vec<FieldPattern>>,
    },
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
            ExprKind::Number(_)
            | ExprKind::Bool(_)
            | ExprKind::U64(_)
            | ExprKind::Duration(_)
            | ExprKind::Identifier(_) => return Some(0),
            ExprKind::Call { arguments, .. } | ExprKind::GenericCall { arguments, .. } => {
                arguments.iter().map(Self::depth).max().unwrap_or(0)
            }
            ExprKind::InlineFunction { body, .. } => body.depth(),
            ExprKind::Sequence(elements) => elements.iter().map(Self::depth).max().unwrap_or(0),
            ExprKind::Unary { operand, .. } | ExprKind::Group(operand) => operand.depth(),
            ExprKind::Binary { left, right, .. } => left.depth().max(right.depth()),
            ExprKind::Block { bindings, result } => bindings
                .iter()
                .map(|binding| binding.value.depth())
                .max()
                .unwrap_or(0)
                .max(result.depth()),
            ExprKind::Feedback { initial, body, .. } => initial.depth().max(body.depth()),
            ExprKind::Constructor { fields, .. } => fields
                .iter()
                .map(|field| field.value.depth())
                .max()
                .unwrap_or(0),
            ExprKind::Match { scrutinee, arms } => arms
                .iter()
                .map(|arm| arm.pattern.depth().max(arm.body.depth()))
                .max()
                .unwrap_or(0)
                .max(scrutinee.depth()),
        };

        maximum_child.checked_add(1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Number(f64),
    Bool(bool),
    U64(u64),
    Duration(DurationLiteral),
    Identifier(Identifier),
    Call {
        callee: Identifier,
        arguments: Vec<Expr>,
    },
    GenericCall {
        callee: Identifier,
        generic_arguments: Vec<TypeArgument>,
        arguments: Vec<Expr>,
    },
    InlineFunction {
        parameters: Vec<Identifier>,
        body: Box<Expr>,
    },
    Sequence(Vec<Expr>),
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
        binder_annotation: Option<TypeAnnotation>,
        initial: Box<Expr>,
        body: Box<Expr>,
    },
    Constructor {
        path: Identifier,
        fields: Vec<FieldValue>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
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
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    EqualEqual,
    NotEqual,
    Xor,
    ShiftLeft,
    ShiftRight,
}
