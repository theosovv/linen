# Подэтап 8C.7 — Source pattern+automation sequencer

- Статус: **завершён 2026-12-21**; следующий production подэтап — **8C.8** по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.38.0 §4.11, §7.12, §9 (8C), §10; ADR 0046–0055; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §11, §14–16.
- Входное состояние: production 8C.6 завершён; generics, bounded values/CFG, current events, full scheduler, canonical events/notes/automation, source repeat и trigger APIs работают на VM/safe/Cranelift.
- Основной acceptance report: [`stage-08c7-source-sequencer.md`](../stages/stage-08c7-source-sequencer.md).

## Задача

1. Добавить canonical `stdlib/sequencers.ln`: absolute score registration, controlled one-shot/loop patterns, typed Cancel/Reset/Restart, empty patterns и dedicated scheduler ownership.
2. Реализовать `NoteStep` с Rest и duration-based NoteOn/NoteOff, per-instance monotonically increasing NoteId и checked cursor/position arithmetic.
3. Добавить note/automation reset streams, transpose поверх canonical map и composition через existing merge/source repeat.
4. Зарегистрировать embedded stdlib module в CLI и in-memory test providers.
5. Добавить independent fixed/generated acceptance для exact traces/audio, cancellation/reset/restart, diagnostics, resources, partitions/backends и allocations.
6. Зафиксировать и выполнить `pattern_automation` workload без Rust production pattern/native algorithm shortcuts.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `stdlib/**`;
- `src/main.rs` — только регистрация embedded canonical stdlib;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `backends/frame-kernel-cranelift/tests/**`;
- `backends/frame-kernel-cranelift/benches/backend.rs` — расширение подтверждено пользователем при финальной сверке;
- `benches/**`;
- `docs/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Production compiler/VM/safe interpreter, adapter production, Cargo manifests/lockfiles, dependencies, toolchain, CI и публичные CLI-контракты не меняются. Если source-only implementation требует общего compiler/runtime corrective, работа останавливается для отдельного расширения allowlist.

## Нецели

- Integrated hardening/performance verdict полного 8C и разблокировка 8D — 8C.8.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, bars/beats/PPQN, GUI и полный DSP-frame rollback.
- Runtime closures/generic values, unbounded queues/history, musical builtins в Kernel, native дубли stdlib algorithms и скрытые fallbacks.
- Random/generative algorithms, scene launching, arrangement, dependencies, toolchain и новые CLI commands.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Absolute score/one-shot | Sample 0/future registration, один registration, exact due trace | `test-support/reference/event/sequencer.rs` и hand-written positions |
| Loop/empty/rest | Positive period, offsets, iterations, empty advancement, no fake NoteOn | Naive pattern expansion и explicit traces |
| Notes/NoteId | Rest, zero/positive duration, ordered Off, IDs 1/2/MAX/exhaustion/reset | Independent `NoteIdCursor` и hand-written note events |
| Lanes/reset controls | Note+automation, reset после current, ramp/latch reset, derived IDs/order | Independent mono latch и position-based ParameterBank |
| Cancel/Reset/Restart | Только собственный scheduler, stopped, new absolute start, NoteId reset | Independent `PatternPlayer` и two-scheduler checkpoints |
| Transpose/merge/repeat | Frequency ratio, unchanged NoteId/time, derived EventId, source priority | Explicit mapped batches и source-order sequences |
| Execution/resources | VM/safe/Cranelift, partitions, optimizers, stripping, two Engines, offline/fake realtime, exact/over memory, zero allocations | Cross-backend samples/traces/diagnostics и checked formulas |

Expected не вычисляется production stdlib. Diagnostics проверяют код, `SourceId`, primary byte span, secondary origins и absolute sample. Audio сравнивается с independent ADSR/PM/automation recurrence; canonical traces записываются явно.

## Критерии приёмки

- [x] Empty/nonempty, one-shot/loop, rests, independent lanes, transpose/merge/repeat являются canonical Linen source.
- [x] NoteId monotonic/exhaustion/reset и checked pattern/time arithmetic имеют exact vectors/diagnostics.
- [x] Cancel/Reset очищает только собственный scheduler; Reset выдаёт note/automation controls; Restart обязателен для новой серии.
- [x] Canonical и дополнительные §14.6 fixtures имеют exact traces и independent audio expectations.
- [x] VM/safe/Cranelift, partitions, optimizers, stripping, independent Engines и offline/fake-realtime зелёные.
- [x] Exact/over resources, `pattern_automation` и zero steady-state allocations проверены с задокументированным scope evidence.
- [x] Существующие tests не удалены, не ослаблены и не пропущены; failed/ignored tests отсутствуют.
- [x] Документация и current state соответствуют фактически проверенному поведению; commit-bound verdict не выдаётся за working-tree measurements.

## Зафиксированный `pattern_automation` workload

Все modes используют 48 kHz, block 128, duration 200 ms (9600 frames), trace capacity 128 и одинаковый canonical Linen graph. Compile/JIT/create и steady-state render измеряются отдельно; batch 1 по ADR 0044.

- Note lane: `Scheduler<NoteEvent, 8>`, `Seq<Timed<NoteStep>, 4>`: Note(440 Hz, 0.8, 2400) при offset 0, Rest при 1200, Note(660 Hz, 0.7, 2400) при 2400, Rest при 3600; loop period 4800. До 4 pending и 2 current occurrences на iteration, NoteId монотонен.
- Automation lane: `Scheduler<ParameterEvent, 4>`, `Seq<Timed<ParameterEvent>, 2>`: Set(cutoff, 1000) при offset 0 и LinearTo(cutoff, 3000, 2400) при offset 2400; loop period 4800. Один `ParameterState` с Sig64 fields, до 2 pending и 1 current occurrence на iteration.
- Repeat lane: `Scheduler<Sig, 1>`, `events.repeat` с period 4800 и payload 0.25; до 1 pending/current occurrence на active frame.
- Graph: note latch + one-parameter position ramp + `adsr_with_trigger` + `pm_sine_with_trigger`; repeated Sig складывается с modulation index, output ограничен через `state.velocity * 0.15`. ADSR использует attack 0.005, decay 0.01, sustain 0.6 и release 0.02 для слышимых transitions без full-scale samples. Без внешнего input; committed trace включает обе scheduler lanes и repeat.
- Timing: 5 warmup + 31 measured series; block p50/MAD/p99 и offline 200 ms публикуются с host/toolchain/profile/HEAD/working-tree status. Required supported Engine absolute budgets и A/A оцениваются по фактически запущенному harness; integrated same-source verdict остаётся на 8C.8.

## Обязательные команды

Focused suites и финальный corpus:

```bash
cargo test --test sequencers --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test sequencers --locked
cargo test --test stdlib_algorithms --test scheduler --test current_events --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
cargo test --test allocations --locked -- --test-threads=1
git diff --check
```

Scoped benchmark без manifest changes:

```bash
LINEN_BACKEND_BENCH=1 LINEN_BACKEND_BENCH_FILTER=pattern_automation cargo bench --manifest-path backends/frame-kernel-cranelift/Cargo.toml --bench backend --locked
```

## Отчёт об исполнении

Фактические результаты, independent oracles, исправленные дефекты и performance diagnostics задокументированы в [`stage-08c7-source-sequencer.md`](../stages/stage-08c7-source-sequencer.md): root debug/release по **783/783**, adapter debug/release по **63/63**, 0 failed/ignored; serial allocations **21/21**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Working-tree `pattern_automation` проходит required supported Engine AA/absolute gates; direct compiled Baseline A/A offline 5.085% и safe absolute failures записаны как diagnostics, commit-bound integrated verdict остаётся на 8C.8.
