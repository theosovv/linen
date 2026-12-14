# Linen — source-first DSP перед 8A — спека

> Единый источник правды для аудита и разработки с ИИ-агентом. Любое изменение скоупа, архитектуры и контрактов — сначала в этот документ и нормативные `SPEC.md`/ADR, потом в код. Каждый этап выполняется отдельной задачей с отдельным DoD. Исторические stage reports не переписываются задним числом.

- Версия: 1.0
- Дата: 2026-12-13
- Аудируемая ветка: `stage-7G`
- Аудируемый commit: `3ef1ac8890011fd45225779ed492681c255c68d7`
- Стабильный baseline: `169c7ca99c0c383b97cdfd14f942cb0989756d56`
- Назначение: завершить необходимый source-first DSP до начала 8A, не превращая Kernel в каталог алгоритмов и не принося numeric/diagnostic correctness в жертву производительности.

## 0. Задание агенту

До начала 8A необходимо:

1. Стабилизировать полезную semantic базу 7G и снять неудачный `FusedBlock` с execution path.
2. Разделить lazy pure regions, execution backend, atomic multi-state и native deletion на самостоятельные этапы.
3. Реализовать общий atomic record feedback и source RBJ без biquad-specific intrinsic.
4. Построить и измерить общий bufferless scalar `FrameKernelIr`, а не добавлять ещё один слой поверх per-node buffer interpreter.
5. Выполнить time-boxed backend spike: safe interpreter и, при допустимости toolchain/dependency policy, Cranelift. Не выбирать backend заранее по моде.
6. Заменить универсальный native/source 5% deletion gate на correctness gates, абсолютный realtime/product budget и same-source regression budget.
7. Сделать все существующие algorithm candidates canonical source, перенести native algorithms в независимые test-only oracles и только после этого удалить public native DSP builtins.
8. Обновить roadmap так, чтобы 8A оставалась заблокированной до выполнения финального DoD этой спеки.

Этот документ разрешает обновление roadmap, `SPEC.md`, ADR и связанных public contracts только в объёме перечисленных ниже этапов. Он не разрешает начать 8A–8D, добавить SIMD/fast-math, стабильный bytecode ABI, hot reload, package manager, FM Lab или новый DSP-каталог попутно.

## 1. Видение

Linen Kernel должен содержать общие numeric/execution/state primitives и механизмы, которые нельзя безопасно и точно выразить на Linen. Oscillator waveforms, конкретные filters, random algorithms и effects являются source libraries. Новый вариант алгоритма не должен требовать нового `BuiltinId`, `NodeOp`, bytecode instruction и VM match arm.

Одна и та же typed semantics должна обслуживать:

- reference VM как portability fallback и независимый execution oracle;
- производительный execution backend для поддерживаемых target profiles;
- offline render и realtime host;
- source origins, diagnostics, reset, poison и resource accounting;
- будущие 8A–8D без algorithm-specific native ADSR/PM/voice builtins.

Главный принцип:

```text
Не “каждый быстрый DSP-алгоритм — native builtin”,
а “каждый source-алгоритм компилируется в эффективный общий kernel”.
```

### 1.1. Нецели

- Не добиваться 5% native parity ценой изменения порядка операций, numeric widths или diagnostics.
- Не требовать JIT на всех платформах.
- Не делать JIT/AOT обязательным для correctness или для reference VM.
- Не скрывать fallback на native algorithm и не подменять explicit source import другой реализацией.
- Не реализовывать SIMD, parallel execution, automatic vectorization, executable cache, hot reload или stable serialization в этом roadmap.
- Не удалять общие `phase`, bounded delay, sample rate, conversions, math, feedback и output mechanics: это не waveform/filter/effect catalogue.
- Не объявлять synthetic stress benchmark полифоническим FM или доказательством будущей производительности VST3/device.
- Не делать один новый монолитный diff, объединяющий все этапы.

## 2. Аудит ветки 7G/7G.1

### 2.1. Короткий verdict

| Решение/направление | Оценка | Что делать |
|---|---|---|
| Source-first граница Kernel/stdlib | Правильная | Сохранить как нормативную архитектуру |
| Typed `Sig64`/`U64`/`Bool`, общие math/conversions/select | Правильная основа | Сохранить, расширить differential/verifier coverage |
| Dual source/native modules и explicit imports | Правильные | Сохранить до независимого oracle и финальной миграции |
| Независимые analytic/differential gates | Обязательные | Не ослаблять |
| `lazy_select*` | Семантически полезен, отдельно от fusion | Сохранить после самостоятельной приёмки |
| Текущий `FusedBlock` | Не решает execution problem | Удалить из `Baseline` и artifact model как неудавшийся WIP experiment |
| Atomic record feedback | Нужна отдельная языковая/IR/VM задача; ADR 0033 не различает output и next state | Сначала исправить `output + next` contract, затем реализовать до backend spike и RBJ migration |
| Запрет JIT/AOT при обязательном 5% native parity | Противоречивый task contract | Заменить отдельным backend decision spike |
| Native deletion после failed gate | Правильно не выполнен | Выполнять только последним этапом |
| Один corrective для lazy/fusion/record/RBJ/deletion | Слишком широкий и хаотичный | Разделить на 7G.2–7G.6 |

Агент двигался в правильном направлении на уровне **языковой границы и numeric primitives**, но ошибся на уровне **execution architecture и критерия приёмки**. Нужен не отказ от source-first, а переход от nested enum interpretation к общему kernel compilation.

