# 0029. Correctness-first baseline optimizer с bitwise observability

- Статус: принят.
- Дата: 2026-12-12.
- Связанные документы: `SPEC.md` 0.17.0 §5.6–§5.8, §5.17, §7 и этап 7F; дополняет ADR 0004, 0005, 0007, 0009, 0019, 0021 и 0027.

## Контекст

До 7F lowering создаёт canonical DAG, codegen выделяет регистр на узел и явно материализует каждый `Float → Sig` lift. Это простой и проверенный baseline, но source-композиции повторяют чистые вычисления, расходуют лишние audio buffers и выполняют известные scalar operations на каждом frame.

Eager roots сохраняют runtime errors неиспользуемых bindings, аргументов и locals. Поэтому удаление «неиспользуемого» source binding несовместимо с языком. `Purity::NoSideEffects` у builtin descriptor также не означает разрешение CSE: oscillator/noise/filter/delay имеют свежое состояние, а `Pan` и protected state transitions содержат runtime checks.

Пользователь явно поручил полную реализацию всех направлений §5.17, выбрал bitwise optimized/unoptimized parity и `Baseline` в `CompileConfig::default()`.

## Варианты

1. **Только local peephole в VM.** Даёт отдельные улучшения, но смешивает оптимизацию с dispatch и не решает CSE/DCE/resource layout системно.
2. **Агрессивный числовой optimizer.** Reassociation, алгебраические identities и audio constant folding могут сократить граф, но меняют f32 rounding, signed zero/NaN и диагностику.
3. **IR transforms + проверяемый codegen layout.** Отделяет чистые graph transforms от rate/lift и buffer allocation, сохраняя unoptimized oracle и существующий VM dispatch.
4. **Общий audio tolerance между optimized/unoptimized.** Упрощает числовые transforms, но скрывает малые изменения сигнала; при выбранном correctness-first этапе требуется bitwise parity.

Выбран вариант 3 с вариантом 4 как запрещённым для принятых transforms.

## Решение

### Конфигурация и границы pipeline

```text
CompileConfig.optimization: OptimizationLevel
OptimizationLevel::{None, Baseline}
default = Baseline
```

`None` сохраняет прежний lowering/codegen как явный oracle. `Baseline` применяет finite scalar constant folding, pure CSE с compaction, constant-rate scalar forwarding/lift elimination и audio-register lifetime reuse. Прямые `ir::lower*` и `bytecode::codegen` остаются низкоуровневыми unoptimized seams; configured compile facade использует новые pass entry points.

Каждый pass получает уже verified artifact и возвращает verified artifact. После transformed IR повторяются origin/delay checks; transformed bytecode проходит structural и origin verifiers. Optimizer не выполняет I/O, не читает clock/environment и не использует `HashMap` iteration для выбора представителя или layout.

### Numeric и observable contract

Для одинаковых logical sources, `RenderConfig`, sample rate и partitions:

- optimized и unoptimized mono/stereo samples совпадают по `f32::to_bits`;
- PCM16/WAV bytes, sample count, reset sequence и random streams совпадают точно;
- diagnostic code/kind, `SourceId`, primary/secondary spans и порядок labels совпадают;
- первый runtime error сохраняет absolute zero-based frame и poison/reset behavior;
- `NodeId`, instruction index, audio register и `StateId` могут перенумеровываться и не являются observable compatibility identity;
- существующий `2e-5 + 2e-5 × abs(expected)` остаётся допуском только для независимых transcendental/reference comparisons, а не для optimized/unoptimized.

Scalar folding выполняет ровно исходную unary/binary `f64` operation без reassociation. Результат заменяется на `ConstFloat` только если он finite; signed zero сохраняется через битовое равенство/keys. Nonfinite-producing scalar operation остаётся runtime IR operation. Audio arithmetic, filters и oscillators не сворачиваются и не реассоциируются.

### Классификация effects

`NodeOp` получает центральную optimizer classification:

| Class | Operations | Transform rights |
|---|---|---|
| `Pure` | `ConstFloat`, lift, unary/binary arithmetic, `Stereo` | Folding по правилам выше, CSE, orphan DCE |
| `Checked` | `Pan` | Нет CSE; сохраняется check и origin |
| `Stateful` | phase oscillators, `Noise`, filters, `Delay`, `FeedbackRead` | Нет CSE/слияния/удаления |
| `StateMutation` | `FeedbackWrite` | Нет CSE/переупорядочивания/удаления |

Класс относится к lowered operation, а не только к имени builtin. Два вызова stateful function сохраняют независимые state slots даже при одинаковых аргументах и seeds.

### Folding, CSE и DCE

