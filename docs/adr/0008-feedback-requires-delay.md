# 0008. Feedback требует задержку

- Статус: принят.
- Дата: 2026-11-24.
- Дополняет: ADR 0001, 0004, 0005, 0006, 0007 и 0009.

## Контекст

Canonical IR предыдущих этапов требует, чтобы каждый input имел меньший `NodeId`, чем consumer. Это исключает мгновенные циклы, но также не даёт напрямую выразить обратную связь. Этапу 6 нужны статический delay с предсказуемой памятью и общий feedback без динамической топологии, forward references или посемпловых function calls.

## Варианты

1. Разрешить произвольные циклы и искать topological order во время render. Это несовместимо с детерминированным sample-major execution и запретом мгновенных циклов.
2. Разрешить self-reference текущего output в feedback-блоке и требовать отдельный delay на каждом cycle. Это требует patchable/cyclic graph и оставляет начальное состояние самого feedback неопределённым.
3. Сделать `feedback` парой read/write с явным начальным состоянием: read возвращает body предыдущего frame. Сам примитив поэтому содержит обязательную односемпловую задержку, а IR остаётся canonical DAG.
4. Добавить только ограниченный `feedback(input, amount)`. Он проще, но не выражает пользовательские feedback-схемы.
5. Сделать длину delay динамическим `Sig`. Это потребует interpolation и отдельного контракта модуляции; в текущий минимальный этап не входит.

## Решение

Выбраны статический delay в секундах и feedback с встроенной односемпловой задержкой (вариант 3).

### Статический delay

```text
delay(input: Sig, seconds: Float): Sig
```

`seconds` вычисляется при graph construction. Общие `E2104`/`E2105` сохраняют приоритет для compile-time arithmetic и нечисловых значений. Конечное значение обязано быть строго положительным:

```text
frames = round(seconds × sample_rate)
```

Округление половин выполняется от нуля, как для `render`. Ноль, отрицательное значение, `-0` и положительное значение, округлившееся в ноль, получают новую `E2108` с primary span seconds expression и активной inner-to-outer call chain. Mathematical frame count обязан помещаться в `usize`; overflow — существующая `E4002` с тем же source origin. `check` использует 48 000 Hz, compile/run — выбранный sample rate. Суффиксы `s`/`ms` вне `render` не добавляются.

Delay содержит ring buffer ровно из `frames` значений `f32`, заполненных нулями, и zero-based write cursor. На каждом frame:

```text
if input is NaN/Inf:
    E4001; buffer и cursor не меняются
else:
    output = buffer[cursor]
    buffer[cursor] = input
    cursor = (cursor + 1) mod frames
```

Таким образом `y[n] = 0` для `n < frames` и `y[n] = x[n − frames]` после заполнения. Минимальная задержка — один frame. `reset()` заново заполняет buffer нулями и возвращает cursor к нулю без allocations.

Origin delay — полный builtin call. Нечисловой input даёт `E4001` с этим primary, call chain и absolute frame index. Delay получает `RuntimeCapability::Delay`, один audio register, один state slot и call-specific `delay_buffer_frames = frames`; fixed logical state дополнительно содержит cursor. Buffer bytes отдельно вычисляются checked как `frames × size_of::<f32>()`.

### Delay-memory budget

`RenderConfig` и `VmConfig` получают:

```text
max_delay_buffer_bytes: usize = 67_108_864    # 64 MiB
```

Budget ограничивает сумму `frames × 4` всех delay lines графа/bytecode и не претендует на учёт общего Rust enum/Vec overhead. Ноль разрешён и запрещает любой delay. Превышение при compile/run — source diagnostic `E4004` с primary seconds expression первого delay, который превышает оставшийся budget в canonical declaration/lowering order, и call chain. Как и protective `max_output_seconds`, этот budget не применяется командой `check`; intrinsic seconds/frame validation при этом выполняется.

VM creation повторно проверяет total bytes для ручного/повреждённого bytecode до выделения delay buffers и возвращает typed creation error. Budget не clamp’ит frames и не меняет звук. Нового CLI flag в этом этапе нет.

