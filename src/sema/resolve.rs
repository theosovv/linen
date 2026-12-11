use std::collections::BTreeMap;

use crate::source::SourceSpan;

use super::{
    BindingId, ExportedSymbol, FieldId, FunctionId, Type, TypeId, TypedFieldDecl, TypedTypeDecl,
    TypedVariantDecl, VariantId,
};

#[derive(Clone, Debug)]
pub(crate) struct Namespace {
    pub exported: BTreeMap<String, ExportedSymbol>,
    pub private: BTreeMap<String, SourceSpan>,
}

#[derive(Debug)]
pub struct Scopes {
    values: Vec<BTreeMap<String, BindingId>>,
    functions: BTreeMap<String, FunctionId>,
    types: BTreeMap<String, TypeId>,
    variants: BTreeMap<String, VariantId>,
    namespaces: BTreeMap<String, Namespace>,
}

impl Scopes {
    pub fn new() -> Self {
        Self {
            values: vec![BTreeMap::new()],
            functions: BTreeMap::new(),
            types: BTreeMap::new(),
            variants: BTreeMap::new(),
            namespaces: BTreeMap::new(),
        }
    }

    pub fn lookup_value(&self, name: &str) -> Option<BindingId> {
        self.values
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    pub fn current_value(&self, name: &str) -> Option<BindingId> {
        self.values.last()?.get(name).copied()
    }

    pub fn define_value(&mut self, name: impl Into<String>, id: BindingId) {
        let previous = self
            .values
            .last_mut()
            .expect("Scopes always contain the root scope")
            .insert(name.into(), id);

        debug_assert!(
            previous.is_none(),
            "duplicate binding must be diagnosed before definition"
        );
    }

    pub fn lookup_function(&self, name: &str) -> Option<FunctionId> {
        self.functions.get(name).copied()
    }

    pub fn lookup_type(&self, name: &str) -> Option<TypeId> {
        self.types.get(name).copied()
    }

    pub fn define_type(&mut self, name: impl Into<String>, id: TypeId) {
        let previous = self.types.insert(name.into(), id);
        debug_assert!(previous.is_none(), "duplicate types are diagnosed first");
    }

    pub fn lookup_variant(&self, name: &str) -> Option<VariantId> {
        self.variants.get(name).copied()
    }

    pub fn define_variant(&mut self, name: impl Into<String>, id: VariantId) {
        let previous = self.variants.insert(name.into(), id);
        debug_assert!(previous.is_none(), "duplicate variants are diagnosed first");
    }

    pub(crate) fn define_namespace(&mut self, name: String, namespace: Namespace) {
        let previous = self.namespaces.insert(name, namespace);
        debug_assert!(previous.is_none(), "duplicate aliases are diagnosed first");
    }

    pub(crate) fn lookup_namespace(&self, name: &str) -> Option<&Namespace> {
        self.namespaces.get(name)
    }

    pub fn define_function(&mut self, name: impl Into<String>, id: FunctionId) {
        let previous = self.functions.insert(name.into(), id);

        debug_assert!(
            previous.is_none(),
            "duplicate function must be diagnosed before definition"
        );
    }

    pub fn push_scope(&mut self) {
        self.values.push(BTreeMap::new());
    }

    pub fn pop_scope(&mut self) {
        assert!(self.values.len() > 1, "the root scope cannot be popped");
        self.values.pop();
    }
}

impl Default for Scopes {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BindingSymbol {
    pub id: BindingId,
    pub name: String,
    pub ty: Type,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionSymbol {
    pub id: FunctionId,
    pub name: String,
    pub parameter_types: Vec<Type>,
    pub parameter_spans: Vec<SourceSpan>,
    pub result: Type,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymbolStorage {
    bindings: Vec<BindingSymbol>,
    functions: Vec<FunctionSymbol>,
    types: Vec<TypedTypeDecl>,
    variants: Vec<TypedVariantDecl>,
    fields: Vec<TypedFieldDecl>,
}

impl SymbolStorage {
    pub const fn new() -> Self {
        Self {
            bindings: Vec::new(),
            functions: Vec::new(),
            types: Vec::new(),
            variants: Vec::new(),
            fields: Vec::new(),
        }
    }

    pub fn get(&self, id: BindingId) -> Option<&BindingSymbol> {
        self.bindings.get(id.index())
    }

    pub fn get_function(&self, id: FunctionId) -> Option<&FunctionSymbol> {
        self.functions.get(id.index())
    }

    pub fn get_type(&self, id: TypeId) -> Option<&TypedTypeDecl> {
        self.types.get(id.index())
    }

    pub fn get_variant(&self, id: VariantId) -> Option<&TypedVariantDecl> {
        self.variants.get(id.index())
    }

    pub fn get_field(&self, id: FieldId) -> Option<&TypedFieldDecl> {
        self.fields.get(id.index())
    }

    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    pub fn function_len(&self) -> usize {
        self.functions.len()
    }

    pub fn type_len(&self) -> usize {
        self.types.len()
    }

    pub fn variant_len(&self) -> usize {
        self.variants.len()
    }

    pub fn field_len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
            && self.functions.is_empty()
            && self.types.is_empty()
            && self.variants.is_empty()
            && self.fields.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.bindings.clear();
        self.functions.clear();
        self.types.clear();
        self.variants.clear();
        self.fields.clear();
    }

    pub fn define(&mut self, name: impl Into<String>, ty: Type, span: SourceSpan) -> BindingId {
        let id = BindingId::new(self.bindings.len());
        self.bindings.push(BindingSymbol {
            id,
            name: name.into(),
            ty,
            span,
        });
        id
    }

    pub fn define_function(
        &mut self,
        name: impl Into<String>,
        parameter_types: Vec<Type>,
        parameter_spans: Vec<SourceSpan>,
        result: Type,
        span: SourceSpan,
    ) -> FunctionId {
        assert_eq!(
            parameter_types.len(),
            parameter_spans.len(),
            "function signature metadata must have equal lengths"
        );

        let id = FunctionId::new(self.functions.len());
        self.functions.push(FunctionSymbol {
            id,
            name: name.into(),
            parameter_types,
            parameter_spans,
            result,
            span,
        });
        id
    }

    pub fn define_type(&mut self, declaration: TypedTypeDecl) -> TypeId {
        let id = declaration.id;
        assert_eq!(
            id.index(),
            self.types.len(),
            "type IDs must be assigned sequentially"
        );
        self.types.push(declaration);
        id
    }

    pub fn define_variant(&mut self, declaration: TypedVariantDecl) -> VariantId {
        let id = declaration.id;
        assert_eq!(
            id.index(),
            self.variants.len(),
            "variant IDs must be assigned sequentially"
        );
        self.variants.push(declaration);
        id
    }

    pub fn define_field(&mut self, declaration: TypedFieldDecl) -> FieldId {
        let id = declaration.id;
        assert_eq!(
            id.index(),
            self.fields.len(),
            "field IDs must be assigned sequentially"
        );
        self.fields.push(declaration);
        id
    }
}
