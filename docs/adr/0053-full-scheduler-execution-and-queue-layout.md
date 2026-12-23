# 0053. Full scheduler execution, queue descriptors и shared result scratch

- Статус: принят для production 8C.5.
- Дата: 2026-12-21.
- Связанные документы: `SPEC.md` 0.35.0 §4.11, §5.10, §6.2, §7.12, §9 (8C), §10; ADR 0046–0050 и 0052.

## Контекст

После 8C.4 current streams, offline input, emit, policies и rollback используют общий `EventState` на VM/safe/Cranelift. Full scheduler требует pending storage и source operations, но не должен создавать вторую event ABI или разные semantics для каждого executor.

ADR 0049–0050 уже определяют identity, ordering, policies и transaction behavior. Этот ADR фиксирует физическое представление descriptors, pending/current storage, result scratch и deterministic queue mapping.

## Варианты

1. Отдельные scheduler runtime для VM, safe interpreter и Cranelift. Дублирует rollback и допускает расхождение semantics. Отклонено.
2. Вторая независимая descriptor/loop ABI для scheduler current batches. Увеличивает metadata и повторяет уже проверенный current-event path. Отклонено.
3. Общие queue descriptors с внутренним scheduler kind, bounded pending storage в `EventState` и общий result scratch. Сохраняет current-event execution и resource model. Выбрано.
4. Host-owned future scheduler. Меняет source `find`/cancel/reschedule semantics и требует host callbacks в steady-state. Отклонено.

## Решение

### Queue descriptors и identities

`EventStreamDescriptor` остаётся физическим descriptor очереди событий. `EventDirection::Scheduler` обозначает внутреннюю scheduler queue; такая queue не входит в external manifest, не принимает host input и не является допустимым `emit` destination.

Ordered `events` descriptors в `Graph`, `Bytecode` и `FrameKernelIr` содержат streams и schedulers. Существующие stream QueueId сохраняют resolved declaration order. Scheduler QueueId назначаются после полного lowering: `stream_count + fresh_scheduler_ordinal`, где ordinal следует graph-construction instantiation order. Scheduler descriptor index остаётся стабильным внутри executable, а fresh ordinal определяет due dispatch order.

`events(scheduler)` возвращает read-only current-due view. Существующее поле `EventLoopDescriptor::stream` содержит unified descriptor index для stream или scheduler, поэтому snapshots и bounded loops используют один execution path.

### Pending/current storage и frame lifecycle

`EventState` хранит current batch для каждого descriptor и дополнительный bounded pending batch только для scheduler descriptors. Обе части scheduler используют один per-store sequence cursor. Pending и current содержат flattened `Event<T>` leaves и упорядочены по `(at, sequence)`; поиск и изменения используют bounded linear scan/shift без heap growth.

После staged external inputs и до source graph выполняется due dispatch в fresh scheduler order. Каждое due occurrence расходует одну mutation, сохраняет EventId/sequence, удаляется из pending и вставляется в current. Future schedule не пишет trace; due/current schedule и successful future/current reschedule пишут ровно одно occurrence.

First-touch checkpoint scheduler сохраняет current, pending и sequence cursor. Failed frame откатывает их вместе с Engine EventId, policies/report/trace и существующими Stores. Reset очищает pending/current и восстанавливает все cursors к нулю.

### Operations и shared result scratch

Добавляются checked IR/bytecode/kernel operations для schedule, cancel, reschedule, find, clear и typed find-payload projection. `emit`, `schedule`, `reschedule` и `find` используют один fresh syntactic result-call namespace. Существующие physical `emit_payloads`/`emit_results` остаются legacy names общего preallocated scratch:

- emit/schedule staging хранит payload leaves;
- schedule/reschedule result хранит id, disposition tag, clamped reason/original_at и dropped reason;
- find result хранит Option tag и Event metadata, а payload leaves доступны через typed projection;
- reschedule не требует payload staging;
- cancel и clear возвращают непосредственные Bool/U64 values и не требуют result-call scratch.

`EmitResult` остаётся физическим word projection для всех result-call kinds. Новые scheduler mutations и mutation-dependent find получают roots и не участвуют в CSE/folding/removal/reordering/lazy pure regions.

### Policies и errors

Schedule выполняет mutation budget → EventId → late policy → current/pending capacity → sequence/insertion. Reschedule выполняет mutation budget, затем pending lookup; Missing не применяет late/capacity policy. Для found pending reschedule пропускает EventId allocation и выделяет новый sequence только после успешных policy/capacity checks.

Late clamp сохраняет requested `original_at`; последующий current overflow имеет собственный reason/disposition. Любой dropped reschedule сохраняет исходный pending event с прежними at/sequence/payload. Reject откатывает весь frame и получает полный source operation origin.

### Logical resources

Для каждого scheduler учитываются live и first-touch checkpoint:

```text
scheduler_live_bytes(T,N) = 32 + 2 × N × size(Event<T>)
scheduler_engine_bytes    = 2 × scheduler_live_bytes(T,N)
```

Scheduler queue включается в queue×reason report entries и в общие EventId/report/trace metadata. Каждый syntactic schedule/reschedule/find result call добавляет 40 bytes result scratch аналогично emit; cancel/clear таких bytes не добавляют. Scheduler current loop snapshots продолжают использовать существующий bounded-loop accounting. Host trace storage остаётся отдельным.

Без scheduler descriptors/resources новые additions равны нулю; прежние stream QueueId, current-event outputs и no-event programs сохраняются.

## Последствия

- VM, safe interpreter и Cranelift разделяют одну scheduler semantics и first-touch rollback.
- Pending storage не растёт от числа завершённых events; slot reuse не переиспользует EventId.
- Existing current-event loop/result/backend infrastructure сохраняется, а legacy field names не становятся stable serialized ABI.
- Source notes, automation, sequencer и integrated performance acceptance остаются отдельными подэтапами.

## Проверка

- Hand-written future/current/late dispatch, find/cancel/clear, reschedule и exact IDs/sequences/traces.
- Generated operation sequences сравниваются с independent 8C.1 model, включая slot reuse, policies, rollback и reset.
- Pending state, audio, traces, reports и первый diagnostic совпадают на VM/safe/Cranelift, partitions, optimizers и debug stripping.
- Exact/over event memory и mutation limits, trace-capacity invariance, independent Engines и zero steady-state allocations.
- Full root/adapter debug/release/static corpus; scheduler workloads измеряются отдельно от compile/create согласно task 8C.5.
