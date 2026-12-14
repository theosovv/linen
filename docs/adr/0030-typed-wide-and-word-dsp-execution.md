# 0030. `Sig64`/`U64`, typed math/select и generalized feedback для source DSP

- Статус: принят и реализован в 7G. Заменяет ADR 0024 только в части запрета source composition поверх отдельного phase/state representation; numeric formulas `f64` phase и fused PM boundary сохраняются.
- Дата: 2026-12-12.
- Связанные документы: `SPEC.md` 0.18.0 §4.8.7, §5.14–§5.15, §5.19, §7, §9 (7G), §10; ADR 0003, 0005, 0006, 0008, 0009, 0013, 0015, 0016, 0017, 0019, 0024, 0025, 0029 и 0031.

## Контекст

После 7F native и source `gain`/`mix` уже сосуществуют, а baseline optimizer доказал bitwise parity. Остальные алгоритмы нельзя перенести обычными функциями над текущим `Sig = f32` без изменения наблюдаемой семантики:

- oscillator phase и waveform intermediates используют `f64`;
- filter coefficients/history используют `f64`, а ошибочный frame не должен частично обновлять историю;
- PolyBLEP требует comparisons/select, `abs`, phase step и строгого порядка операций;
- `pan` использует именно `f32` trigonometry;
- SplitMix64 требует точных `u64` literals, wrapping arithmetic, shifts/XOR и resettable unsigned state.

Пользователь явно выбрал максимальную миграцию на source stdlib через общие `Sig64` primitives и отдельный `U64` slice. После первоначального scaffold пользователь явно поручил агенту полную реализацию этапа. Цель этого решения — общий минимальный execution kernel, а не специальные compiler builtins для каждого oscillator/filter.

## Варианты

1. **Перевести алгоритмы на существующий `Sig = f32`.** Маленький diff, но меняет phase, filter history, samples и nonfinite behavior. Отклонено.
2. **Только отдельный `Phase`.** Достаточен для части oscillators, но не решает `f64` filter history и unsigned noise. Отклонено как неполное решение.
3. **Полностью generic `Signal<T>`/numeric type system.** Унифицирует представление, но требует широкой переработки type checker, monomorphization, IR/bytecode и diagnostics без текущего consumer за пределами конкретных трёх runtime representations. Отложено.
4. **Fused native builtin для каждого алгоритма.** Сохраняет производительность, но не позволяет писать сами algorithms на Linen и закрепляет расширение Kernel ради dogfooding. Отклонено как основная стратегия.
5. **Явные typed runtime banks `Sig`, `Sig64`, `U64` и `Bool`, общие math/compare/select и typed feedback.** Сохраняет существующий `Sig`, делает conversions/numeric semantics явными и покрывает все текущие candidates независимыми slices. Выбрано.

## Решение

### Типы и conversions

```text
Float   graph-construction finite f64; прежний контракт
Sig     per-frame f32; прежний контракт
Sig64   per-frame f64
U64     per-frame unsigned 64-bit word
Bool    per-frame predicate
Stereo  ровно два Sig channels; прежний контракт
```

`Sig64`, `U64` и `Bool` распознаются контекстно в type annotations и не становятся новыми reserved words. Они допускаются в bindings, function parameters/results и structured fields по обычным sharing/fresh-state rules. `out` по-прежнему принимает только `Sig`/`Stereo`; `Sig64`, `U64` и `Bool` требуют явного последующего преобразования/selection в поддерживаемый output.

Implicit conversion остаётся только числовым widening в ожидаемый runtime numeric type:

- `Float → Sig` сохраняет checked `f64 → f32` conversion;
- `Float → Sig64` сохраняет точный finite `f64` без narrowing;
- `Float → U64` отсутствует; используется checked static `u64(seed)`;
- `Sig ↔ Sig64`, `Sig ↔ U64`, `Sig64 ↔ U64` и любые conversions с `Bool` неявно запрещены.

Typed AST получает отдельные conversion nodes; implicit lift не скрывается в VM operand. Kernel conversions и math используют явные width-specific names:

```text
wide(input: Sig): Sig64                  # f32 → f64, включая IEEE NaN/Inf
narrow(input: Sig64): Sig                # f64 → f32, включая IEEE NaN/Inf/overflow
narrow_u64(input: U64): Sig              # u64 → f32, round как Rust `as f32`
u64(seed: Float): U64                    # static checked seed domain, E2107
sample_rate(): Sig64                     # validated u32 rate → f64
```

`wide`/`narrow` сами не добавляют runtime finite check. Проверка является отдельной наблюдаемой операцией, чтобы source algorithm мог выбрать точное место ошибки до state commit:

```text
ensure_finite32(input: Sig): Sig
ensure_finite64(input: Sig64): Sig64
```

