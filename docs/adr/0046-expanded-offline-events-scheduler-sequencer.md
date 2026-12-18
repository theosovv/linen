# 0046. Расширенный 8C: typed events, bounded data, scheduler и source sequencer

- Статус: принят как архитектура 8C; preparatory 8C.1 завершён по ADR 0047–0051, production implementation не начата. Следующий production подэтап — 8C.2.
- Дата: 2026-12-18.
- Связанные документы: `SPEC.md` 0.31.0 §4.9, §4.11, §5.10, §5.13, §6.2, §7.12, §9 (8C), §10; ADR 0018–0020, 0024, 0025, 0030, 0037–0041, 0045; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` 0.2.

## Контекст

Исходный roadmap 8C содержал только offline note/gate events, sample positions, отдельный tie-order и reset. Для полезного source sequencer этого недостаточно: нужны typed payloads, обработка нескольких событий на одном sample, future scheduling, bounded state, offline automation и воспроизводимый reset.

Пользователь выбрал расширенный 8C с полной последовательностью 8C.1–8C.8 перед 8D. Основная цель — общий event transport без musical semantics в Kernel и алгоритмы notes/automation/sequencer на Linen. MIDI и realtime device input остаются post-0.1.

Текущий язык имеет мономорфные inline functions, graph-construction variants, typed scalar execution и DAG/lazy regions без общего runtime loop. Поэтому generic stdlib, runtime variant payload и bounded folds требуют явных новых контрактов, а не только новых queue operations.

## Варианты

1. **Минимальный note/gate sequencer.** Быстрее, но связывает Kernel с notes и не даёт automation/user payloads. Отклонено.
2. **Host/MIDI-shaped event bus.** Упрощает adapter, но создаёт глобальное состояние, неявный ordering и зависимость DSP semantics от host. Отклонено.
3. **Generic unbounded runtime collections и closures.** Дают привычный API, но нарушают preallocation/resource contracts и усложняют backend ABI. Отклонено.
4. **Только compiler special forms.** Уменьшает frontend scope, но не позволяет писать generic stdlib algorithms на Linen. Отклонено для выбранной source-first цели.
5. **Ограниченные compile-time generics, inline-only reducers и bounded runtime containers.** Сохраняют мономорфный executable, checked resources и generic source stdlib. Выбрано.
6. **Compile-time loop unrolling.** Упрощает control flow, но делает graph/code size линейным от capacity. Отклонено в пользу bounded CFG loops.
7. **Полный transactional rollback всех DSP states.** Даёт единую модель, но требует журнала всего execution state и меняет текущий VM contract. Отклонено; выбран event/control journal плюс существующие per-node guards.
8. **MIDI note numbers в NoteEvent.** Требуют tuning/domain decisions. Отклонено; stdlib NoteEvent содержит frequency/velocity, а note names являются numeric source constants.
9. **Bounded note stack до 8D.** Даёт last-note priority, но приближается к voice management и требует дополнительной capacity policy. Отклонено; выбран один active NoteId.

## Решение

### Compile-time generics и structured runtime values

8C добавляет explicit type/const parameters только для inline functions/event forms с полной мономорфизацией при graph construction. Const `N` статичен и проверяется. Traits, higher-rank types, runtime generics, dynamic dispatch и first-class runtime function values отсутствуют.

Reducer/mapper передаётся как inline-only compile-time аргумент с lexical immutable captures. Capture вычисляется один раз до loop; reducer подставляется в мономорфный bounded CFG и не может escape в runtime value.

Payload допускает `Bool`, `U64`, `Sig`, `Sig64` и конечные вложенные records/variants. Runtime variants получают checked tag/max-payload layout. Exhaustive runtime match вычисляет scrutinee один раз и исполняет только selected arm, включая effects только этой arm. Recursive layouts, runtime strings, containers внутри payload и unknown-size values запрещены.

### `Seq`, `Store` и `Timed`

`Seq<T, N>` — immutable fixed-length runtime sequence. `N` равно фактической длине; elements могут быть runtime values и вычисляются слева направо один раз на frame. Storage preallocated, append/resize/set отсутствуют. Empty `Seq<T, 0>` допускается при явном `T`.

`Store<T, N>` — отдельное mutable fixed-length storage с fresh per-call/per-Engine identity, static initial values, checked `store_get`/`store_set` и deterministic reset. Store mutations входят в event/control journal. Это позволяет реализовать ParameterBank и source pattern state без скрытого heap array.

`Timed<T>` содержит absolute `U64` frame и payload. Source score — `Seq<Timed<T>, N>`:

```linen
let score = [at(0s, first), at(250ms, second), at(u64(480), third)];
```

Duration conversion выполняется при lowering с `round(seconds × sample_rate)`, halves away from zero, finite/nonnegative domain и exact-position limit `2^53−1`. `at` не назначает EventId или insertion sequence.

`seq_get` и Store index errors используют `E4010`; invalid static duration — существующий `E2103`.

### Folds, effect iteration и runtime control flow

`fold_seq`/`fold_events` read-only и возвращают accumulated value. `each_seq`/`each_events` допускают emit/schedule/cancel/reschedule/find/clear/store_set и другие effects. Все формы используют inline-only bodies и bounded CFG loops с фактическим runtime length `0..N`.

Initial/captures вычисляются один раз до loop. Event loops фиксируют ordered batch snapshot при входе; emit/reschedule/clear во время `each_events` не меняет iterations этого snapshot и влияет только на последующие consumers/operations. Accumulator/effects идут в ascending index/sequence order. Первая ошибка останавливает loop с исходным origin; allocations от iterations отсутствуют. Read-only fold запрещает mutations sema/verifier-ом.

### Event streams и dependencies

```text
event input name: Events<T, N>;
event output name: Events<T, N>;
event stream name: Events<T, N>;
```

External input/output объявляются только в entry и попадают в manifest в declaration order. Internal streams могут находиться в modules. Resolved `StreamId`, direction и payload проверяются sema; строковое имя является metadata, а не global identity.

`Events<T, N>` — current-sample batch с per-store ordering. `emit` и `schedule(at == current)` видны downstream на том же sample только через explicit dependency и только operations, предшествующие consumer. Zero-delay cycles запрещены; feedback/delay разрывают циклы по существующим правилам.

Event operations и mutation-dependent reads effectful: optimizer не выполняет их CSE/folding/removal/reordering и не помещает в lazy pure regions.

### Scheduler и идентичность

`Scheduler<T, N>` содержит не более `N` pending future events и отдельный current-due batch capacity `N`, lookup metadata и bounded journal. Доступны:

```text
emit(output, value): ScheduleResult
schedule(scheduler, at: U64, value): ScheduleResult
cancel(scheduler, id: EventId): Bool
reschedule(scheduler, id: EventId, new_at: U64): MutationResult
find(scheduler, id: EventId): Option<Event<T>>
clear(scheduler): U64
events(scheduler): Events<T, N>
```

`EventId` монотонен и уникален внутри Engine. Каждая попытка emit/schedule получает ID до disposition; dropped attempt сохраняет observable ID, reject откатывает cursor вместе с frame. Insertion `sequence` монотонен внутри конкретного stream/scheduler. Порядок внутри store — `(at, sequence)`; EventId для сортировки не используется.

Reschedule сохраняет EventId и получает новый per-store sequence. `clear` удаляет все pending events конкретного scheduler, возвращает count и не меняет current/dispatched occurrences. Для mutation limit это одна scheduler-level operation; journal учитывает bulk rollback всего pending store. Cancel/reschedule/find работают только с pending events.

Late reschedule + drop отклоняет только новую mutation: исходный pending event сохраняет `at`, sequence и payload. Это согласуется с запретом eviction accepted events.

### Policies, atomicity и observability

`reject`, `clamp` и `drop` настраиваются per queue/reason/direction до steady-state; default — `reject`. Overflow не допускает clamp; mutation journal overflow допускает только reject. Drop отбрасывает новое event/mutation и не вытесняет accepted events.

Failed frame откатывает event streams, schedulers, Stores, EventId/sequence cursors, policy counters, report и trace cursor. Failed output не копируется, sample index не продвигается, Engine poisoned до reset. Для oscillator/filter/delay/feedback и остального DSP сохраняются существующие per-node guards и poison/reset; полного DSP-frame journal нет.

`EventReport` содержит fixed saturating counters, first affected и sticky counter-overflow flags. `EventTrace` — host-owned bounded prefix committed occurrences. Current input/emit/schedule записываются на текущем frame; future schedule попадает в trace только при due dispatch, cancelled/cleared/dropped events не записываются, reschedule сам occurrence не создаёт. После capacity новые записи опускаются с sticky overflow/count/first omitted sample; audio, event ordering и diagnostics не меняются. Trace on/off и разные capacities обязаны сохранять semantics.

### Notes, automation и trigger APIs

```text
NoteId = { value: U64 }
NoteEvent =
  | NoteOn  { note_id: NoteId, frequency_hz: Sig, velocity: Sig }
  | NoteOff { note_id: NoteId }
  | NoteReset
