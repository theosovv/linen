# Подэтап 8C.1 — Event semantics, detailed ADR и independent oracle

- Статус: **завершён 2026-12-18** как preparatory semantics/ADR/oracle; production implementation не начата, следующий production подэтап — 8C.2 по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.32.0 §4.9, §4.11, §5.10, §5.13, §6.2, §7.12, §8, §9 (8C), §10; ADR 0046–0051.
- Основной stage document: `docs/development/stages/stage-08c1-semantics-oracle.md`.
- Входное состояние: 8A/8B завершены, архитектура 8C принята, events/generics/scheduler отсутствуют.

## Задача

1. Перенести однозначные source/type/layout/time/order/ID/policy/reset/retrigger contracts в `SPEC.md` и detailed ADR 0047–0051.
2. Реализовать независимую test-only модель bounded values, scheduler, host policies, rollback, trace, notes, automation, trigger APIs и source pattern lifecycle без вызовов production scheduler/VM/DSP.
3. Добавить hand-written positive/negative/boundary vectors и deterministic generated operation corpus до production APIs.
4. Проверить, что все новые тесты и весь прежний corpus проходят без expected failures, ignored tests или placeholders.

## Разрешено менять

Preparatory allowlist подтверждён архитектурной задачей 8C.1:

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- root/adapter tests и benchmark scaffolds без production behavior.

В этой задаче adapter и benchmark files не требуются. Production `src/**`, `stdlib/**`, adapter production/tests, Cargo manifests/lockfiles, toolchain и CI не меняются. Новые dependencies запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Production parser/sema/IR/VM/Engine/CLI/stdlib APIs и fake event output.
- Preparatory failing tests, `#[ignore]`, placeholder modules, `todo!()`, `unimplemented!()` и hidden fallback.
- MIDI/realtime device input, voices/polyphony, probes, stable serialization, tempo maps, GUI и full DSP-frame rollback.
- Performance acceptance и переход к 8C.2 production implementation внутри этого slice.

## Зафиксированные пользователем решения

| Область | Решение |
|---|---|
| Generics | `let f = <T, const N: U64>(...)`, full/omitted call arguments, inline reducers `(state, event) => expr` |
| Identity | EventId/sequence с 0; due сохраняет sequence; reset к 0 |
| Capacity/mutations | N=0 для всех bounded values; uniform one-operation accounting включая missing/no-op/drop и due/host occurrences |
| Layout | Fixed logical ABI: Bool u8, Sig u32, words u64, variant tag u32 |
| Host input | Dispatch-time staged transaction; original-at watermark; dropped host input без EventId |
| Results | `Event { id, at, sequence, payload }`, typed dispositions и Some/None |
| Trace order | Inputs → SchedulerId → verified source effects |
| Rollback | First-touch full event/control collection checkpoints |
| Notes | `mono_idle(frequency_hz)`; NoteId с 1; source exhaustion `E4001` |

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Layout/Seq/Store/Timed | Nested padding, zero/exact/over capacity, bounds/reset/duration | Hand-written sizes, offsets и frame positions |
| Folds/match | Empty/multiple loops, captures/effects/snapshot, selected arms | Naive ascending loops и direct state transitions |
| Scheduler | Sample 0, simultaneous, future/current/past, find/cancel/clear | Hand-written Event/EventId/sequence traces |
| Policies | Late/out-of-order/overflow, exact/over mutation, drop original | Pure classification и explicit dispositions/reports |
| Rollback | Поздняя ошибка после mutations, prior frames сохранены | Pre-frame event/control snapshot |
| Trace | Inputs/schedulers/effects, prefix/overflow/on/off/reset | Explicit committed records |
| Notes/trigger | Chord, Off→On/On→Off, reset, invalid values, phase/ADSR/PM | Independent latch и position/phase recurrences |
| Automation | Set/LinearTo/interruption/reset/unknown ID | Position-based formula и hand-written samples |
| Source lifecycle | Score/loop/cancel/source reset/Engine reset | Independent pattern model |
| Generated corpus | IDs/order/capacity/reset/partition/two Engines | Fixed seeds и semantic invariants |

Expected не вычисляется production функцией. Test-only reference MAY использовать allocations и полные snapshots; production algorithms/scheduler/sequencer не вызываются. Для малых cases hand-written expected обязателен даже при наличии reference.

## Критерии приёмки

- [x] SPEC 0.32.0 и ADR 0047–0051 закрывают все выбранные semantics без противоречий.
- [x] Independent reference проходит собственные hand-written fixed vectors.
- [x] Deterministic generated corpus проверяет order, IDs, capacity, rollback, reset, partitions, trace capacities и Engine isolation.
- [x] Все прежние tests проходят без изменения expected; новых failed/ignored tests нет.
- [x] Diff ограничен preparatory allowlist и не содержит production/dependency/toolchain changes.
- [x] Отчёт явно отличает завершённый preparatory 8C.1 от не начатого production 8C.2.

## Обязательные команды

```bash
cargo test --test event_oracle --locked
cargo test --test event_properties --locked
cargo test --test control_oracle --locked
cargo test --test event_oracle --release --locked
cargo test --test event_properties --release --locked
cargo test --test control_oracle --release --locked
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

- Изменённые файлы: `SPEC.md` 0.32.0, `CHANGELOG.md`, current-state documentation, ADR 0046–0051 и index, детальный 8C-документ 0.3, umbrella/8C.1 task/stage documents; `test-support/reference/event/**`, trigger extensions в `test-support/reference/envelope.rs` и `pm.rs`, `tests/event_oracle.rs`, `tests/control_oracle.rs`, `tests/event_properties.rs`.
- Independent oracles: fixed logical ABI/resources и duration model; naive scheduler/Store/host policy/report/trace model с test-only full snapshots; mono note/NoteId/ParameterBank/ResetPhase; source one-shot/loop PatternPlayer; существующие independent ADSR/PM с false-compatible trigger wrappers. Production scheduler/VM/DSP/sequencer не вызываются.
- Добавленные проверки: **26 event fixed**, **19 control fixed**, **6 generated/property = 51 новый test**. Покрыты sample 0, layouts, capacities, every operation/policy, cursor exhaustion, failed-frame rollback, trace prefix/order, notes/ramps/triggers, source/Engine reset, fixed seeds, partitions, two Engines и trace-capacity invariance.
- Фактические результаты: focused debug/release — по **51/51**; root full debug/release — по **658/658**, adapter full debug/release — по **29/29**, 0 failed/ignored. Root/adapter fmt, Clippy `-D warnings`, doctests и rustdoc проходят; root doctest 1 passed, adapter 0. Serial allocation suite — **15/15**. `git diff --check` проходит.
- Исправленные дефекты preparatory model: source late clamp теперь обновляет EventReport; current-capacity учитывается по фактической queue; cursor/late/error priority и current-dispatch trace подтверждены fixed vectors. Несколько первичных test timelines были исправлены к явному post-commit `current_sample`; production defects не обнаружены.
- Оставшиеся ограничения: production generics/events/scheduler/stdlib/sequencer отсутствуют; reference использует test-only allocations и не доказывает production zero-allocation/performance. Performance/benchmark acceptance не выполнялись. Следующая работа — production **8C.2** по отдельной задаче и allowlist.
