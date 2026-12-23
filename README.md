<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/svg/linen-horizontal-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/svg/linen-horizontal.svg">
    <img alt="Linen" src="assets/svg/linen-horizontal.svg" width="360">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/theosovv/linen/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/theosovv/linen/actions/workflows/ci.yml/badge.svg"></a>
</p>

**Linen is an experimental, statically typed functional DSP language with a verified compiler pipeline, deterministic block VM, and source-to-sample diagnostics.**

Its first product scenario is **Explainable FM**: helping users understand how operator topology, frequency ratios, modulation index, and envelopes shape a sound. Linen itself remains a general-purpose DSP core rather than becoming an FM-specific language.

> **Current status:** stages 0–6, corrective **6H**, **7A**, **7B**, **7C**, corrective **7C.1**, **7D**, the post-review **pre-7E corrective**, **7E**, **7F**, **7G**, and correctives **7G.2**, **7G.3**, **7G.4**, **7G.5**, and **7G.6** are complete. The implemented paths are `source set → Typed module graph → IR → baseline-optimized typed bytecode → ExecutableProgram → preallocated Engine → WAV` and `ExecutableProgram → OwnedEngine → CPAL realtime output`, including the explicitly imported embedded source stdlib, canonical offline `render`, continuous `play` until Ctrl+C, and an explicit unoptimized oracle. Corrective **7G.5** established the supported Cranelift adapter and first accepted source baseline. Corrective **7G.6** is complete under SPEC 0.24.0 and ADR 0034/0037: algorithm-specific native builtins/mirrors and legacy expansion are removed, old unqualified algorithm calls return `E2102`, and explicit canonical source is the only production algorithm path. Core/CLI retain reference defaults; adapter `Auto` selects Cranelift on x86-64 Linux and reference elsewhere without error-triggered fallback. Clean commit `e0db04e39a14e97180014dd1177306ac9fd69f8a` establishes the new accepted source baseline with supported Engine p99 **311.075/347.881 µs** and offline **17.882/18.059 ms** in `None`/`Baseline`; all required A/A, absolute, and same-source gates pass. Stages **8A** and **8B** are complete under SPEC 0.28.0/0.30.0 with full functional and performance acceptance. Source ADSR and `pm_sine`, stationary two-operator PM, modulator envelopes, and explicit delayed feedback work through the shared execution paths. Root debug/release each pass **783 tests**, and the adapter passes **63 tests**. Preparatory **8C.1** is complete under SPEC 0.32.0 and ADR 0046–0051 with independent event/control oracles and **51 new tests**. Production **8C.2** is complete under SPEC 0.33.0 and ADR 0046–0047: compile-time generics, structured layouts, `Seq`/`Store`/`Timed`, `Option`, event declarations, checked resources, and first-touch Store rollback are implemented. Production **8C.3** is complete under SPEC 0.34.0 and ADR 0046–0048: inline-only reducers, bounded folds/each, structured CFG, and selected-arm runtime match work on the reference VM, safe interpreter, and Cranelift without runtime closures or capacity unrolling. Production **8C.4** is complete under SPEC 0.35.0 and ADR 0046–0050/0052: current streams, offline input/output, same-frame emit, typed results, policies, rollback, and bounded report/trace work through the shared execution paths. Production **8C.5** is complete under SPEC 0.36.0 and ADR 0046–0050/0052/0053: `Scheduler<T, N>`, pending/current lifecycle, `schedule`/`cancel`/`reschedule`/`find`/`clear`/`events`, slot reuse, policies, rollback, reset, and generated acceptance work through the shared execution paths. Production **8C.6** is complete under SPEC 0.37.0 and ADR 0046–0051/0054 with canonical event transforms, notes, automation, source repeat, trigger APIs, and the required general compile-time/numeric primitives. Production **8C.7** is complete under SPEC 0.38.0 and ADR 0046–0055 with the canonical source sequencer, patterns/lanes/rests, typed playback controls, monotonic NoteIds, and reset streams. The next production stage is **8C.8**, subject to a separate task and allowlist. **Linen Core 0.1.0 has not been released**.

## Direction

The project is moving through:

```text
Linen Core 0.1.0
  → two-operator Explainable FM Lab
  → standalone FM synthesizer
  → VST3
  → hardware prototype
```

The intended product loop is **Observe → Explain → Explore**:

- **Observe** waveforms, spectra, envelopes, levels, and voice state.
- **Explain** operator routes, sidebands, probe values, and source origins.
- **Explore** parameter sweeps and A/B renders through reversible controls.

