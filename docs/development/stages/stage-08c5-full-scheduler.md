# Подэтап 8C.5 — Full bounded scheduler

- Статус: **завершён 2026-12-21** по `SPEC.md` 0.36.0 и ADR 0046–0050/0052/0053; следующий production подэтап — **8C.6** по отдельной задаче и allowlist.
- Задача и allowlist: [`stage-08c5-full-scheduler.md`](../tasks/stage-08c5-full-scheduler.md).
- Входное состояние: production 8C.4 был завершён; current streams, emit, policies и rollback работали, но `Scheduler` и pending future events отсутствовали.

## Реализовано

- `Scheduler<T, N>` и явный `scheduler<T, N>()` с полной мономорфизацией payload/capacity, включая constructor внутри generic functions и `Option<Event<T>>` для `find`.
- `schedule`, `cancel`, `reschedule`, `find`, `clear`, `events` на Linen с typed `ScheduleResult` и отдельным `MutationResult`/`MutationDisposition`, включая `Missing`.
- Общие ordered stream/scheduler descriptors. Существующие stream QueueId сохранены; scheduler QueueId назначаются после lowering в fresh instantiation order и не пересекаются со streams.
- Bounded pending/current storage с `(at, sequence)` order, per-Engine EventId, per-scheduler sequence, slot reuse и отсутствием истории завершённых events.
- Due dispatch после staged external inputs и до source graph в fresh scheduler order. Due сохраняет EventId/sequence и расходует одну mutation на occurrence.
- Late/current/pending policies, future/future/current/past reschedule, original-at clamp, original pending preservation при любом dropped reschedule и exact source diagnostics.
- First-touch pending/current/cursor checkpoints, полный event/control rollback, deterministic reset и bounded report/trace.
- Общий `EventState` и typed operations в IR, bytecode, `FrameKernelIr`, reference VM, safe interpreter и Cranelift. Result scratch и typed payload projections используют один fixed contract без steady-state allocations.
- Scheduler effects внутри bounded loops и runtime match; event-loop snapshots исключают same-frame schedule/clear/reschedule от изменения числа iterations.

## Независимые проверки

- `tests/scheduler.rs`: **20 fixed/generated integration tests** для lifecycle, identities/order, typed results, policies, nested effects, snapshots, rollback/reset, QueueId, resources, partitions, optimizers, fake realtime и exact diagnostics.
- Generated operations сравниваются с independent 8C.1 model: result/disposition каждой operation, pending/current, trace records, report counters, capacity и отсутствие EventId reuse. Production scheduler не используется как собственный oracle.
- `tests/allocations.rs`: **1 regression** для schedule/reschedule/cancel/find/clear, due dispatch и reset на VM/safe с zero steady-state allocations.
- `backends/frame-kernel-cranelift/tests/scheduler.rs`: **5 tests** для compiled lifecycle, typed results, late/drop и nested snapshots/effects.
- `backends/frame-kernel-cranelift/tests/allocations.rs`: **1 compiled allocation regression**.
- Partitions `1/3/64/127/128/256`, `None`/`Baseline`, debug stripping, fresh/two Engines, offline/fake-realtime, exact/over resources и все три execution paths покрыты.

## Фактические результаты

- Root debug: **747/747**, root release: **747/747**, 0 failed/ignored.
- Adapter debug: **51/51**, adapter release: **51/51**, 0 failed/ignored.
- Root serial allocation suite: **19/19**; compiled allocation regression проходит в adapter corpus.
- Root/adapter fmt и Clippy `-D warnings`: PASS.
- Root/adapter doctests и rustdoc с `-D warnings`: PASS.
- `git diff --check`: PASS. Dependencies, manifests/lockfiles, toolchain, CI, stdlib и CLI contracts не изменялись.

## Исправленные дефекты

- Source lowering сохраняет reachability typed find zero templates и scheduler effects во вложенных control regions.
- `store_get` получает leaf type из проверенного `StoreDescriptor`; template node из внешнего lowering больше не требуется во вложенном control lowering. Nested scheduler/Store regression фиксирует этот случай.
- Result metadata различает payload-bearing schedule/find и пустой reschedule scratch; typed `MutationDisposition` не смешивается со `ScheduleDisposition` при runtime pattern resolution.
- Scheduler constructor сохраняет unresolved const capacity до monomorphization; interleaved stream/scheduler lowering получает уникальные deterministic QueueId.
- Event manifest и `emit` direction различают internal scheduler queues и обычные streams.

## Проверочная нестабильность

Один root full-debug allocation run зафиксировал `bounded Store render` delta 5. Focused serial rerun и последующие полные root debug/release прошли без изменения этого теста или production-кода; финальная серийная allocation suite также прошла **19/19**. Эта существующая нестабильность зафиксирована, а не скрыта. Новых ignored/flaky tests не добавлено.

## Working-tree scheduler measurements

Измерения выполнены отдельным temporary release harness после полной функциональной приёмки. Это **не commit-bound accepted performance baseline**: HEAD `4fad07ee5b66fa9a1ad6be519e1477d7f0bc9ef3` с изменениями рабочего дерева, Rust `1.99.1`, release `opt-level=3`, Linux x86-64, AMD Ryzen 9 7945HX, 16 physical cores/32 logical CPUs. Каждый ряд содержит 5 warmup + 31 measured series; каждый block ряд содержит **2700** измерений по 128 frames при 48 kHz. Compile/create и steady-state render разделены.

`scheduler_mutations`: `Scheduler<Sig, 16>`, 4 schedule + 4 find + 2 cancel + 2 reschedule + 1 clear на frame, 9 charged mutations, trace 32, 200 ms.

| Execution | Compile p50 | Create p50 | Offline 200 ms p50 | Block p50 | Block MAD | Block p99 |
|---|---:|---:|---:|---:|---:|---:|
| Reference VM | 0.163 ms | 8.311 µs | 6.525 ms | 85.486 µs | 2.375 µs | 102.108 µs |
| Safe interpreter | 0.169 ms | 37.401 µs | 6.902 ms | 90.236 µs | 2.374 µs | 104.483 µs |
| Cranelift | 0.192 ms | 1036.520 µs | 3.285 ms | 42.743 µs | 1.187 µs | 52.242 µs |

`scheduler_dense`: direct `EventState`, `Scheduler<Sig, 64>`, 64 due + 64 future schedule на frame, 128 charged mutations, trace 128, 200 ms.

| Execution | Create p50 | Offline 200 ms p50 | Block p50 | Block MAD | Block p99 |
|---|---:|---:|---:|---:|---:|
| Direct `EventState` | 4.749 µs | 57.728 ms | 768.188 µs | 4.750 µs | 821.617 µs |

Compile для direct dense workload неприменим. Dense p50 превышает общий supported Engine ориентир 666.667 µs, поэтому отдельный accepted performance verdict не заявлен; интегрированный commit-bound gate остаётся на 8C.8. Первая попытка dense measurement остановилась на обработке пустой compile-only серии в temporary aggregator; исправленный полный rerun приведён выше, production paths это не затрагивало.

## Оставшиеся ограничения

- Stdlib transforms, notes/automation/trigger APIs назначены 8C.6, source sequencer/reset — 8C.7, integrated performance acceptance — 8C.8.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps и полный DSP-frame rollback не добавляются.
- Полный 8C и разблокировка 8D не объявляются.

Все критерии приёмки 8C.5 выполнены. Следующая работа — **8C.6** по отдельной задаче и allowlist.
