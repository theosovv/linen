# 0055. Source pattern sequencer, typed playback controls и reset streams

- Статус: принят и реализован в production 8C.7.
- Дата: 2026-12-21.
- Связанные документы: `SPEC.md` 0.38.0 §4.11, §7.12, §9 (8C), §10; ADR 0046–0054; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §11, §14–16.

## Контекст

Production 8C.2–8C.6 предоставляет bounded sequences/Stores, inline-only function parameters, current/future events, scheduler operations, generic transforms, notes, automation и source repeat. Для 8C.7 нужен canonical source API, который регистрирует absolute scores и relative loop patterns один раз, поддерживает independent lanes, rests, cancellation, deterministic NoteId и source reset без musical primitives в Kernel.

ADR 0051 фиксирует lifecycle, но не конкретные helper signatures и способ передачи NoteReset/ParameterReset. Static Store initial не может захватывать runtime start, а eager `select_value` не может скрывать effects или подавлять wrapping `U64` overflow. Поэтому playback state и checked transitions должны использовать selected-arm runtime match и persistent bounded Stores.

## Варианты

1. **Native sequencer builtin.** Дублирует source algorithms и помещает musical patterns в Kernel. Отклонено.
2. **Общий scheduler для всех sequencers.** Делает `clear`/`Reset` разрушительным для чужих lanes. Отклонено.
3. **Только same-frame `emit`.** Не поддерживает future score, cancellation и bounded pending lifecycle. Отклонено.
4. **Runtime closures и unbounded pattern history.** Нарушает мономорфный executable и preallocation contracts. Отклонено.
5. **Bool reset с eager conditional effects.** Не может исполнить clear/reset только на выбранной ветке и плохо выражает restart/cancel ordering. Отклонено.
6. **Typed command stream, отдельный scheduler и bounded Store на вызов.** Сохраняет explicit effect order, source-only implementation и независимые instances. Выбрано.
7. **Только generic `Timed<T>` patterns с ручными NoteId.** Оставляет rests/cursor lifecycle каждому пользователю и не доказывает deterministic NoteId contract. Отклонено; добавлен специализированный note-step wrapper поверх общего playback.

## Решение

### Canonical module и surface API

Добавляется `stdlib/sequencers.ln` с explicit imports `events.ln`, `notes.ln` и `automation.ln`. Prelude, automatic imports и новые Kernel builtins не добавляются.

```text
PatternMode =
  | OneShot
  | Loop { period: U64 }

SequencerControl =
  | Cancel
  | Reset
  | Restart { start: U64 }

NoteStep =
  | Rest
  | Note { frequency_hz: Sig, velocity: Sig, duration: U64 }

schedule_score<T, N, P>(Scheduler<T, N>, Seq<Timed<T>, P>): Events<T, N>
play<T, N, C, P>(Scheduler<T, N>, Events<SequencerControl, C>, start: U64,
                 PatternMode, Seq<Timed<T>, P>): Events<T, N>
play_notes<N, C, P>(Scheduler<NoteEvent, N>, Events<SequencerControl, C>, start: U64,
                    PatternMode, Seq<Timed<NoteStep>, P>): Events<NoteEvent, N>
note_resets<C, N>(Events<SequencerControl, C>, Events<NoteEvent, N>): Events<NoteEvent, N>
parameter_resets<C, P, N>(Events<SequencerControl, C>, Seq<ParameterState, P>,
                          Events<ParameterEvent, N>): Events<ParameterEvent, N>
transpose<N, M>(Events<NoteEvent, N>, Events<NoteEvent, M>, ratio: Sig): Events<NoteEvent, M>
```

`schedule_score` регистрирует absolute `Timed.at` один раз при первом evaluation. `play` первоначально armed на declared `start`; controlled one-shot также использует absolute positions, а `start` задаёт registration frame. Loop offsets относительны к iteration start и обязаны быть меньше положительного period. Empty pattern регистрирует/advance-ит state без events. Existing `events.repeat` остаётся canonical single-event repeat и компонуется с lanes.

### Playback и команды