Core 0.1 is intended to provide the language, execution, diagnostics, probes, and inspection metadata needed by those products. The FM Lab GUI, MIDI, playable standalone, VST3, and hardware are explicitly **post-0.1**. See [the Explainable FM product concept](docs/explainable-fm.md).

## What works today

- A Rust library and binary in one package, with pinned CPAL and Ctrl+C dependencies confined to the realtime host/CLI boundary.
- Source-aware tokens, AST, Typed AST, IR, bytecode, and diagnostics using `SourceId`, `SourceMap`, and `SourceSpan`.
- Multi-file source sets with one entry, explicit `use "path.ln" as alias` namespace imports, `export let`, canonical importer-relative paths, deterministic loading, and cross-file origins.
- Unicode-aware source locations, deterministic map-local source IDs, and explicit `CompileSession` ownership.
- Immutable `let` bindings, checked `Float`/`Sig`/`Stereo` types, explicit `Float → Sig` lifts, user functions, nested blocks, shadowing, and pipeline desugaring.
- Nominal record and variant declarations, `export type`, exact-field constructors and patterns, exhaustive graph-construction `match`, bounded pattern analysis, and static structured configuration with erased tags and containers.
- One-time function arguments and locals, sharing, fresh per-call state, and inner-to-outer call origins.
- Typed DAG IR, typed register bytecode, structural and origin verifiers, capability/resource metadata, and a preallocated block VM.
- A default correctness-first baseline optimizer with finite scalar folding/hoisting, pure CSE and safe compaction, constant-rate scalar forwarding/lift elimination, and checked audio-register reuse. `OptimizationLevel::None` retains the unoptimized differential oracle; optimized/unoptimized samples, PCM, and source diagnostics preserve the documented bitwise/exact contract.
- Opaque validated `ExecutableProgram`, checked `EngineConfig`, independent borrowing `Engine` instances with preallocated state, explicit `render_offline`, and Arc-backed `OwnedEngine` for `Send + 'static` realtime callbacks. Core uses the reference VM by default; the separate supported Cranelift adapter creates Engines through the same contract on x86-64 Linux and provides explicit reference selection. See [execution backends](docs/execution.md).
- Deterministic reset and block-partition-independent samples and runtime diagnostics for the implemented stage-6 language.
- `sine`, `phasor`, naive `saw`/`square`/`triangle`, and separate `saw_polyblep`/`square_polyblep` oscillators with independent `f64` phase state.
- Arithmetic `gain`/`mix`, explicit `stereo(left, right)`, equal-power `pan`, and explicit-seed SplitMix64 `noise`.
- Typed `Sig64`, `U64`, and `Bool` execution with exact hexadecimal literals, width-specific conversions/math, comparisons, eager and pure-region lazy select, `phase`/`phase_step`/`sample_rate`, and typed `Sig64`/`U64` feedback. Wide/word/predicate register banks are verified, preallocated, reset deterministically, and included in the checked VM memory budget.
- Atomic flat record feedback with ordered `Sig`/`Sig64`/`U64` state, contextual terminal `step(output, next)`, structured and Stereo output, typed group read/write/commit, verified malformed-protocol rejection, and unchanged current state on failed commits. Named static `U64` constants are accepted as initial values, while runtime initial expressions are rejected.
- The general checked predicate `ensure(Bool): Bool`, with consistent source diagnostics and poison/reset behavior across the reference VM, safe interpreter, Cranelift adapter, and offline/realtime hosts.
- Source-only `stdlib/constants.ln`, `stdlib/mixing.ln`, `stdlib/oscillators.ln`, `stdlib/filters.ln`, `stdlib/random.ln`, `stdlib/envelopes.ln`, `stdlib/events.ln`, `stdlib/notes.ln`, `stdlib/automation.ln`, and `stdlib/sequencers.ln` with root-relative embedded CLI imports. The constants module exports shared static `Float`/`U64` numeric values. The envelope module provides per-frame Bool-gated linear ADSR with checked runtime parameters, segment snapshots, position-based boundaries, deterministic interruption/retrigger behavior, and explicit trigger support. Event modules provide generic transforms, persistent mono notes, bounded parameter ramps, and source repeat. Trigger phase/PM APIs preserve the existing free-running variants. All 13 inventory algorithms require explicit canonical imports; native builtins/mirrors and legacy algorithm lowering were removed in 7G.6. Old unqualified calls return ordinary `E2102` diagnostics, while independent native algorithms remain only in test support as oracles.
- One-pole and RBJ lowpass filters, static-seconds `delay` with a checked memory budget, and `feedback` with an explicit one-sample delay.
- Streaming mono/stereo PCM16 RIFF/WAVE output with interleaved channels, checked sizes, clipping, structured non-finite-sample diagnostics, and buffered library-boundary writes with explicit flush handling.
- Checked source/token/AST limits, aggregate non-delay VM working-memory and separate delay budgets, and poisoned-until-reset VM behavior after dispatch errors.
- `linen check`, canonical `linen render`, the fully compatible `linen run` alias, and continuous `linen play`, including filesystem module loading, configurable sample rate/block size/render limit, atomic offline output, exact f32/rate/channel device negotiation, Ctrl+C cleanup, source-aware runtime errors, and xrun/underrun reporting.
- Integration, differential, property, compatibility, allocation, doctest, formatting, lint, and documentation checks, plus an independent test-only reference implementation.

