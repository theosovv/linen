mod common;

use linen::ir::NodeOp;
use linen::kernel::{FrameKernel, FrameKernelIr};
use linen::module::ModuleSourceSet;
use linen::sema::{
    Layout, LayoutContext, Type, TypedTopDecl, event_layout, layout_of, record_layout,
    seq_live_bytes, store_live_bytes, timed_layout, variant_layout,
};
use linen::vm::{VmConfig, VmRuntimeError};
use linen::{CompileConfig, ErrorCode, RenderConfig, check_modules, create_vm};

const SECOND: &str =
    "let second = <T, const N: U64>(input: Seq<T, N>, index: U64): T => seq_get(input, index);";

fn compile(source: &str) -> linen::CompiledProgram {
    common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 2,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("bounded source must compile")
}

fn diagnostic(source: &str) -> linen::Diagnostic {
    common::compile_with_stdlib(source, RenderConfig::default())
        .result
        .expect_err("bounded source must be rejected")
        .as_diagnostic()
        .expect("source error must be a diagnostic")
        .clone()
}

fn safe_values(program: &linen::CompiledProgram) -> Vec<f32> {
    let ir = FrameKernelIr::lower(&program.bytecode).expect("kernel lowering must succeed");
    let mut kernel = FrameKernel::new(
        &ir,
        VmConfig {
            sample_rate: program.config.sample_rate,
            block_size: program.config.block_size,
            max_delay_buffer_bytes: program.config.max_delay_buffer_bytes,
            max_vm_memory_bytes: program.config.max_vm_memory_bytes,
            max_event_memory_bytes: program.config.max_event_memory_bytes,
        },
    )
    .expect("kernel creation must succeed");
    let frames = program.typed.render.render_samples as usize;
    let channels = program.bytecode.output.channels();
    let mut result = Vec::with_capacity(frames * channels);
    let mut block = vec![0.0; program.config.block_size * channels];
    while result.len() < frames * channels {
        let remaining = frames - result.len() / channels;
        let count = remaining.min(program.config.block_size);
        let length = count * channels;
        kernel
            .render_into(&mut block[..length])
            .map_err(|error| kernel.map_runtime_error(error))
            .expect("safe kernel render must succeed");
        result.extend_from_slice(&block[..length]);
    }
    result
}

fn runtime_error(program: &linen::CompiledProgram) -> VmRuntimeError {
    let mut vm = create_vm(program).expect("VM creation must succeed");
    let mut block = vec![0.0; program.config.block_size * program.bytecode.output.channels()];
    vm.render_into(&mut block)
        .expect_err("bounded source must fail at runtime")
}

#[test]
fn spec_4_11_explicit_generic_monomorphization_produces_the_selected_sample() {
    let program = compile(&format!(
        "{SECOND}\nlet answer = second<Sig, 3>([0.1, 0.2, 0.3], u64(1));\nlet out = answer;\nrender 0.375ms;"
    ));
    assert_eq!(common::vm_values(&program), [0.2, 0.2, 0.2]);
    assert_eq!(safe_values(&program), [0.2, 0.2, 0.2]);
}

#[test]
fn spec_4_11_generic_arguments_infer_from_expected_result_and_values() {
    let program = compile(&format!(
        "{SECOND}\nlet answer: Sig = second([0.1, 0.2, 0.3], u64(1));\nlet out = answer;\nrender 0.375ms;"
    ));
    assert_eq!(common::vm_values(&program), [0.2, 0.2, 0.2]);
    assert!(program.typed.declarations.iter().any(|declaration| {
        matches!(
            &declaration,
            TypedTopDecl::Binding(binding)
                if matches!(binding.value.kind, linen::sema::TypedExprKind::GenericFunctionCall { .. })
        )
    }));
}

