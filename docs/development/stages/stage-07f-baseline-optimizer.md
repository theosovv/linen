# Этап 7F — Baseline optimizer

- Статус: завершён 2026-12-12 по `SPEC.md` 0.17.0 и ADR 0029. Полный debug/release DoD и отдельный release benchmark выполнены; следующий этап — 7G по отдельной задаче.
- Источник требований: `SPEC.md` 0.17.0 §5.2–§5.8, §5.17, §7, §9 (7F), §10 и §13–14.
- Связанные ADR: `0029`; дополняются `0004`, `0005`, `0007`, `0009`, `0019`, `0021`, `0027`.
- Блокирует: 7G source DSP migration и последующие release stages.

## 1. Контекст

Проверенный unoptimized path сохраняет eager roots, canonical node/instruction order и fresh state. Source stdlib и последующая migration нуждаются в менее затратном исполнении композиций, но оптимизация не должна менять samples, diagnostics или resource safety.

Пользователь явно назначил агенту полную реализацию 7F, все направления §5.17, bitwise parity и `Baseline` по умолчанию. ADR 0029 принят до production changes.

## 2. Ожидаемый результат

- `CompileConfig.optimization` выбирает `None` или `Baseline`; default compile/executable/CLI path оптимизируется.
- Finite scalar folding переносит вычисления в compile time, pure CSE и compaction уменьшают DAG без потери eager/state effects.
- Constant-rate analysis устраняет лишние lifts через существующие scalar operands.
- Lifetime analysis уменьшает audio-register storage без observable aliasing.
- Optimized/unoptimized samples/PCM/diagnostics совпадают bitwise на generated/static corpus, partitions/reset/nonfinite/debug-strip cases.
- Release benchmark отдельно сообщает compile/create/VM-only/end-to-end effects и resource deltas.

## 3. Объём и allowlist

### Production

- `src/api.rs`, `src/lib.rs`: optimization configuration/facade plumbing.
- `src/ir/**`: effects/rate metadata, folding, CSE, compaction и verifier integration.
- `src/bytecode/**`: configurable codegen, lift elimination и checked register reuse.

### Tests, benchmarks и документация