The stage-6 acceptance report recorded **297 integration tests + 3 allocation tests**. Those are historical baseline results, not a substitute for the corrective reliability work below.

## Reliability baseline after 6H

Corrective **6H implementation is complete**:

1. Structural AST height, including binary/pipeline chains, is limited to 128 levels with `E1102`; debug/release subprocess regressions cover compiler traversals and drop.
2. The allocation harness isolates the measured thread, warms the complete path, and includes same-thread and parallel controls. All five allocation tests passed five default, five serial, and five isolated repetitions each. This supports the measured VM scenarios, not an unbounded guarantee for arbitrary future hosts.
3. The library renderer buffers PCM16 output and explicitly propagates write/flush errors without changing WAV bytes or atomic publication.
4. Source bytes, tokens, AST nodes/depth, aggregate non-delay VM memory, and delay contents have explicit checked budgets and diagnostics.
5. A dispatch error poisons the VM until `reset()`; pre-dispatch block validation does not. Reset restores the documented initial state.

The historical local debug and release suites each passed **316 integration + 5 allocation tests** with no ignored tests. The 6H report contains the documented working-tree WAV/VM benchmark environment and measurements. Commit-bound after-benchmark evidence remains an open release-blocking Core 0.1 RC item; those numbers are not current-HEAD performance evidence. Windows/macOS CI and full parser/compiler fuzzing remain separate release-foundation tasks; neither is claimed here.

The 7A debug and release suites each passed **348 integration + 5 allocation tests** with no ignored tests. This includes synthetic module-graph coverage and real CLI check/run, repeated-process, WAV, missing-module, host-I/O, and atomic-error scenarios.

The 7B debug and release suites each passed **395 integration + 6 allocation tests (401 total)** with no ignored tests. This includes structured syntax/semantics, nested pattern coverage, deterministic module graphs, selected-only lowering, eager roots, Stack/Parallel analytic audio, and real CLI check/run with block partitions and debug stripping.

The 7C debug and release suites each passed **410 integration + 7 allocation tests (417 total)** with no ignored tests. This includes the accepted numeric/phase and Kernel/stdlib decisions, complete DSP inventory, explicit stdlib imports, matching native/source primitive graphs/resources and exact WAV parity, shadowing, analytic PCM, partitions/reset, and the measured stdlib zero-allocation scenario.

The corrective 7C.1 debug and release suites each passed **416 integration + 7 allocation tests (423 total)** with no ignored tests. This adds root-relative stdlib imports, the embedded canonical CLI provider, arbitrary-entry-root and exact-PCM checks, identical-file acceptance, and `E2204` conflicts for differing/local unknown stdlib sources.

The historical 7D acceptance recorded **431 integration + 8 allocation tests (439 total)**. Its dated erratum documents the actual audited debug result of **432 integration + 8 allocation tests (440 total)** and the cause: four CLI tests were added, while the original report counted three. Executable/Engine creation, config/resource boundaries, independent Engines, poison/reset, generated partitions, independent reference PCM, real `render`/`run` compatibility, and separate allocation measurements remain covered.

The post-review pre-7E corrective debug and release suites each passed **440 integration + 8 allocation tests (448 total)** with no failed or ignored tests. It preserves known constraints in partially-known nested matches and rejects new over-budget dependencies before provider reads. See the [corrective report](docs/development/stages/stage-pre-7e-corrective.md).