#[test]
fn spec_4_11_exported_generic_function_monomorphizes_at_first_cross_module_use() {
    let mut sources = ModuleSourceSet::new(
        "entry.ln",
        "use \"lib.ln\" as lib;\nlet answer: Sig = lib.second([0.3, 0.4], u64(0));\nlet out = answer;\nrender 0.125ms;",
    )
    .unwrap();
    sources
        .add_module(
            "lib.ln",
            "export let second = <T, const N: U64>(input: Seq<T, N>, index: U64): T => seq_get(input, index);",
        )
        .unwrap();
    let outcome = linen::compile_modules(
        &sources,
        CompileConfig::default(),
        RenderConfig {
            sample_rate: 8_000,
            block_size: 1,
            ..RenderConfig::default()
        },
    )
    .unwrap();
    let program = outcome.result.expect("exported generic must compile");
    assert_eq!(common::vm_values(&program), [0.3]);
}

#[test]
fn spec_4_11_fixed_layout_matches_handwritten_padding_and_union_formulas() {
    let source = "type Packed = { flag: Bool, wide: Sig64, level: Sig };\ntype Choice = | A { flag: Bool } | B { wide: Sig64 };\nlet maybe: Option<Sig64> = None;\nlet out = 0.0;\nrender 1ms;";
    let outcome = common::compile_with_stdlib(source, RenderConfig::default());
    let program = outcome.result.expect("layout types must compile");
    let packed = program.typed.declarations.iter().find_map(|declaration| {
        let TypedTopDecl::Type(declaration) = declaration else {
            return None;
        };
        (declaration.name.name == "Packed").then_some(declaration.id)
    });
    let choice = program.typed.declarations.iter().find_map(|declaration| {
        let TypedTopDecl::Type(declaration) = declaration else {
            return None;
        };
        (declaration.name.name == "Choice").then_some(declaration.id)
    });
    assert_eq!(
        layout_of(
            Type::Record(packed.unwrap()),
            LayoutContext::RuntimeValue,
            &outcome.symbols
        ),
        Ok(Layout::new(24, 8))
    );
    assert_eq!(
        layout_of(
            Type::Variant(choice.unwrap()),
            LayoutContext::RuntimeValue,
            &outcome.symbols
        ),
        Ok(Layout::new(16, 8))
    );
    let option = program.typed.declarations.iter().find_map(|declaration| {
        let TypedTopDecl::Binding(binding) = declaration else {
            return None;
        };
        (binding.name.name == "maybe").then_some(binding.value.ty)
    });
    assert_eq!(
        layout_of(
            option.unwrap(),
            LayoutContext::RuntimeValue,
            &outcome.symbols
        ),
        Ok(Layout::new(16, 8))
    );
    assert_eq!(
        record_layout(&[Layout::new(1, 1), Layout::new(8, 8), Layout::new(4, 4)]),
        Ok(Layout::new(24, 8))
    );
    assert_eq!(
        variant_layout(&[Layout::new(1, 1), Layout::new(8, 8)]),
        Ok(Layout::new(16, 8))
    );
    assert_eq!(timed_layout(Layout::new(4, 4)), Ok(Layout::new(16, 8)));
    assert_eq!(event_layout(Layout::new(4, 4)), Ok(Layout::new(32, 8)));
    assert_eq!(seq_live_bytes(Layout::new(4, 4), 3), Ok(12));
    assert_eq!(store_live_bytes(Layout::new(4, 4), 3), Ok(24));
}

#[test]
fn spec_4_11_store_get_set_and_reset_follow_independent_state_transitions() {
    let program = compile(
        "let bank: Store<Sig, 3> = store_from_seq([0.1, 0.2, 0.3]);\nlet before = store_get(bank, u64(1));\nlet changed = store_set(bank, u64(1), 0.75);\nlet after = store_get(bank, u64(1));\nlet out = before + after * 0;\nrender 0.375ms;",
    );
    let expected = [0.2, 0.75, 0.75];
    assert_eq!(common::vm_values(&program), expected);
    assert_eq!(safe_values(&program), expected);
    assert_eq!(program.ir.event_memory_bytes, 48);
    assert_eq!(program.ir.stores.len(), 1);
    assert_eq!(program.ir.stores[0].initial.len(), 3);
    common::assert_reset_repeats(&program, &expected);
}

