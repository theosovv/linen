# Changelog

В файле фиксируются заметные изменения проекта. Изменения языковых и внешних контрактов сначала вносятся в `SPEC.md` и её changelog; здесь они дополнительно отмечаются с указанием совместимости.

## Unreleased

### Added

- Спецификация 0.22.0 и ADR 0036 для corrective 7G.4: bufferless typed `FrameKernelIr`, verifier/origin/resource contracts, safe scalar interpreter и отдельный x86-64 Cranelift spike crate с изолированной executable/FFI unsafe boundary. Production Engine/CLI/default и public native/source calls сохраняются; фактическая реализация, backend verdict и post-commit measurements фиксируются после завершения этапа.

- Corrective 7G.3 завершён по спецификации 0.21.0 и ADR 0038: nonempty flat record State, contextual `step(output, next)`, structured/Stereo output, atomic typed group read/write/commit и source `stdlib/filters.ln::biquad_lowpass` реализованы. Добавлены independent naive/RBJ oracles, malformed protocol/generated/resource/error/reset/Engine/CLI coverage и zero-allocation acceptance. Debug/release all-targets — по **6 library unit + 11 allocation + 515 остальных integration = 532**, 0 failed/ignored. Benchmark имеет 13/13 parity; source RBJ остаётся explicit candidate, native canonical path сохранён. A/A noise выше 5% не позволяет принять same-source performance baseline. Следующий этап — только 7G.4.

- Спецификация 0.21.0 и ADR 0038 для corrective 7G.3: nonempty flat record State, terminal `step(output, next)` с structured output, atomic group read/write/commit и source RBJ candidate. ADR 0033 заменён; native RBJ/public calls сохраняются. Production-реализация, фактические проверки и measurements фиксируются отдельно после завершения этапа.

- Corrective 7G.2 завершён по спецификации 0.20.0 и ADR 0035/0037: экспериментальный `FusedBlock`, fused transform/verifier/reuse branches и nested executor удалены; lazy pure regions прошли независимую semantic/verifier/generated приёмку. Исправлены lazy destination/branch type verification, branch-local initialization и nested origin count. Typed primitives, source algorithms, numeric semantics и public native/source compatibility сохранены. Debug/release all-targets — по **5 library unit + 10 allocation + 496 остальных integration = 511**, 0 failed/ignored; doctest/rustdoc/static зелёные. Benchmark выводит absolute timings, median/MAD, environment, source/native, Baseline-vs-None и A/A; 12/12 parity прошли, но только 10/24 A/A comparisons уложились во все 5% diagnostic thresholds, поэтому accepted performance baseline не заявлен. Roadmap перед 8A разделён на завершённый 7G.2 cleanup, 7G.3 atomic record feedback/source RBJ, 7G.4 bufferless `FrameKernelIr`/backend spike, 7G.5 production execution/canonical source и 7G.6 native deletion/explicit-import break. Следующий этап — только 7G.3.

- Corrective 7G.1 остановлен для аудита: lazy pure regions и verified fused blocks реализованы как эксперимент, migration tests проходят, но 5% performance gate не достигнут. Незавершённый record feedback удалён, RBJ и native deletion не реализованы. Подход, performance evidence, проблемы и вопросы для аудита находятся в `docs/development/stages/stage-07g1-source-execution-and-native-removal.md`.

- Спецификация 0.19.0 и ADR 0032–0034 для corrective 7G.1: lazy pure regions, verified fused blocks, typed optimizer, flat record feedback с atomic group commit и source-only explicit-import breaking change. Deletion algorithm-specific builtins выполняется только после functional/performance acceptance; фактические результаты фиксируются отдельно.

- Production-реализация 7G по ADR 0030/0031: typed `Sig64`/`U64`/`Bool`, conversions/math/select, phase, generalized feedback, verified register banks и preallocated VM. Добавлены source oscillator/pan/one-pole/SplitMix64 alternatives и native mirrors. `gain` принят canonical; остальные algorithms retained native по 5% timing budget, RBJ deferred по atomic multi-state. Native deletion не выполнялся. Добавлены 16 migration integration tests, один real CLI, один allocation test и 21-repetition release benchmark. Debug и release — **489 integration + 11 allocation tests (500 total)**, 0 failed/ignored. Этап 7G завершён 2026-12-12; следующий — 8A.

- Спецификация 0.18.0 и ADR 0030/0031 для максимального 7G: typed `Sig64`/`U64`/`Bool`, conversions/math/compare/select, phase и generalized feedback, module-per-family source/native migration, independent acceptance и measured canonical decisions. Подготовительная задача добавляет mechanical scaffold, native mixing mirror, tests/fixtures и release benchmark. Production slices и native deletion этой записью не объявляются; удаление требует отдельного подтверждения и compatibility задачи.

- Production-реализация 7F по ADR 0029: default `Baseline` и явный `OptimizationLevel::None` oracle, finite scalar folding/hoisting, deterministic pure CSE/compaction, constant-rate scalar forwarding/lift elimination и checked audio-register lifetime reuse. Optimized/unoptimized samples/PCM и source diagnostics сохраняют bitwise/exact contract. Добавлены 14 integration tests, три fixtures и six-mode release benchmark. Debug и release проходят по **467 integration + 9 allocation tests (476 total)**, 0 failed/ignored. Этап 7F завершён 2026-12-12; следующий — 7G.

