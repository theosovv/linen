# 0057. JIT event-loop stack snapshots

- Статус: **отклонён по measurements после corrective spike**; stack snapshots, read-mask и fused single-leaf schedule не дали p50 improvement и откачены.
- Дата: 2026-12-22.
- Связанные документы: `SPEC.md` §4.11, §9 (8C.8), §10.2; ADR 0037, 0046, 0048, 0052, 0053, 0056; task `docs/development/tasks/stage-08c8-integrated-hardening.md`.

## Контекст

После ADR 0056 direct `EventState` dense diagnostic с двумя event-loop snapshots имеет p50 541.304 µs и проходит absolute budget, а compiled source `scheduler_dense` остаётся около 1020 µs. Bounded source loop создаёт отдельные Cranelift helper calls для каждого `EventRead`, payload stage и schedule; direct Rust diagnostic выполняет те же операции без per-read FFI. Для 64 due + 64 future schedule это сотни вызовов на frame.

Нужно уменьшить helper overhead без нового Core public API, изменения event semantics, runtime closures или allocations в steady-state.

## Варианты

1. **Только EventState optimizations.** Уже уменьшили direct storage cost, но не устраняют per-read FFI. Отклонено как недостаточное.
2. **Новый публичный raw-pointer API в Core.** Требует отдельного public API contract и расширяет unsafe boundary. Отклонено.
3. **Heap sidecar в adapter.** Требует дополнительного владельца, checked resource accounting и усложняет lifecycle. Отклонено для этого corrective.
4. **Полный native loop lowering.** Дублирует произвольные reducer semantics в Rust и резко расширяет backend scope. Отклонено.
5. **Checked JIT stack snapshot с typed loads.** Один существующий begin-loop helper материализует snapshot в preallocated stack slot, а generated code читает его напрямую. Выбрано.
6. **Fused single-leaf schedule.** Повторный замер показал, что snapshot bit conversion компенсирует eliminated read calls. Для одного scalar payload stage и schedule объединяются в один helper, устраняя второй FFI без изменения операций или structured fallback. Выбрано как дополнение после этого measurement.

## Решение

Для `EventLoopDescriptor` с `capacity * leaves_per_event * 8 <= 65_536` bytes Cranelift создаёт explicit stack slot с 8-byte alignment. Нулевая и превышающая лимит память использует существующий helper-read path. Лимит фиксирован до измерений и не зависит от workload результата.

`event_begin_loop` получает destination pointer, checked `leaves_per_event` и compile-time read mask. После существующего `EventState::begin_loop` helper копирует только реально читаемые `EventScalar` leaves в slot как `u64` bit pattern через существующие `loop_len`/`loop_read`: `Sig` занимает low 32 bits, `Sig64`/`U64` — 64 bits, `Bool` — 0/1. До 128 leaves маска передаётся двумя `u64`; большие layouts материализуются полностью. Полный `EventState` snapshot для rollback сохраняется, а непрочитанные slot values не имеют consumers. Snapshot формируется один раз на loop entry и не меняется последующими effects.

`EventRead` для slot-backed control вычисляет address `index * leaves_per_event * 8 + leaf * 8` и выполняет typed load/bitcast вместо per-read helper. Все scalar types и structured payload leaves используют одну layout. Effect ordering, selected arms, failures, rollback, trace и diagnostics остаются на существующем `EventState` path. Fallback сохраняет прежнюю helper signature semantics с null destination.

Stack memory создаётся JIT при compilation и остаётся в frame function; steady-state heap allocation отсутствует. Core `EventState` layout и public API не меняются.

Для `Schedule` с ровно одним `Sig`/`Sig64`/`U64`/`Bool` payload compiler вызывает fused helper, который выполняет существующий `stage_emit_payload` и `schedule` в исходном порядке. Payload с несколькими leaves использует отдельные stage helpers и общий schedule, как раньше. Typed result, mutation/error priority и checkpoint semantics не меняются.

## Последствия

- Per-read FFI удаляется для slot-backed loops; stage/schedule/emit и остальные effects сохраняют существующие helpers.
- Machine-code size и stack frame size публикуются вместе с graph identity. Работа на VM/safe и старый compiled fallback остаётся доступной для differential проверки.
- Large-capacity loops не создают неограниченный stack growth и проходят отдельный fallback regression.
- Fused single-leaf schedule уменьшает FFI без специального casing конкретного workload; multi-leaf path остаётся общим. Другие fusion и native loop lowering не разрешаются.

## Исход corrective spike

После empty-host benchmark correction p50 составил 948.677/954.614 µs в `None`/`Baseline`. Stack snapshots дали 1038.908/1008.038 µs, read-mask — 968.862/979.493 µs, fused single-leaf schedule — 1035.351/1036.539 µs; все результаты остаются выше 666.667 µs и не образуют accepted improvement. Functional parity прошёл, но implementation откачен, чтобы не оставлять усложнение без measured benefit. Для `scheduler_dense` требуется отдельное архитектурное решение о native loop execution, а не дальнейшие локальные helper variations.

## Проверка

- Fixed/generated bounded CFG/current/scheduler/sequencer corpus на VM/safe/Cranelift, включая effectful snapshot exclusion и selected-arm errors.
- Explicit `Sig`/`Sig64`/`U64`/`Bool` structured payload и capacity выше 64 KiB fallback.
- `scheduler_dense`: 9600/9600 bitwise parity, required supported Engine A/A и absolute budgets в `None`/`Baseline`.
- Полный root/adapter debug/release/static/doctest/rustdoc и serial zero-allocation corpus.