### 2.2. Независимо воспроизведённые проверки

На `3ef1ac8890011fd45225779ed492681c255c68d7`:

- `cargo fmt --check` — PASS;
- `cargo clippy --all-targets --locked -- -D warnings` — PASS;
- `cargo test --all-targets --locked` — **501 passed**, 0 failed/ignored;
- `cargo test --all-targets --release --locked` — **501 passed**, 0 failed/ignored;
- `cargo test --doc --locked` — 1 passed;
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` — PASS;
- `git diff --check 169c7ca..HEAD` — PASS.

В каждом all-targets профиле: 5 library unit tests, 10 tests в `tests/allocations.rs`, 486 остальных integration tests. Суммарно за оба профиля 1002 test result плюс 1 doctest; не смешивать эту сумму с per-profile total 501.

Блокирующий correctness defect на существующем suite не воспроизведён. Это не делает ветку source-only готовой: record feedback, source RBJ, производительный общий backend и native deletion отсутствуют.

### 2.3. Фактический benchmark

Окружение аудита: release/bench profile, Rust 1.99.1, 2 vCPU AMD EPYC. Это shared audit environment, не утверждённый стабильный realtime reference host. Числа ниже commit-bound для данного прогона, но не универсальные характеристики Linen.

`vm_us` — median времени одного VM block на 128 frames. `E2E %` — отношение source `Baseline` offline render времени к длительности 200 ms аудио; compile отделён от render.

| Algorithm | Source `None`, vm µs | Source `Baseline`, vm µs | Fusion delta | Native `Baseline`, vm µs | Source/native | Source E2E % |
|---|---:|---:|---:|---:|---:|---:|
| gain | 1,344 | 1,421 | +5,7% | 1,476 | −3,7% | 0,068% |
| mix | 3,205 | 3,002 | −6,3% | 3,079 | −2,5% | 0,125% |
| pan | 10,444 | 12,416 | +18,9% | 2,642 | +369,9% | 0,499% |
| sine | 3,751 | 4,093 | +9,1% | 2,192 | +86,7% | 0,170% |
| phasor | 1,505 | 1,230 | −18,3% | 1,095 | +12,3% | 0,060% |
| saw | 2,810 | 3,390 | +20,6% | 1,071 | +216,5% | 0,146% |
| square | 3,780 | 4,991 | +32,0% | 1,110 | +349,6% | 0,204% |
| triangle | 4,810 | 6,059 | +26,0% | 1,095 | +453,3% | 0,243% |
| saw_polyblep | 12,784 | 14,756 | +15,4% | 1,206 | +1123,5% | 0,582% |
| square_polyblep | 25,849 | 28,913 | +11,9% | 1,334 | +2067,4% | 1,133% |
| one_pole_lowpass | 10,469 | 11,477 | +9,6% | 2,321 | +394,5% | 0,447% |
| noise | 6,399 | 9,154 | +43,1% | 0,703 | +1201,5% | 0,365% |

Команда воспроизведения:

```bash
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
```

Два одновременно верных вывода:

1. Относительный regression огромен; текущий interpreter не является производительной заменой specialized native Rust.
2. Один worst-case source algorithm всё ещё использует лишь около 1,08% VM realtime block budget при 48 kHz/128 frames и около 1,13% offline audio duration. Поэтому относительные проценты сами по себе не измеряют пригодность продукта.

Block budget:

```text
B = 128 / 48_000 s = 2666,667 µs
square_polyblep source Baseline VM = 28,913 µs ≈ 1,084% B
```

Это не оправдание 20× regression: десятки source algorithms и будущие voices быстро исчерпают budget. Это аргумент измерять и ratio, и абсолютный workload.

### 2.4. Почему `FusedBlock` не работает

`FusedBlock` меняет только layout instruction list. Внутри VM он снова вызывает `execute_pure_instruction` для каждой nested instruction. Там остаются большой `match instruction` и записи промежуточных результатов в audio/wide/word/predicate buffers по `sample_offset`.

Следовательно:

- arithmetic count не уменьшается;
- промежуточный buffer traffic не устраняется;
- per-operation dynamic dispatch остаётся;
- добавляется nested execution layer;
- большинство measured source workloads замедляются.

Запрещено продолжать оптимизацию этого подхода через больше nested blocks, дополнительные group operands или новые enum wrappers. Удаление `FusedBlock` — intentional removal неудавшегося WIP artifact, а не ослабление released compatibility.

### 2.5. Ограничения текущего evidence

- Benchmark измеряет один algorithm за раз, не composite product graph.
- Нет source RBJ и multi-state workload.
- Нет p99 block execution, A/A timing noise и stress headroom.
- `end_to_end` — 200 ms render в `Vec<u8>`, не audio-device callback.
- Source/native compile/create costs отличаются на порядки; их нельзя прятать внутри VM-only или callback timing.
- Текущие lazy/fused tests доказывают базовые случаи, но не заменяют generated nested-region/eager-error corpus.
- Test totals в исторических документах используют разные labels; в новых reports указывать suites и фактический per-profile aggregate.

## 3. Внешний архитектурный ресерч

### 3.1. Faust

Официальная документация Faust описывает язык как specification language, программы которого полностью компилируются в sample-level code; богатые source libraries строятся поверх этой модели. У Faust есть interpreter backend, но официальный embedding manual прямо указывает, что он примерно **3–10+ раз медленнее** LLVM native code. Это независимое подтверждение: source libraries и compiled execution дополняют друг друга, а interpreter slowdown не является доказательством неправильности source-first.

Источники:

- https://faustdoc.grame.fr/manual/introduction/
- https://faustdoc.grame.fr/manual/embedding/
- https://faustdoc.grame.fr/manual/compiler/
- https://faustdoc.grame.fr/manual/optimizing/

Полезный переносимый принцип — промежуточное imperative/sample-level representation с несколькими backends. Не переносить в Linen чужую семантику, licensing, FFI или runtime без отдельного решения.

### 3.2. Cmajor

Cmajor также ставит целью C/C++-class performance и использует LLVM для JIT, WebAssembly и native export; готовый patch можно экспортировать в C++ для app/bare-metal integration. Это подтверждает жизнеспособность общего compiled DSP path и разделения JIT development workflow/AOT deployment.

Источники:

- https://cmajor.dev/
- https://github.com/cmajor-lang/cmajor

Linen не должен на этом этапе копировать LLVM stack: сначала нужен собственный минимальный kernel IR и измеренный критерий выбора.

### 3.3. Cranelift

Cranelift переводит target-independent IR в machine code, поддерживает JIT/AOT embedding и имеет x86-64/aarch64 backends. Это делает его кандидатом для Rust-oriented spike, но не гарантирует ни 5% native parity, ни автоматическую совместимость с `forbid(unsafe_code)`, ни одинаковые transcendental results.

Источники:

- https://cranelift.dev/
- https://github.com/bytecodealliance/wasmtime/tree/main/cranelift

Executable-memory/function-call boundary, target support, dependency/toolchain compatibility и security profile должны быть явно проверены. Core lint нельзя молча ослабить.

### 3.4. Архитектурное решение из ресерча

Для Linen нужен собственный узкий `FrameKernelIr` с двумя экспериментальными consumers:

1. Safe bufferless scalar interpreter — минимизирует dependency/security risk и проверяет сам IR.
2. Cranelift adapter — проверяет потолок производительности общего compiled source kernel.

Оба исполняют один IR и сравниваются с существующей VM. LLVM, Wasmtime, C/Rust AOT и SIMD не запрещены навсегда, но не входят в первый spike.

## 4. Целевая архитектура

```text
.ln modules / stdlib / independent source libraries
                     │
                     ▼
       lexer → parser → sema → typed DAG
                     │          │
                     │          ├── optimization, сохраняющая semantics
                     │          ▼
                     │     verified bytecode ─────► reference block VM
                     │          │                    (oracle + fallback)
                     │          ▼
                     │     FrameKernelIr
                     │       │           │
                     │       ▼           ▼
                     │   safe scalar   optional compiled adapter
                     │   interpreter    (Cranelift spike)
                     │       │           │
                     │       └─────┬─────┘
                     │             ▼
                     │      preallocated Engine state
                     │             │
                     │       offline / realtime hosts
                     │
                     └── SourceMap + NodeOrigin + diagnostics + resources
