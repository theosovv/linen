# 0038. Atomic record feedback с раздельными `step(output, next)` values

- Статус: принят для реализации 7G.3. Заменяет ADR 0033 целиком, сохраняя flat atomic state и отклоняя biquad-specific intrinsic.
- Дата: 2026-12-13.
- Связанные документы: `SPEC.md` 0.21.0 §4.8.9, §5.6–§5.7, §5.20, §9 (7G.3); ADR 0007, 0008, 0017, 0023, 0029, 0030, 0031, 0035 и 0037.

## Контекст

Scalar feedback возвращает то же значение, которое становится следующим state. RBJ требует четырёх независимых `f64` histories и веток, где materialized output отличается от next state: при `cutoff <= 0` output равен нулю, при `cutoff >= Nyquist` — текущему input, а все histories очищаются. Предложение ADR 0033 возвращало только State и не могло выразить эти случаи без лишнего persistent output field.

Нужен общий source/IR/VM protocol, который сохраняет left-to-right graph construction, checked conversions, atomic failed-frame behavior, preallocated execution и structured multi-output без generics, runtime ADT или algorithm-specific Kernel operation.

## Варианты

1. Вернуть только State, как в ADR 0033. Теряет endpoint output либо добавляет лишнее persistent field. Отклонено.
2. Добавить отдельный biquad intrinsic. Не решает общую multi-state задачу. Отклонено.
3. Ввести generic `Step<T, S>` и runtime record operations. Требует новой generic type system и усложняет erasure/verifier. Отклонено.
4. Использовать контекстный `step(output, next)` только как terminal result record feedback и effect-only group commit. Сохраняет существующий call/record syntax и erased structured values. Выбрано.

## Решение

### Source grammar и typing

Аннотация binder принимает ранее объявленный nominal record:

```linen
type BiquadState = {
  x1: Sig64,
  x2: Sig64,
  y1: Sig64,
  y2: Sig64,
};

let filtered = feedback(previous: BiquadState, BiquadState {
  x1: 0,
  x2: 0,
  y1: 0,
  y2: 0,
}) {
  let output = /* Sig64 recurrence */;
  let sample = ensure_finite32(narrow(output));
  let next = BiquadState {
    x1: /* current input */,
    x2: previous.x1,
    y1: output,
    y2: previous.y1,
  };
  step(sample, next)
};
```

`step` является контекстной формой только для непосредственного результата block body record feedback. Он не становится reserved word, public builtin или general-purpose function. Scalar feedback сохраняет прежний contract `output == next` и не использует специальную обработку `step`.

State обязан содержать хотя бы одно field. Разрешены только `Sig`, `Sig64` и `U64`; `Float`, `Bool`, `Stereo`, nested records и variants в persistent State запрещены. Fields упорядочены по declaration, независимо от порядка constructor arguments.

Initial обязан быть record constructor того же nominal type с каждым field ровно один раз. Его values вычисляются в source order и должны быть static:

- `Sig`/`Sig64`: static finite `Float`, с checked `f32` conversion для `Sig`;
- `U64`: exact U64 literal либо checked static `u64(Float)`.

Runtime initial и произвольные record-producing initial expressions не входят в этот contract. Existing constructor diagnostics сохраняют приоритет над record-feedback validation.

`step` вычисляет output затем next слева направо. Output может быть `Sig`, `Sig64`, `U64`, `Bool`, `Stereo` либо nominal record, рекурсивно содержащим эти runtime leaves; допускаются nested records и несколько output leaves. `Float`, variants и output без runtime leaves запрещены. Structured output остаётся compile-time container и не создаёт runtime ADT или steady-state allocation. Next обязан иметь ровно тот же State type.

Все conversions, необходимые public result algorithm, выполняются в output expression до `step`. В частности, RBJ передаёт в `step` checked `Sig` sample, сохраняя `f64` output отдельно в next history. Conversions после feedback являются самостоятельными downstream operations и не входят в его state transaction.

Shape/type violations используют `E2100`; checked initial conversions сохраняют существующие `E2104`/`E2105`/`E2107`. Record feedback expression имеет type `Step.output`, а binder — State type.

### IR и bytecode

IR получает compilation-local ordered `StateGroupId` и field indices:

- `FeedbackGroupRead { group, field, initial }` читает previous field и владеет одним `StateId`;
- `FeedbackGroupWrite { group, field, state, value }` материализует next field в typed register без изменения current state;
- `FeedbackGroupCommit { group, fields, outputs }` является effect-only `Unit` node и корнем графа.

`Unit` существует только как внутренний IR effect result, не получает source type, register или output representation. `fields` содержит write NodeIds в declaration order; `outputs` содержит flattened runtime output leaves в source evaluation order. Next expressions вычисляются в source order, после чего writes создаются в declaration order. Commit зависит от всех output/final-conversion nodes и всех writes, поэтому обычный topological verifier доказывает их готовность.

Bytecode использует typed audio/wide/word/predicate operands и per-field `StateId`. Group read/write/commit классифицируются как stateful/mutating operations и не участвуют в CSE, folding или lazy pure regions. Audio-register reuse учитывает reads на commit, чтобы output/next values не были перезаписаны раньше проверки.

### Runtime transaction

Для каждого frame:

1. Group reads возвращают previous current fields.
2. Вычисляются output/final conversions и next expressions; group writes только копируют typed values в собственные registers.
3. Commit проверяет flattened output leaves в source order: `Sig`/`Sig64` finite, `U64`/`Bool` всегда valid. Затем проверяются все next fields в declaration order.
4. После успешной проверки всех values второй проход обновляет все current slots. Output leaves возвращаются через обычные registers и не входят в committed state.

Любая ошибка до commit сохраняет current state. Любая nonfinite output/next ошибка на commit возвращает `E4001` с primary полного `step` expression и абсолютным frame index, оставляет все current fields unchanged и poison VM до reset. Более ранняя explicit checked operation сохраняет собственный origin и первый error.

Reset восстанавливает каждый initial. Function instantiation и record feedback expression получают fresh groups, shared binding сохраняет group, Engines владеют независимыми states. Registers/slots/groups проверяются до VM creation и входят в checked resource model; steady-state allocations отсутствуют.

### Verifier

IR и bytecode verifiers отклоняют:

- malformed group/field/state indices и type/initial mismatches;
- missing/duplicate/out-of-order reads/writes и missing/duplicate commits;
- commit до готовности output/final conversions или любого next field;
- partial field set, повторное использование state/group и operations группы после commit;
- missing effect root, invalid origins и Unit в value/output positions.

Группа содержит ровно один read и один write на declared field и один commit. Commit перечисляет полный ordered field set и typed materialized operands. Debug stripping не меняет execution.

### Source RBJ

`stdlib/filters.ln::biquad_lowpass(input: Sig, cutoff: Sig, q: Sig): Sig` использует четыре `Sig64` fields и exact operation order SPEC/source-first §6.2. Native builtin и `stdlib/native/filters.ln` сохраняются как baseline/current public path. Source candidate получает independent `f64` oracle и полный numeric/error/reset/partition/allocation/performance corpus; canonical switch не выполняется в 7G.3.

## Последствия

- Source выражает multi-state algorithms и отдельный materialized output через общий Kernel mechanism.
- Output не добавляет persistent field и не читается как previous state на следующем frame.
- Empty State и runtime/general record initial отклоняются явно, а не получают скрытый dummy slot или evaluator.
- Internal `Unit` добавляет effect-only IR node, но не расширяет source type system или stable serialized ABI, которого по-прежнему нет.
- Atomic commit требует двух проходов по values и явных lifetime dependencies в optimizer/codegen.
- Backend, canonical migration и native deletion остаются последующими этапами 7G.4–7G.6.

## Проверка

- Exact parser/sema diagnostics для State shape, initial, `step`, output/next types и spans.
- Generated flat states размеров 1/2/4/resource maximum против independent naive state machine.
- Malformed IR/bytecode protocols, origins, None/Baseline parity и debug stripping.
- Failed first/middle/last next field, nonfinite output/narrow, unchanged state и poison/reset.
- Fresh/shared groups, two Engines, partitions, repeated processes, exact/over resources и zero steady-state allocations.
- Independent RBJ impulse/step/high-Q/endpoint/nonfinite oracle, source/native differential и release benchmark с compile/create/VM/E2E раздельно.
