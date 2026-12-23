# Linen 8C — typed events, scheduler и source sequencer

> Детальный architectural contract расширенного 8C. Единый нормативный источник правды для языка, diagnostics, execution и roadmap — корневой `SPEC.md`. Этот документ фиксирует согласованную с пользователем целевую архитектуру и декомпозицию; перенос деталей в `SPEC.md` и detailed ADR выполняется при старте соответствующего 8C.x. До отдельной задачи и точного allowlist документ не разрешает production-изменения.

- Версия документа: 0.7.
- Дата: 2026-12-21.
- Репозиторий: `https://github.com/theosovv/linen`.
- Проверенный baseline: `1fcac3d8c3259d444ccd8dcc2a8800b8a6eb84de`, `SPEC.md` 0.30.0.
- Текущая нормативная редакция: `SPEC.md` 0.38.0 и ADR 0046–0055.
- Baseline implementation: 8A, 8B и production 8C.2–8C.6 завершены; stdlib events/notes/automation и trigger APIs реализованы и приняты.
- Статус: 8C.1 semantics/oracle и production 8C.2–8C.7 завершены. Следующий production подэтап — 8C.8 по отдельной задаче и allowlist.

## 1. Зафиксированные решения

| Решение | Выбранный контракт |
|---|---|
| Общий объём | Расширенный offline-first 8C: typed events, automation, offline input/output, scheduler и source sequencer. Полный 8C.1–8C.8 обязателен перед 8D. |
| Типовая модель | Typed payload из scalar values и конечных вложенных records/variants. Kernel не знает MIDI, ноты, parameter names или musical patterns. |
| Generics | Ограниченные compile-time type/const parameters и полная мономорфизация. Traits, higher-rank types, runtime generics и runtime function values отсутствуют. |
| Reducers | Reducer/mapper может передаваться только как inline-only compile-time аргумент с lexical captures. Он подставляется в bounded loop и не становится runtime closure. |
| Structured execution | Runtime variants имеют checked tag/layout; exhaustive runtime match вычисляет scrutinee и исполняет только selected arm. |
| `Seq<T, N>` | Fixed-length immutable runtime sequence. Длина/layout статичны, elements могут быть runtime values, storage preallocated. |
| `Store<T, N>` | Отдельное fixed-length mutable preallocated storage с checked get/set и deterministic reset. Не растёт и не заменяется immutable `Seq`. |
| Folds/loops | `fold_seq`/`fold_events` read-only; `each_seq`/`each_events` effectful. Все формы inline, bounded и используют runtime CFG loop `0..N`, а не runtime closures или обязательную полную развертку. |
| Offline score | `Seq<Timed<T>, N>` записывается как `[at(0s, value), at(250ms, other)]`. `at` также принимает explicit `U64` frame. EventId/sequence назначаются только при emit/schedule. |
| Streams | `event input/output/stream` declarations имеют resolved identity и checked direction. External input/output объявляются только в entry. |
| Scheduler | Bounded single-event storage с `schedule`, `cancel`, `reschedule`, `find`, `clear`; repeat и musical patterns находятся в stdlib. |
| Идентичность | `EventId` монотонен внутри Engine; insertion `sequence` монотонен внутри конкретного stream/scheduler. `NoteId` и будущий `VoiceId` — отдельные домены. |
| Order | Внутри stream — `(at, sequence)`. Cross-stream ordering существует только в явном merge с source priority. |
| Reschedule | Сохраняет `EventId`, получает новый per-store sequence. Late reschedule + `drop` сохраняет исходный pending event без изменений. |
| Policies | Явные `reject`/`clamp`/`drop`, настраиваемые до steady-state per queue/reason/direction. Default — `reject`. |
| Atomicity | Полный rollback event streams/schedulers/Stores/IDs/counters/report на failed frame. DSP сохраняет существующие per-node guards и poison/reset; полного DSP-frame journal нет. |
| Trace | Bounded prefix committed occurrences. Overflow останавливает дальнейшую запись, сохраняет sticky flag/count/first sample и не меняет audio/event semantics. |
| Notes | `NoteOn { note_id, frequency_hz, velocity }`, `NoteOff { note_id }`. Нотные имена — обычные source constants с numeric frequency, не MIDI note numbers. |
| Монофония 8C | Один active `NoteId`: NoteOn заменяет ноту и делает retrigger; NoteOff закрывает только совпавший active ID. Chord даёт последний NoteOn. |
| Retrigger | Note reducer выдаёт final gate + trigger. `adsr_with_trigger` и `pm_sine_with_trigger` добавляются отдельно; текущие free-running APIs сохраняются. |
| Source reset | Sequencer владеет отдельным scheduler, вызывает `clear` и передаёт reset controls note/automation reducers. Engine reset независимо очищает всё execution state. |
| Execution | VM/safe/Cranelift parity, independent oracles, reset/poison/resource/allocation contracts и block partition invariance обязательны для каждого event-capable подэтапа. |
| VM retirement | ADR 0040 не меняется. Generic VM остаётся Core/CLI default до отдельного pre-0.1 RC retirement после 9C. |

## 2. Видение

8C превращает события в такую же строгую часть execution contract, как audio state:

```text
Пользовательские records/variants и timed source data
        ↓
Typed bounded events
        ↓
Sample-accurate scheduler
        ↓
Notes / automation / user control
        ↓
Source sequencer и собственные инструменты на Linen
```

Одна модель обслуживает:

- note-on/note-off и последующую полифонию 8D;
- parameter set и parameter ramps;
- offline musical patterns;
- пользовательские triggers и control messages;
- будущий MIDI adapter без изменения базовой semantics;
- будущий host transport без помещения host API в Kernel.

Обязательные инварианты:

- время выражено целочисленной absolute sample position;
- одновременные события имеют стабильный порядок и не сворачиваются в одно значение;
- block size не меняет результат;
- память ограничена заранее;
- ошибочный frame не оставляет частичных event/control mutations;
- reset восстанавливает IDs, scheduler, Stores, patterns и counters;
- supported execution paths дают одинаковые event trace, audio и diagnostics при одинаковой config.

### Канонический source-пример

Следующий пример показывает выбранный surface contract. Он описывает будущую функциональность и не заявляет текущую поддержку parser/stdlib.

```linen
use "stdlib/constants.ln" as constants;
use "stdlib/envelopes.ln" as envelopes;
use "stdlib/notes.ln" as notes;
use "stdlib/oscillators.ln" as oscillators;
use "stdlib/sequencers.ln" as sequencers;

let first = notes.NoteId { value: u64(1) };
let second = notes.NoteId { value: u64(2) };
let score = [
  at(0s, notes.NoteOn {
    note_id: first,
    frequency_hz: notes.A4,
    velocity: 0.8,
  }),
  at(250ms, notes.NoteOff { note_id: first }),
  at(250ms, notes.NoteOn {
    note_id: second,
    frequency_hz: 660,
    velocity: 0.7,
  }),
  at(500ms, notes.NoteOff { note_id: second }),
];

let pending = scheduler<notes.NoteEvent, 16>();
let registration = sequencers.schedule_score(pending, score);
let state = notes.latch_mono(events(pending), notes.mono_idle(notes.A4));

let envelope = envelopes.adsr_with_trigger(
  state.gate,
  state.trigger,
  0.01,
  0.05,
  0.7,
  0.1
);
let modulator_phase = phase_with_reset(state.trigger, state.frequency_hz * 2);
let modulation = narrow(sin64(modulator_phase * constants.TAU));
let out = oscillators.pm_sine_with_trigger(
  state.trigger,
  state.frequency_hz,
  1.5,
  modulation
) * envelope * state.velocity * 0.2;

render 1s;
```

`NoteId { value: U64 }` — stdlib nominal record. `notes.A4` — exported `Float` constant со значением `440`; именованные ноты не являются отдельным compiler type или MIDI mapping.

## 3. Скоуп

### 3.1. Входит в полный 8C

1. Ограниченные compile-time generics и inline-only reducer/mapper arguments.
2. Typed payload из scalar values и конечных вложенных records/variants, включая exhaustive runtime match.
3. Fixed-length immutable `Seq<T, N>` и mutable `Store<T, N>`.
4. `Timed<T>`, duration/frame `at(...)` и source offline scores.
5. Bounded CFG loops, read-only folds и effectful iteration.
6. Current-sample bounded event batches и typed stream directions.
7. Offline host event input и bounded host-readable event trace без stable serialization.
8. Same-frame `emit` с deterministic EventId/order.
9. Future scheduler с `schedule`, `cancel`, `reschedule`, `find`, `clear`.
10. `reject`/`clamp`/`drop` policies и bounded observability.
11. Stdlib note events, parameter events, latch/smoothing и event transforms.
12. Explicit ADSR/PM trigger variants.
13. Source pattern+automation sequencer с source reset.
14. Independent reference event model, generated sequences, full backend/resource/performance acceptance.

### 3.2. Не входит

- MIDI backend, OS MIDI input/output и MIDI-specific semantics в Kernel.
- Realtime CPAL device event input; fake-realtime остаётся проверкой общего Engine contract.
- Polyphony, voice allocation/stealing и voice-scoped probes — 8D/9A.
- GUI, piano roll, clip launcher и VST3.
- Stable serialized score/event format, project files и versioning serialized ABI.
- Tempo maps, PPQN, musical bars, scene arrangement и time stretching.
- Repeating timers внутри generic scheduler; repeat принадлежит stdlib.
- Event dependency graphs, cron и отдельная cross-event transaction subsystem.
- Dynamic heap arrays, GC, unbounded queues, runtime closures и escaping function values.
- Общая система runtime generics, traits, higher-rank types и dynamic dispatch.
- SIMD, новый backend, расширение target matrix и изменение JIT/AOT strategy.
- Полный rollback произвольного DSP state на failed frame.
- MIDI note-number domain или обязательная tuning table в NoteEvent.
- FM-01/FM-02 final RC acceptance и заявления production-grade polyphony.

## 4. Термины