```

### 4.1. Инварианты

- Единый frontend, typed graph, numeric semantics и source origins. Не создавать отдельный “native DSP language”.
- Reference VM остаётся поддерживаемой на всех текущих targets, даже если production default на части targets использует compiled backend.
- Backend выбирается явным нестабильным execution config/Engine construction path. Запрещён hidden per-algorithm redirect.
- Все backends проходят один corpus и сохраняют первый diagnostic, sample index, origins, poison/reset и state isolation.
- Компиляция, executable creation и любые helper-symbol resolution происходят до audio steady-state.
- Audio callback не компилирует, не загружает code, не выделяет память и не выполняет blocking I/O.
- Source algorithm никогда не заменяется native equivalent незаметно для пользователя.
- `OptimizationLevel::None` остаётся semantic baseline; оптимизированный execution обязан совпадать с ним по установленным numeric contracts.
- Никакого fast-math, reassociation, FMA contraction или изменения `f32`/`f64`/`u64` порядка ради benchmark.

### 4.2. Kernel после миграции

В Kernel остаются:

- `Float` graph construction и typed per-frame `Sig`, `Sig64`, `U64`, `Bool`, `Stereo`;
- arithmetic, wrapping word operations, conversions и finite checks;
- общие math functions и compare/select/lazy select;
- `sample_rate`, общая phase recurrence и `phase_step`;
- scalar/record feedback с atomic commit;
- bounded preallocated delay storage и общие delay mechanics;
- stereo/output layout, resource model, diagnostics и execution hosts.

В source stdlib находятся:

- `gain`, `mix`, `pan`;
- `sine`, `phasor`, naive `saw`/`square`/`triangle`;
- PolyBLEP oscillators;
- one-pole и RBJ filters;
- SplitMix64 noise;
- последующие waveform/filter/effect/random variants.

Bounded delay line — общий state mechanism, а echo/comb/reverb/fractional-delay algorithms — source libraries. Новые effects в этом roadmap не реализуются, но их размещение фиксируется заранее.

## 5. Контракт `FrameKernelIr`

Точные Rust type names могут уточняться в ADR 0036, но следующие semantic contracts обязательны.

### 5.1. Представление

Kernel вычисляет один frame или явно эквивалентный block loop со scalar locals. Первый spike использует frame kernel, чтобы не смешивать codegen с vectorization.

```text
FrameKernel {
  values: typed SSA/virtual scalar values,
  blocks: explicit acyclic/branch control flow for pure lazy regions,
  effects: ordered checked/stateful operations,
  state_layout: preallocated scalar/record/delay slots,
  origins: side table value/effect → NodeOrigin,
  resources: checked counts and memory requirements,
}
```

Обязательные value types: `f32`, `f64`, `u64`, `bool`. Stereo остаётся ровно двумя `Sig` channels, а не новым generic vector type.

### 5.2. Что исчезает относительно текущей VM

- Нет `Vec<f32/f64/u64/bool>` на каждый промежуточный IR node.
- Нет записи каждого arithmetic temporary по `sample_offset`.
- Нет nested `FusedBlock` с повторным `match` на каждую operation.
- Нет algorithm-specific compiled functions: один lowering обслуживает любой поддерживаемый source graph.

### 5.3. Порядок и состояние

- Eager roots и operand evaluation сохраняют текущий canonical left-to-right order.
- Lazy pure branches становятся explicit control flow и вычисляют только selected region.
- Checked operation возвращает structured failure до любого запрещённого state mutation.
- Record group commit атомарен: либо все next fields обновлены, либо ни одного.
- После runtime failure VM/Engine poisoned до reset так же, как reference path.
- Reset восстанавливает state, sample index и observable registers/output behavior точно по существующему contract.
- Function calls, shared bindings и Engines получают прежнюю fresh/shared state semantics.

### 5.4. Numeric и diagnostics

- Transcendental helpers должны вызывать semantically те же checked Rust helpers или иметь независимо доказанный equivalence contract. Нельзя заменять их platform libm вызовом без анализа.
- Same-target bitwise parity обязателен там, где source/native сейчас bitwise. Существующий independent transcendental tolerance не расширяется.
- `u64` overflow строго wrapping.
- `narrow`/`narrow_u64` и nonfinite behavior не меняются.
- Каждый potentially failing effect имеет origin side-table entry. Ошибка компилируемого kernel обязана маппиться в исходный `SourceId`, primary span, inlined call chain и absolute sample index.
- Debug stripping не меняет samples, state или первый error.

### 5.5. Resource и safety contract

- Все state slots, locals/spill storage, delay memory и output buffers учитываются checked resource model до creation.
- Steady-state execution не вызывает allocator.
- malformed `FrameKernelIr` отклоняется verifier до execution.
- Core crate сохраняет `#![forbid(unsafe_code)]`.
- Если compiled adapter требует `unsafe`, он изолируется в отдельном optional adapter crate с минимальным documented boundary; это требует ADR и не является разрешением на `unsafe` в Core.
- Spike не повышает pinned Rust 1.99.1. Если выбранная dependency несовместима, spike останавливается с отчётом, а toolchain не обновляется.

