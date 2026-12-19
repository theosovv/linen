# 0047. Compile-time generics, bounded values и fixed logical layout

- Статус: принят и реализован для production 8C.2; следующий production подэтап — 8C.3.
- Дата: 2026-12-18.
- Связанные документы: `SPEC.md` 0.32.0 §4.9, §4.11, §5.10, §6.2, §9 (8C), §10; ADR 0019, 0023, 0030, 0038, 0046–0051.

## Контекст

Generic event stdlib требует параметризованных source functions и bounded runtime values, но executable обязан оставаться мономорфным и preallocated. ADR 0046 выбрал compile-time generics и fixed `Seq`/`Store`/`Timed`, не фиксируя их surface syntax, нулевые capacities, точные layouts и diagnostics.

## Варианты

1. Runtime generics, dynamic dispatch и heap collections. Дают общий ABI ценой runtime allocation и dynamic layout. Отклонено.
2. Только compiler special forms. Не позволяет писать generic source stdlib. Отклонено.
3. Target-native layouts. Допускает разные resource outcomes на VM/safe/Cranelift и разных targets. Отклонено для общего logical contract.
4. Ограниченные explicit generics, полная мономорфизация и fixed logical ABI. Сохраняет checked resources и одинаковую semantics. Выбрано.

## Решение

### Generic functions и const arguments

Существующая function form расширяется параметрами после `=`:

```linen
let second = <T, const N: U64>(input: Seq<T, N>, index: U64): T =>
  seq_get(input, index);

let answer = second<Sig, 3>([0.1, 0.2, 0.3], u64(1));
```

`const` является contextual keyword только в generic parameter list и не запрещает прежние identifiers вне этой позиции. Type parameters обозначают compile-time types; `const N: U64` — checked nonnegative static integer. Const arguments не являются runtime expressions и не добавляют decimal `U64` literals: в const position литерал `3` проверяется как static U64, а runtime values используют hex literals или `u64(Float)`.

Вызов содержит либо полный список `<T, N>`, либо не содержит generic arguments и выводит их целиком из arguments/expected type. Частичные списки запрещены. Constructor без value arguments, например `scheduler<T, N>()`, требует явного списка. Невозможность вывода или противоречивые types используют `E2100`; invalid const capacity — `E2308`.

Generic functions могут экспортироваться и мономорфизируются при first use. Runtime generic values, traits, higher-rank types, dynamic dispatch, recursion через generic layout и first-class function values отсутствуют. User generic type declarations не добавляются; compiler-recognized `Option<T>`, `Seq`, `Store`, `Timed`, `Events`, `Scheduler`, `Event` и result records сохраняют собственные правила.

### Runtime data и payload

`RuntimeValue` включает `Bool`, `U64`, `Sig`, `Sig64`, `EventId` и конечные nominal records/variants из допустимых leaves. `EventPayload` использует тот же layout, но исключает `EventId` и все control/container values. `Option<T>` имеет variants `None` и `Some(T)` и допускается, если `T` допустим в контексте.

`Event<T>`, `Timed<T>`, `ScheduleResult`, `MutationResult`, `Events`, `Scheduler`, `Seq`, `Store`, audio buffers, host pointers и functions не могут быть event payload. Runtime strings и recursive layouts запрещены. Numeric transport сохраняет bit patterns и не выполняет musical finite/domain validation.

### `Seq`, `Store` и `Timed`

```text
seq_get(sequence, index: U64): T
store_from_seq(initial: Seq<T, N>): Store<T, N>
store_get(store, index: U64): T
store_set(store, index: U64, value: T): T
at(duration_literal, value): Timed<T>
at(frame: U64, value): Timed<T>
```

`Seq<T, N>` содержит ровно `N` immutable values. При каждом фактическом evaluation sequence expression elements вычисляются слева направо один раз; sharing не повторяет evaluation, а невыбранная runtime branch не вычисляет expression. Append/resize/set отсутствуют.

