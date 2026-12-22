use std::collections::{BTreeMap, BTreeSet};

use crate::{
    SourceSpan,
    event::{
        EVENT_METADATA_LEAVES, EventDirection, EventScalarType, EventStreamDescriptor, QueueId,
        fixed_current_budget_bytes, loop_frame_budget_bytes, loop_snapshot_budget_bytes,
        queue_descriptor_budget, record_budget_layout, seq_budget_bytes, store_budget_bytes,
    },
    ir::{
        CallOrigin, CompareOp, ControlId, ControlRegion, Node, NodeId, NodeOp, NodeOrigin,
        RuntimeMatchArm, SequenceDescriptor, StateGroupId, StoreDescriptor, ValueType, WordOp,
    },
    module::ModuleId,
    sema::{
        BindingId, BuiltinId, ConstArgument, ConstParameterId, ContainerType, EMIT_RESULT_BYTES,
        EventField, FieldId, FunctionId, GenericArgument, LayoutContext, OptionType, StreamId,
        SymbolStorage, TimedField, TimedType, Type, TypeId, TypeParameterId, TypedBinding,
        TypedEventDecl, TypedExpr, TypedExprKind, TypedFunction, TypedInlineReducer,
        TypedModuleGraph, TypedPattern, TypedPatternKind, TypedProgram, TypedTopDecl, VariantId,
        checked_delay_frames, layout_of,
    },
    syntax::{BinaryOp, TypeName},
};

use super::{Graph, IrVerifyError, LazyRegion, graph::const_float_value};

#[derive(Clone)]
struct ModuleLowering<'a> {
    program: &'a TypedModuleGraph,
    binding_definitions: BTreeMap<BindingId, ModuleId>,
    function_definitions: BTreeMap<FunctionId, ModuleId>,
    instantiated: BTreeSet<ModuleId>,
}

#[derive(Clone, Debug)]
struct LoweredInlineFunction {
    reducer: TypedInlineReducer,
    type_arguments: BTreeMap<TypeParameterId, Type>,
    const_arguments: BTreeMap<ConstParameterId, ConstArgument>,
}

#[derive(Clone, Debug)]
enum LoweredValue {
    Node(NodeId),
    Record {
        record: TypeId,
        fields: Vec<(FieldId, LoweredValue)>,
    },
    Variant {
        variant: VariantId,
        fields: Vec<(FieldId, LoweredValue)>,
    },
    RuntimeVariant {
        parent: TypeId,
        tag: NodeId,
        constructors: Vec<(VariantId, Vec<(FieldId, LoweredValue)>)>,
    },
    Sequence {
        id: usize,
        elements: Vec<LoweredValue>,
    },
    Events(usize),
    Scheduler(usize),
    Event {
        id: NodeId,
        at: NodeId,
        sequence: NodeId,
        payload: Box<LoweredValue>,
    },
    Timed {
        at: NodeId,
        payload: Box<LoweredValue>,
    },
    Option {
        tag: NodeId,
        payload: Box<LoweredValue>,
    },
    Store(usize),
    InlineFunction(LoweredInlineFunction),
}

impl LoweredValue {
    fn into_node(self) -> NodeId {
        match self {
            Self::Node(id) => id,
            _ => panic!("a primitive IR node was required after structured lowering"),
        }
    }
}

struct Lowering<'a> {
    nodes: Vec<Node>,
    node_types: BTreeMap<NodeId, ValueType>,
    next_id: usize,
    roots: Vec<NodeId>,
    bindings: BTreeMap<BindingId, LoweredValue>,
    functions: Vec<&'a TypedFunction>,
    call_stack: Vec<CallOrigin>,
    modules: Option<ModuleLowering<'a>>,
    sample_rate: u32,
    next_feedback_group: usize,
    next_control: usize,
    symbols: SymbolStorage,
    type_arguments: BTreeMap<TypeParameterId, Type>,
    const_arguments: BTreeMap<ConstParameterId, ConstArgument>,
    store_templates: Vec<LoweredValue>,
    stores: Vec<StoreDescriptor>,
    sequence_templates: Vec<LoweredValue>,
    sequences: Vec<SequenceDescriptor>,
    events: Vec<EventStreamDescriptor>,
    event_indices: BTreeMap<StreamId, usize>,
    next_emit: usize,
    event_memory_bytes: usize,
    control_bytes: usize,
    event_memory_overflow_span: Option<SourceSpan>,
    last_capacity_span: Option<SourceSpan>,
}

fn push_node(
    lowering: &mut Lowering,
    op: NodeOp,
    result_type: ValueType,
    primary: SourceSpan,
) -> NodeId {
    let id = NodeId::new(lowering.next_id);
    lowering.next_id += 1;
    lowering.node_types.insert(id, result_type);
    let origin = NodeOrigin {
        primary,
        inlined_from: lowering.call_stack.iter().rev().copied().collect(),
    };

    lowering.nodes.push(Node {
        id,
        op,
        result_type,
        origin,
    });

    id
}

fn restore_bindings(lowering: &mut Lowering, saved: Vec<(BindingId, Option<LoweredValue>)>) {
    for (id, previous) in saved.into_iter().rev() {
        if let Some(previous) = previous {
            lowering.bindings.insert(id, previous);
        } else {
            lowering.bindings.remove(&id);
        }
    }
}

fn push_roots(value: &LoweredValue, lowering: &mut Lowering) {
    match value {
        LoweredValue::Node(id) => lowering.roots.push(*id),
        LoweredValue::Record { fields, .. } | LoweredValue::Variant { fields, .. } => {
            for (_, value) in fields {
                push_roots(value, lowering);
            }
        }
        LoweredValue::RuntimeVariant {
            tag, constructors, ..
        } => {
            lowering.roots.push(*tag);
            for (_, fields) in constructors {
                for (_, value) in fields {
                    push_roots(value, lowering);
                }
            }
        }
        LoweredValue::Sequence { elements, .. } => {
            for element in elements {
                push_roots(element, lowering);
            }
        }
        LoweredValue::Events(_) | LoweredValue::Scheduler(_) => {}
        LoweredValue::Event {
            id,
            at,
            sequence,
            payload,
        } => {
            lowering.roots.extend([*id, *at, *sequence]);
            push_roots(payload, lowering);
        }
        LoweredValue::Timed { at, payload } | LoweredValue::Option { tag: at, payload } => {
            lowering.roots.push(*at);
            push_roots(payload, lowering);
        }
        LoweredValue::Store(_) | LoweredValue::InlineFunction(_) => {}
    }
}

fn event_payload_leaves(ty: Type, symbols: &SymbolStorage, leaves: &mut Vec<EventScalarType>) {
    match ty {
        Type::Sig => leaves.push(EventScalarType::Sig),
        Type::Sig64 => leaves.push(EventScalarType::Sig64),
        Type::U64 | Type::EventId => leaves.push(EventScalarType::U64),
        Type::Bool => leaves.push(EventScalarType::Bool),
        Type::Record(id) => {
            let declaration = symbols.get_type(id).expect("event record declaration");
            let crate::sema::TypedTypeDeclKind::Record(fields) = &declaration.kind else {
                panic!("event record type must have record fields")
            };
            for field in fields {
                event_payload_leaves(field.ty, symbols, leaves);
            }
        }
        Type::Variant(id) => {
            leaves.push(EventScalarType::U64);
            let declaration = symbols.get_type(id).expect("event variant declaration");
            let crate::sema::TypedTypeDeclKind::Variant(variants) = &declaration.kind else {
                panic!("event variant type must have constructors")
            };
            for variant in variants {
                for field in variant.fields.as_deref().unwrap_or(&[]) {
                    event_payload_leaves(field.ty, symbols, leaves);
                }
            }
        }
        Type::Option(id) => {
            leaves.push(EventScalarType::U64);
            event_payload_leaves(
                symbols
                    .option(id)
                    .expect("event Option declaration")
                    .payload,
                symbols,
                leaves,
            );
        }
        Type::Float
        | Type::Stereo
        | Type::Unit
        | Type::Parameter(_)
        | Type::InlineFunction(_)
        | Type::Seq(_)
        | Type::Store(_)
        | Type::Events(_)
        | Type::Scheduler(_)
        | Type::Event(_)
        | Type::Timed(_) => panic!("checked event payload must have runtime leaves"),
    }
}

fn value_type_budget_pair(ty: ValueType) -> (usize, usize) {
    match ty {
        ValueType::Float | ValueType::Sig64 | ValueType::U64 => (8, 8),
        ValueType::Sig => (4, 4),
        ValueType::Bool => (1, 1),
        ValueType::Stereo => (16, 8),
        ValueType::Unit => (0, 1),
    }
}

fn leaf_types_budget_size(leaf_types: &[ValueType]) -> Option<usize> {
    let pairs = leaf_types
        .iter()
        .map(|ty| value_type_budget_pair(*ty))
        .collect::<Vec<_>>();
    record_budget_layout(&pairs).map(|pair| pair.0)
}

fn add_event_memory(lowering: &mut Lowering, amount: Option<usize>, span: SourceSpan) {
    match amount.and_then(|amount| lowering.event_memory_bytes.checked_add(amount)) {
        Some(total) => lowering.event_memory_bytes = total,
        None => {
            if lowering.event_memory_overflow_span.is_none() {
                lowering.event_memory_overflow_span = Some(span);
            }
            lowering.event_memory_bytes = usize::MAX;
        }
    }
}

fn finish_event_memory(
    lowering: &Lowering,
    fallback_span: SourceSpan,
) -> (usize, Option<SourceSpan>) {
    if let Some(span) = lowering.event_memory_overflow_span {
        return (usize::MAX, Some(span));
    }
    let total = fixed_current_budget_bytes(lowering.events.len()).and_then(|fixed| {
        lowering
            .event_memory_bytes
            .checked_add(lowering.control_bytes)?
            .checked_add(fixed)
    });
    match total {
        Some(total) => (total, None),
        None => (
            usize::MAX,
            Some(lowering.last_capacity_span.unwrap_or(fallback_span)),
        ),
    }
}

fn event_size_overflow_diagnostic(span: SourceSpan) -> crate::Diagnostic {
    crate::Diagnostic::error(
        crate::ErrorCode::InvalidCapacity,
        "bounded value layout size overflow",
        crate::DiagnosticLabel::new(span, "bounded value layout size overflow"),
    )
}

fn capacity_annotation_span(declaration: &TypedEventDecl) -> SourceSpan {
    if let TypeName::Applied { arguments, .. } = &declaration.annotation.kind
        && let Some(argument) = arguments.get(1)
    {
        return argument.span;
    }
    declaration.annotation.span
}

fn account_event_declaration(declaration: &TypedEventDecl, lowering: &mut Lowering) -> usize {
    let definition = context_container(declaration.ty, lowering);
    let ConstArgument::Value(capacity) = definition.capacity else {
        panic!("event declaration capacity must be concrete")
    };
    let payload = layout_of(
        definition.element,
        LayoutContext::EventPayload,
        &lowering.symbols,
    )
    .expect("checked event payload layout");
    let capacity_span = capacity_annotation_span(declaration);
    lowering.last_capacity_span = Some(capacity_span);
    let index = lowering.events.len();
    lowering.event_indices.insert(declaration.id, index);
    let mut payload_leaves = Vec::new();
    event_payload_leaves(definition.element, &lowering.symbols, &mut payload_leaves);
    let direction = match declaration.direction {
        crate::syntax::EventDirection::Input => EventDirection::Input,
        crate::syntax::EventDirection::Output => EventDirection::Output,
        crate::syntax::EventDirection::Stream => EventDirection::Internal,
    };
    let descriptor = EventStreamDescriptor {
        id: QueueId::new(
            u32::try_from(declaration.id.index()).expect("checked event queue identity"),
        ),
        name: declaration.name.name.clone(),
        direction,
        capacity,
        payload_layout_bytes: payload.size,
        payload_leaves,
    };
    let budget = queue_descriptor_budget(&descriptor);
    lowering.events.push(descriptor);
    add_event_memory(lowering, budget, capacity_span);
    index
}

fn account_scheduler(value: &TypedExpr, lowering: &mut Lowering) -> LoweredValue {
    let Type::Scheduler(_) = current_type(value.ty, lowering) else {
        panic!("checked scheduler constructor must have Scheduler type")
    };
    let definition = context_container(value.ty, lowering);
    let ConstArgument::Value(capacity) = definition.capacity else {
        panic!("scheduler capacity must be concrete after monomorphization")
    };
    let payload = layout_of(
        definition.element,
        LayoutContext::EventPayload,
        &lowering.symbols,
    )
    .expect("checked scheduler payload layout");
    let index = lowering.events.len();
    let mut payload_leaves = Vec::new();
    event_payload_leaves(definition.element, &lowering.symbols, &mut payload_leaves);
    let descriptor = EventStreamDescriptor {
        id: QueueId::new(0),
        name: format!("scheduler{index}"),
        direction: EventDirection::Scheduler,
        capacity,
        payload_layout_bytes: payload.size,
        payload_leaves,
    };
    let budget = queue_descriptor_budget(&descriptor);
    lowering.events.push(descriptor);
    add_event_memory(lowering, budget, value.span);
    LoweredValue::Scheduler(index)
}

fn finalize_event_queues(events: &mut [EventStreamDescriptor]) {
    let stream_count = events
        .iter()
        .filter(|descriptor| descriptor.direction != EventDirection::Scheduler)
        .count();
    let mut scheduler = 0_usize;
    for descriptor in events {
        if descriptor.direction == EventDirection::Scheduler {
            let queue = stream_count
                .checked_add(scheduler)
                .and_then(|index| u32::try_from(index).ok())
                .expect("checked event queue identity");
            descriptor.id = QueueId::new(queue);
            scheduler += 1;
        }
    }
}

fn ensure_module(id: ModuleId, entry_program: &TypedProgram, lowering: &mut Lowering) {
    let Some(modules) = lowering.modules.as_mut() else {
        return;
    };
    if !modules.instantiated.insert(id) {
        return;
    }
    let module_program = modules.program;
    let module = module_program
        .get(id)
        .expect("a module reference must have a typed definition");

    for declaration in &module.declarations {
        match &declaration.declaration {
            TypedTopDecl::Binding(binding) => {
                let value = lower_expr(&binding.value, entry_program, lowering);
                lowering.bindings.insert(binding.id, value.clone());
                push_roots(&value, lowering);
            }
            TypedTopDecl::Event(declaration) => {
                let stream = account_event_declaration(declaration, lowering);
                lowering
                    .bindings
                    .insert(declaration.binding, LoweredValue::Events(stream));
            }
            TypedTopDecl::Function(_) | TypedTopDecl::Type(_) => {}
        }
    }
}

