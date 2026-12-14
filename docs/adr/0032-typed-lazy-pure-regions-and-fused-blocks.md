# 0032. Typed lazy pure regions и generalized fused blocks

- Статус: заменён ADR 0035 в corrective 7G.2. Lazy pure regions приняты отдельно; `FusedBlock` отклонён и удалён как неудачный WIP execution experiment. Ниже сохранён исходный proposal для истории, а не текущий нормативный contract.
- Дата: 2026-12-12.
- Связанные документы: исходные `SPEC.md` 0.19.0, ADR 0004, 0005, 0009, 0019, 0029, 0030, 0031, 0033 и 0034; замена — `SPEC.md` 0.20.0, ADR 0035 и 0037.

## Контекст

7G показал bitwise native/source parity, но source graphs содержат намного больше instructions и registers: `square_polyblep` — 111 против 3, `saw_polyblep` — 55 против 3, one-pole — 41 против 5. Каждый frame исполняет все operations, включая обе ветки eager `select`. Baseline optimizer 7F не выполняет typed CSE/forwarding/reuse для новых banks и не объединяет pure instruction sequences.

Проблема относится ко всем будущим source algorithms, а не к конкретным stdlib functions. Нужны общие гарантии оптимизации без algorithm-specific builtins и без изменения output, diagnostics или state.

## Варианты

1. Оставить interpreted eager graph и принять regression. Отклонено пользователем.
2. Добавить native intrinsic для каждого bottleneck. Закрепляет algorithm-specific Kernel и не помогает сторонним libraries. Отклонено.
3. Полный JIT/AOT. Требует отдельной архитектуры, representation/security decisions и работы с machine code. Не входит в corrective.
4. Typed CSE/forwarding/reuse, lazy pure regions и verified fused blocks. Сохраняет portable execution и применимо к произвольным пользовательским graphs. Выбрано.

## Решение

### Typed optimization

`OptimizationLevel::Baseline` расширяется, `None` сохраняет прежний artifact/oracle.

- CSE получает typed keys для новых pure constants/conversions/math/compare/select и U64 operations. Checked/stateful/mutating operations по-прежнему не объединяются.
- `Float → Sig64` forwarding использует исходный exact `f64` без narrowing. Wide/word/predicate buffers получают deterministic lifetime reuse с запретом same-instruction aliasing и сохранением output/state boundaries.
- Verified pure instructions сгруппированы в `Instruction::FusedBlock`. Каждый block хранит typed instructions и их `NodeOrigin` values, исполняется в прежнем порядке без algorithm-specific dispatch и не содержит checked/stateful/output operations.
- Nested fused blocks запрещены. Lazy regions представляются отдельными typed instructions и не входят в обычные fused groups.

Fused block меняет только execution layout. Он обязан проходить structural/origin verifier и bitwise optimized/unoptimized comparison для samples/PCM и exact comparison для diagnostics/first error.

### Lazy pure select

Добавляются builtins, отличающиеся от существующего eager `select*`:

```text
lazy_select32(condition: Bool, when_true: Sig, when_false: Sig): Sig
lazy_select64(condition: Bool, when_true: Sig64, when_false: Sig64): Sig64
lazy_select_u64(condition: Bool, when_true: U64, when_false: U64): U64
```

Condition вычисляется первым. Вычисляется только выбранная branch. Это не short-circuit для stateful/checked expressions: compiler обязан доказать, что каждый node обеих branch regions `Pure` по ADR 0029/0030 и что region не имеет eager roots вне своего selected result. Иначе compilation использует обычный eager select, а не небезопасную lazy форму.

Разрешённые lazy operations — constants, checked-at-compile lifts, arithmetic/conversions и pure math/compare/select. `ensure_finite*`, `phase_step`, phase/state reads/writes, delay, `Pan` и любые checked/stateful/mutating operations запрещены в lazy regions. Pure division, NaN/Inf-producing arithmetic и overflow conversion допускаются, поскольку сами по себе не возвращают diagnostic.

Nested lazy regions допускаются. Их nodes/origins проверяются рекурсивно, external inputs являются immutable values, inner evaluation не выполняет host I/O или allocations. Source function inlining сохраняет обычные fresh/sharing rules; non-pure function вызывает eager fallback для всего соответствующего select.

### Acceptance

- Positive/negative lazy-region effect proofs, nested selects, external sharing, fresh-state negative controls.
- Bitwise optimized/unoptimized mono/stereo samples и PCM/WAV, exact diagnostics/first frame/poison/reset.
- Typed verifier corruption, recursive origin validation, register/state budgets и zero new steady-state allocations.
- Representative VM-only benchmarks должны показать устранение не-selected pure work и меньшее dispatch count. 5% native/source budget ADR 0031 остаётся обязательным для source-only deletion.
- Gain/mix structural identity учитывается отдельно от timing noise. Benchmark использует paired implementations и достаточно длинные медианы; compile/create не смешиваются с VM-only.

## Последствия

- Pure source algorithms получают меньшее число dispatch operations и не вычисляют невыбранные ветки.
- Eager `select*` сохраняется для observable side effects и прежних programs; `lazy_select*` имеет явный checked contract.
- Stable serialized bytecode ABI и JIT/AOT не добавляются. Новые internal instructions остаются нестабильными.
- Source stdlib может использовать lazy select только там, где regions действительно pure; обычные пользовательские libraries получают тот же mechanism.

## Проверка

- Все прежние suites и новые effect/fusion/lazy vectors в debug/release.
- Source/native parity для PolyBLEP, waveform branches, pan и filters без изменения first diagnostic.
- Per-algorithm node/instruction/register counts и paired native/source timings фиксируются до решения ADR 0034.