```

`frequency_hz` finite `> 0`, velocity finite `[0,1]`; stdlib проверяет domain через checked source operations. `stdlib/notes.ln` может экспортировать `Float` constants вроде `A4 = 440`; MIDI note numbers и обязательная tuning map не добавляются.

`notes.latch_mono(events, initial)` хранит `MonoState` в persistent bounded Store; read-only `fold_mono` выполняет одну transition внутри latch, поэтому active note не пересоздаётся с initial каждый frame. Монофонический reducer хранит один active NoteId. NoteOn заменяет active note и устанавливает started; NoteOff закрывает только совпавший ID и сохраняет последние frequency/velocity для Release tail. Chord выбирает последний NoteOn, но все occurrences остаются в trace. Reducer возвращает final gate+trigger: Off→On даёт `true/true`, On→Off — `false/false`.

Добавляются:

```text
phase_with_reset(reset, frequency)
adsr_with_trigger(gate, trigger, attack, decay, sustain, release)
pm_sine_with_trigger(trigger, frequency, index, modulation)
```

Resettable phase выводит 0 на trigger frame; frequency проверяется до reset/output/update и ошибка оставляет phase unchanged. Trigger ADSR начинает полный Attack с captured current level; final gate=false даёт Release и запрещает trigger Attack. Существующие `phase`, `adsr`, `pm_sine` остаются free-running wrappers с false reset/trigger и сохраняют текущее поведение.

Automation использует `ParameterId`, bounded Store-backed ParameterBank, `Set`, `LinearTo` и `ParameterReset { parameter }`. Ramp position-based: entry frame возвращает captured start, target достигается через `duration` frames, zero duration эквивалентен Set. Новый event прерывает ramp от значения после предыдущих operations того же frame.

### Source sequencer и reset

Sequencer владеет отдельным scheduler и bounded Store. Source reset вызывает `clear` только для своего scheduler, передаёт note/automation reset controls и восстанавливает pattern/NoteId/registration state. NoteReset очищает active NoteId/started, сохраняет последние frequency/velocity и даёт ordinary gate=false/Release; ParameterReset отменяет ramp и восстанавливает initial value.

Source reset не откатывает committed history и не заменяет полный DSP reset. Engine reset независимо очищает audio/event/Store/scheduler/IDs/report/trace/pattern state и повторяет fresh Engine при повторной подаче external inputs.

### Подэтапы

Полный 8C разделён на обязательные последовательные задачи:

1. 8C.1 — semantics, ADR и independent oracle.
2. 8C.2 — generics, structured payload, Seq/Store/Timed и event declarations.
3. 8C.3 — bounded CFG folds/each и runtime match.
4. 8C.4 — current events, emit, policies и offline trace.
5. 8C.5 — full scheduler и clear.
6. 8C.6 — stdlib events/notes/automation и trigger APIs.
7. 8C.7 — source pattern+automation sequencer и source reset.
8. 8C.8 — integrated hardening, performance и разблокировка 8D.

Каждый подэтап получает отдельный task/allowlist, SPEC/ADR updates и acceptance report. Текущее решение не реализует их заранее.

## Последствия

- 8C становится самостоятельной серией языковых и runtime изменений, а не одним небольшим sequencer builtin.
- Generic source stdlib сохраняется мономорфной после compilation; runtime generic ABI и closures не требуются.
- VM, safe interpreter и Cranelift получают bounded CFG, structured payload и effectful event operations с общей verifier/resource моделью.
- Event/control journal увеличивает checked memory, но не требует транзакционного журнала всего DSP state.
- Один active NoteId определяет монофонический acceptance до 8D и не создаёт скрытую полифонию.
- ADR 0040 сохраняется: production VM retirement выполняется только после 9C.
- Preparatory 8C.1 завершён; следующий production slice — 8C.2. Наличие этого ADR и independent oracle не означает работающие events, scheduler или sequencer.

## Проверка

- Independent reference моделирует time/order, scheduler operations, Store, policies, trace overflow, reset и monophonic/automation traces без production calls.
- Fixed vectors покрывают sample 0/block boundaries, simultaneous events, reschedule/drop, clear, rollback, source reset и Off→On/On→Off.
- Generated operation sequences проверяют IDs, ordering, slot reuse, capacity, partitions, reset и memory invariants.
- Type/layout tests покрывают monomorphization, nested variants, selected arms, Seq/Store/Timed и invalid directions/reducers.
- VM/safe/Cranelift сравнивают audio, trace, pending state, Stores, reports и первый diagnostic.
- Trace on/off/capacities, `None`/`Baseline`, debug stripping и independent Engines сохраняют semantics.
- Каждая 8C.x task заранее фиксирует exact benchmark graph/payload/capacities/density/repetitions; performance acceptance является commit-bound.
- Полный root/adapter debug/release/static/doctest/rustdoc corpus обязателен перед разблокировкой 8D.