### Feedback syntax и scope

```ebnf
feedback_expr = "feedback", "(", identifier, ",", expr, ")", block_expr ;
primary_expr  = ... | feedback_expr ;
```

Пример:

```linen
let out = feedback(previous, 0) {
  input + previous * 0.5
};
```

Initial expression обязан иметь тип `Float` и проходит общие checked `f64`/checked `f32` conversion правила; `E2104`/`E2105` сохраняются. Sig initial не допускается. Body ожидает `Sig`, поэтому Float body поднимается по общему правилу. Self-name имеет тип `Sig`, виден только в body и получает собственный `BindingId`; оно невидимо в initial и вне конструкции. Binder и locals непосредственно body образуют один scope, повторное имя запрещено, shadowing внешнего имени разрешено. Nested blocks сохраняют прежние scope rules.

### Feedback transition

Для feedback с initial `i` и body `f(previous)`:

```text
state = i before first frame

frame:
    previous = state
    current = f(previous)
    if current is NaN/Inf:
        E4001; state не меняется
    else:
        state = current
        output = current
```

Следовательно `previous[n] = initial` при `n = 0` и `previous[n] = current[n − 1]` при `n > 0`. Feedback сам является явным примитивом с задержкой ровно один frame; дополнительный `delay` требуется только для более длинной истории. Мгновенный self-cycle выразить нельзя. Неиспользованный self-name разрешён и не меняет read/write protocol.

IR получает paired `FeedbackRead`/`FeedbackWrite` operations. Read не ссылается на текущий body и создаётся до него; write ссылается на read-state identity и вычисленный body, возвращает текущий body и входит в обычный evaluation order. Пара получает один state slot и один `f32` state. Codegen переводит pair в две instructions с общим `StateId`; verifier требует ровно один read и один write в правильном порядке для каждого feedback state. Существующее правило строго предшествующих inputs сохраняется, поэтому повреждённые мгновенные циклы отклоняются.

Read origin — полный feedback expression, write origin — итоговое body expression. Nonfinite body даёт `E4001` с body primary и inner-to-outer calls. Каждый feedback expression и каждое function-body инстанцирование получают fresh state; shared feedback binding сохраняет одну пару. `reset()` восстанавливает checked initial `f32`. Capability — `Delay`; buffers и steady-state allocations отсутствуют.

## Последствия

- Любой source-level feedback цикл содержит доказуемую односемпловую задержку; topological sorting и dynamic graph не нужны.
- Delay memory статически вычислима и ограничена до VM allocation. Sample-rate quantization является явной семантикой, а block size не влияет на frames.
- Nonfinite input/body нельзя записать в историю; ошибка не продвигает cursor/state.
- Сознательный compatibility break ограничен function declarations с именем нового builtin `delay` (`E2000`); value binding `delay` остаётся допустимым. Ранее reserved `feedback` получает grammar, другие reserved words не меняются.
- Dynamic/fractional delay, interpolation, configurable initial delay contents, duration literals вне render и произвольные instantaneous cycles не реализуются.

## Проверка

- Delay seconds: обычные values, half-rounding, zero/negative/`-0`/rounded-to-zero, NaN/Inf, overflow, per-call concrete values и exact diagnostics.
- Delay impulse/step response при frames `1/2/3` и большем значении; sample-rate quantization, initial zeros, reset, variable partitions и nonfinite input без state/cursor update.
- Exact per-node и total budget: zero/exact/over, arithmetic overflow, canonical first exceeding delay, VM creation без partial buffers.
- Feedback recurrence с explicit initial, `0`, отрицательным initial, body lift, nested/local scopes, fresh/sharing и reset.
- Read/write pairing/order corruption, missing/duplicate/unmatched states, мгновенные forward/cyclic inputs и origin validation.
- Independent reference, generated differential/properties, block sizes `1/3/64/128/256`, debug stripping и allocation-free render/reset.
