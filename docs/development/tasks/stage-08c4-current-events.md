# Подэтап 8C.4 — Current events, emit, policies и offline trace

- Статус: **завершён 2026-12-21**; следующий production подэтап — **8C.5** по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.35.0 §4.11, §5.13, §6.2, §7.12, §9 (8C), §10; ADR 0046–0050 и 0052; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §6–9, §12–14.
- Основной будущий acceptance report: `docs/development/stages/stage-08c4-current-events.md`.
- Входное состояние: event declarations, structured layouts и bounded loops работают; host batches всегда пусты, `emit`, policies, report/trace и offline input отсутствуют.

## Задача

1. Провести resolved current-stream descriptors и deterministic manifest через Typed lowering, IR, bytecode и `FrameKernelIr` с checked direction, capacity, payload leaves и resources.
2. Реализовать nonempty offline input, same-frame `emit`, zero-based Engine EventId/per-stream sequence, `(at, sequence)` order и typed `ScheduleResult`/`ScheduleDisposition` на VM/safe/Cranelift.
3. Реализовать event-loop snapshots, explicit same-frame visibility, immutable creation-time policies, uniform mutation budget и полный event/control rollback вместе с существующим Store journal.
4. Добавить bounded `EventReport` и host-owned bounded `EventTrace` с prefix/overflow/reset semantics, trace-capacity invariance и отсутствием steady-state allocations.
5. Покрыть sample 0, simultaneous events, capacity/policy boundaries, late/out-of-order input, failed-frame rollback, partitions, reset, independent Engines, debug stripping, `None`/`Baseline`, offline/fake-realtime и backend parity независимыми expected.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `src/**`;
- `backends/frame-kernel-cranelift/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `docs/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Изменения ограничены контрактом 8C.4. Dependencies, Cargo manifests/lockfiles, toolchain, CI, `stdlib/**` и публичные CLI-контракты не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- `Scheduler`, pending storage, `schedule`, `cancel`, `reschedule`, `find`, `clear` и due dispatch — 8C.5.
- stdlib transforms, notes/automation/trigger APIs — 8C.6; source sequencer/reset — 8C.7; integrated performance gate — 8C.8.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, GUI и полный DSP-frame rollback.
- Runtime closures/generic values, unbounded queues/history, новые dependencies, toolchain/CLI changes и переход к последующим подэтапам.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Offline input/manifest | Sample 0/future input, typed payload bits, declaration order, wrong queue/direction/layout | Hand-written `Timed`/occurrence vectors и event model 8C.1 |
| Same-frame `emit` | IDs 0/1, per-stream sequences, downstream visibility, prior-consumer stability, input rejection | Hand-written traces и naive ordered batches |
| Event loops | Nonempty fold/each, snapshot при emit в body, structured payload and metadata | Naive ascending loops и explicit occurrences |
| Policies/resources | Late/out-of-order/current overflow, reject/clamp/drop, exact/over mutation and memory limits | Independent policy matrix и checked arithmetic |
| Rollback/reset | Ошибка после host/emit/Store mutations восстанавливает IDs, batches, report/trace и prior commit | Independent checkpoint model и hand-written failed frames |
| Report/trace | Counters/first affected, committed prefix, disabled/zero/prefix overflow, reset/fresh equality | Hand-written records и independent trace model |
| Execution | VM/safe/Cranelift, partitions, variable blocks, optimizers, stripping, fresh/two Engines, zero allocations | Cross-backend samples/traces/reports/diagnostics |

Expected не вычисляется проверяемой production-функцией. Diagnostics проверяют код, `SourceId`, primary byte span и absolute sample; source и host pre-dispatch rejection различаются по poison и origin.

## Критерии приёмки

- [x] Реализован только контракт 8C.4; scheduler и последующие возможности отсутствуют.
- [x] Offline input/output, `emit`, typed results, snapshots, IDs/order и все допустимые policies работают на трёх execution paths.
- [x] Failed frame атомарен для event/control state; host pre-dispatch reject не мутирует и не poison Engine.
- [x] Report/trace ограничены, reset/fresh и trace-capacity invariance подтверждены.
- [x] Partitions, `None`/`Baseline`, debug stripping, independent Engines, offline/fake-realtime, resources и zero steady-state allocations зелёные.
- [x] Существующие tests не удалены, не ослаблены и не пропущены; failed/ignored tests отсутствуют.
- [x] Документация и current state соответствуют фактически проверенному поведению.

## Зафиксированные workloads для последующего 8C.8

Все workloads используют 48 kHz, block 128, `Sig` payload (4 bytes), `Event<Sig>` layout 32 bytes и duration 200 ms. Pending capacity/density и pattern length неприменимы до 8C.5/8C.7.

- `event_idle`: один input и один output с current capacity 4; graph выполняет read-only fold input и четыре `emit` только при scripted current input; idle frames содержат 0 events/mutations, active frames — 1 input + 4 emit = 5 mutations; trace capacity 16.
- `event_burst`: один output с current capacity 8; graph выполняет четыре `emit` на каждом frame; 4 events/mutations per frame, trace capacity 16; отдельный prefix case использует trace capacity 2.
- `event_policies`: один input и один output с current capacity 2; scripted batches содержат до 3 inputs и 2 emit, то есть до 5 mutations/frame; отдельно проверяются late, out-of-order и current overflow с reject/clamp/drop, trace capacity 4.

Performance numbers и commit-bound acceptance не входят в завершение 8C.4 и выполняются только в 8C.8.

## Обязательные команды

```bash
cargo test --test current_events --locked
cargo test --test bounded_cfg --locked
cargo test --test bounded_values --locked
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

Фактические результаты, независимые oracles, исправленные дефекты и оставшиеся ограничения задокументированы в [`stage-08c4-current-events.md`](../stages/stage-08c4-current-events.md): root debug/release по **726/726**, adapter debug/release по **45/45**, 0 failed/ignored; serial allocations **18/18**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Следующая работа — **8C.5** по отдельной задаче и allowlist.
