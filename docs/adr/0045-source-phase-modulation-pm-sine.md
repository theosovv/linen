# 0045. Source `pm_sine` с `f64` phase и явной PM-семантикой

- Статус: принят и реализован в 8B; functional, backend, resource и performance acceptance завершены 2026-12-17.
- Дата: 2026-12-17.
- Связанные документы: `SPEC.md` 0.30.0 §4.8.7, §4.10, §5.15, §7.11–§7.12, §9 (8B), §10.2; ADR 0006, 0009, 0018, 0024, 0025, 0030, 0034, 0037, 0038, 0040 и 0041.

## Контекст

После 8A язык имеет общие `Sig`/`Sig64`, finite checks, `phase`, `sin64`, conversions, source ADSR и scalar/record feedback. Для первого двухоператорного FM reference path нужна явная phase modulation, которая не сужает `f64` phase до `Sig` и не подменяется изменением instantaneous frequency.

ADR 0024 уже зафиксировал формулу и `core-portable` numeric base, но оставил 8B имя, сигнатуру, diagnostic origins, домен больших значений, retrigger и состав operator feedback. ADR 0030 разрешил source composition поверх общей `f64` phase. Существующие primitives позволяют выразить PM без algorithm-specific Kernel operation, если все входы проверяются до вызова stateful `phase`.

## Варианты

1. **Source `stdlib/oscillators.ln::pm_sine` поверх существующих primitives.** Сохраняет source-only algorithm boundary, не добавляет IR/bytecode/backend operations и использует уже проверенные phase/state mechanisms. Требует явного порядка finite checks до `phase`.
2. **Fused Kernel `pm_sine`.** Упрощает атомарную проверку внутри одной операции, но добавляет descriptor, Typed/IR/bytecode/verifier/VM/kernel/Cranelift paths и новый algorithm-specific native execution без доказанной необходимости.
3. **Композиция через `Sig` phasor.** Минимальна по коду, но выполняет запрещённое `f64 → f32` phase narrowing и меняет длинную фазовую последовательность. Отклонено.
4. **True FM либо универсальный operator intrinsic.** Смешивает другую математическую модель и graph topology с базовым PM primitive. Не входит в 8B.

## Решение

Выбран вариант 1. Production-реализацию source function выполняет человек отдельным implementation slice; preparatory slice фиксирует контракт, independent oracle и tests.

### Public API и единицы

```text
stdlib/oscillators.ln::pm_sine(
    frequency: Sig,
    index: Sig,
    modulation: Sig
): Sig
```

- `frequency` измеряется в Hz; negative, zero и above-Nyquist finite values сохраняют существующую oscillator семантику.
- `index` — peak phase deviation в radians; отрицательные и сколь угодно большие finite `f32` values допустимы без clamp.
- `modulation` — dimensionless waveform sample; любое finite `f32` value допустимо без clamp.
- Frequency ratio не является параметром primitive. Two-operator fixture вычисляет modulator frequency как `carrier_frequency * ratio`; ratio dimensionless.
- `pm_sine` доступен только через explicit qualified import. Unqualified builtin, FM keywords/types и source prelude не добавляются.

### Numeric и порядок операций

На каждом frame:

```text
checked_frequency = ensure_finite32(frequency)
checked_index     = ensure_finite32(index)
checked_modulation = ensure_finite32(modulation)
current_phase     = phase(checked_frequency)
phase_deviation   = f64(checked_index) * f64(checked_modulation)
angle             = (2.0 * f64::consts::PI) * current_phase + phase_deviation
output            = f32(sin(angle))
next_phase        = (current_phase + f64(checked_frequency) / f64(sample_rate)).rem_euclid(1.0)
```

`phase` возвращает current value до update; downstream `sin64` того же frame использует именно returned current phase. Source function выполняет три checks в порядке signature и только затем вызывает `phase`. Повторная frequency validation внутри общей `phase` не меняет observable contract.

Phase и все oscillator/PM intermediates остаются `f64`; `wide` выполняется отдельно для index и modulation. Единственный `narrow` находится после `sin64`. Промежуточный `Sig` phasor, fast-math, reassociation и block-sized phase updates запрещены.

Поскольку оба modulation operands — finite `f32`, их `f64` product и последующее добавление ограниченного `2π * phase` не переполняют `f64`: максимальное произведение остаётся многим порядкам ниже `f64::MAX`. `sin` конечного `f64` angle и final `f32` conversion дают конечный output в `[-1, 1]`; дополнительный domain clamp или index limit не требуется.

`core-portable` и существующий analytic tolerance `abs(actual - expected) <= 2e-5 + 2e-5 * abs(expected)` сохраняются. VM/safe/Cranelift с одинаковым operation order на одном target сравниваются bitwise; кроссплатформенная bitwise identity libm не обещается.

### Diagnostics и state protection

- NaN/Inf любого input дают существующий `E4001` с absolute zero-based frame.
- При нескольких invalid inputs priority — `frequency`, затем `index`, затем `modulation`.
- Primary — полный соответствующий `ensure_finite32(frequency|index|modulation)` call в `stdlib/oscillators.ln`; inner-to-outer secondary chain включает фактический пользовательский `oscillators.pm_sine(...)` call.
- Все три checks и потенциальный первый diagnostic предшествуют `Phase` в verified execution. Ошибочный frame не обновляет carrier phase.
- VM poison/reset, partial output и debug-stripping behavior остаются общими. После `reset()` phase и explicit feedback возвращаются к initial values.
- Finite large values не заменяются нулём, limit или скрытым approximate branch.

