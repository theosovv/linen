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

> **Current status:** stages 0–6, corrective **6H**, **7A**, **7B**, **7C**, and corrective **7C.1** are complete. The implemented path is `source set → Typed module graph → IR → bytecode → block VM → WAV`, including the explicitly imported embedded source stdlib. The next stage is **7D**, and **Linen Core 0.1.0 has not been released**.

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

- A Rust library and binary in one package, currently with no external Rust dependencies.
- Source-aware tokens, AST, Typed AST, IR, bytecode, and diagnostics using `SourceId`, `SourceMap`, and `SourceSpan`.
- Multi-file source sets with one entry, explicit `use "path.ln" as alias` namespace imports, `export let`, canonical importer-relative paths, deterministic loading, and cross-file origins.
- Unicode-aware source locations, deterministic map-local source IDs, and explicit `CompileSession` ownership.
- Immutable `let` bindings, checked `Float`/`Sig`/`Stereo` types, explicit `Float → Sig` lifts, user functions, nested blocks, shadowing, and pipeline desugaring.
- Nominal record and variant declarations, `export type`, exact-field constructors and patterns, exhaustive graph-construction `match`, bounded pattern analysis, and static structured configuration with erased tags and containers.
- One-time function arguments and locals, sharing, fresh per-call state, and inner-to-outer call origins.
- Typed DAG IR, typed register bytecode, structural and origin verifiers, capability/resource metadata, and a preallocated block VM.
- Deterministic reset and block-partition-independent samples and runtime diagnostics for the implemented stage-6 language.
- `sine`, `phasor`, naive `saw`/`square`/`triangle`, and separate `saw_polyblep`/`square_polyblep` oscillators with independent `f64` phase state.
- Arithmetic `gain`/`mix`, explicit `stereo(left, right)`, equal-power `pan`, and explicit-seed SplitMix64 `noise`.
- Initial `stdlib/mixing.ln` with explicitly imported `mixing.gain`/`mixing.mix`, root-relative imports from entry and nested modules, and an embedded canonical CLI provider that works from arbitrary entry directories without local stdlib copies. Native/source primitive operations and resource counts, exact audio/WAV parity, and source-order user-function shadowing of builtin names are preserved.
- One-pole and RBJ lowpass filters, static-seconds `delay` with a checked memory budget, and `feedback` with an explicit one-sample delay.
- Streaming mono/stereo PCM16 RIFF/WAVE output with interleaved channels, checked sizes, clipping, structured non-finite-sample diagnostics, and buffered library-boundary writes with explicit flush handling.
- Checked source/token/AST limits, aggregate non-delay VM working-memory and separate delay budgets, and poisoned-until-reset VM behavior after dispatch errors.
- `linen check` and `linen run`, including filesystem module loading, configurable sample rate/block size/render limit and atomic output publication.
- Integration, differential, property, compatibility, allocation, doctest, formatting, lint, and documentation checks, plus an independent test-only reference implementation.

The stage-6 acceptance report recorded **297 integration tests + 3 allocation tests**. Those are historical baseline results, not a substitute for the corrective reliability work below.

## Reliability baseline after 6H

Corrective **6H is complete**:

1. Structural AST height, including binary/pipeline chains, is limited to 128 levels with `E1102`; debug/release subprocess regressions cover compiler traversals and drop.
2. The allocation harness isolates the measured thread, warms the complete path, and includes same-thread and parallel controls. All five allocation tests passed five default, five serial, and five isolated repetitions each. This supports the measured VM scenarios, not an unbounded guarantee for arbitrary future hosts.
3. The library renderer buffers PCM16 output and explicitly propagates write/flush errors without changing WAV bytes or atomic publication.
4. Source bytes, tokens, AST nodes/depth, aggregate non-delay VM memory, and delay contents have explicit checked budgets and diagnostics.
5. A dispatch error poisons the VM until `reset()`; pre-dispatch block validation does not. Reset restores the documented initial state.

The local debug and release suites each passed **316 integration + 5 allocation tests** with no ignored tests. The 6H report contains the actual WAV/VM benchmark environment and measurements. Windows/macOS CI and full parser/compiler fuzzing remain separate release-foundation tasks; neither is claimed here.

The 7A debug and release suites each passed **348 integration + 5 allocation tests** with no ignored tests. This includes synthetic module-graph coverage and real CLI check/run, repeated-process, WAV, missing-module, host-I/O, and atomic-error scenarios.

The 7B debug and release suites each passed **395 integration + 6 allocation tests (401 total)** with no ignored tests. This includes structured syntax/semantics, nested pattern coverage, deterministic module graphs, selected-only lowering, eager roots, Stack/Parallel analytic audio, and real CLI check/run with block partitions and debug stripping.

The 7C debug and release suites each passed **410 integration + 7 allocation tests (417 total)** with no ignored tests. This includes the accepted numeric/phase and Kernel/stdlib decisions, complete DSP inventory, explicit stdlib imports, matching native/source primitive graphs/resources and exact WAV parity, shadowing, analytic PCM, partitions/reset, and the measured stdlib zero-allocation scenario.

The corrective 7C.1 debug and release suites each passed **416 integration + 7 allocation tests (423 total)** with no ignored tests. This adds root-relative stdlib imports, the embedded canonical CLI provider, arbitrary-entry-root and exact-PCM checks, identical-file acceptance, and `E2204` conflicts for differing/local unknown stdlib sources.

Not implemented yet: `ExecutableProgram`/`Engine`, `render`/`play`, audio-device output, optimizer passes, gate/ADSR, phase modulation, offline events, voices, public probes, spectrum export, `inspect`, and FM Lab. Further source DSP migration and canonical switching remain assigned to 7G. No production-grade realtime, cross-platform bitwise-output, MIDI, GUI, plugin, or hardware readiness is claimed.

