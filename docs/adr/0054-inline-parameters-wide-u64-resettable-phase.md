# 0054. Inline-only source parameters, wide_u64 и resettable phase для 8C.6

- Статус: принят и реализован в production 8C.6; следующий production подэтап — 8C.7.
- Дата: 2026-12-21.
- Связанные документы: `SPEC.md` 0.37.0 §4.8.7, §4.11, §7.12, §9 (8C); ADR 0024, 0030, 0041, 0045–0051.

## Контекст

Production 8C.2–8C.5 предоставляет generics, bounded values/CFG, events и scheduler. Минимальные source probes перед 8C.6 подтвердили три пробела: inline lambda отклоняется в аргументе пользовательской функции с `E2310`, `wide(U64)` получает `E2100`, а source не имеет Euclidean modulo для точной resettable phase recurrence.

Эти ограничения блокируют canonical generic transforms, position-based `LinearTo` и trigger APIs. Требуются общие compile-time/numeric primitives; musical algorithms по-прежнему принадлежат source stdlib.

## Варианты

1. Algorithm-specific native map/filter/notes/automation/PM operations. Дублирует source algorithms и связывает Kernel с transforms. Отклонено.
2. Runtime function values/closures. Требует runtime ABI, dynamic dispatch и усложняет resource/backend model. Отклонено.
3. Только named function references. Не поддерживает согласованные anonymous inline mappers. Отклонено.
4. Explicit compile-time function parameter `(T) => U` с подстановкой при inlining/мономорфизации. Сохраняет statically resolved bodies и bounded CFG. Выбрано.
5. Ramp через `narrow_u64` и `wide`. Округляет `U64` через `f32` до точного f64 ratio и меняет границы. Отклонено.
6. Source phase через raw-phase offset. Сохраняет зависимость округления от pre-reset phase и не воспроизводит точную recurrence. Отклонено.
7. Общие `wide_u64` и `phase_with_reset` primitives на существующих typed execution paths. Сохраняют явную numeric semantics и один state contract. Выбрано.
8. Eager generic `select_value` для runtime records/variants. Раскладывается на существующие scalar selects и не требует нового runtime ABI. Выбрано для conditional source transitions, которые нельзя выразить scalar-only selects.

## Решение

### Inline-only function parameters

Function parameter annotation допускает compile-time function type:

```linen
let apply = <T, U>(value: T, mapper: (T) => U): U => mapper(value);
let answer = apply(0.4, (input) => input * 2);
```

Допускается несколько parameter types: `(State, Event<T>) => State` описывает reducer. Эта форма разрешена только для function parameters. Function type нельзя использовать как result, binding/record/variant field, payload, Seq/Store element или runtime host value.

Аргумент обязан быть anonymous inline function либо ссылкой на другой inline-only parameter с совместимой сигнатурой. Обычные top-level functions остаются вызываемыми по имени и не становятся function values. Lambda получает параметры из ожидаемой сигнатуры; arity, input/result types и generic substitutions проверяются до lowering. Lambda не может escape.

Вызов inline parameter разрешается как named call внутри соответствующей функции. При graph-construction inlining фактическое тело подставляется в call site с обычными lexical immutable captures, source origins, left-to-right argument evaluation и fresh-state правилами. Runtime closure, function pointer, dynamic dispatch и allocation не создаются. Вложенные bounded loops получают уже конкретное typed тело. Read-only fold допускает подстановку только при доказанном read-only теле; mutations/stateful DSP сохраняют `E2310`.

### Уточнение inference и read-only проверки в ADR 0058 (`SPEC.md` 0.39.0)

При omitted generic arguments unresolved `Parameter` в позиции результата или параметров лямбды не передаётся как обязательный expected type до unification: несвязанный по параметрам лямбда-аргумент откладывается в inference pass после конкретных аргументов (runtime порядок left-to-right не меняется), а тело лямбды с несвязанным `U` выводит тип результата само. Read-only проверка fold подставляет фактическое тело лямбды для `(T) => U` parameter и учитывает read-only call arguments, поэтому чистое `twice(x, (v) => ...)` внутри `fold` разрешено, а `store_set`/DSP в подставленном теле получает `E2310`.