- Спецификация 0.17.0 и ADR 0029 для 7F: configured `OptimizationLevel::{None, Baseline}` с `Baseline` по умолчанию, finite scalar folding/compile-time hoisting, pure CSE и safe compaction, minimal constant-rate analysis, scalar forwarding/lift elimination и checked audio-buffer lifetime reuse. Optimized/unoptimized samples, PCM и source diagnostics должны совпадать bitwise/exact; eager roots и fresh state сохраняются. Production-приёмка фиксируется отдельно после фактического выполнения.

- Production-реализация 7E по ADR 0028: pinned CPAL 0.18.2/Ctrl+C 3.5.4, Arc-backed `OwnedEngine`, общий bounded realtime callback, exact f32/rate/channel negotiation и continuous `linen play` до Ctrl+C. Fake-device/offline parity, reset/independent instances, fail-stop `E4001`, host `E4006`, xrun/fatal reporting и pause/drop cleanup реализованы. Добавлены 9 realtime + 4 CLI integration tests и 1 allocation test. Debug и release проходят по **453 integration + 9 allocation tests (462 total)**, 0 failed/ignored. Audible RT-01 подтверждён пользователем на Linux/ALSA; release callback benchmark и его working-tree limitation записаны в stage report. Этап 7E завершён 2026-12-12; следующий — 7F.

- Спецификация 0.16.0 и ADR 0028 для 7E: pinned CPAL 0.18.2/Ctrl+C 3.5.4, Arc-backed `OwnedEngine`, общий bounded realtime callback, exact f32/rate/channel negotiation, continuous `linen play` до Ctrl+C, fail-stop/xrun/error/cleanup/report contracts и `E4006`. Pre-7E spike воспроизвёл borrowing `E0521` и подтвердил фактические CPAL bounds/device/drop; production и полная приёмка записываются отдельно после фактического выполнения.

- Production-реализация 7D по ADR 0027: opaque `ExecutableProgram`, `EngineConfig`, borrowing preallocated `Engine`, single/module/provider executable compile и explicit `render_offline` работают через общий VM path. Canonical `linen render` и полностью совместимый `run` сохраняют WAV/diagnostics/atomic output; legacy `render` также использует Engine. Добавлены 10 Engine, 3 CLI, 1 reference PCM и 1 generated property test, а также separate compile/create/render allocation test. Debug и release проходят по **431 integration + 8 allocation tests (439 total)**, 0 failed/ignored. Этап 7D завершён 2026-12-11; следующий — 7E.

- Спецификация 0.15.0 и ADR 0027 для 7D: opaque `ExecutableProgram`, borrowing preallocated `Engine`, `EngineConfig` с compile-time sample-rate binding и creation-time match check, explicit offline Engine host и canonical `linen render`. Существующий `run` сохраняется как полностью совместимый alias без warning; низкоуровневые `CompiledProgram`/VM APIs остаются нестабильными test/compatibility seams. Production-приёмка записана отдельной записью выше после полного debug/release DoD.

- Production-реализация corrective 7C.1 по ADR 0026: root-relative `stdlib/**` работает из entry и nested modules, embedded canonical CLI provider устраняет обязательные local stdlib copies. Byte-identical canonical regular files допустимы; differing/local unknown conflicts получают `E2204`, unknown paths без conflict — `E2201`. Добавлены три module и три CLI regressions. Debug и release проходят по **416 integration + 7 allocation tests (423 total)**, 0 failed/ignored. Corrective 7C.1 завершён 2026-12-11; следующий — 7D.

- Спецификация 0.14.0 и ADR 0026 для corrective 7C.1: root-relative `stdlib/**`, embedded canonical CLI provider и `E2204` при local reserved-namespace conflict. Explicit imports и in-memory supplied sources сохраняются; local stdlib override устранён. Production-приёмка записана отдельной записью выше.

- Production-реализация 7C по ADR 0024/0025: приняты `f64` phase/fused oscillator-PM и `core-portable`, добавлены полный DSP inventory и `stdlib/mixing.ln` с явно импортируемыми dual `gain`/`mix`. Source-order builtin shadowing реализован в `src/sema/check.rs`; native builtins сохранены. Добавлены 12 stdlib tests с exact/nonfinite `gain` и stateful sharing/fresh-state coverage, один real CLI с точным analytic PCM и один allocation test. Debug и release проходят по **410 integration + 7 allocation tests (417 total)**, 0 failed/ignored. Этап 7C завершён 2026-12-11; следующий — 7D.

- Спецификация 0.13.0 и ADR 0024/0025 для 7C: `f64` phase/fused oscillator-PM и `core-portable` numeric profile, полный DSP inventory, Kernel/source/native/host boundaries, `stdlib/mixing.ln` с dual `gain`/`mix`, explicit import/Core versioning и source-order builtin shadowing. Native builtins сохраняются до measured 7G acceptance; фактическая production/source приёмка записана отдельной записью выше.

- Production-реализация 7B по ADR 0023: nominal records/variants, `export type`, exact-field constructors/patterns, exhaustive selected-only `match`, bounded pattern-matrix analysis, structured evaluator и erased `GraphValue` lowering с ordered eager roots. Structured CLI/WAV и ordinary Operator/Algorithm Stack/Parallel fixture работают. Все семь sema/lowering заглушек удалены, parser stubs отсутствуют. Debug и release проходят по **395 integration + 6 allocation tests (401 total)**, 0 failed/ignored. Этап 7B завершён 2026-12-11; следующий — 7C.

