# DSP inventory и acceptance matrix

- Статус: принят как inventory 7C на базе 7B; migration status отслеживается отдельно в stage report.
- Дата: 2026-12-11.
- Источники: `SPEC.md` 0.13.0 §4.8, §5.5–§5.7, §5.13–§5.15, ADR 0024/0025.
- Фактический census: 15 `BuiltinDescriptor` в `src/sema/builtins.rs`, соответствующие `NodeOp`/bytecode paths, `feedback`, scalar/audio arithmetic, lifts и output layout.

## 1. Общие oracle и performance rules

**T-audio:** посемплово `abs(actual - expected) <= 2e-5 + 2e-5 * abs(expected)` для transcendental audio. Pure arithmetic/conversions, state/frame indices, diagnostics, partition/reset sequences и PCM сравниваются точно, где независимый contract это требует. Ни один tolerance не увеличивается ради migration.

**M-perf:** до canonical switch фиксируются commit, toolchain/profile, OS/CPU, graph/node counts, sample rate, block sizes, duration, event/seed inputs, repetitions/median и allocations. Compile, creation, VM-only steady-state и end-to-end render измеряются отдельно; native/source и optimizer on/off не смешиваются. Функциональный acceptance предшествует timing gate; отсутствие измеренной пользы оставляет native path без replacement. Числовой regression budget для конкретного future slice задаётся до switch от его baseline, а не задним числом по результату.

**Dual:** каждый source candidate сохраняет native baseline до отдельного 7G canonical-switch решения. Analytic/fixed vectors обязательны даже при наличии native/source differential. Partitions `1/3/64/128/256`, variable blocks, reset, repeated processes, nonfinite behavior, resource counts и zero-allocation steady-state проверяются для каждого фактического migration slice.

## 2. Builtin inventory

### `sine(freq: Sig): Sig`

- **Текущая реализация/contract:** `dsp::Sine` и отдельные IR/bytecode/VM ops; `sin((2π) * phase) as f32` до update, negative/zero/high frequency и frequency-origin `E4001` по ADR 0006.
- **State/numeric:** независимая `f64` phase в периодах `[0,1)`, runtime frequency `f32 → f64`, audio `f32`; fresh calls, shared bindings, phase `0` при reset.
- **Использование:** `fixtures/valid/stage-01-beep.ln`, module/structured fixtures и audio/differential/property suites.
- **Слой/oracle/numeric:** Kernel fused oscillator; analytic quarter-period vectors и independent recurrence, T-audio cross-platform, bitwise same-target при одинаковом operation sequence. Source wrapper возможен, source phase ownership требует замены ADR 0024.
- **Performance:** высокий per-sample transcendental/fusion risk. M-perf обязателен для любого optimized/fused/source candidate; нет разрешения на native deletion.

### `phasor(freq: Sig): Sig`

- **Текущая реализация/contract:** `dsp::Phasor`; output текущей phase до Euclidean update, frequency error оставляет state неизменным.
- **State/numeric:** `f64` phase `[0,1)` → `f32` output, один audio register/state slot; reset `0`.
- **Использование:** `fixtures/valid/stage-05-oscillators.ln`, oscillator/reference/differential/property tests.
- **Слой/oracle/numeric:** Kernel phase-owning primitive; explicit phase vectors, exact fixed arithmetic/conversion cases и independent recurrence. Не является source candidate без публичного numeric representation, сохраняющего `f64` state.
- **Performance:** средний state/update risk; любой новый path проходит M-perf и long-render phase-bound comparison. Перенос через `Sig` не доказывает parity.

### `saw(freq: Sig): Sig`

- **Текущая реализация/contract:** native naive rising `2 * phase - 1`; intentional aliasing, output-before-update и frequency diagnostics.
- **State/numeric:** `f64` phase, `f64` waveform arithmetic, один final `f32` conversion; reset `0`, fresh/sharing rules.
- **Использование:** stage-05 oscillator fixture, naive/PolyBLEP comparison, generated differential/properties.
- **Слой/oracle/numeric:** сейчас Kernel; deferred source waveform candidate только с phase/select primitives, сохраняющими ADR 0024. Baseline — native phase recurrence; oracle — explicit edge/discontinuity vectors и independent formula; exact same-target, T-audio для analytic comparisons.
- **Performance:** средний per-sample state/graph risk. M-perf сравнивает native/source VM-only и allocation/resource counts; migration сейчас не назначена.

