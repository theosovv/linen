# 0051. Source notes, position automation, trigger APIs и reset

- Статус: принят; production 8C.2 завершён, реализация notes/automation/reset не начата и назначена 8C.6–8C.7.
- Дата: 2026-12-18.
- Связанные документы: `SPEC.md` 0.32.0 §4.10, §4.11, §7.12, §9 (8C); ADR 0018, 0041, 0045–0050.

## Контекст

Одного Bool gate недостаточно для simultaneous Off→On, а persistent note latch и automation требуют точных transient/persistent fields. ADR 0046 выбрал one-active-note и source reset, но начальное idle state, NoteId exhaustion и sample boundaries нуждались в уточнении.

## Варианты

1. MIDI note numbers и Kernel note reducer. Связывает Core с tuning/musical semantics и дублирует algorithms в native. Отклонено.
2. Bool-only retrigger и zero-level reset. Теряет Off→On и добавляет audible discontinuity. Отклонено.
3. Incremental automation rate. Накапливает rounding и сдвигает target boundary. Отклонено.
4. Frequency/velocity source events, explicit idle frequency, final gate+trigger и position-based ramps. Выбрано.

## Решение

### Notes и монофонический latch

```text
NoteId = { value: U64 }
NoteEvent =
  | NoteOn  { note_id: NoteId, frequency_hz: Sig, velocity: Sig }
  | NoteOff { note_id: NoteId }
  | NoteReset

MonoState = {
  active_note: Option<NoteId>,
  frequency_hz: Sig,
  velocity: Sig,
  gate: Bool,
  trigger: Bool,
}

mono_idle(frequency_hz: Sig): MonoState
```

`mono_idle` не имеет активной ноты, velocity `+0`, gate/trigger `false` и сохраняет явную frequency для последующего Release tail/free-running graph. При использовании как persistent initial frequency обязана быть graph-construction static. Latch проверяет saved frequency finite `> 0` и velocity finite `[0,1]` на каждом frame; invalid initial/domain получает source `E4001` до reducer commit. Static nonfinite lift сохраняет прежний compile-time diagnostic.

Persistent latch хранит только active NoteId и последние frequency/velocity. На входе каждого batch transient `started=false`; returned gate/trigger вычисляются после всех occurrences и не переносятся как trigger в следующий frame.

- NoteOn проверяет frequency/velocity до mutation, заменяет active note, сохраняет values и устанавливает `started=true`. Повторный NoteId начинает новый lifecycle.
- Matching NoteOff очищает active/started и сохраняет frequency/velocity. Mismatched NoteOff не меняет результат предыдущих operations.
- NoteReset очищает active/started и сохраняет frequency/velocity.
- `gate = active_note.is_some()` после batch; `trigger = gate && started`.
- Off→On даёт true/true, On→Off — false/false, chord выбирает последний NoteOn, все occurrences остаются в EventTrace.

Ошибка любого occurrence восстанавливает latch к pre-frame state через общий event/control rollback. Sequencer выдаёт NoteId начиная с 1 монотонно без reuse; cursor допускает MAX и на следующей попытке возвращает source `E4001` через checked source operation. Engine/source reset восстанавливает next NoteId к 1. NoteId отделён от EventId.

### Trigger DSP

```text
phase_with_reset(reset: Bool, frequency: Sig): Sig64
adsr_with_trigger(gate, trigger, attack, decay, sustain, release): Sig
pm_sine_with_trigger(trigger, frequency, index, modulation): Sig
```

`phase_with_reset` сначала проверяет finite frequency. При reset current phase равен 0 и возвращается на этом frame; next phase вычисляется обычным `(current + frequency / sample_rate) mod 1`. Ошибка оставляет phase unchanged.

`adsr_with_trigger` сохраняет validation, snapshots и position-based recurrence ADR 0041. Attack начинается, если `gate && (trigger || !previous_gate)`; falling edge остаётся `!gate && previous_gate`. Explicit trigger повторяет полный Attack с captured current level даже при held gate. `gate=false` запрещает trigger Attack и даёт обычный Release. Trigger на каждом high frame означает retrigger на каждом таком frame.