#[test]
fn spec_4_11_store_rejects_runtime_initial_values() {
    let error = diagnostic("let bank = store_from_seq([sin32(0.1)]);\nlet out = 0.0;\nrender 1ms;");
    assert_eq!(error.code(), ErrorCode::TypeMismatch);
    common::assert_primary(
        "let bank = store_from_seq([sin32(0.1)]);\nlet out = 0.0;\nrender 1ms;",
        &error,
        "[sin32(0.1)]",
    );
}

#[test]
fn spec_4_11_seq_and_store_bounds_have_exact_runtime_diagnostics() {
    for (source, needle) in [
        (
            "let values: Seq<Sig, 1> = [0.1];\nlet out = seq_get(values, u64(1));\nrender 0.125ms;",
            "seq_get(values, u64(1))",
        ),
        (
            "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet out = store_get(bank, u64(1));\nrender 0.125ms;",
            "store_get(bank, u64(1))",
        ),
        (
            "let empty: Seq<Sig, 0> = [];\nlet out = seq_get(empty, u64(0));\nrender 0.125ms;",
            "seq_get(empty, u64(0))",
        ),
    ] {
        let program = compile(source);
        let error = runtime_error(&program);
        let VmRuntimeError::BoundsCheckFailed {
            capacity,
            index,
            sample_index,
            ..
        } = error
        else {
            panic!("expected bounds error, got {error:?}")
        };
        assert_eq!(sample_index, 0);
        assert_eq!(index, capacity);
        let diagnostic = linen::render::runtime_error_diagnostic(&program, error)
            .expect("bounds error must retain its origin");
        assert_eq!(diagnostic.code(), ErrorCode::BoundsCheckFailed);
        assert_eq!(diagnostic.sample_index(), Some(0));
        common::assert_primary(source, &diagnostic, needle);
    }
}

#[test]
fn spec_4_11_timed_duration_frames_and_payload_use_independent_positions() {
    let program = compile(
        "let moment: Timed<Sig> = at(250ms, 0.5);\nlet frame = moment.at;\nlet payload = moment.payload;\nlet out = narrow_u64(frame) + payload;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [2_000.5]);
    assert_eq!(safe_values(&program), [2_000.5]);

    let zero = compile(
        "let moment: Timed<Sig> = at(-0s, 0.25);\nlet out = narrow_u64(moment.at) + moment.payload;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&zero), [0.25]);
}

#[test]
fn spec_4_11_invalid_duration_capacity_and_payload_have_exact_diagnostics() {
    for (source, code, needle) in [
        (
            "let moment = at(-1ms, 0.5);\nlet out = 0.0;\nrender 1ms;",
            ErrorCode::InvalidDuration,
            "1ms",
        ),
        (
            "let values: Seq<Sig, -1> = [];\nlet out = 0.0;\nrender 1ms;",
            ErrorCode::InvalidCapacity,
            "-1",
        ),
        (
            "let values: Seq<Sig, u64(1)> = [0.1];\nlet out = 0.0;\nrender 1ms;",
            ErrorCode::InvalidCapacity,
            "u64(1)",
        ),
        (
            "let values = [0.1];\nlet out = 0.0;\nrender 1ms;",
            ErrorCode::UnsupportedLayout,
            "[0.1]",
        ),
    ] {
        let error = diagnostic(source);
        assert_eq!(error.code(), code);
        common::assert_primary(source, &error, needle);
    }
}

#[test]
fn spec_4_11_event_declarations_have_deterministic_ids_and_checked_memory() {
    let program = compile(
        "event input notes: Events<Sig, 2>;\nevent output control: Events<Bool, 0>;\nevent stream internal: Events<Sig64, 1>;\nlet out = 0.0;\nrender 0.125ms;",
    );
    let events: Vec<_> = program
        .typed
        .declarations
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTopDecl::Event(declaration) => Some(declaration),
            _ => None,
        })
        .collect();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].id.index(), 0);
    assert_eq!(events[1].id.index(), 1);
    assert_eq!(events[2].id.index(), 2);
    assert_eq!(
        program.ir.event_memory_bytes,
        2 * (24 + 2 * 32)
            + 2 * 16
            + 2 * 24
            + 2 * (24 + 32)
            + 2 * 16
            + 2 * (16 + 3 * 4 * 24)
            + 2 * 40
    );
    assert!(matches!(
        program.ir.nodes.last().map(|node| &node.op),
        Some(NodeOp::LiftFloatToSig(_))
    ));
}

