use std::collections::{BTreeMap, BTreeSet};

use crate::{
    SourceSpan,
    ir::{
        CallOrigin, CompareOp, Node, NodeId, NodeOp, NodeOrigin, StateGroupId, StoreDescriptor,
        ValueType, WordOp,
    },
    module::ModuleId,
    sema::{
        BindingId, BuiltinId, ConstArgument, ConstParameterId, ContainerType, FieldId, FunctionId,
        GenericArgument, LayoutContext, OptionType, SymbolStorage, TimedField, TimedType, Type,
        TypeId, TypeParameterId, TypedBinding, TypedEventDecl, TypedExpr, TypedExprKind,
        TypedFunction, TypedModuleGraph, TypedPattern, TypedPatternKind, TypedProgram,
        TypedTopDecl, VariantId, batch_live_bytes, checked_delay_frames, layout_of, seq_live_bytes,
        store_live_bytes,
    },
    syntax::BinaryOp,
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
    Sequence(Vec<LoweredValue>),
    Timed {
        at: NodeId,
        payload: Box<LoweredValue>,
    },
    Option {
        tag: NodeId,
        payload: Box<LoweredValue>,
    },
    Store(usize),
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
    next_id: usize,
    roots: Vec<NodeId>,
    bindings: BTreeMap<BindingId, LoweredValue>,
    functions: Vec<&'a TypedFunction>,
    call_stack: Vec<CallOrigin>,
    modules: Option<ModuleLowering<'a>>,
    sample_rate: u32,
    next_feedback_group: usize,
    symbols: SymbolStorage,
    type_arguments: BTreeMap<TypeParameterId, Type>,
    const_arguments: BTreeMap<ConstParameterId, ConstArgument>,
    store_templates: Vec<LoweredValue>,
    stores: Vec<StoreDescriptor>,
    event_memory_bytes: usize,
}

fn push_node(
    lowering: &mut Lowering,
    op: NodeOp,
    result_type: ValueType,
    primary: SourceSpan,
) -> NodeId {
    let id = NodeId::new(lowering.next_id);
    lowering.next_id += 1;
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
        LoweredValue::Sequence(elements) => {
            for element in elements {
                push_roots(element, lowering);
            }
        }
        LoweredValue::Timed { at, payload } | LoweredValue::Option { tag: at, payload } => {
            lowering.roots.push(*at);
            push_roots(payload, lowering);
        }
        LoweredValue::Store(_) => {}
    }
}

fn account_event_declaration(declaration: &TypedEventDecl, lowering: &mut Lowering) {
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
    lowering.event_memory_bytes = lowering
        .event_memory_bytes
        .checked_add(batch_live_bytes(payload, capacity).expect("checked event batch bytes"))
        .expect("checked event memory");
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
            TypedTopDecl::Event(declaration) => account_event_declaration(declaration, lowering),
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
        Type::Seq(_) | Type::Store(_) | Type::Events(_) => {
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
                _ => unreachable!(),
            }
        }
        Type::Timed(id) => {
            let definition = symbols.timed(id).expect("interned Timed");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Timed(symbols.intern_timed(TimedType { payload }))
        }
        Type::Option(id) => {
            let definition = symbols.option(id).expect("interned Option");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Option(symbols.intern_option(OptionType { payload }))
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
    lowering
        .nodes
        .iter()
        .find(|node| node.id == id)
        .expect("lowered node must have a result type")
        .result_type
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
        Type::Parameter(_) | Type::Seq(_) | Type::Store(_) | Type::Events(_) => {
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
        LoweredValue::Variant { .. } => runtime_variant(value, span, lowering),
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
        LoweredValue::Sequence(_) | LoweredValue::Store(_) => {
            panic!("nested containers cannot be Store elements")
        }
    }
}

