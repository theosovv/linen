# Guide for AI agents

This file defines repository working rules. It does not expand an agent's authority beyond the user's explicit task.

## Before starting

1. Read [`SPEC.md`](SPEC.md), the single source of truth for syntax, semantics, external contracts, implementation status, and the Core 0.1 roadmap.
2. Read [`docs/development/README.md`](docs/development/README.md), the current stage document, and relevant ADRs.
3. For product or architecture work, also read [`docs/explainable-fm.md`](docs/explainable-fm.md) and direction ADR 0018–0020. For compiler/ecosystem architecture, read [`docs/linen — подготовка к экосистеме.md`](docs/linen%20%E2%80%94%20%D0%BF%D0%BE%D0%B4%D0%B3%D0%BE%D1%82%D0%BE%D0%B2%D0%BA%D0%B0%20%D0%BA%20%D1%8D%D0%BA%D0%BE%D1%81%D0%B8%D1%81%D1%82%D0%B5%D0%BC%D0%B5.md); future possibilities are not the current task.
4. Restate the task's scope, file allowlist, non-goals, acceptance criteria, and verification commands.
5. Inspect the actual files and tests rather than trusting documents or previous reports alone.

Normative and historical documentation is written in Russian; code identifiers are English. Root `README.md` and `AGENTS.md` are maintained in English. Reply to the user in the user's language.

## Current state

