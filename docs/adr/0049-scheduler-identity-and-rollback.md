# 0049. Bounded scheduler, zero-based identity и first-touch rollback

- Статус: принят; production 8C.2 с Store rollback и 8C.4 с current-event rollback завершены, реализация scheduler назначена 8C.5.
- Дата: 2026-12-18.
- Связанные документы: `SPEC.md` 0.32.0 §4.11, §6.2, §7.12, §9 (8C), §10; ADR 0021, 0029, 0038, 0046–0048, 0050.

## Контекст

Scheduler должен поддерживать simultaneous events, cancel/reschedule/find/clear и slot reuse без зависимости от block size. ADR 0046 не задавал начальные IDs, due sequence, mutation accounting и точную bounded rollback модель.

## Варианты

1. EventId как array index либо global sorting key. Нарушает identity после slot reuse и per-store ordering. Отклонено.
2. One-based IDs и новый sequence при каждом dispatch. Добавляет cursor updates и меняет tie-order без операции reschedule. Отклонено.
3. Unbounded history/full DSP transaction. Нарушает memory contract и расширяет существующий DSP poison model. Отклонено.
4. Per-Engine EventId, per-store sequence и first-touch event/control checkpoints. Сохраняет identity/order и bounded rollback. Выбрано.

## Решение

### Identity и order

`EventId` и per-store `sequence` начинаются с `0`. `EventId` общий для всех streams/schedulers одного Engine; sequence независим в каждом stream/scheduler. `QueueId` следует deterministic resolved declaration order, `SchedulerId` — fresh graph-construction instantiation order. Reset возвращает оба cursor-а к нулю.

Cursor хранит `next: U64` и `exhausted: Bool`. Allocation при `exhausted=false` возвращает `next`, после чего либо увеличивает его, либо устанавливает exhausted после выдачи `u64::MAX`. Следующая попытка возвращает `E4012`; wraparound/reuse отсутствует. Все U64 values, включая 0 и MAX, допустимы.

Каждая source попытка emit/schedule получает EventId до late/capacity disposition. Dropped attempt сохраняет observable ID в result, но не получает sequence и не создаёт occurrence. Reject откатывает cursor вместе с frame. Reschedule не создаёт EventId и получает новый sequence только при фактической mutation.

Due dispatch сохраняет EventId и последний pending/reschedule sequence, не выделяет новых IDs/sequences и переносит event в current batch. Order внутри store — `(at ASC, sequence ASC)`; EventId sorting запрещён. `new_at == old_at` всё равно является successful reschedule и получает новый sequence.

### Operations и disposition

```text
Event<T> { id: EventId, at: U64, sequence: U64, payload: T }
Timed<T> { at: U64, payload: T }
ScheduleResult { id: EventId, disposition: ScheduleDisposition }
MutationResult { id: EventId, disposition: MutationDisposition }

Pending
Current
Clamped { reason, original_at }
Dropped { reason }
Missing
```

`ScheduleDisposition` не содержит Missing; `MutationDisposition` используется reschedule и включает Missing. `Clamped.original_at` сохраняет requested position, а Event содержит фактический `at`. `Dropped(reason)` не является silent success. `find` возвращает `Option<Event<T>>` (`Some`/`None`), cancel — Bool, clear — U64 count.

Для found pending event:

- future → future сохраняет slot, ID/payload и обновляет at/sequence без новой pending capacity;
- future → current требует свободный current slot и перемещает event;
- future → past применяет late policy;
- successful future/current reschedule создаёт один current dispatch trace record; сам reschedule не добавляет второй record;
- dropped reschedule по любой причине сохраняет исходный pending event с прежними at/sequence/payload; reject откатывает весь frame.

Cancel/remove, successful dispatch и clear освобождают pending slots. Clear считается одной scheduler-level mutation независимо от count, включая empty clear, и не меняет current/dispatched occurrences. Cancel/find/reschedule для current/dispatched/cancelled ID возвращают false/None/Missing.

### Mutation budget и error priority

`max_event_mutations_per_frame` допускает 0 и проверяется на каждом frame. Одну mutation учитывают:

- каждый вызов emit/schedule/cancel/reschedule/clear/store_set, включая missing, empty и drop;
- каждое dispatched host input occurrence, включая host drop/clamp;
- каждый due scheduler occurrence.

`find`, `events`, seq/store get, folds и trace overflow не расходуют budget. Reset и host pre-dispatch rejection находятся вне frame. Trace append/cursor accounting входит в frame checkpoint, но не является отдельной source mutation.

Для source operation действует порядок:

1. Structural/index/domain validation непосредственной operation (`E4010` и checked source domain errors).
2. Mutation budget (`E4011`).
3. EventId allocation для emit/schedule (`E4012`).
4. Late policy, затем current/pending capacity (`E4007`/`E4009`).
5. Sequence allocation при фактической insertion (`E4012`) и mutation.

Reschedule пропускает шаг 3. Любая ошибка откатывает все предыдущие шаги frame. Clamp/drop не подменяют mutation/identity errors.

### Frame transaction

В начале frame ephemeral current batches предыдущего sample очищаются, затем создаётся logical event/control checkpoint. External inputs обрабатываются до due schedulers, после чего source graph выполняется в verified effect order. Successful commit передаёт trace records и только затем увеличивает absolute sample index.

При первом mutation каждого stream/scheduler/Store в frame сохраняется его полное pre-frame состояние. Engine cursors, report и trace cursor сохраняются один раз. Повторные mutations используют тот же checkpoint; clear не требует per-element undo. Worst-case journal равен одному полному snapshot всех event/control collections плюс fixed cursor/report/trace metadata и заранее включается в `max_event_memory_bytes`.

Любая source runtime error, включая позднюю DSP/nonfinite ошибку:

- восстанавливает pending/current collections, Stores, IDs/sequences, policy counters, report и trace cursor;
- сохраняет mutations ранее committed frames;
- не копирует failed audio output и не продвигает sample index;
- делает Engine poisoned до reset.

Host pre-dispatch reject обрабатывается по ADR 0050 без checkpoint mutation/poison. Полного rollback oscillator/filter/delay/feedback state нет; существующие per-node guards и poison/reset сохраняются. Reference MAY использовать полный test-only snapshot как эквивалент first-touch checkpoints.

## Последствия

- Slot reuse не переиспользует EventId, а due dispatch не меняет tie-order.
- Uniform mutation accounting включает no-op/missing/drop и не зависит от disposition.
- First-touch checkpoint ограничивает journal статической worst-case memory и естественно поддерживает bulk clear.
- Physical implementation может заменить snapshot эквивалентным scratch при доказанном resource/semantic parity.

## Проверки

- Explicit IDs 0/1, equal payloads с разными IDs, MAX/exhaustion и reset.
- Future dispatch/find Missing, cancel found/missing, clear count/current preservation.
- Future/future, future/current, future/past reschedule, tie-order и original-preserving drop.
- Exact/over mutation budget с due/host/source operations, late error rollback cursors/Stores/report/trace.
- Generated operation sequences, slot reuse, partitions, reset и independent Engines; production backend parity в 8C.4/8C.5.