fn flatten_initial_leaves(value: &LoweredValue, lowering: &Lowering, leaves: &mut Vec<NodeId>) {
    match value {
        LoweredValue::Node(node) => match &lowering.nodes[node.index()].op {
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
        LoweredValue::Sequence(_) | LoweredValue::Store(_) => {
            panic!("nested containers cannot be Store elements")
        }
    }
}

fn select_values(
    condition: NodeId,
    when_true: LoweredValue,
    when_false: LoweredValue,
    span: SourceSpan,
    lowering: &mut Lowering,
) -> LoweredValue {
    match (when_true, when_false) {
        (LoweredValue::Node(left), LoweredValue::Node(right)) => {
            let result_type = node_result_type(lowering, right);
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
                fields: left,
            },
            LoweredValue::Record {
                record: right_record,
                fields: right,
            },
        ) if left_record == right_record => LoweredValue::Record {
            record: left_record,
            fields: left
                .into_iter()
                .zip(right)
                .map(|((left_id, left), (right_id, right))| {
                    debug_assert_eq!(left_id, right_id);
                    (
                        left_id,
                        select_values(condition, left, right, span, lowering),
                    )
                })
                .collect(),
        },
        (
            LoweredValue::RuntimeVariant {
                parent: left_parent,
                tag: left_tag,
                constructors: left,
            },
            LoweredValue::RuntimeVariant {
                parent: right_parent,
                tag: right_tag,
                constructors: right,
            },
        ) if left_parent == right_parent => {
            let tag = select_values(
                condition,
                LoweredValue::Node(left_tag),
                LoweredValue::Node(right_tag),
                span,
                lowering,
            )
            .into_node();
            let constructors = left
                .into_iter()
                .zip(right)
                .map(
                    |((left_variant, left_fields), (right_variant, right_fields))| {
                        debug_assert_eq!(left_variant, right_variant);
                        let fields = left_fields
                            .into_iter()
                            .zip(right_fields)
                            .map(|((left_id, left), (right_id, right))| {
                                debug_assert_eq!(left_id, right_id);
                                (
                                    left_id,
                                    select_values(condition, left, right, span, lowering),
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
            LoweredValue::Timed {
                at: left_at,
                payload: left,
            },
            LoweredValue::Timed {
                at: right_at,
                payload: right,
            },
        ) => LoweredValue::Timed {
            at: select_values(
                condition,
                LoweredValue::Node(left_at),
                LoweredValue::Node(right_at),
                span,
                lowering,
            )
            .into_node(),
            payload: Box::new(select_values(condition, *left, *right, span, lowering)),
        },
        (
            LoweredValue::Option {
                tag: left_tag,
                payload: left,
            },
            LoweredValue::Option {
                tag: right_tag,
                payload: right,
            },
        ) => LoweredValue::Option {
            tag: select_values(
                condition,
                LoweredValue::Node(left_tag),
                LoweredValue::Node(right_tag),
                span,
                lowering,
            )
            .into_node(),
            payload: Box::new(select_values(condition, *left, *right, span, lowering)),
        },
        (left @ LoweredValue::Variant { .. }, right)
        | (left @ LoweredValue::RuntimeVariant { .. }, right)
        | (left, right @ LoweredValue::Variant { .. })
        | (left, right @ LoweredValue::RuntimeVariant { .. }) => select_values(
            condition,
            runtime_variant(left, span, lowering),
            runtime_variant(right, span, lowering),
            span,
            lowering,
        ),
        _ => panic!("checked indexed values must have identical runtime layouts"),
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
        BuiltinId::SEQ_GET => {
            let sequence = lower_expr(&arguments[0], program, lowering);
            let index = lower_primitive_expr(&arguments[1], program, lowering);
            let LoweredValue::Sequence(mut elements) = sequence else {
                panic!("checked seq_get requires a sequence")
            };
            let capacity = elements.len() as u64;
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
            let element_type = context_element_type(arguments[0].ty, lowering);
            let mut result = elements
                .pop()
                .unwrap_or_else(|| zero_value(element_type, value.span, lowering));
            for (position, element) in elements.into_iter().enumerate().rev() {
                let position_node = push_node(
                    lowering,
                    NodeOp::ConstU64(position as u64),
                    ValueType::U64,
                    value.span,
                );
                let condition = push_node(
                    lowering,
                    NodeOp::Compare {
                        operator: CompareOp::EqualEqual,
                        left: checked,
                        right: position_node,
                    },
                    ValueType::Bool,
                    value.span,
                );
                result = select_values(condition, element, result, value.span, lowering);
            }
            result
        }
        BuiltinId::STORE_FROM_SEQ => {
            let initial = lower_expr(&arguments[0], program, lowering);
            push_roots(&initial, lowering);
            let LoweredValue::Sequence(elements) = initial else {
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
            let layout = layout_of(
                element_type,
                LayoutContext::SequenceElement,
                &lowering.symbols,
            )
            .expect("checked Store layout");
            let live_bytes = store_live_bytes(layout, capacity).expect("checked Store bytes");
            let journal_bytes =
                seq_live_bytes(layout, capacity).expect("checked Store journal bytes");
            lowering.event_memory_bytes = lowering
                .event_memory_bytes
                .checked_add(live_bytes)
                .and_then(|bytes| bytes.checked_add(journal_bytes))
                .expect("checked event memory");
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
        LoweredValue::Node(node) => {
            let result_type = node_result_type(lowering, node);
            let position = *leaf;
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
        LoweredValue::Variant { .. } | LoweredValue::Sequence(_) | LoweredValue::Store(_) => {
            panic!("Store template must contain only runtime-compatible leaves")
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
        next_id: start,
        roots: Vec::new(),
        bindings: lowering.bindings.clone(),
        functions: lowering.functions.clone(),
        call_stack: lowering.call_stack.clone(),
        modules: lowering.modules.clone(),
        sample_rate: lowering.sample_rate,
        next_feedback_group: lowering.next_feedback_group,
        symbols: lowering.symbols.clone(),
        type_arguments: lowering.type_arguments.clone(),
        const_arguments: lowering.const_arguments.clone(),
        store_templates: Vec::new(),
        stores: Vec::new(),
        event_memory_bytes: 0,
    };
    let output = lower_expr(expression, program, &mut nested).into_node();
    let has_store = !nested.stores.is_empty();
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
        lowering.event_memory_bytes = lowering
            .event_memory_bytes
            .checked_add(true_bytes)
            .and_then(|bytes| bytes.checked_add(false_bytes))
            .expect("checked lazy event memory");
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
            let lowered = LoweredValue::Sequence(
                elements
                    .iter()
                    .map(|element| lower_expr(element, program, lowering))
                    .collect(),
            );
            let definition = context_container(value.ty, lowering);
            let ConstArgument::Value(capacity) = definition.capacity else {
                panic!("sequence capacity must be concrete after monomorphization")
            };
            let layout = layout_of(
                definition.element,
                LayoutContext::SequenceElement,
                &lowering.symbols,
            )
            .expect("checked sequence layout");
            lowering.event_memory_bytes = lowering
                .event_memory_bytes
                .checked_add(seq_live_bytes(layout, capacity).expect("checked sequence bytes"))
                .expect("checked event memory");
            lowered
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
        TypedExprKind::Match { scrutinee, arms } => {
            let scrutinee = lower_expr(scrutinee, program, lowering);
            push_roots(&scrutinee, lowering);
            for arm in arms {
                let mut saved = Vec::new();
                if bind_lowered_pattern(&arm.pattern, &scrutinee, lowering, &mut saved) {
                    let result = lower_expr(&arm.body, program, lowering);
                    restore_bindings(lowering, saved);
                    return result;
                }
                restore_bindings(lowering, saved);
            }
            panic!("an exhaustive match must select an arm during lowering")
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
                    | BuiltinId::STORE_FROM_SEQ
                    | BuiltinId::STORE_GET
                    | BuiltinId::STORE_SET
            )
    ) {
        return lower_bounded_builtin(value, program, lowering);
    }
    match &value.kind {
        TypedExprKind::RecordFeedback { .. } => lower_record_feedback(value, program, lowering),
        TypedExprKind::Step { .. } => {
            panic!("step must be lowered by its enclosing record feedback")
        }
        TypedExprKind::Record { .. }
        | TypedExprKind::Variant { .. }
        | TypedExprKind::FieldAccess { .. }
        | TypedExprKind::TimedFieldAccess { .. }
        | TypedExprKind::Match { .. }
        | TypedExprKind::Sequence(_)
        | TypedExprKind::At { .. }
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
        Type::Record(_)
        | Type::Variant(_)
        | Type::Seq(_)
        | Type::Store(_)
        | Type::Events(_)
        | Type::Timed(_)
        | Type::Option(_) => {
            return lower_structured_expression(value, program, lowering).into_node();
        }
        Type::Parameter(_) => panic!("generic parameter must be instantiated before IR lowering"),
    };

    match &value.kind {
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
        | crate::sema::TypedExprKind::Match { .. }
        | crate::sema::TypedExprKind::Sequence(_)
        | crate::sema::TypedExprKind::At { .. }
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
                TypedTopDecl::Type(_) | TypedTopDecl::Event(_) => {}
            }
        }
    }
    functions.sort_by_key(|function| function.id.index());

    let mut lowering = Lowering {
        nodes: Vec::new(),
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
        symbols: symbols.clone(),
        type_arguments: BTreeMap::new(),
        const_arguments: BTreeMap::new(),
        store_templates: Vec::new(),
        stores: Vec::new(),
        event_memory_bytes: 0,
    };
    ensure_module(program.entry, &entry_program, &mut lowering);
    let output = lowering
        .bindings
        .get(&program.output)
        .cloned()
        .expect("typed module output must be lowered")
        .into_node();

    Graph {
        nodes: lowering.nodes,
        roots: lowering.roots,
        output,
        render_samples: program.render.render_samples,
        stores: lowering.stores,
        event_memory_bytes: lowering.event_memory_bytes,
    }
}

pub fn lower(program: &TypedProgram, symbols: &SymbolStorage, sample_rate: u32) -> Graph {
    let functions = program.functions().collect();
    let mut lowering = Lowering {
        nodes: Vec::new(),
        next_id: 0,
        roots: Vec::new(),
        bindings: BTreeMap::new(),
        functions,
        call_stack: Vec::new(),
        modules: None,
        sample_rate,
        next_feedback_group: 0,
        symbols: symbols.clone(),
        type_arguments: BTreeMap::new(),
        const_arguments: BTreeMap::new(),
        store_templates: Vec::new(),
        stores: Vec::new(),
        event_memory_bytes: 0,
    };

    for declaration in &program.declarations {
        match declaration {
            TypedTopDecl::Binding(binding) => {
                let value = lower_expr(&binding.value, program, &mut lowering);
                lowering.bindings.insert(binding.id, value.clone());
                push_roots(&value, &mut lowering);
            }
            TypedTopDecl::Event(declaration) => {
                account_event_declaration(declaration, &mut lowering)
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

    Graph {
        nodes: lowering.nodes,
        roots: lowering.roots,
        output,
        render_samples: program.render.render_samples,
        stores: lowering.stores,
        event_memory_bytes: lowering.event_memory_bytes,
    }
}