- Подготовительный test-facing каркас 7B: syntax/Typed AST representations, nominal TypeId/VariantId/FieldId и storage, `TokenKind::Pipe`, `E2300`–`E2306`, PatternLimits/config plumbing, 29 structured tests, один real CLI test, шесть fixtures и independent Stack/Parallel reference. Оставлены ровно десять документированных заглушек. Aggregate — **378 integration + 5 allocation = 383: 357 passed, 26 expected failed, 0 ignored**. Все 353 прежних tests проходят. Это не production-завершение 7B.

- Спецификация 0.12.0 и ADR 0023 для 7B: nominal records/variants, PascalCase constructors, exact-field nested patterns, module `export type`, exhaustive selected-only graph-construction `match`, erased `GraphValue`, ordered eager leaf roots, `PatternLimits` и diagnostics `E2300`–`E2306`. Подготовительный scaffold/tests не является production-реализацией или завершением этапа; фактические результаты фиксируются отдельно.

- Production-реализация 7A по ADR 0022: namespace imports/exports, canonical importer-relative paths, deterministic source-provider loading, cross-module resolved IDs/origins, first-use module evaluation и aggregate source/token/AST/module budgets. CLI `check`/`run` загружает dependencies через explicit filesystem provider с source/host error separation и atomic WAV. Все четыре заглушки удалены. Debug и release проходят по **348 integration + 5 allocation tests (353 total)**, 0 failed/ignored. Этап 7A завершён 2026-12-10; следующий — 7B.

- Production-реализация 6H по ADR 0021: structural height для binary/pipeline с `E1102`, source/token/non-delay VM budgets с `E1002`/`E1104`/`E4005`, poisoned-until-reset VM, thread-isolated allocation controls, buffered PCM16 с explicit flush и release checks в CI. Debug и release проходят по 316 integration + 5 allocation tests (321 total), allocation modes — 35/35 запусков. WAV hash сохранён; фактические before/after и VM-only measurements записаны в stage report.

- Спецификация 0.10.0 и ADR 0021 для 6H: фактическая structural depth с `E1102`, source/token/non-delay VM budgets с `E1002`/`E1104`/`E4005`, poisoned VM/reset, thread-isolated allocation harness и buffered PCM16/flush contracts. На момент этой записи production-приёмка 6H ещё не заявлена; фактические результаты фиксируются отдельно.

- Production-реализация этапа 6: `one_pole_lowpass`, RBJ `biquad_lowpass`, static-seconds `delay` с checked total memory budget и `feedback` со встроенной односемпловой задержкой работают через source → Typed AST → IR → bytecode → VM → WAV. Все девять заглушек удалены. Финальный aggregate — 297 integration + 3 allocation tests, 300 passed, 0 failed, 0 ignored; общий набор и реальные CLI check/run/WAV/atomic/repeated-process сценарии проходят. Этап 6 завершён 2026-12-04.

- Подготовительный test-facing каркас этапа 6: descriptors, AST/Typed AST/IR/bytecode/VM/DSP representations, delay config/budget plumbing, feedback read/write, independent filters/delay/feedback reference и fixed-seed generators. Добавлены 30 integration tests, один allocation test и шесть fixtures. Оставлены ровно девять документированные заглушки. Aggregate — 284 integration + 3 allocation tests: 265 integration + 2 allocation passed, 20 ожидаемых failed только на заглушках, 0 ignored. Все 254 прежних integration + 2 allocation tests проходят. Это не production-завершение этапа 6.

- Спецификация 0.8.0 и ADR 0008/0017 для этапа 6: `one_pole_lowpass`, RBJ `biquad_lowpass`, static-seconds `delay` с checked memory budget и `feedback` со встроенной односемпловой задержкой. Добавлены `E2108`/`E4004`, `RuntimeCapability::Delay` и fail-fast state-protection contracts. Подготовительный scaffold/tests и production-алгоритмы записываются отдельно; этап не считается завершённым по одной спецификации.

- Production-реализация 5D: `saw_polyblep`/`square_polyblep` работают через lowering, IR, bytecode, VM и WAV по точным формулам ADR 0016 без изменения naive-осцилляторов. Все три подготовительные заглушки удалены; добавлен regression для shifted-phase rounding. Финальный aggregate — 254 integration + 2 allocation tests, 256 passed, 0 failed, 0 ignored; общий набор и реальные CLI check/run/WAV/atomic/repeated-process сценарии проходят. Подэтап 5D завершён.

- Подготовительный test-facing каркас 5D: два новых builtin/IR/bytecode/VM representations, descriptors, mechanical codegen/verifier/state plumbing, independent PolyBLEP reference/generator, 15 tests и три fixtures. Оставлены ровно три документированные заглушки для ручного lowering/DSP. Все 239 прежних integration tests и прежний allocation scenario проходят; aggregate — 253 integration + 2 allocation tests, 244 passed, 11 ожидаемых failed, 0 ignored. Это не production-завершение 5D.

- Спецификация 0.7.0 и ADR 0016 для корректирующего подэтапа 5D: отдельные `saw_polyblep`/`square_polyblep`, точный 2-point PolyBLEP, явные zero/above-Nyquist branches, numeric/spectral acceptance и граница будущей stdlib. Production-алгоритм ещё не реализован; завершение будет записано отдельно после полного DoD.

- Production-реализация этапа 5: naive `phasor`/`saw`/`square`/`triangle`, descriptor-driven `gain`/`mix`, `Stereo`/`stereo`/`pan`, interleaved VM/PCM16 и explicit-seed SplitMix64 `noise`. Все временные заглушки удалены; 239 integration tests и allocation harness проходят, полный набор и реальные CLI mono/stereo/noise/atomic-error сценарии проверены. Anti-aliasing остаётся отдельным подэтапом.

