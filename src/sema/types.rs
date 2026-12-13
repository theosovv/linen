use std::collections::BTreeMap;

use crate::{
    module::{ModuleId, ModulePath},
    source::{SourceId, SourceSpan},
    syntax::{BinaryOp, DurationLiteral, Identifier, TypeAnnotation, UnaryOp},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EvalScalar {
    Float(Option<f64>),
    Runtime,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EvalValue {
    Scalar(EvalScalar),
    Record {
        record: TypeId,
        fields: Vec<(FieldId, Option<EvalValue>)>,
    },
    Variant {
        variant: VariantId,
        fields: Vec<(FieldId, Option<EvalValue>)>,
    },
}

impl EvalValue {
    pub fn float(value: f64) -> Self {
        Self::Scalar(EvalScalar::Float(Some(value)))
    }

    pub fn unknown_float() -> Self {
        Self::Scalar(EvalScalar::Float(None))
    }

    pub fn runtime() -> Self {
        Self::Scalar(EvalScalar::Runtime)
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Self::Scalar(EvalScalar::Float(value)) => *value,
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Type {
    Float,
    Sig,
    Sig64,
    U64,
    Bool,
    Stereo,
    Record(TypeId),
    Variant(TypeId),
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TypeId(usize);

impl TypeId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct VariantId(usize);

impl VariantId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FieldId(usize);

impl FieldId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, PartialOrd, Ord)]
pub struct BindingId(usize);

impl BindingId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FunctionId(usize);

impl FunctionId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct BuiltinId(usize);

impl BuiltinId {
    pub const SINE: Self = Self(0);
    pub const PHASOR: Self = Self(1);
    pub const SAW: Self = Self(2);
    pub const SQUARE: Self = Self(3);
    pub const TRIANGLE: Self = Self(4);
    pub const GAIN: Self = Self(5);
    pub const MIX: Self = Self(6);
    pub const STEREO: Self = Self(7);
    pub const PAN: Self = Self(8);
    pub const NOISE: Self = Self(9);
    pub const SAW_POLYBLEP: Self = Self(10);
    pub const SQUARE_POLYBLEP: Self = Self(11);
    pub const ONE_POLE_LOWPASS: Self = Self(12);
    pub const BIQUAD_LOWPASS: Self = Self(13);
    pub const DELAY: Self = Self(14);
    pub const WIDE: Self = Self(15);
    pub const NARROW: Self = Self(16);
    pub const NARROW_U64: Self = Self(17);
    pub const U64: Self = Self(18);
    pub const SAMPLE_RATE: Self = Self(19);
    pub const ENSURE_FINITE32: Self = Self(20);
    pub const ENSURE_FINITE64: Self = Self(21);
    pub const SIN32: Self = Self(22);
    pub const COS32: Self = Self(23);
    pub const MIN32: Self = Self(24);
    pub const MAX32: Self = Self(25);
    pub const SIN64: Self = Self(26);
    pub const COS64: Self = Self(27);
    pub const EXP64: Self = Self(28);
    pub const ABS64: Self = Self(29);
    pub const MIN64: Self = Self(30);
    pub const MAX64: Self = Self(31);
    pub const PHASE: Self = Self(32);
    pub const PHASE_STEP: Self = Self(33);
    pub const SELECT32: Self = Self(34);
    pub const SELECT64: Self = Self(35);
    pub const SELECT_U64: Self = Self(36);
    pub const LAZY_SELECT32: Self = Self(37);
    pub const LAZY_SELECT64: Self = Self(38);
    pub const LAZY_SELECT_U64: Self = Self(39);

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FunctionLimits {
    pub max_call_depth: usize,
    pub max_expanded_nodes: usize,
}

impl Default for FunctionLimits {
    fn default() -> Self {
        Self {
            max_call_depth: 128,
            max_expanded_nodes: 10_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PatternLimits {
    pub max_analysis_steps: usize,
}

impl Default for PatternLimits {
    fn default() -> Self {
        Self {
            max_analysis_steps: 100_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedProgram {
    pub declarations: Vec<TypedTopDecl>,
    pub output: BindingId,
    pub render: TypedRender,
    pub span: SourceSpan,
}

impl TypedProgram {
    pub fn bindings(&self) -> Vec<&TypedBinding> {
        self.declarations
            .iter()
            .filter_map(|declaration| {
                let TypedTopDecl::Binding(binding) = declaration else {
                    return None;
                };
                Some(binding)
            })
            .collect()
    }

    pub fn functions(&self) -> impl Iterator<Item = &TypedFunction> {
        self.declarations.iter().filter_map(|declaration| {
            let TypedTopDecl::Function(function) = declaration else {
                return None;
            };
            Some(function)
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedModuleGraph {
    pub entry: ModuleId,
    pub modules: Vec<TypedModule>,
    pub output: BindingId,
    pub render: TypedRender,
    pub span: SourceSpan,
}

impl TypedModuleGraph {
    pub fn get(&self, id: ModuleId) -> Option<&TypedModule> {
        self.modules.get(id.index())
    }

    pub fn entry_program(&self) -> TypedProgram {
        let entry = self
            .get(self.entry)
            .expect("the typed entry module must belong to its graph");
        TypedProgram {
            declarations: entry
                .declarations
                .iter()
                .map(|declaration| declaration.declaration.clone())
                .collect(),
            output: self.output,
            render: self.render.clone(),
            span: self.span,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedModule {
    pub id: ModuleId,
    pub path: ModulePath,
    pub source: SourceId,
    pub declarations: Vec<TypedModuleTopDecl>,
    pub exports: BTreeMap<String, ExportedSymbol>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedModuleTopDecl {
    pub exported: bool,
    pub declaration: TypedTopDecl,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportedSymbol {
    Value(BindingId),
    Function(FunctionId),
    Type(TypeId),
    Variant(VariantId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedTypeDecl {
    pub id: TypeId,
    pub name: Identifier,
    pub kind: TypedTypeDeclKind,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypedTypeDeclKind {
    Record(Vec<TypedFieldDecl>),
    Variant(Vec<TypedVariantDecl>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedVariantDecl {
    pub id: VariantId,
    pub parent: TypeId,
    pub name: Identifier,
    pub fields: Option<Vec<TypedFieldDecl>>,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedFieldDecl {
    pub id: FieldId,
    pub name: Identifier,
    pub annotation: TypeAnnotation,
    pub ty: Type,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypedTopDecl {
    Binding(TypedBinding),
    Function(TypedFunction),
    Type(TypedTypeDecl),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedBinding {
    pub id: BindingId,
    pub name: Identifier,
    pub annotation: Option<TypeAnnotation>,
    pub value: TypedExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedFunction {
    pub id: FunctionId,
    pub name: Identifier,
    pub parameters: Vec<TypedParameter>,
    pub result: TypeAnnotation,
    pub body: TypedExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedParameter {
    pub id: BindingId,
    pub name: Identifier,
    pub annotation: TypeAnnotation,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedRender {
    pub duration: DurationLiteral,
    pub duration_seconds: f64,
    pub render_samples: u64,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: Type,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedFieldValue {
    pub field: FieldId,
    pub name: Identifier,
    pub value: TypedExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedMatchArm {
    pub pattern: TypedPattern,
    pub body: TypedExpr,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedFieldPattern {
    pub field: FieldId,
    pub name: Identifier,
    pub pattern: TypedPattern,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedPattern {
    pub kind: TypedPatternKind,
    pub ty: Type,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypedPatternKind {
    Wildcard,
    Binding {
        id: BindingId,
        identifier: Identifier,
    },
    Record {
        record: TypeId,
        fields: Vec<TypedFieldPattern>,
    },
    Variant {
        variant: VariantId,
        fields: Vec<TypedFieldPattern>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypedExprKind {
    Number(f64),
    Bool(bool),
    U64(u64),
    Identifier {
        id: BindingId,
        identifier: Identifier,
    },
    BuiltinCall {
        builtin: BuiltinId,
        callee: Identifier,
        arguments: Vec<TypedExpr>,
    },
    FunctionCall {
        function: FunctionId,
        callee: Identifier,
        arguments: Vec<TypedExpr>,
    },
    Unary {
        operator: UnaryOp,
        operand: Box<TypedExpr>,
    },
    Binary {
        operator: BinaryOp,
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
    },
    Group(Box<TypedExpr>),
    Block {
        bindings: Vec<TypedBinding>,
        result: Box<TypedExpr>,
    },
    LiftFloatToSig(Box<TypedExpr>),
    LiftFloatToSig64(Box<TypedExpr>),
    Feedback {
        id: BindingId,
        name: Identifier,
        initial: Box<TypedExpr>,
        body: Box<TypedExpr>,
    },
    RecordFeedback {
        id: BindingId,
        name: Identifier,
        record: TypeId,
        fields: Vec<TypedFieldDecl>,
        initial: Box<TypedExpr>,
        body: Box<TypedExpr>,
    },
    Step {
        output: Box<TypedExpr>,
        next: Box<TypedExpr>,
    },
    Record {
        record: TypeId,
        fields: Vec<TypedFieldValue>,
    },
    Variant {
        variant: VariantId,
        fields: Vec<TypedFieldValue>,
    },
    FieldAccess {
        target: Box<TypedExpr>,
        field: FieldId,
        identifier: Identifier,
    },
    Match {
        scrutinee: Box<TypedExpr>,
        arms: Vec<TypedMatchArm>,
    },
}
