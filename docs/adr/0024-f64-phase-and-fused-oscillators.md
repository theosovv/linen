# 0024. `f64` phase в периодах и fused oscillator/PM intrinsics

- Статус: принят для 7C; запрет source composition поверх отдельного phase/state representation заменён ADR 0030 в 7G. Numeric phase/PM contract сохраняется.
- Дата: 2026-12-11.
- Связанные документы: `SPEC.md` 0.13.0 §4.8–§4.10, §5.13–§5.15 и §9 (7C); ADR 0003, 0006, 0009, 0013, 0016, 0017 и 0019.

## Контекст

Текущий `Sig` содержит `f32`, а осцилляторы хранят независимую `f64` phase в периодах. Перенос phase через обычный `phasor: Sig` в source composition неизбежно округляет состояние до `f32` на каждом frame и меняет длинную фазовую последовательность. PM добавляет вторую числовую входную величину и не должен закрепить это сужение как неявный стандарт.

Numeric gate обязан выбрать representation до oscillator/PM migration, сохранить существующие samples/errors/reset и различать переносимый numeric contract и платформенные оптимизации.

## Варианты

1. **Полные `f64` signals/state.** Упрощают единый numeric story, но меняют существующий `Sig = f32`, register/memory footprint, аудио samples и compatibility.
2. **Отдельный `Phase` с checked conversions.** Позволяет source-level phase algorithms, но требует нового публичного типа, runtime representation, операций, diagnostics и resource rules.
3. **Fused oscillator/PM intrinsics с внутренней `f64` phase.** Сохраняют текущий audio API и точный state transition; source stdlib может содержать wrappers/routing, а не обязана владеть phase recurrence.
4. **Parameterized/generic numeric representations.** Дают гибкость, но требуют generics, type/runtime plumbing и отдельных numeric profiles без текущего consumer.
5. **Target-specific numeric profiles.** Позволяют измеренные target optimizations, но без явного canonical profile создают непредсказуемые различия между hosts.
6. **Передача phase через `Sig<f32>`.** Минимальна по новому коду, но выполняет запрещённое неявное `f64 → f32` narrowing и отклоняется.

## Решение

Выбран вариант 3. Варианты 1, 2 и 4 не входят в 7C; вариант 5 допускается только как последующее явное расширение поверх канонического профиля.

### Канонический numeric profile

Единственный текущий profile называется `core-portable` в архитектурной документации. Это не новый CLI flag или serialized format.

- Frontend `Float`, literals и compile-time arithmetic используют finite-checked `f64`.
- Runtime `Sig` и audio registers используют `f32`; существующий checked `Float → Sig` lift не меняется.
- Oscillator phase и промежуточная oscillator/PM arithmetic используют `f64`.
- Filter coefficients/history сохраняют `f64`; delay samples и feedback state сохраняют существующий `f32` contract.
- Audio output преобразуется в `f32` один раз после вычисления waveform либо fused PM expression. PCM16 conversion остаётся отдельным WAV contract.

### Phase representation и transition

Phase измеряется в периодах, а не radians, имеет тип `f64`, начальное значение `0.0` и invariant `[0, 1)` после каждого успешного update.

```text
frequency: finite runtime f32
frequency_f64 = f64(frequency)
sample_rate_f64 = f64(validated nonzero u32 sample_rate)
phase_step = frequency_f64 / sample_rate_f64

output = waveform(phase)
next_phase = (phase + phase_step).rem_euclid(1.0)
```

Output предшествует update на каждом frame. Negative, zero и выше-Nyquist finite frequency сохраняют существующую семантику. Ни block size, ни channel layout не участвуют в transition.

Для sine используется `sin((2.0 * f64::consts::PI) * phase)` с текущим порядком операций. `2π` не заменяется приближением `f32`; переупорядочивание формул и fast-math не входят в канонический profile.

### Fused PM boundary

PM primitive получает точное имя/signature в 8B, но его numeric base фиксируется уже сейчас:

```text
phase_deviation = f64(index) * f64(modulation)
angle = (2.0 * f64::consts::PI) * phase + phase_deviation
output = f32(sin(angle))
```

`index` выражает peak phase deviation в radians. Frequency/index/modulation проверяются на конечность в порядке параметров фактической signature до output/state update. NaN/Inf дают `E4001` с абсолютным zero-based frame index и не изменяют phase. Конечные large values не получают скрытого clamp; правила допустимого domain и diagnostic origin уточняются PM ADR без смены numeric representation.

Fused intrinsic не является FM-specific topology/algorithm. Routing и operator algorithms остаются обычными `.ln` declarations. True FM, through-zero FM и alternate phase representations требуют отдельных решений.

### Reset, voice creation и retrigger

Создание oscillator instance, `reset()` и создание нового voice начинают phase с `f64(0.0)`. Базовый retrigger PM voice также возвращает phase каждого operator к нулю; free-running/phase-preserving retrigger не добавляется без отдельного явного контракта. Event ordering и lifecycle остаются предметом 8A–8D.

### Errors, determinism и tolerances

- Nonfinite oscillator/PM inputs обнаруживаются до output/update; ошибочный transition не изменяет state, VM становится poisoned до `reset()` по существующему правилу.
- Одинаковый artifact/config/event sequence на одном target/profile сохраняет порядок операций и state transitions. Точные биты transcendental functions на всех CPU/OS не обещаются.
- Общий portable audio oracle использует `abs(actual - expected) <= 2e-5 + 2e-5 * abs(expected)` посемплово. Это не разрешение увеличить существующий tolerance.
- Чистые arithmetic/conversion vectors, state/frame indices, reset sequences и diagnostics сравниваются точно там, где они не зависят от platform libm.
- Native/source либо fused/reference implementations на одном target с одинаковым порядком операций должны совпадать bitwise; любой иной numeric outcome требует явно названного profile и независимого acceptance.
- Platform-specific optimized path разрешён только после differential/analytic/partition/reset/nonfinite/resource checks и benchmark. Он явно выбирается и попадает в artifact/verification metadata; скрытый dispatch и глобальный algorithm switch запрещены.

## Последствия

- Существующие oscillator samples, errors, resource layout и public `Sig` не меняются.
- `sine`, `phasor`, naive/PolyBLEP oscillators и будущий fused PM сохраняют native Kernel state. Source wrappers и явно named alternatives допустимы, но source ownership фазового recurrence требует нового ADR.
- `Phase`, generic numeric types и полный `f64` Sig не получают placeholder syntax/API.
- Oscillator/filter migration не является обязательным условием Core 0.1.0; initial source stdlib начинается с pure `gain`/`mix`.
- 8B обязан использовать эту `f64` модель либо явно заменить решение новым ADR с compatibility analysis.

## Проверка

- Существующие analytic oscillator/PolyBLEP vectors, long render, negative/zero/high/nonfinite frequency, partitions `1/3/64/128/256`, variable partitions, reset и debug stripping остаются зелёными.
- 8B добавляет непосредственно рассчитанные stationary PM vectors, включая zero/nonzero index, negative frequency, phase wrap, retrigger, nonfinite каждого input и неизменное state при ошибке.
- Любой future source/optimized candidate сравнивается с независимой analytic formula и native baseline, проходит partitions/reset/repeated processes и измеряется отдельно от WAV/host I/O.
- Review запрещает путь `f64 phase → f32 phasor signal → restored phase` как доказательство source parity.