fn ensure_binding_definition(
    binding: BindingId,
    entry_program: &TypedProgram,
    lowering: &mut Lowering,
) {
    let module = lowering
        .modules
        .as_ref()
        .and_then(|modules| modules.binding_definitions.get(&binding).copied());
    if let Some(module) = module {
        ensure_module(module, entry_program, lowering);
    }
}

fn ensure_function_definition(
    function: FunctionId,
    entry_program: &TypedProgram,
    lowering: &mut Lowering,
) {
    let module = lowering
        .modules
        .as_ref()
        .and_then(|modules| modules.function_definitions.get(&function).copied());
    if let Some(module) = module {
        ensure_module(module, entry_program, lowering);
    }
}

fn lower_block(
    bindings: &[TypedBinding],
    result: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let mut saved = Vec::with_capacity(bindings.len());

    for binding in bindings {
        let value = lower_expr(&binding.value, program, lowering);
        let previous = lowering.bindings.insert(binding.id, value.clone());
        saved.push((binding.id, previous));
        push_roots(&value, lowering);
    }

    let result = lower_expr(result, program, lowering);
    restore_bindings(lowering, saved);
    result
}

fn instantiate_type(
    ty: Type,
    type_arguments: &BTreeMap<TypeParameterId, Type>,
    const_arguments: &BTreeMap<ConstParameterId, ConstArgument>,
    symbols: &mut SymbolStorage,
) -> Type {
    match ty {
        Type::Parameter(id) => type_arguments.get(&id).copied().unwrap_or(ty),
        Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_) => {
            let definition = symbols.container(ty).expect("interned container");
            let definition = ContainerType {
                element: instantiate_type(
                    definition.element,
                    type_arguments,
                    const_arguments,
                    symbols,
                ),
                capacity: match definition.capacity {
                    ConstArgument::Parameter(id) => const_arguments
                        .get(&id)
                        .copied()
                        .unwrap_or(definition.capacity),
                    ConstArgument::Value(_) => definition.capacity,
                },
            };
            match ty {
                Type::Seq(_) => Type::Seq(symbols.intern_sequence(definition)),
                Type::Store(_) => Type::Store(symbols.intern_store(definition)),
                Type::Events(_) => Type::Events(symbols.intern_events(definition)),
                Type::Scheduler(_) => Type::Scheduler(symbols.intern_scheduler(definition)),
                _ => unreachable!(),
            }
        }
        Type::Timed(id) => {
            let definition = symbols.timed(id).expect("interned Timed");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Timed(symbols.intern_timed(TimedType { payload }))
        }
        Type::Event(id) => {
            let definition = symbols.event(id).expect("interned Event");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Event(symbols.intern_event(crate::sema::EventType { payload }))
        }
        Type::Option(id) => {
            let definition = symbols.option(id).expect("interned Option");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Option(symbols.intern_option(OptionType { payload }))
        }
        Type::InlineFunction(id) => {
            let definition = symbols
                .inline_function(id)
                .expect("interned inline function")
                .clone();
            let parameters = definition
                .parameters
                .into_iter()
                .map(|parameter| {
                    instantiate_type(parameter, type_arguments, const_arguments, symbols)
                })
                .collect();
            let result =
                instantiate_type(definition.result, type_arguments, const_arguments, symbols);
            Type::InlineFunction(
                symbols
                    .intern_inline_function(crate::sema::InlineFunctionType { parameters, result }),
            )
        }
        _ => ty,
    }
}

fn current_type(ty: Type, lowering: &mut Lowering) -> Type {
    instantiate_type(
        ty,
        &lowering.type_arguments,
        &lowering.const_arguments,
        &mut lowering.symbols,
    )
}

fn lower_function_call(
    expression: &TypedExpr,
    function: FunctionId,
    generic_arguments: &[GenericArgument],
    arguments: &[TypedExpr],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let definition = *lowering
        .functions
        .get(function.index())
        .expect("a resolved function must have a typed definition");
    let mut saved = Vec::with_capacity(arguments.len());

    for (argument, parameter) in arguments.iter().zip(&definition.parameters) {
        let value = lower_expr(argument, program, lowering);
        push_roots(&value, lowering);
        let previous = lowering.bindings.insert(parameter.id, value);
        saved.push((parameter.id, previous));
    }

    let mut type_arguments = BTreeMap::new();
    let mut const_arguments = BTreeMap::new();
    for (parameter, argument) in definition.generic_parameters.iter().zip(generic_arguments) {
        match (parameter, argument) {
            (crate::sema::TypedGenericParameter::Type { id, .. }, GenericArgument::Type(ty)) => {
                let ty = instantiate_type(
                    *ty,
                    &lowering.type_arguments,
                    &lowering.const_arguments,
                    &mut lowering.symbols,
                );
                type_arguments.insert(*id, ty);
            }
            (
                crate::sema::TypedGenericParameter::Const { id, .. },
                GenericArgument::Const(ConstArgument::Value(value)),
            ) => {
                const_arguments.insert(*id, ConstArgument::Value(*value));
            }
            (
                crate::sema::TypedGenericParameter::Const { id, .. },
                GenericArgument::Const(ConstArgument::Parameter(parameter)),
            ) => {
                let capacity = lowering
                    .const_arguments
                    .get(parameter)
                    .copied()
                    .unwrap_or(ConstArgument::Parameter(*parameter));
                const_arguments.insert(*id, capacity);
            }
            _ => panic!("checked generic arguments must match their parameters"),
        }
    }
    let saved_types = std::mem::replace(&mut lowering.type_arguments, type_arguments);
    let saved_consts = std::mem::replace(&mut lowering.const_arguments, const_arguments);

    ensure_function_definition(function, program, lowering);
    let call = CallOrigin {
        function,
        call_span: expression.span,
    };
    lowering.call_stack.push(call);
    let result = lower_expr(&definition.body, program, lowering);
    let popped = lowering.call_stack.pop();
    debug_assert_eq!(popped, Some(call));

    restore_bindings(lowering, saved);
    lowering.type_arguments = saved_types;
    lowering.const_arguments = saved_consts;
    result
}

fn lower_feedback(
    value: &TypedExpr,
    id: BindingId,
    initial: &TypedExpr,
    body: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    let result_type = match value.ty {
        Type::Sig => ValueType::Sig,
        Type::Sig64 => ValueType::Sig64,
        Type::U64 => ValueType::U64,
        _ => panic!("checked feedback must have numeric result"),
    };
    let initial_node = lower_primitive_expr(initial, program, lowering);
    let read = push_node(
        lowering,
        NodeOp::FeedbackRead {
            initial: initial_node,
        },
        result_type,
        value.span,
    );
    let previous = lowering.bindings.insert(id, LoweredValue::Node(read));
    let body_value = lower_primitive_expr(body, program, lowering);
    let write_origin = match &body.kind {
        TypedExprKind::Block { result, .. } => result.span,
        _ => body.span,
    };
    let write = push_node(
        lowering,
        NodeOp::FeedbackWrite {
            state: read,
            value: body_value,
        },
        result_type,
        write_origin,
    );

    restore_bindings(lowering, vec![(id, previous)]);

    write
}

fn record_value_type(ty: Type) -> ValueType {
    match ty {
        Type::Sig => ValueType::Sig,
        Type::Sig64 => ValueType::Sig64,
        Type::U64 => ValueType::U64,
        _ => panic!("checked record feedback state must be numeric"),
    }
}

fn push_group_output_nodes(value: &LoweredValue, outputs: &mut Vec<NodeId>) {
    match value {
        LoweredValue::Node(id) => outputs.push(*id),
        LoweredValue::Record { fields, .. } => {
            for (_, value) in fields {
                push_group_output_nodes(value, outputs);
            }
        }
        _ => panic!("record feedback output must contain only primitive record leaves"),
    }
}

fn lower_record_feedback(
    value: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let TypedExprKind::RecordFeedback {
        id,
        record,
        fields,
        initial,
        body,
        ..
    } = &value.kind
    else {
        panic!("record feedback expression was required");
    };
    let group = StateGroupId::new(lowering.next_feedback_group);
    lowering.next_feedback_group += 1;
    let TypedExprKind::Record {
        fields: initial_fields,
        ..
    } = &initial.kind
    else {
        panic!("checked record feedback initial must remain a constructor");
    };
    let mut initial_values = Vec::with_capacity(initial_fields.len());
    for field in initial_fields {
        let initial_expression = match &field.value.kind {
            TypedExprKind::LiftFloatToSig(inner) | TypedExprKind::LiftFloatToSig64(inner) => inner,
            _ => &field.value,
        };
        initial_values.push((
            field.field,
            lower_expr(initial_expression, program, lowering),
        ));
    }

    let mut previous_fields = Vec::with_capacity(fields.len());
    let mut read_states = Vec::with_capacity(fields.len());
    for (field_index, field) in fields.iter().enumerate() {
        let initial = initial_values
            .iter()
            .find(|(id, _)| *id == field.id)
            .expect("checked initial must contain every state field")
            .1
            .clone()
            .into_node();
        let read = push_node(
            lowering,
            NodeOp::FeedbackGroupRead {
                group,
                field: field_index,
                initial,
            },
            record_value_type(field.ty),
            value.span,
        );
        previous_fields.push((field.id, LoweredValue::Node(read)));
        read_states.push(read);
    }

    let mut saved = vec![(
        *id,
        lowering.bindings.insert(
            *id,
            LoweredValue::Record {
                record: *record,
                fields: previous_fields,
            },
        ),
    )];
    let TypedExprKind::Block { bindings, result } = &body.kind else {
        panic!("checked record feedback body must remain a block");
    };
    for binding in bindings {
        let binding_value = lower_expr(&binding.value, program, lowering);
        let previous = lowering.bindings.insert(binding.id, binding_value.clone());
        saved.push((binding.id, previous));
        push_roots(&binding_value, lowering);
    }
    let TypedExprKind::Step { output, next } = &result.kind else {
        panic!("checked record feedback body must end with step");
    };
    let output = lower_expr(output, program, lowering);
    let next_span = next.span;
    let next = lower_expr(next, program, lowering);
    let LoweredValue::Record {
        record: next_record,
        fields: next_fields,
    } = &next
    else {
        panic!("checked record feedback next must remain a record");
    };
    assert_eq!(*next_record, *record, "checked next state type must match");

    let mut outputs = Vec::new();
    push_group_output_nodes(&output, &mut outputs);
    let mut writes = Vec::with_capacity(fields.len());
    for (field_index, field) in fields.iter().enumerate() {
        let next_value = next_fields
            .iter()
            .find(|(id, _)| *id == field.id)
            .expect("checked next must contain every state field")
            .1
            .clone()
            .into_node();
        writes.push(push_node(
            lowering,
            NodeOp::FeedbackGroupWrite {
                group,
                field: field_index,
                state: read_states[field_index],
                value: next_value,
            },
            record_value_type(field.ty),
            next_span,
        ));
    }
    let commit = push_node(
        lowering,
        NodeOp::FeedbackGroupCommit {
            group,
            fields: writes,
            outputs,
        },
        ValueType::Unit,
        result.span,
    );
    lowering.roots.push(commit);
    restore_bindings(lowering, saved);
    output
}

fn node_result_type(lowering: &Lowering, id: NodeId) -> ValueType {
    lowering.node_types[&id]
}

fn zero_value(ty: Type, span: SourceSpan, lowering: &mut Lowering) -> LoweredValue {
    match ty {
        Type::Float => LoweredValue::Node(push_node(
            lowering,
            NodeOp::ConstFloat(0.0),
            ValueType::Float,
            span,
        )),
        Type::Sig => {
            let value = zero_value(Type::Float, span, lowering).into_node();
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::LiftFloatToSig(value),
                ValueType::Sig,
                span,
            ))
        }
        Type::Sig64 => {
            let value = zero_value(Type::Float, span, lowering).into_node();
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::LiftFloatToSig64(value),
                ValueType::Sig64,
                span,
            ))
        }
        Type::U64 | Type::EventId => LoweredValue::Node(push_node(
            lowering,
            NodeOp::ConstU64(0),
            ValueType::U64,
            span,
        )),
        Type::Bool => LoweredValue::Node(push_node(
            lowering,
            NodeOp::ConstBool(false),
            ValueType::Bool,
            span,
        )),
        Type::Stereo => {
            let left = zero_value(Type::Sig, span, lowering).into_node();
            let right = zero_value(Type::Sig, span, lowering).into_node();
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::Stereo(left, right),
                ValueType::Stereo,
                span,
            ))
        }
        Type::Record(record) => {
            let declaration = lowering
                .symbols
                .get_type(record)
                .expect("record type")
                .clone();
            let crate::sema::TypedTypeDeclKind::Record(fields) = declaration.kind else {
                unreachable!()
            };
            LoweredValue::Record {
                record,
                fields: fields
                    .into_iter()
                    .map(|field| {
                        let ty = field.ty;
                        let id = field.id;
                        (id, zero_value(ty, span, lowering))
                    })
                    .collect(),
            }
        }
        Type::Variant(parent) => {
            let tag = push_node(lowering, NodeOp::ConstU64(0), ValueType::U64, span);
            let constructors = zero_variant_constructors(parent, span, lowering);
            LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors,
            }
        }
        Type::Option(id) => {
            let payload = lowering.symbols.option(id).expect("Option type").payload;
            let tag = push_node(lowering, NodeOp::ConstU64(0), ValueType::U64, span);
            LoweredValue::Option {
                tag,
                payload: Box::new(zero_value(payload, span, lowering)),
            }
        }
        Type::Timed(id) => {
            let payload = lowering.symbols.timed(id).expect("Timed type").payload;
            let at = push_node(lowering, NodeOp::ConstU64(0), ValueType::U64, span);
            LoweredValue::Timed {
                at,
                payload: Box::new(zero_value(payload, span, lowering)),
            }
        }
        Type::Event(id) => {
            let payload = lowering.symbols.event(id).expect("Event type").payload;
            let mut zero = || push_node(lowering, NodeOp::ConstU64(0), ValueType::U64, span);
            LoweredValue::Event {
                id: zero(),
                at: zero(),
                sequence: zero(),
                payload: Box::new(zero_value(payload, span, lowering)),
            }
        }
        Type::Parameter(_)
        | Type::InlineFunction(_)
        | Type::Seq(_)
        | Type::Store(_)
        | Type::Events(_)
        | Type::Scheduler(_)
        | Type::Unit => {
            panic!("nested or unresolved bounded values do not have runtime zero leaves")
        }
    }
}

