use linen::kernel::{FrameKernelIr, KernelOp};
use linen::module::ModuleSourceSet;
use linen::render::runtime_error_diagnostic;
use linen::vm::VmConfig;
use linen::vm::VmRuntimeError;
use linen::{
    CompileConfig, EngineConfig, ErrorCode, EventConfig, ExecutableProgram, OptimizationLevel,
    RenderConfig, RenderError, compile_executable_modules, render_offline,
};
use linen_frame_kernel_cranelift::{
    CompiledKernel, ExecutionBackend, create_engine_with_backend,
    create_engine_with_backend_and_event_config,
};

fn compile_program(source: &str) -> ExecutableProgram {
    compile_executable_modules(
        &ModuleSourceSet::new("input.ln", source).unwrap(),
        CompileConfig {
            optimization: OptimizationLevel::Baseline,
            ..CompileConfig::default()
        },
        RenderConfig {
            sample_rate: 48_000,
            block_size: 8,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("program must compile")
}

fn render_first_error(engine: &mut linen::Engine<'_>, chunk: &mut [f32]) -> VmRuntimeError {
    for _ in 0..1000 {
        if let Err(error) = engine.render_into(chunk) {
            return error;
        }
    }
    panic!("expected render error within 1000 chunks");
}

#[test]
fn spec_4_11_compiled_and_reference_engines_preserve_identical_event_diagnostics() {
    type EventCase = (
        &'static str,
        Option<u64>,
        &'static str,
        ErrorCode,
        Option<u64>,
    );
    let cases: [EventCase; 5] = [
        (
            r#"
event output bus: Events<Sig, 2>;
let values: Seq<Sig, 3> = [1.0, 2.0, 3.0];
let effects = each_seq(values, (element) => emit(bus, element));
let out: Sig = fold_events(bus, 0.0, (state, occurrence) => state + occurrence.payload);
render 0.25ms;
"#,
            None,
            "emit(bus, element)",
            ErrorCode::EventCapacity,
            Some(0),
        ),
        (
            r#"
let s = scheduler<Sig, 1>();
let values: Seq<Sig, 2> = [1.0, 2.0];
let sum: Sig = fold_seq(values, 0.0, (a, b) => a + b);
let first = schedule(s, u64(4), sum);
let second = schedule(s, u64(5), sum);
let out = sum;
render 0.25ms;
"#,
            None,
            "schedule(s, u64(5), sum)",
            ErrorCode::EventCapacity,
            Some(0),
        ),
        (
            r#"
let s = scheduler<Sig, 4>();
let tick = feedback(previous: U64, u64(0)) { previous + u64(1) };
let at = select_u64(tick == u64(1), u64(10), u64(0));
let a = schedule(s, u64(20), 1.0);
let b = schedule(s, at, 2.0);
let out = narrow_u64(tick);
render 0.25ms;
"#,
            None,
            "schedule(s, at, 2.0)",
            ErrorCode::LateEvent,
            Some(1),
        ),
        (
            r#"
let values: Seq<Sig, 2> = [1.0, 2.0];
let tick = feedback(previous: U64, u64(0)) { previous + u64(1) };
let idx = tick + u64(1);
let bad = seq_get(values, idx);
let out = bad;
render 0.25ms;
"#,
            None,
            "seq_get(values, idx)",
            ErrorCode::BoundsCheckFailed,
            Some(0),
        ),
        (
            r#"
event output bus: Events<Sig, 2>;
let bank: Store<Sig, 1> = store_from_seq([0.0]);
let first = emit(bus, 1.0);
let a = store_set(bank, u64(0), 1.0);
let b = store_set(bank, u64(0), 2.0);
let out: Sig = store_get(bank, u64(0)) + 0.0;
render 0.25ms;
"#,
            Some(1),
            "store_set(bank, u64(0), 1.0)",
            ErrorCode::MutationLimit,
            Some(0),
        ),
    ];

    for (index, (source, mutation_limit, expected_span, expected_code, expected_sample)) in
        cases.into_iter().enumerate()
    {
        let program = compile_program(source);
        let config = EngineConfig {
            sample_rate: 48_000,
            block_size: 8,
            ..EngineConfig::default()
        };
        let event_config = EventConfig {
            max_event_mutations_per_frame: mutation_limit.unwrap_or(u64::MAX),
            trace_capacity: Some(8),
            ..EventConfig::default()
        };

        let mut reference_engine = program
            .create_engine_with_event_config(config, &event_config)
            .unwrap();
        let mut jit_engine = create_engine_with_backend_and_event_config(
            &program,
            config,
            ExecutionBackend::Cranelift,
            &event_config,
        )
        .unwrap();

        let mut block = [0.0_f32; 8];
        let ref_error = render_first_error(&mut reference_engine, &mut block);
        let jit_error = render_first_error(&mut jit_engine, &mut block);
        assert_eq!(
            ref_error, jit_error,
            "case {index} raw VmRuntimeError parity"
        );

        let ref_diag = runtime_error_diagnostic(program.as_compiled(), ref_error).unwrap();
        let jit_diag = runtime_error_diagnostic(program.as_compiled(), jit_error).unwrap();
        assert_eq!(ref_diag, jit_diag, "case {index} mapped Diagnostic parity");
        assert_eq!(jit_diag.code(), expected_code);
        assert_eq!(jit_diag.sample_index(), expected_sample);
        let span = jit_diag.primary().span();
        assert_eq!(span.source().index(), 0);
        assert_eq!(&source[span.start()..span.end()], expected_span);

        // Full render_offline error path also produces source Diagnostic, not MissingDebugOrigin/internal error.
        let mut ref_offline = program
            .create_engine_with_event_config(config, &event_config)
            .unwrap();
        let mut jit_offline = create_engine_with_backend_and_event_config(
            &program,
            config,
            ExecutionBackend::Cranelift,
            &event_config,
        )
        .unwrap();
        let mut ref_wav = Vec::new();
        let mut jit_wav = Vec::new();
        let ref_render = render_offline(&mut ref_offline, &mut ref_wav, 1).unwrap_err();
        let jit_render = render_offline(&mut jit_offline, &mut jit_wav, 1).unwrap_err();
        match (ref_render, jit_render) {
            (RenderError::Diagnostic(ref_d), RenderError::Diagnostic(jit_d)) => {
                assert_eq!(ref_d, jit_d);
                assert_eq!(jit_d, ref_diag);
            }
            other => {
                panic!("case {index} expected Diagnostic pair from render_offline, got {other:?}")
            }
        }
    }

    // Default-policy creation helper also works when EventConfig default policies needed.
    let simple = compile_program(
        "event output bus: Events<Sig, 1>;\nlet a = emit(bus, 1.0);\nlet b = emit(bus, 2.0);\nlet out = 1.0;\nrender 1ms;",
    );
    let config = EngineConfig {
        sample_rate: 48_000,
        block_size: 8,
        ..EngineConfig::default()
    };
    let mut engine =
        create_engine_with_backend(&simple, config, ExecutionBackend::Cranelift).unwrap();
    let error = engine.render_into(&mut [0.0_f32; 8]).unwrap_err();
    assert!(matches!(error, VmRuntimeError::Event(_)));
}

#[test]
fn spec_4_11_compiled_pure_inline_fold_and_mapper_inference_match_analytic_expected() {
    for (fixture, expected) in [
        (
            include_str!("../../../fixtures/regression/stage-08c8-generic-mapper-inference.ln"),
            ((0.4_f64 * 2.0) + (0.4_f64 * 2.0)) as f32,
        ),
        (
            include_str!("../../../fixtures/regression/stage-08c8-pure-inline-fold.ln"),
            {
                let values: [f32; 4] = [0.5, 1.0, 2.0, 4.0];
                values.iter().map(|v| v * 2.0).sum::<f32>()
                    + values.iter().map(|v| v * 3.0).sum::<f32>() * 0.1_f32
            },
        ),
    ] {
        let program = compile_program(fixture);
        let config = EngineConfig {
            sample_rate: 48_000,
            block_size: 16,
            ..EngineConfig::default()
        };
        let mut vm = program.create_engine(config).unwrap();
        let mut jit =
            create_engine_with_backend(&program, config, ExecutionBackend::Cranelift).unwrap();
        for _ in 0..3 {
            let mut vm_block = [0.0_f32; 16];
            let mut jit_block = [0.0_f32; 16];
            vm.render_into(&mut vm_block).unwrap();
            jit.render_into(&mut jit_block).unwrap();
            assert_eq!(vm_block, jit_block);
            assert_eq!(jit_block, [expected; 16]);
        }
    }
}

#[test]
fn spec_4_11_compiled_kernel_rejects_malformed_event_read_before_jit() {
    let source = r#"
event stream a: Events<Sig, 2>;
event stream b: Events<Sig, 2>;
let sum_a: Sig = fold_events(a, 0.0, (state, occurrence) => state + occurrence.payload);
let sum_b: Sig = fold_events(b, 0.0, (state, occurrence) => state + occurrence.payload);
let out = sum_a + sum_b;
render 1ms;
"#;
    let program = compile_program(source);
    let mut ir = FrameKernelIr::lower(&program.as_compiled().bytecode).unwrap();
    let controls = program
        .as_compiled()
        .bytecode
        .instructions
        .iter()
        .filter_map(|ins| match ins {
            linen::bytecode::Instruction::BoundedLoop {
                control,
                event: Some(_),
                ..
            } => Some(*control),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(controls.len() >= 2);
    let mut changed = false;
    for block in &mut ir.blocks {
        for op in &mut block.operations {
            if let KernelOp::EventRead { control, .. } = &mut op.kind
                && *control == controls[0]
            {
                *control = controls[1];
                changed = true;
            }
        }
    }
    assert!(changed);
    assert!(linen::kernel::verify(&ir).is_err());
    assert!(CompiledKernel::new(&ir, VmConfig::default()).is_err());
}