Обе операции возвращают исходное value при finite и возвращают `E4001` с absolute zero-based frame при NaN/Inf. Primary — полный conversion/check call с фактическими inner-to-outer origins. `u64` принимает только compile-time finite integer `0..=2^53−1`; `-0` эквивалентен `0`, а `E2104`/`E2105` сохраняют приоритет над `E2107`.

### Arithmetic, comparisons и select

Unary `-`, `+`, `-`, `*`, `/` над `Sig64` используют `f64` IEEE operations в исходном source order. Mixed `Sig`/`Sig64` запрещён; `Float` lift выполняется в тип соответствующего runtime operand. `Float` arithmetic и существующий `Sig` не меняются.

`U64` поддерживает unary `-`, `+`, `-`, `*` как wrapping modulo `2^64`; division отсутствует. `^` — bitwise XOR, `<<`/`>>` — wrapping left/logical-right shifts с count `rhs & 63`. Никакого signed interpretation, saturation, panic или host dependency нет.

Hex literal `0x`/`0X` и 1–16 ASCII hex digits создаёт `U64` exact constant. Другие bases и underscores в первом slice отсутствуют. Empty/invalid/overflow literal получает `E1001` на полном непрерывном literal. Decimal `U64` literals не добавляются: checked `u64(Float)` сохраняет существующий seed API.

Comparisons `<`, `<=`, `>`, `>=`, `==`, `!=` над одним runtime numeric type `Sig`, `Sig64` или `U64` возвращают `Bool`. Float comparisons используют IEEE: NaN не равен себе, ordered comparisons с NaN false, signed zeros равны. `U64` comparisons точные. Static `Float` comparisons и `Bool` arithmetic в этом slice отсутствуют.

```text
select32(condition: Bool, when_true: Sig, when_false: Sig): Sig
select64(condition: Bool, when_true: Sig64, when_false: Sig64): Sig64
select_u64(condition: Bool, when_true: U64, when_false: U64): U64
```

Condition вычисляется первым, затем branches слева направо ровно один раз. Обе branches eager: stateful nodes и errors не становятся conditional. Select выбирает value без runtime graph branch и без скрытого short-circuit. `true`/`false` создают `Bool` constants; `Bool` не допускается как `out` или feedback state в 7G.

Новый grammar размещает comparisons ниже shifts, shifts ниже XOR, XOR ниже существующей additive arithmetic, а pipeline остаётся более низким приоритетом. Comparison non-associative: цепочка `a < b < c` получает `E1100`, а не неявный Bool/numeric coercion.

### Numeric math и phase

```text
sin32(input: Sig): Sig              # f32::sin
cos32(input: Sig): Sig              # f32::cos
min32(a: Sig, b: Sig): Sig          # f32::min
max32(a: Sig, b: Sig): Sig          # f32::max

sin64(input: Sig64): Sig64          # f64::sin
cos64(input: Sig64): Sig64          # f64::cos
exp64(input: Sig64): Sig64          # f64::exp
abs64(input: Sig64): Sig64          # f64::abs
min64(a: Sig64, b: Sig64): Sig64    # f64::min
max64(a: Sig64, b: Sig64): Sig64    # f64::max

phase(freq: Sig): Sig64
phase_step(freq: Sig): Sig64
```

Math сохраняет IEEE values и не добавляет finite check. `min`/`max` повторяют соответствующую Rust operation без алгебраической подмены. Source formulas обязаны сохранять порядок умножения/division и одну final conversion там, где требует baseline; reassociation и fast-math запрещены.

`phase` владеет только общей phase recurrence:

```text
frequency: finite runtime f32
phase_step = f64(frequency) / f64(validated sample_rate)
output = current f64 phase in periods
next_phase = (phase + phase_step).rem_euclid(1.0)
```

Initial/reset phase равна `0.0`, invariant после успешного update — `[0,1)`. Output предшествует update; downstream math того же frame видит returned current phase. Negative/zero/above-Nyquist frequency сохраняют существующую семантику. Nonfinite frequency возвращает `E4001` с primary frequency expression, absolute frame и без state update; VM poison/reset сохраняется. Каждый call получает fresh phase state.

`phase_step` выполняет ту же checked `f32 → f64` frequency conversion и `frequency / sample_rate` без state. Он нужен PolyBLEP без повторного phase node. `sample_rate()` даёт filters исходный validated rate без reassociation `cutoff / rate` с остальными коэффициентами.

ADR 0024 продолжает определять fused PM numeric boundary 8B. В 7G source sine/naive/PolyBLEP algorithms используют `phase`, но PM name/signature и собственный PM intrinsic не создаются досрочно.

### Typed feedback и state protection