- `tests/**`, `fixtures/**`, `test-support/**`;
- `benches/**`, `Cargo.toml` только для `[[bench]]` без dependencies;
- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`.

Остальные production modules, lockfile, toolchain и CI сохраняются.

## 4. Нецели

- Reassociation, audio constant folding, алгебраические identities с signed-zero/NaN риском.
- General control-rate execution, SIMD/JIT/AOT и изменение sample-major VM.
- Source binding DCE, stateful CSE, probes/events/voices/PM и 7G migration.
- Stable bytecode ABI, package infrastructure, новые CLI flags/dependencies/toolchain.

## 5. Контракты реализации

1. `Pure`, `Checked`, `Stateful`, `StateMutation` классифицируют каждый lowered op; только `Pure` участвует в CSE/compaction.
2. Folding повторяет одну исходную `f64` operation и заменяет её только finite результатом. Audio graph не реассоциируется.
3. CSE сохраняет первый representative/origin и использует deterministic typed keys с bitwise constant identity.
4. Eager roots сохраняют количество/порядок; compaction удаляет только transform-created unreachable pure nodes.
5. Rate analysis распознаёт только explicit Float/lift как `Constant`; другие signals остаются `Audio`.
6. Scalar forwarding выполняет тот же `f64 → f32` cast у consumer. Audio-only consumers получают materialized lift.
7. Register reuse не допускает same-instruction dst/src alias, защищает stereo/output и не меняет state/instructions/origins.
8. Verifier запускается до/после каждого transform; structured internal errors не становятся source diagnostics.
9. Optimized/unoptimized требуют bitwise samples/PCM и exact source diagnostic identity/frame. Внутренние IDs нестабильны.
10. Regression budget до 7G: zero new steady-state allocations, no state/delay/register growth и не более 5% median VM-only/end-to-end regression на representative corpus.

## 6. Порядок реализации

1. [x] Изучены SPEC/ADR, IR/bytecode/VM/Engine и test/allocation infrastructure; baseline зелёный.
2. [x] Приняты ADR 0029, SPEC 0.17.0 и task/stage contracts.
3. [x] Реализованы configured IR passes и unoptimized oracle.
4. [x] Реализованы rate/lift и register allocation slices.
5. [x] Добавлены structural/generated/error/resource tests и fixtures.
6. [x] Выполнены release benchmarks и отбор transforms по measurable benefit.
7. [x] Пройдены полный debug/release DoD и обновлены current-state documents.

## 7. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| §5.17 folding | Finite arithmetic, signed zero, nonfinite result control | Manual f64 operation и exact bits |
| Pure CSE/DCE | Constants/lifts/arithmetic/stereo, root remapping, orphan purity | Explicit canonical nodes/roots/counts |
| Fresh state | Oscillators/noise/filters/delay/feedback и repeated calls | Exact state counts и fixed sequences |
| Checked effects | Pan и конкурирующие runtime errors | Exact diagnostic/frame от None |
| Origins | Primary/inline/module/output labels, debug strip | Source offsets и unoptimized diagnostics |
| Rate/lift | Scalar-capable/audio-only/mixed/output | Manual instructions и scalar VM vectors |
| Buffer reuse | Empty/last-use/same-index/stereo/feedback cases | Verifier и bitwise None samples |
| Generated parity | Все existing generators, required/variable blocks, reset/poison | `OptimizationLevel::None` и independent reference |
| Resources | Nodes/instructions/registers/state/delay/allocation | Explicit formulas и thread-isolated counter |
| Benchmark | stdlib mixing и stateful DSP, compile/create/VM/WAV | External release timing harness |
| Compatibility | Все прежние fixtures/tests/CLI | Старые analytic/PCM/diagnostic contracts |

## 8. Definition of Done

- [x] Все пункты SPEC §5.17 и §9 (7F) реализованы через один configured pipeline.
- [x] Verifier/property/differential/partition/reset/nonfinite/origin suites проходят.
- [x] Все stateful/fresh-call operations классифицированы и не объединяются.
- [x] Benchmarks показывают VM-only/end-to-end/resource effects; regression budget соблюдён.
- [x] Нет placeholders, ignored/flaky tests, новых dependencies или future-stage APIs.
- [x] Полный debug/release/general/static/doctest/rustdoc набор прошёл.
- [x] Старые source/PCM/diagnostic/CLI contracts сохранены; фактические результаты записаны.

## 9. Обязательные команды

```bash
cargo test --test optimizer --locked
cargo test --test compatibility --locked
cargo test --test differential --locked
cargo test --test properties --locked
cargo test --test allocations --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
LINEN_OPTIMIZER_BENCH=1 cargo bench --bench optimizer --locked
git diff --check
```

## 10. Фактические результаты — 2026-12-12

### Production

- `CompileConfig.optimization` предоставляет `OptimizationLevel::{None, Baseline}`; `Baseline` используется по умолчанию во всех configured single/module/executable paths, включая существующий CLI без новых flags. `None` воспроизводит прежний IR/codegen layout.
- `src/ir/optimize.rs` реализует finite `f64` folding/compile-time hoisting, deterministic pure CSE и safe compaction. `NodeOp::optimization_class()` исчерпывающе размечает 22 текущих lowered operations как `Pure`/`Checked`/`Stateful`/`StateMutation`.
- Folding сохраняет signed zero и не создаёт nonfinite constants. CSE использует ordered typed keys с bitwise constant identity и первый representative/origin. Eager root count/order и все stateful/fresh-call states сохраняются.
- `infer_rates` распознаёт только explicit Float/lift как `Constant`. Configured codegen удаляет eligible lifts через `Operand::Scalar`, сохраняя materialization для audio-only consumers/output.
- `src/bytecode/reuse.rs` выполняет deterministic linear-scan audio-register allocation с запретом same-instruction dst/src alias, отдельными stereo destinations и dedicated outputs. Structural verifier проходит до/после reuse; origins не меняются.
- Новые dependencies, VM instructions, source syntax, DSP formulas, Engine/realtime lifecycle и CLI arguments не добавлялись.

### Tests и compatibility

- Добавлены 14 `tests/optimizer.rs` tests и fixtures `stage-07f-optimizer-mixing.ln`, `stage-07f-optimizer-dsp.ln`, `stage-07f-optimizer-nonfinite.ln`.
- Explicit cases покрывают finite/signed-zero/nonfinite folding, all-op effects classification, first-origin/root preservation, pure `Stereo`/arithmetic CSE, negative oscillator/noise/filter/delay/feedback/Pan/fresh-call controls, exact lift/register layout и verifier boundaries.
- Generated corpus включает все существующие arithmetic/function/stage-5/PolyBLEP/stage-6 generators по 16 seeds, mono/stereo, block sizes `1/3/64/128/256`, variable partitions, reset, debug stripping и resource non-growth. Structured single-file и actual imported stdlib graphs также сравниваются с `None` bitwise.
- Source-aware nonfinite frequency/position/filter/delay/feedback/output cases сохраняют полный `Diagnostic`, включая code/SourceId/primary/secondary spans/label order и frame 2, на всех required block sizes. Unused eager binding error и poison/retry/reset сохраняются.
- Два historical assertions больше не фиксируют instruction number как stable identity: unused-binding differential сравнивает error kind/state/frame, а stripped-origin regression сверяет instruction с соответствующим second oscillator. Source diagnostics и sample expected не ослаблены. ADR 0005 structural layout test явно использует `OptimizationLevel::None`.
- Existing allocation scenarios проходят на default optimized path с нулевым steady-state delta. Все прежние real CLI, compatibility, differential, properties и realtime fake-device tests проходят.

### Общая приёмка

- Focused `optimizer`, `compatibility`, `differential`, `properties`, `allocations`: все успешно.
- `cargo test --all-targets --locked` и `cargo test --all-targets --release --locked`: **467 integration + 9 allocation tests = 476**, 0 failed/ignored в каждом profile.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked` (1 passed), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` и `git diff --check` успешны.
- Benchmark target также компилируется в обоих profiles; без `LINEN_OPTIMIZER_BENCH=1` он не выполняет timing work.

### Release benchmark

Environment: CachyOS Linux `7.3.5-2-cachyos` x86_64, AMD Ryzen 9 7945HX, Rust 1.99.1, release profile. База — commit `a22acc290bd6b0341dc0fc386f43e7655a0c9c04` плюс итоговый uncommitted 7F diff; это working-tree, не commit-bound release evidence.

Оба source fixtures объявляют 20 ms (960 frames) при 48 000 Hz. Execution block — 128 frames. Каждая timing series содержит 9 repetitions после warmup; VM-only iteration включает 512 blocks, offline end-to-end включает compile + create + WAV render. Таблица содержит median microseconds. Samples и WAV каждого mode предварительно сравнены с `none` точно.

| Workload/mode | Nodes | Instructions | Scalar regs | Audio regs | States | Compile µs | Create µs | VM µs/128 | End-to-end µs |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| stdlib none | 26 | 27 | 7 | 20 | 2 | 34.432 | 2.375 | 11.442 | 144.855 |
| stdlib fold | 26 | 27 | 7 | 20 | 2 | 41.557 | 2.375 | 11.945 | 147.229 |
| stdlib cse | 18 | 19 | 5 | 14 | 2 | 52.243 | 2.375 | 9.204 | 113.984 |
| stdlib lift | 26 | 20 | 7 | 13 | 2 | 40.370 | 2.374 | 10.111 | 113.985 |
| stdlib reuse | 26 | 27 | 7 | 7 | 2 | 40.369 | 1.188 | 12.068 | 147.230 |
| stdlib baseline | 18 | 14 | 5 | 5 | 2 | 48.681 | 1.188 | 7.643 | 100.924 |
| DSP none | 38 | 39 | 14 | 27 | 6 | 36.807 | 3.562 | 16.971 | 176.913 |
| DSP fold | 36 | 37 | 12 | 27 | 6 | 35.620 | 2.375 | 16.495 | 160.291 |
| DSP cse | 38 | 39 | 14 | 27 | 6 | 37.995 | 2.375 | 16.808 | 175.725 |
| DSP lift | 38 | 30 | 14 | 18 | 6 | 33.246 | 2.375 | 14.468 | 155.541 |
| DSP reuse | 38 | 39 | 14 | 7 | 6 | 34.433 | 2.375 | 17.075 | 180.475 |
| DSP baseline | 36 | 28 | 12 | 6 | 6 | 35.620 | 1.188 | 13.258 | 155.541 |

Полный `Baseline` уменьшил VM-only median на 33.2% для stdlib mixing и 21.9% для DSP; end-to-end — на 30.3% и 12.1% соответственно. Предыдущий повторный прогон дал то же направление улучшения (28.9%/19.6% VM-only и 20.6%/13.9% end-to-end). State/delay resources не выросли, optimized audio registers уменьшились на обоих graphs.

Fold остаётся в Baseline из-за измеримого DSP reduction (38→36 nodes, 39→37 instructions); CSE — из-за stdlib reduction (26→18 nodes) и воспроизводимого улучшения. Lift/reuse дают отдельные instruction/register reductions. Изолированные timings без статической пользы на конкретном workload являются diagnostic data, а не причиной заявить universal improvement; оба полных Baseline результата укладываются в 5% regression budget.

### Найденные дефекты

Дефектов прежних DSP/VM diagnostics не обнаружено. Во время реализации исправлены тестовые предположения о стабильности internal instruction indices и module-only fixture loading. Production fallback, placeholder success и tolerance changes не использовались.

### Оставшиеся ограничения

- Bitwise contract проверен на одинаковом target/compiler/config; кроссплатформенная побитовая идентичность transcendental functions не добавляется.
- Rate slice ограничен explicit Float/lift и не является general control-rate scheduler. Reassociation, audio folding/fusion, SIMD/JIT/AOT не реализованы.
- Benchmark охватывает два representative graphs и указанный working tree/environment. Compile/create microsecond values и отдельные isolated timing regressions не являются universal performance guarantees; Core 0.1 RC сохраняет прежние commit-bound benchmark items.
- 7G native/source migration/canonical switching, events, PM, voices, probes и inspection не входят в этот diff. Следующий production-этап — 7G по отдельной задаче и allowlist.

Все пункты §8 выполнены. Этап 7F завершён.
