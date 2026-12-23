# Execution backends

## Current execution after 8B

Corrective 7G.5 defines two supported ways to execute the same verified bytecode through the same Core `Engine`/`OwnedEngine` contracts:

- **Reference VM:** the portability fallback and execution oracle, supported by the existing Core targets.
- **Cranelift frame kernel:** the bufferless compiled path provided by `backends/frame-kernel-cranelift/` for `x86_64-unknown-linux-gnu` with pinned Cranelift 0.138.0.

The safe scalar `FrameKernel` interpreter still lives in the Core `kernel` module and serves as a simple experimental executor and test oracle. Its final move to test support has not happened; it is not a supported production default. Cranelift is the production execution candidate, while the generic bytecode VM remains a production path. The semantics planned for 8A–9C still require compiled parity acceptance.

### Defaults and explicit selection

Core `ExecutableProgram::create_engine`, `create_owned_engine`, `linen render`, `linen run`, and `linen play` use the reference VM. The adapter provides `create_engine` and `create_owned_engine` with `ExecutionBackend::Auto` by default:

| Backend | x86-64 Linux | Other targets |
|---|---|---|
| `Auto` | Cranelift | Reference VM |
| `Reference` | Reference VM | Reference VM |
| `Cranelift` | Cranelift | `UnsupportedTarget` error |

Use `create_engine_with_backend` or `create_owned_engine_with_backend` for explicit selection. `Auto` depends only on the compilation target. Lowering, code generation, and resource failures are returned to the caller; they do not trigger a hidden reference or native-algorithm fallback.

Corrective 7G.6 removes the legacy algorithm instructions and their expansion path. Canonical source programs lower directly into scalar phase, arithmetic, conversion, selection, and checked feedback operations. Old unqualified algorithm calls are rejected with `E2102`; neither backend provides an algorithm fallback.

### Offline rendering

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

### Realtime callback and device host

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

### Canonical source algorithms

The canonical implementations of `gain`, `mix`, `pan`, `sine`, `phasor`, naive `saw`/`square`/`triangle`, `saw_polyblep`, `square_polyblep`, `one_pole_lowpass`, `biquad_lowpass`, and `noise` are the explicit source modules:

```linen
use "stdlib/filters.ln" as filters;
use "stdlib/mixing.ln" as mixing;
use "stdlib/oscillators.ln" as oscillators;
use "stdlib/random.ln" as random;
```

Public examples [canonical Beep](../fixtures/valid/stage-07g5/beep.ln) and [FM building blocks](../fixtures/valid/stage-07g5/fm-building-blocks.ln) use these imports. Corrective 7G.6 removed the `stdlib/native/*.ln` mirrors and old unqualified builtins. Every algorithm call requires an explicit canonical source import.

Stage 8A adds the general checked predicate `ensure(Bool): Bool` and explicit `stdlib/envelopes.ln` source linear ADSR. Both reference and Cranelift execution preserve checked failures, source origins, absolute frame indices, poison/reset, and zero steady-state allocations. ADSR uses scalar record feedback and has no algorithm-specific native builtin.

Stage 8B adds source `pm_sine`, stationary two-operator PM, modulator envelopes, and explicit delayed feedback without new Kernel operations. Root debug/release each pass 607 tests, and the adapter passes 29 tests; the real PM workload passes required A/A, absolute, and same-source gates.

### Current expanded 8C execution

[ADR 0046](adr/0046-expanded-offline-events-scheduler-sequencer.md) specifies typed events, bounded `Seq`/`Store`/`Timed`, compile-time generics, bounded CFG folds/effect iteration, current/future schedulers, policies, event/control rollback, bounded traces, and source sequencer algorithms. Production 8C.2–8C.7 are complete: bounded values/CFG, current streams, offline input/output, same-frame `emit`, typed results, policies, rollback, bounded `EventReport`/`EventTrace`, full `Scheduler`, source notes/automation/trigger APIs, and the source sequencer work on the reference VM, safe interpreter, and Cranelift. 8C.8 integrated hardening is in progress under ADR 0056–0058 (`SPEC.md` 0.39.0), including review fixes to diagnostic origin parity, verifier loop bounds, checked event memory budgeting, host policy oracle alignment, and `(T) => U` inference/read-only contracts; 8D stays blocked until 8C.8 commit-bound acceptance closes. Every event-capable stage must preserve reference VM/safe/Cranelift traces, audio, diagnostics, resources, and zero steady-state allocations. Event/control rollback does not introduce a full DSP-frame journal, and trace overflow does not change execution semantics.

### Limits

The compiled target is currently only x86-64 Linux. Cross-platform bitwise output, other architectures, production-grade realtime, real FM/voice workloads, VST3, and hardware readiness are not established by the synthetic stress benchmark. SIMD, fast-math, AOT artifacts, executable caching, serialization, hot reload, and stable backend ABI are outside this stage.

## Stage 8A working-tree performance acceptance

The final scoped baseline/HEAD comparison uses ADR 0044 on the same HPET reference host: batch 16 for `gain`/`mix`, batch 1 for other workloads, 5 warmup and 31 measured series, and 256 warmup/4096 measured stress blocks. Both runs pass all six required Engine A/A comparisons and the absolute budgets. HEAD passes 30/30 workload/mode parity checks; all 28 common graph identities and machine-code sizes match baseline.

| Mode | Baseline → HEAD p50 | p50 change | Baseline → HEAD offline 200 ms | Offline change |
|---|---:|---:|---|---:|
| `None` | 236.275 → 230.339 µs | −2.512% | 17.529 → 17.120 ms | −2.336% |
| `Baseline` | 238.649 → 229.151 µs | −3.980% | 18.185 → 16.900 ms | −7.064% |