### `square(freq: Sig): Sig`

- **Текущая реализация/contract:** native 50% square `+1` при `phase < 0.5`, иначе `-1`; naive aliasing и общий phase/error protocol.
- **State/numeric:** `f64` phase, exact `f32` ±1 output; fresh state/reset `0`.
- **Использование:** stage-05 oscillators, waveform boundaries, differential/properties.
- **Слой/oracle/numeric:** сейчас Kernel; deferred source candidate требует runtime comparison/select в дополнение к `f64` phase. Oracle — strict-half/wrap/negative/high-frequency vectors; exact output/state/error contract.
- **Performance:** средний branch/select risk; source candidate обязан доказать equal first diagnostic и M-perf до switch.

### `triangle(freq: Sig): Sig`

- **Текущая реализация/contract:** native naive `4p-1`/`3-4p` с branch на `0.5`, общий output/update/error protocol.
- **State/numeric:** `f64` phase/intermediates, final `f32`; fresh/reset `0`.
- **Использование:** stage-05 oscillators, analytic waveform и generated tests.
- **Слой/oracle/numeric:** сейчас Kernel; deferred source candidate с теми же phase/select gates. Oracle — independent piecewise formula и discontinuity-adjacent vectors; exact same-target, T-audio для independent transcendental compositions, если появятся.
- **Performance:** средний branch/arithmetic risk; M-perf и resource parity обязательны до любого canonical switch.

### `gain(input: Sig, amount: Sig): Sig`

- **Текущая реализация/native baseline:** descriptor-driven graph-construction sugar, одна `Mul` после left-to-right однократного lowering аргументов; отдельных runtime instruction/state нет.
- **State/numeric:** stateless `f32` audio IEEE arithmetic; reset не имеет собственного state, nonfinite результат обнаруживается общим output contract.
- **Использование:** stage-05 oscillators, function/pipeline/module/differential/allocation suites.
- **Слой/oracle/numeric:** initial source stdlib `stdlib/mixing.ln::gain` плюс сохранённый builtin baseline. Independent expected `input * amount`, exact source/native NodeOp/resources/samples/PCM и explicit positive/negative/zero vectors.
- **Performance:** низкий algorithmic risk, но graph expansion/root overhead проверяется. Initial acceptance требует identical primitive NodeOp/register/state footprint и zero-allocation render/reset; при любом изменении graph применяется M-perf до 7G switch.

### `mix(a: Sig, b: Sig, balance: Sig): Sig`

- **Текущая реализация/native baseline:** descriptor-driven `a * (1 - balance) + b * balance`; one-time args, shared balance, fixed operation order и synthetic full-call origins.
- **State/numeric:** stateless `f32` dynamic arithmetic; balance не clamp’ится; reset не имеет state, dynamic nonfinite сохраняет общий первый error.
- **Использование:** `fixtures/valid/stage-04-mix.ln` через `mix_signals`, stage-05 oscillator fixture, functions/differential/properties.
- **Слой/oracle/numeric:** initial source stdlib `stdlib/mixing.ln::mix` плюс native baseline. Independent formula и balance `-1/0/0.5/1/2`, exact NodeOp/resources/audio/PCM и first-error comparisons.
- **Performance:** низкий numeric, средний graph-expansion risk из-за пяти synthetic arithmetic/lift nodes. Initial acceptance требует graph/resource identity и zero allocations; иной graph требует M-perf до canonical switch.

### `stereo(left: Sig, right: Sig): Stereo`

- **Текущая реализация/contract:** dedicated IR/bytecode `Stereo`/`MakeStereo`; left-before-right evaluation, две независимые channels и явный output layout.
- **State/numeric:** stateless, два audio registers, `f32` channels, `Multichannel`; no state/reset transition.
- **Использование:** `fixtures/valid/stage-05-stereo.ln`, stereo VM/WAV/verifier/allocation tests.
- **Слой/oracle/numeric:** Kernel representation/output primitive; source wrapper может делегировать, но не заменяет channel layout. Exact channel/interleaving/register corruption vectors и PCM bytes.
- **Performance:** низкий risk; M-perf нужен только при изменении register/output implementation, с exact sample/layout acceptance.

### `pan(input: Sig, position: Sig): Stereo`