| Термин | Нормативное значение |
|---|---|
| `Event<T>` | Occurrence с payload `T`, `EventId`, absolute `at: U64` и per-store insertion `sequence: U64`. |
| `Timed<T>` | Static source value `at + payload` до назначения EventId/sequence. |
| `Events<T, N>` | Упорядоченный bounded batch не более чем `N` событий текущего sample. Не future queue. |
| `Scheduler<T, N>` | Generic bounded storage не более чем `N` pending events плюс bounded current-due batch. |
| `Seq<T, N>` | Immutable runtime sequence ровно `N` значений со static length/layout и preallocated storage. |
| `Store<T, N>` | Mutable fixed-length storage ровно `N` значений с checked get/set и initial/reset values. |
| `EventId` | Детерминированный `U64` identity попытки emit/schedule и соответствующего accepted occurrence внутри одного Engine. |
| `sequence` | Порядок вставки в конкретный stream/scheduler. Reschedule выдаёт новое значение в том же store. |
| `at` | Absolute zero-based sample/frame position на общей Engine timeline. |
| `NoteId` | Stdlib identity ноты от NoteOn до завершения её lifecycle. Не равен обязательно `EventId`. |
| `EventTrace` | Host-side bounded prefix committed occurrences с absolute positions. Не stable file format. |
| `Late` | Попытка вставить событие с `at < current_sample`. `at == current_sample` не late. |
| `OutOfOrder` | Нарушение входного offline stream ordering contract host-ом. Internal reschedule сам по себе не OutOfOrder. |
| `Overflow` | Превышение declared current-batch, pending-store или mutation capacity. |
| `reject` | Отклонить операцию; source runtime failure poison Engine, host pre-dispatch rejection не изменяет Engine state. |
| `clamp` | Принять событие с детерминированным исправлением времени/порядка и увеличить report counters. |
| `drop` | Отбросить новое event или новую mutation без eviction уже принятых events и увеличить report counters. |

## 5. Архитектура

```text
Source score / offline host events
          │
          ▼
Input validation + checked time lowering
          │
          ▼
Absolute sample timeline
  (at, per-store sequence, Engine EventId)
          │
          ├──────────────────────────────┐
          ▼                              ▼
Current Events<T, N>             Scheduler<T, N>
current-sample batch             pending single events
          │                              │
          │ due dispatch                 │ schedule/cancel/reschedule/find/clear
          │◄─────────────────────────────┘
          ▼
fold_events / each_events / source reducers
          │
          ├──→ stdlib notes → gate+trigger/ADSR/PM → DSP
          ├──→ stdlib automation → parameter state/ramps
          ├──→ user event algorithms
          └──→ source pattern sequencer → emit/schedule
          │
          ▼
Audio output + bounded EventTrace + bounded EventReport
```

Execution implementations:

```text
Typed module graph → bytecode VM ───────────────┐
Typed module graph → FrameKernelIr → safe ──────┼→ common semantic corpus
ExecutableProgram → FrameKernelIr → Cranelift ──┘
```

### 5.1. Принципы

1. **Kernel переносит typed data, не музыкальные решения.** `NoteOn`, MIDI status, cutoff, ADSR и step pattern не являются Kernel descriptors.
2. **Все динамические ресурсы bounded.** Ни event count, ни reset, ни resettable history не выделяют память лениво.
3. **Block — не semantic unit.** Event batch и capacities привязаны к sample/pending store, а не к размеру host block.
4. **Нет скрытых callbacks.** Scheduler не вызывает host functions и не исполняет JIT во время dispatch.
5. **Нет неявного global event bus.** Каждый event stream/store имеет resolved typed identity и явные dependencies.
6. **Event operations упорядочены внутри frame.** `find`, `fold_events` и mutations видят предыдущие успешные operations того же frame в source/verified dependency order.
7. **Failed frame атомарен для event/control state.** Scheduler, Stores, output batches, IDs и policy counters откатываются к началу failed frame.
8. **DSP rollback не расширяется неявно.** Существующие per-node guards, отсутствие failed output, poison и reset сохраняются; общего журнала всех oscillator/filter/delay/feedback states нет.
9. **Stdlib — основной dogfooding слой.** Notes, automation, repeat и sequencer не получают algorithm-specific native shortcuts.
10. **Event operations effectful.** `emit`, scheduler/store mutations и mutation-dependent `find` не участвуют в CSE/folding/lazy pure regions и не переупорядочиваются optimizer-ом.

## 6. Типовая и resource model

### 6.1. Compile-time generics и inline-only functions

8C добавляет ограниченные explicit type parameters и const parameters для inline functions/event forms:

```linen
let second = <T, const N: U64>(input: Seq<T, N>, index: U64): T =>
  seq_get(input, index);
let answer = second<Sig, 3>([0.1, 0.2, 0.3], u64(1));
```

`const` — contextual keyword только в generic parameter list. Вызов содержит полный список type/const arguments либо опускает его целиком при однозначном выводе; partial list запрещён. Constructors без value arguments требуют явного списка. Подробности приняты ADR 0047.

- каждый вызов полностью мономорфизируется при graph construction;
- const parameter `N` является checked nonnegative static integer и не становится runtime value;
- type inference выводит аргументы вызова из явных parameters/literals, но не добавляет общий HM inference;
- recursive generic layout, higher-rank types, trait bounds, runtime type erasure и dynamic dispatch запрещены;
- generic functions не являются first-class runtime values.

Reducer/mapper передаётся только как inline-only compile-time аргумент:

```text
(state, event) => expression
```

Он может читать lexical immutable captures, мономорфизируется вместе с вызовом и подставляется в bounded loop. Capture вычисляется один раз до loop. Reducer нельзя сохранить в payload/Seq/Store, вернуть как value или передать в runtime host. Runtime closure, allocation и dynamic dispatch отсутствуют.

### 6.2. Event payload и runtime structured values

`EventPayload` — compiler-recognized категория типов с конечным static layout:

- `Bool`, `U64`, `Sig`, `Sig64`;
- nominal records из допустимых payload fields;
- nominal variants из допустимых payload fields;
- вложенные records/variants с checked finite layout.

Не допускаются:

- `Events`, `Scheduler`, `Seq`, `Store` или `Timed` внутри payload первой версии;
- audio buffers, runtime function values, host pointers и `ExecutableProgram`;
- recursive payload layout;
- runtime strings и неограниченные collections;
- неизвестный на момент lowering размер.

`Sig` хранится как `f32`, `Sig64` — как `f64`. Runtime variant хранит checked tag и максимальный aligned payload layout. Runtime match сохраняет nominal `TypeId`/`VariantId`/`FieldId`, проверяет exhaustiveness и допускает только valid constructors/patterns:

1. scrutinee вычисляется один раз;
2. выбирается ровно одна arm;
3. bindings arm материализуются из checked payload;
4. исполняется только selected arm, включая её effects в source order;
5. невыбранные arms не выполняют instructions, errors или mutations.

Numeric payload проверяется consumer-ом на finite/domain до изменения собственного state. Generic transport не считает floats автоматически валидными musically. EventTrace сравнивает floating payload по сохранённым bit patterns, поэтому NaN transport не превращается в host equality ambiguity.

### 6.3. `Seq<T, N>`

`Seq` — fixed-length immutable runtime sequence:

- `N` равно фактической длине и известно после graph construction/lowering;
- elements могут быть runtime values допустимого static layout;
- element expressions вычисляются слева направо ровно один раз на frame;
- sequence storage preallocated для каждого Engine/concrete instance;
- после construction values read-only до следующего evaluation of the same sequence expression;
- append, resize, heap growth и mutation через audio callback отсутствуют;
- map/transposition создаёт новый bounded result со statically accounted storage либо применяется во время fold;
- `N = 0` допускается для `Seq`, `Store`, `Events` и `Scheduler`; empty sequence требует явного payload type, empty Store не имеет valid index, empty event storage принимает только overflow disposition;
- empty fold возвращает initial, each не вызывает body.

Модельный синтаксис:

```linen
let steps: Seq<U64, 4> = [u64(60), u64(64), u64(67), u64(72)];
let empty: Seq<Sig, 0> = [];
```

Десятичные `U64` literals не добавляются: используются существующие hex literals или checked `u64(Float)`.

Базовые операции:

```text
seq_get(sequence, index: U64): T
fold_seq(sequence, initial, inline_reducer): R
each_seq(sequence, inline_body): effectful bounded iteration
```

`seq_get` вне `0..N` возвращает `E4010` и не читает память за пределами storage. `fold_seq` read-only; `each_seq` допускает event/store/DSP effects в source order.

### 6.4. `Store<T, N>`

`Store` — отдельное mutable fixed-length storage для ParameterBank, source pattern state и других bounded control algorithms:

```text
store_from_seq(initial: Seq<T, N>): Store<T, N>
store_get(store, index: U64): T
store_set(store, index: U64, value: T): T
```

- `store_from_seq` создаёт fresh per-call/per-Engine state; initial sequence обязана содержать graph-construction initial values;
- shared binding сохраняет resolved store identity; separate calls создают independent state;
- `store_get`/`store_set` проверяют index и возвращают `E4010` до mutation;
- `store_set` возвращает сохранённое value и не выделяет память;
- length остаётся `N`; append/remove/resize отсутствуют;
- Engine reset восстанавливает initial values без allocation;
- Store mutations включаются в failed-frame event/control journal.

Static `Seq` не получает скрытого `set`: immutable и mutable APIs намеренно разделены.

### 6.5. `Timed<T>` и offline score

`Timed<T>` содержит absolute `at: U64` и payload `T`, но ещё не содержит EventId/sequence:

```text
at(duration_literal, value): Timed<T>
at(frame: U64, value): Timed<T>
```

Duration form допускает существующие `s`/`ms` suffixes и переводится во frames при lowering с выбранным sample rate:

- seconds обязаны быть finite и `>= 0`; `-0` нормализуется к frame 0;
- `round(seconds × sample_rate)`, halves away from zero;
- rounded position обязана быть точно представимой и не превышать `2^53−1`;
- invalid duration использует существующий `E2103` с primary duration literal;
- explicit `U64` frame уже точен и не проходит float conversion.

Offline score — обычный `Seq<Timed<T>, N>`. Он не является serialized format и не назначает EventId/sequence до emit/schedule. `each_seq` может зарегистрировать score через scheduler; stdlib выполняет это только по явному lifecycle contract, без повторной регистрации на каждом frame.

