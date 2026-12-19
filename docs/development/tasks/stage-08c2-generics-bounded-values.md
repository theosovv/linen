# Подэтап 8C.2 — Compile-time generics и bounded values

- Статус: **завершён 2026-12-19**; следующий production подэтап — **8C.3** по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.32.0 §4.9, §4.11, §5.10, §6.2, §9 (8C), §10; ADR 0046–0051, прежде всего ADR 0047.
- Основной будущий acceptance report: `docs/development/stages/stage-08c2-generics-bounded-values.md`.
- Входное состояние: ветка `stage-8C`, preparatory independent oracle и 51 fixed/generated test завершены; production generics/bounded values/events отсутствуют.

## Задача

1. Реализовать explicit/inferred compile-time type/const generic arguments и полную мономорфизацию source functions, включая exported generic functions и exact diagnostics.
2. Добавить checked finite structured runtime layouts и resource accounting для допустимых scalar/record/variant values, `Seq`, `Store`, `Timed` и event declarations по fixed logical ABI.
3. Реализовать sequence expressions, `seq_get`, static-initial `store_from_seq`, checked `store_get`/`store_set`, deterministic reset и `at(duration/frame, value)` на общих production execution paths.
4. Реализовать sema/resolved identity для `event input`/`event output`/`event stream` и deterministic declaration metadata без host event execution из следующих подэтапов.
5. Покрыть positive/negative/boundary/generated cases независимыми expected и пройти полный root/adapter DoD.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `src/**`;
- `backends/frame-kernel-cranelift/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `docs/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Изменения ограничены контрактом 8C.2. Dependencies, Cargo manifests/lockfiles, toolchain, CI и публичные CLI-контракты не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Bounded CFG folds/each, inline reducers и selected-arm runtime `match` — 8C.3.
- Event input host dispatch, `emit`, current-event execution, IDs/order, policies, rollback, EventReport/Trace — 8C.4.
- `Scheduler` и его operations — 8C.5; notes/automation/trigger APIs — 8C.6; source sequencer/reset — 8C.7; integrated performance gate — 8C.8.
- User generic type declarations, runtime generics/closures, traits, dynamic dispatch, recursive layouts, unbounded collections и runtime strings.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, GUI и full DSP-frame rollback.
- Новые dependencies, toolchain/CLI changes и переход к 8C.3 внутри этой задачи.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Generic syntax/inference | Explicit/omitted full arguments, exports, calls without values, conflicting/partial/invalid arguments | Hand-written monomorphized types/values и exact SourceId/spans |
| Structured layouts | Nested records/variants, padding, empty values, Timed/Event/cursor, checked overflow | Hand-written ABI sizes/offsets и independent layout oracle 8C.1 |
| Seq | Static/runtime elements, left-to-right single evaluation, sharing, empty/exact/over capacity, bounds | Explicit element vectors и naive indexed access |
| Store | Static initial, fresh calls/Engines, get/set return/state, reset, bounds, exact/over resources | Independent Store model и hand-written transitions |
| Timed | Duration/frame boundaries, halves away from zero, -0, 2^53−1, invalid durations | Analytic frame conversion и explicit U64 vectors |
| Event declarations | Entry/module directions, resolved IDs/order, payload/capacity/direction diagnostics | Synthetic multi-source declarations и explicit manifest order |
| Execution/resources | VM/safe/Cranelift, `None`/`Baseline`, partitions, reset, debug stripping, exact/over memory, zero steady-state allocations | Cross-backend samples/state/diagnostics и checked arithmetic |
| Diagnostics | `E2100`, `E2103`, `E2307`–`E2311`, `E4005`, `E4010`, `E4013` в области 8C.2 | Exact code, SourceId, primary byte span и sample index где требуется |

Expected не вычисляется проверяемой production-функцией. Для малых cases используются hand-written expected даже при наличии independent reference. Multi-source tests используют synthetic in-memory sources; generated tests имеют fixed seeds.

## Критерии приёмки

- [x] Реализован только контракт 8C.2; placeholders и hidden fallbacks отсутствуют.
- [x] Generic functions полностью мономорфизируются; executable не содержит runtime generic ABI.
- [x] Structured layouts/resources и Seq/Store/Timed работают на поддерживаемых production execution paths.
- [x] Event declarations имеют resolved identity/directions и deterministic metadata без преждевременного host protocol.
- [x] Добавлены нормальные, граничные, ошибочные и deterministic generated случаи с независимыми expected.
- [x] Существующие tests не удалены, не ослаблены и не пропущены; failed/ignored tests отсутствуют.
- [x] Документация и current state соответствуют фактически проверенному поведению.

## Обязательные команды

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
cargo test --test allocations --locked -- --test-threads=1
git diff --check
```

## Отчёт об исполнении

Фактические результаты, независимые oracles, исправленные дефекты и оставшиеся ограничения задокументированы в [`stage-08c2-generics-bounded-values.md`](../stages/stage-08c2-generics-bounded-values.md): root debug/release по **683/683**, adapter debug/release по **32/32**, 0 failed/ignored; serial allocations **16/16**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Следующая работа — **8C.3** по отдельной задаче и allowlist.