Каждый вызов `play`/`play_notes` владеет persistent playback Store и использует переданный dedicated scheduler. Отдельный `feedback(previous: U64, 0) { previous + 1 } - 1` clock сохраняет zero-based absolute frame и не сбрасывается source reset. One-shot после registration завершён; loop хранит next iteration.

Commands обрабатываются в stream order до registration текущего frame:

- `Cancel`: `clear` только собственного scheduler и переход в stopped; current/dispatched history, note latch и automation не сбрасываются. Продолжение требует `Restart`.
- `Reset`: тот же dedicated `clear`, stopped и сброс registration/iteration/next NoteId к initial. Сам по себе generic playback не знает musical controls.
- `Restart { start }`: checked `start >= current frame`, dedicated `clear`, вооружение pattern с нового absolute start и next NoteId=1. Restart не создаёт NoteReset/ParameterReset; для них используется предшествующий `Reset`.

Past restart, zero loop period, offset вне period и wrapping `iteration + offset`, `iteration + period`, `note_on_at + duration` получают checked source `E4001` до соответствующей mutation. `U64` wrapping arithmetic не используется как скрытый clock/ID contract. Существующие scheduler late/capacity/mutation policies сохраняются.

`note_resets` материализует один NoteReset на каждый Reset. `parameter_resets` материализует ParameterReset для каждого declared parameter в sequence order на каждый Reset. При composition pattern stream передаётся в `events.merge` первым, reset stream — вторым: simultaneous due/current occurrences сохраняются в trace, а reset является последним reducer input и даёт ordinary gate=false/initial automation. Очереди получают derived EventId/per-store sequence по ADR 0054.

### Note steps и transforms

Для каждого `Note` source выделяет per-instance NoteId начиная с 1, затем schedule-ит NoteOn и matching NoteOff с `off_at = on_at + duration`. Zero duration допустим и создаёт ordered On→Off на одном frame. `Rest` не создаёт events. MAX выдаётся один раз; после него cursor помечается exhausted без wrapping, следующая попытка получает source `E4001`. Source Reset/Restart возвращает cursor к 1; Engine reset восстанавливает все Stores и clock к fresh initial.

`transpose` использует canonical `events.map`: NoteId сохраняется, NoteOn frequency умножается на captured ratio, velocity и NoteOff/NoteReset сохраняются. Materialized derived occurrences получают новые EventId/output sequence на том же sample; committed source history не изменяется. Merge двух sequencer outputs использует existing explicit first-then-second priority.

### Execution и resources

Реализация состоит только из Linen source поверх существующих primitives. VM, safe interpreter и Cranelift исполняют один artifact без native algorithm shortcut, runtime closure, heap history или steady-state allocation. Playback/NoteId Stores, scheduler pending/current storage и reset outputs входят в существующие checked event resources и failed-frame rollback. Source Reset сохраняет committed audio/trace и DSP phase; Engine reset повторяет fresh Engine после replay external inputs.

## Последствия

- Generic transport не зависит от notes/automation, а note lifecycle выражается отдельным source wrapper.
- Каждая lane получает предсказуемые ownership, cancellation и reset semantics без глобального event bus.
- Absolute one-shot и relative loop явно различаются; вызовы не требуют tempo/map или musical Kernel support.
- Runtime selected arms и checked additions нужны только в source; новые compiler/runtime operations не разрешаются этим решением.
- Integrated compatibility/performance verdict полного 8C остаётся на 8C.8; 8C.7 имеет собственный fixed `pattern_automation` workload и zero-allocation gate.

## Проверка

- Hand-written empty/single/rest/loop/absolute/future traces, simultaneous NoteOn/Off и independent reference `PatternPlayer`.
- NoteId 1/2/MAX/exhaustion/reset, duration 0, invalid periods/offsets/additions и exact source origins/sample indices.
- Independent note/automation lanes, transpose metadata/time, merge priority, Cancel/Reset только собственного scheduler и Restart после Reset.
- VM/safe/Cranelift, partitions, variable blocks, optimizers, stripping, independent Engines, offline/fake-realtime, trace capacities и reset/fresh parity.
- Canonical note+automation+ADSR/PM fixture с independent audio/trace model, exact/over resources и zero allocations.
- Fixed `pattern_automation` benchmark с documented payload/capacities/density/graph/duration и отдельными compile/create/render measurements.