- **Текущая реализация/native baseline:** `dsp::pan` и dedicated stereo ops; clamp position, equal-power `sin`/`cos`, position-origin nonfinite error, left/right output.
- **State/numeric:** stateless `f32` position/intermediates/output, два audio registers, `Multichannel`; reset не меняет state.
- **Использование:** `fixtures/valid/stage-05-pan.ln`, stereo/audio/WAV/differential/allocation tests.
- **Слой/oracle/numeric:** Kernel сейчас, deferred source candidate после public clamp/trig/select numeric primitives. Oracle — independent equal-power formula и positions `-2/-1/0/1/2`, T-audio, exact channel/error/frame contract.
- **Performance:** высокий risk двух transcendental evaluations на frame и stereo graph expansion. M-perf сравнивает native/source VM-only/render-only; native/fused path сохраняется до measured acceptance.

### `noise(seed: Float): Sig`

- **Текущая реализация/contract:** explicit-seed SplitMix64, checked `2^53−1` seed domain, `RandomStreamId = seed`, wrapping unsigned transition и один output на frame.
- **State/numeric:** initial/current `u64`, точные upper-24-bit → `f32` conversion, output `[-1,1)`; independent fresh state/reset к seed.
- **Использование:** `fixtures/valid/stage-05-noise.ln`, fixed vectors, seed diagnostics, repeated-process/differential/allocation suites.
- **Слой/oracle/numeric:** Kernel; source migration только после sufficient unsigned/bitwise/wrapping/state primitives и нового explicit решения. Oracle — independently рассчитанные `u64` и audio vectors, exact streams/seeds/reset/errors.
- **Performance:** средний integer state risk и высокий deterministic-compatibility risk. M-perf недостаточен без exact stream parity; native deletion не назначено.

### `saw_polyblep(freq: Sig): Sig`

- **Текущая реализация/native baseline:** dedicated native 2-point PolyBLEP с explicit `dt == 0 || dt > 0.5` naive branch и точным signed update.
- **State/numeric:** `f64` phase/correction/intermediates, final `f32`, один state slot; reset `0`.
- **Использование:** `fixtures/valid/stage-05d-polyblep.ln`, fixed/spectral/reference/differential/allocation tests.
- **Слой/oracle/numeric:** Kernel сейчас; deferred source alternative требует `f64` phase, abs, comparison/select и sample-rate arithmetic. Oracle — independent correction formula, strict boundaries/wrap и fixed 20 dB spectral acceptance; T-audio, exact state/errors.
- **Performance:** высокий branch/correction risk. M-perf и spectral/numeric/resource acceptance обязательны; naive algorithm не подменяется неявно.

### `square_polyblep(freq: Sig): Sig`

- **Текущая реализация/native baseline:** dedicated native PolyBLEP с двумя correction points и explicit shifted-phase branch при округлении около `1.0`.
- **State/numeric:** `f64` phase/intermediates, final `f32`, fresh/reset `0`; общий nonfinite frequency contract.
- **Использование:** stage-05d fixture, shifted-phase regression, fixed/spectral/generated tests.
- **Слой/oracle/numeric:** Kernel сейчас, deferred source alternative с теми же primitive gates. Oracle — independent two-correction recurrence, half-cycle/shifted-rounding vectors и 20 dB spectral acceptance; T-audio и exact error/reset contract.
- **Performance:** высокий двойной correction/branch risk; M-perf и explicit alternative import/profile до любого switch.

### `one_pole_lowpass(input: Sig, cutoff: Sig): Sig`

- **Текущая реализация/native baseline:** native exponential one-pole, endpoint zero/pass-through с history clear, checked atomic state commit и full-call `E4001`.
- **State/numeric:** `f64` coefficient/history/intermediates, `f32` input/output conversion; fresh state/reset `0`.
- **Использование:** `fixtures/valid/stage-06-filters.ln`, impulse/step/nonfinite/resource/differential/allocation suites.
- **Слой/oracle/numeric:** Kernel сейчас; deferred source candidate только с `f64` history, exp, comparison/select и atomic state semantics. Baseline oracle — `a = 1-exp(-2πcutoff/rate)`, `y[n] = a(1-a)^n`, T-audio и exact endpoint/error/reset behavior.
- **Performance:** высокий per-sample exp/state-protection risk. M-perf, long render, first-error и allocation/resource comparisons предшествуют switch; tolerance не ослабляется.