### Initial, note-on и retrigger

Создание каждого `pm_sine` instance и `reset()` начинают phase с `f64(0.0)`. Fresh calls имеют независимые phases; shared binding сохраняет один instance, а Engines не разделяют state.

Базовый note-on/retrigger будущей event/voice модели начинает phases обоих operators с нуля до первого output ноты. Free-running/phase-preserving retrigger требует отдельного контракта. В 8B event/voice API не создаётся: Bool gate и ADSR сами по себе не сбрасывают PM phase. Acceptance использует explicit Engine/VM reset, а не объявляет gate реализацией retrigger.

### Two-operator и modulator envelope

8B обязан проверить:

1. Stationary pair с постоянными carrier frequency, ratio и index: ordinary source `sine` modulator подключён к `pm_sine` carrier. Expected вычисляется непосредственно по PM formula с двумя независимыми phase recurrences.
2. Тот же pair с time-varying index от `stdlib/envelopes.ln::adsr`. Modulator и carrier phases остаются независимыми; envelope изменяет только index.
3. Fresh/shared/two-Engine isolation, deterministic reset и block-partition invariance для этих graphs.

FM-01/FM-02, offline note sequence, voice creation и probes остаются последующими 8C–9C/RC acceptance и не объявляются завершёнными этим решением.

### Explicit operator feedback

Operator output MAY подаваться обратно в собственный `modulation` input только через существующий `feedback` с one-sample delay:

```text
y[-1] = initial
m[n]  = external_modulation[n] + amount * y[n - 1]
y[n]  = pm_sine(frequency, index, m[n])
```

Feedback initial/reset, finite write и poison rules сохраняются. Никакого implicit feedback parameter, zero-delay cycle, второго PM state или DX7-compatible feedback mode не добавляется. Acceptance содержит analytic recurrence с initial zero и nonzero amount. Специальный source operator API не требуется.

### Aliasing

`pm_sine` является direct sampled PM, а не bandlimited oscillator. Negative/zero/above-Nyquist frequencies и high index не получают anti-aliasing или perceptual-quality guarantee. Analytic samples остаются нормативными даже при слышимом aliasing. PolyBLEP substitution, oversampling, sideband/FFT explanation и DX7 compatibility не входят в 8B.

### Execution, resources и performance

Source lowering использует существующие `EnsureFinite`, `Phase`, `Wide`, typed arithmetic, `Sin` и `Narrow`; новых builtins/IR/bytecode/VM/kernel operations нет. Один fresh `pm_sine` владеет одной phase state. Reference VM, safe interpreter и Cranelift обязаны сохранить samples, first diagnostic/frame, origins, poison/reset и checked resources без hidden fallback.

Acceptance включает blocks `1/3/64/128/256`, variable partitions, `None`/`Baseline`, reset/debug stripping, fresh/shared/two Engines, offline/fake realtime, embedded CLI PCM, exact/over resource limits и zero steady-state allocations.

Backend benchmark получает real `pm_two_operator` workload на 48 kHz/128 frames/200 ms с independent output oracle. После production implementation он проходит required A/A не более 5%, median block `<= 666.667 µs`, p99 `<= 1333.333 µs`, offline `<= 100 ms`, zero allocations и действующие same-source regression gates. Batch 1 сохраняется для PM по ADR 0044. Этот workload не доказывает polyphony/device readiness.

## Последствия

- Публичный PM algorithm развивается в canonical source stdlib без расширения Kernel.
- Preparatory tests достигали одной документированной заглушки: exported `oscillators.pm_sine` отсутствовал и qualified call получал существующий `E2102`. Implementation slice устранил заглушку; полный corpus зелёный.
- Существующие programs, oscillator outputs, diagnostics, APIs и backend defaults не меняются до implementation.
- Человек реализует source function и устраняет заглушку; этап нельзя объявить завершённым по зелёным independent-oracle tests или spec documents.

## Проверка

- Independent `PmSine`/`PmPair` oracle проверяет explicit stationary vectors, zero/nonzero/negative/high index, negative/zero/high frequency, reset и phase preservation на каждом nonfinite input.
- Stationary, envelope и feedback fixtures сравниваются с analytic samples через полный root/adapter matrix после устранения заглушки.
- Diagnostics проверяют `E4001`, `SourceId`, primary/secondary byte spans, validation priority, late absolute frame и instruction order checks-before-`Phase`.
- Source type/arity и отсутствие unqualified builtin проверяются отдельно.
- Полный root/adapter debug/release/static/doctest/rustdoc corpus и PM performance gate выполняются после production implementation; до этого 8B остаётся текущим этапом.



## Итог реализации

Source `pm_sine` реализован без новых Kernel operations. Root debug/release — по **607/607**, adapter — по **29/29**, 0 failed/ignored; fmt, Clippy, doctests и rustdoc зелёные. Все analytic, diagnostics, state, backend, host, resource и allocation checks проходят.

Order-isolated real PM benchmark имеет **32/32 parity**, **8/8 required supported Engine A/A** и **30/30 common machine-code sizes** против pre-8B `bb30add`. Supported Engine PM p50/p99 — **4.749/7.124 µs** (`None`) и **4.749/5.937 µs** (`Baseline`), offline 200 ms — **325.320/325.319 µs**. Same-source stress block/p50/offline изменения — **−11.903%/−4.112%/−9.847%** и **+2.714%/+0.975%/+2.251%** соответственно; все gates пройдены. Полный evidence и timing-noise limitations находятся в `docs/development/stages/stage-08b-phase-modulation.md`.