- Спецификация 0.6.0 и ADR 0013/0014/0015 для этапа 5: точные naive phase waveforms, `gain`/linear `mix`, явный `Stereo`, equal-power `pan`, interleaved frame-based VM/WAV output и explicit-seed SplitMix64 `noise` со stable `RandomStreamId`. Добавлены `E2107`, stage/task documents и полный DoD. На момент этой спецификационной записи production-этап ещё не был завершён; финальная реализация и приёмка добавлены отдельной записью выше.

- Подготовительный test-facing каркас этапа 5: contextual `Stereo`, десять descriptors, phase/stereo/noise representations, `RandomStreamId`/`OutputLayout`, structural codegen/verifiers, typed VM states, interleaved VM/WAV, independent reference/generators и восемь документированных временных заглушек. Добавлены 28 integration tests и девять fixtures; все 208 прежних tests и allocation harness проходят. На момент подготовительной записи aggregate составлял 236 integration + 1 allocation test: 225 passed, 12 ожидаемых failed на заглушках, 0 ignored. Ручной stereo VM/WAV path и zero-allocation harness были проверены до последующей production-приёмки.

- Production-реализация этапа 4: function/block/parser semantics, resolved IDs/scopes, Typed AST, graph-construction inlining, eager roots, sharing/fresh state, per-call Float evaluator, call origins и expansion limits. Все 208 integration tests и полный набор проходят; временные заглушки удалены.

- Спецификация 0.5.0 и ADR 0007 для этапа 4: lexical `FunctionId`/`BindingId`, functions/blocks/pipeline, one-time eager args/locals, sharing/fresh state, extended roots, per-call Float diagnostics, inner-to-outer call origins и `FunctionLimits` с новым `E2106`. Добавлены stage/task documents. На момент подготовительной фазы production-функции ещё не работали; финальная реализация и приёмка добавлены отдельной записью.
- Подготовительный test-facing каркас этапа 4: syntax/Typed representations, `FunctionId`, `FunctionLimits`, call origins/verifiers/renderer plumbing, восемь явных временных заглушек, independent function/block reference и fixed-seed generator. Добавлены 28 integration tests и девять fixtures. Общий corpus — 208 tests: 182 passed, 26 ожидаемых failed на parser stubs, 0 ignored; все 180 прежних tests проходят.

- Production path этапа 3 переведён на verified IR/bytecode и блочную VM: renderer использует один preallocated scratch buffer, variable blocks и source mapping через debug origins. Naive production interpreter удалён после three-way parity; reference остаётся независимым oracle. Structured VM creation/runtime errors получают CLI exit `3`, missing origin обрабатывается явно.
- Allocation-counting integration test с разрешённым test-only `GlobalAlloc` подтверждает 0 heap allocations в steady-state `render_into` и `reset`. Production library/binary сохраняют `#![forbid(unsafe_code)]`; новых dependencies нет. Финальный corpus содержит 180 integration tests, все проходят.
- Спецификация 0.4.0 для этапа 3: canonical typed DAG, evaluation roots всех top-level bindings, sharing/NodeOrigin, IR/bytecode verification, capability/resource models, typed registers/StateId/output, debug stripping, block VM/reset/errors и renderer migration. Добавлены ADR 0004/0005 и stage/task documents.
- Подготовительный test-facing каркас этапа 3: IR/bytecode/VM representations, descriptors, configs, structured compile/VM errors, facade `create_vm` и ровно семь явных временных заглушек. Добавлены 52 integration tests в `ir_verify`, `bytecode_verify`, `vm`, `differential`, `properties`, `compatibility`, три fixtures и fixed-seed generator. Все 173 tests компилируются; 99 passed, 74 ожидаемых failed до production-реализации, 0 ignored.
- Production-реализация этапа 2: resolver и детерминированные `BindingId`/`BuiltinId`, session-owned `SymbolStorage`, `Float`/`Sig`, Typed AST с явными lifts, descriptor-driven `sine`, checked compile-time arithmetic и duration/sample/RIFF validation.
- Наивный посемпловый interpreter, независимое resettable состояние `sine`, runtime NaN/Inf diagnostics с structured sample index и потоковый mono PCM16 WAV-writer через `Write`.
- Команда `run` с `--output`, `--sample-rate`, `--block-size`, `--max-seconds` и `--force`; temporary file создаётся в output directory и публикуется только после полного успеха. Semantic `check` выполняет name/type/duration checks с sample rate 48 000 Гц.
- Regression fixtures и tests для повторной компиляции в одной `CompileSession` и broken-symlink output. Финальный набор содержит 121 integration test: `audio` 9, `cli` 24, `diagnostics` 8, `lexer` 14, `parser` 23, `reference` 3, `sema` 20, `source` 14, `wav` 6.
- Спецификация 0.3.0 для этапа 2: явный Typed AST/lift, плоские `BindingId`/`BuiltinId`, semantic diagnostic spans/order, structured `sample_index`, новые `E2105`/`E4003`, duration/RIFF overflow и protective render limit. Добавлены ADR 0003, 0006 и 0009, stage/task documents; на момент этой подготовительной записи production-этап ещё не был завершён.
- Подготовительный каркас этапа 2: Typed AST, `BindingId`/`BuiltinId`, `SymbolStorage`, descriptor `sine`, `RenderConfig`, compile outcomes, CLI argument/atomic host boilerplate и семь явно документированных временных entry-point заглушек. Добавлены sema/audio/WAV/CLI/reference tests, 11 fixtures и независимый test-support reference. На момент подготовительной приёмки все 116 integration tests компилировались; 77 passed, 39 ожидаемых failed, ignored tests не было.
- Спецификация 0.2.0 и документ подготовки к модульной/пакетной экосистеме: source libraries, instruments, presets, device packages, capabilities, resources и compatibility rules.
- Спецификация корректирующего этапа 1A и ADR 0012 о `SourceMap`, `SourceSpan` и `CompileSession`.
- Реализация 1A: `SourceId`, `SourceFile`, `SourceMap`, `SourceSpan` и line index в базовом `source` module.
- Source-aware tokens, AST, diagnostics и renderer с typed `DiagnosticRenderError` для unknown IDs, reversed/out-of-bounds offsets и non-UTF-8 boundaries.
- `CompileSession`, `CompileConfig`, `SessionError` и `CheckOutcome`, сохраняющий `SourceMap` вместе с `Result<Program, Diagnostic>`.
- Synthetic multi-source, boundary, mixed-token, in-process и cross-process determinism tests; fixtures для четырёх reserved words и identifier boundaries.
- Минимальный Rust package с library и binary, зафиксированный toolchain и `Cargo.lock`.
- Структурированные `Span`, `Diagnostic`, `DiagnosticLabel`, `Severity` и начальные коды ошибок из спецификации.
- Integration tests diagnostics и инфраструктурного CLI, doctest публичного API.
- Настройки rustfmt, clippy и GitHub Actions CI.
- Spec-driven workflow, шаблон задачи, документ этапа 0 и ADR 0001–0002.
- Правила для ИИ-агентов, README, CONTRIBUTING и базовые файлы GitHub-репозитория.
- Лицензия MIT.
- Спецификация 0.1.1: уточнены границы этапа 1, malformed literals, primary spans, Unicode line/column, fail-fast order и parser limits; добавлены `E1102` и `E1103`.
- Документ этапа 1, задача на подготовительный каркас и ADR 0011.
- Ручные lexer/parser, tokens/AST, `ParserConfig`, source diagnostics и рабочая команда `check` для этапа 1.
- Fixtures и независимые lexer/parser/diagnostics/CLI contract tests.

