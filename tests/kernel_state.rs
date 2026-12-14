use linen::bytecode::{Instruction, StateId};
use linen::kernel::{FrameKernel, FrameKernelIr, KernelRuntimeError, ScalarValue};
use linen::render::runtime_error_diagnostic;
use linen::vm::{Vm, VmConfig};
use linen::{CompileConfig, OptimizationLevel, RenderConfig, compile_with_config};

fn compile_record(source: &str, optimization: OptimizationLevel) -> linen::CompiledProgram {
    compile_with_config(
        "kernel-record.ln",
        source,
        CompileConfig {
            optimization,
            ..CompileConfig::default()
        },
        RenderConfig {
            block_size: 8,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("record program must compile")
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
    source.push_str("}) }); render 1ms;");
    source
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

fn kernel(program: &linen::CompiledProgram) -> FrameKernel {
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    FrameKernel::new(
        &ir,
        VmConfig {
            block_size: 8,
            ..VmConfig::default()
        },
    )
    .unwrap()
}

#[test]
fn spec_8_4_generated_record_groups_commit_all_fields_and_repeat_reset() {
    for fields in [1, 2, 4, 32] {
        let source = generated_record_source(fields);
        for optimization in [OptimizationLevel::None, OptimizationLevel::Baseline] {
            let program = compile_record(&source, optimization);
            let states = group_states(&program);
            assert_eq!(states.len(), fields);
            let mut kernel = kernel(&program);
            let mut output = [0.0; 7];
            kernel.render_into(&mut output).unwrap();
            assert_eq!(output, [100.0, 101.0, 102.0, 103.0, 104.0, 105.0, 106.0]);
            for (field, state) in states.iter().enumerate() {
                assert_eq!(
                    kernel.state().feedback_current(*state),
                    ScalarValue::F64((7 * (field + 1)) as f64),
                    "fields={fields}/{optimization:?}/field={field}"
                );
            }
            kernel.reset();
            let mut repeated = [0.0; 7];
            kernel.render_into(&mut repeated).unwrap();
            assert_eq!(repeated, output);
        }
    }
}

#[test]
fn spec_4_8_9_failed_last_kernel_group_field_leaves_all_current_slots_unchanged() {
    let source = r#"
type State = { a: Sig64, b: Sig64 };
let invalid = wide(narrow(0) / narrow(0));
let out = narrow(feedback(previous: State, State { a: 1, b: 2 }) {
  step(previous.a + 100, State { a: previous.a + 1, b: invalid })
});
render 1ms;
"#;
    let program = compile_record(source, OptimizationLevel::Baseline);
    let states = group_states(&program);
    let mut kernel = kernel(&program);
    assert_eq!(
        kernel.state().feedback_current(states[0]),
        ScalarValue::F64(1.0)
    );
    assert_eq!(
        kernel.state().feedback_current(states[1]),
        ScalarValue::F64(2.0)
    );

    let error = kernel.render_into(&mut [0.0]).unwrap_err();
    assert!(matches!(
        error,
        KernelRuntimeError::NonFiniteState { state, sample_index: 0, .. }
            if state == states[1]
    ));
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

    let mut vm = Vm::new(
        &program.bytecode,
        VmConfig {
            block_size: 8,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let vm_error = vm.render_into(&mut [0.0]).unwrap_err();
    assert_eq!(kernel.map_runtime_error(error), vm_error);
    let expected = runtime_error_diagnostic(&program, vm_error).unwrap();
    let actual = runtime_error_diagnostic(&program, kernel.map_runtime_error(error)).unwrap();
    assert_eq!(actual, expected);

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
fn spec_5_20_fresh_shared_and_independent_kernel_state_matches_vm() {
    let source = r#"
let make = (input: Sig64): Sig64 => feedback(previous: Sig64, 0) { previous + input + 1 };
let shared = make(0);
let first = make(0);
let second = make(0);
let out = narrow(shared + first + second);
render 1ms;
"#;
    let program = compile_record(source, OptimizationLevel::None);
    let ir = FrameKernelIr::lower(&program.bytecode).unwrap();
    let mut first = FrameKernel::new(
        &ir,
        VmConfig {
            block_size: 8,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let mut second = FrameKernel::new(
        &ir,
        VmConfig {
            block_size: 8,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let mut vm = Vm::new(
        &program.bytecode,
        VmConfig {
            block_size: 8,
            ..VmConfig::default()
        },
    )
    .unwrap();
    let mut expected = [0.0; 6];
    vm.render_into(&mut expected).unwrap();
    let mut left = [0.0; 3];
    let mut right = [0.0; 3];
    first.render_into(&mut left).unwrap();
    second.render_into(&mut right).unwrap();
    assert_eq!(left, right);
    let mut remainder = [0.0; 3];
    first.render_into(&mut remainder).unwrap();
    assert_eq!(
        &left.iter().chain(&remainder).copied().collect::<Vec<_>>(),
        &expected
    );
    let mut second_rest = [0.0; 3];
    second.render_into(&mut second_rest).unwrap();
    assert_eq!(second_rest, remainder);
}