fn zero_variant_constructors(
    parent: TypeId,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> Vec<(VariantId, Vec<(FieldId, LoweredValue)>)> {
    let declaration = lowering
        .symbols
        .get_type(parent)
        .expect("variant type")
        .clone();
    let crate::sema::TypedTypeDeclKind::Variant(variants) = declaration.kind else {
        unreachable!()
    };
    variants
        .into_iter()
        .map(|variant| {
            let fields = variant.fields.unwrap_or_default();
            let variant_id = variant.id;
            let fields = fields
                .into_iter()
                .map(|field| {
                    let ty = field.ty;
                    let id = field.id;
                    (id, zero_value(ty, span, lowering))
                })
                .collect();
            (variant_id, fields)
        })
        .collect()
}

fn runtime_variant(value: LoweredValue, span: SourceSpan, lowering: &mut Lowering) -> LoweredValue {
    let LoweredValue::Variant { variant, fields } = value else {
        return value;
    };
    let parent = lowering
        .symbols
        .get_variant(variant)
        .expect("variant")
        .parent;
    let declaration = lowering
        .symbols
        .get_type(parent)
        .expect("variant type")
        .clone();
    let crate::sema::TypedTypeDeclKind::Variant(variants) = declaration.kind else {
        unreachable!()
    };
    let position = variants
        .iter()
        .position(|candidate| candidate.id == variant)
        .expect("variant belongs to its parent");
    let mut fields = Some(fields);
    let constructors = variants
        .into_iter()
        .map(|constructor| {
            let constructor_id = constructor.id;
            let constructor_fields = if constructor_id == variant {
                fields
                    .take()
                    .expect("active variant fields are consumed once")
            } else {
                constructor
                    .fields
                    .unwrap_or_default()
                    .into_iter()
                    .map(|field| {
                        let ty = field.ty;
                        let id = field.id;
                        (id, zero_value(ty, span, lowering))
                    })
                    .collect()
            };
            (constructor_id, constructor_fields)
        })
        .collect();
    let tag = push_node(
        lowering,
        NodeOp::ConstU64(position as u64),
        ValueType::U64,
        span,
    );
    LoweredValue::RuntimeVariant {
        parent,
        tag,
        constructors,
    }
}

fn store_compatible(
    value: LoweredValue,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    match value {
        LoweredValue::Variant { variant, fields } => {
            let fields = fields
                .into_iter()
                .map(|(id, value)| (id, store_compatible(value, span, lowering)))
                .collect();
            runtime_variant(LoweredValue::Variant { variant, fields }, span, lowering)
        }
        LoweredValue::Record { record, fields } => LoweredValue::Record {
            record,
            fields: fields
                .into_iter()
                .map(|(id, value)| (id, store_compatible(value, span, lowering)))
                .collect(),
        },
        LoweredValue::RuntimeVariant {
            parent,
            tag,
            constructors,
        } => LoweredValue::RuntimeVariant {
            parent,
            tag,
            constructors: constructors
                .into_iter()
                .map(|(variant, fields)| {
                    (
                        variant,
                        fields
                            .into_iter()
                            .map(|(id, value)| (id, store_compatible(value, span, lowering)))
                            .collect(),
                    )
                })
                .collect(),
        },
        LoweredValue::Timed { at, payload } => LoweredValue::Timed {
            at,
            payload: Box::new(store_compatible(*payload, span, lowering)),
        },
        LoweredValue::Option { tag, payload } => LoweredValue::Option {
            tag,
            payload: Box::new(store_compatible(*payload, span, lowering)),
        },
        value => value,
    }
}

fn flatten_leaves(value: &LoweredValue, leaves: &mut Vec<NodeId>) {
    match value {
        LoweredValue::Node(id) => leaves.push(*id),
        LoweredValue::Record { fields, .. } | LoweredValue::Variant { fields, .. } => {
            for (_, value) in fields {
                flatten_leaves(value, leaves);
            }
        }
        LoweredValue::RuntimeVariant {
            tag, constructors, ..
        } => {
            leaves.push(*tag);
            for (_, fields) in constructors {
                for (_, value) in fields {
                    flatten_leaves(value, leaves);
                }
            }
        }
        LoweredValue::Timed { at, payload } | LoweredValue::Option { tag: at, payload } => {
            leaves.push(*at);
            flatten_leaves(payload, leaves);
        }
        LoweredValue::Sequence { .. }
        | LoweredValue::Store(_)
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::Event { .. }
        | LoweredValue::InlineFunction(_) => {
            panic!("nested containers cannot be Store elements")
        }
    }
}

fn flatten_initial_leaves(value: &LoweredValue, lowering: &Lowering, leaves: &mut Vec<NodeId>) {
    match value {
        LoweredValue::Node(node) => match &lowering
            .nodes
            .iter()
            .find(|candidate| candidate.id == *node)
            .expect("lowered Store initial must have a node")
            .op
        {
            NodeOp::LiftFloatToSig(inner) | NodeOp::LiftFloatToSig64(inner) => {
                leaves.push(*inner);
            }
            _ => leaves.push(*node),
        },
        LoweredValue::Record { fields, .. } | LoweredValue::Variant { fields, .. } => {
            for (_, value) in fields {
                flatten_initial_leaves(value, lowering, leaves);
            }
        }
        LoweredValue::RuntimeVariant {
            tag, constructors, ..
        } => {
            leaves.push(*tag);
            for (_, fields) in constructors {
                for (_, value) in fields {
                    flatten_initial_leaves(value, lowering, leaves);
                }
            }
        }
        LoweredValue::Timed { at, payload } | LoweredValue::Option { tag: at, payload } => {
            leaves.push(*at);
            flatten_initial_leaves(payload, lowering, leaves);
        }
        LoweredValue::Sequence { .. }
        | LoweredValue::Store(_)
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::Event { .. }
        | LoweredValue::InlineFunction(_) => {
            panic!("nested containers cannot be Store elements")
        }
    }
}

fn select_runtime_value(
    condition: NodeId,
    left: LoweredValue,
    right: LoweredValue,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    let left = runtime_variant(left, span, lowering);
    let right = runtime_variant(right, span, lowering);
    match (left, right) {
        (LoweredValue::Node(left), LoweredValue::Node(right)) => {
            let result_type = node_result_type(lowering, left);
            assert_eq!(result_type, node_result_type(lowering, right));
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::Select {
                    condition,
                    when_true: left,
                    when_false: right,
                },
                result_type,
                span,
            ))
        }
        (
            LoweredValue::Record {
                record: left_record,
                fields: left_fields,
            },
            LoweredValue::Record {
                record: right_record,
                fields: right_fields,
            },
        ) => {
            assert_eq!(left_record, right_record);
            assert_eq!(left_fields.len(), right_fields.len());
            let fields = left_fields
                .into_iter()
                .zip(right_fields)
                .map(|((left_id, left), (right_id, right))| {
                    assert_eq!(left_id, right_id);
                    (
                        left_id,
                        select_runtime_value(condition, left, right, span, lowering),
                    )
                })
                .collect();
            LoweredValue::Record {
                record: left_record,
                fields,
            }
        }
        (
            LoweredValue::RuntimeVariant {
                parent: left_parent,
                tag: left_tag,
                constructors: left_constructors,
            },
            LoweredValue::RuntimeVariant {
                parent: right_parent,
                tag: right_tag,
                constructors: right_constructors,
            },
        ) => {
            assert_eq!(left_parent, right_parent);
            assert_eq!(left_constructors.len(), right_constructors.len());
            let tag = select_runtime_value(
                condition,
                LoweredValue::Node(left_tag),
                LoweredValue::Node(right_tag),
                span,
                lowering,
            )
            .into_node();
            let constructors = left_constructors
                .into_iter()
                .zip(right_constructors)
                .map(
                    |((left_variant, left_fields), (right_variant, right_fields))| {
                        assert_eq!(left_variant, right_variant);
                        assert_eq!(left_fields.len(), right_fields.len());
                        let fields = left_fields
                            .into_iter()
                            .zip(right_fields)
                            .map(|((left_id, left), (right_id, right))| {
                                assert_eq!(left_id, right_id);
                                (
                                    left_id,
                                    select_runtime_value(condition, left, right, span, lowering),
                                )
                            })
                            .collect();
                        (left_variant, fields)
                    },
                )
                .collect();
            LoweredValue::RuntimeVariant {
                parent: left_parent,
                tag,
                constructors,
            }
        }
        (
            LoweredValue::Option {
                tag: left_tag,
                payload: left_payload,
            },
            LoweredValue::Option {
                tag: right_tag,
                payload: right_payload,
            },
        ) => {
            let tag = select_runtime_value(
                condition,
                LoweredValue::Node(left_tag),
                LoweredValue::Node(right_tag),
                span,
                lowering,
            )
            .into_node();
            let payload =
                select_runtime_value(condition, *left_payload, *right_payload, span, lowering);
            LoweredValue::Option {
                tag,
                payload: Box::new(payload),
            }
        }
        _ => panic!("checked select_value branches must have identical runtime layouts"),
    }
}

fn lower_bounded_builtin(
    value: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let TypedExprKind::BuiltinCall {
        builtin, arguments, ..
    } = &value.kind
    else {
        unreachable!()
    };
    match *builtin {
        BuiltinId::SELECT_VALUE => {
            let condition = lower_primitive_expr(&arguments[0], program, lowering);
            let left = lower_expr(&arguments[1], program, lowering);
            let right = lower_expr(&arguments[2], program, lowering);
            lowering.roots.push(condition);
            push_roots(&left, lowering);
            push_roots(&right, lowering);
            let left = store_compatible(left, value.span, lowering);
            let right = store_compatible(right, value.span, lowering);
            select_runtime_value(condition, left, right, value.span, lowering)
        }
        BuiltinId::SEQ_GET => {
            let sequence = lower_expr(&arguments[0], program, lowering);
            let index = lower_primitive_expr(&arguments[1], program, lowering);
            let LoweredValue::Sequence { id, .. } = sequence else {
                panic!("checked seq_get requires a sequence")
            };
            let capacity = lowering.sequences[id].capacity;
            let checked = push_node(
                lowering,
                NodeOp::BoundsCheck {
                    index,
                    store: None,
                    capacity,
                },
                ValueType::U64,
                value.span,
            );
            lowering.roots.push(checked);
            let template = lowering.sequence_templates[id].clone();
            replace_sequence_leaves(template, id, checked, &mut 0, value.span, lowering)
        }
        BuiltinId::STORE_FROM_SEQ => {
            let initial = lower_expr(&arguments[0], program, lowering);
            push_roots(&initial, lowering);
            let LoweredValue::Sequence { elements, .. } = initial else {
                panic!("checked store_from_seq requires a sequence")
            };
            let element_type = context_element_type(arguments[0].ty, lowering);
            let template = zero_value(element_type, value.span, lowering);
            push_roots(&template, lowering);
            let mut initial_nodes = Vec::new();
            for element in elements {
                let element = store_compatible(element, value.span, lowering);
                push_roots(&element, lowering);
                flatten_initial_leaves(&element, lowering, &mut initial_nodes);
            }
            let mut template_leaves = Vec::new();
            flatten_leaves(&template, &mut template_leaves);
            let store = lowering.stores.len();
            let capacity = match context_container(arguments[0].ty, lowering).capacity {
                ConstArgument::Value(value) => value,
                ConstArgument::Parameter(_) => panic!("store capacity must be concrete"),
            };
            let leaf_types = template_leaves
                .iter()
                .map(|node| node_result_type(lowering, *node))
                .collect();
            lowering.roots.extend(initial_nodes.iter().copied());
            lowering.stores.push(StoreDescriptor {
                capacity,
                leaves_per_element: template_leaves.len(),
                leaf_types,
                initial: initial_nodes,
            });
            lowering.store_templates.push(template);
            let element_size = leaf_types_budget_size(&lowering.stores[store].leaf_types);
            let budget = element_size.and_then(|size| store_budget_bytes(size, capacity));
            add_event_memory(lowering, budget, value.span);
            LoweredValue::Store(store)
        }
        BuiltinId::STORE_GET => {
            let store = lower_expr(&arguments[0], program, lowering);
            let LoweredValue::Store(store) = store else {
                panic!("checked store_get requires a Store")
            };
            let index = lower_primitive_expr(&arguments[1], program, lowering);
            let capacity = lowering.stores[store].capacity;
            let checked = push_node(
                lowering,
                NodeOp::BoundsCheck {
                    index,
                    store: Some(store),
                    capacity,
                },
                ValueType::U64,
                value.span,
            );
            lowering.roots.push(checked);
            let template = lowering.store_templates[store].clone();
            replace_store_leaves(template, store, checked, &mut 0, value.span, lowering)
        }
        BuiltinId::STORE_SET => {
            let store = lower_expr(&arguments[0], program, lowering);
            let LoweredValue::Store(store) = store else {
                panic!("checked store_set requires a Store")
            };
            let index = lower_primitive_expr(&arguments[1], program, lowering);
            let new_value = lower_expr(&arguments[2], program, lowering);
            let new_value = store_compatible(new_value, value.span, lowering);
            let mut values = Vec::new();
            flatten_leaves(&new_value, &mut values);
            let commit = push_node(
                lowering,
                NodeOp::StoreSet {
                    store,
                    index,
                    values,
                },
                ValueType::Unit,
                value.span,
            );
            lowering.roots.push(commit);
            new_value
        }
        _ => unreachable!(),
    }
}

fn context_container(ty: Type, lowering: &mut Lowering) -> ContainerType {
    let ty = current_type(ty, lowering);
    lowering.symbols.container(ty).expect("container type")
}

fn context_element_type(ty: Type, lowering: &mut Lowering) -> Type {
    context_container(ty, lowering).element
}