- Подготовительная спецификация 0.11.0 и ADR 0022 для 7A: namespace-only imports/exports, importer-relative canonical paths, builtin-only prelude, first-use module evaluation, deterministic loading и aggregate budgets. Подготавливаются mechanical scaffold и independent contract tests с четырьмя документированными заглушками; production 7A не реализован и этап не завершён.

- Подготовительный test-facing каркас 7A: ModulePath/SourceSet/Graph и AST/Typed AST representations, quoted-path/dot lexing, семь diagnostic codes, aggregate config/outcome plumbing, 23 integration tests и три fixture files. Module suite — 6 passed, 17 expected failed только на parser/loader stubs; aggregate — 339 integration + 5 allocation tests, 327 passed, 17 expected failed, 0 ignored. Все 316 прежних integration + 5 allocation tests проходят. Это не production-завершение 7A.

### Fixed

- Post-review pre-7E corrective по `SPEC.md` 0.15.1: partially-known nested match сохраняет известные constructor/field constraints и исключает только доказанный `Mismatch` при argument-dependent evaluation. Ложный `E2107` из невозможной внешней arm устранён; reachable и source-independent ошибки сохраняются. Добавлены regression fixture и PCM/state/deep/binding/diagnostic tests.
- Post-review 7A: новая canonical dependency проверяет module count затем depth до `provider.read_module`. Over-budget missing/provider cases получают `E1105`/`E1106` на import literal без provider I/O или source-budget consumption; ordinary missing/I/O, cached repeated/diamond/cycle и entry behavior сохраняются. Добавлены recording-provider regressions и minimal missing-entry fixture.
- Документационная отчётность 7D исправлена dated erratum: audited HEAD `95fdb031ecc88b5ed7ace1e15581d846df038a9f` фактически прошёл **432 integration + 8 allocation = 440** в debug; 7D добавил четыре CLI tests вместо посчитанных трёх. Исходные acceptance records сохранены. После двух post-review fixes debug и release проходят по **440 integration + 8 allocation = 448**, 0 failed/ignored.

- Этап 7A: direct call теперь заряжает ровно один AST node после разбора аргументов, а preliminary callee identifier не расходует budget. Добавлены `fixtures/regression/stage-07a-direct-call-node-budget.ln`, exact/over checks и primary-span regression; существующие defaults и прежние programs сохраняются.

- Release verification 6H выявила потерю pointer identity у `BUILTINS`, объявленных `const` и материализованных в разных release paths. Таблица стала immutable `static`; исходный pointer-identity assertion не ослаблен и проходит в debug/release.

- Этап 6 после review: checked `f32` conversion для `feedback` initial выполняется до проверки тела для literal, computed/local и function-produced values; parameter-dependent values сохраняют per-call primary/call spans. Structural bytecode verifier дополнительно отклоняет per-delay и суммарное `frames × 4` overflow через `DelayBufferSizeOverflow`. Добавлены regression fixture и ручные corruption vectors.

- Этап 5 после review: IR lowering и verifier используют согласованную оценку compile-time Float seed, поэтому `noise(-0)`, арифметические и per-call computed seeds больше не приводят к внутренней `InvalidNoiseSeed`. Добавлен regression fixture и посемпловая сверка с reference.
- `MakeStereo` атомарно читает оба источника до записи destinations, а bytecode verifier отклоняет одинаковые left/right destinations у `MakeStereo`/`Pan` через `DuplicateStereoDestination`. Cross-alias regression больше не подменяет правый канал левым.