- Stages 0, 1, 1A, 2, 3, 4, 5, 5D, 6, 6H, 7A, 7B, 7C, corrective 7C.1, 7D, 7E, 7F, 7G, and correctives 7G.2, 7G.3, 7G.4, 7G.5, and 7G.6 are complete. The production paths are `source set → Typed module graph → IR → typed bytecode → ExecutableProgram → preallocated Engine → offline WAV` and `ExecutableProgram → OwnedEngine → reference realtime output`; the separate adapter provides `CompiledProgram/ExecutableProgram → Cranelift EngineExecutor → Engine → offline/realtime output`.
- Implemented functionality includes source-aware diagnostics, namespace imports/exports, deterministic module loading, functions/blocks/pipeline, typed IR/bytecode and verifiers, naive/PolyBLEP oscillators, arithmetic builtins, `Stereo`/`pan`, deterministic noise, one-pole/RBJ lowpass, static-seconds `delay`, one-sample `feedback`, the explicitly imported source-only `stdlib/mixing.ln`, `stdlib/oscillators.ln`, `stdlib/filters.ln`, and `stdlib/random.ln`, root-relative stdlib imports, and an embedded canonical CLI provider. User functions may shadow remaining builtin names after their declarations; removed unqualified algorithm names return `E2102`, and native algorithms exist only as independent test oracles. Opaque executable compilation, checked `EngineConfig`, independent borrowing and Arc-owned Engines, explicit offline rendering, canonical `linen render`, the fully compatible `run` alias, and continuous `linen play` through CPAL work through the shared execution path. The default baseline optimizer provides finite scalar folding, pure CSE/compaction, lift elimination, and checked buffer reuse; `OptimizationLevel::None` preserves the unoptimized oracle.
- Stage-6 acceptance recorded 297 integration + 3 allocation tests. Corrective 6H implementation is complete under `SPEC.md` 0.10.0 and ADR 0021: structural depth/source/token/VM budgets, thread-isolated allocation measurements, buffered PCM16/flush, and poisoned-until-reset VM behavior are implemented. Acceptance recorded 316 integration + 5 allocation tests in both debug and release, plus repeated allocation modes and working-tree benchmarks. Commit-bound after-benchmark evidence remains an open release-blocking Core 0.1 RC item. Do not turn measured zero-allocation scenarios into a stronger guarantee for arbitrary future hosts.
- **Stage 7C is complete under `SPEC.md` 0.13.0 and ADR 0024/0025.** The numeric gate selects `f64` phase and fused oscillator/PM intrinsics under `core-portable`; the complete DSP inventory, initial stdlib policy and future primitive boundaries are accepted. Debug and release acceptance each recorded **410 integration + 7 allocation tests (417 total)**, with no failures or ignored tests. The completed reports are [`stage 7A`](docs/development/stages/stage-07a-minimal-modules.md), [`stage 7B`](docs/development/stages/stage-07b-structured-graph-construction.md), and [`stage 7C`](docs/development/stages/stage-07c-kernel-numeric-stdlib.md); the inventory is [`docs/development/dsp-inventory.md`](docs/development/dsp-inventory.md).
- **Corrective 7C.1 is complete under `SPEC.md` 0.14.0 and ADR 0026.** Root-relative `stdlib/**` and the embedded canonical CLI provider work from arbitrary entry roots. Identical canonical files are accepted; differing/local unknown conflicts return `E2204`. Debug and release acceptance each recorded **416 integration + 7 allocation tests (423 total)**, with no failures or ignored tests. The report is [`stage 7C.1`](docs/development/stages/stage-07c1-canonical-stdlib-provider.md).
- **Stage 7D is complete under `SPEC.md` 0.15.0 and ADR 0027.** `ExecutableProgram` is opaque to unchecked mutation; borrowing Engines have independent preallocated state, checked sample-rate/block/memory configuration, and the existing poison/reset contract. Offline WAV and both `render`/`run` use Engine. Compile/create/steady-state allocations are measured separately. Its historical acceptance recorded **431 integration + 8 allocation tests (439 total)**; the dated erratum documents the actual audited debug total of **432 + 8 = 440** and the four-CLI-test counting error. The report is [`stage 7D`](docs/development/stages/stage-07d-executable-engine-offline-host.md).
- **The post-review pre-7E corrective is complete under `SPEC.md` 0.15.1.** Partially-known nested matches retain known constructor/field constraints and skip only proven mismatches during argument-dependent evaluation. New over-budget dependencies return `E1105`/`E1106` before provider read; cached/cycle/entry behavior is preserved. Debug and release acceptance each recorded **440 integration + 8 allocation tests (448 total)**, with no failures or ignored tests. The report is [`pre-7E corrective`](docs/development/stages/stage-pre-7e-corrective.md).
- **Stage 7E is complete under `SPEC.md` 0.16.0 and ADR 0028.** Pinned CPAL 0.18.2/Ctrl+C 3.5.4, Arc-backed `OwnedEngine`, bounded allocation-free measured callbacks, exact f32/rate/channel negotiation, fake-device/offline parity, continuous `play` until Ctrl+C, source-aware fail-stop errors, xrun reporting, cleanup, user-confirmed audible RT-01 and a documented working-tree callback benchmark are implemented. Debug and release acceptance each recorded **453 integration + 9 allocation tests (462 total)**, with no failures or ignored tests. The report is [`stage 7E`](docs/development/stages/stage-07e-minimal-realtime-output.md).
- **Stage 7F is complete under `SPEC.md` 0.17.0 and ADR 0029.** Default `Baseline` optimization and the explicit `OptimizationLevel::None` oracle implement finite scalar folding/hoisting, pure CSE/compaction, constant-rate lift elimination, and checked audio-register reuse with bitwise optimized/unoptimized samples/PCM and exact diagnostics. Debug and release acceptance each recorded **467 integration + 9 allocation tests (476 total)**, with no failures or ignored tests. The report is [`stage 7F`](docs/development/stages/stage-07f-baseline-optimizer.md).
- **Stage 7G is complete under `SPEC.md` 0.18.0 and ADR 0030/0031.** Typed `Sig64`/`U64`/`Bool` execution, conversions/math/select, phase and typed feedback are implemented with verified register banks and preallocated VM state. Source oscillators/pan/one-pole/SplitMix64 alternatives and native mirrors pass independent differential acceptance. `gain` is the canonical source migration; other algorithms are retained native by the historical measured 5% performance budget, and RBJ is deferred pending an atomic multi-state contract. Debug and release each recorded **489 integration + 11 allocation tests (500 total)**, with no failures or ignored tests. Native deletion was not performed. **Corrective 7G.1 is on hold for audit** as a historical experiment. **Corrective 7G.2 is complete under `SPEC.md` 0.20.0 and ADR 0035/0037**: `FusedBlock` and its nested executor are removed, lazy pure regions pass independent semantic/verifier/generated acceptance, and the universal native/source 5% deletion gate is superseded by correctness, absolute workload, and same-source regression gates. Debug and release each recorded **5 library unit + 10 allocation + 496 other integration = 511 tests**, with no failures or ignored tests. The working-tree benchmark reports absolute timings and 12/12 parity; only 10/24 A/A comparisons met all 5% diagnostic thresholds, so it is not an accepted performance baseline. The roadmap is **7A–7G → 7G.2–7G.6 → 8A–8D → 9A–9C → pre-0.1 RC production VM retirement and execution cleanup → Core 0.1.0**. **Corrective 7G.3 is complete under `SPEC.md` 0.21.0 and ADR 0038**: nonempty flat record State, terminal `step(output, next)`, structured output, atomic typed group commit and source RBJ candidate are implemented; native RBJ remains canonical. Debug and release each recorded **6 library unit + 11 allocation + 515 other integration = 532 tests**, with no failures or ignored tests. Benchmark parity is 13/13, but A/A exceeded 5%, so no accepted same-source baseline is claimed.
- **Corrective 7G.4 is complete under `SPEC.md` 0.22.0 and ADR 0036.** Bufferless typed `FrameKernelIr`, structural/origin/resource verification, a preallocated safe scalar interpreter and an isolated x86-64 Cranelift 0.138.0 candidate pass common fixed/generated/state/PCM/resource/allocation suites. Sparse `NodeId` group codegen and compiled failed-field origins were fixed. Root debug/release each recorded **6 library unit + 12 allocation + 534 other integration = 552 tests**; Cranelift debug/release each recorded **14 tests**, with no failures or ignored tests. Commit `6f926b0c70602342e3e613e6e1dce4e41da95bdf` confirms 28/28 workload/mode parity, Cranelift absolute stress pass in both optimizer modes, p99 517.665/587.717 µs, offline 32.001/32.212 ms and 92.391/91.959% aggregate improvement. Safe production execution was rejected by its negative improvement; Cranelift is the candidate for 7G.5. Native 5% remains an unmet diagnostic target, noisy A/A rows are documented, and no accepted same-source baseline is claimed. Engine/CLI/default execution and public native/source calls are unchanged; canonical migration belongs to 7G.5 and deletion to 7G.6. Corrective 7G.5 is implemented and accepted as recorded below; 8A remains blocked through 7G.6. Remaining 0.1 targets include events/PM/voices and probes/analysis/inspection; these are not implemented features.
- **Corrective 7G.5 is complete under `SPEC.md` 0.23.0 and ADR 0039.** Owned `EngineExecutor`, the separate supported Cranelift adapter, explicit `Auto`/`Reference`/`Cranelift` selection, universal legacy lowering and canonical source for all 13 inventory algorithms are implemented. Core/CLI retain the reference VM default; adapter `Auto` selects Cranelift on x86-64 Linux and reference elsewhere without error-triggered fallback. Source one-pole Nyquist history and realtime pre-creation error priority were fixed. Root debug/release each recorded **6 library unit + 12 allocation + 537 other integration = 555 tests**; adapter debug/release each recorded **24 tests**, with no failures or ignored tests. Commit `a81a1f5b3b1133d684ad761988645779584f2727` establishes the first accepted source baseline: supported Engine p99 559.233/560.414 µs, offline 34.861/34.514 ms and aggregate improvement 91.094/91.315% in `None`/`Baseline`, with all required Engine A/A valid. Migration VM parity is 13/13, but only 6/26 A/A comparisons are valid, so it is not an accepted baseline. Native deletion was not performed; the only next stage is **7G.6**, and 8A remains blocked through its completion.
- **Corrective 7G.6 is complete under `SPEC.md` 0.24.0 and ADR 0034/0037.** All 13 algorithm-specific builtins/native mirrors, dedicated IR/bytecode/VM/DSP paths and legacy kernel expansion are removed; old unqualified calls return exact `E2102`, and explicit canonical source is the only production algorithm path. Independent native algorithms are test-only oracles. Root debug/release each recorded **555 tests** and adapter debug/release **24 tests**, with no failed or ignored tests. Clean commit `e0db04e39a14e97180014dd1177306ac9fd69f8a` establishes the new accepted source baseline: supported Engine p99 311.075/347.881 µs and offline 17.882/18.059 ms in `None`/`Baseline`, with all required A/A, absolute and same-source gates valid. The only next stage is **8A** under a separate task and allowlist. The report is [`stage 7G.6`](docs/development/stages/stage-07g6-native-deletion-explicit-import.md).
- **Pre-8A infrastructure/docs corrective:** the Cranelift crate has a separate required `frame-kernel-cranelift` CI job covering formatting, Clippy, debug/release tests, doctests and rustdoc. The generic bytecode VM remains the Core/CLI default throughout 8A–9C. [ADR 0040](docs/adr/0040-retire-bytecode-vm-before-0-1-rc.md) schedules its mandatory compiled-only retirement and execution cleanup after 9C and before 0.1 RC, with the safe scalar interpreter moving to test support and explicit correctness/realtime/allocation/performance/target gates. The next implementation stage remains **8A**.
- MIDI, FM Lab GUI, playable standalone, VST3, and hardware are **post-0.1**. The implemented `play` is only the documented reference host. `inspect`, stable/persisted bytecode ABI, package manager, registry, and device distribution are not implemented. Do not create them without a separate explicit task.
- Direction ADR 0018–0020 define product and architecture boundaries. ADR 0024 defines numeric/phase semantics; ADR 0025 defines the Kernel/stdlib boundary and shadowing; ADR 0026 defines the current canonical stdlib provider and root-relative imports; ADR 0027 defines executable/Engine/offline and CLI compatibility; ADR 0028 defines the CPAL backend, owned realtime execution and host lifecycle; ADR 0029 defines the correctness-first baseline optimizer and bitwise observability; ADR 0030 defines typed wide/word DSP execution; ADR 0031 records historical measured source migration; ADR 0032 is superseded by ADR 0035, which accepts lazy regions independently and rejects `FusedBlock`; ADR 0033 is superseded by ADR 0038, which implements atomic record feedback with separate `step(output, next)` values in 7G.3; ADR 0034 defines and implements the completed 7G.6 source-only deletion and explicit-import break; ADR 0037 defines absolute product budgets and same-source regression policy. ADR 0036 defines and accepts the 7G.4 bufferless kernel, safe interpreter and isolated Cranelift target; its final verdict selects Cranelift for 7G.5 and rejects safe production execution by measured gates. ADR 0039 defines and implements the 7G.5 owned executor, supported adapter/default boundary, universal legacy lowering and canonical source migration with the first accepted source baseline. Later detailed contracts still belong to their assigned stages.

