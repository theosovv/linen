# Этап 7D — `ExecutableProgram`, `Engine` и offline host

- Статус: завершён 2026-12-11 по `SPEC.md` 0.15.0 и ADR 0027. Полный debug/release DoD выполнен; следующий этап — 7E по отдельной задаче и allowlist.
- Источник требований: `SPEC.md` 0.15.0 §0, §5.1–§5.8.1, §6.1–§6.5, §7, §9 (7D), §10.1–§10.2 и §13–14.
- Связанные ADR: `0027`; дополняются `0005`, `0014`, `0020`, `0021`.
- Базовый corrective 7C.1 завершён; HEAD до изменений прошёл 416 integration + 7 allocation tests, 0 failed/ignored.
- Блокирует: 7E и последующие host stages.

## 1. Контекст

Текущий production path уже имеет verified IR/bytecode, preallocated block VM и streaming WAV, но `render` создаёт VM внутри host loop, а executable representation остаётся публично изменяемым `CompiledProgram`. До realtime 7E необходимо доказать отдельные compile/create/render границы и единый reset/block/error contract.

Пользователь явно назначил агенту полную production-реализацию 7D. Приняты fixed-at-compile sample rate с creation-time match check, новый `src/engine.rs`, canonical `linen render` и полностью совместимый alias `linen run`. Подготовительные заглушки не используются.

## 2. Ожидаемый результат

- Opaque validated `ExecutableProgram` создаётся из single-file, supplied-module и provider-based source sets с owning SourceMap/SymbolStorage outcomes.
- `EngineConfig` проверяется до runtime allocations; sample rate совпадает с executable, block size и protective memory budgets принадлежат созданию Engine.
- Borrowing `Engine<'_>` владеет preallocated VM state, предоставляет `reset`/`render_into`/metadata и сохраняет весь существующий poison/error/layout contract.
- Explicit `render_offline` принимает уже созданный Engine и сохраняет streaming mono/stereo PCM16, source diagnostics, limits и I/O/flush behavior.
- Legacy `CompiledProgram`/`create_vm`/`render` сохраняются как нестабильный низкоуровневый/compatibility API; legacy render также проходит через Engine.
- `linen render` использует compile → create_engine → offline render; `linen run` остаётся alias без warning, а `check` не создаёт Engine.
- Compile, Engine creation и steady-state render allocations измеряются отдельно.

## 3. Объём и allowlist

### Production

- `src/engine.rs`: executable/config/Engine/creation errors и execution delegation.
- `src/api.rs`: executable compile composition и generic owning outcomes.
- `src/render/mod.rs`: offline Engine consumer, diagnostics и compatibility wrapper.
- `src/main.rs`: `render`, совместимый `run`, явный create/render host boundary.
- `src/lib.rs`: module/facade exports.

### Документация и tests

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `tests/**`, `fixtures/**`, `test-support/**` по необходимости.

Другие production files, Cargo manifests/lockfile, dependencies и toolchain не меняются. В частности, VM/DSP/IR/bytecode algorithms и `src/render/wav.rs` сохраняются.

## 4. Нецели

- `play`, audio devices/callbacks, MIDI, VST3, embedded/device profiles и realtime claims.
- Events, voices, ADSR, PM, probes, analysis, inspection и placeholders соответствующих API.
- Optimizer, 7G migration, stable bytecode ABI, serialization/persistence и package/registry infrastructure.
- Sample-rate-independent executable, re-lowering/resampling при Engine creation и новые CLI flags/diagnostic codes.
- Массовое переписывание низкоуровневых tests, удаление/ослабление tests, рост tolerances и ignored tests.

## 5. Контракты реализации

1. `ExecutableProgram` приватно владеет validated `CompiledProgram`; public API предоставляет immutable metadata access и только controlled debug stripping. Unchecked public constructor/mutable bytecode access отсутствуют.
2. Существующие compile APIs продолжают возвращать низкоуровневый `CompiledProgram`. Новые `compile_executable*` APIs используют тот же verified compiler pipeline и owning outcome с `SourceMap`/`SymbolStorage`.
3. `EngineConfig` содержит `sample_rate`, `block_size`, `max_delay_buffer_bytes`, `max_vm_memory_bytes`. Rate фиксируется executable при compile; mismatch — typed source-free config error. Block size MAY отличаться от compile default.
4. Creation порядок: config validation → sample-rate match → source-aware delay budget → structural/size/VM memory checks → allocations. Compile-time и creation-time delay limits оба обязательны.
5. `Engine` заимствует executable artifacts и VM bytecode. Multiple Engines не разделяют state; steady-state не выполняет allocation/I/O. `EngineRuntimeError` сохраняет `VmRuntimeError` representation.
6. Mono/stereo layout, frame-based maximum block, empty/pre-dispatch behavior, poisoned retry, reset и absolute indices делегируются одной VM без второго DSP path. Engine является непрерывным stream; declared `render` frames ограничивает offline host, а не automatic Engine end-of-stream.
7. `render_offline(&mut Engine, writer, max_output_seconds)` не компилирует и не создаёт Engine. Он сохраняет checked duration/RIFF, один scratch block, buffered PCM16, explicit flush и retained-origin diagnostics.
8. Legacy `render(&CompiledProgram, writer)` создаёт Engine из сохранённого `RenderConfig` и вызывает общий offline loop; его observable WAV/diagnostics/errors сохраняются.
9. CLI `render` и `run` разделяют parser/host implementation и output contract. `run` не печатает warning. `check` использует 48 000 Hz и не применяет protective output/delay/VM creation limits.
10. Никакие event/voice/probe fields или generic future target/capability frameworks не добавляются.