## 6. Atomic record feedback и source RBJ

### 6.1. Обязательное исправление ADR 0033: `output + next`

ADR 0033 — исходная основа, но его нельзя принять буквально. Предложенный четырёхполевой `BiquadState` смешивает результат feedback с committed state. В RBJ ветка `cutoff >= Nyquist` обязана выдать текущий `input`, одновременно записав `x1 = x2 = y1 = y2 = 0`. Если feedback возвращает только четыре state fields, output теряется; добавление пятого persistent `output` поля создало бы лишнее logical state и не решило бы общую проблему чисто.

До implementation нужен superseding ADR с общим двухчастным step result:

```text
State       — flat ordered persistent fields
Step.output — одно или несколько materialized output values текущего frame
Step.next   — полный следующий State

feedback:
  read previous State
  вычислить Step.output и Step.next
  проверить output/final conversions и все next fields
  атомарно commit только Step.next
  вернуть materialized Step.output
```

Рекомендуемая source-модель — явный общий `step(output, next)` result для record feedback либо эквивалентный nominal `Step { output, next }`. Точный syntax выбирается в ADR до кода; он не должен быть biquad-specific, создавать generic type system или второй record syntax. Scalar feedback сохраняет прежний contract, где output и next совпадают.

Семантический sketch, а не готовый parser syntax:

```text
type BiquadState = ordered { x1: Sig64, x2: Sig64, y1: Sig64, y2: Sig64 }

feedback(previous: BiquadState, zero_state):
    output = exact RBJ expression, включая endpoint branches
    next   = exact [x, x1, output, y1] либо endpoint zero history
    проверить output, f32(output) и каждое next field
    return Step { output, next: BiquadState(next) }

out = narrow(feedback.output)
```

Persistent state по-прежнему ограничен flat nominal records с ordered primitive fields `Sig`, `Sig64`, `U64` и static initial values. Каждое state field имеет один group read/write; существует единственный commit. Output не входит в committed state. Nested records/variants **внутри persistent State**, runtime initial, arbitrary mutation и dynamic allocation остаются вне scope. Сам `Step` является graph-construction result и не выделяется в audio steady-state.

Verifier дополнительно проверяет, что output materialized до commit, все next fields записаны ровно один раз и ни один output не читается как будто это следующий persistent state. RBJ acceptance обязан отдельно доказать обе endpoint ситуации: одновременно правильный output и очищенные histories.

### 6.2. RBJ signature и numeric order

```text
stdlib/filters.ln::biquad_lowpass(input: Sig, cutoff: Sig, q: Sig): Sig
```

До migration сохранить точно:

```text
input/cutoff/q: проверить finite до state mutation
x = f64(input)
c = f64(cutoff)
q64 = max(f64(q), f64(f32::EPSILON))
rate = f64(sample_rate)
nyquist = rate / 2

if c <= 0:
    output = 0
    next = [0, 0, 0, 0]
else if c >= nyquist:
    output = x
    next = [0, 0, 0, 0]
else:
    w0 = 2 * PI * c / rate
    alpha = sin(w0) / (2 * q64)
    cos_w0 = cos(w0)
    a0 = 1 + alpha
    b0 = ((1 - cos_w0) / 2) / a0
    b1 = (1 - cos_w0) / a0
    b2 = b0
    a1 = (-2 * cos_w0) / a0
    a2 = (1 - alpha) / a0
    output = b0*x + b1*x1 + b2*x2 - a1*y1 - a2*y2
    next = [x, x1, output, y1]

sample = f32(output)
Проверить finite output, sample и всех next fields.
Только затем atomically commit [x1, x2, y1, y2] = next.
```

Не менять association/sequence выражения при переносе. Независимый oracle должен содержать собственную формулу и не вызывать production native/source filter.

### 6.3. Обязательные negative cases

- missing/duplicate/out-of-order group writes;
- commit до готовности output/final conversion;
- nonfinite input, cutoff, q, output, narrowed sample и каждого next history field;
- failed frame оставляет все четыре history slots unchanged;
- `cutoff <= 0` и `cutoff >= Nyquist` отдельно проверяют output и cleared next state, доказывая отсутствие их смешивания;
- output materialized, но не добавляет persistent state field и не читается как `previous` на следующем frame;
- poison до reset и успешный reset;
- fresh calls/shared binding/two Engines;
- malformed group/field/state indices;
- partition/reset/debug stripping/optimized parity;
- checked resource limits exact/over;
- zero new steady-state allocations.

## 7. Performance acceptance: что заменяет 5% native/source gate

### 7.1. Решение

Прежний критерий “каждый source algorithm обязан быть не медленнее native более чем на 5% в `None` и `Baseline`” отменяется как универсальный migration/deletion law. Он смешивал четыре разных вопроса и требовал от interpreter результата, который архитектурно не был обеспечен.

Новая матрица:

| Вид gate | Статус | Назначение |
|---|---|---|
| Numeric/diagnostic/state correctness | Обязательный всегда | Доказать тот же алгоритм и failure semantics |
| Allocation/resource/reset/partition | Обязательный всегда | Доказать пригодность к preallocated execution |
| Absolute realtime stress budget | Обязательный для canonical source/deletion | Доказать запас на практический DSP workload |
| Offline stress budget | Обязательный | Не потерять offline render throughput |
| Same-source regression против последнего accepted baseline | Обязательный на reference host | Запретить деградацию последующих изменений |
| Native/source 5% | Цель compiled spike и публикуемая метрика, не универсальный запрет | Сравнить с specialized Rust ceiling |
| Compile/create timings | Публикуемые budgets, отдельно от callback | Не прятать стоимость source compilation/JIT |

ADR 0031/0034 и `SPEC.md` обновляются через новый superseding ADR. Исторические measurements не переписываются.

### 7.2. Reference host и методика

Performance acceptance выполняется на одном заранее названном стабильном reference host. Shared CI timing не является hard failure. В report обязательны:

- commit и diff status;
- OS, CPU, core count, toolchain, profile и dependency lock;
- sample rate 48 000 Hz, block 128 frames;
- graph text/hash, nodes/instructions/kernel values/state/resources;
- warmup/measurement counts и median/MAD;
- p50/p95/p99 block time для stress;
- compile/create/VM-only/offline E2E отдельно;
- native/source, VM/safe-kernel/compiled и optimizer mode отдельно;
- A/A repeated identical measurement для оценки шума;
- allocations и output parity на том же прогоне.

Для accepted same-source regression gate A/A noise должен быть не более 5%; иначе прогон признаётся непригодным и повторяется на стабильном окружении, а threshold не растягивается задним числом.

Минимум: 5 warmup series и 31 measured series для micro/E2E median. Для block stress: 256 warmup blocks и 4096 measured blocks после стабилизации. Не использовать wall-clock в functional tests.

### 7.3. Обязательный pre-8A stress corpus

Добавить deterministic benchmark generator/fixture `source_dsp_stress_16`. Это **16 развёрнутых mono DSP chains**, не voice engine и не событийная полифония.

Для каждого `i = 0..15`:

```text
f_i = 240 + 17*i
seed_i = 42 + 7919*i

raw_i = 0.20 * saw_polyblep(f_i)
      + 0.10 * square_polyblep(2*f_i)
      + 0.02 * noise(seed_i)

filtered_i = one_pole_lowpass(
    biquad_lowpass(raw_i, 1200 + 31*i, 0.707),
    4000
)

out = (filtered_0 + ... + filtered_15) / 16
```

Все chains имеют independent state. Генератор и source text фиксируются в benchmark support; production compiler не генерирует этот graph. Fixture не объявляется FM benchmark. После 8B/8D отдельный real FM/voice corpus обязан подтвердить product budget заново.

Hard workload corpus дополнительно содержит: `pan`, `sine`, `saw_polyblep`, `square_polyblep`, `one_pole_lowpass`, `biquad_lowpass`, `noise`, nested lazy PolyBLEP и record-state error/reset cases.

### 7.4. Абсолютные budgets до deletion

На reference host для canonical source `source_dsp_stress_16`, steady-state VM/kernel-only:

```text
block interval B = 128 / 48_000 = 2666,667 µs
median block time ≤ 0,25 * B = 666,667 µs
p99 block time    ≤ 0,50 * B = 1333,333 µs
```