`Store` имеет fresh per-call/per-Engine identity и separate current/initial storage. `store_from_seq` принимает только доказанный graph-construction static initial sequence; arbitrary runtime initial получает type/usage diagnostic. `store_set` возвращает сохранённое value. Reset копирует initial без allocation.

`N = 0` допустим для `Seq`, `Store`, `Events` и `Scheduler`. Пустой `Seq` требует явного `T`; empty Store не допускает successful get/set, empty batch/scheduler принимает только соответствующий overflow disposition. Negative, fractional, runtime или непредставимый capacity и checked-byte overflow получают `E2308` до allocation.

`Timed<T> { at: U64, payload: T }` не содержит EventId/sequence. Duration допускает optional minus только для нормализации `-0` к frame 0. Seconds обязаны быть finite и nonnegative; frames вычисляются как `round(seconds × sample_rate)`, halves away from zero, и не превышают `2^53−1`. Invalid duration получает `E2103` на duration literal. Explicit U64 frame сохраняет полный `0..=u64::MAX` domain.

### Fixed logical ABI

Layouts не зависят от Rust `size_of`, target pointer width или backend:

| Type | Size | Alignment |
|---|---:|---:|
| `Bool` | 1 | 1 |
| `Sig` | 4 | 4 |
| `U64`, `Sig64`, `EventId` | 8 | 8 |
| variant tag | 4 | 4 |

`align_up(value, alignment)` требует power-of-two alignment и checked arithmetic. Record fields располагаются в declaration order, каждый offset выравнивается под field; record alignment — максимум field alignments, size округляется вверх. Empty record имеет size 0/alignment 1.

Variant payload — union максимального aligned record payload всех constructors. Tag начинается с offset 0, payload offset — `align_up(4, max_payload_alignment)`, variant alignment — `max(4, payload_alignment)`, total size выравнивается. `None` имеет empty payload.

`Timed<T>` начинается с `at: U64`, payload следует после alignment padding. `Event<T>` содержит подряд `id: U64`, `at: U64`, `sequence: U64`, затем aligned payload; alignment не меньше 8. Exhaustion cursor имеет logical size 16/alignment 8: `next: U64`, `exhausted: Bool` и checked padding.

Базовые checked formulas:

```text
seq_live_bytes(T, N)       = N × size(T)
store_live_bytes(T, N)     = 2 × N × size(T)             // initial + current
batch_header_bytes         = 24                          // length + sequence cursor
batch_live_bytes(T, N)     = 24 + N × size(Event<T>)
scheduler_header_bytes     = 32                          // two lengths + sequence cursor
scheduler_live_bytes(T,N)  = 32 + 2 × N × size(Event<T>) // pending + current
```

Static descriptors, IDs и type metadata входят в executable metadata, а не повторяются per Engine. Journal, event-loop snapshots и fixed report добавляются отдельными формулами ADR 0048–0050. Host trace storage не входит в Engine working memory.

`max_event_memory_bytes` ограничивает event-specific Engine memory и возвращает source-free `E4013` при превышении. Сумма существующего non-delay VM working memory и event memory сохраняет `E4005`; delay сохраняет отдельный `E4004`. Invalid policy/resource config — `E4013`; source `seq_get`/Store bounds — `E4010` с absolute frame и проверкой index до read/mutation.

## Последствия

- Generic source algorithms мономорфизируются и не создают runtime generic ABI.
- Empty bounded values имеют определённую semantics и не требуют sentinel capacity.
- Одинаковый logical layout позволяет сравнивать resources и structured checkpoints на всех execution paths.
- Конкретные Rust structs могут использовать иной physical representation, если checked logical bytes и observable semantics сохраняются.

## Проверка

- Hand-written layouts для nested records/variants, padding, empty values, `Event`/`Timed` и cursor.
- Zero/exact/over capacities и checked multiplication/addition около limits без giant allocations.
- Static/runtime Seq elements, static Store initial, get/set/reset, bounds и duration/frame boundaries.
- Generated monomorphization/layout cases и VM/safe/Cranelift resource parity реализованы и приняты в 8C.2: root debug/release по 683 tests, adapter по 32 tests, 0 failed/ignored.