## 6. Порядок реализации

1. [x] Изучены SPEC, direction/detailed ADR, facade, VM, renderer, CLI, tests и allocation harness.
2. [x] Согласованы полный production scope, sample-rate/config/CLI decisions и allowlist, включая `src/main.rs` и `src/engine.rs`.
3. [x] Зафиксированы ADR 0027 и task contract; SPEC 0.15.0/stage/changelog обновляются до кода.
4. [x] Реализованы executable/Engine и compile facade; focused execution/config tests пройдены.
5. [x] Offline renderer и CLI переведены; reference/WAV/CLI/atomic/determinism scenarios пройдены.
6. [x] Добавлены separate allocation measurements и полный compatibility/differential/properties coverage.
7. [x] Debug/release/static/doctest/rustdoc DoD выполнен; current status и фактические результаты обновлены.

## 7. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| Executable ownership | Single/module/provider compile, immutable reads, controlled strip | Existing IR/bytecode/origin verifiers и structural equality |
| Creation config | Rate match/mismatch, 7999/384001, zero/nonzero block, block override | Explicit `VmConfigError`/`EngineCreateError` variants |
| Delay/VM resources | Compile/create delay budgets, zero VM budget, size overflow | Exact `E4004` SourceId/span, `E4005` requested/limit, no writes |
| Engine output | Mono/stereo, fixed `1/3/64/128/256`, variable/empty blocks | Analytic samples и independent reference |
| Lifecycle/errors | Independent Engines, reset, nonfinite, poison empty/nonempty retry | Explicit state/index/error vectors и exact diagnostic labels |
| Offline host | Duration zero/limit, header/PCM, write/flush failure, debug stripping | Hand-built WAV bytes и existing error vectors |
| CLI compatibility | `render`/`run` same flags/output, repeated processes, atomic failure | Identical streams/status/WAV и independent PCM |
| Check separation | Long/protective-limit program check vs render | Success check; source `E4003` render без output |
| Allocations | Compile/create/render separate, warmup, reset/poison | Thread-isolated before/after/delta counters |
| Full compatibility | Все прежние suites debug/release | Старые expected, 0 failed/ignored |

Audio tolerance остаётся `2e-5 + 2e-5 × abs(expected)` для transcendental reference comparisons. Arithmetic samples, PCM bytes, counts, config variants, SourceIds, spans и frame indices сравниваются точно. Timing benchmarks не требуются для architectural migration; allocation counts обязательны и не смешиваются с wall-clock claims.

## 8. Definition of Done

- [x] Все требования `SPEC.md` §5.8.1 и §9 (7D) реализованы через общий Engine.
- [x] Executable opaque для unchecked mutation; source outcomes и internal/source error separation сохранены.
- [x] Config/resource checks выполняются до соответствующих allocations и имеют typed/source-aware errors.
- [x] Reset, partitions, output layout, poison/retry и first runtime diagnostics проверены на Engine.
- [x] Offline Engine host и legacy path сохраняют WAV/PCM/I/O contracts; independent reference parity подтверждён.
- [x] Real CLI `render`/`run`/`check`, atomic output и repeated-process behavior проходят.
- [x] Compile/create/steady-state render allocations измерены отдельно; measured render/reset не выделяют память.
- [x] Нет placeholders, ignored/flaky/network tests, dependencies или future-stage infrastructure.
- [x] Focused и полный debug/release/general/static/doctest/rustdoc наборы прошли; результаты записаны фактически.

## 9. Обязательные команды

```bash
cargo test --test engine --locked
cargo test --test wav --locked
cargo test --test cli --locked
cargo test --test reference --locked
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
git diff --check
```

## 10. Фактические результаты — 2026-12-11