- Block VM выполняет instructions в Vec order для каждого sample, а nonfinite output возвращается как structured VM error на `SetOutput`. Первый runtime diagnostic, его span и sample index снова совпадают с посемпловым reference при всех block sizes, включая конкурирующие errors в разных bindings.
- Structural bytecode verifier не выделяет память пропорционально объявленным register/state counts. `Vm::new` проверяет arithmetic overflow и Vec capacity limits до verifier/runtime allocations и возвращает `SizeOverflow` вместо capacity-overflow panic.
- `SetOutput` получает отдельный origin полного out value, включая aliases; frequency origin `Sine` сохранён для `E4001`. Добавлены regression fixtures/tests и exact-span проверка.
- Повторная semantic compilation в одной `CompileSession` начинается с пустого `SymbolStorage`: `BindingId` снова выдаются от нуля, результат и storage не зависят от предыдущих компиляций.
- Atomic publish без `--force` использует создание hard link на завершённый temporary file вместо небезопасного безусловного rename. Broken symlinks и файлы, появившиеся после предварительной проверки, не перезаписываются.
- Diagnostics получили конкретные имена, types, arity, sample rate и limits вместо повторяющихся generic messages. Renderer выводит secondary source locations и notes; E1102 и пояснения E2004 исправлены, E4000 показывает invalid numeric value.
- Primary spans `E1101`/`E1103` и primary/secondary spans `E2003` приведены к контракту спецификации; добавлены regression-тесты.
- Diagnostic renderer подписывает primary caret текстом primary label, а не secondary label.
- Поля `Span` снова приватны, поэтому диапазон нельзя создать в обход проверки `Span::new`; на этапе 1A этот инвариант перенесён в `SourceSpan::new`.
- CLI больше не включает absolute/canonical parent path в source diagnostic: используется display-safe logical `file_name`; файловая `E5000` сохраняет фактический путь.
- Parser детерминированно возвращает `E1100` на первом token с чужим SourceId и не объединяет spans разных источников.

### Changed

- `SPEC.md` 0.15.1 и current-state docs отделяют завершённую 6H implementation от открытого commit-bound benchmark evidence в Core 0.1 RC. До production 7E добавлена отдельная [`backend/ownership spike-задача`](docs/development/tasks/pre-7e-backend-ownership-spike.md) с compiling/fake-callback evidence и go/no-go; backend dependency, `play` и realtime host этой записью не реализуются.

- Документационный pivot и миграция roadmap к `SPEC.md` 0.9.0: Linen остаётся универсальным проверяемым DSP Core, а Explainable FM становится первым product scenario. Добавлены `docs/explainable-fm.md`, direction ADR 0018–0020 и current corrective stage 6H. Roadmap до Core 0.1.0 теперь — 6H → 7A–7G → 8A–8D → 9A–9C; minimal modules/source stdlib, `ExecutableProgram`/`Engine`, один minimal realtime backend и baseline optimizer входят в 0.1, а MIDI/GUI/standalone/VST3/hardware остаются после него. Production behavior, языковая реализация, текущие CLI/diagnostics/WAV, tests, dependencies и toolchain не изменены; нового implementation break нет.

- `check` теперь выполняет предусмотренные спецификацией 0.3.0 name/type/duration checks. Программы, которые на этапе 1 проходили только syntax checks, теперь отклоняются при semantic errors.
- Человекочитаемые diagnostic messages стали предметными и не дублируют primary labels. Коды, `SourceId`, primary/secondary spans, fail-fast order и structured sample index не изменены; точное оформление текста остаётся нестабильным контрактом.
- Внутренний Rust API мигрирован с однофайлового `Span` на `SourceSpan`; lexer/parser получают SourceId, renderer — SourceMap, простой `check` возвращает владеющий источниками `CheckOutcome`.
- Спецификация 0.2.1 после ревью явно ограничивает `SourceId` создавшей его `SourceMap` или её идентичной копией. Независимые карты могут выдавать равные индексы; `UnknownSource` означает отсутствующий в карте индекс, а не обнаруженный foreign same-index ID. Глобальный provenance и mutable ID generator не добавляются.
- `export`, `package`, `from` и `as` теперь фактически зарезервированы в lexer и отклоняются parser как `E1100` на месте identifier. Prefix/case variants остаются identifiers; module/package grammar не добавлена.
- Спецификация 0.2.0 требует Source identity через tokens/AST/Typed AST/IR, явное владение sources/config, resolved IDs, builtin descriptors, `NodeOrigin`, детерминированный output и разделение language/VM/package versions.
- Правила разработки дополнены корректирующими stage documents для новых требований к завершённым этапам и проверками source/determinism/capability инвариантов.

### Completed

- Этап 7F завершён 2026-12-12 по спецификации 0.17.0 и ADR 0029. Default baseline optimizer, unoptimized oracle, folding/CSE/compaction/lift/register-reuse passes, bitwise differential/generated corpus, nonfinite/origin/resource/allocation checks и release benchmarks приняты. Debug/release по **467 integration + 9 allocation tests (476 total)**, 0 failed/ignored. Следующий этап — 7G.

- Этап 7E завершён 2026-12-12 по спецификации 0.16.0 и ADR 0028. Backend/ownership spike дал go; OwnedEngine, CPAL realtime callback/host и `play` до Ctrl+C реализованы. Fake/offline parity, repeated allocations, source errors, xrun/fatal cleanup, audible RT-01 и callback benchmark приняты. Debug/release по **453 integration + 9 allocation tests (462 total)**, 0 failed/ignored. Следующий этап — 7F.

