# 0017. One-pole и RBJ lowpass с защищённым состоянием

- Статус: принят.
- Дата: 2026-11-24.
- Дополняет: ADR 0004, 0005, 0006, 0007 и 0009.

## Контекст

Этап 6 добавляет первые узлы, чьё состояние включает не только фазу, но и историю входа/выхода. Cutoff и Q должны быть сигналами, чтобы фильтры участвовали в реактивном графе без изменения топологии. Спецификации требуется зафиксировать не только название фильтра, но и точные equations, границы параметров, точность состояния и поведение при NaN/Inf.

## Варианты

1. Начать только с compile-time коэффициентов. Это упростило бы runtime, но не поддержало бы реактивный cutoff и не соответствовало цели этапа.
2. Добавить один универсальный multimode filter. Он потребовал бы variants/dynamic selection и смешал бы несколько числовых контрактов раньше времени.
3. Добавить один exponential one-pole lowpass и отдельный RBJ biquad lowpass. Оба алгоритма имеют простые независимые oracles и разные полезные состояния.
4. Хранить историю в `f32`. Это дешевле, но сильнее накапливает округление и усложняет устойчивость biquad при высоком Q.
5. Отклонять все out-of-range параметры. Это усложнило бы безопасную модуляцию cutoff/Q сигналами; выбран явный clamp и отдельные endpoint rules.

## Решение

Выбран вариант 3; состояние и промежуточные вычисления используют `f64`, а output преобразуется в `f32` после проверок.

```text
one_pole_lowpass(input: Sig, cutoff: Sig): Sig
biquad_lowpass(input: Sig, cutoff: Sig, q: Sig): Sig
```

`Float` аргументы поднимаются в `Sig` по общим правилам. Каждый вызов получает свежую историю; shared binding сохраняет один узел. Capability обоих узлов — `CoreAudio`, каждый требует один audio register и один state slot. Логическое состояние one-pole — одна `f64`, biquad — четыре `f64`.

### Общие правила параметров и ошибок

На каждом frame input, cutoff и Q сначала проверяются на конечность в порядке объявления аргументов. Для biquad порядок — input, cutoff, q. NaN/Inf возвращают существующую `E4001` с primary span полного builtin call, текущими inner-to-outer call origins и zero-based frame index. Состояние ошибочного узла не меняется.

Для конечного cutoff используется `nyquist = sample_rate / 2`:

- `cutoff <= 0`: output равен `0`, вся история узла очищается;
- `cutoff >= nyquist`: output равен input, вся история узла очищается;
- внутри открытого интервала `(0, nyquist)` применяется соответствующая difference equation ниже.

Такое очищение не даёт stale history проявиться при повторном входе в рабочий диапазон. Для biquad конечный Q дополнительно ограничивается снизу: `Q = max(q, f32::EPSILON as f64)`. Верхнего clamp у Q нет.

Новые output и все элементы истории вычисляются во временных locals и проверяются на конечность до атомарного state commit. Результат `as f32` также обязан быть конечным. При ошибке старое состояние сохраняется; render завершается, а повторное использование начинается через `reset()`.

### One-pole lowpass

Начальное `y_prev = 0`. Внутри рабочего диапазона:

```text
a = 1 − exp(−2π × cutoff / sample_rate)
y = y_prev + a × (x − y_prev)
y_prev = y
```

Все значения в формуле — `f64`; input перед вычислением переводится из `f32`. Начальный impulse response внутри диапазона:

```text
x = [1, 0, 0, ...]
y[n] = a × (1 − a)^n
```

### RBJ biquad lowpass

Начальное состояние `x1 = x2 = y1 = y2 = 0`. Для `0 < cutoff < nyquist` и clamped Q все вычисления выполняются в `f64`:

```text
w0 = 2π × cutoff / sample_rate
alpha = sin(w0) / (2 × Q)
cos_w0 = cos(w0)

b0 = (1 − cos_w0) / 2
b1 = 1 − cos_w0
b2 = b0
a0 = 1 + alpha
a1 = −2 × cos_w0
a2 = 1 − alpha

b0 = b0 / a0
b1 = b1 / a0
b2 = b2 / a0
a1 = a1 / a0
a2 = a2 / a0

y = b0 × x + b1 × x1 + b2 × x2 − a1 × y1 − a2 × y2

x2 = x1
x1 = x
y2 = y1
y1 = y
```

Output и история обновляются только после проверки всех новых значений. Это прямая RBJ lowpass form без coefficient smoothing, oversampling или дополнительных modes.

### Origins и представления

Добавляются отдельные `NodeOp`/`Instruction` variants. Origin обоих узлов — полный builtin call, поскольку одна runtime instruction сообщает ошибки input, параметров и state через единый retained origin. Полный call также сохраняет весь source context; отдельные auxiliary origins не вводятся.

## Последствия

- Cutoff остаётся реактивным, а block size не участвует в коэффициентах или state update.
- Endpoint rules являются частью наблюдаемой семантики, а не скрытым fallback от NaN.
- `f64` history увеличивает logical state, но не создаёт allocations в steady-state.
- Добавление builtins сознательно запрещает пользовательские function declarations с именами `one_pole_lowpass` и `biquad_lowpass` через существующую `E2000`; одноимённые value bindings остаются разрешёнными.
- Highpass/bandpass, coefficient smoothing, SVF, ladder и другие фильтры не входят в это решение.

## Проверка

- Независимые impulse/step vectors для одного и нескольких frames, включая analytic one-pole formula и отдельно записанную RBJ recurrence.
- Cutoff ниже нуля, ровно ноль, внутри диапазона, ровно Nyquist и выше Nyquist; Q равный нулю, отрицательный, `f32::EPSILON` и выше него.
- NaN/Inf для input/cutoff/Q и нечисловой результат/state: code, full-call primary, call chain, frame index и неизменное состояние.
- Block sizes `1/3/64/128/256`, variable partitions, reset, long render, function sharing/fresh state и debug stripping.
- Analytic transfer/acceptance checks на фиксированных частотах дополняют, но не заменяют посемпловые vectors.
- IR/bytecode corruption, resource/capability descriptors и zero-allocation steady-state/reset.
