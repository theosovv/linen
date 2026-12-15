# 0041. Source linear ADSR с position-based segments и checked predicate

- Статус: принят и реализован; этап 8A завершён 2026-12-15 с полным functional/backend/resource/performance acceptance.
- Дата: 2026-12-14.
- Связанные документы: `SPEC.md` 0.25.0 §4.8.7, §4.11, §5.13, §6.2, §7.12, §9 (8A); ADR 0009, 0019, 0025, 0030, 0037, 0038, 0039 и 0040.

## Контекст

После 7G.6 общие typed values, comparisons/select, `sample_rate`, `Sig64` и atomic record feedback позволяют хранить envelope state без algorithm-specific native builtin. В исходной roadmap-формулировке 8A не были определены публичная сигнатура, кривые, границы samples, изменение параметров, retrigger и invalid-domain behavior.

Пользователь выбрал подготовительный пакет с документами, тестами и scaffold, runtime `Sig`-параметры, линейные переходы с полным временем каждого нового segment, ошибки для invalid значений и snapshot параметров на входе в segment. Основной source algorithm и Kernel implementation выполняются человеком отдельным продолжением этой же 8A задачи.

Накопление `level += (target - start) / duration` может не достичь target после математически ожидаемого числа frames из-за rounding. Такое решение сдвигает boundary samples и усложняет независимые векторы. Нужен position-based recurrence с явным output/update order.

## Варианты

1. **Native ADSR builtin.** Скрывает transitions и curves в каталоге algorithm-specific operations и противоречит принятой source-first границе. Отклонено.
2. **Static `Float` parameters.** Даёт простую compile-time проверку, но исключает runtime controls и не покрывает принятый nonfinite runtime contract. Отклонено.
3. **Incremental level/rate state.** Компактно, но cumulative rounding способен добавить лишний frame перед target. Отклонено.
4. **Source position-based linear ADSR поверх record feedback.** Сохраняет читаемый algorithm, полное время interrupted segments, прямые analytic formulas и atomic state. Выбрано.
5. **ADSR-specific checked domain operation.** Дублирует parameter validation в Kernel и не помогает другим source algorithms. Отклонено.
6. **Общий `ensure(condition: Bool): Bool` вместе с существующими finite checks.** Выражает произвольные checked domains без нового diagnostic code и без algorithm-specific builtin. Выбрано.

## Решение

### Public source API

Canonical module — `stdlib/envelopes.ln`, загружаемый только явным import:

```linen
use "stdlib/envelopes.ln" as envelopes;

let envelope = envelopes.adsr(gate, attack, decay, sustain, release);
```

```text
adsr(
  gate: Bool,
  attack: Sig,
  decay: Sig,
  sustain: Sig,
  release: Sig
): Sig
```

`attack`, `decay` и `release` измеряются в секундах; `sustain` — линейный уровень в `[0,1]`. Gate является per-frame `Bool`, а не MIDI/event object. Offline event sequence и tie-order относятся к 8C, voices — к 8D.

Public numeric boundary использует `Sig = f32`. Проверенные параметры расширяются до `Sig64 = f64`; level, start, target, position и duration вычисляются как `f64`. Финальный output проходит один `narrow` в `f32` и checked finite/output path. Fast-math, reassociation и промежуточное narrowing запрещены.

### Общий checked predicate

Kernel получает:

```text
ensure(condition: Bool): Bool
```

`ensure(true)` возвращает `true`. `ensure(false)` возвращает `E4001` с absolute zero-based frame index и primary полного `ensure` call; active source calls добавляют inner-to-outer secondary origins. Condition вычисляется слева направо ровно один раз. Новый source diagnostic code не добавляется.

`Ensure` является checked operation, а не pure math: он не участвует в CSE/folding и не допускается внутри lazy pure region, поэтому наличие checked operation требует eager fallback. Descriptor требует один predicate result register и не имеет state. Typed IR/bytecode, structural/origin verifiers, reference VM, `FrameKernelIr`, safe interpreter и Cranelift adapter обязаны сохранять одинаковые condition/result types, error instruction/frame, poison/reset и zero steady-state allocations.

`ensure` не заменяет `ensure_finite32`/`ensure_finite64` и не выполняет скрытую numeric validation. Его false condition означает failed checked domain, а не утверждение, что значение обязательно NaN/Inf. Существующий код `E4001` расширяется этим случаем без изменения номера.

### Validation и snapshot

Все четыре numeric parameters проверяются на каждом frame, даже когда текущий segment использует ранее сохранённое значение:

1. `attack`: finite, затем `>= 0`, затем `attack * sample_rate <= 2^53`;
2. `decay`: finite, затем `>= 0`, затем `decay * sample_rate <= 2^53`;
3. `sustain`: finite, затем `>= 0`, затем `<= 1`;
4. `release`: finite, затем `>= 0`, затем `release * sample_rate <= 2^53`.

Проверки имеют source origins соответствующих `ensure_finite32(attack/decay/sustain/release)` и `ensure(...)` expressions в `stdlib/envelopes.ln`. Нарушение возвращает `E4001` до envelope state commit и poison execution до `reset()`. Обычный left-to-right root order определяет первую ошибку между независимыми выражениями.

Верхний предел гарантирует, что integer position и duration остаются точными `f64` до завершения segment. `-0` считается нулём и нормализуется к `+0` при snapshot. Значения, прошедшие проверку, фиксируются:

- `attack` — на входе в Attack;
- `decay` и `sustain` — на входе в Decay, включая мгновенный пропуск Attack;
- `release` — на входе в Release.

Sustain сохраняет target, зафиксированный на входе в Decay, и не читает параметр повторно. Изменения параметров внутри активного segment не меняют его recurrence, но invalid новое значение всё равно вызывает ошибку благодаря проверке каждый frame.