## Requirements

- [`rustup`](https://rustup.rs/) for the pinned toolchain in [`rust-toolchain.toml`](rust-toolchain.toml).
- No external Rust dependencies are currently declared.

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

Check and render the Beep fixture:

```bash
cargo run -- check fixtures/valid/stage-01-beep.ln
cargo run -- run fixtures/valid/stage-01-beep.ln --output beep.wav
```

The standard-library fixture works directly through the embedded CLI provider:

```bash
cargo run -- run fixtures/valid/stage-07c/main.ln --output mixing.wav
```

After installation, the equivalent commands are:

```bash
linen check input.ln
linen run input.ln --output output.wav
linen run input.ln --output output.wav --sample-rate 48000 --block-size 128
linen run input.ln --output output.wav --max-seconds 600 --force
```

A successful `check` is silent. A successful `run` prints the output path, frame count, sample rate, and duration. The Beep example creates a `44 + 2 × 96000 = 192044`-byte mono PCM16 WAV.

`--force` is required to replace an existing destination. Source, runtime, or I/O failure removes the temporary file and preserves the previous destination. Source diagnostics use logical file names rather than absolute paths. Exit codes are `1` for source/render errors, `2` for usage/config/I/O errors, and `3` for internal renderer/compiler invariants.

The future `linen render` and `linen play` commands are **targets for 7D/7E, not currently available commands**. Compatibility of the existing `run` command will be decided during 7D.

## Library API overview

The unstable Rust API currently exposes:

- `check(source)` and `check_with_config`, returning a `CheckOutcome` that owns its `SourceMap`;
- `compile(source, RenderConfig)` and session-based compilation, returning typed artifacts and verified IR/bytecode or structured errors;
- `create_vm(&program)` for a preallocated block VM;
- `render(&program, writer)` for streaming WAV through `std::io::Write`.

`CompileConfig` limits source bytes, tokens, and AST structure. `RenderConfig`/`VmConfig` carry the same sample rate, block size, delay budget, and 64 MiB non-delay VM working-memory budget into compilation and execution. `check` intentionally uses 48,000 Hz and does not apply protective render/VM budgets. After a dispatch runtime error, direct VM callers must call `reset()` before any retry, including an empty block; pre-dispatch block-size/layout errors do not poison the VM.

`SourceId` values are meaningful only with the `SourceMap` that created them or an identical copy. Independent maps may issue equal IDs. Source-level outcomes retain their sources and symbols so independent results can coexist.

The future `ExecutableProgram → Engine → offline/realtime hosts` boundary is specified for 7D/7E but is not the current API.

## Roadmap to Core 0.1.0

Every stage requires a separate task and file allowlist. “Specified” does not mean “implemented.”

| Stage | Status | Intended result |
| --- | --- | --- |
| **6H — Reliability and release foundations** | **Complete** | Stack/resource safety, stable allocation harness, buffered WAV, VM poison/reset |
| **7A — Minimal modules** | **Complete** | Multi-file source sets, imports/exports, deterministic loading, cross-file diagnostics |
| **7B — Structured graph construction** | **Complete** | Variants, records, exhaustive graph-construction `match` |
| **7C — Kernel/numeric/stdlib gate** | **Complete** | DSP inventory, `f64` phase/fused numeric ADR, initial `mixing` stdlib and shadowing |
| **7C.1 — Canonical stdlib provider** | **Complete** | Root-relative stdlib imports, embedded CLI provider, reserved-namespace diagnostics |
| **7D — Executable/Engine/offline host** | **Next; specified, not implemented** | Validated executable, preallocated Engine, target `render`, WAV through shared execution |
| **7E — Minimal realtime output** | Specified, not implemented | Target `play`, one reference backend, fake-device parity, audible RT-01 |
| **7F — Baseline optimizer** | Specified, not implemented | Correctness-first, differential-tested, measured optimization slices |
| **7G — Dual source DSP migration** | Specified, not implemented | Measured native/source migration, canonical-switch decisions and stdlib expansion |
| **8A — Gate and ADSR** | Specified, not implemented | Deterministic envelope lifecycle |
| **8B — Phase modulation** | Specified, not implemented | Precise PM operator/state contract and two-operator FM |
| **8C — Offline events** | Specified, not implemented | Sample-accurate note/gate sequencing |
| **8D — Offline polyphony** | Specified, not implemented | Bounded deterministic voice pool and independent voice state |
| **9A — Probe core** | Specified, not implemented | Pass-through probes, capture, and summaries without output changes |
| **9B — Analysis and export** | Specified, not implemented | Waveform data, peak/RMS, FFT/spectrum contracts |
| **9C — Inspection manifest** | Specified, not implemented | Origins, probe/parameter/route/resource metadata |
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
- [Completed stage 7A report](docs/development/stages/stage-07a-minimal-modules.md).
- [Completed stage 7B report](docs/development/stages/stage-07b-structured-graph-construction.md).
- [Completed stage 7C report](docs/development/stages/stage-07c-kernel-numeric-stdlib.md), [corrective 7C.1 report](docs/development/stages/stage-07c1-canonical-stdlib-provider.md), and [DSP inventory](docs/development/dsp-inventory.md).
- [Completed stage 6H report](docs/development/stages/stage-06h-reliability-and-release-foundations.md).
- [Architecture decisions](docs/adr/README.md), including direction ADR 0018–0020 and detailed numeric/stdlib ADR 0024–0026.
- [Contribution guide](CONTRIBUTING.md) and [agent rules](AGENTS.md).

Completed stage reports and ADR 0001–0017 are historical records; they are not rewritten as if the new direction had existed from the beginning.

## License

Linen is available under the [MIT License](LICENSE). Copyright (c) 2026 Theosov.
