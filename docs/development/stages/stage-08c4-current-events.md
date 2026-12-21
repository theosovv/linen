# Подэтап 8C.4 — Current events, emit, policies и offline trace

- Статус: **завершён 2026-12-21** по `SPEC.md` 0.35.0 и ADR 0046–0050/0052; следующий production подэтап — **8C.5** по отдельной задаче и allowlist.
- Задача и allowlist: [`stage-08c4-current-events.md`](../tasks/stage-08c4-current-events.md).
- Входное состояние: production 8C.3 был завершён; declarations, structured layouts и bounded loops работали только с пустыми current batches.

## Реализовано

- Ordered current-stream descriptors с resolved QueueId, direction, capacity, logical payload layout и flattened leaf types в IR, bytecode и `FrameKernelIr`. Entry manifest сохраняет declaration order и отделяет external input/output от internal streams.
- Preallocated `EventState` для VM, safe interpreter и Cranelift: current batches, per-stream cursors, Engine EventId, event-loop snapshots, emit result scratch, policies, watermarks, checkpoints, bounded report и trace.
- Host-owned `OfflineEventInput` с original ordinals, staged classification и future values. `EventConfig` и additive creation variants фиксируют mutation limit, immutable per-queue/reason policies и optional trace capacity; прежние constructors сохраняют default reject/disabled trace.
- Same-frame `emit` с zero-based EventId/per-stream sequence, `(at, sequence)` insertion order и typed `ScheduleResult`/`ScheduleDisposition`/`EventReason`. Nominal records/variants, field access и exhaustive selected-arm runtime match используют общий frontend/runtime contract.
- Nonempty `fold_events`/`each_events` со snapshot на входе. Emissions внутри body не меняют iterations snapshot; downstream consumers видят предыдущие successful emissions на том же sample.
- Host late/out-of-order/current-capacity policies с default reject и явными clamp/drop. Pre-dispatch reject не мутирует и не poison Engine; source/host dispatch failures откатывают event/control state и poison Engine до reset.
- Uniform mutation budget для host occurrences, `emit` и `store_set`, checked `E4007`–`E4013`, exact/over event memory и invalid configuration diagnostics.
- Bounded `EventReport` с saturating counters/first affected и bounded `EventTrace` с committed prefix, omitted count, first omitted sample и sticky overflow. Trace on/off/capacity не меняет audio, IDs, policies или diagnostics.
- Structured `EventError` на VM/safe/Cranelift и в realtime callback metadata, включая source operation origins для мономорфизированного wrong-direction `emit`.

## Независимые проверки

- `tests/current_events.rs`: **15 fixed/generated integration tests** для sample 0/future input, same-frame dependencies, typed dispositions, snapshots, staged policies, host/source rejection, checkpoints, mutation/resources, trace overflow, reset/fresh, optimizer/stripping, fake realtime и independent generated current batches.
- `src/event.rs`: **3 unit tests** для `u64::MAX` cursor и saturating report/trace counters.
- `tests/allocations.rs`: **1 regression** для host dispatch, snapshot iteration, emit, trace и reset на VM/safe с zero steady-state allocations.
- `backends/frame-kernel-cranelift/tests/current_events.rs`: **7 tests** для compiled input/emit/trace, typed disposition, staged policies, mutation rollback и reset/fresh replay.
- `backends/frame-kernel-cranelift/tests/allocations.rs`: **1 compiled allocation regression**.
- Generated current batches сравниваются с independent 8C.1 event model, а не с production scheduler/queue самим собой. Fixed samples/traces задаются аналитически; IDs/sequences/positions/payload bits проверяются явно.

Покрыты partitions и variable blocks, `None`/`Baseline`, debug stripping, fresh/two Engines, offline/fake-realtime, exact/over resources, reset/replay и все три execution paths. Integrated performance acceptance остаётся на 8C.8.

## Фактические результаты

- Root debug: **726/726**, root release: **726/726**, 0 failed/ignored.
- Adapter debug: **45/45**, adapter release: **45/45**, 0 failed/ignored.
- Root serial allocation suite: **18/18**; compiled allocation regression проходит в adapter corpus.
- Root/adapter fmt и Clippy `-D warnings`: PASS.
- Root/adapter doctests и rustdoc с `-D warnings`: PASS.
- `git diff --check`: PASS. Новых dependencies, toolchain или CLI contract changes нет.

## Исправленные дефекты

- Zero-value placeholders больше не теряют reachability event payload regions; nested codegen получает loop index из текущего `ControlId` и независимого от parent generation registry.
- Sparse loop/match controls используют preallocated snapshot slots по `ControlId`; `EventRead` получает явный checked index operand.
- Expected result type доходит до всех runtime match arms, включая nested `EventReason`; runtime structured bindings сохраняются в evaluator вместо ошибки unknown constant.
- Future host inputs повторно проверяют late и current capacity при due frame; future drop завершается без EventId/sequence, host pre-dispatch reject откатывает staged classification без Engine mutation.
- `EventReport` checkpoints используют preallocated slice assignment; устранено per-frame Vec reallocation, подтверждённое allocation counter.
- Realtime callback сохраняет structured event diagnostics через fixed atomics; wrong-direction `emit` через monomorphized parameter сохраняет operation origin и call chain.

## Оставшиеся ограничения

- `Scheduler`, pending storage, `schedule`/`cancel`/`reschedule`/`find`/`clear` и due dispatch назначены 8C.5.
- Stdlib transforms, notes/automation/trigger APIs назначены 8C.6, source sequencer/reset — 8C.7, integrated performance acceptance — 8C.8.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps и полный DSP-frame rollback не добавляются.
- Commit-bound performance evidence для 8C.4 отсутствует по декомпозиции: численный performance gate выполняется только в 8C.8.

Все критерии приёмки 8C.4 выполнены. Следующая работа — **8C.5** по отдельной задаче и allowlist.