### Eager structured `select_value`

```text
select_value<T>(condition: Bool, when_true: T, when_false: T): T
```

`T` обязан иметь checked finite runtime layout. Condition и обе ветви вычисляются слева направо ровно один раз, как у существующих eager selects. Ветви имеют один nominal type/layout; Float lift и обычные coercions применяются до lowering. Records, runtime variants и Option выбираются рекурсивно по tag/fields/payload через существующие scalar `Select` nodes. Containers, control values, inline functions и unresolved generics запрещены. Effects обеих ветвей выполняются до selection; lazy behavior не подразумевается.

### Materialized transform identity

Canonical source `map`/`filter` не мутируют исходный batch. Их derived output использует обычный `emit`, поэтому каждая derived occurrence получает новый Engine EventId и output per-store sequence в порядке source batch. Исходные `(at, EventId, sequence)` и committed source trace остаются неизменными; EventId не переиспользуется в другой queue. Merge аналогично создаёт derived occurrences в явном source-priority порядке. Metadata-preserving transport не требуется для принятого source-only API.

### `wide_u64`

```text
wide_u64(input: U64): Sig64
```

Operation выполняет один явный Rust/IEEE `u64 as f64` conversion в исходном operation order. Результат всегда finite; values выше `2^53` могут округляться по стандартному conversion, без hidden clamp или ошибки. Это не меняет существующие `wide(Sig)` и `narrow_u64(U64): Sig`.

Automation сохраняет position/duration как `U64` для comparisons, increment и exact target boundary. Только numerator/denominator position-based formula проходят `wide_u64`; target при `next_position >= duration` присваивается напрямую. Поэтому rounding ratio не сдвигает target frame и не накапливается между frames.

### `phase_with_reset`

```text
phase_with_reset(reset: Bool, frequency: Sig): Sig64
```

Primitive владеет одной независимой f64 phase с initial/reset `0`, как `phase`. На каждом frame сначала проверяется finite frequency. При ошибке возвращается существующий `E4001` с frequency origin/call chain и phase не меняется. Затем current выбирается как `0` при `reset=true`, иначе saved phase; current возвращается до update:

```text
next = (current + f64(frequency) / f64(sample_rate)).rem_euclid(1.0)
```

Reset frame поэтому выводит `0` и сохраняет обычный first update. Negative/zero/high finite frequencies, poison/reset, state isolation, origins и preallocation совпадают с `phase`. Existing `phase(frequency)` сохраняет прежний opcode/numeric/diagnostic behavior; source `pm_sine_with_trigger` использует новый primitive после frequency/index/modulation checks.

### Execution и resources

`wide_u64` получает typed IR/bytecode/`FrameKernelIr` conversion на VM/safe/Cranelift. `phase_with_reset` получает Bool operand и существующий phase state kind, с checked verifier/codegen/helper paths на всех executors. Обе operations deterministic, preallocated и не добавляют steady-state allocations. `None`/`Baseline`, debug stripping, partitions, offline/fake realtime и independent Engines сохраняют samples/traces и первый diagnostic.

## Последствия

- Source stdlib может принимать пользовательские mappers без runtime generic ABI.
- Automation сохраняет полный `U64` duration lifecycle и exact target boundary; f64 intermediate rounding остаётся явным.
- Trigger PM получает точный reset recurrence без source-only approximation.
- Новые primitives общие и не содержат notes, MIDI, parameter names или patterns.
- ADR 0040 и current execution defaults не меняются.

## Проверка

- Parser/sema positive/negative cases для `(T) => U`, generic inference, arity/type mismatch, captures, nested substitution и escape rejection.
- Generated mapper/filter сравниваются с naive source-order model; read-only mutation получает exact `E2310`.
- `wide_u64`: 0, 1, `2^53−1`, `2^53`, `2^53+1`, `u64::MAX` и backend bitwise parity с независимым `as f64` expected.
- `phase_with_reset`: sample 0, repeated/held reset, negative/zero/high/nonfinite frequency, unchanged failed state, reset/isolation/partitions и free-running equivalence.
- Full VM/safe/Cranelift, optimizer/debug/offline/fake-realtime/resource/allocation matrix и root/adapter debug/release/static corpus.