- Post-review pre-7E corrective завершён 2026-12-12 по спецификации 0.15.1. Исправлены partially-known nested match и provider/budget ordering; добавлены восемь integration regressions и две minimal fixtures. Debug/release по **440 integration + 8 allocation tests (448 total)**, 0 failed/ignored. Production 7E предшествует отдельная backend/ownership spike-задача.

- Этап 7D завершён 2026-12-11 по спецификации 0.15.0 и ADR 0027. `ExecutableProgram`/`Engine`, offline host, canonical `render` и совместимый `run` реализованы; independent reference, partitions/reset, config/resources, real CLI и separate allocations проверены. Debug/release по **431 integration + 8 allocation tests (439 total)**, 0 failed/ignored. Следующий этап — 7E.

- Corrective 7C.1 завершён 2026-12-11 по спецификации 0.14.0 и ADR 0026. Root-relative stdlib и embedded canonical CLI provider работают из arbitrary entry roots; identical/differing/conflicting source cases и `E2204` проверены. Debug/release по **416 integration + 7 allocation tests (423 total)**, 0 failed/ignored. Следующий этап — 7D.

- Этап 7C завершён 2026-12-11 по спецификации 0.13.0 и ADR 0024/0025. Приняты numeric/phase и Kernel/stdlib decisions, полный inventory и initial stdlib policy; `stdlib/mixing.ln` и source-order shadowing работают. Debug/release по **410 integration + 7 allocation tests (417 total)**, 0 failed/ignored. Следующий этап — 7D.

- Этап 7B завершён 2026-12-11 по спецификации 0.12.0 и ADR 0023. Nominal records/variants, exhaustive selected-only `match`, bounded pattern analysis, structured evaluator/lowering, module visibility и real CLI/WAV реализованы; все десять временных заглушек удалены. Debug/release по **395 integration + 6 allocation tests (401 total)**, 0 failed/ignored. Следующий этап — 7C.

- Этап 7A завершён 2026-12-10 по спецификации 0.11.0 и ADR 0022. Minimal modules, deterministic loading, cross-file diagnostics/origins, aggregate budgets и real CLI check/run реализованы; все четыре заглушки удалены. Debug/release по 348 integration + 5 allocation tests (353 total), 0 failed/ignored. Этап 7B не начинался.

- Этап 6H завершён 2026-12-04 по спецификации 0.10.0 и ADR 0021. Все 6H.1–6H.5 реализованы; debug/release suites, 35 allocation repetitions, CLI atomic/repeated-process, docs/rustdoc и WAV compatibility проверены. BUF-001 и VM-only benchmarks выполнены на задокументированном окружении. 7A не включён. Windows/macOS CI и полноценный fuzzing остаются отдельными SHOULD-задачами и не заявляются выполненными.

- Этап 6 завершён 2026-12-04 по спецификации 0.8.0 и ADR 0008/0017: one-pole/RBJ lowpass, static delay с total memory budget и feedback реализованы; все девять заглушек удалены, review-дефекты diagnostic order и delay-size overflow исправлены. Все 297 integration + 3 allocation tests (300 total), общий набор и реальные CLI/WAV/atomic/determinism сценарии проходят.

- Этап 5 завершён 2026-11-22 по спецификации 0.6.0: naive oscillators, `gain`/`mix`, `Stereo`/`pan`, interleaved VM/WAV и deterministic noise реализованы; review-дефекты computed seeds и register aliasing исправлены. Все 239 integration tests, allocation harness, общий набор и реальные CLI/atomic/determinism сценарии проходят. Anti-aliasing не входит в этот этап.

- Этап 4 завершён 2026-11-21 по спецификации 0.5.0: функции, lexical scopes, блоки, pipeline, eager roots, sharing/fresh state, call origins, per-call Float diagnostics и expansion limits реализованы. Все 208 integration tests, differential/properties, zero-allocation checks, общий набор и реальные CLI check/run/atomic-error сценарии проходят.

- Этап 3 завершён 2026-11-21 по спецификации 0.4.0: IR/bytecode/block VM, VM renderer, source diagnostics, differential/properties/compatibility, allocation-free steady-state и benchmark baseline проверены. Все 180 integration tests и общий набор проходят.
- Этап 2 завершён 2026-11-20 по спецификации 0.3.0: Typed AST/lifts, `sine`, interpreter, streaming WAV, `run`, regression-исправления и ручная Beep/atomic/determinism приёмка выполнены. Все 121 integration tests и общий проверочный набор проходят.
- Этап 1 завершён по спецификации 0.1.1: lexer, parser, source diagnostics и `check` прошли приёмку.
- Этап 1A завершён по спецификации 0.2.1: SourceMap/SourceSpan, session/facade, source-aware diagnostics, CLI logical names, reserved words и determinism прошли узкие и общие проверки.

### Compatibility

- Спецификация 0.17.0/ADR 0029 добавляет `OptimizationLevel` в нестабильный `CompileConfig` и включает `Baseline` по умолчанию. `None` сохраняет прежний unoptimized artifact path. Прежние valid `.ln` programs сохраняют sample bits, PCM/WAV bytes, diagnostic code/SourceId/spans/label order, первый error frame и poison/reset behavior. Node/instruction/register/state numeric IDs остаются нестабильными; две test assertions теперь проверяют stable error identity вместо hardcoded instruction number, а прежний ADR 0005 layout test явно использует `None`. CLI flags, VM instruction set, DSP formulas и stable serialization не меняются.