### 6.6. `Events<T, N>` и stream declarations

Текущий batch:

- содержит только события одного absolute sample;
- хранит порядок по per-store `sequence`;
- имеет static/initialization-time capacity `N`, не зависящую от block size;
- допускает read-only `fold_events` и effectful `each_events`;
- не предоставляет ручной indexed access как высокоуровневый API.

Surface declarations:

```text
event input name: Events<T, N>;
event output name: Events<T, N>;
event stream name: Events<T, N>;
```

Правила:

- external `input`/`output` допускаются только в entry и попадают в deterministic manifest в declaration order;
- internal `stream` разрешён в modules и не появляется в host manifest без явного entry output;
- external input read-only для program; output принимает `emit` и downstream folds;
- resolved `StreamId`, а не строковое имя, определяет identity; duplicate/invalid declarations получают source diagnostic;
- consumer имеет явную dependency на stream и видит только успешные emissions, предшествующие consumer в verified source/dependency order;
- последующие emit не изменяют уже вычисленный consumer result;
- zero-delay cycles отклоняются; разрыв цикла использует существующие feedback/delay semantics.

Scheduler предоставляет `events(scheduler)` как read-only view своего current-due batch. `each_events` допускает emit/schedule/cancel/reschedule/find/clear/store_set и другие effects; `fold_events` только читает batch и возвращает accumulated value.

### 6.7. `Scheduler<T, N>`

Scheduler владеет:

- pending store с capacity `N` future events;
- current-due batch с capacity `N`;
- ordered lookup metadata;
- per-store sequence cursor и доступ к Engine-wide EventId cursor;
- bounded mutation journal/scratch для failed-frame rollback.

`N` относится независимо к pending capacity и current-due capacity, а не к числу всех когда-либо созданных событий. Due events извлекаются из pending до source graph. Successful dispatch/cancel освобождает slot. Current schedule/emissions используют оставшуюся current-batch capacity и могут получить overflow после полного due batch; скрытого второго неограниченного batch нет.

Первая реализация MAY использовать bounded linear scan для `find`/cancel/reschedule/clear. Hash map, lazy allocation и pointer identity не требуются. Performance измеряется отдельно и не оправдывает semantic shortcuts.

### 6.8. Resource accounting

ADR 0047 фиксирует target-independent logical ABI: `Bool` — 1/1, `Sig` — 4/4, `U64`/`Sig64`/`EventId` — 8/8 size/alignment, variant tag — u32. Records выравнивают fields в declaration order; variants используют tag и максимальный aligned payload union. `Event<T>` содержит три U64 metadata words и aligned payload, `Timed<T>` — `at` и payload. Exhaustion cursor занимает 16 bytes.

```text
seq_live_bytes(T, N)       = N × size(T)
store_live_bytes(T, N)     = 2 × N × size(T)
batch_live_bytes(T, N)     = 24 + N × size(Event<T>)
scheduler_live_bytes(T,N)  = 32 + 2 × N × size(Event<T>)
report_bytes               = 16 + 24 × queue_reason_entries
event_loop_bytes(T, N, R)  = 16 + N × size(Event<T>) + accumulator(R) + reducer locals
journal_bytes              = один worst-case pre-frame snapshot event/control collections
                             + fixed cursor/report/trace metadata
```

Resource verifier учитывает:

- padding/alignment и максимальный variant payload;
- independent Engines и fresh per-call instances;
- scheduler current-due batch и event-loop snapshots;
- first-touch failed-frame checkpoints для streams/schedulers/Stores/IDs/counters;
- bounded CFG loop frames и inline reducer locals;
- host-independent Engine allocations;
- combined event + existing state/delay/register memory;
- bounded host trace отдельно от Engine working memory.

Все formulas используют checked arithmetic; invalid static capacity/overflow получает `E2308`. `max_event_memory_bytes` при превышении возвращает `E4013`, combined existing non-delay VM + event memory сохраняет `E4005`, delay — `E4004`. `max_event_mutations_per_frame` допускает 0. `EngineConfig` получает event limits только вместе с реальной реализацией, без placeholder fields заранее.

## 7. Время, порядок и frame lifecycle

### 7.1. Absolute time

- `at` — `U64` absolute zero-based sample/frame index.
- Offline fresh Engine начинает `current_sample = 0`.
- `at == current_sample` означает текущий frame и не является late.
- `at > current_sample` создаёт pending scheduled event.
- `at < current_sample` запускает configured late policy.
- Seconds/beats преобразуются в `U64` только явным checked source/host contract. Generic scheduler не округляет floats.

### 7.2. Order key

Канонический order внутри event stream/store:

```text
(at ASC, per-store sequence ASC)
```

`EventId` не используется для сортировки. Note-off не получает Kernel priority перед note-on. Музыкальный off-before-on задаётся порядком source operations или явным stdlib transform.

Несколько событий на одном sample обязательны. Chords, simultaneous automation и off/on не сворачиваются в одно значение. Cross-stream global ordering не создаётся скрыто. Merge двух streams выполняется stdlib/host операцией с deterministic source priority и сохранением порядка внутри каждого source.

### 7.3. Frame order

Для каждого successful frame:

1. Установить `current_sample` без продвижения следующего значения.
2. Получить external events для текущего sample.
3. Извлечь due events из schedulers в их current-due batches.
4. Выполнить source graph в verified dependency order, включая folds/each, emit и scheduler/store operations.
5. Вычислить audio output и next persistent state.
6. Проверить event operations, output и persistent state.
7. Атомарно зафиксировать event/control mutations текущего frame.
8. Передать committed occurrences в bounded host EventTrace, если он включён.
9. Только после успеха продвинуть absolute sample index.

Это логический порядок наблюдаемых effects, а не разрешение выполнять отдельный global scheduler pass в обход graph dependencies.

`emit` и `schedule(at == current_sample)` создают событие текущего frame. Downstream consumer с явной dependency видит его на том же sample. Событие не получает скрытую задержку в один sample.

`schedule(at > current_sample)` ставит событие в pending store. `cancel` и `reschedule` работают только с pending events; уже dispatched/emitted occurrence нельзя отменить задним числом. `clear` удаляет все pending events конкретного scheduler и не меняет current/emitted occurrences.

### 7.4. Failed frame

Любая runtime error, включая event `reject`, DSP nonfinite, sequence bounds и mutation-limit failure:

- не копирует failed-frame audio output;
- не продвигает sample index;
- не оставляет новых scheduled/emitted events failed frame;
- откатывает cancel/reschedule/clear/store_set failed frame;
- откатывает EventId/per-store sequence counters;
- откатывает clamp/drop/trace counters failed frame;
- сохраняет mutations только ранее успешно завершённых frames;
- poison Engine до `reset` по общему contract.

Rollback охватывает event streams, schedulers, Stores и reports. Для остального DSP state сохраняются существующие per-node guards и poison/reset; transactional rollback всех audio nodes не добавляется.

Pre-dispatch host input validation error происходит до frame и не poison Engine. Он не обязан совпадать с source runtime failure по Rust error type, но обязан сохранять reason, queue identity и absolute position.

## 8. EventId, schedule и scheduler API

### 8.1. Identity и cursors

- `EventId` и per-store sequence начинаются с `0`; EventId общий для всех streams/schedulers этого Engine.
- Cursor содержит `next` и `exhausted`; MAX допустим, следующая попытка получает `E4012`, reset возвращает cursor к 0.
- Каждая новая попытка `emit`/`schedule` получает следующий ID до disposition. Dropped attempt имеет observable ID, но не pending/current event.
- `sequence` назначается при фактической вставке в конкретный stream/scheduler и монотонен только внутри него.
- Due dispatch сохраняет EventId и последний pending/reschedule sequence, не выделяя новых значений.
- `reschedule` сохраняет ID и назначает новый sequence в том же scheduler, включая `new_at == old_at`.
- `cancel`/`clear` не создают новый EventId/sequence.
- Drop не создаёт insertion sequence; reject откатывает оба cursor-а вместе с frame.
- Нет wraparound: исчерпание `U64` — `E4012`, а не reuse.
- `reset()` возвращает cursors к initial state после очистки всех queues.
- Два Engines одной program с одинаковыми inputs/config создают одинаковые IDs/order.
- IDs не зависят от block partitioning, pointer addresses, threads, optimizer или hash iteration.
- Host input IDs отображаются в Engine namespace в deterministic input order; исходный host/MIDI identity может сохраняться в payload adapter-ом. Pre-dispatch host rejection происходит до назначения Engine EventId; accepted host occurrences получают IDs в input order.

### 8.2. Модельный source API

```text
emit(output, value): ScheduleResult
schedule(scheduler, at: U64, value): ScheduleResult
cancel(scheduler, id: EventId): Bool
reschedule(scheduler, id: EventId, new_at: U64): MutationResult
find(scheduler, id: EventId): Option<Event<T>>
clear(scheduler): U64
events(scheduler): Events<T, N>
fold_events(events, initial, inline_reducer): R
each_events(events, inline_body): effectful bounded iteration
```

`EventId` — compiler-recognized nominal word type, а не произвольный payload `U64`. `Option<Event<T>>` использует общий runtime variant contract.

`fold_seq`/`fold_events` read-only: reducer не выполняет emit/schedule/cancel/reschedule/clear/store_set, stateful DSP или другие mutations. Checked validation без mutation допускается. `each_seq`/`each_events` выполняет body в ascending index/sequence order и допускает effects.

Для всех loops:

- initial/captures вычисляются один раз до loop;
- фактическое число iterations ограничено runtime length и static `N`;
- `fold_events`/`each_events` фиксируют batch length и ordered entries при входе в loop; emit/reschedule/clear во время `each_events` не добавляет, не удаляет и не переупорядочивает iterations этого snapshot, но меняет последующие consumers/operations по dependency order;
- body/reducer инлайнится для каждой dynamic iteration через общий bounded CFG;
- каждый syntactic stateful DSP call site получает один fresh state на enclosing monomorphized call/Engine и обновляется один раз на фактическую iteration, а не создаёт `N` states;
- active event-loop frame учитывает 16-byte header, `N × size(Event<T>)` snapshot, accumulator и reducer locals;
- accumulator threading и effects идут в ascending order;
- первая ошибка останавливает loop и получает исходный source origin;
- allocations от числа iterations отсутствуют.

