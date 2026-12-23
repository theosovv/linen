# 0052. Current-event execution, emit results и offline host boundary

- Статус: принят и реализован в production 8C.4; full scheduler завершён в 8C.5, stdlib algorithms — в 8C.6, следующий production подэтап — 8C.7.
- Дата: 2026-12-20.
- Связанные документы: `SPEC.md` 0.35.0 §4.11, §5.10, §6.2, §7.12, §9 (8C), §10; ADR 0020, 0046–0050.

## Контекст

После 8C.3 typed event declarations и loops существуют, но IR жёстко подставляет нулевую длину batch. Engine/VM/safe/Cranelift не имеют общего current-event state, host input или emit operation. Для production нужно выбрать физическое представление и host boundary без второй event semantics и без allocations в steady-state.

ADR 0046–0050 уже определяют language semantics, identities, policies, rollback и observability. Этот ADR фиксирует implementation boundary и точные resource additions для current events; pending scheduler остаётся в 8C.5.

## Варианты

1. Host-only events поверх существующего empty loop. Не поддерживает `emit`, same-frame dependencies и backend parity. Отклонено.
2. Отдельные event queues в VM, safe interpreter и Cranelift. Даёт разные rollback/resource implementations и дублирует semantics. Отклонено.
3. Общий logical event ABI и перенос structured values через target-native pointers. Нарушает fixed layout и усложняет compiled helper boundary. Отклонено.
4. Общие flattened scalar leaves, stream descriptors во всех executable representations и один preallocated event-state contract для трёх executors. Выбрано.
5. Изменение существующего `EngineConfig` и обязательного `EngineExecutor` для всех hosts. Ломает текущие конструкторы и custom executors даже без events. Отклонено в пользу additive creation/render APIs и default methods.

## Решение

### Executable representation и operations

`Graph`, `Bytecode` и `FrameKernelIr` содержат ordered current-stream descriptors. Каждый descriptor сохраняет resolved `StreamId`/QueueId, declaration name/direction, static capacity, logical payload layout и flattened leaf types. QueueId соответствует resolved declaration order; internal streams не входят в external manifest, а entry input/output сохраняют declaration order.

`Event<T>` переносится как `id`, `at`, `sequence` и payload leaves. Float values сохраняют битовые представления; host и compiled helpers не выполняют musical finite/domain validation. Records/variants используют тот же runtime union flattening, что и bounded values 8C.2–8C.3.

Добавляются проверяемые операции:

- current length и indexed snapshot leaf read;
- `emit` с одним unique operation/call-site ID;
- projections результата `emit` для EventId, disposition tag и payload union fields;
- event-loop snapshot на `ControlId`, связанный с bounded loop и исходным stream.

`fold_events`/`each_events` копируют length и ordered entries в preallocated snapshot при входе. Reads идут только по snapshot, поэтому emit в теле не меняет iterations. Обычный consumer после emit видит обновлённый current batch; уже вычисленный consumer результат задним числом не меняется. Event mutations, mutation-dependent reads и loops сохраняют effect order и не участвуют в CSE/folding/reordering/lazy pure regions.

### Typed `ScheduleResult`

Compiler-recognized nominal types представляют:

```text
ScheduleResult { id: EventId, disposition: ScheduleDisposition }
ScheduleDisposition = Pending | Current | Clamped { reason, original_at } | Dropped { reason }
EventReason = Late | OutOfOrder | CurrentOverflow | PendingOverflow
```

Они используют существующие record/variant declarations, field access, exhaustiveness и selected-arm runtime match. `emit` в 8C.4 возвращает только `Current` или `Dropped(CurrentOverflow)`; остальные constructors принадлежат общему type contract и используются scheduler-ом позже. Каждый emit call site имеет preallocated result leaves: id, disposition tag, clamped reason, original_at и dropped reason. Reject результата не создаёт и прерывает frame.

### Engine и offline host

Добавляются additive APIs:

- `EventConfig` с `max_event_mutations_per_frame`, immutable per-queue/reason overrides и `trace_capacity: Option<usize>`; default — `u64::MAX`, no overrides и disabled trace;
- creation variants, принимающие `EventConfig`; существующие constructors делегируют default и сохраняют поведение;
- host-owned `OfflineEventInput`, который хранит original ordinal, `Timed` payload и staged classification/future values;
- `Engine::render_with_events_into` для offline/fake-device execution; обычный `render_into` эквивалентен пустому новому input;
- manifest, `EventReport` и `EventTrace` read APIs.

