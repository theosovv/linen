use std::collections::BTreeMap;

use crate::{
    source::SourceSpan,
    syntax::{EventDirection, Identifier, TypeAnnotation, TypeName},
};

use super::{
    BindingId, ConstParameterId, ContainerType, ContainerTypeId, EventIntrinsicTypes, EventType,
    EventTypeId, ExportedSymbol, FieldId, FunctionId, InlineFunctionType, InlineFunctionTypeId,
    OptionType, OptionTypeId, StreamId, TimedType, TimedTypeId, Type, TypeId, TypeParameterId,
    TypedFieldDecl, TypedGenericParameter, TypedTypeDecl, TypedTypeDeclKind, TypedVariantDecl,
    VariantId,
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
    type_parameters: Vec<BTreeMap<String, TypeParameterId>>,
    const_parameters: Vec<BTreeMap<String, ConstParameterId>>,
    namespaces: BTreeMap<String, Namespace>,
}

impl Scopes {
    pub fn new() -> Self {
        Self {
            values: vec![BTreeMap::new()],
            functions: BTreeMap::new(),
            types: BTreeMap::new(),
            variants: BTreeMap::new(),
            type_parameters: vec![BTreeMap::new()],
            const_parameters: vec![BTreeMap::new()],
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

    pub fn lookup_type_parameter(&self, name: &str) -> Option<TypeParameterId> {
        self.type_parameters
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    pub fn define_type_parameter(&mut self, name: impl Into<String>, id: TypeParameterId) {
        let previous = self
            .type_parameters
            .last_mut()
            .expect("Scopes always contain a root type-parameter scope")
            .insert(name.into(), id);
        debug_assert!(
            previous.is_none(),
            "duplicate generic parameters are diagnosed first"
        );
    }

    pub fn lookup_const_parameter(&self, name: &str) -> Option<ConstParameterId> {
        self.const_parameters
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    pub fn define_const_parameter(&mut self, name: impl Into<String>, id: ConstParameterId) {
        let previous = self
            .const_parameters
            .last_mut()
            .expect("Scopes always contain a root const-parameter scope")
            .insert(name.into(), id);
        debug_assert!(
            previous.is_none(),
            "duplicate generic parameters are diagnosed first"
        );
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
        self.type_parameters.push(BTreeMap::new());
        self.const_parameters.push(BTreeMap::new());
    }

    pub fn pop_scope(&mut self) {
        assert!(self.values.len() > 1, "the root scope cannot be popped");
        self.values.pop();
        self.type_parameters.pop();
        self.const_parameters.pop();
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
    pub generic_parameters: Vec<TypedGenericParameter>,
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
    sequences: Vec<ContainerType>,
    stores: Vec<ContainerType>,
    event_batches: Vec<ContainerType>,
    schedulers: Vec<ContainerType>,
    timed: Vec<TimedType>,
    event_types: Vec<EventType>,
    options: Vec<OptionType>,
    inline_functions: Vec<InlineFunctionType>,
    type_parameter_count: usize,
    const_parameter_count: usize,
    stream_count: usize,
    event_streams: BTreeMap<BindingId, (StreamId, EventDirection)>,
    event_intrinsics: Option<EventIntrinsicTypes>,
}

fn intern_container(
    definitions: &mut Vec<ContainerType>,
    definition: ContainerType,
) -> ContainerTypeId {
    if let Some(index) = definitions
        .iter()
        .position(|candidate| *candidate == definition)
    {
        return ContainerTypeId::new(index);
    }
    let id = ContainerTypeId::new(definitions.len());
    definitions.push(definition);
    id
}

impl SymbolStorage {
    pub const fn new() -> Self {
        Self {
            bindings: Vec::new(),
            functions: Vec::new(),
            types: Vec::new(),
            variants: Vec::new(),
            fields: Vec::new(),
            sequences: Vec::new(),
            stores: Vec::new(),
            event_batches: Vec::new(),
            schedulers: Vec::new(),
            timed: Vec::new(),
            event_types: Vec::new(),
            options: Vec::new(),
            inline_functions: Vec::new(),
            type_parameter_count: 0,
            const_parameter_count: 0,
            stream_count: 0,
            event_streams: BTreeMap::new(),
            event_intrinsics: None,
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

    pub fn get_type_mut(&mut self, id: TypeId) -> Option<&mut TypedTypeDecl> {
        self.types.get_mut(id.index())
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
            && self.sequences.is_empty()
            && self.stores.is_empty()
            && self.event_batches.is_empty()
            && self.schedulers.is_empty()
            && self.timed.is_empty()
            && self.event_types.is_empty()
            && self.options.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.bindings.clear();
        self.functions.clear();
        self.types.clear();
        self.variants.clear();
        self.fields.clear();
        self.sequences.clear();
        self.stores.clear();
        self.event_batches.clear();
        self.schedulers.clear();
        self.timed.clear();
        self.event_types.clear();
        self.options.clear();
        self.type_parameter_count = 0;
        self.const_parameter_count = 0;
        self.stream_count = 0;
        self.event_streams.clear();
        self.event_intrinsics = None;
    }

    pub fn define_type_parameter(&mut self) -> TypeParameterId {
        let id = TypeParameterId::new(self.type_parameter_count);
        self.type_parameter_count += 1;
        id
    }

    pub fn define_const_parameter(&mut self) -> ConstParameterId {
        let id = ConstParameterId::new(self.const_parameter_count);
        self.const_parameter_count += 1;
        id
    }

    pub fn define_stream(&mut self) -> StreamId {
        let id = StreamId::new(self.stream_count);
        self.stream_count += 1;
        id
    }

    pub fn define_event_stream(
        &mut self,
        binding: BindingId,
        direction: EventDirection,
    ) -> StreamId {
        let id = self.define_stream();
        self.event_streams.insert(binding, (id, direction));
        id
    }

    pub fn event_stream_direction(&self, binding: BindingId) -> Option<EventDirection> {
        self.event_streams
            .get(&binding)
            .map(|(_, direction)| *direction)
    }

    pub fn event_intrinsic_type(&self, name: &str) -> Option<TypeId> {
        let intrinsics = self.event_intrinsics?;
        match name {
            "ScheduleResult" => Some(intrinsics.schedule_result),
            "ScheduleDisposition" => Some(intrinsics.schedule_disposition),
            "EventReason" => Some(intrinsics.reason),
            "MutationResult" => Some(intrinsics.mutation_result),
            "MutationDisposition" => Some(intrinsics.mutation_disposition),
            _ => None,
        }
    }

    pub fn event_intrinsic_variant(&self, name: &str) -> Option<VariantId> {
        let intrinsics = self.event_intrinsics?;
        match name {
            "Pending" => Some(intrinsics.pending),
            "Current" => Some(intrinsics.current),
            "Clamped" => Some(intrinsics.clamped),
            "Dropped" => Some(intrinsics.dropped),
            "Late" => Some(intrinsics.late),
            "OutOfOrder" => Some(intrinsics.out_of_order),
            "CurrentOverflow" => Some(intrinsics.current_overflow),
            "PendingOverflow" => Some(intrinsics.pending_overflow),
            "Missing" => Some(intrinsics.mutation_missing),
            _ => None,
        }
    }

    pub fn event_intrinsic_variant_for_type(
        &self,
        name: &str,
        expected: Option<Type>,
    ) -> Option<VariantId> {
        let intrinsics = self.event_intrinsics?;
        if expected == Some(Type::Variant(intrinsics.mutation_disposition)) {
            return match name {
                "Pending" => Some(intrinsics.mutation_pending),
                "Current" => Some(intrinsics.mutation_current),
                "Clamped" => Some(intrinsics.mutation_clamped),
                "Dropped" => Some(intrinsics.mutation_dropped),
                "Missing" => Some(intrinsics.mutation_missing),
                _ => None,
            };
        }
        self.event_intrinsic_variant(name)
    }

    pub fn ensure_event_intrinsics(&mut self, span: SourceSpan) -> EventIntrinsicTypes {
        if let Some(intrinsics) = self.event_intrinsics {
            return intrinsics;
        }
        macro_rules! field {
            ($name:literal, $ty:expr, $annotation:expr) => {
                self.define_field(TypedFieldDecl {
                    id: FieldId::new(self.field_len()),
                    name: Identifier::new($name, span),
                    annotation: $annotation,
                    ty: $ty,
                    span,
                })
            };
        }
        macro_rules! unit_variant {
            ($parent:expr, $name:literal) => {
                self.define_variant(TypedVariantDecl {
                    id: VariantId::new(self.variant_len()),
                    parent: $parent,
                    name: Identifier::new($name, span),
                    fields: None,
                    span,
                })
            };
        }
        let reason = self.define_type(TypedTypeDecl {
            id: TypeId::new(self.type_len()),
            name: Identifier::new("EventReason", span),
            kind: TypedTypeDeclKind::Variant(Vec::new()),
            span,
        });
        let late = unit_variant!(reason, "Late");
        let out_of_order = unit_variant!(reason, "OutOfOrder");
        let current_overflow = unit_variant!(reason, "CurrentOverflow");
        let pending_overflow = unit_variant!(reason, "PendingOverflow");
        let reason_annotation = || TypeAnnotation {
            kind: TypeName::Named(Identifier::new("EventReason", span)),
            span,
        };
        let u64_annotation = || TypeAnnotation {
            kind: TypeName::U64,
            span,
        };
        let reason_variants = vec![late, out_of_order, current_overflow, pending_overflow];
        let declaration = self
            .get_type(reason)
            .expect("intrinsic reason declaration was inserted");
        let TypedTypeDeclKind::Variant(declarations) = &declaration.kind else {
            unreachable!()
        };
        let mut declarations = declarations.clone();
        declarations.extend(reason_variants.into_iter().map(|id| {
            self.get_variant(id)
                .expect("intrinsic reason variant was inserted")
                .clone()
        }));
        self.get_type_mut(reason).expect("intrinsic reason").kind =
            TypedTypeDeclKind::Variant(declarations);

        let schedule_disposition = self.define_type(TypedTypeDecl {
            id: TypeId::new(self.type_len()),
            name: Identifier::new("ScheduleDisposition", span),
            kind: TypedTypeDeclKind::Variant(Vec::new()),
            span,
        });
        let pending = unit_variant!(schedule_disposition, "Pending");
        let current = unit_variant!(schedule_disposition, "Current");
        let clamped_reason = field!("reason", Type::Variant(reason), reason_annotation());
        let clamped_original_at = field!("original_at", Type::U64, u64_annotation());
        let dropped_reason = field!("reason", Type::Variant(reason), reason_annotation());
        let clamped = self.define_variant(TypedVariantDecl {
            id: VariantId::new(self.variant_len()),
            parent: schedule_disposition,
            name: Identifier::new("Clamped", span),
            fields: Some(vec![
                self.get_field(clamped_reason)
                    .expect("intrinsic clamped reason")
                    .clone(),
                self.get_field(clamped_original_at)
                    .expect("intrinsic original at")
                    .clone(),
            ]),
            span,
        });
        let dropped = self.define_variant(TypedVariantDecl {
            id: VariantId::new(self.variant_len()),
            parent: schedule_disposition,
            name: Identifier::new("Dropped", span),
            fields: Some(vec![
                self.get_field(dropped_reason)
                    .expect("intrinsic dropped reason")
                    .clone(),
            ]),
            span,
        });
        let schedule_variants = [pending, current, clamped, dropped];
        let declaration = self
            .get_type(schedule_disposition)
            .expect("intrinsic disposition declaration");
        let TypedTypeDeclKind::Variant(declarations) = &declaration.kind else {
            unreachable!()
        };
        let mut declarations = declarations.clone();
        declarations.extend(schedule_variants.into_iter().map(|id| {
            self.get_variant(id)
                .expect("intrinsic disposition variant")
                .clone()
        }));
        self.get_type_mut(schedule_disposition)
            .expect("intrinsic disposition")
            .kind = TypedTypeDeclKind::Variant(declarations);

        let schedule_result = self.define_type(TypedTypeDecl {
            id: TypeId::new(self.type_len()),
            name: Identifier::new("ScheduleResult", span),
            kind: TypedTypeDeclKind::Record(Vec::new()),
            span,
        });
        let schedule_result_id = field!(
            "id",
            Type::EventId,
            TypeAnnotation {
                kind: TypeName::EventId,
                span,
            }
        );
        let schedule_result_disposition = field!(
            "disposition",
            Type::Variant(schedule_disposition),
            TypeAnnotation {
                kind: TypeName::Named(Identifier::new("ScheduleDisposition", span)),
                span,
            }
        );
        let result_fields = [schedule_result_id, schedule_result_disposition]
            .map(|id| self.get_field(id).expect("intrinsic result field").clone());
        self.get_type_mut(schedule_result)
            .expect("intrinsic result")
            .kind = TypedTypeDeclKind::Record(result_fields.into_iter().collect());
        let mutation_disposition = self.define_type(TypedTypeDecl {
            id: TypeId::new(self.type_len()),
            name: Identifier::new("MutationDisposition", span),
            kind: TypedTypeDeclKind::Variant(Vec::new()),
            span,
        });
        let mutation_pending = unit_variant!(mutation_disposition, "Pending");
        let mutation_current = unit_variant!(mutation_disposition, "Current");
        let mutation_clamped = self.define_variant(TypedVariantDecl {
            id: VariantId::new(self.variant_len()),
            parent: mutation_disposition,
            name: Identifier::new("Clamped", span),
            fields: Some(vec![
                self.get_field(clamped_reason)
                    .expect("intrinsic clamped reason")
                    .clone(),
                self.get_field(clamped_original_at)
                    .expect("intrinsic original at")
                    .clone(),
            ]),
            span,
        });
        let mutation_dropped = self.define_variant(TypedVariantDecl {
            id: VariantId::new(self.variant_len()),
            parent: mutation_disposition,
            name: Identifier::new("Dropped", span),
            fields: Some(vec![
                self.get_field(dropped_reason)
                    .expect("intrinsic dropped reason")
                    .clone(),
            ]),
            span,
        });
        let mutation_missing = unit_variant!(mutation_disposition, "Missing");
        let mutation_variants = [
            mutation_pending,
            mutation_current,
            mutation_clamped,
            mutation_dropped,
            mutation_missing,
        ];
        let declaration = self
            .get_type(mutation_disposition)
            .expect("intrinsic mutation disposition declaration");
        let TypedTypeDeclKind::Variant(declarations) = &declaration.kind else {
            unreachable!()
        };
        let mut declarations = declarations.clone();
        declarations.extend(mutation_variants.into_iter().map(|id| {
            self.get_variant(id)
                .expect("intrinsic mutation disposition variant")
                .clone()
        }));
        self.get_type_mut(mutation_disposition)
            .expect("intrinsic mutation disposition")
            .kind = TypedTypeDeclKind::Variant(declarations);

        let mutation_result = self.define_type(TypedTypeDecl {
            id: TypeId::new(self.type_len()),
            name: Identifier::new("MutationResult", span),
            kind: TypedTypeDeclKind::Record(Vec::new()),
            span,
        });
        let mutation_result_id = field!(
            "id",
            Type::EventId,
            TypeAnnotation {
                kind: TypeName::EventId,
                span,
            }
        );
        let mutation_result_disposition = field!(
            "disposition",
            Type::Variant(mutation_disposition),
            TypeAnnotation {
                kind: TypeName::Named(Identifier::new("MutationDisposition", span)),
                span,
            }
        );
        let mutation_fields = [mutation_result_id, mutation_result_disposition]
            .map(|id| self.get_field(id).expect("intrinsic result field").clone());
        self.get_type_mut(mutation_result)
            .expect("intrinsic mutation result")
            .kind = TypedTypeDeclKind::Record(mutation_fields.into_iter().collect());

        let intrinsics = EventIntrinsicTypes {
            schedule_result,
            schedule_result_id,
            schedule_result_disposition,
            schedule_disposition,
            pending,
            current,
            clamped,
            dropped,
            clamped_reason,
            clamped_original_at,
            dropped_reason,
            reason,
            late,
            out_of_order,
            current_overflow,
            pending_overflow,
            mutation_result,
            mutation_result_id,
            mutation_result_disposition,
            mutation_disposition,
            mutation_pending,
            mutation_current,
            mutation_clamped,
            mutation_dropped,
            mutation_missing,
        };
        self.event_intrinsics = Some(intrinsics);
        intrinsics
    }

    pub fn intern_sequence(&mut self, definition: ContainerType) -> ContainerTypeId {
        intern_container(&mut self.sequences, definition)
    }

    pub fn intern_store(&mut self, definition: ContainerType) -> ContainerTypeId {
        intern_container(&mut self.stores, definition)
    }

    pub fn intern_events(&mut self, definition: ContainerType) -> ContainerTypeId {
        intern_container(&mut self.event_batches, definition)
    }

    pub fn intern_scheduler(&mut self, definition: ContainerType) -> ContainerTypeId {
        intern_container(&mut self.schedulers, definition)
    }

    pub fn intern_timed(&mut self, definition: TimedType) -> TimedTypeId {
        if let Some(index) = self
            .timed
            .iter()
            .position(|candidate| *candidate == definition)
        {
            return TimedTypeId::new(index);
        }
        let id = TimedTypeId::new(self.timed.len());
        self.timed.push(definition);
        id
    }

    pub fn intern_event(&mut self, definition: EventType) -> EventTypeId {
        if let Some(index) = self
            .event_types
            .iter()
            .position(|candidate| *candidate == definition)
        {
            return EventTypeId::new(index);
        }
        let id = EventTypeId::new(self.event_types.len());
        self.event_types.push(definition);
        id
    }

    pub fn intern_option(&mut self, definition: OptionType) -> OptionTypeId {
        if let Some(index) = self
            .options
            .iter()
            .position(|candidate| *candidate == definition)
        {
            return OptionTypeId::new(index);
        }
        let id = OptionTypeId::new(self.options.len());
        self.options.push(definition);
        id
    }

    pub fn intern_inline_function(
        &mut self,
        definition: InlineFunctionType,
    ) -> InlineFunctionTypeId {
        if let Some(index) = self
            .inline_functions
            .iter()
            .position(|candidate| *candidate == definition)
        {
            return InlineFunctionTypeId::new(index);
        }
        let id = InlineFunctionTypeId::new(self.inline_functions.len());
        self.inline_functions.push(definition);
        id
    }

    pub fn inline_function(&self, id: InlineFunctionTypeId) -> Option<&InlineFunctionType> {
        self.inline_functions.get(id.index())
    }

    pub fn container(&self, ty: Type) -> Option<ContainerType> {
        match ty {
            Type::Seq(id) => self.sequences.get(id.index()).copied(),
            Type::Store(id) => self.stores.get(id.index()).copied(),
            Type::Events(id) => self.event_batches.get(id.index()).copied(),
            Type::Scheduler(id) => self.schedulers.get(id.index()).copied(),
            _ => None,
        }
    }

    pub fn timed(&self, id: TimedTypeId) -> Option<TimedType> {
        self.timed.get(id.index()).copied()
    }

    pub fn event(&self, id: EventTypeId) -> Option<EventType> {
        self.event_types.get(id.index()).copied()
    }

    pub fn option(&self, id: OptionTypeId) -> Option<OptionType> {
        self.options.get(id.index()).copied()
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
        self.define_function_with_generics(
            name,
            Vec::new(),
            parameter_types,
            parameter_spans,
            result,
            span,
        )
    }

    pub fn define_function_with_generics(
        &mut self,
        name: impl Into<String>,
        generic_parameters: Vec<TypedGenericParameter>,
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
            generic_parameters,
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