Stage **7E** is complete under SPEC 0.16.0 and ADR 0028. The backend/ownership spike proved CPAL 0.18.2 callback bounds and the original borrowing `E0521`, then Arc-backed `OwnedEngine` passed the compiling CPAL harness. Fake-device/offline parity, variable/oversized partitions, reset/restart, first-error preservation, xrun/fatal policies, and allocation checks pass. Debug and release each recorded **453 integration + 9 allocation tests (462 total)**, with no failed or ignored tests. The user-confirmed audible RT-01 ran on Linux/ALSA with f32 stereo at 48 kHz/128 frames and clean Ctrl+C; the report contains the release callback timing distribution and its working-tree limitation. See the [7E report](docs/development/stages/stage-07e-minimal-realtime-output.md).

Stage **7F** is complete under SPEC 0.17.0 and ADR 0029. The default baseline optimizer and explicit `None` oracle pass generated/static bitwise parity, partition/reset/poison/debug-stripping, exact nonfinite diagnostic, verifier, resource, and allocation checks. Debug and release each recorded **467 integration + 9 allocation tests (476 total)**, with no failed or ignored tests. The separate release benchmark reports per-transform compile/create/VM-only/end-to-end medians and resource reductions for representative stdlib/DSP graphs. See the [7F report](docs/development/stages/stage-07f-baseline-optimizer.md).

Stage **7G** is complete under SPEC 0.18.0 and ADR 0030/0031. Typed wide/word execution and source oscillator/pan/one-pole/SplitMix64 alternatives pass independent native/source, partition/reset/nonfinite, optimizer, verifier, real-CLI, and allocation checks. Debug and release each recorded **489 integration + 11 allocation tests (500 total)**, with no failed or ignored tests. The 21-repetition release benchmark separates compile/create/VM-only/render and accepts `gain` canonically; other candidates remain native by the measured budget, and RBJ is deferred. Native deletion was not performed. See the [7G report](docs/development/stages/stage-07g-dual-source-dsp-migration.md).

Corrective **7G.1 is on hold for audit**: lazy pure regions and fused blocks are implemented as an experiment, while record feedback/RBJ and native deletion are not implemented and the 5% performance gate is not met. See the [approach and evidence report](docs/development/stages/stage-07g1-source-execution-and-native-removal.md).

Corrective **7G.2 is complete** under SPEC 0.20.0 and ADR 0035/0037. The rejected `FusedBlock` experiment and nested executor are removed; lazy pure regions pass an independent semantic/verifier/generated matrix, including regressions for destination/branch types, branch-local initialization, and nested origins. Debug and release each recorded **5 library unit + 10 allocation + 496 other integration = 511 tests**, with no failed or ignored tests. The migration benchmark reports absolute timings, median/MAD, environment, source/native, Baseline-vs-None, and A/A noise; all 12 parity checks passed, while 10/24 A/A comparisons met all 5% diagnostic thresholds, so no accepted performance baseline is claimed. Record feedback/RBJ, kernel/backend work, canonical migration, and native deletion remain separate 7G.3–7G.6 stages. See the [7G.2 report](docs/development/stages/stage-07g2-cleanup-semantic-stabilization.md).

Corrective **7G.3 is complete** under SPEC 0.21.0 and ADR 0038. Atomic record feedback separates materialized output from next state and rejects partial/malformed group protocols. Source RBJ passes independent impulse, high-Q, endpoint, nonfinite, reset, partition, allocation, and repeated-process CLI checks. Debug and release each recorded **6 library unit + 11 allocation + 515 other integration = 532 tests**, with no failed or ignored tests. The migration benchmark passed 13/13 parity checks; source RBJ Baseline measured 71.730 µs per 128-frame block and 5618.316 µs per 200 ms offline render on the documented working-tree host. A/A noise exceeded the 5% diagnostic threshold, so this is not an accepted performance baseline. Native RBJ remains canonical. See the [7G.3 report](docs/development/stages/stage-07g3-atomic-record-feedback-source-rbj.md).

Corrective **7G.4 is complete** under SPEC 0.22.0 and ADR 0036. The experimental `FrameKernelIr` uses typed scalar values and explicit lazy branches instead of per-temporary block buffers. Its safe and isolated Cranelift candidates share the same verifier, state, origins, and differential/generated/PCM corpus; neither is an Engine/CLI production default. Commit-bound measurements select Cranelift for 7G.5 with 92.391/91.959% aggregate improvement and passing absolute stress gates, while safe production execution is rejected. Root debug/release each pass **552 tests**, and the Cranelift crate passes **14 tests** in each profile. Native 5% and noisy A/A limitations are documented in the [7G.4 report](docs/development/stages/stage-07g4-frame-kernel-backend-spike.md).