`EngineExecutor` получает additive default event/render methods, поэтому существующие custom executors продолжают компилироваться. Executor с event-capable program обязан предоставить общий event-state contract; молчаливая потеря inputs или error-triggered fallback запрещены. Reference VM, safe state и Cranelift используют одинаковые logical operations и ошибки.

Host payload передаётся как checked flattened scalar leaves с explicit Sig/Sig64 bits. Input storage, original ordinals и future values принадлежат host-side `OfflineEventInput`; host allocations и formatting происходят вне render. Каждый новый input классифицируется один раз в исходном порядке. Accepted future values остаются в этом host object до due dispatch; после reset host явно повторяет их подачу. Это сохраняет partition invariance при повторной передаче того же input object в каждый block.

Pre-dispatch reject возвращает structured source-free error до Engine mutation/poison. Accepted/clamp/drop outcomes входят в frame checkpoint. Current inputs получают EventId/sequence при фактической current insertion. Trace commit order — external inputs в manifest/canonical queue order, затем source effects в verified order; scheduler phase добавляется отдельно в 8C.5.

### Preallocation и rollback

Event state хранит current batches и per-stream cursors, один Engine EventId cursor, per-input watermarks, report, trace cursor/records и emit-result scratch. Current batch и first-touch checkpoint используют fixed capacity; ordered insertion выполняется bounded shift/copy без Vec growth. Trace records предвыделяют maximum payload leaves и хранят logical payload length, поэтому смена queue не перераспределяет память.

В начале frame previous current batches очищаются и сбрасываются touched flags. Первое mutation каждого stream сохраняет full pre-frame current/cursor state; cursors, watermarks, report и trace metadata checkpoint создаются один раз. Store сохраняет существующий first-touch journal и теперь расходует общий mutation budget один раз на source `store_set`, а не на leaf. Ошибка откатывает events/Stores/IDs/watermarks/report/trace, не копирует failed audio, не продвигает sample и poison Engine. Reset очищает всё event/control state и восстанавливает cursors к нулю.

### Logical resource additions

Для программы без streams дополнительные bytes равны нулю. Для каждого stream current + first-touch checkpoint учитывается `2 × batch_live_bytes(payload, N)`. При наличии хотя бы одного stream добавляются:

- live + checkpoint Engine EventId cursor: `2 × 16`;
- live + checkpoint report: `2 × (16 + 24 × queue_reason_entries)`, где manifest содержит по одной entry для каждого stream и каждого из четырёх reasons, включая default reject;
- live + checkpoint trace metadata: `2 × 40` (`records_len`, omitted count, first omitted slot, sticky flags и checked padding); record storage host-owned и не входит в Engine working memory;
- live + checkpoint watermark для каждого external input: `2 × 16`;
- `40` bytes result scratch для каждого syntactic emit call site.

Event-loop snapshots продолжают учитываться ADR 0048. Все вычисления checked и входят одновременно в `max_event_memory_bytes` и combined non-delay VM budget. Physical Rust headers не подменяют logical bytes.

## Последствия

- Nonempty current batches и source effects получают одну semantics на VM/safe/Cranelift, а existing no-event programs сохраняют resources/defaults.
- Runtime structured representation остаётся flattened и checked; serialized/stable ABI не создаётся.
- Offline input может переживать block boundaries без переноса future queue в growing Engine storage.
- EventReport/Trace увеличивают checked creation memory только для event-capable programs; trace capacity влияет лишь на host-owned storage.
- Pending scheduler реализован отдельным 8C.5; source notes/sequencer и integrated performance acceptance остаются последующими подэтапами.

## Проверка

- Hand-written sample-0, future/current, simultaneous, same-frame dependency и snapshot traces с explicit IDs/sequences/payload bits.
- Late/out-of-order/current overflow policy matrix, watermark после accept/drop, host reject против source reject и exact/over mutation limits.
- Failed-frame rollback после host/emit/Store mutations, reset/fresh replay, independent Engines и partition/optimizer/stripping parity.
- Trace disabled/zero/prefix capacities, report counters/first affected и zero-allocation render/reset на всех executors.
- Exact logical resource vectors, malformed descriptors/operations и полный root/adapter debug/release/static corpus.