fn replace_store_leaves(
    value: LoweredValue,
    store: usize,
    index: NodeId,
    leaf: &mut usize,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    match value {
        LoweredValue::Node(_) => {
            let position = *leaf;
            let result_type = lowering.stores[store].leaf_types[position];
            *leaf += 1;
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::StoreGet {
                    store,
                    index,
                    leaf: position,
                },
                result_type,
                span,
            ))
        }
        LoweredValue::Record { record, fields } => LoweredValue::Record {
            record,
            fields: fields
                .into_iter()
                .map(|(id, value)| {
                    (
                        id,
                        replace_store_leaves(value, store, index, leaf, span, lowering),
                    )
                })
                .collect(),
        },
        LoweredValue::RuntimeVariant {
            parent,
            tag,
            constructors,
        } => {
            let tag =
                replace_store_leaves(LoweredValue::Node(tag), store, index, leaf, span, lowering)
                    .into_node();
            LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors: constructors
                    .into_iter()
                    .map(|(variant, fields)| {
                        (
                            variant,
                            fields
                                .into_iter()
                                .map(|(id, value)| {
                                    (
                                        id,
                                        replace_store_leaves(
                                            value, store, index, leaf, span, lowering,
                                        ),
                                    )
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            }
        }
        LoweredValue::Timed { at, payload } => LoweredValue::Timed {
            at: replace_store_leaves(LoweredValue::Node(at), store, index, leaf, span, lowering)
                .into_node(),
            payload: Box::new(replace_store_leaves(
                *payload, store, index, leaf, span, lowering,
            )),
        },
        LoweredValue::Option { tag, payload } => LoweredValue::Option {
            tag: replace_store_leaves(LoweredValue::Node(tag), store, index, leaf, span, lowering)
                .into_node(),
            payload: Box::new(replace_store_leaves(
                *payload, store, index, leaf, span, lowering,
            )),
        },
        LoweredValue::Variant { .. }
        | LoweredValue::Sequence { .. }
        | LoweredValue::Store(_)
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::Event { .. }
        | LoweredValue::InlineFunction(_) => {
            panic!("Store template must contain only runtime-compatible leaves")
        }
    }
}

fn replace_sequence_leaves(
    value: LoweredValue,
    sequence: usize,
    index: NodeId,
    leaf: &mut usize,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    match value {
        LoweredValue::Node(_) => {
            let position = *leaf;
            let result_type = lowering.sequences[sequence].leaf_types[position];
            *leaf += 1;
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::SeqGet {
                    sequence,
                    index,
                    leaf: position,
                },
                result_type,
                span,
            ))
        }
        LoweredValue::Record { record, fields } => LoweredValue::Record {
            record,
            fields: fields
                .into_iter()
                .map(|(id, value)| {
                    (
                        id,
                        replace_sequence_leaves(value, sequence, index, leaf, span, lowering),
                    )
                })
                .collect(),
        },
        LoweredValue::RuntimeVariant {
            parent,
            tag,
            constructors,
        } => {
            let tag = replace_sequence_leaves(
                LoweredValue::Node(tag),
                sequence,
                index,
                leaf,
                span,
                lowering,
            )
            .into_node();
            LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors: constructors
                    .into_iter()
                    .map(|(variant, fields)| {
                        (
                            variant,
                            fields
                                .into_iter()
                                .map(|(id, value)| {
                                    (
                                        id,
                                        replace_sequence_leaves(
                                            value, sequence, index, leaf, span, lowering,
                                        ),
                                    )
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            }
        }
        LoweredValue::Timed { at, payload } => LoweredValue::Timed {
            at: replace_sequence_leaves(
                LoweredValue::Node(at),
                sequence,
                index,
                leaf,
                span,
                lowering,
            )
            .into_node(),
            payload: Box::new(replace_sequence_leaves(
                *payload, sequence, index, leaf, span, lowering,
            )),
        },
        LoweredValue::Option { tag, payload } => LoweredValue::Option {
            tag: replace_sequence_leaves(
                LoweredValue::Node(tag),
                sequence,
                index,
                leaf,
                span,
                lowering,
            )
            .into_node(),
            payload: Box::new(replace_sequence_leaves(
                *payload, sequence, index, leaf, span, lowering,
            )),
        },
        LoweredValue::Variant { .. }
        | LoweredValue::Sequence { .. }
        | LoweredValue::Store(_)
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::Event { .. }
        | LoweredValue::InlineFunction(_) => {
            panic!("Seq template must contain only runtime-compatible leaves")
        }
    }
}

fn lower_builtin(
    value: &TypedExpr,
    builtin: BuiltinId,
    arguments: &[TypedExpr],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    match builtin {
        BuiltinId::STEREO => {
            assert_eq!(
                arguments.len(),
                2,
                "stereo arity must be checked before lowering"
            );

            let left = lower_primitive_expr(&arguments[0], program, lowering);
            let right = lower_primitive_expr(&arguments[1], program, lowering);

            push_node(
                lowering,
                NodeOp::Stereo(left, right),
                ValueType::Stereo,
                value.span,
            )
        }
        BuiltinId::DELAY => {
            let input = lower_primitive_expr(&arguments[0], program, lowering);
            let seconds_expression = &arguments[1];
            let seconds = lower_primitive_expr(seconds_expression, program, lowering);
            let seconds_value = const_float_value(&lowering.nodes, seconds)
                .expect("delay seconds must be a checked compile-time Float");
            let frames =
                checked_delay_frames(seconds_expression.span, seconds_value, lowering.sample_rate)
                    .expect("delay seconds must be validated before lowering");

            push_node(
                lowering,
                NodeOp::Delay {
                    input,
                    seconds,
                    seconds_span: seconds_expression.span,
                    frames,
                },
                ValueType::Sig,
                value.span,
            )
        }
        _ => lower_stage7g_builtin(value, builtin, arguments, program, lowering),
    }
}

pub(crate) fn remap_lazy_region(
    region: &LazyRegion,
    remap: &mut dyn FnMut(NodeId) -> Result<NodeId, IrVerifyError>,
) -> Result<LazyRegion, IrVerifyError> {
    let mut nodes = Vec::with_capacity(region.nodes.len());
    for node in &region.nodes {
        let op = super::optimize::remap_op(&node.op, &mut *remap)?;
        nodes.push(Node {
            id: remap(node.id)?,
            op,
            result_type: node.result_type,
            origin: node.origin.clone(),
        });
    }
    Ok(LazyRegion {
        nodes,
        output: remap(region.output)?,
    })
}

fn lower_lazy_region(
    expression: &TypedExpr,
    program: &TypedProgram,
    lowering: &Lowering,
    start: usize,
) -> (LazyRegion, Vec<NodeId>, usize, bool) {
    let mut nested = Lowering {
        nodes: Vec::new(),
        node_types: lowering.node_types.clone(),
        next_id: start,
        roots: Vec::new(),
        bindings: lowering.bindings.clone(),
        functions: lowering.functions.clone(),
        call_stack: lowering.call_stack.clone(),
        modules: lowering.modules.clone(),
        sample_rate: lowering.sample_rate,
        next_feedback_group: lowering.next_feedback_group,
        next_control: lowering.next_control,
        symbols: lowering.symbols.clone(),
        type_arguments: lowering.type_arguments.clone(),
        const_arguments: lowering.const_arguments.clone(),
        store_templates: Vec::new(),
        stores: Vec::new(),
        sequence_templates: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_indices: BTreeMap::new(),
        next_emit: 0,
        event_memory_bytes: 0,
        control_bytes: 0,
        event_memory_overflow_span: None,
        last_capacity_span: None,
    };
    let output = lower_expr(expression, program, &mut nested).into_node();
    let has_store = !nested.stores.is_empty()
        || nested
            .events
            .iter()
            .any(|descriptor| descriptor.direction == EventDirection::Scheduler);
    (
        LazyRegion {
            nodes: nested.nodes,
            output,
        },
        nested.roots,
        nested.event_memory_bytes,
        has_store,
    )
}

fn lazy_region_len(region: &LazyRegion) -> usize {
    region.nodes.len()
        + region
            .nodes
            .iter()
            .map(|node| match &node.op {
                NodeOp::LazySelect {
                    when_true,
                    when_false,
                    ..
                } => lazy_region_len(when_true) + lazy_region_len(when_false),
                _ => 0,
            })
            .sum::<usize>()
}

fn lower_lazy_select(
    value: &TypedExpr,
    arguments: &[TypedExpr],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    let result_type = match value.ty {
        Type::Sig => ValueType::Sig,
        Type::Sig64 => ValueType::Sig64,
        Type::U64 => ValueType::U64,
        _ => panic!("lazy select must have numeric result"),
    };
    let condition = lower_primitive_expr(&arguments[0], program, lowering);
    let start = lowering.next_id;
    let (when_true, true_roots, true_bytes, true_has_store) =
        lower_lazy_region(&arguments[1], program, lowering, start);
    let (when_false, false_roots, false_bytes, false_has_store) = lower_lazy_region(
        &arguments[2],
        program,
        lowering,
        start + lazy_region_len(&when_true),
    );
    let pure = !true_has_store
        && !false_has_store
        && when_true
            .nodes
            .iter()
            .chain(&when_false.nodes)
            .all(|node| node.op.optimization_class() == super::OptimizationClass::Pure);
    if pure {
        add_event_memory(lowering, true_bytes.checked_add(false_bytes), value.span);
        lowering.roots.extend(true_roots);
        lowering.roots.extend(false_roots);
        lowering.next_id = start + lazy_region_len(&when_true) + lazy_region_len(&when_false);
        return push_node(
            lowering,
            NodeOp::LazySelect {
                condition,
                when_true,
                when_false,
            },
            result_type,
            value.span,
        );
    }

    let when_true = lower_primitive_expr(&arguments[1], program, lowering);
    let when_false = lower_primitive_expr(&arguments[2], program, lowering);
    push_node(
        lowering,
        NodeOp::Select {
            condition,
            when_true,
            when_false,
        },
        result_type,
        value.span,
    )
}

fn lower_stage7g_builtin(
    value: &TypedExpr,
    builtin: BuiltinId,
    arguments: &[TypedExpr],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    if matches!(
        builtin,
        BuiltinId::LAZY_SELECT32 | BuiltinId::LAZY_SELECT64 | BuiltinId::LAZY_SELECT_U64
    ) {
        return lower_lazy_select(value, arguments, program, lowering);
    }
    let result_type = match value.ty {
        Type::Sig => ValueType::Sig,
        Type::Sig64 => ValueType::Sig64,
        Type::U64 => ValueType::U64,
        Type::Bool => ValueType::Bool,
        _ => panic!("stage-7G builtin must have numeric result"),
    };
    if builtin == BuiltinId::SAMPLE_RATE {
        return push_node(lowering, NodeOp::SampleRate, result_type, value.span);
    }

    let input = |index: usize, lowering: &mut Lowering| {
        lower_primitive_expr(&arguments[index], program, lowering)
    };
    let unary = |op: fn(NodeId) -> NodeOp, lowering: &mut Lowering| {
        let input = input(0, lowering);
        push_node(lowering, op(input), result_type, value.span)
    };
    match builtin {
        BuiltinId::WIDE => unary(NodeOp::Wide, lowering),
        BuiltinId::WIDE_U64 => unary(NodeOp::WideU64, lowering),
        BuiltinId::NARROW => unary(NodeOp::Narrow, lowering),
        BuiltinId::NARROW_U64 => unary(NodeOp::NarrowU64, lowering),
        BuiltinId::U64 => unary(NodeOp::U64FromFloat, lowering),
        BuiltinId::ENSURE_FINITE32 | BuiltinId::ENSURE_FINITE64 => {
            unary(NodeOp::EnsureFinite, lowering)
        }
        BuiltinId::SIN32 | BuiltinId::SIN64 => unary(NodeOp::Sin, lowering),
        BuiltinId::COS32 | BuiltinId::COS64 => unary(NodeOp::Cos, lowering),
        BuiltinId::EXP64 => unary(NodeOp::Exp, lowering),
        BuiltinId::ABS64 => unary(NodeOp::Abs, lowering),
        BuiltinId::MIN32 | BuiltinId::MIN64 => {
            let left = input(0, lowering);
            let right = input(1, lowering);
            push_node(lowering, NodeOp::Min(left, right), result_type, value.span)
        }
        BuiltinId::MAX32 | BuiltinId::MAX64 => {
            let left = input(0, lowering);
            let right = input(1, lowering);
            push_node(lowering, NodeOp::Max(left, right), result_type, value.span)
        }
        BuiltinId::PHASE => {
            let frequency = input(0, lowering);
            push_node(
                lowering,
                NodeOp::Phase(frequency),
                result_type,
                arguments[0].span,
            )
        }
        BuiltinId::PHASE_WITH_RESET => {
            let reset = input(0, lowering);
            let frequency = input(1, lowering);
            push_node(
                lowering,
                NodeOp::PhaseWithReset { reset, frequency },
                result_type,
                arguments[1].span,
            )
        }
        BuiltinId::PHASE_STEP => {
            let frequency = input(0, lowering);
            push_node(
                lowering,
                NodeOp::PhaseStep(frequency),
                result_type,
                arguments[0].span,
            )
        }
        BuiltinId::SELECT32 | BuiltinId::SELECT64 | BuiltinId::SELECT_U64 => {
            let condition = input(0, lowering);
            let when_true = input(1, lowering);
            let when_false = input(2, lowering);
            push_node(
                lowering,
                NodeOp::Select {
                    condition,
                    when_true,
                    when_false,
                },
                result_type,
                value.span,
            )
        }
        BuiltinId::ENSURE => unary(NodeOp::Ensure, lowering),
        _ => panic!("unknown kernel builtin passed to lowering"),
    }
}

fn nested_control_lowering<'a>(lowering: &Lowering<'a>) -> Lowering<'a> {
    Lowering {
        nodes: Vec::new(),
        node_types: lowering.node_types.clone(),
        next_id: lowering.next_id,
        roots: Vec::new(),
        bindings: lowering.bindings.clone(),
        functions: lowering.functions.clone(),
        call_stack: lowering.call_stack.clone(),
        modules: lowering.modules.clone(),
        sample_rate: lowering.sample_rate,
        next_feedback_group: lowering.next_feedback_group,
        next_control: lowering.next_control,
        symbols: lowering.symbols.clone(),
        type_arguments: lowering.type_arguments.clone(),
        const_arguments: lowering.const_arguments.clone(),
        store_templates: lowering.store_templates.clone(),
        stores: lowering.stores.clone(),
        sequence_templates: lowering.sequence_templates.clone(),
        sequences: lowering.sequences.clone(),
        events: lowering.events.clone(),
        event_indices: lowering.event_indices.clone(),
        next_emit: lowering.next_emit,
        event_memory_bytes: 0,
        control_bytes: 0,
        event_memory_overflow_span: None,
        last_capacity_span: None,
    }
}

fn nested_result_type(outer: &Lowering, nested: &Lowering, id: NodeId) -> ValueType {
    nested
        .nodes
        .iter()
        .chain(&outer.nodes)
        .find(|node| node.id == id)
        .expect("control output must have a result type")
        .result_type
}

fn merge_control_lowering<'a>(
    lowering: &mut Lowering<'a>,
    nested: Lowering<'a>,
    span: SourceSpan,
) -> (Vec<Node>, Vec<NodeId>) {
    lowering.next_id = nested.next_id;
    lowering.node_types = nested.node_types;
    lowering.next_feedback_group = nested.next_feedback_group;
    lowering.next_control = nested.next_control;
    lowering.modules = nested.modules;
    lowering.symbols = nested.symbols;
    lowering.store_templates = nested.store_templates;
    lowering.stores = nested.stores;
    lowering.sequence_templates = nested.sequence_templates;
    lowering.sequences = nested.sequences;
    lowering.events = nested.events;
    lowering.event_indices = nested.event_indices;
    lowering.next_emit = nested.next_emit;
    let nested_overflow = nested.event_memory_overflow_span;
    if lowering.event_memory_overflow_span.is_none() {
        lowering.event_memory_overflow_span = nested_overflow;
    }
    if nested.last_capacity_span.is_some() {
        lowering.last_capacity_span = nested.last_capacity_span;
    }
    add_event_memory(lowering, Some(nested.event_memory_bytes), span);
    lowering.control_bytes = lowering.control_bytes.max(nested.control_bytes);
    (nested.nodes, nested.roots)
}

fn replace_leaves_with_nodes(
    value: LoweredValue,
    replacements: &[NodeId],
    position: &mut usize,
) -> LoweredValue {
    match value {
        LoweredValue::Node(_) => {
            let replacement = replacements[*position];
            *position += 1;
            LoweredValue::Node(replacement)
        }
        LoweredValue::Record { record, fields } => LoweredValue::Record {
            record,
            fields: fields
                .into_iter()
                .map(|(id, value)| (id, replace_leaves_with_nodes(value, replacements, position)))
                .collect(),
        },
        LoweredValue::Variant { variant, fields } => LoweredValue::Variant {
            variant,
            fields: fields
                .into_iter()
                .map(|(id, value)| (id, replace_leaves_with_nodes(value, replacements, position)))
                .collect(),
        },
        LoweredValue::RuntimeVariant {
            parent,
            tag: _,
            constructors,
        } => {
            let tag = replacements[*position];
            *position += 1;
            LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors: constructors
                    .into_iter()
                    .map(|(variant, fields)| {
                        (
                            variant,
                            fields
                                .into_iter()
                                .map(|(id, value)| {
                                    (id, replace_leaves_with_nodes(value, replacements, position))
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            }
        }
        LoweredValue::Timed { at: _, payload } => {
            let at = replacements[*position];
            *position += 1;
            LoweredValue::Timed {
                at,
                payload: Box::new(replace_leaves_with_nodes(*payload, replacements, position)),
            }
        }
        LoweredValue::Option { tag: _, payload } => {
            let tag = replacements[*position];
            *position += 1;
            LoweredValue::Option {
                tag,
                payload: Box::new(replace_leaves_with_nodes(*payload, replacements, position)),
            }
        }
        LoweredValue::Event {
            id: _,
            at: _,
            sequence: _,
            payload,
        } => {
            let id = replacements[*position];
            let at = replacements[*position + 1];
            let sequence = replacements[*position + 2];
            *position += 3;
            LoweredValue::Event {
                id,
                at,
                sequence,
                payload: Box::new(replace_leaves_with_nodes(*payload, replacements, position)),
            }
        }
        LoweredValue::Sequence { .. }
        | LoweredValue::Store(_)
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::InlineFunction(_) => value,
    }
}

fn replace_event_payload_leaves(
    value: LoweredValue,
    control: ControlId,
    leaf: &mut usize,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    match value {
        LoweredValue::Node(previous) => {
            let result_type = node_result_type(lowering, previous);
            let node = push_node(
                lowering,
                NodeOp::EventRead {
                    control,
                    leaf: *leaf,
                },
                result_type,
                span,
            );
            *leaf += 1;
            LoweredValue::Node(node)
        }
        LoweredValue::Record { record, fields } => LoweredValue::Record {
            record,
            fields: fields
                .into_iter()
                .map(|(id, value)| {
                    (
                        id,
                        replace_event_payload_leaves(value, control, leaf, span, lowering),
                    )
                })
                .collect(),
        },
        LoweredValue::Variant { variant, fields } => LoweredValue::Variant {
            variant,
            fields: fields
                .into_iter()
                .map(|(id, value)| {
                    (
                        id,
                        replace_event_payload_leaves(value, control, leaf, span, lowering),
                    )
                })
                .collect(),
        },
        LoweredValue::RuntimeVariant {
            parent,
            tag: _,
            constructors,
        } => {
            let tag = push_node(
                lowering,
                NodeOp::EventRead {
                    control,
                    leaf: *leaf,
                },
                ValueType::U64,
                span,
            );
            *leaf += 1;
            LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors: constructors
                    .into_iter()
                    .map(|(variant, fields)| {
                        (
                            variant,
                            fields
                                .into_iter()
                                .map(|(id, value)| {
                                    (
                                        id,
                                        replace_event_payload_leaves(
                                            value, control, leaf, span, lowering,
                                        ),
                                    )
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            }
        }
        LoweredValue::Option { tag: _, payload } => {
            let tag = push_node(
                lowering,
                NodeOp::EventRead {
                    control,
                    leaf: *leaf,
                },
                ValueType::U64,
                span,
            );
            *leaf += 1;
            LoweredValue::Option {
                tag,
                payload: Box::new(replace_event_payload_leaves(
                    *payload, control, leaf, span, lowering,
                )),
            }
        }
        LoweredValue::Timed { at: _, payload } => {
            let at = push_node(
                lowering,
                NodeOp::EventRead {
                    control,
                    leaf: *leaf,
                },
                ValueType::U64,
                span,
            );
            *leaf += 1;
            LoweredValue::Timed {
                at,
                payload: Box::new(replace_event_payload_leaves(
                    *payload, control, leaf, span, lowering,
                )),
            }
        }
        LoweredValue::Sequence { .. }
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::Event { .. }
        | LoweredValue::InlineFunction(_)
        | LoweredValue::Store(_) => {
            panic!("event payload cannot contain nested control or container values")
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_inline_loop(
    value: &TypedExpr,
    collection: &TypedExpr,
    initial: Option<&TypedExpr>,
    reducer: &TypedInlineReducer,
    events: bool,
    read_only: bool,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let collection = lower_expr(collection, program, lowering);
    let (length, sequence, event_stream) = match collection {
        LoweredValue::Sequence { id, .. } if !events => {
            let capacity = lowering.sequences[id].capacity;
            let length = push_node(
                lowering,
                NodeOp::ConstU64(capacity),
                ValueType::U64,
                value.span,
            );
            (length, Some(id), None)
        }
        LoweredValue::Events(stream) if events => {
            let length = push_node(
                lowering,
                NodeOp::EventLength { stream },
                ValueType::U64,
                value.span,
            );
            (length, None, Some(stream))
        }
        _ => panic!("checked bounded loop collection must match its lowering"),
    };
    let initial = initial.map(|initial| {
        let initial = lower_expr(initial, program, lowering);
        store_compatible(initial, value.span, lowering)
    });
    let initial_leaves = initial.as_ref().map(|initial| {
        let mut leaves = Vec::new();
        flatten_leaves(initial, &mut leaves);
        leaves
    });
    let control = ControlId::new(lowering.next_control);
    lowering.next_control += 1;
    let mut nested = nested_control_lowering(lowering);
    let index = push_node(
        &mut nested,
        NodeOp::LoopIndex { control },
        ValueType::U64,
        reducer.span,
    );
    nested.roots.push(index);
    let element = if let Some(sequence) = sequence {
        let template = nested.sequence_templates[sequence].clone();
        replace_sequence_leaves(template, sequence, index, &mut 0, reducer.span, &mut nested)
    } else {
        let parameter = reducer.parameters[usize::from(initial.is_some())].ty;
        let Type::Event(id) = current_type(parameter, &mut nested) else {
            panic!("event reducer parameter must have Event type")
        };
        let payload = nested.symbols.event(id).expect("interned Event").payload;
        let id_node = push_node(
            &mut nested,
            NodeOp::EventRead { control, leaf: 0 },
            ValueType::U64,
            reducer.span,
        );
        let at = push_node(
            &mut nested,
            NodeOp::EventRead { control, leaf: 1 },
            ValueType::U64,
            reducer.span,
        );
        let sequence = push_node(
            &mut nested,
            NodeOp::EventRead { control, leaf: 2 },
            ValueType::U64,
            reducer.span,
        );
        let payload = zero_value(payload, reducer.span, &mut nested);
        push_roots(&payload, &mut nested);
        let mut payload_leaf = EVENT_METADATA_LEAVES;
        let payload = replace_event_payload_leaves(
            payload,
            control,
            &mut payload_leaf,
            reducer.span,
            &mut nested,
        );
        LoweredValue::Event {
            id: id_node,
            at,
            sequence,
            payload: Box::new(payload),
        }
    };
    let accumulator_nodes = initial_leaves.as_ref().map(|leaves| {
        leaves
            .iter()
            .enumerate()
            .map(|(leaf, initial)| {
                let result_type = node_result_type(lowering, *initial);
                push_node(
                    &mut nested,
                    NodeOp::LoopAccumulator { control, leaf },
                    result_type,
                    reducer.span,
                )
            })
            .collect::<Vec<_>>()
    });
    push_roots(&element, &mut nested);
    let parameter_offset = usize::from(initial.is_some());
    if let Some(initial) = &initial {
        let replacements = accumulator_nodes.as_ref().expect("fold accumulator");
        let accumulator = replace_leaves_with_nodes(initial.clone(), replacements, &mut 0);
        nested
            .bindings
            .insert(reducer.parameters[0].id, accumulator);
    }
    nested
        .bindings
        .insert(reducer.parameters[parameter_offset].id, element);
    let result = lower_expr(&reducer.body, program, &mut nested);
    let result = store_compatible(result, reducer.body.span, &mut nested);
    push_roots(&result, &mut nested);
    let mut outputs = Vec::new();
    if initial.is_some() {
        flatten_leaves(&result, &mut outputs);
    }
    let output_types = outputs
        .iter()
        .map(|output| nested_result_type(lowering, &nested, *output))
        .collect::<Vec<_>>();
    let parent_control_bytes = lowering.control_bytes;
    let nested_control_bytes = nested.control_bytes;
    let acc_pairs = initial_leaves
        .as_ref()
        .map(|leaves| {
            leaves
                .iter()
                .map(|leaf| value_type_budget_pair(node_result_type(lowering, *leaf)))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let next_sizes_sum = output_types.iter().try_fold(0_usize, |sum, ty| {
        sum.checked_add(value_type_budget_pair(*ty).0)
    });
    let (nodes, roots) = merge_control_lowering(lowering, nested, value.span);
    let body = ControlRegion {
        nodes,
        roots,
        outputs: outputs.clone(),
    };
    let loop_node = push_node(
        lowering,
        NodeOp::BoundedLoop {
            control,
            length,
            initial: initial_leaves.unwrap_or_default(),
            body,
            read_only,
            event: event_stream,
        },
        ValueType::Unit,
        value.span,
    );
    lowering.roots.push(loop_node);
    let snapshot_bytes = match event_stream {
        Some(stream) => loop_snapshot_budget_bytes(&lowering.events[stream]),
        None => Some(0),
    };
    let frame_bytes = snapshot_bytes.and_then(|snapshot| {
        next_sizes_sum.and_then(|locals| loop_frame_budget_bytes(snapshot, &acc_pairs, locals))
    });
    match frame_bytes.and_then(|frame| nested_control_bytes.checked_add(frame)) {
        Some(sum) => lowering.control_bytes = parent_control_bytes.max(sum),
        None => {
            if lowering.event_memory_overflow_span.is_none() {
                lowering.event_memory_overflow_span = Some(value.span);
            }
            lowering.control_bytes = usize::MAX;
        }
    }
    if initial.is_none() {
        return LoweredValue::Node(loop_node);
    }
    let result_nodes = output_types
        .into_iter()
        .enumerate()
        .map(|(leaf, result_type)| {
            push_node(
                lowering,
                NodeOp::LoopResult { control, leaf },
                result_type,
                reducer.body.span,
            )
        })
        .collect::<Vec<_>>();
    replace_leaves_with_nodes(result, &result_nodes, &mut 0)
}

fn and_pattern_condition(
    left: Option<NodeId>,
    right: Option<NodeId>,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> Option<NodeId> {
    match (left, right) {
        (None, condition) | (condition, None) => condition,
        (Some(left), Some(right)) => {
            let false_node = push_node(lowering, NodeOp::ConstBool(false), ValueType::Bool, span);
            Some(push_node(
                lowering,
                NodeOp::Select {
                    condition: left,
                    when_true: right,
                    when_false: false_node,
                },
                ValueType::Bool,
                span,
            ))
        }
    }
}

fn bind_runtime_pattern(
    pattern: &TypedPattern,
    value: &LoweredValue,
    lowering: &mut Lowering,
    saved: &mut Vec<(BindingId, Option<LoweredValue>)>,
) -> Option<NodeId> {
    match &pattern.kind {
        TypedPatternKind::Wildcard => None,
        TypedPatternKind::Binding { id, .. } => {
            saved.push((*id, lowering.bindings.insert(*id, value.clone())));
            None
        }
        TypedPatternKind::OptionNone | TypedPatternKind::OptionSome(_) => {
            let LoweredValue::Option { tag, payload } = value else {
                panic!("checked Option pattern requires an Option value")
            };
            let some = matches!(pattern.kind, TypedPatternKind::OptionSome(_));
            let expected = push_node(
                lowering,
                NodeOp::ConstU64(u64::from(some)),
                ValueType::U64,
                pattern.span,
            );
            let mut condition = Some(push_node(
                lowering,
                NodeOp::Compare {
                    operator: CompareOp::EqualEqual,
                    left: *tag,
                    right: expected,
                },
                ValueType::Bool,
                pattern.span,
            ));
            if let TypedPatternKind::OptionSome(pattern) = &pattern.kind {
                let nested = bind_runtime_pattern(pattern, payload, lowering, saved);
                condition = and_pattern_condition(condition, nested, pattern.span, lowering);
            }
            condition
        }
        TypedPatternKind::Record {
            record: expected,
            fields: patterns,
        } => {
            let LoweredValue::Record { record, fields } = value else {
                panic!("checked record pattern must match its lowered value")
            };
            assert_eq!(record, expected, "checked record pattern type must match");
            let mut condition = None;
            for pattern in patterns {
                let (_, value) = fields
                    .iter()
                    .find(|(id, _)| id == &pattern.field)
                    .expect("checked pattern field");
                let nested = bind_runtime_pattern(&pattern.pattern, value, lowering, saved);
                condition = and_pattern_condition(condition, nested, pattern.span, lowering);
            }
            condition
        }
        TypedPatternKind::Variant {
            variant: expected,
            fields: patterns,
        } => {
            let value = runtime_variant(value.clone(), pattern.span, lowering);
            let LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors,
            } = value
            else {
                panic!("checked variant pattern requires a runtime variant")
            };
            let declaration = lowering
                .symbols
                .get_type(parent)
                .expect("variant parent type")
                .clone();
            let crate::sema::TypedTypeDeclKind::Variant(variants) = declaration.kind else {
                unreachable!()
            };
            let position = variants
                .iter()
                .position(|variant| variant.id == *expected)
                .expect("pattern variant belongs to parent");
            let expected_tag = push_node(
                lowering,
                NodeOp::ConstU64(position as u64),
                ValueType::U64,
                pattern.span,
            );
            let mut condition = Some(push_node(
                lowering,
                NodeOp::Compare {
                    operator: CompareOp::EqualEqual,
                    left: tag,
                    right: expected_tag,
                },
                ValueType::Bool,
                pattern.span,
            ));
            let (_, fields) = constructors
                .iter()
                .find(|(variant, _)| variant == expected)
                .expect("runtime variant contains every constructor");
            for pattern in patterns {
                let (_, value) = fields
                    .iter()
                    .find(|(id, _)| id == &pattern.field)
                    .expect("checked variant pattern field");
                let nested = bind_runtime_pattern(&pattern.pattern, value, lowering, saved);
                condition = and_pattern_condition(condition, nested, pattern.span, lowering);
            }
            condition
        }
    }
}

fn lower_runtime_match(
    value: &TypedExpr,
    scrutinee: &TypedExpr,
    arms: &[crate::sema::TypedMatchArm],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let scrutinee = lower_expr(scrutinee, program, lowering);
    push_roots(&scrutinee, lowering);
    if matches!(
        scrutinee,
        LoweredValue::Variant { .. } | LoweredValue::Record { .. }
    ) {
        for arm in arms {
            let mut saved = Vec::new();
            if bind_lowered_pattern(&arm.pattern, &scrutinee, lowering, &mut saved) {
                let result = lower_expr(&arm.body, program, lowering);
                restore_bindings(lowering, saved);
                return result;
            }
            restore_bindings(lowering, saved);
        }
        panic!("an exhaustive static match must select an arm")
    }

    let control = ControlId::new(lowering.next_control);
    lowering.next_control += 1;
    let mut lowered_arms = Vec::with_capacity(arms.len());
    let mut result_templates = Vec::with_capacity(arms.len());
    let mut result_counts = Vec::with_capacity(arms.len());
    let mut result_type_sets = Vec::with_capacity(arms.len());
    for arm in arms {
        let mut saved = Vec::new();
        let condition = bind_runtime_pattern(&arm.pattern, &scrutinee, lowering, &mut saved);
        let mut nested = nested_control_lowering(lowering);
        let result = lower_expr(&arm.body, program, &mut nested);
        let result = store_compatible(result, arm.body.span, &mut nested);
        push_roots(&result, &mut nested);
        let mut outputs = Vec::new();
        flatten_leaves(&result, &mut outputs);
        result_counts.push(outputs.len());
        result_type_sets.push(
            outputs
                .iter()
                .map(|output| nested_result_type(lowering, &nested, *output))
                .collect::<Vec<_>>(),
        );
        let (nodes, roots) = merge_control_lowering(lowering, nested, value.span);
        restore_bindings(lowering, saved);
        lowered_arms.push(RuntimeMatchArm {
            condition,
            region: ControlRegion {
                nodes,
                roots,
                outputs,
            },
        });
        result_templates.push(result);
    }
    assert!(
        result_counts
            .windows(2)
            .all(|counts| counts[0] == counts[1]),
        "checked runtime match arms must have identical layouts"
    );
    let match_node = push_node(
        lowering,
        NodeOp::RuntimeMatch {
            control,
            arms: lowered_arms,
        },
        ValueType::Unit,
        value.span,
    );
    lowering.roots.push(match_node);
    let result = result_templates
        .pop()
        .expect("runtime match must contain an arm");
    let result_count = result_counts.pop().unwrap_or(0);
    let result_types = result_type_sets.pop().expect("match result types");
    let result_nodes = result_types
        .into_iter()
        .enumerate()
        .map(|(leaf, result_type)| {
            push_node(
                lowering,
                NodeOp::MatchResult { control, leaf },
                result_type,
                value.span,
            )
        })
        .collect::<Vec<_>>();
    debug_assert_eq!(result_nodes.len(), result_count);
    replace_leaves_with_nodes(result, &result_nodes, &mut 0)
}

fn lower_result_record(
    value: &TypedExpr,
    call: usize,
    mutation: bool,
    lowering: &mut Lowering,
) -> LoweredValue {
    let result = [0, 1, 2, 3, 4].map(|leaf| {
        push_node(
            lowering,
            NodeOp::EmitResult { call, leaf },
            ValueType::U64,
            value.span,
        )
    });
    let intrinsics = lowering.symbols.ensure_event_intrinsics(value.span);
    let reason = |tag| LoweredValue::RuntimeVariant {
        parent: intrinsics.reason,
        tag,
        constructors: [
            intrinsics.late,
            intrinsics.out_of_order,
            intrinsics.current_overflow,
            intrinsics.pending_overflow,
        ]
        .into_iter()
        .map(|variant| (variant, Vec::new()))
        .collect(),
    };
    let (parent, pending, current, clamped, dropped) = if mutation {
        (
            intrinsics.mutation_disposition,
            intrinsics.mutation_pending,
            intrinsics.mutation_current,
            intrinsics.mutation_clamped,
            intrinsics.mutation_dropped,
        )
    } else {
        (
            intrinsics.schedule_disposition,
            intrinsics.pending,
            intrinsics.current,
            intrinsics.clamped,
            intrinsics.dropped,
        )
    };
    let mut constructors = vec![
        (pending, Vec::new()),
        (current, Vec::new()),
        (
            clamped,
            vec![
                (intrinsics.clamped_reason, reason(result[2])),
                (
                    intrinsics.clamped_original_at,
                    LoweredValue::Node(result[3]),
                ),
            ],
        ),
        (
            dropped,
            vec![(intrinsics.dropped_reason, reason(result[4]))],
        ),
    ];
    if mutation {
        constructors.push((intrinsics.mutation_missing, Vec::new()));
    }
    let disposition = LoweredValue::RuntimeVariant {
        parent,
        tag: result[1],
        constructors,
    };
    let (record, id, disposition_field) = if mutation {
        (
            intrinsics.mutation_result,
            intrinsics.mutation_result_id,
            intrinsics.mutation_result_disposition,
        )
    } else {
        (
            intrinsics.schedule_result,
            intrinsics.schedule_result_id,
            intrinsics.schedule_result_disposition,
        )
    };
    LoweredValue::Record {
        record,
        fields: vec![
            (id, LoweredValue::Node(result[0])),
            (disposition_field, disposition),
        ],
    }
}

fn account_result_call(lowering: &mut Lowering, span: SourceSpan) -> usize {
    let call = lowering.next_emit;
    lowering.next_emit += 1;
    add_event_memory(lowering, Some(EMIT_RESULT_BYTES), span);
    call
}

fn lower_emit(
    value: &TypedExpr,
    output: &TypedExpr,
    payload: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let output = lower_expr(output, program, lowering);
    let LoweredValue::Events(stream) = output else {
        panic!("checked emit output must be an event stream")
    };
    let payload = lower_expr(payload, program, lowering);
    let payload = store_compatible(payload, value.span, lowering);
    push_roots(&payload, lowering);
    let mut values = Vec::new();
    flatten_leaves(&payload, &mut values);
    let call = account_result_call(lowering, value.span);
    let emit = push_node(
        lowering,
        NodeOp::Emit {
            call,
            stream,
            values,
        },
        ValueType::Unit,
        value.span,
    );
    lowering.roots.push(emit);
    lower_result_record(value, call, false, lowering)
}

fn lower_schedule(
    value: &TypedExpr,
    scheduler: &TypedExpr,
    at: &TypedExpr,
    payload: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let scheduler_value = lower_expr(scheduler, program, lowering);
    let LoweredValue::Scheduler(scheduler) = scheduler_value else {
        panic!("checked schedule receiver must be a scheduler")
    };
    let at = lower_primitive_expr(at, program, lowering);
    let payload = lower_expr(payload, program, lowering);
    let payload = store_compatible(payload, value.span, lowering);
    push_roots(&payload, lowering);
    let mut values = Vec::new();
    flatten_leaves(&payload, &mut values);
    let call = account_result_call(lowering, value.span);
    let schedule = push_node(
        lowering,
        NodeOp::Schedule {
            call,
            scheduler,
            at,
            values,
        },
        ValueType::Unit,
        value.span,
    );
    lowering.roots.push(schedule);
    lower_result_record(value, call, false, lowering)
}

fn lower_cancel(
    value: &TypedExpr,
    scheduler: &TypedExpr,
    id: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let scheduler_value = lower_expr(scheduler, program, lowering);
    let LoweredValue::Scheduler(scheduler) = scheduler_value else {
        panic!("checked cancel receiver must be a scheduler")
    };
    let id = lower_primitive_expr(id, program, lowering);
    LoweredValue::Node(push_node(
        lowering,
        NodeOp::Cancel { scheduler, id },
        ValueType::Bool,
        value.span,
    ))
}

fn lower_reschedule(
    value: &TypedExpr,
    scheduler: &TypedExpr,
    id: &TypedExpr,
    new_at: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let scheduler_value = lower_expr(scheduler, program, lowering);
    let LoweredValue::Scheduler(scheduler) = scheduler_value else {
        panic!("checked reschedule receiver must be a scheduler")
    };
    let id = lower_primitive_expr(id, program, lowering);
    let new_at = lower_primitive_expr(new_at, program, lowering);
    let call = account_result_call(lowering, value.span);
    let reschedule = push_node(
        lowering,
        NodeOp::Reschedule {
            call,
            scheduler,
            id,
            new_at,
        },
        ValueType::Unit,
        value.span,
    );
    lowering.roots.push(reschedule);
    lower_result_record(value, call, true, lowering)
}

fn event_leaf_type(ty: EventScalarType) -> ValueType {
    match ty {
        EventScalarType::Sig => ValueType::Sig,
        EventScalarType::Sig64 => ValueType::Sig64,
        EventScalarType::U64 => ValueType::U64,
        EventScalarType::Bool => ValueType::Bool,
    }
}

fn replace_find_leaves(
    value: LoweredValue,
    scheduler: usize,
    call: usize,
    leaf: &mut usize,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    match value {
        LoweredValue::Node(_) => {
            let position = *leaf;
            let result_type = event_leaf_type(lowering.events[scheduler].payload_leaves[position]);
            *leaf += 1;
            LoweredValue::Node(push_node(
                lowering,
                NodeOp::EventResultPayload {
                    call,
                    leaf: position,
                },
                result_type,
                span,
            ))
        }
        LoweredValue::Record { record, fields } => LoweredValue::Record {
            record,
            fields: fields
                .into_iter()
                .map(|(id, value)| {
                    (
                        id,
                        replace_find_leaves(value, scheduler, call, leaf, span, lowering),
                    )
                })
                .collect(),
        },
        LoweredValue::Variant { variant, fields } => LoweredValue::Variant {
            variant,
            fields: fields
                .into_iter()
                .map(|(id, value)| {
                    (
                        id,
                        replace_find_leaves(value, scheduler, call, leaf, span, lowering),
                    )
                })
                .collect(),
        },
        LoweredValue::RuntimeVariant {
            parent,
            tag: _,
            constructors,
        } => {
            let position = *leaf;
            *leaf += 1;
            let tag = push_node(
                lowering,
                NodeOp::EventResultPayload {
                    call,
                    leaf: position,
                },
                ValueType::U64,
                span,
            );
            LoweredValue::RuntimeVariant {
                parent,
                tag,
                constructors: constructors
                    .into_iter()
                    .map(|(variant, fields)| {
                        (
                            variant,
                            fields
                                .into_iter()
                                .map(|(id, value)| {
                                    (
                                        id,
                                        replace_find_leaves(
                                            value, scheduler, call, leaf, span, lowering,
                                        ),
                                    )
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            }
        }
        LoweredValue::Timed { at: _, payload } => {
            let position = *leaf;
            *leaf += 1;
            let at = push_node(
                lowering,
                NodeOp::EventResultPayload {
                    call,
                    leaf: position,
                },
                ValueType::U64,
                span,
            );
            LoweredValue::Timed {
                at,
                payload: Box::new(replace_find_leaves(
                    *payload, scheduler, call, leaf, span, lowering,
                )),
            }
        }
        LoweredValue::Option { tag: _, payload } => {
            let position = *leaf;
            *leaf += 1;
            let tag = push_node(
                lowering,
                NodeOp::EventResultPayload {
                    call,
                    leaf: position,
                },
                ValueType::U64,
                span,
            );
            LoweredValue::Option {
                tag,
                payload: Box::new(replace_find_leaves(
                    *payload, scheduler, call, leaf, span, lowering,
                )),
            }
        }
        LoweredValue::Sequence { .. }
        | LoweredValue::Store(_)
        | LoweredValue::Events(_)
        | LoweredValue::Scheduler(_)
        | LoweredValue::Event { .. }
        | LoweredValue::InlineFunction(_) => {
            panic!("find payload must contain only runtime-compatible leaves")
        }
    }
}

fn lower_find(
    value: &TypedExpr,
    scheduler_expression: &TypedExpr,
    id: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let scheduler_value = lower_expr(scheduler_expression, program, lowering);
    let LoweredValue::Scheduler(scheduler) = scheduler_value else {
        panic!("checked find receiver must be a scheduler")
    };
    let id = lower_primitive_expr(id, program, lowering);
    let call = account_result_call(lowering, value.span);
    let find = push_node(
        lowering,
        NodeOp::Find {
            call,
            scheduler,
            id,
        },
        ValueType::Unit,
        value.span,
    );
    lowering.roots.push(find);
    let definition = context_container(scheduler_expression.ty, lowering);
    let payload = zero_value(definition.element, value.span, lowering);
    push_roots(&payload, lowering);
    let payload = replace_find_leaves(payload, scheduler, call, &mut 0, value.span, lowering);
    let result = [0, 1, 2, 3].map(|leaf| {
        push_node(
            lowering,
            NodeOp::EmitResult { call, leaf },
            ValueType::U64,
            value.span,
        )
    });
    LoweredValue::Option {
        tag: result[0],
        payload: Box::new(LoweredValue::Event {
            id: result[1],
            at: result[2],
            sequence: result[3],
            payload: Box::new(payload),
        }),
    }
}

fn lower_clear(
    value: &TypedExpr,
    scheduler: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    let scheduler_value = lower_expr(scheduler, program, lowering);
    let LoweredValue::Scheduler(scheduler) = scheduler_value else {
        panic!("checked clear receiver must be a scheduler")
    };
    LoweredValue::Node(push_node(
        lowering,
        NodeOp::Clear { scheduler },
        ValueType::U64,
        value.span,
    ))
}

fn lower_structured_expression(
    value: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> LoweredValue {
    match &value.kind {
        TypedExprKind::Identifier { id, .. } => {
            ensure_binding_definition(*id, program, lowering);
            lowering
                .bindings
                .get(id)
                .cloned()
                .expect("resolved structured binding must be lowered before use")
        }
        TypedExprKind::FunctionCall {
            function,
            arguments,
            ..
        } => lower_function_call(value, *function, &[], arguments, program, lowering),
        TypedExprKind::GenericFunctionCall {
            function,
            generic_arguments,
            arguments,
            ..
        } => lower_function_call(
            value,
            *function,
            generic_arguments,
            arguments,
            program,
            lowering,
        ),
        TypedExprKind::Group(inner) => lower_expr(inner, program, lowering),
        TypedExprKind::Block { bindings, result } => {
            lower_block(bindings, result, program, lowering)
        }
        TypedExprKind::Sequence(elements) => {
            let definition = context_container(value.ty, lowering);
            let ConstArgument::Value(capacity) = definition.capacity else {
                panic!("sequence capacity must be concrete after monomorphization")
            };
            let template = zero_value(definition.element, value.span, lowering);
            let template = store_compatible(template, value.span, lowering);
            push_roots(&template, lowering);
            let mut template_leaves = Vec::new();
            flatten_leaves(&template, &mut template_leaves);
            let id = lowering.sequences.len();
            lowering.sequences.push(SequenceDescriptor {
                capacity,
                leaves_per_element: template_leaves.len(),
                leaf_types: template_leaves
                    .iter()
                    .map(|node| node_result_type(lowering, *node))
                    .collect(),
            });
            lowering.sequence_templates.push(template);
            let mut lowered_elements = Vec::with_capacity(elements.len());
            for (position, element) in elements.iter().enumerate() {
                let element = lower_expr(element, program, lowering);
                let element = store_compatible(element, value.span, lowering);
                push_roots(&element, lowering);
                let mut values = Vec::new();
                flatten_leaves(&element, &mut values);
                let write = push_node(
                    lowering,
                    NodeOp::SeqWrite {
                        sequence: id,
                        element: position as u64,
                        values,
                    },
                    ValueType::Unit,
                    value.span,
                );
                lowering.roots.push(write);
                lowered_elements.push(element);
            }
            let element_size = leaf_types_budget_size(&lowering.sequences[id].leaf_types);
            let budget = element_size.and_then(|size| seq_budget_bytes(size, capacity));
            add_event_memory(lowering, budget, value.span);
            LoweredValue::Sequence {
                id,
                elements: lowered_elements,
            }
        }
        TypedExprKind::Emit { output, payload } => {
            lower_emit(value, output, payload, program, lowering)
        }
        TypedExprKind::Scheduler => account_scheduler(value, lowering),
        TypedExprKind::Schedule {
            scheduler,
            at,
            payload,
        } => lower_schedule(value, scheduler, at, payload, program, lowering),
        TypedExprKind::Cancel { scheduler, id } => {
            lower_cancel(value, scheduler, id, program, lowering)
        }
        TypedExprKind::Reschedule {
            scheduler,
            id,
            new_at,
        } => lower_reschedule(value, scheduler, id, new_at, program, lowering),
        TypedExprKind::Find { scheduler, id } => {
            lower_find(value, scheduler, id, program, lowering)
        }
        TypedExprKind::Clear { scheduler } => lower_clear(value, scheduler, program, lowering),
        TypedExprKind::SchedulerEvents { scheduler } => {
            let scheduler = lower_expr(scheduler, program, lowering);
            let LoweredValue::Scheduler(scheduler) = scheduler else {
                panic!("checked events receiver must be a scheduler")
            };
            LoweredValue::Events(scheduler)
        }
        TypedExprKind::At { at, payload } => LoweredValue::Timed {
            at: lower_primitive_expr(at, program, lowering),
            payload: Box::new(lower_expr(payload, program, lowering)),
        },
        TypedExprKind::OptionSome(payload) => {
            let payload = lower_expr(payload, program, lowering);
            let tag = push_node(lowering, NodeOp::ConstU64(1), ValueType::U64, value.span);
            LoweredValue::Option {
                tag,
                payload: Box::new(payload),
            }
        }
        TypedExprKind::OptionNone => {
            let payload = match current_type(value.ty, lowering) {
                Type::Option(id) => lowering.symbols.option(id).expect("Option type").payload,
                _ => unreachable!(),
            };
            let tag = push_node(lowering, NodeOp::ConstU64(0), ValueType::U64, value.span);
            LoweredValue::Option {
                tag,
                payload: Box::new(zero_value(payload, value.span, lowering)),
            }
        }
        TypedExprKind::Record { record, fields } => {
            let mut lowered = Vec::with_capacity(fields.len());
            for field in fields {
                lowered.push((field.field, lower_expr(&field.value, program, lowering)));
            }
            LoweredValue::Record {
                record: *record,
                fields: lowered,
            }
        }
        TypedExprKind::Variant { variant, fields } => {
            let mut lowered = Vec::with_capacity(fields.len());
            for field in fields {
                lowered.push((field.field, lower_expr(&field.value, program, lowering)));
            }
            LoweredValue::Variant {
                variant: *variant,
                fields: lowered,
            }
        }
        TypedExprKind::FieldAccess { target, field, .. } => {
            let target = lower_expr(target, program, lowering);
            push_roots(&target, lowering);
            let LoweredValue::Record { fields, .. } = target else {
                panic!("checked record projection must have a record receiver");
            };
            fields
                .into_iter()
                .find(|(candidate, _)| candidate == field)
                .map(|(_, value)| value)
                .expect("checked field projection must resolve its field")
        }
        TypedExprKind::TimedFieldAccess { target, field, .. } => {
            let target = lower_expr(target, program, lowering);
            push_roots(&target, lowering);
            let LoweredValue::Timed { at, payload } = target else {
                panic!("checked Timed projection must have a Timed receiver")
            };
            match field {
                TimedField::At => LoweredValue::Node(at),
                TimedField::Payload => *payload,
            }
        }
        TypedExprKind::EventFieldAccess { target, field, .. } => {
            let target = lower_expr(target, program, lowering);
            push_roots(&target, lowering);
            let LoweredValue::Event {
                id,
                at,
                sequence,
                payload,
            } = target
            else {
                panic!("checked Event projection must have an Event receiver")
            };
            match field {
                EventField::Id => LoweredValue::Node(id),
                EventField::At => LoweredValue::Node(at),
                EventField::Sequence => LoweredValue::Node(sequence),
                EventField::Payload => *payload,
            }
        }
        TypedExprKind::Match { scrutinee, arms } => {
            lower_runtime_match(value, scrutinee, arms, program, lowering)
        }
        _ => panic!("primitive expression passed to structured lowering"),
    }
}

fn bind_lowered_pattern(
    pattern: &TypedPattern,
    value: &LoweredValue,
    lowering: &mut Lowering,
    saved: &mut Vec<(BindingId, Option<LoweredValue>)>,
) -> bool {
    match &pattern.kind {
        TypedPatternKind::Wildcard => true,
        TypedPatternKind::Binding { id, .. } => {
            saved.push((*id, lowering.bindings.insert(*id, value.clone())));
            true
        }
        TypedPatternKind::OptionNone | TypedPatternKind::OptionSome(_) => {
            let LoweredValue::Option { tag, payload } = value else {
                return false;
            };
            let Some(NodeOp::ConstU64(tag)) = lowering
                .nodes
                .iter()
                .find(|node| node.id == *tag)
                .map(|node| &node.op)
            else {
                return false;
            };
            let some = matches!(pattern.kind, TypedPatternKind::OptionSome(_));
            if (*tag == 1) != some {
                return false;
            }
            match &pattern.kind {
                TypedPatternKind::OptionSome(pattern) => {
                    bind_lowered_pattern(pattern, payload, lowering, saved)
                }
                _ => true,
            }
        }
        TypedPatternKind::Record {
            record: expected,
            fields: patterns,
        } => {
            let LoweredValue::Record { record, fields } = value else {
                return false;
            };
            if record != expected {
                return false;
            }
            for pattern in patterns {
                let (_, value) = fields
                    .iter()
                    .find(|(id, _)| id == &pattern.field)
                    .expect("exact field checking guarantees a lowered field");
                if !bind_lowered_pattern(&pattern.pattern, value, lowering, saved) {
                    return false;
                }
            }
            true
        }
        TypedPatternKind::Variant {
            variant: expected,
            fields: patterns,
        } => {
            let LoweredValue::Variant { variant, fields } = value else {
                return false;
            };
            if variant != expected {
                return false;
            }
            for pattern in patterns {
                let (_, value) = fields
                    .iter()
                    .find(|(id, _)| id == &pattern.field)
                    .expect("exact field checking guarantees a lowered field");
                if !bind_lowered_pattern(&pattern.pattern, value, lowering, saved) {
                    return false;
                }
            }
            true
        }
    }
}

fn lower_expr(value: &TypedExpr, program: &TypedProgram, lowering: &mut Lowering) -> LoweredValue {
    if matches!(
        &value.kind,
        TypedExprKind::BuiltinCall { builtin, .. }
            if matches!(
                *builtin,
                BuiltinId::SEQ_GET
                    | BuiltinId::SELECT_VALUE
                    | BuiltinId::STORE_FROM_SEQ
                    | BuiltinId::STORE_GET
                    | BuiltinId::STORE_SET
            )
    ) {
        return lower_bounded_builtin(value, program, lowering);
    }
    match &value.kind {
        TypedExprKind::InlineFunction(reducer) => {
            LoweredValue::InlineFunction(LoweredInlineFunction {
                reducer: reducer.clone(),
                type_arguments: lowering.type_arguments.clone(),
                const_arguments: lowering.const_arguments.clone(),
            })
        }
        TypedExprKind::InlineFunctionCall {
            function,
            arguments,
            ..
        } => {
            let inline = match lowering.bindings.get(function).cloned() {
                Some(LoweredValue::InlineFunction(inline)) => inline,
                _ => panic!("checked inline parameter call must have a substituted body"),
            };
            let mut type_arguments = lowering.type_arguments.clone();
            type_arguments.extend(inline.type_arguments);
            let mut const_arguments = lowering.const_arguments.clone();
            const_arguments.extend(inline.const_arguments);
            let saved_types = std::mem::replace(&mut lowering.type_arguments, type_arguments);
            let saved_consts = std::mem::replace(&mut lowering.const_arguments, const_arguments);
            let reducer = inline.reducer;
            let mut saved = Vec::with_capacity(arguments.len());
            for (argument, parameter) in arguments.iter().zip(&reducer.parameters) {
                let argument = lower_expr(argument, program, lowering);
                push_roots(&argument, lowering);
                let previous = lowering.bindings.insert(parameter.id, argument);
                saved.push((parameter.id, previous));
            }
            let result = lower_expr(&reducer.body, program, lowering);
            restore_bindings(lowering, saved);
            lowering.type_arguments = saved_types;
            lowering.const_arguments = saved_consts;
            result
        }
        TypedExprKind::FoldSeq {
            sequence,
            initial,
            reducer,
        } => lower_inline_loop(
            value,
            sequence,
            Some(initial),
            reducer,
            false,
            true,
            program,
            lowering,
        ),
        TypedExprKind::FoldEvents {
            events,
            initial,
            reducer,
        } => lower_inline_loop(
            value,
            events,
            Some(initial),
            reducer,
            true,
            true,
            program,
            lowering,
        ),
        TypedExprKind::EachSeq { sequence, body } => {
            lower_inline_loop(value, sequence, None, body, false, false, program, lowering)
        }
        TypedExprKind::EachEvents { events, body } => {
            lower_inline_loop(value, events, None, body, true, false, program, lowering)
        }
        TypedExprKind::RecordFeedback { .. } => lower_record_feedback(value, program, lowering),
        TypedExprKind::Step { .. } => {
            panic!("step must be lowered by its enclosing record feedback")
        }
        TypedExprKind::Record { .. }
        | TypedExprKind::Variant { .. }
        | TypedExprKind::FieldAccess { .. }
        | TypedExprKind::TimedFieldAccess { .. }
        | TypedExprKind::EventFieldAccess { .. }
        | TypedExprKind::Match { .. }
        | TypedExprKind::Sequence(_)
        | TypedExprKind::At { .. }
        | TypedExprKind::Emit { .. }
        | TypedExprKind::Scheduler
        | TypedExprKind::Schedule { .. }
        | TypedExprKind::Cancel { .. }
        | TypedExprKind::Reschedule { .. }
        | TypedExprKind::Find { .. }
        | TypedExprKind::Clear { .. }
        | TypedExprKind::SchedulerEvents { .. }
        | TypedExprKind::OptionSome(_)
        | TypedExprKind::OptionNone => lower_structured_expression(value, program, lowering),
        TypedExprKind::Identifier { .. }
        | TypedExprKind::FunctionCall { .. }
        | TypedExprKind::GenericFunctionCall { .. }
        | TypedExprKind::Group(_)
        | TypedExprKind::Block { .. }
            if matches!(
                current_type(value.ty, lowering),
                Type::Record(_)
                    | Type::Variant(_)
                    | Type::Seq(_)
                    | Type::Store(_)
                    | Type::Events(_)
                    | Type::Scheduler(_)
                    | Type::Event(_)
                    | Type::Timed(_)
                    | Type::Option(_)
            ) =>
        {
            lower_structured_expression(value, program, lowering)
        }
        _ => LoweredValue::Node(lower_primitive_expr(value, program, lowering)),
    }
}

fn lower_primitive_expr(
    value: &TypedExpr,
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    if matches!(value.kind, TypedExprKind::InlineFunctionCall { .. }) {
        return lower_expr(value, program, lowering).into_node();
    }
    if matches!(value.kind, TypedExprKind::RecordFeedback { .. }) {
        return lower_record_feedback(value, program, lowering).into_node();
    }
    let ty = match current_type(value.ty, lowering) {
        Type::Float => ValueType::Float,
        Type::Sig => ValueType::Sig,
        Type::Sig64 => ValueType::Sig64,
        Type::U64 | Type::EventId => ValueType::U64,
        Type::Bool => ValueType::Bool,
        Type::Stereo => ValueType::Stereo,
        Type::Unit => ValueType::Unit,
        Type::Record(_)
        | Type::Variant(_)
        | Type::InlineFunction(_)
        | Type::Seq(_)
        | Type::Store(_)
        | Type::Events(_)
        | Type::Scheduler(_)
        | Type::Event(_)
        | Type::Timed(_)
        | Type::Option(_) => {
            return lower_structured_expression(value, program, lowering).into_node();
        }
        Type::Parameter(_) => panic!("generic parameter must be instantiated before IR lowering"),
    };

    match &value.kind {
        crate::sema::TypedExprKind::InlineFunction(_)
        | crate::sema::TypedExprKind::InlineFunctionCall { .. } => {
            panic!("inline-only values must be handled by structured lowering")
        }
        crate::sema::TypedExprKind::Bool(literal) => push_node(
            lowering,
            NodeOp::ConstBool(*literal),
            ValueType::Bool,
            value.span,
        ),
        crate::sema::TypedExprKind::U64(literal) => push_node(
            lowering,
            NodeOp::ConstU64(*literal),
            ValueType::U64,
            value.span,
        ),
        crate::sema::TypedExprKind::Number(val) => push_node(
            lowering,
            NodeOp::ConstFloat(*val),
            ValueType::Float,
            value.span,
        ),
        crate::sema::TypedExprKind::Identifier { id, identifier: _ } => {
            ensure_binding_definition(*id, program, lowering);
            lowering
                .bindings
                .get(id)
                .cloned()
                .expect("resolved binding must be lowered before use")
                .into_node()
        }
        crate::sema::TypedExprKind::BuiltinCall {
            builtin,
            callee: _,
            arguments,
        } if matches!(
            *builtin,
            BuiltinId::SEQ_GET
                | BuiltinId::STORE_FROM_SEQ
                | BuiltinId::STORE_GET
                | BuiltinId::STORE_SET
        ) =>
        {
            lower_bounded_builtin(value, program, lowering).into_node()
        }
        crate::sema::TypedExprKind::BuiltinCall {
            builtin,
            callee: _,
            arguments,
        } => lower_builtin(value, *builtin, arguments, program, lowering),
        crate::sema::TypedExprKind::FunctionCall {
            function,
            callee: _,
            arguments,
        } => lower_function_call(value, *function, &[], arguments, program, lowering).into_node(),
        crate::sema::TypedExprKind::GenericFunctionCall {
            function,
            generic_arguments,
            arguments,
            ..
        } => lower_function_call(
            value,
            *function,
            generic_arguments,
            arguments,
            program,
            lowering,
        )
        .into_node(),
        crate::sema::TypedExprKind::Unary {
            operator: _,
            operand,
        } => {
            let operand = lower_primitive_expr(operand, program, lowering);
            push_node(lowering, NodeOp::Neg(operand), ty, value.span)
        }
        crate::sema::TypedExprKind::Binary {
            operator,
            left,
            right,
        } => {
            let left = lower_primitive_expr(left, program, lowering);
            let right = lower_primitive_expr(right, program, lowering);
            let op = match operator {
                BinaryOp::Add => NodeOp::Add(left, right),
                BinaryOp::Subtract => NodeOp::Sub(left, right),
                BinaryOp::Multiply => NodeOp::Mul(left, right),
                BinaryOp::Divide => NodeOp::Div(left, right),
                BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::EqualEqual
                | BinaryOp::NotEqual => {
                    let operator = match operator {
                        BinaryOp::Less => CompareOp::Less,
                        BinaryOp::LessEqual => CompareOp::LessEqual,
                        BinaryOp::Greater => CompareOp::Greater,
                        BinaryOp::GreaterEqual => CompareOp::GreaterEqual,
                        BinaryOp::EqualEqual => CompareOp::EqualEqual,
                        BinaryOp::NotEqual => CompareOp::NotEqual,
                        _ => panic!("comparison operator was already matched"),
                    };
                    NodeOp::Compare {
                        operator,
                        left,
                        right,
                    }
                }
                BinaryOp::Xor | BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                    let operator = match operator {
                        BinaryOp::Xor => WordOp::Xor,
                        BinaryOp::ShiftLeft => WordOp::ShiftLeft,
                        BinaryOp::ShiftRight => WordOp::ShiftRight,
                        _ => panic!("word operator was already matched"),
                    };
                    NodeOp::WordBinary {
                        operator,
                        left,
                        right,
                    }
                }
            };

            push_node(lowering, op, ty, value.span)
        }
        crate::sema::TypedExprKind::Group(typed_expr) => {
            lower_primitive_expr(typed_expr, program, lowering)
        }
        crate::sema::TypedExprKind::Block { bindings, result } => {
            lower_block(bindings, result, program, lowering).into_node()
        }
        crate::sema::TypedExprKind::LiftFloatToSig(typed_expr) => {
            let inner = lower_primitive_expr(typed_expr, program, lowering);
            push_node(
                lowering,
                NodeOp::LiftFloatToSig(inner),
                ValueType::Sig,
                typed_expr.span,
            )
        }
        crate::sema::TypedExprKind::LiftFloatToSig64(typed_expr) => {
            let inner = lower_primitive_expr(typed_expr, program, lowering);
            push_node(
                lowering,
                NodeOp::LiftFloatToSig64(inner),
                ValueType::Sig64,
                typed_expr.span,
            )
        }
        crate::sema::TypedExprKind::Feedback {
            id,
            name: _,
            initial,
            body,
        } => lower_feedback(value, *id, initial, body, program, lowering),
        crate::sema::TypedExprKind::FoldSeq {
            sequence,
            initial,
            reducer,
        } => lower_inline_loop(
            value,
            sequence,
            Some(initial),
            reducer,
            false,
            true,
            program,
            lowering,
        )
        .into_node(),
        crate::sema::TypedExprKind::FoldEvents {
            events,
            initial,
            reducer,
        } => lower_inline_loop(
            value,
            events,
            Some(initial),
            reducer,
            true,
            true,
            program,
            lowering,
        )
        .into_node(),
        crate::sema::TypedExprKind::EachSeq { sequence, body } => {
            lower_inline_loop(value, sequence, None, body, false, false, program, lowering)
                .into_node()
        }
        crate::sema::TypedExprKind::EachEvents { events, body } => {
            lower_inline_loop(value, events, None, body, true, false, program, lowering).into_node()
        }
        crate::sema::TypedExprKind::RecordFeedback { .. } => {
            panic!("record feedback was already lowered")
        }
        crate::sema::TypedExprKind::Step { .. } => {
            panic!("record feedback must be lowered as a structured value")
        }
        crate::sema::TypedExprKind::Record { .. }
        | crate::sema::TypedExprKind::Variant { .. }
        | crate::sema::TypedExprKind::FieldAccess { .. }
        | crate::sema::TypedExprKind::TimedFieldAccess { .. }
        | crate::sema::TypedExprKind::EventFieldAccess { .. }
        | crate::sema::TypedExprKind::Match { .. }
        | crate::sema::TypedExprKind::Sequence(_)
        | crate::sema::TypedExprKind::At { .. }
        | crate::sema::TypedExprKind::Emit { .. }
        | crate::sema::TypedExprKind::Scheduler
        | crate::sema::TypedExprKind::Schedule { .. }
        | crate::sema::TypedExprKind::Cancel { .. }
        | crate::sema::TypedExprKind::Reschedule { .. }
        | crate::sema::TypedExprKind::Find { .. }
        | crate::sema::TypedExprKind::Clear { .. }
        | crate::sema::TypedExprKind::SchedulerEvents { .. }
        | crate::sema::TypedExprKind::OptionSome(_)
        | crate::sema::TypedExprKind::OptionNone => {
            lower_structured_expression(value, program, lowering).into_node()
        }
    }
}

pub fn lower_modules(
    program: &TypedModuleGraph,
    symbols: &SymbolStorage,
    sample_rate: u32,
) -> Graph {
    lower_modules_impl(program, symbols, sample_rate).0
}

pub(crate) fn lower_modules_checked(
    program: &TypedModuleGraph,
    symbols: &SymbolStorage,
    sample_rate: u32,
) -> Result<Graph, crate::Diagnostic> {
    let (graph, overflow) = lower_modules_impl(program, symbols, sample_rate);
    match overflow {
        Some(span) => Err(event_size_overflow_diagnostic(span)),
        None => Ok(graph),
    }
}

fn lower_modules_impl(
    program: &TypedModuleGraph,
    symbols: &SymbolStorage,
    sample_rate: u32,
) -> (Graph, Option<SourceSpan>) {
    let entry_program = program.entry_program();
    let mut binding_definitions = BTreeMap::new();
    let mut function_definitions = BTreeMap::new();
    let mut functions = Vec::new();

    for module in &program.modules {
        for declaration in &module.declarations {
            match &declaration.declaration {
                TypedTopDecl::Binding(binding) => {
                    binding_definitions.insert(binding.id, module.id);
                }
                TypedTopDecl::Function(function) => {
                    function_definitions.insert(function.id, module.id);
                    functions.push(function);
                }
                TypedTopDecl::Event(declaration) => {
                    binding_definitions.insert(declaration.binding, module.id);
                }
                TypedTopDecl::Type(_) => {}
            }
        }
    }
    functions.sort_by_key(|function| function.id.index());

    let mut lowering = Lowering {
        nodes: Vec::new(),
        node_types: BTreeMap::new(),
        next_id: 0,
        roots: Vec::new(),
        bindings: BTreeMap::new(),
        functions,
        call_stack: Vec::new(),
        modules: Some(ModuleLowering {
            program,
            binding_definitions,
            function_definitions,
            instantiated: BTreeSet::new(),
        }),
        sample_rate,
        next_feedback_group: 0,
        next_control: 0,
        symbols: symbols.clone(),
        type_arguments: BTreeMap::new(),
        const_arguments: BTreeMap::new(),
        store_templates: Vec::new(),
        stores: Vec::new(),
        sequence_templates: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_indices: BTreeMap::new(),
        next_emit: 0,
        event_memory_bytes: 0,
        control_bytes: 0,
        event_memory_overflow_span: None,
        last_capacity_span: None,
    };
    ensure_module(program.entry, &entry_program, &mut lowering);
    let output = lowering
        .bindings
        .get(&program.output)
        .cloned()
        .expect("typed module output must be lowered")
        .into_node();

    finalize_event_queues(&mut lowering.events);
    let (event_memory_bytes, overflow_span) = finish_event_memory(&lowering, program.render.span);
    let graph = Graph {
        nodes: lowering.nodes,
        roots: lowering.roots,
        output,
        render_samples: program.render.render_samples,
        stores: lowering.stores,
        sequences: lowering.sequences,
        events: lowering.events,
        event_memory_bytes,
    };
    (graph, overflow_span)
}

pub fn lower(program: &TypedProgram, symbols: &SymbolStorage, sample_rate: u32) -> Graph {
    lower_impl(program, symbols, sample_rate).0
}

pub(crate) fn lower_checked(
    program: &TypedProgram,
    symbols: &SymbolStorage,
    sample_rate: u32,
) -> Result<Graph, crate::Diagnostic> {
    let (graph, overflow) = lower_impl(program, symbols, sample_rate);
    match overflow {
        Some(span) => Err(event_size_overflow_diagnostic(span)),
        None => Ok(graph),
    }
}

fn lower_impl(
    program: &TypedProgram,
    symbols: &SymbolStorage,
    sample_rate: u32,
) -> (Graph, Option<SourceSpan>) {
    let functions = program.functions().collect();
    let mut lowering = Lowering {
        nodes: Vec::new(),
        node_types: BTreeMap::new(),
        next_id: 0,
        roots: Vec::new(),
        bindings: BTreeMap::new(),
        functions,
        call_stack: Vec::new(),
        modules: None,
        sample_rate,
        next_feedback_group: 0,
        next_control: 0,
        symbols: symbols.clone(),
        type_arguments: BTreeMap::new(),
        const_arguments: BTreeMap::new(),
        store_templates: Vec::new(),
        stores: Vec::new(),
        sequence_templates: Vec::new(),
        sequences: Vec::new(),
        events: Vec::new(),
        event_indices: BTreeMap::new(),
        next_emit: 0,
        event_memory_bytes: 0,
        control_bytes: 0,
        event_memory_overflow_span: None,
        last_capacity_span: None,
    };

    for declaration in &program.declarations {
        match declaration {
            TypedTopDecl::Binding(binding) => {
                let value = lower_expr(&binding.value, program, &mut lowering);
                lowering.bindings.insert(binding.id, value.clone());
                push_roots(&value, &mut lowering);
            }
            TypedTopDecl::Event(declaration) => {
                let stream = account_event_declaration(declaration, &mut lowering);
                lowering
                    .bindings
                    .insert(declaration.binding, LoweredValue::Events(stream));
            }
            TypedTopDecl::Function(_) | TypedTopDecl::Type(_) => {}
        }
    }

    let output = lowering
        .bindings
        .get(&program.output)
        .cloned()
        .expect("typed output must already be lowered")
        .into_node();

    finalize_event_queues(&mut lowering.events);
    let (event_memory_bytes, overflow_span) = finish_event_memory(&lowering, program.render.span);
    let graph = Graph {
        nodes: lowering.nodes,
        roots: lowering.roots,
        output,
        render_samples: program.render.render_samples,
        stores: lowering.stores,
        sequences: lowering.sequences,
        events: lowering.events,
        event_memory_bytes,
    };
    (graph, overflow_span)
}