## Authority and change boundaries

If the task has no allowlist, the default is **read-only + tests**: only `tests/`, `fixtures/`, and directly necessary test-support may change. For a read-only review, change nothing.

If the task requires other files, stop and request an allowlist extension. An explicit production-change task must list the permitted files or directories.

By default, do not:

- change `SPEC.md`, ADRs, public APIs, or CLI without an explicit assignment;
- implement production functionality to make a test pass when the task is tests-only;
- add dependencies or upgrade the toolchain;
- refactor neighboring modules or format the whole repository for a local change;
- delete, weaken, or skip tests, add `#[ignore]`, increase numeric tolerances, or mass-update snapshots without separate justification;
- create future-stage placeholders, `todo!()`, `unimplemented!()`, or user-reachable `unreachable!()`;
- add module/package syntax, a manifest parser, registry, network access, native plugins, or package CLI as early preparation;
- implement 7A module syntax before 6H is complete and a separate 7A task exists;
- create empty stage documents for 7–9, ADR 0021+ with undecided contracts, or placeholder `ExecutableProgram`/event/voice/probe APIs;
- commit, branch, push, or publish without an explicit user task.

The human writes the main lexer/parser, type checker, IR, VM, DSP, and optimizations. Agents primarily prepare tests, fixtures, generators, reviews, and specification-approved boilerplate. The full division of work is in `SPEC.md` §8.