Corrective **7G.5 is complete** under SPEC 0.23.0 and ADR 0039. The owned `EngineExecutor` and separate supported Cranelift adapter share Engine, offline WAV, and bounded realtime callback contracts with the reference VM. Universal legacy lowering covers old unqualified builtins without native substitution; all 13 inventory algorithms are canonical source with explicit example imports. Root debug/release each pass **555 tests**, and the adapter passes **24 tests** in each profile with no failed or ignored tests. Commit `a81a1f5b3b1133d684ad761988645779584f2727` establishes the first accepted source baseline: supported Engine p99 **559.233/560.414 µs**, offline **34.861/34.514 ms**, and aggregate improvement **91.094/91.315%** in `None`/`Baseline`, with all required Engine A/A comparisons valid. Migration VM parity is 13/13, while 6/26 A/A comparisons are valid, so it is not an accepted baseline. See the [7G.5 report](docs/development/stages/stage-07g5-production-execution-canonical-source.md) and [execution backend documentation](docs/execution.md).

Corrective **7G.6 is complete** under SPEC 0.24.0 and ADR 0034/0037. All 13 algorithm-specific native builtins/mirrors, dedicated IR/bytecode/VM/DSP paths, and legacy kernel expansion are removed. All fixtures and generated programs use explicit canonical imports; each removed unqualified name has an exact `E2102` regression, and independent native algorithms survive only in `test-support/reference`. Root debug/release each pass **555 tests**, and the adapter passes **24 tests** in each profile with no failed or ignored tests. Clean commit `e0db04e39a14e97180014dd1177306ac9fd69f8a` establishes the new accepted source baseline: supported Engine p50/p95/p99 **242.211/295.640/311.075 µs** in `None` and **238.649/293.265/347.881 µs** in `Baseline`, with offline **17.882/18.059 ms**. All required Engine A/A, absolute budgets, and same-source regression gates pass. See the [7G.6 report](docs/development/stages/stage-07g6-native-deletion-explicit-import.md).

Stage **8A is complete** under SPEC 0.28.0 and ADR 0041–0044. `Ensure`, the source linear ADSR, scalar refactor, and named static `U64` initial values are implemented. Root debug and release each pass **589 tests**, and the adapter passes **27 tests**, with no failed or ignored tests. Final graph nodes shrink by 58.2%/55.0% and working bytes by 47.0%/39.6% in `None`/`Baseline`. The scoped baseline/HEAD benchmark passes all required Engine A/A and absolute budgets. Same-source stress p50 improves by **2.512%/3.980%** and offline by **2.336%/7.064%** in `None`/`Baseline`; performance acceptance and the full 8A DoD pass. The next production stage is **8B**, subject to a separate task and allowlist. See the [8A stage document](docs/development/stages/stage-08a-gate-adsr.md).

Stage **8B is complete** under SPEC 0.30.0 and ADR 0045. Source `pm_sine`, stationary two-operator PM, modulator envelopes, and explicit delayed operator feedback are implemented without new Kernel operations. Root debug/release each pass **607 tests**, and the adapter passes **29 tests**, with no failed or ignored tests. The order-isolated benchmark records **32/32 parity**, **8/8 required supported Engine A/A**, and **30/30 common machine-code sizes**. Supported Engine PM p50/p99 is **4.749/7.124 µs** in `None` and **4.749/5.937 µs** in `Baseline`, with offline 200 ms **325.320/325.319 µs**. All absolute and same-source gates pass. Preparatory **8C.1** is complete with **51 independent fixed/generated tests**. Production **8C.2** is complete with compile-time generics, structured layouts, `Seq`/`Store`/`Timed`, `Option`, event declarations, checked resources, and first-touch Store rollback. Production **8C.3** is complete with inline-only reducers, bounded folds/each, structured CFG, and selected-arm runtime match; root debug/release pass **707 tests** and the adapter passes **37 tests**. Production **8C.4** is complete with current events, offline input/output, same-frame emit, policies, rollback, and bounded report/trace. Production **8C.5** is complete with full bounded scheduler, all scheduler operations, slot reuse, policies, rollback, and reset; root debug/release pass **747 tests** and the adapter passes **51 tests**. Production **8C.6** is complete with canonical event transforms, notes, automation, source repeat, and trigger APIs; root debug/release pass **766 tests** and the adapter passes **57 tests**. Production **8C.7** is complete with the canonical source sequencer; root debug/release pass **783 tests** and the adapter passes **63 tests**. The next production stage is **8C.8**. See the [8B stage document](docs/development/stages/stage-08b-phase-modulation.md), [8C.1 acceptance report](docs/development/stages/stage-08c1-semantics-oracle.md), [8C.2 acceptance report](docs/development/stages/stage-08c2-generics-bounded-values.md), [8C.3 acceptance report](docs/development/stages/stage-08c3-bounded-cfg.md), and [8C.7 acceptance report](docs/development/stages/stage-08c7-source-sequencer.md).