### `biquad_lowpass(input: Sig, cutoff: Sig, q: Sig): Sig`

- **Текущая реализация/native baseline:** native normalized direct RBJ lowpass, Q lower clamp, endpoint history clear и atomic commit пяти новых numeric values.
- **State/numeric:** четыре `f64` history values и `f64` coefficients/intermediates, final finite-checked `f32`; fresh/reset zeros.
- **Использование:** stage-06 filters, analytic recurrence, Q/cutoff/nonfinite/verifier/allocation tests.
- **Слой/oracle/numeric:** Kernel сейчас; deferred source candidate требует тех же numeric/state/select primitives. Independent RBJ recurrence и fixed impulse/step vectors, T-audio; exact coefficient order, state/frame/errors и reset.
- **Performance:** высокий `sin`/`cos`/four-state/graph risk. M-perf и high-Q/long/nonfinite acceptance обязательны; fused/vectorized target path проверяется против canonical baseline.

### `delay(input: Sig, seconds: Float): Sig`

- **Текущая реализация/contract:** checked static seconds → positive frames, preallocated zeroed `f32` ring buffer, read/write/cursor protocol и separate memory budget.
- **State/numeric:** `f32` contents, `usize` cursor/frames, call-specific allocation, fresh zero state/reset; exact `E2108/E4002/E4004` и nonfinite input protection.
- **Использование:** `fixtures/valid/stage-06-delay.ln`, ring/budget/overflow/regression/differential/allocation tests.
- **Слой/oracle/numeric:** Kernel bounded state/resource primitive; не source candidate без доказуемого public bounded storage. Exact impulse/ring wrap/frames/budgets/errors/reset vectors.
- **Performance:** высокий memory/resource risk, низкий arithmetic risk. M-perf включает creation/reset/VM-only и checked memory counts; steady-state allocation остаётся нулевым.

## 3. Семантические Kernel primitives вне builtin table

| Primitive | Observable/state/numeric contract | Использование и oracle | Решение/performance risk |
|---|---|---|---|
| `ConstFloat`, scalar `Neg/Add/Sub/Mul/Div` | Finite-checked `f64`, compile-time zero division/nonfinite diagnostics и explicit spans | Sema/audio/noise/delay vectors; independent `f64` formulas | Kernel numeric base; exact vectors, low isolated risk, optimizer reassociation запрещён без profile |
| `LiftFloatToSig` | Checked finite `f64 → f32` conversion и явный Typed/IR/bytecode node | Mixed arithmetic/out/function/module tests | Kernel conversion; exact boundary/underflow/overflow vectors, buffer cost измеряется с graph |
| Runtime `Sig` arithmetic | `f32` IEEE operations, canonical order и output/nonfinite behavior | VM/differential/property/nonfinite tests | Kernel execution base; exact pure arithmetic, no hidden clamp/reassociation |
| Static topology/function/module instantiation | Eager args/locals/roots, sharing, fresh state, cross-source origins и deterministic IDs | Functions/modules/structured suites, explicit graph counts | Compiler/Kernel semantics, не stdlib runtime; expansion/resource budgets и M-perf при optimizer changes |
| Erased records/variants/`match` | Compile-time tags/containers, selected-only lowering и eager primitive leaves | 7B structured fixtures и hand-built matrices | Не runtime DSP candidate; no ADT op, bounded analysis и exact roots/origins |
| `FeedbackRead`/`FeedbackWrite` | Явная однофреймовая задержка, checked `f32` initial/current, atomic nonfinite write и shared StateId | `stage-06-feedback.ln`, recurrence/scope/verifier/reset/allocation tests | Kernel explicit-cycle primitive; exact recurrence/errors/resources, source library не эмулирует без graph semantics |
| `OutputLayout`/SetOutput | Mono/stereo channel order, finite output check и absolute frame index | VM/WAV/CLI/stereo tests | Kernel/host boundary; exact channels/PCM/errors, no source replacement |
| PCM16/WAV | Clamping/quantization/interleaving/streaming/atomic host output | Independent header/bytes/CLI/atomic tests | Host/external, не `.ln` stdlib; I/O измеряется отдельно от VM |

## 4. Source-candidate gate summary