Для offline 200 ms render того же graph, compile excluded и измерен отдельно:

```text
median end-to-end render ≤ 100 ms
```

Также обязательны:

- zero new steady-state allocations;
- отсутствие unchecked resource growth;
- bitwise/numeric parity всего corpus;
- median same-source VM-only и offline E2E regression не более 5% против предыдущего accepted source baseline на том же reference host;
- ни один existing accepted workload не получает новый >5% same-source regression;
- compile/create time опубликованы; compiled backend не вызывается из audio callback.

Если accepted baseline ещё не существует, первый accepted source result становится baseline; native/source ratios публикуются, но deletion опирается на абсолютные budgets выше.

### 7.5. Backend spike go/no-go

Spike ограничен двумя consumers одного `FrameKernelIr`: safe interpreter и один Cranelift target profile. Не добавлять SIMD, caching, serialization, AOT packaging и hot reload.

Safe kernel interpreter считается полезным кандидатом, если:

- проходит весь semantic corpus;
- даёт не менее 25% median improvement против текущего source `None` на совокупном hard corpus;
- не вносит >5% regression в accepted `gain`/`mix`/simple paths;
- имеет понятный resource/verifier model.

Cranelift spike считается технически состоявшимся, если построен executable kernel хотя бы для всех operations stress corpus, включая record commit, lazy branches, checked errors, reset и math helpers. Его go/no-go фиксируется по:

- semantic parity;
- absolute budgets §7.4;
- native/source ratio, где 5% остаётся **целью**, но не единственным условием выбора;
- compile/create cost;
- unsafe/executable-memory boundary;
- supported targets и fallback behavior;
- dependency/toolchain/security/maintenance cost.

Если absolute budgets выполняются без Cranelift, можно выбрать safe backend. Если Cranelift достигает лучшего headroom, но требует отдельного unsafe adapter, production merge выполняется только после ADR с этой границей. Если ни один candidate не проходит correctness или absolute budgets, native deletion и 8A остаются заблокированными; следующий backend рассматривается отдельным решением, а не бесконечной локальной оптимизацией.

## 8. Test plan

### 8.1. Functional correctness

Для каждого algorithm и каждого execution backend:

- analytic/fixed independent vectors;
- source/native differential до deletion;
- VM/safe/compiled differential после backend introduction;
- samples и PCM, state/reset/repeated process;
- partitions `1/3/64/128/256` и variable blocks;
- optimized/unoptimized и debug stripping;
- fresh/shared state и independent Engines;
- nonfinite input/output/history/conversion;
- unchanged failed state и первый diagnostic;
- checked resources exact/over;
- zero new steady-state allocations.

Native oracle переносится в `test-support/reference` до deletion и не импортирует production `src/dsp` algorithm. Expected values никогда не вычисляются проверяемой implementation.

### 8.2. Lazy pure regions

Отдельно от fusion покрыть:

- selected branch единственная вычисляется;
- condition вычисляется первым;
- nested true/false regions;
- external inputs immutable;
- eager fallback при `ensure_finite*`, phase/state/delay/mutation;
- unchecked pure NaN/Inf в невыбранной branch не вызывает error;
- checked error в обязательной eager path сохраняет code/span/frame;
- optimized/reference bitwise samples и diagnostics;
- malicious verifier cases и origin validity.

### 8.3. Record feedback

Выполнить §6.3 плюс generated flat-record graphs размеров 1, 2, 4 и checked resource maximum. Сравнить group protocol с независимой naive state machine. Отдельно доказать, что ошибка последнего field не оставляет committed prefix.

### 8.4. Backend differential/property testing

- Генератор acyclic typed pure expressions со всеми widths/compare/select/conversions.
- Generated lazy pure regions против eager pure interpretation там, где semantics это разрешает.
- Generated single/multi-state graphs против reference VM.
- Random seed фиксируется в test case/reproduction output; ordinary tests не используют unseeded randomness.
- NaN/Inf и wrapping boundaries генерируются явно.
- Каждый backend failure сопровождается minimal fixture, который падает на старом backend.

### 8.5. Общие проверки каждого этапа

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

Дополнительно для migration/backend:

```bash
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
```

После появления нового stress benchmark использовать его фактическое target/command name и зафиксировать в stage report. Не выдумывать команды заранее.

В отчёте указывать фактические suite totals, а не копировать 501 после добавления tests. Cross-version corpus запускается существующим repository harness; каждое intentional difference после explicit-import break перечисляется отдельно. Массовое snapshot update без per-fixture justification запрещено.

## 9. Roadmap до 8A

Этапы выполняются последовательно. Каждый получает отдельный task document, allowlist, focused tests и stage report. Нельзя объявлять следующий этап текущим до закрытия предыдущего DoD. Не переписывать git history и не делать destructive reset текущей ветки.

### 7G.2 — Cleanup и semantic stabilization

**Задачи:**

- Зафиксировать этот audit verdict в новом stage document, сохранив старый 7G.1 report без retroactive edits.
- Разделить ADR 0032: lazy pure regions оцениваются отдельно; `FusedBlock` получает rejected/superseded decision.
- Удалить `FusedBlock` из `Baseline`, instruction/verifier/runtime и reuse logic как WIP experiment. Специфические fusion tests заменяются semantic equivalents на том же corpus; нельзя просто потерять coverage.
- Сохранить typed primitives ADR 0030 и source algorithms.
- Сохранить `lazy_select*` только после расширенной самостоятельной приёмки §8.2.
- Расширить benchmark absolute timings, environment metadata, A/A noise и Baseline-vs-None reporting.
- Обновить `AGENTS.md`, `SPEC.md`, development roadmap: единственный следующий этап — 7G.3, не 8A.