`pm_sine_with_trigger` выполняет checks в порядке frequency/index/modulation до phase reset/output/update. Event-driven two-operator pair подаёт один trigger в modulator `phase_with_reset` и carrier PM, поэтому successful retrigger начинает обе phases с нуля. Существующие `phase`, `adsr`, `pm_sine` эквивалентны variants с false reset/trigger и сохраняют samples/diagnostics.

### ParameterBank и ramps

```text
ParameterId = { value: U64 }
ParameterEvent =
  | Set            { parameter: ParameterId, value: Sig64 }
  | LinearTo       { parameter: ParameterId, target: Sig64, duration: U64 }
  | ParameterReset { parameter: ParameterId }
```

Bank использует deterministic linear lookup в bounded Store. Unknown ID и nonfinite current/target/value получают `E4001` до mutation соответствующего entry; более поздняя ошибка откатывает ранние same-frame operations через frame checkpoint.

Каждый ramp хранит captured `start`, `target`, integer `position` и `duration`. Operations одного frame выполняются в event order до output/advance:

- Set фиксирует value и отменяет ramp.
- LinearTo duration 0 эквивалентен Set(target).
- LinearTo duration > 0 сохраняет current value как start, position 0 и target; entry frame возвращает start.
- ParameterReset отменяет ramp и выполняет ordinary Set(declared initial).

После output successful frame active ramp advance вычисляет next value по `start + (target - start) × (position / duration)` без repeated accumulation. Target достигается ровно через `duration` frames после entry и затем ramp inactive. Новый event того же parameter использует value после предыдущих operations этого frame; второй ramp на entry frame первого начинается от того же current value, потому что advance ещё не выполнялся.

### Source score/pattern и reset

Static score использует absolute `Seq<Timed<T>, N>` и регистрируется один раз по explicit started/registration state, а не на каждом frame. Loop pattern хранит relative offsets внутри period и материализует каждую iteration с absolute `iteration_start + offset`; offsets меньше period, empty pattern не создаёт events. One-shot регистрируется один раз. Repeat реализуется source scheduling следующих single events и подчиняется той же capacity/policy model.

Каждый sequencer владеет отдельным scheduler и bounded Store. Source reset в verified effect order:

1. Вызывает `clear` только собственного scheduler и возвращает count.
2. Сохраняет current/dispatched history и передаёт NoteReset/ParameterReset controls.
3. Возвращает pattern positions, iteration/registration state и next NoteId к initial.
4. Оставляет sequencer stopped до explicit restart с новым absolute start.

NoteReset даёт ordinary gate=false/Release; ParameterReset восстанавливает initial values. Source reset не откатывает committed audio/trace и не обнуляет DSP phase.

Engine reset независимо восстанавливает audio, event queues, Stores, cursors, report/trace, patterns, note/automation state и registration к fresh initial. После reset и явной повторной подаче external inputs audio, IDs, traces, pending state и diagnostics совпадают с fresh Engine.

## Последствия

- Musical algorithms остаются читаемыми source functions без MIDI/tuning в Kernel.
- Trigger является transient batch result и не повторяется сам на каждом held-gate frame.
- Explicit idle frequency сохраняет валидный Release tail без скрытого default note.
- Position-based automation и first-touch rollback дают точные same-frame и failed-frame vectors.
- Конкретный дополнительный pattern helper API может расширяться в 8C.7 без изменения этих lifecycle rules.

## Проверка

- Off→On, On→Off, mismatched Off, repeated NoteId, chord и NoteReset с exact gate/trigger/frequency/velocity.
- Invalid initial/NoteOn values и NoteId MAX/exhaustion/reset.
- Phase/ADSR/PM trigger boundaries, held trigger, checks-before-state и free-running equivalence.
- Set/zero/positive LinearTo, target boundary, interruption, same-frame second ramp, reset и unknown-ID rollback.
- Score/one-shot/loop, cancel pending, dedicated source reset и Engine reset == fresh после replay.