### Gate и lifecycle

Начальное/reset state: `Idle`, previous gate `false`, level `+0`. Rising edge — `gate && !previous_gate`; falling edge — `!gate && previous_gate`. Previous gate обновляется только после успешного frame.

- Rising edge в любом segment начинает Attack с текущего level. Удержание high не создаёт повторных triggers.
- Falling edge в любом активном segment начинает Release с текущего level.
- Release завершается на `+0` и переходит в Idle. Последующий rising после этого является обычным новым trigger.
- Rising, прерывающий Release, не сбрасывает level в ноль. Attack и Release после прерывания занимают полное соответствующее время от captured current level до target.

Одновременные note-off/note-on не представимы одним per-frame Bool и не получают скрытый tie-order в 8A.

### Position-based recurrence

Каждый ненулевой moving segment хранит captured `start`, `target`, `duration = seconds × sample_rate` и integer `position`, начинающийся с нуля. Для position `k` до достижения target level вычисляется заново в указанном порядке операций:

```text
level(k) = start + (target - start) * (k / duration)
```

Targets: Attack `1`, Decay captured `sustain`, Release `+0`. Level не накапливается через repeated addition.

На каждом frame сначала обрабатывается gate edge и вход в segment. Мгновенные переходы выполняются до output в конечном порядке:

- `seconds == 0` или `start == target` немедленно завершает Attack/Decay/Release;
- Attack переходит в Decay, Decay — в Sustain, Release — в Idle;
- разрешён cascade `Attack → Decay → Sustain` либо `* → Release → Idle` в том же frame;
- Sustain и Idle мгновенных переходов по времени не имеют.

После разрешения мгновенных переходов output равен текущему level. Для активного moving segment затем вычисляется `next_position = position + 1`:

- если `next_position >= duration`, next level равен target, position/duration сбрасываются для входа в следующий segment на следующем frame;
- иначе next level вычисляется по формуле выше с `next_position`, а segment продолжается.

Поэтому при `duration > 0` и `start != target` начальный level наблюдается на entry frame, а target — через `N = ceil(duration)` frames после него. Следующий segment входит на этом boundary frame; если он нулевой, его собственный target может заменить output того же frame. Это сознательный sample-order contract.

Пример при sample rate 8192 Hz, gate period 4096 frames, high первые 1024 frames, `attack = 0.03125`, `decay = 0.0625`, `sustain = 0.5`, `release = 0.03125`:

```text
frame 0     Attack output 0
frame 1     1/256
frame 256   Decay output 1
frame 512   0.75
frame 768   Sustain output 0.5
frame 1024  Release output 0.5
frame 1280  Idle output 0
frame 4096  повторный Attack output 0
```

### Source state и execution

ADSR использует один fresh record-feedback group на вызов. Logical state содержит segment, previous gate, level и position-based segment fields. Segment/previous gate можно хранить как checked `U64` tags; runtime variants/ADT и dynamic allocation не требуются. Shared binding сохраняет state, separate calls и Engines получают независимый state, reset восстанавливает initial values без allocations.

Все validation checks находятся до group commit. Output/final `narrow` и next floating fields проверяются до atomic commit; failed frame оставляет весь envelope state unchanged. После любой runtime ошибки действует существующий poison/reset contract. Block partitioning, `OptimizationLevel::None`/`Baseline`, debug stripping, offline/fake realtime и supported Cranelift execution не меняют samples, PCM, первый diagnostic или resource bounds.

## Последствия

- Конкретные transitions и linear curves остаются читаемыми в source stdlib; native ADSR и `BuiltinId::ADSR` не появляются.
- Один общий `Ensure` расширяет Kernel и оба execution paths, поэтому verifier/backend parity является обязательной частью 8A.
- Position/state fields увеличивают typed register/state footprint каждого ADSR instance. Они подчиняются существующему checked VM budget и измеряются, а не скрываются в host memory.
- Snapshot упрощает прерывания и аналитические векторы, но параметр Sustain не является live control внутри уже начатого Decay/Sustain lifecycle.
- Подготовительный scaffold зафиксировал контракт и независимые проверки. Последующие slices реализовали `Ensure`, source `adsr`, scalar refactor и named static `U64` initial. Полный root/adapter corpus и scoped same-source performance gate зелёные; 8B разблокирована по отдельной задаче.

## Проверка

- Независимая state machine в `test-support/reference` вычисляет samples без вызова production ADSR/`ensure`.
- Явные one-note vectors покрывают Attack/Decay/Sustain/Release boundaries и повторный trigger после release; fractional duration доказывает `ceil(duration)` и отсутствие cumulative-rate drift.
- Gate sequences прерывают Attack, Decay и Release; retrigger сохраняет current level и получает полное время нового segment.
- Отдельно проверяются zero Attack/Decay/Release, equal start/target, signed zero, initial high gate и повторный reset.
- Для каждого параметра проверяются NaN, `+Inf`, negative/domain/over-limit и exact frame/SourceId/primary/secondary spans. Дополнительный case доказывает ошибку на неиспользуемом snapshot и порядок первой ошибки.
- `ensure` получает positive/false-condition, malformed IR/bytecode, poison/reset, optimizer/debug/backend parity и zero-allocation checks.
- ADSR проходит blocks `1/3/64/128/256`, variable partitions, fresh/shared/two Engines, offline/fake-device/CLI WAV, resources и separate compile/create/steady-state allocation acceptance.
- Полный root/adapter debug/release/static/doctest/rustdoc corpus обязателен; performance evidence и ограничения фиксируются по ADR 0037 без объявления synthetic ADSR benchmark доказательством FM/polyphony readiness.