| Candidate | Текущий статус 7C | Обязательное следующее действие |
|---|---|---|
| `gain`, `mix` | Реальные dual source implementations; builtins сохранены | Доказать initial exact/graph/resource/runtime/CLI acceptance; switch/deletion только в 7G |
| `pan` | Kernel/native baseline | Сначала public numeric primitives и отдельный source slice |
| naive `saw`/`square`/`triangle` | Kernel/native baseline | Сохранить `f64` phase и runtime select/compare; новый ADR при необходимости |
| PolyBLEP pair | Kernel/native baseline | Те же gates плюс correction/spectral acceptance |
| one-pole/RBJ filters | Kernel/native baseline | `f64` history, transcendentals, atomic state/error acceptance |
| `noise` | Kernel | Достаточные unsigned/bitwise/wrapping/state primitives и exact stream proof |
| `sine`, `phasor`, PM | Fused/phase-owning Kernel по ADR 0024 | Только wrappers; иная phase ownership требует замены numeric ADR |
| `stereo`, `delay`, `feedback`, arithmetic/lift/output | Semantic Kernel | Не переносятся как обычные source functions без отдельного semantic contract |

## 5. Review checklist

- [x] Census синхронизирован с фактическим `BUILTINS` и `NodeOp` списком.
- [x] Каждый primitive имеет current implementation, observable contract, state, numeric representation, usage, layer, oracle и performance risk.
- [x] Каждый source candidate имеет native baseline, independent expected, tolerance/exactness, reset/error и M-perf метод.
- [x] Ни один статус не означает migrated/deleted без фактического source path и acceptance record.
- [x] FFT/WAV/MIDI/audio/VST/GUI остаются host/analysis concerns.

Initial `gain`/`mix` acceptance и фактические debug/release counts зафиксированы в `stages/stage-07c-kernel-numeric-stdlib.md`.


## 6. Результат migration 7G — 2026-12-12

ADR 0030/0031 и SPEC 0.18.0 добавили typed `Sig64`/`U64`/`Bool`, width-specific math/conversions/select, phase и typed feedback. Фактический builtin inventory вырос с 15 до 37 descriptors: прежние IDs сохранены, общие numeric primitives добавлены после `DELAY`.

Source modules `stdlib/mixing.ln`, `stdlib/oscillators.ln`, `stdlib/filters.ln` и `stdlib/random.ln` реальны и имеют explicit native mirrors. Ниже `migrated` означает canonical source для новых public examples, а не удаление native. `retained native` сохраняет source alternative и native baseline. Таблица соответствует 21-repetition median benchmark на конечном working tree; positive percentages — source regression.

| Primitive | Dual implementation | Решение и причина |
|---|---|---|
| `gain` | Source/native идентичны по primitive ops/resources/samples/PCM | **migrated**: VM −7.718%/+0.507%, end-to-end −9.292%/−0.610% для `None`/`Baseline` |
| `mix` | Source/native bitwise; source alternative доступен | **retained native**: `None` VM 0.000%, end-to-end +6.747% > 5%; `Baseline` проходит (−14.836%/−12.209%) |
| `pan` | Source/native bitwise | **retained native**: +292.250%/+202.273% VM и +207.361%/+146.064% end-to-end |
| `sine` | Source/native bitwise по `f64` phase | **retained native**: +52.941%/+33.843% VM и +47.635%/+50.184% end-to-end |
| `phasor` | Source/native bitwise | **retained native**: +6.338%/+17.535% VM и +7.247%/+11.905% end-to-end |
| `saw` | Source/native bitwise | **retained native**: +142.412%/+188.995% VM и +111.856%/+125.444% end-to-end |
| `square` | Source/native bitwise | **retained native**: +175.472%/+221.494% VM и +138.070%/+143.024% end-to-end |
| `triangle` | Source/native bitwise | **retained native**: +342.806%/+335.745% VM и +244.286%/+278.489% end-to-end |
| `saw_polyblep` | Source/native bitwise на correction boundaries | **retained native**: +1096.763%/+1109.883% VM и +814.814%/+910.381% end-to-end |
| `square_polyblep` | Source/native bitwise, включая shifted rounding | **retained native**: +2009.788%/+2332.184% VM и +1708.402%/+1688.600% end-to-end |
| `one_pole_lowpass` | Source/native bitwise impulse/endpoints и failed-frame reset | **retained native**: +494.786%/+575.000% VM и +414.432%/+470.483% end-to-end |
| `biquad_lowpass` | Native baseline и mirror проверены | **deferred**: текущий single-slot typed feedback не даёт атомарного commit четырёх `f64` histories; unsafe source composition не добавляется |
| `noise` | Source/native exact SplitMix64 streams/reset | **retained native**: +1061.909%/+918.122% VM и +643.939%/+641.983% end-to-end |
| `stereo`, `delay`, output | Существующие Kernel contracts сохранены | **Kernel**: channel layout и bounded preallocated storage не являются source algorithm candidates |
| Arithmetic/lift/output | Сохранены и дополнены typed banks | **Kernel**: general execution/numeric mechanics, не algorithm-specific migration |