### 8.3. Result/disposition

`Event<T>` имеет fields `{ id, at, sequence, payload }`, `Timed<T>` — `{ at, payload }`. `ScheduleResult` и `MutationResult` содержат input/allocated `id: EventId` и typed disposition:

```text
Pending
Current
Clamped { reason, original_at }
Dropped { reason }
Missing
```

Pending означает future store, Current — accepted current batch, Clamped сохраняет requested original_at, Dropped содержит reason, Missing используется только reschedule/find usage; `find` сам возвращает `Option<Event<T>>` с `Some`/`None`.

`emit`/`schedule` не возвращают Missing; `cancel` использует Bool, `find` — Option, `clear` — count. `reject` результата не возвращает: он прерывает frame через diagnostics.

`cancel` возвращает `true` только если pending event найден и удалён. `reschedule` возвращает `Missing`, если ID не найден. `find` читает только pending store; dispatched/emitted/cancelled occurrence не считается pending. `clear` возвращает число удалённых pending events и оставляет current/dispatched history неизменной. Для mutation limit `clear` считается одной scheduler-level operation, включая empty clear; implementation MAY использовать bounded generation/scratch invalidation, а journal обязан поддержать bulk rollback всего pending store.

Каждый вызов emit/schedule/cancel/reschedule/clear/store_set, включая missing/no-op/drop, каждое dispatched host occurrence и каждый due occurrence расходуют одну mutation. `find`, `events`, seq/store get, folds и trace overflow не расходуют budget. Порядок source operation: index/domain validation → mutation budget → EventId для emit/schedule → late → capacity → sequence allocation/insertion. Любая ошибка откатывает frame.

Dropped new schedule возвращает выделенный EventId и `Dropped(reason)`, но `find` по нему возвращает `Missing`. Dropped late reschedule возвращает `Dropped(reason)`, а `find` продолжает возвращать исходный pending event. Это не silent success.

### 8.4. Reschedule

Для найденного pending event:

1. `new_at > current_sample`: обновить `at`, назначить новый per-store sequence и сохранить ID/payload/slot без новой pending capacity.
2. `new_at == current_sample`: переместить событие в current batch, назначить новый sequence и создать один current dispatch trace record без второго reschedule record.
3. `new_at < current_sample`: применить late policy.
4. `clamp`: перенести на current sample, сохранить ID и назначить новый sequence.
5. `drop` по любой причине: отбросить только новую reschedule-операцию, вернуть `Dropped` и обновить report; исходный pending event сохраняет прежние `at`/sequence/payload.
6. `reject`: откатить frame.

Изменение порядка внутри pending store не считается host `OutOfOrder`.

## 9. Policies и наблюдаемость

### 9.1. Матрица применимости

| Причина | `reject` | `clamp` | `drop` |
|---|---|---:|---:|
| Late input/schedule/reschedule | Да | Перенести новое event на current sample | Отбросить новое event/mutation |
| Out-of-order offline input | Да | Канонически вставить по `(at, sequence)` | Отбросить offending input event |
| Current batch overflow | Да | Запрещено | Отбросить новое event |
| Pending store overflow | Да | Запрещено | Отбросить новое event |
| Mutation journal overflow | Да | Запрещено | Запрещено |

`clamp` на overflow является invalid config. `drop` на mutation journal запрещено, поскольку журнал необходим для атомарности.

Default для всех применимых runtime/input reasons — `reject`. Любое другое поведение выбирается явно. Для одного input event reason validation идёт в порядке Late → OutOfOrder → capacity; mutation-limit failure имеет собственный source operation/frame и не переупорядочивается.

Host watermark содержит максимум original `at` среди accepted/clamped inputs и не изменяется drop/reject. Late clamp переносит на current; out-of-order clamp сохраняет original `at` и вставляет по `(at, input ordinal)`. Accepted watermark обновляется через `max(previous, original_at)`. Host pre-dispatch reject не меняет Engine и не делает poison; accepted/clamp/drop входят в frame transaction и откатываются при поздней ошибке. Dropped host input не получает EventId; future accepted occurrence остаётся host-owned до due и получает identity при current insertion. Подробности — ADR 0050.

### 9.2. Конфигурация

- Policy фиксируется до audio steady-state при Engine creation.
- Гранулярность: event queue × reason × input/output direction, насколько direction применимо.
- Изменение policy в audio callback запрещено.
- Некорректная комбинация policy/reason возвращает config diagnostic до allocations/render.
- Backend parity требуется только при одинаковых program, inputs и immutable policy config.
- `Auto` backend selection и compiled failures никогда не меняют event policy.

### 9.3. Bounded EventReport

Для каждой queue/reason хранятся fixed counters:

- `clamped_count`;
- `dropped_count`;
- отдельные counters по late/out-of-order/overflow;
- first affected sample, queue identity, reason и policy;
- sticky flag при переполнении самих counters.

Counters могут быть saturating `U64`; sticky flag делает saturation наблюдаемым. Report не хранит растущую history payloads и не пишет log из callback. Host читает его вне realtime-critical участка. `reset()` очищает report.

`clamp`/`drop` не выдают DSP diagnostic и не poison сами по себе. `reject` использует exact runtime/input error. При нескольких policy outcomes в одном frame первый affected определяется source/insertion order.

### 9.4. Semantics drop

- Drop отбрасывает **новое offending event или новую mutation**.
- Уже accepted pending/current events не вытесняются.
- Late reschedule + drop сохраняет исходный pending event.
- Нет silent priority eviction, random eviction или замены старого события новым.
- Payload других событий и их order не меняются.
- Отброшенное событие не попадает в EventTrace как committed occurrence.

### 9.5. Bounded EventTrace

Trace включается явно и выделяется host-ом с declared capacity до render. Disabled trace не записывает occurrences и не сообщает overflow; enabled zero-capacity trace опускает каждое occurrence. Commit order: external current inputs в manifest order, due occurrences по ascending fresh `SchedulerId`, затем current source effects в verified order. Это observability order, не скрытый cross-stream merge.

- записываются только successfully committed occurrences;
- `emit`, current input и `schedule(at == current)` записываются на текущем frame; future schedule записывается только при фактическом due dispatch на своём `at`, а не при вставке в pending;
- cancelled/cleared/dropped future events не создают occurrence; reschedule сам по себе occurrence не создаёт и меняет только будущий dispatch record;
- первые `N` записей сохраняются в commit order вместе с queue identity, `at`, per-store sequence, EventId и payload;
- после заполнения дальнейшие occurrences не записываются;
- sticky `trace_overflow`, общий dropped-trace count и first omitted sample сохраняются отдельно;
- trace overflow не меняет scheduler, audio, diagnostics или event policies;
- trace on/off и разные trace capacities не меняют audio/event semantics;
- host allocations и formatting происходят вне Linen/host-owned steady-state path;
- reset очищает Engine trace cursor/report; повторная подача external input выполняется host-ом явно.

## 10. Stdlib: notes, automation и event tools

### 10.1. Граница модулей

Canonical source modules:

```text
stdlib/events.ln       — generic reducers, map/filter/merge и общие event utilities
stdlib/notes.ln        — NoteEvent, NoteId, note latch, frequency constants и pitch helpers
stdlib/automation.ln   — ParameterId, Set/LinearTo, ParameterBank и ramps
stdlib/sequencers.ln   — bounded patterns, loop/reset, source repeat и score scheduling
```

Source prelude, automatic imports и unqualified names не добавляются. Kernel builtins не получают имён `note_on`, `midi`, `cutoff` или `step_sequencer`.

### 10.2. Note model и named frequencies

```text
NoteId = { value: U64 }

NoteEvent =
  | NoteOn  { note_id: NoteId, frequency_hz: Sig, velocity: Sig }
  | NoteOff { note_id: NoteId }
  | NoteReset
```

- `NoteId` создаётся deterministic source state sequencer/host adapter, а не generic EventId counter.
- NoteOn и NoteOff одной ноты связываются через NoteId.
- `frequency_hz` обязана быть finite и `> 0`; `velocity` — finite в `[0, 1]`. Stdlib проверяет values до reducer state commit через checked source operations и `E4001` с exact origin.
- Kernel не проверяет musical domain и не знает NoteEvent.
- `stdlib/notes.ln` MAY экспортировать именованные `Float` constants вроде `A4 = 440`. Каждая constant задаёт numeric frequency напрямую; MIDI note numbers, default 12-TET mapping и обязательная полная tuning table не добавляются.
- NoteOn повторно использующий NoteId начинает новый lifecycle и обычный retrigger; deterministic sequencer сам выдаёт монотонные IDs начиная с 1 без reuse до reset. MAX допустим, следующая попытка получает source `E4001`; reset восстанавливает next NoteId к 1.

### 10.3. Монофонический reducer и retrigger

`notes.latch_mono(events, initial)` владеет persistent bounded Store с active NoteId и последними frequency/velocity и возвращает текущее final state. `notes.fold_mono(previous, occurrence)` является read-only transition внутри latch; `notes.mono_idle(frequency_hz)` создаёт initial state без active note, с velocity `+0` и явной saved frequency. Persistent initial frequency статична и проверяется finite `> 0` на каждом frame; source/Engine reset восстанавливает её. Поэтому active note сохраняется между frames, а fold не пересоздаёт её с initial value каждый frame. Transient started очищается на входе каждого batch и не переносит trigger в следующий frame.

До 8D reducer хранит не более одного active NoteId:

- NoteOn заменяет active note, сохраняет frequency/velocity и устанавливает `started = true`;
- NoteOff с совпавшим active ID очищает active note и `started`, но сохраняет последние frequency/velocity для неизменного Release tail;
- NoteOff с другим ID игнорируется и не меняет результат предыдущих operations;
- одновременный chord завершается последним NoteOn по `(at, sequence)`;
- `gate` равен наличию active note после всего batch;
- `trigger` истинен только если после batch есть active note и последний accepted lifecycle начался NoteOn на этом sample.