**DoD:**

- В production artifact нет `FusedBlock` и nested fused executor.
- Все pre-existing non-fusion semantics сохранены; lazy имеет собственные tests.
- Полный debug/release/static suite зелёный.
- Benchmark воспроизводимо показывает source/native, None/Baseline, absolute units и environment.
- В отчёте явно перечислены удалённые WIP APIs и сохранённые semantic tests.

### 7G.3 — Atomic record feedback и source RBJ candidate

**Задачи:**

- Принять superseding ADR к 0033 с раздельными `Step.output`/`Step.next` отдельно от optimizer/backend.
- Реализовать parser/sema/IR/bytecode/verifier/VM/resource support flat record feedback.
- Реализовать `stdlib/filters.ln::biquad_lowpass` по §6.2.
- Сохранить native RBJ candidate/baseline и все current public calls.
- Добавить independent RBJ oracle и полный multi-state corpus.

**DoD:**

- Source RBJ проходит numeric/differential/error/reset/partition/allocation gates.
- Любой failed frame оставляет group полностью unchanged.
- Нет partial writes, placeholder instructions и biquad-specific Kernel operation.
- Performance измерен и опубликован, но native RBJ пока может быть retained.
- Полный suite зелёный; roadmap разрешает только 7G.4.

### 7G.4 — `FrameKernelIr` и backend decision spike

**Задачи:**

- Принять ADR 0036 с `FrameKernelIr`, verifier, origin/error mapping и target/security profile.
- Построить bufferless safe scalar interpreter из того же IR.
- Проверить все operations текущих source algorithms, включая RBJ group commit.
- В отдельном experimental diff/feature проверить Cranelift на одном target profile без изменения Core `forbid(unsafe_code)`.
- Добавить `source_dsp_stress_16` и измерения §7.
- Зафиксировать выбранный production candidate либо no-go с доказательствами.

**DoD:**

- Ни один spike не стал скрытым production default.
- Safe candidate и compiled candidate сравниваются на одном IR/corpus.
- Есть commit-bound report с absolute timings, p99, compile/create, resource/security costs.
- ADR явно выбирает backend, отклоняет его либо требует следующий отдельный spike.
- Никакого SIMD/AOT packaging/hot reload/stable ABI.
- Если no-go, 8A и deletion остаются заблокированы.

### 7G.5 — Production execution и canonical source migration

**Задачи:**

- Реализовать выбранный backend как supported execution path с explicit configuration и reference fallback.
- Сделать canonical source все algorithms inventory: `gain`, `mix`, `pan`, `sine`, `phasor`, naive oscillators, PolyBLEP pair, one-pole, RBJ, noise.
- Перевести public examples и FM building blocks на explicit stdlib imports.
- Обновить DSP inventory и execution/backend docs.
- Прогнать absolute stress и same-source regression budgets.

**DoD:**

- Все algorithms имеют canonical source implementation и проходят correctness matrix.
- Выбранный production execution проходит §7.4; reference VM остаётся рабочей.
- Нет hidden algorithm substitution и native fallback.
- Zero steady-state allocations и checked resources подтверждены на всех supported execution paths.
- Public docs различают supported targets, fallback и измеренные limitations.
- Только после этого разрешается 7G.6.

### 7G.6 — Native deletion, explicit-import break и pre-8A acceptance

**Задачи:**

- Перенести все native algorithms в independent `test-support/reference`, если это ещё не сделано.
- Удалить algorithm-specific descriptors/lowering/bytecode/VM/production DSP и `stdlib/native/*.ln` согласно ADR 0034/new superseding ADR.
- Удалить public builtins: `sine`, `phasor`, naive `saw`/`square`/`triangle`, `gain`, `mix`, `pan`, `noise`, PolyBLEP pair, `one_pole_lowpass`, `biquad_lowpass`.
- Сохранить общие `phase`, `phase_step`, delay, feedback, math/conversions/select и output mechanics.
- Для старых unqualified calls гарантировать обычный `E2102` на callee; мигрировать valid fixtures на explicit imports.
- Обновить changelog как intentional breaking change и выполнить полный pre-8A report.

**DoD:**

- Production Kernel не содержит перечисленных algorithm-specific builtins и native algorithm implementations.
- Test-only oracle не вызывает production algorithm code.
- Все fixtures/examples используют explicit source imports; нет source prelude/redirect.
- Весь functional/backend/resource/allocation/static/doctest/rustdoc набор зелёный в debug и release.
- Absolute performance budgets и same-source regression gate пройдены на reference host.
- Отчёт содержит фактические commands, totals, absolute timings, p99, environment и remaining target limitations.
- `SPEC.md`, ADR index, `AGENTS.md`, README и development roadmap согласованы: только теперь следующий production-этап — 8A.

## 10. Требование к 8A после разблокировки

8A не добавляет native ADSR builtin. ADSR реализуется на source primitives/record feedback, если принятый 8A ADR не докажет необходимость нового **общего** event/time primitive. Gate/envelope algorithm, конкретные transitions и curves размещаются в source instrument/library layer.