Compile и Engine creation измерялись отдельно от VM-only и `CompiledProgram → Engine → WAV`: source compile median составил 54.616–251.709 µs, native 7.123–11.874 µs; source create 2.374–10.686 µs, native 1.188–2.375 µs. Полный CSV с per-algorithm compile/create/resource counts воспроизводится `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked`.

Все source alternatives сохраняют explicit A/B imports и independent acceptance. Native production paths, descriptors и old unqualified programs не удалены. RBJ может быть пересмотрен только после отдельного atomic multi-state contract либо оставлен native по этой причине.


## 7. Corrective 7G.3 — RBJ candidate acceptance

`SPEC.md` 0.21.0 и ADR 0038 заменяют historical RBJ deferral реальным dual implementation: `stdlib/filters.ln::biquad_lowpass` использует четыре `Sig64` histories и atomic record feedback. Native builtin и `stdlib/native/filters.ln` сохранены; old unqualified calls работают. Независимый test-only oracle находится в `test-support/reference/record.rs` и не вызывает production DSP.

Source/native samples совпадают bitwise на impulse, high-Q long render и dynamic zero/Nyquist/above-Nyquist histories; independent transcendental comparison сохраняет прежний `2e-5 + 2e-5*abs(expected)` tolerance. Input/cutoff/q diagnostics, checked output/narrow, каждый failed history field, reset, partitions, repeated CLI processes, exact/over VM resources и zero steady-state allocations прошли.

Working-tree benchmark 2026-12-13 на базе `d301ccb`, Linux x86_64, AMD Ryzen 9 7945HX, Rust 1.99.1, 48 kHz/128 frames, 5 warmup + 31 measured series:

| Mode | Source VM µs/block | Native VM µs/block | Source E2E µs/200 ms | Native E2E µs/200 ms | Source/native VM |
|---|---:|---:|---:|---:|---:|
| `None` | 77.768 | 7.189 | 6359.193 | 594.839 | +981.806% |
| `Baseline` | 71.730 | 5.649 | 5618.316 | 490.356 | +1169.787% |

Source Baseline compile/create — 472.546/10.686 µs; absolute VM time — 2.689867% 128-frame block interval. Все 13 workloads прошли WAV parity. A/A RBJ превысил 5% (`None` VM 12.617%, `Baseline` E2E 7.192%), поэтому benchmark не является accepted same-source baseline. **Решение 7G.3: source candidate принят по correctness/resource gates, native RBJ retained canonical; canonical migration отложена в 7G.5, deletion — в 7G.6.**


## 8. Corrective 7G.5 — canonical source migration

`SPEC.md` 0.23.0 и ADR 0039 назначают canonical source все 13 algorithm candidates. Исторические `migrated`/`retained native`/`deferred` записи выше сохраняются как evidence соответствующих этапов. Новое решение не удаляет native implementations и не меняет old unqualified resolution до 7G.6.

| Algorithm | Canonical implementation | Pre-7G.6 compatibility |
|---|---|---|
| `gain`, `mix`, `pan` | `stdlib/mixing.ln` | Native builtins и `stdlib/native/mixing.ln` сохранены |
| `sine`, `phasor`, naive `saw`/`square`/`triangle`, PolyBLEP pair | `stdlib/oscillators.ln` | Native builtins и `stdlib/native/oscillators.ln` сохранены |
| `one_pole_lowpass`, `biquad_lowpass` | `stdlib/filters.ln` | Native builtins и `stdlib/native/filters.ln` сохранены |
| `noise` | `stdlib/random.ln` | Native builtin и `stdlib/native/random.ln` сохранены |

