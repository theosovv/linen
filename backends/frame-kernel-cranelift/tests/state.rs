mod common;

use common::{Backend, assert_bitwise, render, render_config};
use linen::bytecode::{Instruction, StateId};
use linen::kernel::{FrameKernelIr, KernelRuntimeError, ScalarValue};
use linen::vm::VmConfig;
use linen::{CompileConfig, OptimizationLevel, compile, compile_with_config};
use linen_frame_kernel_cranelift::CompiledKernel;

fn compile_record(source: &str, optimization: OptimizationLevel) -> linen::CompiledProgram {
    compile_with_config(
        "compiled-record.ln",
        source,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        render_config(64, 48_000),
    )
    .unwrap()
    .result
    .expect("compiled record source must compile")
}

fn generated_record_source(fields: usize) -> String {
    let mut source = String::from("type State = {");
    for field in 0..fields {
        source.push_str(&format!("f{field}: Sig64,"));
    }
    source.push_str("}; let out = narrow(feedback(previous: State, State {");
    for field in 0..fields {
        source.push_str(&format!("f{field}: 0,"));
    }
    source.push_str("}) { step(previous.f0 + 100, State {");
    for field in 0..fields {
        source.push_str(&format!("f{field}: previous.f{field} + {},", field + 1));
    }
    source.push_str("}) }); render 4ms;");
    source
}

#[test]
fn spec_8_4_compiled_generated_record_groups_match_vm() {
    for fields in [1, 2, 4, 32] {
        let source = generated_record_source(fields);
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_record(&source, optimization);
            let (expected, None) = render(&program, Backend::Vm, &[1, 3, 64, 7]) else {
                panic!("record VM must render")
            };
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7]);
                assert_eq!(error, None, "{fields}/{optimization:?}/{backend:?}");
                assert_bitwise(&actual, &expected);
            }
        }
    }
}

fn group_states(program: &linen::CompiledProgram) -> Vec<StateId> {
    let mut states: Vec<_> = program
        .bytecode
        .instructions
        .iter()
        .filter_map(|instruction| match instruction {
            Instruction::FeedbackGroupRead { field, state, .. } => Some((*field, *state)),
            _ => None,
        })
        .collect();
    states.sort_by_key(|(field, _)| *field);
    states.into_iter().map(|(_, state)| state).collect()
}

#[test]
fn spec_4_8_9_compiled_failed_last_group_field_preserves_all_slots() {
    let source = r#"
type State = { a: Sig64, b: Sig64 };
let invalid = wide(narrow(0) / narrow(0));
let out = narrow(feedback(previous: State, State { a: 1, b: 2 }) {
  step(previous.a + 100, State { a: previous.a + 1, b: invalid })
});
render 4ms;
"#;
    let program = compile_record(source, OptimizationLevel::Baseline);
    let states = group_states(&program);
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut kernel = CompiledKernel::new(
        &ir,
        VmConfig {
            block_size: 64,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let error = kernel.render_into(&mut [0.0]).unwrap_err();
    assert!(
        matches!(
            error,
            KernelRuntimeError::NonFiniteState { state, sample_index: 0, .. }
                if state == states[1]
        ),
        "unexpected compiled error: {error:?}"
    );
    assert_eq!(
        kernel.state().feedback_current(states[0]),
        ScalarValue::F64(1.0)
    );
    assert_eq!(
        kernel.state().feedback_current(states[1]),
        ScalarValue::F64(2.0)
    );
    assert_eq!(
        kernel.render_into(&mut []),
        Err(KernelRuntimeError::Poisoned)
    );
    kernel.reset();
    assert_eq!(
        kernel.state().feedback_current(states[0]),
        ScalarValue::F64(1.0)
    );
    assert_eq!(
        kernel.state().feedback_current(states[1]),
        ScalarValue::F64(2.0)
    );
}

#[test]
fn spec_5_20_compiled_delay_scalar_typed_and_structured_feedback_match_vm() {
    for source in [
        "let out = delay(feedback(previous, 0) { previous + 1 }, 0.001); render 4ms;",
        "type State = { value: U64 }; let flag = feedback(previous: State, State { value: 0x0000000000000000 }) { step(previous.value == 0x0000000000000000, State { value: previous.value + 0x0000000000000001 }) }; let out = select32(flag, 1, 0); render 4ms;",
        "type State = { value: Sig64 }; let out = feedback(previous: State, State { value: 0 }) { let next = previous.value + 1; step(stereo(narrow(next), narrow(previous.value)), State { value: next }) }; render 4ms;",
    ] {
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_record(source, optimization);
            let (expected, None) = render(&program, Backend::Vm, &[1, 3, 64, 7]) else {
                panic!("state VM must render")
            };
            for backend in [Backend::Safe, Backend::Compiled] {
                let (actual, error) = render(&program, backend, &[1, 3, 64, 7]);
                assert_eq!(error, None, "{optimization:?}/{backend:?}: {source}");
                assert_bitwise(&actual, &expected);
            }
        }
    }
}

#[test]
fn spec_5_20_compiled_program_and_create_split_rejects_bad_ir_before_jit() {
    let program = compile("let out = 0.25; render 4ms;", render_config(64, 48_000))
        .unwrap()
        .result
        .unwrap();
    let mut ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    ir.value_counts.f32_values = usize::MAX;
    assert!(matches!(
        linen_frame_kernel_cranelift::CompiledProgram::compile(&ir),
        Err(linen_frame_kernel_cranelift::CompiledError::InvalidKernel(
            _
        ))
    ));
}