- Finite scalar folding является compile-time hoisting вычисления; отдельного VM scalar scheduler этот slice не вводит.
- CSE использует детерминированный ordered key из operation, typed result и уже remapped inputs. `ConstFloat` ключ использует `to_bits`, поэтому `0.0` и `-0.0` различаются.
- CSE сохраняет первый canonical representative и его точный origin. Более поздние чистые occurrences перенаправляются к нему; stateful/checked operations остаются отдельными узлами.
- Compaction удаляет только вновь unreachable pure nodes. Число и порядок eager roots сохраняются, IDs переназначаются. Source bindings специально не удаляются как «dead».
- Если compaction обнаруживает unreachable effectful node, это internal optimizer invariant error, а не разрешение удалить состояние.

### Constant-rate analysis и lift elimination

Минимальный rate slice различает только:

- `Constant`: `Float` nodes и их явные `LiftFloatToSig`;
- `Audio`: остальные `Sig`/`Stereo` computations.

Это не control-rate execution model. Арифметика над lifted signals не переводится в `f64`, поскольку такой fusion изменил бы промежуточное f32 rounding.

Codegen может передать scalar `Float` напрямую в уже поддерживающий `Operand::Scalar` consumer вместо материализации lift. Consumer выполняет тот же checked-value `f64 → f32` cast, что и исходный `Lift`, поэтому биты не меняются. Lift остаётся материализованным для audio-only `NegAudio`, `MakeStereo` и output layout; при смешанных consumers допускаются одновременно materialized audio и scalar uses.

### Buffer lifetime/reuse

После codegen linear-scan интервалы `[definition, last_read]` строятся в instruction order текущей sample-major VM.

- Обычный audio register можно повторно использовать только после последнего read.
- Destination не совпадает с любым source той же instruction; stereo destinations различны.
- Dedicated output registers не участвуют в ordinary pool.
- State slots, delay buffers, instruction ordering, arithmetic operands и debug origins не меняются.
- Structural verifier выполняется до и после allocation; liveness учитывает feedback read/write в пределах каждого frame.

### Benchmark и regression budget

Каждый slice измеряется отдельно от functional CI на representative source `stdlib/mixing.ln` и stateful DSP graphs. Harness разделяет compile, Engine/VM creation, VM-only steady-state и offline end-to-end render, использует release profile, warmup, повторные измерения и median.

До 7G установлен budget:

- нулевые sample/PCM/diagnostic расхождения и zero new steady-state allocations;
- state slots и delay memory не растут; audio registers не растут;
- canonical-switch regression budget — не более 5% по median VM-only и end-to-end на representative corpus;
- transform должен дать измеримое уменьшение nodes/instructions/registers либо воспроизводимое timing improvement. Отсутствие такой пользы блокирует включение в `Baseline`.

Benchmark результаты относятся к указанному commit/working tree, toolchain/profile и environment и не становятся flaky CI assertions.

Дополнение 7G: ADR 0031 сохраняет no-register-growth для optimizer on/off одной implementation. Для native/source migration typed wide/word/predicate registers и physical feedback slots могут отличаться; они проверяются resource/VM budgets и публикуются с deltas. Остальные numeric, zero-allocation и 5% median gates сохраняются.

## Последствия

- Обычные compile/executable calls и CLI получают `Baseline`; `OptimizationLevel::None` сохраняет независимый execution oracle.
- Внутренние graph/bytecode layouts меняются без stable serialized ABI. Source syntax, DSP formulas, CLI arguments и WAV format не меняются.
- Все текущие fresh-state operations имеют одну центральную classification; будущие probes обязаны добавить observable classification до включения соответствующего op.
- VM dispatch, realtime host и Engine lifecycle не требуют второго execution semantics.
- Constant-rate slice не заявляет general control-rate optimizer, SIMD, JIT, loop/vector optimizer или audio arithmetic fusion.

## Проверка

- Explicit folding vectors: finite operations, overflow/division nonfinite controls, signed zero, exact origins.
- CSE/DCE: duplicate pure graphs, root order, duplicate `Stereo`, negative `Pan`, fresh oscillator/noise/filter/delay/feedback state.
- Optimized/unoptimized generated corpus: mono/stereo, modules/functions/structured graphs, all required block sizes и deterministic variable partitions, reset, poison и debug stripping.
- Nonfinite frequency/position/state/output: exact diagnostic code/SourceId/spans/labels и первый frame, включая ошибку после нулевого frame.
- Verifier corruption и post-pass validity; register reuse aliasing/stereo/output/feedback boundaries.
- Resource counts и thread-isolated steady-state allocations.
- Release benchmark с VM-only/end-to-end separation и зафиксированными graph/config/repetitions/median.
- Полный debug/release/general/compatibility/differential/properties/static/doctest/rustdoc набор.