Public canonical examples находятся в `fixtures/valid/stage-07g5/beep.ln` и `fixtures/valid/stage-07g5/fm-building-blocks.ln` и используют explicit imports. Старые fixtures остаются compatibility corpus и мигрируются per-fixture только в 7G.6.

Legacy bytecode instructions поддерживаются общим `FrameKernelIr` lowering через `Phase`, scalar math/select/conversions и checked feedback без вызова production native DSP. Reference VM, safe experimental interpreter и Cranelift adapter сравниваются на одном legacy/canonical corpus. Backend defaults и target boundary описаны в `docs/execution.md`.

При canonical migration исправлен source one-pole endpoint transition: при `cutoff >= Nyquist` output остаётся pass-through, а next history очищается. Source использует одно record-feedback field и terminal `step(output, next)`; regression проверяет Nyquist → interior transition против native и independent coefficient. Commit `a81a1f5b3b1133d684ad761988645779584f2727` подтверждает canonical correctness и первый accepted source baseline: supported Cranelift Engine p50/p95/p99 470.183/522.425/559.233 µs (`None`) и 471.365/497.486/560.414 µs (`Baseline`), offline 34.861/34.514 ms. Absolute budgets и все required Engine A/A пройдены. Aggregate improvement против source VM — 91.094/91.315%; native diagnostic ratios +28.880/+78.078% не достигают 5%. Migration VM benchmark имеет 13/13 parity, но только 6/26 valid A/A и отдельным baseline не является. Полные measurements и ограничения находятся в `stages/stage-07g5-production-execution-canonical-source.md`.


## 9. Corrective 7G.6 — source-only Kernel и native deletion

`SPEC.md` 0.24.0 и ADR 0034 реализуют сознательный explicit-import break. Algorithm descriptors, dedicated IR/bytecode instructions, VM states, legacy kernel expansion и production native DSP удалены. `stdlib/native/*.ln` больше не существует.

Все 13 algorithms сохраняются только как canonical source в четырёх модулях из раздела 8. Независимые native transitions находятся в `test-support/reference/native.rs`; generated/stress oracles используют эти transitions без вызова production algorithm code. Старые unqualified names получают обычный `E2102` на callee.

Kernel сохраняет arithmetic/conversions/math, compare/select/lazy select, `phase`/`phase_step`/`sample_rate`, bounded delay, scalar/record feedback, stereo/output и execution/resource mechanics. Core/CLI reference default и adapter target-based `Auto` сохранены.

Функциональная приёмка: root debug/release по **555 tests**, adapter debug/release по **24 tests**, 0 failed/ignored. Clean commit-bound acceptance выполнен на `e0db04e39a14e97180014dd1177306ac9fd69f8a` с CPU affinity: supported Engine `None` p50/p95/p99 242.211/295.640/311.075 µs, offline 17.882 ms; `Baseline` 238.649/293.265/347.881 µs, offline 18.059 ms. Все required Engine A/A и absolute budgets пройдены. Относительно accepted `a81a1f5` median block/offline улучшились на 48.486/48.705% (`None`) и 49.371/47.676% (`Baseline`); same-source regression gate пройден, результат становится новым accepted source baseline. Полный report: `stages/stage-07g6-native-deletion-explicit-import.md`.



## 10. Stage 8A — source gate/ADSR и checked predicate

`SPEC.md` 0.25.0 и ADR 0041 принимают `stdlib/envelopes.ln::adsr(gate: Bool, attack: Sig, decay: Sig, sustain: Sig, release: Sig): Sig` как source candidate с линейными full-time position-based transitions. Algorithm, state transitions и curves остаются в source library; native ADSR builtin не создаётся. Logical state использует fresh atomic record feedback, `U64` tags и `Sig64` position/level fields, а independent oracle находится в `test-support/reference/envelope.rs`.

Общий `ensure(condition: Bool): Bool` является checked Kernel operation для source-domain validation. Он требует descriptor, typed IR/bytecode/verifier/VM, `FrameKernelIr`, safe interpreter и Cranelift support с одинаковыми `E4001`, origins, frame, poison/reset, resources и zero steady-state allocations. Он не является algorithm-specific ADSR operation и не заменяет finite checks.

