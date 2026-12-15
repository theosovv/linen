use std::sync::Arc;

use linen::kernel::KernelCreateError;
use linen::module::ModuleSourceSet;
use linen::{
    CompileConfig, EngineConfig, ExecutableProgram, RealtimeCallback, RenderConfig,
    compile_executable_modules, render_offline,
};
use linen_frame_kernel_cranelift::{
    CompiledError, CreateError, ExecutionBackend, create_engine, create_engine_with_backend,
    create_owned_engine, create_owned_engine_with_backend,
};

fn executable(source: &str) -> Arc<ExecutableProgram> {
    let mut sources = ModuleSourceSet::new("main.ln", source).unwrap();
    for (path, module) in [
        (
            "stdlib/constants.ln",
            include_str!("../../../stdlib/constants.ln"),
        ),
        (
            "stdlib/mixing.ln",
            include_str!("../../../stdlib/mixing.ln"),
        ),
        (
            "stdlib/oscillators.ln",
            include_str!("../../../stdlib/oscillators.ln"),
        ),
        (
            "stdlib/filters.ln",
            include_str!("../../../stdlib/filters.ln"),
        ),
        (
            "stdlib/random.ln",
            include_str!("../../../stdlib/random.ln"),
        ),
    ] {
        sources.add_module(path, module).unwrap();
    }
    Arc::new(
        compile_executable_modules(&sources, CompileConfig::default(), RenderConfig::default())
            .unwrap()
            .result
            .unwrap(),
    )
}

fn config() -> EngineConfig {
    EngineConfig::default()
}

#[test]
fn spec_7g5_adapter_backends_match_reference_engine_and_offline_wav() {
    let program = executable(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480) * 0.1; render 4ms;",
    );
    let mut expected = [0.0; 128];
    program
        .create_engine(config())
        .unwrap()
        .render_into(&mut expected)
        .unwrap();

    for backend in [
        ExecutionBackend::Auto,
        ExecutionBackend::Reference,
        ExecutionBackend::Cranelift,
    ] {
        let mut engine = create_engine_with_backend(&program, config(), backend).unwrap();
        let mut actual = [0.0; 128];
        engine.render_into(&mut actual).unwrap();
        assert_eq!(actual, expected, "{backend:?}");
        assert_eq!(engine.sample_index(), 128);
        engine.reset();
        let mut repeated = [0.0; 128];
        engine.render_into(&mut repeated).unwrap();
        assert_eq!(repeated, expected, "{backend:?} reset");

        let mut engine = create_engine_with_backend(&program, config(), backend).unwrap();
        let mut wav = Vec::new();
        let report = render_offline(&mut engine, &mut wav, 1).unwrap();
        assert_eq!(report.samples, 192);
        let mut reference_engine = program.create_engine(config()).unwrap();
        let mut expected_wav = Vec::new();
        render_offline(&mut reference_engine, &mut expected_wav, 1).unwrap();
        assert_eq!(wav, expected_wav, "{backend:?} offline");
    }

    let mut default_engine = create_engine(&program, config()).unwrap();
    let mut default_samples = [0.0; 128];
    default_engine.render_into(&mut default_samples).unwrap();
    assert_eq!(default_samples, expected);
}

#[test]
fn spec_7g5_adapter_owned_engine_matches_reference_realtime_callback() {
    let program =
        executable("use \"stdlib/mixing.ln\" as mixing; let out = mixing.pan(0.5, 0); render 4ms;");
    let partitions = [2_usize, 6, 128, 256, 4, 62, 128];
    let mut expected = Vec::new();
    let reference =
        create_owned_engine_with_backend(&program, config(), ExecutionBackend::Reference).unwrap();
    let (mut callback, monitor) = RealtimeCallback::from_engine(reference).unwrap();
    for length in partitions {
        let mut output = vec![0.0; length];
        callback.render_output(&mut output);
        expected.extend_from_slice(&output);
    }
    assert!(!monitor.is_stop_requested());
    assert_eq!(monitor.stats().frames, 293);

    for owned in [
        create_owned_engine(&program, config()).unwrap(),
        create_owned_engine_with_backend(&program, config(), ExecutionBackend::Cranelift).unwrap(),
    ] {
        let (mut callback, monitor) = RealtimeCallback::from_engine(owned).unwrap();
        let mut actual = Vec::new();
        for length in partitions {
            let mut output = vec![0.0; length];
            callback.render_output(&mut output);
            actual.extend_from_slice(&output);
        }
        assert_eq!(actual, expected);
        assert!(!monitor.is_stop_requested());
        assert_eq!(monitor.stats().frames, 293);
        callback.reset();
        assert_eq!(monitor.stats().frames, 0);
    }
}

#[test]
fn spec_7g5_explicit_compiled_creation_does_not_fall_back_after_resource_error() {
    let program = executable(
        "use \"stdlib/filters.ln\" as filters; let out = filters.biquad_lowpass(0.5, 480, 0.707); render 1ms;",
    );
    let config = EngineConfig {
        max_vm_memory_bytes: 0,
        ..EngineConfig::default()
    };
    for backend in [ExecutionBackend::Cranelift, ExecutionBackend::Auto] {
        let error = create_engine_with_backend(&program, config, backend).unwrap_err();
        if cfg!(all(target_arch = "x86_64", target_os = "linux"))
            || backend == ExecutionBackend::Cranelift
        {
            assert!(matches!(
                error,
                CreateError::Compiled(CompiledError::Create(
                    KernelCreateError::KernelMemoryLimit { .. }
                ))
            ));
        } else {
            assert!(matches!(error, CreateError::Engine(_)));
        }
    }
    let reference = create_engine_with_backend(&program, config, ExecutionBackend::Reference);
    assert!(matches!(reference, Err(CreateError::Engine(_))));
}