Существующий syntax расширяется только явной аннотацией binder:

```ebnf
feedback_expr = "feedback", "(", identifier, [ ":", feedback_type ],
                ",", expr, ")", block_expr ;
feedback_type = "Sig" | "Sig64" | "U64" ;
```

Без аннотации feedback остаётся `Sig`. Для `Sig64` initial является static finite `Float` с точным `Float → Sig64`; для `U64` — exact U64 literal либо checked static `u64(Float)`. Runtime initial запрещён. Self-name и body имеют annotated type; initial/reset хранится отдельно от current state.

Каждый typed feedback сохраняет one-frame protocol и fresh per-call state. `Sig`/`Sig64` write проверяет finite value до commit и возвращает `E4001` с body origin без изменения соответствующего state. `U64` всегда имеет defined wrapping state. Все writes preallocated и zero-allocation в steady-state.

Feedback даёт атомарность одного slot, а не транзакцию произвольной группы slots. Multi-state source filter обязан сначала вычислить и проверить output и все next histories через `ensure_finite*`, включая final `f32` result, и только затем инстанцировать feedback writes. Поэтому ни один последующий write не должен быть первой возможной ошибкой. Этот порядок является частью source algorithm acceptance; native atomic multi-state behavior сравнивается на ошибочных frames.

### IR/bytecode/VM и optimizer

- `Type` и IR `ValueType` получают `Sig64`, `U64`, `Bool`; typed conversions и comparisons сохраняют `SourceSpan`.
- `WideRegister` (`f64` buffers), `WordRegister` (`u64` buffers) и `PredicateRegister` (`bool` buffers) получают отдельные zero-based index spaces. Существующие scalar/audio/output IDs и прежние programs не перенумеровываются наблюдаемо.
- Bytecode получает typed counts и instructions для constants/conversions/math/compare/select/phase и typed feedback. Stable serialized ABI не добавляется.
- Verifier проверяет register type/initialization, operand/result types, state ownership и ровно один read/write для каждого feedback. Повреждённые mixed-width instructions отклоняются до VM allocations/dispatch.
- VM preallocates все новые banks. `max_vm_memory_bytes` дополнительно учитывает Vec headers и `block_size × size_of::<f64/u64/bool>()` payloads новых banks; reset заполняет их детерминированно без allocations.
- `ResourceModel` различает wide/word/predicate registers и фактический typed state. Delay memory и logical state equations не могут неявно расти.
- `Pure` math/conversions/compare/select допускают CSE только при typed bitwise key. `ensure_finite*` и `phase_step` — `Checked`; `phase`/feedback read — `Stateful`; feedback write — `StateMutation`. U64 folding разрешён только exact wrapping operation без изменения errors; первый scaffold может оставить новые operations вне CSE/folding.
- Optimized/unoptimized samples, PCM, diagnostics и первый error frame сохраняют 7F bitwise/exact contract. Native/source comparisons используют exact arithmetic/state/stream equality и прежний `2e-5 + 2e-5 × abs(expected)` только для independent transcendental/reference comparisons.

## Последствия

- В Kernel остаются arithmetic/conversions, typed math/compare/select, общая phase recurrence, bounded delay/feedback, stereo/output и execution/resource mechanics. Oscillator waveforms, routing/pan, filter equations и SplitMix64 algorithm могут жить в `.ln`.
- Наличие primitive не делает любой source candidate автоматически canonical: ADR 0031 требует independent correctness/resource/performance acceptance.
- Typed banks увеличивают внутренний bytecode layout и могут увеличить working memory source graphs. Это измеряется и ограничивается существующим checked VM budget; stable bytecode ABI не обещается.
- Eager select не заменяет runtime control flow и не добавляет dynamic topology. Общий loop/JIT/SIMD/generics/events/voices/probes не входят в решение.
- Прежние valid programs и native builtins сохраняются на dual phase. Удаление descriptors/native paths и любая смена prelude являются отдельными compatibility decisions.

## Проверка

- Exact lexer/parser/type/span cases для всех новых types, literals, precedence, conversions и invalid mixed operations.
- Independent phase/waveform/PolyBLEP/pan/filter/SplitMix64 vectors, same-target native/source differential и fixed-seed/generated corpus.
- Blocks `1/3/64/128/256`, variable partitions, reset, repeated processes, debug stripping, fresh/shared state и independent Engines.
- Nonfinite каждого numeric input, output conversion и next history; first error frame/code/SourceId/spans и unchanged failed state.
- Typed feedback multi-slot ordering, verifier corruption, optimized/unoptimized parity, resource counts и zero steady-state allocations.
- U64 max/wrap/shift/XOR vectors и exact SplitMix64 streams/reset/repeated processes без dependency на production noise как собственный expected.