- Спецификация 0.16.0/ADR 0028 добавляет `linen play`, Arc-backed OwnedEngine, reference realtime host APIs и `E4006`. Прежние `.ln` programs, diagnostics, samples, WAV bytes и `check`/`render`/`run` behavior сохраняются; help расширен командой play. Borrowing Engine/direct VM APIs остаются, а realtime path разделяет тот же dispatch. Pinned CPAL/Ctrl+C добавлены как host dependencies; stable bytecode, resampling/channel conversion и future-stage APIs не добавлены.

- Спецификация 0.15.0/ADR 0027 добавляет `linen render` и сохраняет `run` как alias с прежними flags, stdout/stderr, diagnostics, exit codes и atomic WAV. Прежние source programs, samples и PCM bytes не меняются; help/usage text расширен новой командой. Нестабильный Rust facade расширен executable/Engine APIs, а низкоуровневые `CompiledProgram`/direct VM tests сохранены. Sample-rate mismatch получает typed error без re-lowering; stable bytecode ABI, realtime backend и future-stage APIs не добавлены.

- Спецификация 0.13.0/ADR 0025 разрешает пользовательские functions с именами builtins и применяет source-order user-before-builtin resolution после declaration. Все прежние valid programs, diagnostics, samples, WAV и CLI сохраняются; меняются только ранее invalid same-name declarations/calls. Native builtins не удалены, duplicate пользовательских names по-прежнему дают `E2000`. ADR 0024 не меняет текущий numeric output и запрещает неявное phase narrowing в будущих implementations.

- Спецификация 0.12.0/ADR 0023 добавляет grammar ранее reserved `type`/`match`. Одиночный `|` теперь лексируется как `TokenKind::Pipe` и вне structured grammar отклоняется parser `E1100`, а не lexer `E1000`; это единственный намеренно изменённый прежний lexical vector. Прежние валидные programs, diagnostics, samples, WAV, CLI flags и `a.b.c` restriction сохраняются. Новые `E2300`–`E2306` не переиспользуют старые codes. Production 7B ещё не заявлен.

- Спецификация 0.11.0/ADR 0022 задаёт module grammar только на новом multi-source path. Прежние валидные однофайловые programs, diagnostics, samples, WAV и CLI flags сохраняются; новые tokens влияют лишь на ранее невалидные inputs. Добавлены `E1003`, `E1105`, `E1106`, `E2200`–`E2203`; старые коды не переиспользованы. Подготовительный scaffold не менял existing CLI; production 7A затем подключил его через explicit host provider и прошёл compatibility/real CLI checks.

- Спецификация 0.10.0 сознательно ограничивает expressions structural height 128 уровнями с `E1102`, включая ранее неучтённые left-deep binary/pipeline chains. После runtime dispatch error нестабильный VM API требует `reset()` перед retry. Programs внутри лимита, WAV bytes, diagnostics, frame indices, CLI flags и fresh-VM rendering сохраняются; новых зависимостей нет.

- Спецификация 0.8.0 добавляет сознательный contract break для пользовательских function declarations `one_pole_lowpass`, `biquad_lowpass` и `delay`: они отклоняются `E2000` как builtin replacements и требуют переименования. Одноимённые value bindings остаются допустимыми. Ранее reserved `feedback` получает grammar; прежние samples, WAV, CLI, block partitions и diagnostic codes/spans не меняются. `E4001` расширяется только на новые защищённые transitions.

- Спецификация 0.7.0 добавляет сознательный contract break только для пользовательских function declarations с именами `saw_polyblep` и `square_polyblep`: они отклоняются `E2000` как builtin replacements. Value bindings с этими именами остаются допустимыми. Существующие naive samples, WAV, diagnostics и другие programs не меняются.

- Сознательный contract break спецификации 0.6.0: пользовательские функции с именами любых builtin descriptors, включая новый `mix`, отклоняются `E2000`. Исторический stage-4 fixture `mix` переименован в `mix_signals` без изменения сигнатуры, IR semantics или audio expected; программы пользователей с таким function declaration требуют переименования.

### Compatibility (прежние этапы)

- Сознательный contract break спецификации 0.2.0 реализован: четыре новых reserved words нельзя использовать как identifiers. Старые fixtures без них сохраняют прежние expected.
- Уточнение 0.2.1 не меняет поведение реализованных `.ln`-программ или diagnostic codes. Оно документирует ограничение нестабильного Rust API: результат и diagnostics нельзя разрешать через независимую `SourceMap`; используйте карту той же session/outcome.
- Миграция `Span` → `SourceSpan` и source-aware API затрагивает только нестабильный внутренний Rust API. Стабильные diagnostic codes, primary byte offsets, fail-fast order и Beep syntax сохранены.
- Включение semantics в `check` является документированным переходом этапа 2, а не ослаблением parser. Тексты diagnostics улучшены без изменения стабильных кодов и byte spans.
- Однофайловый CLI сохраняет streams и exit codes: успешный `check` молчит, source error использует exit `1`, usage/config/UTF-8/file error — exit `2`, internal renderer error — exit `3`. `run` теперь реализован и печатает output report.
- Пользовательские multi-file projects, module/package syntax, `inspect`, stable bytecode ABI, registry и device packages не добавлены. Этап 3 завершён: production IR/bytecode/VM и WAV renderer работают, существующие language/diagnostic/WAV contracts сохранены; benchmark baseline измерен для исправленного sample-major dispatch.