Not implemented yet: voices, public probes, spectrum export, `inspect`, and FM Lab. Realtime support is limited to the documented reference configuration; no production-grade realtime, cross-platform bitwise-output, MIDI, GUI, plugin, or hardware readiness is claimed.

## Requirements

- [`rustup`](https://rustup.rs/) for the pinned toolchain in [`rust-toolchain.toml`](rust-toolchain.toml).
- CPAL 0.18.2 and Ctrl+C 3.5.4 are pinned through `Cargo.lock`. Linux CPAL builds require ALSA development files (`libasound2-dev` on Debian/Ubuntu); CI installs them explicitly.

Do not update the toolchain independently of an infrastructure task.

## Build and verification

```bash
rustup show
cargo build --locked
cargo test --all-targets --locked
cargo test --doc --locked
```

The full project check set is:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --locked --release
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

A stage must not be marked complete with failing, newly ignored, or flaky checks.

## Current CLI

Check and render the canonical Beep fixture through the embedded source stdlib:

```bash
cargo run -- check fixtures/valid/stage-07g5/beep.ln
cargo run -- render fixtures/valid/stage-07g5/beep.ln --output beep.wav
```

The standard-library fixture works directly through the embedded CLI provider:

```bash
cargo run -- render fixtures/valid/stage-07c/main.ln --output mixing.wav
```

After installation, the equivalent commands are:

```bash
linen check input.ln
linen render input.ln --output output.wav
linen render input.ln --output output.wav --sample-rate 48000 --block-size 128
linen render input.ln --output output.wav --max-seconds 600 --force
linen run input.ln --output output.wav  # compatible alias for render
linen play input.ln --sample-rate 48000 --block-size 128  # continuous until Ctrl+C
```

A successful `check` is silent. A successful `render` or `run` prints the output path, frame count, sample rate, and duration without a compatibility warning. The Beep example creates a `44 + 2 × 96000 = 192044`-byte mono PCM16 WAV.

`--force` is required to replace an existing destination. Source, runtime, or I/O failure removes the temporary file and preserves the previous destination. Source diagnostics use logical file names rather than absolute paths. Exit codes are `1` for source/render errors, `2` for usage/config/I/O errors, and `3` for internal renderer/compiler invariants.

`linen play` uses the default output device only when it supports interleaved f32 with the exact executable sample rate and channel count; it performs no resampling or channel conversion. Playback continues until Ctrl+C regardless of the declared offline `render` duration. Clean Ctrl+C exits 0 with callback/frame/xrun counters, DSP failures return the original `E4001` with exit 1, and realtime host/configuration failures use `E4006` with exit 2. `run` retains the existing flags, report, diagnostics, exit codes, and atomic publication as an alias of `render`.

## Library API overview

The unstable Rust API currently exposes:

- `check(source)` and `check_with_config`, returning a `CheckOutcome` that owns its `SourceMap`;
- `compile_executable(source, RenderConfig)` and module/provider variants, returning an opaque validated `ExecutableProgram` with an owning source/symbol outcome;
- `ExecutableProgram::create_engine(EngineConfig)` for a preallocated borrowing `Engine`, and `create_owned_engine` on `Arc<ExecutableProgram>` for a `Send + 'static` `OwnedEngine`;
- `Engine`/`OwnedEngine::render_into(&mut [f32])`, `reset()`, configuration, and absolute frame metadata;
- `RealtimeCallback` for shared fake-device/CPAL rendering, plus `RealtimeDevice`/`RealtimeStream` for exact output negotiation, lifecycle, and reports;
- `render_offline(&mut engine, writer, max_output_seconds)` for streaming WAV through `std::io::Write`;
- lower-level `compile`, `CompiledProgram`, `create_vm`, and the compatibility `render(&program, writer)` wrapper for existing verifier/VM tests and callers.

`CompileConfig` limits source bytes, tokens, and AST structure and selects `OptimizationLevel::Baseline` by default; `OptimizationLevel::None` preserves the unoptimized artifact path for differential checks. `RenderConfig` fixes the executable sample rate and supplies legacy/default execution settings. `EngineConfig` repeats the rate for a checked match and independently selects maximum block frames, delay memory, and the 64 MiB default non-delay VM budget; mismatched rates are rejected without re-lowering. `check` intentionally uses 48,000 Hz and does not create an Engine or apply protective render/VM budgets.

After a dispatch runtime error, Engine and direct VM callers must call `reset()` before any retry, including an empty block; pre-dispatch block-size/layout errors do not poison execution. Engines are continuous streams: the offline host limits output to the declared `render` frames, while a fresh render from initial state requires reset or another Engine.

`SourceId` values are meaningful only with the `SourceMap` that created them or an identical copy. Independent maps may issue equal IDs. Source-level outcomes retain their sources and symbols so independent results can coexist. `ExecutableProgram → Engine → hosts` is the current execution boundary; offline and realtime hosts share the same VM semantics.

## Roadmap to Core 0.1.0

Every stage requires a separate task and file allowlist. “Specified” does not mean “implemented.”

| Stage | Status | Intended result |
| --- | --- | --- |
| **6H — Reliability and release foundations** | **Complete** | Stack/resource safety, stable allocation harness, buffered WAV, VM poison/reset |
| **7A — Minimal modules** | **Complete** | Multi-file source sets, imports/exports, deterministic loading, cross-file diagnostics |
| **7B — Structured graph construction** | **Complete** | Variants, records, exhaustive graph-construction `match` |
| **7C — Kernel/numeric/stdlib gate** | **Complete** | DSP inventory, `f64` phase/fused numeric ADR, initial `mixing` stdlib and shadowing |
| **7C.1 — Canonical stdlib provider** | **Complete** | Root-relative stdlib imports, embedded CLI provider, reserved-namespace diagnostics |
| **7D — Executable/Engine/offline host** | **Complete** | Opaque validated executable, preallocated Engine, canonical `render`, compatible `run`, WAV through shared execution |
| **7E — Minimal realtime output** | **Complete** | CPAL `play`, OwnedEngine, fake-device parity, audible RT-01, lifecycle/xrun/allocation/benchmark acceptance |
| **7F — Baseline optimizer** | **Complete** | Bitwise-verified folding, pure CSE/DCE, lift elimination, buffer reuse, and measured acceptance |
| **7G — Dual source DSP migration** | **Complete** | Typed execution, source alternatives, measured canonical decisions and native mirrors |
| **7G.2 — Cleanup and semantic stabilization** | **Complete** | Independent lazy regions without `FusedBlock` |
| **7G.3 — Atomic record feedback/source RBJ** | **Complete** | `step(output, next)`, atomic group commit, source RBJ candidate |
| **7G.4 — FrameKernelIr/backend spike** | **Complete** | Bufferless kernel and measured backend decision |
| **7G.5 — Production/canonical source** | **Complete** | Supported Cranelift adapter, universal legacy lowering, canonical source and first accepted baseline |
| **7G.6 — Native deletion/pre-8A** | **Complete** | Source-only Kernel, independent native oracles, explicit-import break, accepted clean baseline |
| **8A — Gate and ADSR** | **Complete** | Checked `ensure`, source linear ADSR, named static `U64` initial values, root **589** and adapter **27** tests, valid required A/A, absolute and same-source performance gates |
| **8B — Phase modulation** | **Complete** | Source `pm_sine`, two-operator PM, modulator envelope and explicit feedback; root **607** and adapter **29** tests, valid required A/A, absolute and same-source performance gates |
| **8C.1–8C.8 — Typed offline events, scheduler, and source sequencer** | 8C.7 production complete; next 8C.8 | Compile-time generics, bounded values/folds, typed streams, full scheduler, policies, source notes/automation/repeat, trigger APIs, source patterns/lanes/reset, and canonical traces; all stages are required before 8D |
| **8D — Offline polyphony** | Specified, not implemented | Bounded deterministic voice pool and independent voice state |
| **9A — Probe core** | Specified, not implemented | Pass-through probes, capture, and summaries without output changes |
| **9B — Analysis and export** | Specified, not implemented | Waveform data, peak/RMS, FFT/spectrum contracts |
| **9C — Inspection manifest** | Specified, not implemented | Origins, probe/parameter/route/resource metadata |
| **Pre-0.1 RC — production VM retirement and execution cleanup** | Planned; blocked by 8A–9C and retirement gates | Compiled-only production, safe scalar oracle in test support, Core/CLI without bytecode VM, explicit target contract, and full correctness/realtime/allocation/performance gates; VM removal is mandatory and unmet gates delay RC |
| **0.1 RC** | Not reached | FM-01/FM-02, RT-01, compatibility, release benchmarks and documentation |

### After Core 0.1.0

- **FM Lab:** one voice, two operators, graph/probes/waveform/spectrum, A/B, and a simple stationary sideband map.
- **Standalone:** full realtime profile, MIDI adapter, live controls, presets, and desktop UX over the same Engine.
- **VST3:** a separate host adapter, never an independent audio-device backend inside the plugin callback.
- **Hardware:** a checked device artifact after VM/AOT, memory, CPU, and numeric-profile evaluation.
- **Product-driven tooling:** hot reload, LSP, SIMD, AOT, JIT, packages, and registry only after their individual gates.

## Documentation

- [`SPEC.md`](SPEC.md) — the single source of truth for language semantics, external contracts, implementation status, and the Core 0.1 roadmap.
- [Brand assets and usage](docs/branding.md) — logo variants, design tokens, the complete asset inventory, and GitHub setup.
- [Explainable FM product concept](docs/explainable-fm.md).
- [Ecosystem and artifact boundaries](<docs/linen — подготовка к экосистеме.md>).
- [Development process and current state](docs/development/README.md).
- [Execution backends, adapter defaults, and target limitations](docs/execution.md).
- [Completed stage 7A report](docs/development/stages/stage-07a-minimal-modules.md).
- [Completed stage 7B report](docs/development/stages/stage-07b-structured-graph-construction.md).
- [Completed stage 7C report](docs/development/stages/stage-07c-kernel-numeric-stdlib.md), [corrective 7C.1 report](docs/development/stages/stage-07c1-canonical-stdlib-provider.md), and [DSP inventory](docs/development/dsp-inventory.md).
- [Completed stage 7D report](docs/development/stages/stage-07d-executable-engine-offline-host.md).
- [Completed stage 7E report](docs/development/stages/stage-07e-minimal-realtime-output.md).
- [Completed stage 7F report](docs/development/stages/stage-07f-baseline-optimizer.md).
- [Completed stage 7G report](docs/development/stages/stage-07g-dual-source-dsp-migration.md) and [migration inventory](docs/development/dsp-inventory.md).
- [Completed corrective 7G.5 report](docs/development/stages/stage-07g5-production-execution-canonical-source.md).
- [Completed corrective 7G.6 report](docs/development/stages/stage-07g6-native-deletion-explicit-import.md).
- [Completed stage 8A report](docs/development/stages/stage-08a-gate-adsr.md) and [completed stage 8B report](docs/development/stages/stage-08b-phase-modulation.md).
- [Expanded 8C architecture and stage plan](docs/development/stages/stage-08c-events-scheduler-sequencer.md), with [ADR 0046](docs/adr/0046-expanded-offline-events-scheduler-sequencer.md), the completed [8C.1 semantics/oracle report](docs/development/stages/stage-08c1-semantics-oracle.md), the completed [8C.2 production report](docs/development/stages/stage-08c2-generics-bounded-values.md), and the completed [8C.3 production report](docs/development/stages/stage-08c3-bounded-cfg.md), the completed [8C.4 production report](docs/development/stages/stage-08c4-current-events.md), and the completed [8C.5 production report](docs/development/stages/stage-08c5-full-scheduler.md), the completed [8C.6 production report](docs/development/stages/stage-08c6-stdlib-algorithms.md), and the completed [8C.7 production report](docs/development/stages/stage-08c7-source-sequencer.md); [8C.8 integrated hardening](docs/development/stages/stage-08c8-integrated-hardening.md) is in progress.
- [Completed stage 6H report](docs/development/stages/stage-06h-reliability-and-release-foundations.md).
- [Architecture decisions](docs/adr/README.md), including direction ADR 0018–0020 and detailed numeric/stdlib/execution/realtime/optimizer/typed-migration/source-only/VM-retirement/envelope/performance/event ADR 0024–0054.
- [Contribution guide](CONTRIBUTING.md) and [agent rules](AGENTS.md).

Completed stage reports and ADR 0001–0017 are historical records; they are not rewritten as if the new direction had existed from the beginning.

## License

Linen is available under the [MIT License](LICENSE). Copyright (c) 2026 Theosov.