Acceptance включает explicit one-note/fractional/zero/equal vectors, Attack/Decay/Release interruption, full-time retrigger, per-frame validation и segment snapshots, exact SourceId/spans/frame, partitions/reset/fresh/shared/two Engines, None/Baseline/debug parity, VM/safe/Cranelift, offline/fake-device/CLI WAV, checked resources и separate allocation measurements. Performance claims требуют общей методики ADR 0037 и не подменяются synthetic ADSR workload.

Preparatory slice содержит документы, oracle/tests и mechanical stdlib scaffold. Последующие slices реализовали `Ensure` во всех execution paths и source `adsr` на scalar record-feedback transitions. Обе заглушки устранены. ADR 0042 разрешает named static `U64` initial values, включая `IDLE`; runtime initial по-прежнему отклоняется. Финальный graph сократился на 58.2%/55.0% и working bytes на 47.0%/39.6% в `None`/`Baseline`. Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored. Scoped A/B по ADR 0044 прошёл required Engine A/A и absolute budgets; same-source stress p50 улучшился на 2.512%/3.980%, offline — на 2.336%/7.064%. Полный functional/backend/resource/performance DoD 8A завершён; следующий этап — 8B.



## 11. Stage 8B — source phase modulation

`SPEC.md` 0.30.0 и ADR 0045 принимают будущую `stdlib/oscillators.ln::pm_sine(frequency: Sig, index: Sig, modulation: Sig): Sig` как canonical source algorithm. Новый algorithm-specific builtin или dedicated IR/bytecode/VM/backend operation не создаётся. Implementation использует существующие `ensure_finite32`, `phase`, `wide`, typed arithmetic, `sin64` и один final `narrow`.

`frequency` измеряется в Hz, `index` — radians of peak phase deviation, `modulation` — dimensionless sample. Все finite `Sig` values допустимы без clamp. Checks выполняются в порядке signature до `Phase`, поэтому NaN/Inf получает `E4001` без carrier phase update и с primary на соответствующем stdlib check. Создание/reset начинает phase с нуля; Bool gate не является retrigger. Базовый note-on будущей event/voice модели сбрасывает обе operator phases.

Source inventory получает три acceptance graphs: stationary pair с постоянными frequency/ratio/index, pair с index от `stdlib/envelopes.ln::adsr` и operator self-feedback через существующий one-sample `feedback`. Независимые `test-support/reference/pm.rs::PmSine/PmPair` и direct formula не вызывают production algorithm. Direct sampled PM не заявляет anti-aliasing, true FM или DX7 compatibility.

Preparatory slice добавляет документы, oracle/tests/fixtures, root/adapter host/backend/resource/allocation coverage и real `pm_two_operator` benchmark. Production `pm_sine` ещё отсутствует; qualified calls получают `E2102`. После ручной реализации обязаны полный root/adapter debug/release/static corpus, zero steady-state allocations и PM performance gate: supported Engine A/A не более 5%, median block `<= 666.667 µs`, p99 `<= 1333.333 µs`, offline 200 ms `<= 100 ms`, batch 1 и действующие same-source gates. До этих результатов 8B и 8C статусы не меняются.



## 12. Stage 8B — final source PM acceptance

Source `pm_sine` реализован по ADR 0045 и устраняет единственную preparatory заглушку. Все analytic stationary/envelope/feedback vectors, finite domain, exact nonfinite diagnostics, checks-before-`Phase`, reset/partition/state isolation, VM/safe/Cranelift, offline/fake realtime, embedded CLI, checked resources и zero-allocation scenarios проходят. Root debug/release — по **607/607**, adapter — по **29/29**, 0 failed/ignored.

Order-isolated benchmark выполняет PM после обоих modes общего pre-8B corpus, сохраняя accepted workload sequence. Он имеет **32/32 parity**, **8/8 required supported Engine A/A** и **30/30 common machine-code sizes** против `bb30add`. `pm_two_operator` использует 2 states и 1064 working bytes; supported Engine p50/p99 — **4.749/7.124 µs** (`None`) и **4.749/5.937 µs** (`Baseline`), offline 200 ms — **325.320/325.319 µs**. Same-source Baseline block/p50/offline — **+2.714%/+0.975%/+2.251%**, все absolute/regression gates пройдены.

Первый current run с PM внутри общего corpus получил +5.715% offline и был отклонён; order-isolation corrective и все timing-noise limitations сохранены в stage report. **8B завершён; production algorithm inventory включает canonical source PM, следующий этап — 8C.**