#[test]
fn spec_4_11_library_external_event_declaration_is_rejected_with_its_source() {
    let mut sources = ModuleSourceSet::new(
        "entry.ln",
        "use \"lib.ln\" as lib;\nlet out = 0.0;\nrender 1ms;",
    )
    .unwrap();
    sources
        .add_module("lib.ln", "event input notes: Events<Sig, 1>;")
        .unwrap();
    let outcome = check_modules(&sources, CompileConfig::default());
    let error = outcome
        .result
        .expect_err("library input must be rejected")
        .as_diagnostic()
        .expect("source diagnostic")
        .clone();
    assert_eq!(error.code(), ErrorCode::InvalidEventDeclaration);
    common::assert_primary("event input notes: Events<Sig, 1>;", &error, "notes");
    let source = outcome
        .sources
        .get(error.primary().span().source())
        .unwrap();
    assert_eq!(source.logical_name(), "lib.ln");
}

#[test]
fn spec_4_11_nested_option_and_structured_seq_preserve_typed_values() {
    let nested = compile("let maybe: Option<Option<Sig>> = None;\nlet out = 0.0;\nrender 0.125ms;");
    assert_eq!(common::vm_values(&nested), [0.0]);
    assert_eq!(safe_values(&nested), [0.0]);

    let record = compile(
        "type Pair = { left: Sig, right: Sig };\nlet pair = seq_get([Pair { left: 0.1, right: 0.2 }, Pair { left: 0.3, right: 0.4 }], u64(1));\nlet out = pair.left + pair.right;\nrender 0.125ms;",
    );
    let vm_record = common::vm_values(&record);
    let safe_record = safe_values(&record);
    common::assert_close(vm_record[0], 0.7, 0);
    common::assert_close(safe_record[0], 0.7, 0);
    common::assert_bitwise(&vm_record, &safe_record);

    let variant = compile(
        "type Choice = | A { value: Sig } | B { value: Sig };\nlet bank: Store<Choice, 2> = store_from_seq([A { value: 0.1 }, B { value: 0.2 }]);\nlet changed = store_set(bank, u64(0), B { value: 0.3 });\nlet selected = store_get(bank, u64(0));\nlet out = 0.0;\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&variant), [0.0]);
    assert_eq!(safe_values(&variant), [0.0]);
}

#[test]
fn spec_4_11_event_memory_limit_has_exact_and_over_outcomes() {
    let source = "let bank: Store<Sig, 3> = store_from_seq([0.1, 0.2, 0.3]);\nlet out = store_get(bank, u64(0));\nrender 0.125ms;";
    let program = common::compile_executable_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 1,
            ..RenderConfig::default()
        },
    )
    .result
    .expect("executable Store must compile");
    program
        .create_engine(linen::EngineConfig {
            sample_rate: 8_000,
            block_size: 1,
            max_event_memory_bytes: 48,
            ..linen::EngineConfig::default()
        })
        .expect("exact event memory must succeed");
    let error = program
        .create_engine(linen::EngineConfig {
            sample_rate: 8_000,
            block_size: 1,
            max_event_memory_bytes: 47,
            ..linen::EngineConfig::default()
        })
        .expect_err("over-limit event memory must fail");
    assert!(matches!(
        error,
        linen::EngineCreateError::VmCreate(linen::vm::VmCreateError::EventMemoryLimit {
            requested: 48,
            limit: 47,
        })
    ));
}