## Spec-driven process

1. Check the task against the current stage and specification sections.
2. For ambiguous or contradictory semantics, stop and ask. Do not choose behavior independently.
3. Agree on observable changes and record them in `SPEC.md` first; an intentional contract break also needs a changelog entry.
4. Record a non-trivial architecture decision in a relevant ADR before implementation. Direction ADR 0018–0020 do not replace detailed module, numeric/PM, CLI/backend, optimizer, event/voice, probe, or serialization ADRs.
5. A new requirement for a completed stage gets a separate corrective stage document. Never rewrite historical reports or their verification results retroactively.
6. Use [`docs/development/task-template.md`](docs/development/task-template.md) for new agent tasks.
7. Do not implement future capabilities incidentally; move them to a separate task.
8. Keep FM-specific operator/algorithm concepts in instrument/source-library layers rather than adding FM keywords to the compiler. UI, explanation, MIDI, and host adapters must not redefine Core DSP semantics.
9. Preserve the gates: modules before public stdlib layout, numeric ADR before oscillator/PM migration, Engine before device host, baseline optimizer before mass source migration, and offline event oracle before MIDI.

## Rust architecture and style

- One package with a library and binary; a new workspace or crate requires justification and an ADR.
- `src/lib.rs` is a small facade for API that actually exists.
- `src/main.rs` owns arguments, streams, exit codes, and files; compiler logic does not belong there.
- `src/diagnostic.rs` must not depend on parser, VM, or CLI.
- Sources have explicit `SourceId` and logical names; `SourceSpan` survives compiler stages. A `SourceId` is valid only with its originating `SourceMap` or an identical copy. Independent maps may issue equal IDs. Unknown source means a missing index, not proven foreign origin.
- Parser, resolver, type checker, lowering, VM, and Engine must not open files or read environment, network, system clocks, or current working directory.
- Configuration, sources, diagnostics, and symbol storage belong to an explicit compilation. Global mutable interners/current files/random state are forbidden.
- Deterministic output must not depend on absolute paths, directory listing, locale, or `HashMap` iteration.
- Add modules only with real functionality and preserve dependency direction from `SPEC.md` §5.4.
- No global mutable singletons, hidden fallbacks, or implicit library I/O. Keep the existing style, avoid noisy comments, and leave no dead code.
- VM and Engine must not import CLI, WAV, audio-device, MIDI, VST, GUI, or GPIO code. Audio callbacks must not compile, load modules, perform blocking I/O, wait for UI, or allocate in the Linen/host-owned steady-state path.
- `ExecutableProgram` must remain opaque to unchecked bytecode mutation. Engine resources and state are preallocated; voices and probe history must not trigger lazy growth.
- Probes and explanation/UI must not change main output, diagnostic ordering, or the first runtime error.
- Native/source migration requires an inventory, independent baseline, dual implementation, numeric/resource/performance acceptance, and an explicit decision before native deletion. Global monkey-patching and hidden algorithm substitution are forbidden.
- `unsafe` is forbidden by crate configuration. The toolchain is pinned in `rust-toolchain.toml`; `Cargo.lock` is committed.