Итоговый gate доминирует при противоречивых transitions: Off→On даёт `gate=true, trigger=true`; On→Off даёт `gate=false, trigger=false`.

Добавляются отдельные source APIs:

```text
phase_with_reset(reset: Bool, frequency: Sig): Sig64

adsr_with_trigger(
  gate: Bool,
  trigger: Bool,
  attack: Sig,
  decay: Sig,
  sustain: Sig,
  release: Sig
): Sig

pm_sine_with_trigger(
  trigger: Bool,
  frequency: Sig,
  index: Sig,
  modulation: Sig
): Sig
```

- `phase_with_reset(true, frequency)` выводит phase 0 на текущем frame и затем делает обычный first phase update; false эквивалентен `phase`. Frequency проверяется до reset/output/update; ошибка оставляет phase unchanged.
- `adsr_with_trigger(gate=true, trigger=true)` начинает Attack с captured current level независимо от previous gate. `gate=false` запускает обычный Release и не допускает trigger Attack.
- Off→On прерывает Release/активный segment и начинает полный Attack с current level без промежуточного zero.
- `pm_sine_with_trigger` выполняет существующие checks-before-phase и resettable phase; обе operator phases event-driven pair получают одинаковый trigger.
- Текущие `phase`, `adsr`, `pm_sine` сохраняются как free-running эквиваленты с false trigger/reset; их существующие samples и diagnostics не меняются.
- Source `NoteReset` control очищает active NoteId/started и даёт gate=false, сохраняя последние frequency/velocity для обычного Release. Source reset не подменяет полный Engine DSP reset.

### 10.4. Automation model

```text
ParameterId = { value: U64 }

ParameterEvent =
  | Set           { parameter: ParameterId, value: Sig64 }
  | LinearTo      { parameter: ParameterId, target: Sig64, duration: U64 }
  | ParameterReset { parameter: ParameterId }
```

- `ParameterId` — resolved numeric identity, не runtime string.
- `ParameterBank<T, N>` использует bounded Store и deterministic linear lookup; unknown ID получает checked `E4001` до bank mutation.
- Host name/path → ParameterId mapping в 8C является explicit fixture/adapter data и не зависит от будущего 9C inspection manifest.
- `Set` проверяет finite value и фиксирует его на указанном sample.
- `LinearTo` проверяет finite current/target и создаёт source segment от captured current value к target за `duration` frames.
- `duration == 0` эквивалентен `Set(target)` на entry frame.
- Для `duration > 0` entry frame выводит captured start; target достигается ровно через `duration` frames по position-based formula `start + (target - start) × (position / duration)` без repeated rate accumulation.
- Новый event для того же parameter прерывает предыдущий ramp от значения после предыдущих operations того же frame. Второй ramp на entry frame первого начинается от того же current value, поскольку первый ещё не advanced.
- NaN/Inf, unknown parameter и invalid domain получают точную stdlib/source diagnostic; silent ignore запрещён.
- `ParameterReset` отменяет ramp и восстанавливает declared initial value через ordinary Set semantics.
- Automation не меняет compiler globals и не запускает graph rebuild/JIT.
- Smoothing beyond LinearTo, tempo ramps и easing curves не входят в обязательный 8C DoD.

### 10.5. Generic event transforms

Stdlib обязан продемонстрировать поверх primitives:

- read-only `fold_seq`/`fold_events`;
- effectful `each_seq`/`each_events`;
- map payload, сохраняя исходные `at`, EventId и per-store sequence неизменными; materialized derived output использует обычный `emit` и получает новые EventId/output sequence по ADR 0054;
- filter с сохранением порядка;
- deterministic merge двух bounded streams с явным source priority;
- latch event → persistent source state;
- bounded repeat поверх scheduler single events.

Inline-only mapper/reducer arguments позволяют generic stdlib принимать пользовательский code без runtime function values. Transforms не выделяют новые heap streams. Output resources и максимальная capacity описываются statically.

## 11. Source sequencer contract

### 11.1. Обязательные возможности

Финальный 8C sequencer поддерживает:

1. Nonempty и empty bounded patterns.
2. Note events и parameter events в независимых lanes.
3. Rests/empty steps без fake NoteOn.
4. Absolute `U64` sample clock.
5. Start на sample 0 и на явно заданном future sample.
6. Loop и one-shot.
7. Deterministic source reset и Engine reset.
8. Simultaneous events на одном sample.
9. Merge двух sequencer outputs с явным source priority.
10. Map/transposition note payload без изменения времени.
11. Source repeat через schedule следующего single event/series.
12. Offline EventTrace, достаточный для reproduction assertions без stable serialization format.
13. Отмену pending pattern перед следующим emission.

Random probability, Euclidean rhythms, generative algorithms, tempo maps, bars/beats, PPQN, scene launching, arrangement, MIDI channel semantics и unbounded history не входят в DoD.

### 11.2. Sequencer state и ownership

Минимальное source state включает:

- pattern identity/version;
- current step/lane positions;
- next absolute sample;
- loop status;
- next NoteId;
- dedicated scheduler identity;
- bounded mutable Store для positions/lanes/control state;
- started/registration state, исключающий повторную регистрацию static score каждый frame.

Каждый sequencer владеет отдельным scheduler. Он не делит pending store с другими sequencer instances, поэтому reset не отменяет чужие events.

### 11.3. Source reset и Engine reset

Source reset выполняется в одном verified effect order:

1. `clear(sequencer_scheduler)` отменяет все pending events этого sequencer и возвращает count;
2. current/dispatched occurrences задним числом не изменяются;
3. note latch получает `NoteReset`, очищает active NoteId и возвращает gate=false;
4. automation получает `ParameterReset`, отменяет ramps и восстанавливает initial values;
5. pattern positions, next sample, loop registration и next NoteId возвращаются к source initial state;
6. следующая серия начинается только по явному start/restart contract.

Source reset не откатывает уже committed audio/event history и не эквивалентен полному DSP reset. ADSR получает ordinary gate=false/Release; следующий NoteOn получает новый trigger/phase reset.

Engine reset независимо и одновременно возвращает:

- audio/state histories;
- pending/current event queues и Stores к initial values;
- output scratch и mutation journal;
- EventId/per-store sequence cursors;
- EventReport и trace cursor;
- sequencer positions/loop state;
- NoteId state;
- automation ramps/latches;
- source repeat registrations.

После Engine reset event trace и audio совпадают с fresh Engine при одинаковых inputs/config. Host external input trace не изменяется; повторная подача происходит явно.

### 11.4. Concrete canonical API 8C.7 — ADR 0055

`stdlib/sequencers.ln` использует explicit imports events/notes/automation и не добавляет Kernel operations. `PatternMode` содержит OneShot/Loop, `SequencerControl` — Cancel/Reset/Restart, `NoteStep` — Rest/Note с frequency/velocity/duration. `schedule_score` регистрирует absolute score один раз; `play` добавляет controlled playback, а `play_notes` создаёт NoteOn/NoteOff и выдаёт per-instance NoteId с 1 без reuse. Loop offsets относительны к iteration start; one-shot сохраняет absolute `Timed.at` и использует declared start как registration frame.

Cancel очищает только собственный scheduler и останавливает pattern до Restart без musical reset. Reset дополнительно возвращает registration/iteration/NoteId к initial. `note_resets` и `parameter_resets` материализуют NoteReset и ParameterReset для declared parameters; pattern stream объединяется первым, reset stream — вторым, поэтому reset является последним reducer input при сохранении current/dispatched history. Restart принимает только current/future absolute start, очищает собственный pending и восстанавливает NoteId, но не создаёт musical reset controls.

Zero period, out-of-period offset, past restart и wrapping time/duration additions получают checked source `E4001`. Zero note duration создаёт ordered On→Off. Rest не создаёт events. NoteId MAX допустим один раз; следующая попытка получает source `E4001`. `transpose` использует canonical map: NoteId/velocity/time сохраняются, frequency умножается на ratio, derived output получает новые EventId/sequence. Absolute playback clock реализован как `feedback(previous: U64, 0) { previous + 1 } - 1` и не сбрасывается source reset; Engine reset восстанавливает его вместе со Stores.

Полные signatures, rejected alternatives, fixed workload и execution acceptance находятся в ADR 0055 и `docs/development/tasks/stage-08c7-source-sequencer.md`.

## 12. Diagnostics

### 12.1. Категории

Для 8C резервируются следующие новые коды:

| Код | Значение |
|---|---|
| `E2307` | Unsupported event/sequence payload layout |
| `E2308` | Invalid static sequence/event/store capacity |
| `E2309` | Event direction или operation type mismatch |
| `E2310` | Invalid fold/scheduler usage или recursive event type |
| `E2311` | Invalid event declaration/manifest identity |
| `E4007` | Late event rejected |
| `E4008` | Out-of-order event rejected |
| `E4009` | Event current/pending capacity rejected |
| `E4010` | Sequence/store index out of bounds |
| `E4011` | Event/control mutation/rollback limit exceeded |
| `E4012` | Event identity/sequence exhausted |
| `E4013` | Invalid event policy/resource configuration |

Invalid static `at` duration использует существующий `E2103`. Stdlib note/automation domain failures используют существующий `E4001` через checked source operations. `cancel`/`reschedule`/`find` для отсутствующего ID не являются ошибкой и возвращают `false`/`Missing`.

### 12.2. Содержимое diagnostics

Runtime event diagnostic включает, когда применимо:

- код;
- resolved queue/scheduler/store identity;
- structured `sample_index` и offending `at`;
- `EventId`, если уже назначен;
- declared capacity и attempted operation;
- primary `SourceId`/byte span;
- inner-to-outer source call chain;
- input/output direction и policy reason.

Source runtime `E4007`–`E4012` получают structured zero-based `sample_index`; source-free configuration `E4013` его не имеет. Host pre-dispatch diagnostics без source operation содержат queue identity и offending input position, но не выдуманный Linen span.

`clamp`/`drop` отражаются в EventReport, а не создают искусственный первый DSP error. Trace overflow не меняет diagnostic ordering.

## 13. Execution contracts

### 13.1. Общие требования для всех backends

При одинаковых source, input event sequence, sample rate и policy config обязаны совпадать:

- audio samples/PCM по существующему numeric contract;
- committed EventTrace `(queue, at, sequence, EventId, payload)`;
- pending scheduler state на observable checkpoints;
- Store contents на observable checkpoints;
- `find`/cancel/reschedule/clear results;
- clamp/drop/trace counters и first affected;
- первый diagnostic, его code/frame/origins;
- reset/poison behavior;
- resource exact/over-limit results.

Reference VM, safe scalar interpreter и Cranelift не могут выбирать разные order/capacity behavior. Error-triggered fallback запрещён.

### 13.2. Atomic event/control journal

Реализация обязана обеспечить rollback failed frame через preallocated first-touch checkpoints или эквивалентный scratch overlay:

- при первом mutation каждого stream/scheduler/Store сохраняется его полное pre-frame состояние; повторные mutations и clear используют тот же checkpoint;
- `find` и последующие operations видят успешные mutations ранее в том же frame;
- cursors/report/trace checkpoint создаётся один раз и покрывает streams/schedulers/Stores/IDs/counters;
- rollback не копирует неограниченную history; worst-case — один полный event/control snapshot;
- journal capacity проверяется заранее;
- compiled helpers не содержат скрытого allocation;
- prior successful frames не откатываются при поздней ошибке;
- reset освобождает logical contents без новых allocations.

Журнал не распространяется автоматически на все DSP node states; их существующие guards остаются отдельным contract.

### 13.3. Same-frame dependencies и optimizer

Event emit является observable effect только в объявленный output/internal stream. Consumer получает событие на том же sample только при explicit dependency. Глобальный mutable event bus и порядок, зависящий от случайной раскладки graph nodes, запрещены.

`emit`, scheduler/store mutations, `find` и folds/each с effects получают verified effect ordering и origins. Optimizer не удаляет, не дублирует и не переупорядочивает их. Read-only fold может оптимизироваться только при доказанном сохранении error/evaluation order.

Cycles должны разрываться existing feedback/delay semantics. Zero-delay event/audio cycle не разрешается просто потому, что producer/consumer используют разные event queues.

### 13.4. Offline host

8C добавляет host-neutral offline adapter/fixtures:

- source `Seq<Timed<T>, N>` scores;
- pre-sorted или deliberately invalid host input streams;
- absolute event positions;
- bounded host trace buffer для committed events;
- чтение EventReport вне render loop;
- повторный render после reset;
- одинаковый trace при разных partitions и trace capacities.

Stable serialization, filesystem format и новый CLI contract не требуются. Test fixture serialization не объявляется public stable ABI.

## 14. Тест-план и независимые oracles

### 14.1. Independent reference model

`test-support/reference` получает собственную наивную event model, не импортирующую production scheduler, event queues, Stores или sequencer.

Reference MAY использовать test-only allocations и простые структуры. Она обязана независимо моделировать:

- absolute time/order;
- schedule/emit/cancel/reschedule/find/clear;
- pending/current lifecycle;
- EventId и per-store sequence;
- reject/clamp/drop;
- report/trace counters и prefix overflow;
- Store get/set/reset и rollback;
- source pattern scheduling, source reset и note/automation traces;
- monophonic gate+trigger и position-based automation.

Expected нельзя вычислять production `Scheduler` или production `sequencers.ln`. Для малых cases обязательны hand-written traces в дополнение к reference.

### 14.2. Type/layout/source tests

- Explicit monomorphization и inline-only reducer captures.
- Каждый scalar payload и вложенный record/variant.
- Runtime selected-arm match, включая effects только selected arm.
- Максимальный variant payload и alignment.
- Empty/nonempty Seq и Store.
- Static/dynamic Seq elements и static-only Store initial.
- Recursive Seq/Events/Scheduler/Store payload rejection.
- Zero, exact и over capacity.
- Checked arithmetic около limits без выделения гигантских buffers.
- Duration/frame `at`, rounding и invalid `E2103`.
- Duplicate queue names/resolved identities и одинаковые имена в разных modules.
- Wrong direction, wrong payload, wrong arity, invalid reducer capture/body и forbidden mutation в read-only fold.

### 14.3. Fixed event vectors

Обязательные сценарии:

1. Event на sample 0.
2. Event на последнем sample block.
3. Несколько events на одном sample.
4. NoteOff → NoteOn и NoteOn → NoteOff с разным gate/trigger результатом.
5. Chord из трёх NoteOn: последний NoteOn является монофоническим output, все occurrences видны в trace.
6. Schedule future → dispatch → `find = Missing`.
7. Cancel found/missing и clear count/current preservation.
8. Reschedule future/future, future/current и future/past.
9. Reschedule сохраняет EventId, меняет tie-order и при drop оставляет original pending.
10. Два одинаковых payload с разными EventId.
11. Dropped attempt не появляется в committed trace.
12. Clamped late occurrence появляется на current sample с report.
13. Exact capacity и `capacity + 1`.
14. Late, out-of-order и overflow под каждой допустимой policy.
15. Mutation journal exact/over limit.
16. EventId/sequence/Store rollback после late source error.
17. Trace prefix/overflow и trace on/off/capacity invariance.
18. Source reset после pending, partial pattern и активной automation ramp.
19. Engine reset после pending, partial pattern и активной automation ramp.
20. Два Engines не разделяют queues, Stores, counters или IDs.

### 14.4. Generated/property corpus

Deterministic seeds генерируют:

- sorted и out-of-order input streams;
- bursts одновременных events;
- schedule/cancel/reschedule/find/clear sequences;
- Store operations и rollback checkpoints;
- capacity boundaries;
- late events;
- variable partitions;
- resets на fixed checkpoints;
- notes и parameter lanes с пользовательскими payloads;
- inline reducers с captured values и selected runtime variant arms.

Для каждого seed сравниваются production/reference traces и invariants:

- порядок `(at, sequence)` внутри stream;
- отсутствие cancelled/cleared events в будущем dispatch;
- отсутствие dropped events в committed trace;
- отсутствие memory growth от числа завершённых events;
- отсутствие EventId reuse до reset;
- partition/trace-capacity invariance при одинаковой config.

Failed seed и shrinking/minimal reproduction фиксируются в regression fixture.

### 14.5. Execution matrix

Каждый event-capable подэтап покрывает применимо:

- partitions `1/3/64/127/128/256` и variable blocks;
- `OptimizationLevel::None` и `Baseline`;
- debug stripping;
- fresh/shared/two Engines;
- VM/safe/Cranelift;
- offline/fake-realtime;
- embedded CLI PCM для audio fixtures;
- exact/over resources;
- zero steady-state allocations в render/reset/error/policy paths;
- root и adapter debug/release;
- doctests и rustdoc с warnings как errors.

Существующие pre-8C programs обязаны сохранить outputs, diagnostics и public behavior, кроме явно задокументированных additive/changelog changes.

### 14.6. Sequencer acceptance vectors

Минимальный canonical fixture использует frequency payloads:

```text
sample 0:     NoteOn(id=1, hz=440, velocity=0.8), Set(cutoff, 1000)
sample 0:     NoteOn(id=2, hz=660, velocity=0.7)
sample 480:   LinearTo(cutoff, target=3000, duration=480)
sample 960:   NoteOff(id=1)
sample 960:   NoteOn(id=3, hz=520, velocity=0.6)
sample 1440:  NoteOff(id=2), NoteOff(id=3)
```

Проверяются exact trace, монофонический gate+trigger, frequency/velocity latch, parameter ramp, source reset, Engine reset, partition invariance и audio через independent simple envelope/PM model. Одновременные NoteOn не заявляют polyphony: audible note reducer выбирает последний active NoteOn.

Дополнительные fixtures:

- empty pattern;
- one-shot;
- loop;
- transpose frequency payload;
- merge с одинаковыми timestamps;
- source repeat;
- cancel/clear pending pattern перед следующим emission;
- source reset после scheduling будущей серии;
- Off→On retrigger и On→Off release с explicit ADSR/PM boundaries.

## 15. Целевые performance/resource gates

Это целевые бюджеты, а не измеренные результаты. Их нельзя публиковать как достигнутые до commit-bound acceptance.

Базовый realtime profile остаётся:

```text
48 kHz / block 128
p50 block ≤ 666.667 µs
p99 block ≤ 1333.333 µs
offline 200 ms ≤ 100 ms
required Engine A/A ≤ 5%
```

Для 8C добавляются workloads:

| Workload | Что измеряет |
|---|---|
| `event_idle` | Наличие typed scheduler без активных events; regression существующего DSP |
| `event_burst` | Несколько events на одном sample, fold/each и committed trace |
| `scheduler_dense` | Pending store, dispatch и повторное использование slots |
| `scheduler_mutations` | Schedule/cancel/reschedule/find/clear без allocations |
| `event_policies` | Reject/clamp/drop и bounded report |
| `pattern_automation` | Source sequencer, note/parameter lanes и source repeat |
| `event_audio_stress` | Events + PM + ADSR + filters/delay в одном offline/realtime workload |

Каждая 8C.x task обязана до benchmark фиксировать concrete payload layout, `N`, events/frame, pending density, mutations/frame, pattern length, trace capacity, graph и duration. Название workload без этих данных не является воспроизводимым acceptance scenario.

Обязательно:

- compile/JIT/create измеряются отдельно от steady-state;
- нет codegen или executable allocation при dispatch;
- нет allocation от числа завершённых events;
- reset не требует нового event storage;
- empty scheduler не сканирует неограниченную history;
- performance включает `None`/`Baseline` и действующие same-source regression gates;
- высокая polyphony не объявляется доказанной до 8D.

Если generic bounded linear scan не проходит accepted scheduler workload, сначала фиксируются measurements. Нельзя незаметно заменить semantics или добавить unbounded hash map. Оптимизация индексов становится отдельным corrective внутри 8C с differential parity.

## 16. Подэтапы

Каждый 8C.x получает отдельные task, stage document, SPEC/ADR updates и acceptance report. Следующий подэтап нельзя начинать, пока предыдущий не закрыт по собственному DoD. Перечни production scope не расширяют полномочия агента без отдельного явного allowlist.

### 8C.1 — Event semantics, ADR и independent oracle