Перед 8A разрешено только проверить достаточность существующих primitives по design inventory. Реализация gate, ADSR, PM, events и voices в 7G.2–7G.6 запрещена.

## 11. ADR-план

| ADR | Решение |
|---|---|
| 0030 | Сохранить typed numeric execution; дополнять только отдельными решениями |
| 0031 | Заменить универсальный 5% deletion gate новой performance acceptance моделью |
| 0032 | Пометить replaced/superseded; lazy и fusion больше не являются одним решением |
| 0033 | Заменить: сохранить atomic flat state, добавить раздельные `Step.output` и `Step.next`; исходный четырёхполевой proposal недостаточен для RBJ endpoints |
| 0034 | Сохранить source-only цель, привести deletion criteria к §7 и новому roadmap |
| 0035, новый | Lazy pure regions как самостоятельный semantic/optimization contract |
| 0036, новый | `FrameKernelIr`, backend spike, origins, targets и safety boundary |
| 0037, новый | Absolute product budgets, same-source regression и canonical/deletion policy |

Номера использовать только если они свободны на момент задачи. Не менять смысл уже принятого ADR задним числом: новый ADR указывает, какой документ и в какой части заменяется.

## 12. Риски и решения

| Риск | Вероятность | Решение |
|---|---|---|
| Safe interpreter остаётся слишком медленным | Высокая | Bufferless IR и compiled spike; не возвращаться к `FusedBlock` |
| Cranelift требует неприемлемый unsafe/dependency boundary | Средняя | Изолированный optional adapter; Core lint не менять; safe fallback |
| 5% native parity не достигается | Высокая | Использовать как diagnostic target; deletion по absolute product headroom |
| Absolute stress принят за универсальную гарантию | Средняя | Явно называть synthetic proxy; повторить real FM/voice benchmark после 8B/8D |
| Compiled backend меняет error/state order | Средняя | Differential generated corpus, explicit effects, poison/reset tests |
| Math helper даёт другие bits | Средняя | Общие helpers либо independent equivalence; никакого fast-math |
| Record feedback превращается в general mutable objects | Средняя | Только flat static records, one-frame atomic group, preallocated slots |
| Явные imports ломают весь corpus скрыто | Средняя | Per-fixture migration и intentional differences report |
| Timing на shared runner шумит | Высокая | A/A noise, reference host, median/p99, timing не functional CI assertion |
| Новый этап снова объединяет всё | Средняя | Отдельные tasks/allowlists/DoD 7G.2–7G.6 |
| Native oracle случайно вызывает старый production code | Средняя | Независимый test-support reference и dependency review |
| Scope creep в 8A/SIMD/AOT | Высокая | Явные нецели; roadmap gate после каждого этапа |

## 13. Правила работы с документами и кодом

- Этот документ — задание и источник архитектурного решения; нормативный repository source of truth остаётся `SPEC.md` + принятые ADR после синхронизации.
- Сначала SPEC/ADR и stage task, затем implementation.
- Исторические reports и их фактические numbers не исправлять задним числом; новые проверки писать в новый report.
- Не удалять/ослаблять/игнорировать tests и не увеличивать tolerances. Удаление test, относящегося только к устранённому `FusedBlock`, требует replacement semantic coverage и явного списка в report.
- Не добавлять placeholders, `todo!()`, `unimplemented!()`, hidden fallbacks или user-reachable panics.
- Не добавлять dependencies и не менять toolchain вне явно ограниченного backend spike; `Cargo.lock` и rationale обязательны при разрешённом spike.
- Не повышать numeric tolerances и не использовать benchmark как основание для semantic changes.
- Не делать commit/branch/push/publish без отдельной пользовательской задачи.
- Не начинать 8A до полного 7G.6 DoD.
- В каждом stage report разделять verified facts, measurements, proposals и unverified limitations.

## 14. Финальный pre-8A checklist

Перед тем как агент напишет “следующий этап — 8A”, все ответы должны быть положительными:

- [ ] `FusedBlock` удалён; lazy принят независимо.
- [ ] Record feedback атомарен, различает `Step.output`/`Step.next`, а source RBJ проходит independent oracle и endpoint state/output vectors.
- [ ] Общий `FrameKernelIr` не использует per-node block buffers.
- [ ] Backend выбран по измерениям, а reference VM сохранён.
- [ ] Все перечисленные DSP algorithms canonical source.
- [ ] Stress median/p99/offline budgets пройдены на reference host.
- [ ] Same-source regression не превышает 5%; A/A noise валиден.
- [ ] Native algorithms существуют только как independent test oracles.
- [ ] Public algorithm builtins и native mirror modules удалены.
- [ ] Старые unqualified calls получают `E2102`; fixtures мигрированы явно.
- [ ] Нет hidden native fallback, fast-math, SIMD, JIT requirement на unsupported targets.
- [ ] Origins, diagnostics, reset, poison, state isolation и allocations не деградировали.
- [ ] Полный debug/release/static/doctest/rustdoc набор зелёный.
- [ ] SPEC/ADR/AGENTS/README/roadmap и stage reports отражают только реально работающее.

## 15. Итоговый verdict для roadmap

Source-first не отменять. Typed primitives 7G сохранить. `FusedBlock` признать неудачным execution experiment. Atomic multi-state решить отдельно. Производительность получать через общий bufferless kernel и измеренный backend, а не через новые native DSP builtins. Универсальный native/source 5% gate заменить абсолютными product budgets и same-source regression protection. Native deletion остаётся последним этапом перед 8A.