This is working-tree acceptance on `30d327be426b247d41e2839ab5082df840a01779` plus the documented 8A diff; no new commit was created. The clean commit-bound 7G.6 baseline below remains the last clean accepted baseline. Full commands, one-pole diagnostics, resource tables, and timing-noise limitations are in the [8A report](development/stages/stage-08a-gate-adsr.md).

## Target execution before 0.1 RC

[ADR 0040](adr/0040-retire-bytecode-vm-before-0-1-rc.md) defines a separate **Pre-0.1 RC — production VM retirement and execution cleanup** stage after successful 8A–9C and before 0.1 RC. It is planned and blocked by those stages and its retirement gates; the current defaults above remain effective during 8A–9C.

The target state is:

- production execution uses only explicitly supported compiled backends;
- Core and CLI no longer depend on or construct the generic bytecode VM;
- the generic VM and genuinely dead bytecode-only execution paths are removed;
- the safe scalar interpreter lives in test support as a simple oracle, not a second production engine;
- no hidden reference fallback remains in `Auto` or any other constructor;
- the supported target matrix is explicit, and an unsupported target returns a predictable `UnsupportedTarget` or uses another explicitly supported compiled/AOT path;
- JIT compilation, helper resolution, and executable-memory allocation finish before notes, automation, or audio-callback execution.

All functional parity, realtime/resource, entry-point, target, test-support, and release-verification gates in ADR 0040 are mandatory. An unmet gate keeps the VM in place and delays 0.1 RC. This target does not implement a new backend, device AOT, SIMD, or FM Lab.

## Accepted 7G.6 baseline

Commit `e0db04e39a14e97180014dd1177306ac9fd69f8a` was measured from a clean tree on Linux x86-64, AMD Ryzen 9 7945HX, Rust 1.99.1, bench profile, 48 kHz/128 frames. The host has 32 logical CPUs; the accepted benchmark was pinned to CPU 8 with `taskset`. Micro/E2E used 5 warmup and 31 measured series; stress used 256 warmup and 4096 measured blocks. Root lock FNV-1a was `3f85e87369eba79f`, adapter lock `c553d5f30658f6f5`, stress graph hash `f2e952defd013452`.

| Mode | Engine p50 | Engine p95 | Engine p99 | Offline 200 ms | Stress A/A block/offline | Absolute budget |
|---|---:|---:|---:|---:|---:|---|
| `None` | 242.211 µs | 295.640 µs | 311.075 µs | 17.882 ms | 0.421% / 1.201% | pass |
| `Baseline` | 238.649 µs | 293.265 µs | 347.881 µs | 18.059 ms | 0.266% / 0.845% | pass |

All required gain/mix/stress Engine A/A comparisons are valid. Against accepted `a81a1f5b3b1133d684ad761988645779584f2727`, median block/offline changed by −48.486%/−48.705% in `None` and −49.371%/−47.676% in `Baseline`, so the same-source regression gate passes and this is the new accepted source baseline. Aggregate Engine improvement over the source reference VM is 90.948% in `None` and 91.232% in `Baseline`.

Source compile was 70.407/81.506 ms, IR lowering 25.803/27.175 ms, JIT 31.574/32.010 ms, and full adapter creation excluding source compile 69.398/71.222 ms for `None`/`Baseline`. Stress machine code was 68,064 bytes; working memory was 53,940/54,712 bytes. Backend parity passed 28/28 workload/mode checks. The migration benchmark has 13/13 independent native parity but only 15/26 valid A/A comparisons and is not an accepted VM micro baseline. Full measurements and diagnostic-noise limits are in the [7G.6 report](development/stages/stage-07g6-native-deletion-explicit-import.md).

## Historical 7G.5 baseline

Commit `a81a1f5b3b1133d684ad761988645779584f2727` was measured from a clean tree on Linux x86-64, AMD Ryzen 9 7945HX with 32 logical CPUs, Rust 1.99.1, bench profile, 48 kHz/128 frames. Micro/E2E used 5 warmup and 31 measured series; stress used 256 warmup and 4096 measured blocks. Root lock FNV-1a was `3f85e87369eba79f`, adapter lock `c553d5f30658f6f5`, stress graph hash `f2e952defd013452`.

| Mode | Engine p50 | Engine p95 | Engine p99 | Offline 200 ms | A/A block/offline | Absolute budget |
|---|---:|---:|---:|---:|---:|---|
| `None` | 470.183 µs | 522.425 µs | 559.233 µs | 34.861 ms | 0.751% / 0.310% | pass |
| `Baseline` | 471.365 µs | 497.486 µs | 560.414 µs | 34.514 ms | 1.858% / 4.700% | pass |

Aggregate Engine improvement over the source reference VM is 91.094% in `None` and 91.315% in `Baseline`. Native block ratios are +28.880% and +78.078%; the 5% native diagnostic target is not met. All required Engine A/A comparisons are valid, so this is the first accepted source baseline under ADR 0037. The migration VM benchmark has 13/13 parity but only 6/26 valid A/A comparisons and is not an accepted baseline.

Source compile was 133.499/153.993 ms, IR lowering 50.605/50.048 ms, JIT 61.052/58.240 ms, and full adapter creation excluding source compile 128.463/130.775 ms for `None`/`Baseline`. Stress machine code was 68,064 bytes; working memory was 53,940/54,712 bytes. These costs are excluded from steady-state timings.