**Результат:** однозначная нормативная модель, surface syntax и naive reference готовы до production event APIs.

Объём:

- Перенести решения этой архитектуры в новую версию `SPEC.md` и changelog.
- Принять текущие detailed ADR по typed payload/time/order, generics/folds/Store и scheduler/policies.
- Зафиксировать `Seq`/`Store`/`Timed`, event manifest/direction и exact diagnostics.
- Определить resource formulas, failed-frame journal и host EventTrace.
- Реализовать independent reference model и hand-written vectors.
- Подготовить generated sequence corpus без production implementation.

Preparatory agent allowlist:

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`, `docs/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- root/adapter tests и benchmark scaffolds без production behavior.

Не входит: `src/**`, adapter production, stdlib production, public placeholder APIs.

DoD:

- Нет неопределённых решений по generics, time, ordering, ID, reschedule, policies, reset и retrigger.
- Independent reference проходит собственные fixed vectors.
- Existing tests не изменены под будущую semantics.
- Expected failures не выдаются за production acceptance.
- Все следующие подэтапы имеют однозначные входные contracts.

**Приёмка 8C.1:** ADR 0047–0051 и `SPEC.md` 0.32.0 согласованы. Добавлены 26 event fixed, 19 control fixed и 6 generated/property tests (51 total); focused debug/release по 51/51, root full debug/release по 658/658, adapter по 29/29, 0 failed/ignored. Root/adapter static/doctest/rustdoc и serial allocation suite 15/15 зелёные. Production events/generics/scheduler отсутствуют; следующий production подэтап — 8C.2. Отчёты: `docs/development/tasks/stage-08c1-semantics-oracle.md` и `docs/development/stages/stage-08c1-semantics-oracle.md`.

### 8C.2 — Generics, structured payload, `Seq`/`Store` и `Timed`

**Результат:** compiler мономорфизирует ограниченные generic forms, вычисляет checked layouts и исполняет fixed containers, но event scheduler ещё не реализован.

Production scope, требующий отдельного allowlist:

- lexer/parser/AST/type annotations;
- compile-time generics и inline-only reducer representations;
- sema/type/layout/const evaluation;
- module/lowering verification и diagnostic origins;
- `Seq`, `Store`, `Timed` и resource descriptors;
- event declarations/direction manifest.

DoD:

- Все допустимые payload layouts конечны и checked.
- Invalid recursive/dynamic payloads отклоняются до execution.
- `seq_get`/Store operations имеют exact bounds diagnostics.
- Static length, runtime elements, initial/reset и exact/over resources проверены.
- Event directions и manifest identities детерминированы.
- Static sequences/stores не выделяют память per frame.
- Полный существующий corpus остаётся зелёным.

### 8C.3 — Bounded CFG folds, effect iteration и runtime match

**Статус: завершён 2026-12-20.** Root debug/release по **707 tests**, adapter по **37 tests**, serial allocations **17/17**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Task/report: `docs/development/tasks/stage-08c3-bounded-cfg.md` и `docs/development/stages/stage-08c3-bounded-cfg.md`.

**Результат:** общая bounded iteration machinery и selected-arm runtime match работают в VM/safe/Cranelift без runtime closures.

Production scope:

- typed lowering, bytecode/kernel IR, verifiers и bounded CFG;
- inline-only reducer/mapper substitution;
- VM/safe execution и Cranelift CFG/helper lowering;
- allocation/resource/error-origin accounting.

DoD:

- `fold_seq`/`fold_events` read-only rules проверяются sema/verifier.
- `each_seq`/`each_events` сохраняют effects в ascending order.
- Empty/single/multiple elements, reducer error и event/control rollback проходят.
- Runtime match вычисляет только selected arm и сохраняет origins/error priority.
- `None`/`Baseline`, partitions и все backends зелёные.
- Нет allocations от числа iterations и нет runtime closures.

### 8C.4 — Current-sample typed events и emit

**Результат:** offline input, typed current batches, same-frame emit, EventId/order, policies и EventReport работают без future scheduler.

Production scope:

- Engine input/output/preallocated state;
- VM/safe/Cranelift event operations;
- offline host trace и bounded report;
- atomic failed-frame event/control rollback.

DoD:

- Event на sample 0 и multiple same-sample events работают.
- Input/output direction и same-frame dependencies проверяются.
- Trace/order/IDs совпадают на всех backends/partitions/trace capacities.
- Failed frame не оставляет event/control mutations.
- Все допустимые policies и invalid config проверены.
- Host trace не требует stable serialization и не выделяет память в Engine steady-state.

### 8C.5 — Full bounded scheduler

**Результат:** generic future scheduler со всеми operations работает на Linen и всех execution paths.

Production scope:

- `Scheduler<T, N>` pending/current storage;
- `schedule`, `cancel`, `reschedule`, `find`, `clear`;
- EventId/per-store sequence lifecycle;
- pending overflow и late reschedule policies;
- rollback journal и deterministic reset;
- scheduler resource/performance workloads.

DoD:

- Полный fixed/generated scheduler corpus зелёный.
- Количество завершённых events не увеличивает storage.
- Reset отменяет pending events и возвращает identity state.
- Late reschedule + drop сохраняет original pending.
- EventId/order не зависят от block partition.
- Каждая policy сохраняет exact result/report parity.
- Scheduler workloads проходят resource/allocation gates и измеряются отдельно от compile/create.

**Приёмка 8C.5:** ADR 0053 и `SPEC.md` 0.36.0 реализованы. `Scheduler<T, N>`, все operations, due dispatch, typed `MutationResult`, deterministic QueueId, pending checkpoints и scheduler effects внутри bounded CFG работают на VM/safe/Cranelift. Fixed/generated scheduler corpus содержит **20 root integration tests**, **5 adapter tests** и по одной allocation regression на каждом execution family. Root debug/release по **747/747**, adapter по **51/51**, 0 failed/ignored; serial allocations **19/19**, static/doctest/rustdoc зелёные. Working-tree measurements и существующая allocation нестабильность задокументированы; integrated commit-bound performance verdict и notes/automation остаются последующими подэтапами. Отчёты: `docs/development/tasks/stage-08c5-full-scheduler.md` и `docs/development/stages/stage-08c5-full-scheduler.md`. Следующий production подэтап — **8C.6**.

### 8C.6 — Stdlib events, notes, automation и trigger APIs

**Статус: завершён 2026-12-21.** Root debug/release по **766 tests**, adapter по **57 tests**, serial allocations **20/20**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Task/report: `docs/development/tasks/stage-08c6-stdlib-algorithms.md` и `docs/development/stages/stage-08c6-stdlib-algorithms.md`. Следующий production подэтап — **8C.7**.

**Результат:** первые полезные event algorithms реализованы на Linen без musical builtins в Kernel.

Production scope:

- `stdlib/events.ln`, `stdlib/notes.ln`, `stdlib/automation.ln`;
- `phase_with_reset`, `adsr_with_trigger`, `pm_sine_with_trigger` и их free-running wrappers;
- source fixtures и independent reference note/parameter models;
- только минимальные generic primitive fixes при доказанной необходимости через отдельный corrective.

DoD:

- Generic map/filter/merge/latch читаются как canonical Linen source.
- NoteEvent содержит frequency/velocity и использует один active NoteId.
- Off/on ordering, final gate+trigger, PM phase reset и ADSR interruption проверены.
- Automation использует bounded ParameterBank и exact position-based ramps.
- Unknown/invalid parameters получают exact diagnostics до mutation.
- Source repeat работает поверх single scheduler events.
- VM/safe/Cranelift, partitions/reset/resources/allocations зелёные.
- Отсутствие stdlib module не маскируется host implementation того же алгоритма.

**Приёмка 8C.6:** ADR 0054 и `SPEC.md` 0.37.0 реализованы. Canonical events/notes/automation, source repeat и trigger APIs работают на VM/safe/Cranelift; materialized transforms используют derived IDs по согласованному contract. Root debug/release по **766/766**, adapter по **57/57**, serial allocations **20/20**, 0 failed/ignored; static/doctest/rustdoc зелёные. Исправлены generic self-binding, nested inline type environments, nested node typing/codegen и repeat/automation lifecycle. Существующая allocation нестабильность задокументирована. Следующий production подэтап — **8C.7**.

### 8C.7 — Source pattern+automation sequencer

**Результат:** полноценный bounded offline sequencer собран поверх generic events/scheduler.

Production scope:

- `stdlib/sequencers.ln`;
- canonical source examples/fixtures;
- independent score/pattern oracle и EventTrace assertions;
- dedicated scheduler clear и source reset controls.

DoD:

- Canonical и дополнительные sequencer fixtures из §14.6 проходят.
- Empty/single/loop/transpose/merge/reset cases имеют exact traces.
- `clear` отменяет старую pending series без чужих events.
- Source reset очищает note latch/ramps/pattern state; Engine reset совпадает с fresh Engine.
- Audio и EventTrace совпадают при разных partitions и backends.
- `pattern_automation` benchmark и zero-allocation gates зелёные.
- Ни одна sequencer pattern не зашита в Rust production.

**Приёмка 8C.7:** ADR 0055 и `SPEC.md` 0.38.0 реализованы. Absolute score, one-shot/loop, rests, independent note/automation lanes, typed controls, NoteId/reset streams, transpose и canonical traces работают на VM/safe/Cranelift. Root debug/release по **783/783**, adapter по **63/63**, serial allocations **21/21**, 0 failed/ignored; static/doctest/rustdoc зелёные. Working-tree `pattern_automation` проходит parity и required supported Engine AA/absolute budgets; direct compiled Baseline A/A offline 5.085% и safe absolute failures задокументированы. Integrated commit-bound verdict остаётся на 8C.8. Отчёты: `docs/development/tasks/stage-08c7-source-sequencer.md` и `docs/development/stages/stage-08c7-source-sequencer.md`.

### 8C.8 — Integrated hardening и разблокировка 8D

**Результат:** расширенный 8C принят как единая subsystem, а не набор несвязанных primitives.

Объём:

