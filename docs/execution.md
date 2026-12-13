# Execution backends

Corrective 7G.5 defines two supported ways to execute the same verified bytecode through the same Core `Engine`/`OwnedEngine` contracts:

- **Reference VM:** the portability fallback and execution oracle, supported by the existing Core targets.
- **Cranelift frame kernel:** the bufferless compiled path provided by `backends/frame-kernel-cranelift/` for `x86_64-unknown-linux-gnu` with pinned Cranelift 0.138.0.

The safe scalar `FrameKernel` remains an experimental interpreter and test oracle, not a supported production default.

## Defaults and explicit selection

Core `ExecutableProgram::create_engine`, `create_owned_engine`, `linen render`, `linen run`, and `linen play` use the reference VM. The adapter provides `create_engine` and `create_owned_engine` with `ExecutionBackend::Auto` by default:

| Backend | x86-64 Linux | Other targets |
|---|---|---|
| `Auto` | Cranelift | Reference VM |
| `Reference` | Reference VM | Reference VM |
| `Cranelift` | Cranelift | `UnsupportedTarget` error |

Use `create_engine_with_backend` or `create_owned_engine_with_backend` for explicit selection. `Auto` depends only on the compilation target. Lowering, code generation, and resource failures are returned to the caller; they do not trigger a hidden reference or native-algorithm fallback.

Legacy unqualified builtins remain compatible before 7G.6. Their instructions are expanded into the same scalar phase, arithmetic, conversion, selection, and checked feedback operations used by source algorithms. They do not call the native DSP implementations in the compiled path.

## Offline rendering

An adapter-created borrowing Engine uses the existing offline host:

```rust
use linen::{EngineConfig, RenderConfig, compile_executable, render_offline};
use linen_frame_kernel_cranelift::{ExecutionBackend, create_engine_with_backend};

let outcome = compile_executable(
    "let out = 0.25; render 1ms;",
    RenderConfig::default(),
)?;
let executable = outcome.result?;
let mut engine = create_engine_with_backend(
    &executable,
    EngineConfig::default(),
    ExecutionBackend::Auto,
)?;
let mut wav = Vec::new();
let report = render_offline(&mut engine, &mut wav, 1)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

Compilation, `FrameKernelIr` lowering, Cranelift code generation, helper resolution, and kernel-state creation happen before the first render. JIT and executable-memory costs belong to adapter construction and are measured separately from steady-state rendering. Each adapter constructor currently creates its own compiled kernel.

## Realtime callback and device host

An adapter-created `OwnedEngine` can be passed to the existing bounded callback:

```rust
use linen::{EngineConfig, RealtimeCallback};
use linen_frame_kernel_cranelift::create_owned_engine;

# fn example(program: &std::sync::Arc<linen::ExecutableProgram>) -> Result<(), Box<dyn std::error::Error>> {
let engine = create_owned_engine(program, EngineConfig::default())?;
let (mut callback, monitor) = RealtimeCallback::from_engine(engine)?;
let mut block = vec![0.0; 128];
callback.render_output(&mut block);
assert!(!monitor.is_stop_requested());
# Ok(())
# }
```

`RealtimeDevice::start_with_engine` accepts the same owned Engine after device negotiation. The existing `RealtimeDevice::start` constructor retains reference VM behavior. Both paths share fail-stop errors, poison/reset, absolute sample metadata, xrun reporting, and stream cleanup. No code compilation or module loading is permitted in the audio callback.

## Canonical source algorithms

The canonical implementations of `gain`, `mix`, `pan`, `sine`, `phasor`, naive `saw`/`square`/`triangle`, `saw_polyblep`, `square_polyblep`, `one_pole_lowpass`, `biquad_lowpass`, and `noise` are the explicit source modules:

```linen
use "stdlib/filters.ln" as filters;
use "stdlib/mixing.ln" as mixing;
use "stdlib/oscillators.ln" as oscillators;
use "stdlib/random.ln" as random;
```

Public examples [canonical Beep](../fixtures/valid/stage-07g5/beep.ln) and [FM building blocks](../fixtures/valid/stage-07g5/fm-building-blocks.ln) use these imports. The `stdlib/native/*.ln` mirrors and old unqualified builtins remain available only for pre-7G.6 compatibility and independent comparison; their deletion is a separate breaking change.

## Limits

The compiled target is currently only x86-64 Linux. Cross-platform bitwise output, other architectures, production-grade realtime, real FM/voice workloads, VST3, and hardware readiness are not established by the synthetic stress benchmark. SIMD, fast-math, AOT artifacts, executable caching, serialization, hot reload, and stable backend ABI are outside this stage.