#[test]
fn spec_4_11_malformed_store_descriptors_are_rejected_before_execution() {
    let source = "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet out = store_get(bank, u64(0));\nrender 0.125ms;";
    let outcome = common::compile_with_stdlib(
        source,
        RenderConfig {
            sample_rate: 8_000,
            block_size: 1,
            ..RenderConfig::default()
        },
    );
    let mut program = outcome.result.expect("Store must compile");
    program.ir.stores[0].capacity = 2;
    let error =
        linen::ir::verify(&program.ir, &outcome.sources).expect_err("IR descriptor must fail");
    assert!(matches!(
        error,
        linen::ir::IrVerifyError::InvalidStore { store: 0, .. }
    ));

    let mut kernel =
        FrameKernelIr::lower(&program.bytecode).expect("kernel lowering succeeds before mutation");
    kernel.stores[0].capacity = 2;
    let error = linen::kernel::verify(&kernel).expect_err("kernel descriptor must fail");
    assert!(matches!(
        error,
        linen::kernel::KernelVerifyError::InvalidStore { store: 0, .. }
    ));
}

#[test]
fn spec_4_11_optimizer_and_debug_stripping_preserve_bounded_samples() {
    let source = "let bank: Store<Sig, 2> = store_from_seq([0.1, 0.2]);\nlet changed = store_set(bank, u64(1), 0.4);\nlet out = store_get(bank, u64(1));\nrender 0.375ms;";
    for optimization in [
        linen::OptimizationLevel::None,
        linen::OptimizationLevel::Baseline,
    ] {
        let mut program = common::compile_with_stdlib_config(
            "input.ln",
            source,
            CompileConfig {
                optimization,
                ..CompileConfig::default()
            },
            RenderConfig {
                sample_rate: 8_000,
                block_size: 2,
                ..RenderConfig::default()
            },
        )
        .result
        .expect("optimized Store must compile");
        assert_eq!(common::vm_values(&program), [0.4, 0.4, 0.4]);
        assert_eq!(safe_values(&program), [0.4, 0.4, 0.4]);
        program.bytecode.strip_debug_info();
        assert_eq!(common::vm_values(&program), [0.4, 0.4, 0.4]);
        assert_eq!(safe_values(&program), [0.4, 0.4, 0.4]);
    }
}

#[test]
fn spec_4_11_two_engines_have_independent_store_state() {
    let program = compile(
        "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet before = store_get(bank, u64(0));\nlet changed = store_set(bank, u64(0), 0.6);\nlet after = store_get(bank, u64(0));\nlet out = before + after * 0;\nrender 0.375ms;",
    );
    let render = || {
        let mut vm = create_vm(&program).unwrap();
        let mut samples = [0.0; 3];
        vm.render_into(&mut samples[..2]).unwrap();
        vm.render_into(&mut samples[2..]).unwrap();
        samples
    };
    let first = render();
    let second = render();
    assert_eq!(first, [0.1, 0.6, 0.6]);
    assert_eq!(second, first);
}

