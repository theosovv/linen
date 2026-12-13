use std::collections::{BTreeMap, BTreeSet};

use crate::{
    SourceSpan,
    ir::{
        CallOrigin, CompareOp, Node, NodeId, NodeOp, NodeOrigin, RandomStreamId, StateGroupId,
        ValueType, WordOp,
    },
    module::ModuleId,
    sema::{
        BindingId, BuiltinId, FieldId, FunctionId, Type, TypeId, TypedBinding, TypedExpr,
        TypedExprKind, TypedFunction, TypedModuleGraph, TypedPattern, TypedPatternKind,
        TypedProgram, TypedTopDecl, VariantId, checked_delay_frames,
    },
    syntax::BinaryOp,
};

use super::{Graph, IrVerifyError, LazyRegion, graph::const_float_value};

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
        let TypedTopDecl::Binding(binding) = &declaration.declaration else {
            continue;
        };
        let value = lower_expr(&binding.value, entry_program, lowering);
        lowering.bindings.insert(binding.id, value.clone());
        push_roots(&value, lowering);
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

fn lower_function_call(
    expression: &TypedExpr,
    function: FunctionId,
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
    result
}

fn lower_polyblep_builtin(
    _value: &TypedExpr,
    builtin: BuiltinId,
    arguments: &[TypedExpr],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    assert_eq!(
        arguments.len(),
        1,
        "PolyBLEP oscillator arity must be checked before lowering"
    );

    let frequency_expression = &arguments[0];
    let frequency = lower_primitive_expr(frequency_expression, program, lowering);
    let op = match builtin {
        BuiltinId::SAW_POLYBLEP => NodeOp::SawPolyblep(frequency),
        BuiltinId::SQUARE_POLYBLEP => NodeOp::SquarePolyblep(frequency),
        _ => panic!("non-PolyBLEP builtin passed to PolyBLEP lowering"),
    };

    push_node(lowering, op, ValueType::Sig, frequency_expression.span)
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
        LoweredValue::Variant { .. } => panic!("record feedback output cannot be a variant"),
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

fn lower_builtin(
    value: &TypedExpr,
    builtin: BuiltinId,
    arguments: &[TypedExpr],
    program: &TypedProgram,
    lowering: &mut Lowering,
) -> NodeId {
    match builtin {
        BuiltinId::SINE => {
            assert_eq!(
                arguments.len(),
                1,
                "sine arity must be checked before lowering"
            );

            let frequency_expression = &arguments[0];
            let frequency = lower_primitive_expr(frequency_expression, program, lowering);

            push_node(
                lowering,
                NodeOp::Sine(frequency),
                ValueType::Sig,
                frequency_expression.span,
            )
        }
        BuiltinId::PHASOR => {
            assert_eq!(
                arguments.len(),
                1,
                "phasor arity must be checked before lowering"
            );

            let frequency_expression = &arguments[0];
            let frequency = lower_primitive_expr(frequency_expression, program, lowering);

            push_node(
                lowering,
                NodeOp::Phasor(frequency),
                ValueType::Sig,
                frequency_expression.span,
            )
        }
        BuiltinId::SAW => {
            assert_eq!(
                arguments.len(),
                1,
                "saw arity must be checked before lowering"
            );

            let frequency_expression = &arguments[0];
            let frequency = lower_primitive_expr(frequency_expression, program, lowering);

            push_node(
                lowering,
                NodeOp::Saw(frequency),
                ValueType::Sig,
                frequency_expression.span,
            )
        }
        BuiltinId::SQUARE => {
            assert_eq!(
                arguments.len(),
                1,
                "square arity must be checked before lowering"
            );

            let frequency_expression = &arguments[0];
            let frequency = lower_primitive_expr(frequency_expression, program, lowering);

            push_node(
                lowering,
                NodeOp::Square(frequency),
                ValueType::Sig,
                frequency_expression.span,
            )
        }
        BuiltinId::TRIANGLE => {
            assert_eq!(
                arguments.len(),
                1,
                "triangle arity must be checked before lowering"
            );

            let frequency_expression = &arguments[0];
            let frequency = lower_primitive_expr(frequency_expression, program, lowering);

            push_node(
                lowering,
                NodeOp::Triangle(frequency),
                ValueType::Sig,
                frequency_expression.span,
            )
        }
        BuiltinId::GAIN => {
            assert_eq!(
                arguments.len(),
                2,
                "gain arity must be checked before lowering"
            );

            let input = lower_primitive_expr(&arguments[0], program, lowering);
            let amount = lower_primitive_expr(&arguments[1], program, lowering);

            push_node(
                lowering,
                NodeOp::Mul(input, amount),
                ValueType::Sig,
                value.span,
            )
        }
        BuiltinId::MIX => {
            assert_eq!(
                arguments.len(),
                3,
                "mix arity must be checked before lowering"
            );

            let a = lower_primitive_expr(&arguments[0], program, lowering);
            let b = lower_primitive_expr(&arguments[1], program, lowering);
            let balance = lower_primitive_expr(&arguments[2], program, lowering);

            let one = push_node(
                lowering,
                NodeOp::ConstFloat(1.0),
                ValueType::Float,
                value.span,
            );
            let one = push_node(
                lowering,
                NodeOp::LiftFloatToSig(one),
                ValueType::Sig,
                value.span,
            );
            let a_weight = push_node(
                lowering,
                NodeOp::Sub(one, balance),
                ValueType::Sig,
                value.span,
            );
            let left = push_node(
                lowering,
                NodeOp::Mul(a, a_weight),
                ValueType::Sig,
                value.span,
            );
            let right = push_node(
                lowering,
                NodeOp::Mul(b, balance),
                ValueType::Sig,
                value.span,
            );

            push_node(
                lowering,
                NodeOp::Add(left, right),
                ValueType::Sig,
                value.span,
            )
        }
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
        BuiltinId::PAN => {
            assert_eq!(
                arguments.len(),
                2,
                "pan arity must be checked before lowering"
            );

            let input = lower_primitive_expr(&arguments[0], program, lowering);
            let position_expression = &arguments[1];
            let position = lower_primitive_expr(position_expression, program, lowering);

            push_node(
                lowering,
                NodeOp::Pan(input, position),
                ValueType::Stereo,
                position_expression.span,
            )
        }
        BuiltinId::NOISE => {
            assert_eq!(
                arguments.len(),
                1,
                "noise arity must be checked before lowering"
            );

            let seed = lower_primitive_expr(&arguments[0], program, lowering);
            let seed_value = const_float_value(&lowering.nodes, seed)
                .expect("noise seed must be a checked compile-time Float");

            push_node(
                lowering,
                NodeOp::Noise {
                    seed,
                    stream: RandomStreamId::new(seed_value as u64),
                },
                ValueType::Sig,
                value.span,
            )
        }
        BuiltinId::SAW_POLYBLEP | BuiltinId::SQUARE_POLYBLEP => {
            lower_polyblep_builtin(value, builtin, arguments, program, lowering)
        }
        BuiltinId::ONE_POLE_LOWPASS => {
            let input = lower_primitive_expr(&arguments[0], program, lowering);
            let cutoff = lower_primitive_expr(&arguments[1], program, lowering);

            push_node(
                lowering,
                NodeOp::OnePoleLowpass { input, cutoff },
                ValueType::Sig,
                value.span,
            )
        }
        BuiltinId::BIQUAD_LOWPASS => {
            let input = lower_primitive_expr(&arguments[0], program, lowering);
            let cutoff = lower_primitive_expr(&arguments[1], program, lowering);
            let q = lower_primitive_expr(&arguments[2], program, lowering);

            push_node(
                lowering,
                NodeOp::BiquadLowpass { input, cutoff, q },
                ValueType::Sig,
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
) -> LazyRegion {
    let mut nested = Lowering {
        nodes: Vec::new(),
        next_id: start,
        roots: Vec::new(),
        bindings: lowering.bindings.clone(),
        functions: lowering.functions.clone(),
        call_stack: lowering.call_stack.clone(),
        modules: None,
        sample_rate: lowering.sample_rate,
        next_feedback_group: lowering.next_feedback_group,
    };
    let output = lower_expr(expression, program, &mut nested).into_node();
    LazyRegion {
        nodes: nested.nodes,
        output,
    }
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
    let when_true = lower_lazy_region(&arguments[1], program, lowering, start);
    let when_false = lower_lazy_region(
        &arguments[2],
        program,
        lowering,
        start + lazy_region_len(&when_true),
    );
    let pure = when_true
        .nodes
        .iter()
        .chain(&when_false.nodes)
        .all(|node| node.op.optimization_class() == super::OptimizationClass::Pure);
    if pure {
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
        _ => panic!("legacy builtin passed to stage-7G lowering"),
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
        } => lower_function_call(value, *function, arguments, program, lowering),
        TypedExprKind::Group(inner) => lower_expr(inner, program, lowering),
        TypedExprKind::Block { bindings, result } => {
            lower_block(bindings, result, program, lowering)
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
    match &value.kind {
        TypedExprKind::RecordFeedback { .. } => lower_record_feedback(value, program, lowering),
        TypedExprKind::Step { .. } => {
            panic!("step must be lowered by its enclosing record feedback")
        }
        TypedExprKind::Record { .. }
        | TypedExprKind::Variant { .. }
        | TypedExprKind::FieldAccess { .. }
        | TypedExprKind::Match { .. } => lower_structured_expression(value, program, lowering),
        TypedExprKind::Identifier { .. }
        | TypedExprKind::FunctionCall { .. }
        | TypedExprKind::Group(_)
        | TypedExprKind::Block { .. }
            if matches!(value.ty, Type::Record(_) | Type::Variant(_)) =>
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
    let ty = match value.ty {
        Type::Float => ValueType::Float,
        Type::Sig => ValueType::Sig,
        Type::Sig64 => ValueType::Sig64,
        Type::U64 => ValueType::U64,
        Type::Bool => ValueType::Bool,
        Type::Stereo => ValueType::Stereo,
        Type::Record(_) | Type::Variant(_) => {
            return lower_structured_expression(value, program, lowering).into_node();
        }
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
        } => lower_builtin(value, *builtin, arguments, program, lowering),
        crate::sema::TypedExprKind::FunctionCall {
            function,
            callee: _,
            arguments,
        } => lower_function_call(value, *function, arguments, program, lowering).into_node(),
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
        | crate::sema::TypedExprKind::Match { .. } => {
            lower_structured_expression(value, program, lowering).into_node()
        }
    }
}

pub fn lower_modules(program: &TypedModuleGraph, sample_rate: u32) -> Graph {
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
                TypedTopDecl::Type(_) => {}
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
    }
}

pub fn lower(program: &TypedProgram, sample_rate: u32) -> Graph {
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
    };

    for declaration in &program.declarations {
        let TypedTopDecl::Binding(binding) = declaration else {
            continue;
        };
        let value = lower_expr(&binding.value, program, &mut lowering);

        lowering.bindings.insert(binding.id, value.clone());
        push_roots(&value, &mut lowering);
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
    }
}