- Полный compatibility regression;
- event+PM+ADSR+filters/delay end-to-end workload;
- required A/A, absolute, offline и same-source performance acceptance;
- commit-bound resource/allocation results;
- root/adapter clean debug/release/static/doc corpus;
- обновление `docs/execution.md`, stdlib/development docs и roadmap;
- явный список ограничений перед 8D.

DoD:

- Все предыдущие 8C.x acceptance reports существуют и не содержат открытых blockers.
- Полный 8C contract реализован, включая scheduler и policies; нельзя завершить только sequencer surface.
- EventTrace/audio/diagnostics совпадают на обязательной execution matrix.
- Performance numbers получены на зафиксированном implementation commit.
- Нет failed/ignored tests, placeholders, hidden fallbacks и незадокументированных compatibility breaks.
- Только после этого следующий production-этап — **8D Offline deterministic polyphony**.

## 17. ADR-стратегия

ADR создаются тогда, когда соответствующий подэтап действительно начат, без пустых placeholder documents заранее. Нумерация проверяется на момент создания.

Текущий architecture ADR:

1. **ADR 0046 — расширенный 8C: typed events, bounded data, scheduler и source sequencer.** Фиксирует выбранную границу и решения этого документа.

Detailed ADR, принятые при старте 8C.1:

2. **ADR 0047** — static bounded `Seq`/`Store`, compile-time generics, inline-only functions и fixed logical ABI.
3. **ADR 0048** — bounded CFG folds/effect iteration и runtime variants/match.
4. **ADR 0049** — bounded future scheduler, zero-based EventId/per-store sequence и first-touch rollback.
5. **ADR 0050** — reject/clamp/drop policies, original-at host watermark и bounded observability.
6. **ADR 0051** — source notes/automation/sequencer, trigger APIs и reset.
7. **ADR 0052** — current-event execution, flattened occurrences, offline host boundary и shared event state 8C.4.
8. **ADR 0053** — общие scheduler queue descriptors, pending/current physical storage, shared result scratch и backend execution 8C.5.

Последующие implementation ADR создаются только при необходимости новых решений в соответствующих 8C.x.

ADR обязаны объяснять отклонённые альтернативы: MIDI-shaped Kernel, EventId как array index, block-capacity queues, silent drop, global IDs, unbounded history, native sequencer, runtime closures, full DSP-frame journal и скрытый reference fallback.

## 18. Риски и решения

| Риск | Последствие | Решение |
|---|---|---|
| Generic stdlib без типовой модели | Невозможно реализовать source algorithms | Ограниченная мономорфизация и inline-only reducer arguments |
| Runtime variants остаются erased | NoteEvent/Option нельзя прочитать | Checked tag/layout и exhaustive selected-arm runtime match |
| Fold становится runtime closure | Аллокации и сложный Cranelift ABI | Inline-only reducers и bounded CFG loop |
| Seq превращается в heap array | Allocations и неявный resource growth | Fixed length, preallocated storage и отдельный mutable Store |
| Source reset требует глобальной очистки | Чужие pending events исчезают | Dedicated scheduler per sequencer и `clear` |
| Reset очищает audio, но не pending events | Старая серия играет после reset | Source reset controls + единый Engine reset DoD |
| Off/on исчезает в Bool | ADSR/PM не делает retrigger | Final gate+trigger и отдельные trigger APIs |
| Полный scheduler расползается в отдельный язык | 8C не заканчивается | Только single events; repeat/notes/tempo вне generic scheduler |
| Policies меняют semantics незаметно | Разные hosts получают разные tracks | Immutable explicit config, default reject, counters и same-config parity |
| Event IDs смешиваются с NoteId | Неверный off/stealing/probes | Разные nominal domains и stdlib note lifecycle |
| Block-sized queue ломает partition invariance | Overflow/порядок зависит от host | Current-sample batches и pending capacity |
| Failed frame частично меняет scheduler | Диагностика оставляет partial state | Preallocated journal/scratch и rollback tests |
| Полный DSP journal раздувает runtime | Память/сложность растут без необходимости | Event/control rollback + существующие per-node guards/poison |
| Reschedule drop удаляет оригинал | Нарушение no-eviction contract | Drop только новой mutation, original pending сохраняется |
| Trace меняет execution | Overflow ломает audio/reproduction | Bounded prefix, sticky overflow и semantic invariance |
| Linear scheduler search слишком медленный | Dense workload не проходит budget | Сначала measurements, затем bounded index optimization с parity |
| Stdlib sequencer получает native дубль | Возврат двойной правды | Production pattern только `.ln`; Rust reference только test-support |
| Расширение 8C задерживает 8D | Scope fatigue | Независимые 8C.x acceptance и запрет дополнительных features |

## 19. Правила работы с этим документом

1. Корневой `SPEC.md` — единственный нормативный источник правды. Этот документ — согласованная детальная архитектура 8C; при расхождении сначала уточняется решение с пользователем, затем синхронно обновляются оба документа.
2. Не начинать production implementation без отдельной задачи на конкретный 8C.x и точного file allowlist.
3. Не реализовывать 8D, MIDI, probes, GUI или realtime device events попутно.
4. Не менять ADR 0040, current backend defaults, target matrix или VM retirement strategy.
5. Не добавлять dependencies, toolchain changes, stable serialization и новые CLI commands без отдельного согласования.
6. Не создавать placeholders, fake event output, `todo!()`, `unimplemented!()`, hidden fallback или ignored tests.
7. Не удалять и не ослаблять существующие tests. Compatibility expected меняется только через явный contract break и changelog.
8. Не переписывать historical stage reports и прежние benchmark numbers задним числом.
9. Expected не вычисляется проверяемой production функцией. Для events обязательны hand-written traces и independent reference.
10. Нельзя объявить подэтап завершённым по spec/preparatory tests без фактической реализации его production DoD.
11. Любая невозможность выразить stdlib algorithm существующими primitives останавливает работу для уточнения ADR, а не приводит к незаметному native builtin.
12. Performance goals не публикуются как фактические результаты до измерений на зафиксированном commit.

## 20. Общая обязательная verification matrix

Каждый подэтап запускает релевантные сокращённые suites, а финальный acceptance включает как минимум:

```bash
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

Конкретные event suites и benchmark commands добавляются task-документами по мере появления реальных файлов. Нельзя заранее ссылаться на несуществующие tests как на уже работающие.

## 21. Финальный результат 8C

После завершения всех подэтапов разработчик может на Linen:

1. Объявить собственный typed event payload, включая records/variants.
2. Записать offline score через `Seq<Timed<T>, N>` и `at(...)`.
3. Получить событие на точном absolute sample.
4. Обработать несколько событий на одном sample через bounded folds/effect iteration без ручных индексов.
5. Испустить событие текущего frame downstream без скрытой задержки.
6. Запланировать, найти, отменить, перенести и очистить future events по EventId/scheduler.
7. Выбрать явную policy обработки late/out-of-order/overflow и прочитать bounded report/trace.
8. Использовать stdlib notes с frequency/velocity и automation без MIDI semantics в Kernel.
9. Получить explicit ADSR/PM retrigger через gate+trigger.
10. Записать bounded pattern и построить поверх primitives собственный sequencer/tool.
11. Получить одинаковые audio/EventTrace при разных block partitions и supported backends.
12. Выполнить source reset и Engine reset без старых pending events или изменившихся IDs.

Только этот полный результат разблокирует 8D. Более ранний working step sequencer сам по себе не означает завершение расширенного 8C.

## Changelog документа

### 0.7 — 2026-12-21

- Принят ADR 0055 и concrete source API 8C.7: absolute/relative playback, typed commands, NoteStep/Rest, NoteId lifecycle, reset streams и transpose.
- Зафиксированы dedicated scheduler/Store ownership, checked time arithmetic, reset/merge ordering и fixed `pattern_automation` workload.

### 0.3 — 2026-12-18

- Приняты ADR 0047–0051 и нормативная редакция `SPEC.md` 0.32.0 для 8C.1.
- Зафиксированы generic function syntax с contextual `const`, zero capacities и fixed logical ABI/resource formulas.
- EventId/sequence начинаются с 0; due сохраняет sequence, uniform mutation accounting включает missing/no-op/drop и due/host occurrences.
- Host input использует original-at watermark и dispatch-staged transaction; Event/Timed/result shapes и global trace commit order определены.
- Rollback использует first-touch full event/control collection checkpoints.
- `mono_idle(frequency_hz)` получает явную saved frequency; NoteId начинается с 1 и использует source `E4001` при exhaustion.
- Уточнены event-loop snapshot/stateful call sites, typed dispositions, future/current dispatch trace и trigger/automation boundaries.

### 0.2 — 2026-12-18

- Уточнена нормативная иерархия: корневой `SPEC.md` остаётся единственным источником правды.
- Выбраны compile-time generics, inline-only reducer arguments, runtime records/variants и selected-arm match.
- `Seq` определён как fixed-length immutable runtime sequence; добавлен отдельный mutable `Store`.
- Folds разделены на read-only `fold_*` и effectful `each_*`; выбран bounded CFG loop.
- Добавлены `Timed<T>`, `at(duration/frame, value)`, event declarations и canonical source example.
- EventId закреплён per Engine, insertion sequence — per store. Добавлен `clear(scheduler)`.
- Late reschedule + drop сохраняет original pending event.
- Atomicity ограничена event/control state с сохранением текущих DSP guards/poison/reset.
- EventTrace стал bounded prefix с non-semantic overflow reporting.
- NoteEvent использует frequency/velocity; добавлены one-active-note reducer и gate+trigger APIs.
- Source reset использует dedicated scheduler, `clear` и note/automation reset controls.
- Обновлены resource, diagnostics, testing и 8C.1–8C.8 acceptance contracts.

### 0.1 — 2026-12-18

- Исходный Offline events/sequencer расширен до typed events, full bounded scheduler, policies, automation и source sequencer.
- Зафиксированы `Seq<T, N>`, `Events<T, N>`, `Scheduler<T, N>`, EventId и `(at, sequence)` order.
- Scheduler ограничен single events; repeat вынесен в stdlib.
- Выбраны per-queue/reason `reject`/`clamp`/`drop`, default `reject` и bounded EventReport.
- Добавлены failed-frame atomicity, resource formulas, independent oracles и восемь подэтапов 8C.1–8C.8.
