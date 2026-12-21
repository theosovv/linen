# Подэтап 8C.5 — Full bounded scheduler

- Статус: **завершён 2026-12-21**; следующий production подэтап — **8C.6** по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.35.0 §4.11, §5.13, §6.2, §7.12, §9 (8C), §10; ADR 0046–0050, 0052 и 0053; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §6–9, §12–15.
- Основной будущий acceptance report: `docs/development/stages/stage-08c5-full-scheduler.md`.
- Входное состояние: current streams, offline input/output, emit, policies, EventReport/Trace и rollback работают; `Scheduler` и pending future events отсутствуют.

## Задача

1. Добавить `Scheduler<T, N>` и явный constructor `scheduler<T, N>()` с compile-time payload/capacity checks и deterministic fresh instantiation.
2. Реализовать `schedule`, `cancel`, `reschedule`, `find`, `clear` и `events` на Linen с typed results, EventId/per-store sequence и canonical `(at, sequence)` order.
3. Реализовать pending/current lifecycle, due dispatch после external inputs и до source graph, slot reuse, current/pending capacity и late/overflow policies.
4. Расширить общий `EventState` и IR/bytecode/FrameKernelIr verifiers/lowering так, чтобы VM, safe interpreter и Cranelift сохраняли audio/traces/reports/pending state и первый diagnostic без steady-state allocations.
5. Покрыть fixed/generated scheduler operations, rollback/reset, resource boundaries, partitions, optimizers, debug stripping, independent Engines и backend parity независимыми expected.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `src/**`;
- `backends/frame-kernel-cranelift/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `docs/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Изменения ограничены контрактом 8C.5. Dependencies, Cargo manifests/lockfiles, toolchain, CI, `stdlib/**`, `benches/**` и публичные CLI-контракты не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- stdlib transforms, notes/automation/trigger APIs — 8C.6; source sequencer/reset — 8C.7; integrated performance gate — 8C.8.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, GUI и полный DSP-frame rollback.
- Runtime closures/generic values, unbounded queues/history, новые dependencies, toolchain/CLI changes и переход к последующим подэтапам.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Future/current lifecycle | Sample 0/future/due, find до/после dispatch, current view, slot reuse | Hand-written occurrences и event model 8C.1 |
| Identity/order | IDs 0/1, shared Engine namespace, per-scheduler sequence, tie-order после reschedule | Explicit `(at, sequence, id)` traces |
| Cancel/find/clear | Found/missing/current/dispatched IDs, count, current preservation | Naive pending batch |
| Reschedule | Future/future/current/past, same-at, clamp/drop, original pending preservation | Independent transition model |
| Policies/budget | Late/pending/current overflow, reject/clamp/drop, exact/over mutations including due | Policy matrix и explicit counters |
| Rollback/reset | Ошибка после schedule/cancel/reschedule/clear/Store, reset/fresh replay | Independent checkpoints |
| Execution/resources | VM/safe/Cranelift, partitions, optimizers, stripping, two Engines, exact/over memory, zero allocations | Cross-backend state/trace/diagnostics и checked formulas |

Expected не вычисляется production scheduler. Diagnostics проверяют код, `SourceId`, primary byte span и absolute sample.

## Критерии приёмки

- [x] Все scheduler operations и typed results работают на трёх execution paths.
- [x] Pending/current capacity, slot reuse и completed events не увеличивают storage.
- [x] Late reschedule + drop сохраняет original pending; каждая policy сохраняет exact result/report parity.
- [x] Failed frame атомарен для event/control state; reset отменяет pending и возвращает identities к initial.
- [x] Generated corpus, partitions, optimizers, stripping, independent Engines, offline/fake-realtime и trace-capacity invariance зелёные.
- [x] Exact/over resources и zero steady-state allocations подтверждены; scheduler workloads измерены отдельно от compile/create.
- [x] Существующие tests не удалены, не ослаблены и не пропущены; failed/ignored tests отсутствуют.
- [x] Документация и current state соответствуют фактически проверенному поведению.

## Зафиксированные workloads

Все workloads используют 48 kHz, block 128, `Sig` payload (4 bytes), `Event<Sig>` layout 32 bytes и duration 200 ms. Compile/create и steady-state render разделяются; timing acceptance остаётся commit-bound.

- `scheduler_dense`: один `Scheduler<Sig, 64>`; steady pending density 64, на каждом active frame due dispatch 64 и повторная регистрация 64 future events; current/pending capacity 64, 128 mutations/frame на dense transition, trace capacity 128.
- `scheduler_mutations`: один `Scheduler<Sig, 16>`; до 8 pending, на active frame 4 schedule, 4 find, 2 cancel, 2 reschedule и 1 clear, то есть 9 charged source mutations и 4 read-only finds; отдельные late/drop и failed-frame vectors; trace capacity 32.
- `event_idle` scheduler variant: один `Scheduler<Sig, 4>` без активных events на idle frames; по одному scheduled event на scripted active frames; current/pending capacity 4, trace capacity 16.

Exact timing repetitions, host metadata и accepted performance verdict относятся к release measurement/8C.8; resource и allocation assertions обязаны уже в 8C.5.

## Обязательные команды

```bash
cargo test --test scheduler --locked
cargo test --test current_events --locked
cargo test --test event_oracle --locked
cargo test --test event_properties --locked
cargo test --test bounded_cfg --locked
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

Фактические результаты, независимые oracles, исправленные дефекты, проверочная нестабильность и working-tree measurements задокументированы в [`stage-08c5-full-scheduler.md`](../stages/stage-08c5-full-scheduler.md): root debug/release по **747/747**, adapter debug/release по **51/51**, 0 failed/ignored; serial allocations **19/19**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Следующая работа — **8C.6** по отдельной задаче и allowlist.