- Production diff ограничен согласованными `src/engine.rs`, `src/api.rs`, `src/lib.rs`, `src/render/mod.rs` и `src/main.rs`. VM/DSP/IR/bytecode algorithms, `src/render/wav.rs`, Cargo files и toolchain не изменялись.
- `ExecutableProgram` приватно владеет validated `CompiledProgram` и предоставляет immutable `as_compiled` плюс controlled debug stripping. Generic owning outcomes сохраняют прежние default types. Добавлены single-file/config, supplied-module и provider-based `compile_executable*` functions.
- `EngineConfig` проверяет rate/block и sample-rate match; creation повторяет source-aware delay budget и VM structural/resource checks до runtime allocations. Borrowing `Engine` делегирует одну VM, поддерживает independent instances, continuous streaming, reset и poisoned retry без `unsafe` или cloning artifacts.
- Explicit `render_offline` работает с уже созданным Engine и сохраняет duration/RIFF checks, scratch/BufWriter, PCM16, source origins и flush behavior. Legacy `render` вызывает тот же Engine path и сохраняет limit-before-creation priority. CLI явно разделяет compile/create/render; `render` и `run` используют один parser/host contract.
- `tests/engine.rs` содержит 10 tests: single/module compile, rate/config boundaries, block override, вручную вычисленные 192-byte delay и exact/over non-delay budgets, stereo/pre-dispatch behavior, poison/reset, independent Engines, debug stripping, cross-source diagnostics, manual WAV и host-only duration/stream boundary.
- `tests/reference.rs` добавляет посемпловый independent PCM oracle для offline Engine. `tests/properties.rs` добавляет generated stage-6 Engine corpus на blocks `1/3/64/128/256`, variable partitions и reset. `tests/cli.rs` содержит 43 tests, включая identical `render`/`run` output/streams, обе commands для invalid options, `check` vs protective render limit и atomic failure preservation.
- Allocation test измеряет отдельные regions: compile и Engine creation имеют положительные deltas, measured steady-state Engine render/reset delta равен нулю; sample-rate mismatch также имеет нулевой delta. Полный allocation suite — 8 tests в debug и release.
- Финальные `cargo test --all-targets --locked` и `cargo test --all-targets --release --locked`: **431 integration + 8 allocation tests (439 total)**, 0 failed/ignored в каждом profile. Focused engine/wav/cli/reference/compatibility/differential/properties/allocation suites успешны.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked` (1 passed), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` и `git diff --check` успешны. Поиск по `src` не находит `todo!`, `unimplemented!`, TODO или FIXME; ignored tests и новые dependencies отсутствуют.

### Найденные дефекты

Дефектов прежнего production-кода не обнаружено. При миграции явно сохранены существующие legacy duration-limit priority, failed-block output behavior, source diagnostic order и exact PCM. Ошибки в новых tests исправлялись до acceptance без изменения независимых expected или ослабления проверок.

### Оставшиеся ограничения

- Sample rate связан с executable и должен совпадать при Engine creation; re-lowering/resampling не реализованы. Engine не завершает stream автоматически по declared duration — это ответственность offline/future realtime host.
- Низкоуровневые `CompiledProgram`/direct VM APIs остаются доступными и нестабильными; opaque гарантия относится к `ExecutableProgram` handle, а не к возможности вручную повреждать низкоуровневый test artifact.
- Timing benchmarks не запускались и не заявляются. Allocation evidence ограничено measured scenarios и не обещает поведение произвольных будущих hosts.
- `play`, realtime backend, events, voices, PM, probes, inspection и 7G migration остаются отдельными этапами. Stable serialized bytecode ABI не создан.

Все пункты §8 выполнены. Этап 7D завершён; следующий и только текущий production-этап — 7E по отдельной задаче и allowlist.


## 11. Post-review erratum — 2026-12-12

Исходные acceptance records выше не переписываются. Независимый debug-запуск на audited commit `95fdb031ecc88b5ed7ace1e15581d846df038a9f` дал **432 integration + 8 allocation tests = 440**, 0 failed/ignored, тогда как §10 записал 431 + 8 = 439 для debug и release.

Расхождение объясняется counting error в отчёте: 7D добавил четыре CLI tests, включая `spec_6_2_stage7d_render_limit_precedes_engine_memory_errors`, а §10 и связанный task report посчитали три. Таким образом было добавлено 16 integration tests к baseline 416, а `tests/cli.rs` содержал 44 tests вместо записанных 43. Это документационная ошибка в totals; audited tests прошли.

Последующие nested-match и provider/budget corrections не входили в исходную 7D acceptance. Их фактические debug/release результаты и текущие totals находятся в [`stage-pre-7e-corrective.md`](stage-pre-7e-corrective.md).
