# 0033. Flat record feedback с атомарным group commit

- Статус: заменён ADR 0038; исходный proposal сохранён для истории, реализация по этой редакции не выполнялась.
- Дата: 2026-12-12.
- Связанные документы: `SPEC.md` 0.19.0, ADR 0007, 0008, 0017, 0023, 0030, 0032 и 0034.

## Контекст

Single-slot typed feedback переносит one-pole и SplitMix64, но RBJ требует четырёх `f64` histories и атомарного commit после проверки output/conversion/next states. Независимые feedback writes могли бы оставить частично обновлённое состояние после ошибки. Нужен общий state mechanism для RBJ и будущих фильтров/ADSR.

## Варианты

1. Оставить RBJ native. Не выполняет source-only цель.
2. Использовать `Sig = f32` history. Меняет numeric semantics. Отклонено.
3. Добавить biquad-specific intrinsic. Не помогает другим stateful algorithms. Отклонено.
4. Разрешить flat nominal record состояние в `feedback` и сделать group commit атомарным. Выбрано.

## Решение

### Source contract

`feedback` binder может иметь nominal flat record type:

```linen
type BiquadState = {
  x1: Sig64,
  x2: Sig64,
  y1: Sig64,
  y2: Sig64,
};
```

```linen
feedback(previous: BiquadState, {
  x1: 0,
  x2: 0,
  y1: 0,
  y2: 0,
}) {
  let output = /* next output */;
  BiquadState {
    x1: input,
    x2: previous.x1,
    y1: output,
    y2: previous.y1,
  }
}
```

Разрешённые field types — `Sig`, `Sig64`, `U64`. Все поля обязаны быть primitive, ordered по declaration и иметь static initial values: `Float` для `Sig`/`Sig64`, exact U64 literal или checked `u64(Float)` для U64. Nested records/variants, runtime initial, Bool и Stereo state не поддерживаются.

Self-name имеет nominal record type и обычный resolved `BindingId`. Initial constructor принадлежит тому же record и содержит каждое поле ровно один раз. Body возвращает record того же типа; field projection сохраняет resolved `FieldId` и source spans.

### IR/bytecode/VM

Каждая record feedback expression получает compilation-local `StateGroupId` и ordered per-field `StateId` slots. IR различает:

- `FeedbackGroupRead { group, field, initial }` — возвращает предыдущее field value;
- `FeedbackGroupWrite { group, field, value }` — материализует следующее field value без state commit;
- `FeedbackGroupCommit { group, fields }` — проверяет и атомарно сохраняет весь ordered next state.

Read/write/commit сохраняют обычный canonical evaluation order. `FeedbackGroupWrite` является eager observable operation, а не чистым value computation. Commit завершается только после всех writes и перед любом последующим использованием next state. Projection результата record использует materialized write values, поэтому output доступен без повторного state read.

VM выполняет двухфазный protocol:

1. Read initial/current fields.
2. Вычислить output и materialize все next fields.
3. Проверить output/final `f32` conversion и каждое next value. `Sig`/`Sig64` обязаны быть finite; U64 всегда valid.
4. Только после успеха всех проверок обновить все slots одним action. Иначе ни один slot не меняется, VM poisoned до reset.

Reset восстанавливает каждый initial field. Создание function call и Engines создают независимые groups. Все groups/slots/registers preallocated и учитываются в resource/VM budgets; steady-state allocations отсутствуют.

### Verifier

- Group/field/state indices находятся в диапазонах и имеют соответствующие numeric types.
- Каждое поле group имеет ровно один read и один write перед единственным commit.
- Commit содержит ровно ordered field set и не дублируется. Missing/duplicate/mismatched writes являются structural errors до VM creation.
- Initial values static и соответствуют field types. Ни одно next state не используется до commit.
- Origins существуют для read/write/commit, debug stripping не меняет samples.

### RBJ migration

`stdlib/filters.ln::biquad_lowpass` использует `BiquadState` и прежнюю direct RBJ form: coefficient normalization, order операций, Q lower clamp, endpoint history clear и final conversion сохраняются. Native implementation сначала служит baseline, затем переносится только в independent test-support перед deletion по ADR 0034.

## Последствия

- RBJ и пользовательские multi-state algorithms выражаются обычными nominal records и source functions, без algorithm-specific Kernel state.
- Single-slot `Sig`/`Sig64`/`U64` feedback остаётся совместимым; record feedback не меняет его protocol.
- Record state не является runtime general-purpose mutable object: только flat preallocated group с known fields и one-frame update. Dynamic allocation, nested records, arbitrary graph mutation и hidden host storage отсутствуют.

## Проверка

- Static initial/type/field diagnostics с exact codes/SourceIds/spans.
- RBJ impulse/step/high-Q/endpoints и bitwise native/source samples/PCM.
- Nonfinite каждого input/output/history, unchanged failed state и первый diagnostic.
- Fresh/shared groups, reset, partitions, repeated processes, debug stripping и independent Engines.
- Verifier corruption, resource/VM budgets, optimizer parity и zero steady-state allocations.