## Test requirements

- Every test references a specific specification requirement in the task or check name.
- Expected values are explicit, analytic, or from an independent reference, never from the production function being tested.
- Cover positive, negative, and boundary cases.
- For diagnostics, assert the code, `SourceId`, and primary byte span, not merely the presence of an error.
- Multi-source tests use synthetic in-memory sources. Equal logical names and offsets in different sources must not be conflated.
- Test repeated compilation in one process and across processes; physical paths must not enter semantic artifacts.
- For DSP, compare sample by sample with `abs(actual - expected) <= abs_tol + rel_tol * abs(expected)` from the specification.
- Do not use network, wall-clock time, unseeded randomness, or external audio files in ordinary tests.
- Every fixed bug gets a minimal regression fixture and a test that fails on the old version.
- If a tests-only task exposes a production defect, leave the minimal failing regression test and report the defect without changing the core.
- For native/source and optimizer work, verify partitions, reset, non-finite behavior, first-error sample, state isolation, and resource/performance acceptance.
- For execution hosts, compare offline Engine output with fake-device output on identical inputs/configuration. Do not use a second invocation of the same callback as the sole oracle.
- For probes, verify off/on and order/count output equivalence, partitions, reset, capture behavior, and preservation of the first diagnostic.
- Benchmark claims require commit, toolchain/profile, OS/CPU, graph/config, repetitions/median, and separation of compile/create/render, VM-only, host I/O, native/source, and optimizer effects. Historical numbers are not current-HEAD results.

## Checks

After focused relevant tests, run the full set:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

CI should reproduce these checks. Add `compatibility`, `differential`, and `properties` suites when relevant; do not invoke nonexistent targets in advance. Debug/release subprocess regressions are required where specified by 6H.

## Definition of Done and reporting

- The diff is limited to permitted files and the current stage.
- There are no placeholders, new ignored/flaky/network-dependent tests, or hidden fallbacks.
- There is no premature module/package/registry/plugin infrastructure or unassigned future-stage work.
- Relevant and full checks were actually run and passed. Any known baseline instability is reported, not hidden.
- README and documentation describe only functionality that works, clearly separated from 0.1 targets and post-0.1 products.
- Generated artifacts from checks are removed unless the repository needs them. Local editor/Obsidian files, rendered audio, crash dumps, and build output must not be committed.
- The final report lists changes, commands and results, discovered defects, and remaining limitations. Explicitly label anything unverified.