#[test]
fn spec_4_11_generated_generic_calls_cover_empty_exact_and_over_indices() {
    let literals = ["0.1", "0.2", "0.3", "0.4"];
    let expected = [0.1, 0.2, 0.3, 0.4];
    for capacity in 0..=4 {
        let values = literals[..capacity]
            .iter()
            .map(|literal| literal.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        for (index, expected_value) in expected.iter().enumerate().take(capacity + 1) {
            let source = format!(
                "{SECOND}\nlet out = second<Sig, {capacity}>([{values}], u64({index}));\nrender 0.125ms;"
            );
            let program = compile(&source);
            if index < capacity {
                assert_eq!(common::vm_values(&program), [*expected_value]);
                assert_eq!(safe_values(&program), [*expected_value]);
            } else {
                let error = runtime_error(&program);
                assert!(matches!(
                    error,
                    VmRuntimeError::BoundsCheckFailed {
                        capacity: found_capacity,
                        index: found_index,
                        sample_index: 0,
                        ..
                    } if found_capacity == capacity as u64 && found_index == index as u64
                ));
            }
        }
    }
}

#[test]
fn spec_4_11_runtime_seq_elements_evaluate_once_per_frame_and_share_state() {
    let program = compile(
        "let values = [narrow(phase(1000)), narrow(phase(2000))];\nlet first = seq_get(values, u64(0));\nlet second = seq_get(values, u64(1));\nlet out = first + second;\nrender 0.375ms;",
    );
    let expected = [0.0, 0.375, 0.75];
    common::assert_bitwise(&common::vm_values(&program), &expected);
    common::assert_bitwise(&safe_values(&program), &expected);
}

#[test]
fn spec_4_11_empty_store_and_store_set_return_follow_checked_contract() {
    let empty = compile(
        "let bank: Store<Sig, 0> = store_from_seq([]);\nlet out = store_get(bank, u64(0));\nrender 0.125ms;",
    );
    assert!(matches!(
        runtime_error(&empty),
        VmRuntimeError::BoundsCheckFailed {
            store: Some(0),
            capacity: 0,
            index: 0,
            sample_index: 0,
            ..
        }
    ));

    let changed = compile(
        "let bank: Store<Sig, 1> = store_from_seq([0.1]);\nlet out = store_set(bank, u64(0), 0.75);\nrender 0.375ms;",
    );
    assert_eq!(common::vm_values(&changed), [0.75, 0.75, 0.75]);
    assert_eq!(safe_values(&changed), [0.75, 0.75, 0.75]);
}

#[test]
fn spec_4_11_zero_argument_generic_constructor_requires_explicit_types() {
    let missing = diagnostic(
        "let empty = <T>(): Seq<T, 0> => [];\nlet value = empty();\nlet out = 0.0;\nrender 1ms;",
    );
    assert_eq!(missing.code(), ErrorCode::TypeMismatch);
    let explicit = compile(
        "let empty = <T>(): Seq<T, 0> => [];\nlet out = seq_get(empty<Sig>(), u64(0));\nrender 0.125ms;",
    );
    assert!(matches!(
        runtime_error(&explicit),
        VmRuntimeError::BoundsCheckFailed { .. }
    ));
}

#[test]
fn spec_4_11_store_inside_lazy_candidate_uses_eager_fallback_without_panic() {
    let program = compile(
        "let id = <T>(value: T): T => value;\nlet out = lazy_select32(true, store_get(store_from_seq([id<Sig>(0.4)]), u64(0)), 0.0);\nrender 0.125ms;",
    );
    assert_eq!(common::vm_values(&program), [0.4]);
    assert_eq!(safe_values(&program), [0.4]);
}

#[test]
fn spec_4_11_large_zero_sized_event_capacity_uses_checked_u64_arithmetic() {
    if usize::BITS != 64 {
        return;
    }
    let capacity = 1_u64 << 53;
    let program = compile(&format!(
        "type Empty = {{}};\nevent stream empty: Events<Empty, {capacity}>;\nlet out = 0.0;\nrender 0.125ms;"
    ));
    assert_eq!(
        program.ir.event_memory_bytes,
        2 * (24 + 24 * capacity as usize) + 2 * 16 + 2 * (16 + 4 * 24) + 2 * 40
    );
}
