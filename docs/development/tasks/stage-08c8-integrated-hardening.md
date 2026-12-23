# Подэтап 8C.8 — Integrated hardening

- Статус: **в работе**; входной implementation commit — `ba7396ef86a5aaff4c6f9ae60a6dd5614a3e3093`.
- Источники: `SPEC.md` 0.38.0 §4.11, §7.12, §9 (8C), §10.2; ADR 0037, 0043–0055; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §15–16, §20–21.
- Входное состояние: 8C.1–8C.7 завершены; typed events, scheduler/policies, canonical stdlib и source sequencer работают на VM/safe/Cranelift.
- Основной acceptance report: `docs/development/stages/stage-08c8-integrated-hardening.md` создаётся по фактическим результатам.

## Задача

1. Добавить end-to-end `event_audio_stress`: typed events/scheduler, source notes/automation/repeat, trigger ADSR/PM, RBJ и one-pole lowpass, static delay.
2. Проверить audio, EventTrace и diagnostics на VM/safe/Cranelift, partitions, variable/empty blocks, `None`/`Baseline`, stripping, reset/fresh/two Engines, trace on/off/capacities и offline/fake-realtime/CLI.
3. Добавить exact/over resource и zero steady-state allocation regressions для integrated graph.
4. Перенести зафиксированные 8C event workloads в постоянный release benchmark и выполнить required A/A, absolute, offline и same-source gates на implementation commit.
5. Завершить полный root/adapter debug/release/static/doc corpus, обновить execution/stdlib/development docs и только после всех gates разблокировать 8D.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`;
- `backends/frame-kernel-cranelift/tests/**`;
- `backends/frame-kernel-cranelift/benches/backend.rs`;
- `docs/**`, `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Production compiler/VM/safe interpreter, `src/**`, `stdlib/**`, adapter production, Cargo manifests/lockfiles, dependencies, toolchain и CI не меняются. Подтверждённый production-дефект требует отдельного расширения allowlist. После failing `scheduler_dense` measurements пользователь отдельно разрешил `src/event.rs` для bulk due-prefix corrective по ADR 0056, затем `backends/frame-kernel-cranelift/src/compiler.rs` и `backends/frame-kernel-cranelift/src/helpers.rs` для JIT event-loop stack snapshots по ADR 0057; остальные production файлы остаются запрещёнными. Пользователь разрешил локальные commits для implementation и commit-bound acceptance evidence.

## Review hardening scope и allowlist (подтверждён пользователем 2026-12-22)

После read-only ревью ветки пользователь явно поручил исправить найденные дефекты и довести 8C до закрытия по `SPEC.md` 0.39.0 и ADR 0058, подтвердив четыре решения: полный corrective allowlist с перекрытием дефолта `SPEC.md` §8.1 (агенту разрешено править type checker/IR/VM/stdlib), capacity после Late/OutOfOrder Clamp, запись обеих применённых policy counters при Clamp→Drop, локальные коммиты в `stage-8C` с bump `SPEC.md` 0.39.0 и закрытием 8C только при фактически пройденных DoD (без push/PR).

Дополнительный разрешённый allowlist этой фазы (объединён с базовым allowlist выше):

- `src/sema/**`, `src/ir/**`, `src/bytecode/**`, `src/kernel/**`, `src/vm/**`, `src/event.rs`, `src/engine.rs`, `src/realtime.rs`, `src/render/**`, `src/main.rs`;
- `src/api.rs` — только 2-строчная замена вызовов `ir::lower`/`ir::lower_modules` на `pub(crate)` checked варианты (`ir::lower_checked`/`ir::lower_modules_checked`), чтобы оба compile pipeline возвращали `E2308` `Diagnostic` вместо `BytecodeVerifyError`/panic при overflow (public сигнатуры `api` не меняются);
- `stdlib/automation.ln`, `stdlib/notes.ln`;
- `backends/frame-kernel-cranelift/src/**` (только если потребуется для verifier/error mapping, без изменения defaults/ABI);
- `backends/frame-kernel-cranelift/benches/backend.rs` — только для точной identity/verdict metadata, если потребуется; фиксированные workload thresholds/batch не меняются;
- ранее разрешённые `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`, `backends/frame-kernel-cranelift/tests/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`, `docs/**` (новый ADR 0058, обновление 8C.8 task/report и current-state доков; исторические отчёты 8C.1–8C.7 не переписываются).

Разрешены точечные обновления захардкоженных ожиданий ресурсных тестов (`tests/bounded_cfg.rs`) только с пересчётом через независимый `layout::event_loop_bytes`, а также обновление `model.rs` и явно описанных expected-векторов host policy/loop resources под согласованный контракт ADR 0058 — без удаления, ослабления или `#[ignore]` тестов. Существующие public сигнатуры и CLI flags не меняются; аддитивно разрешены только `RealtimeCallback::event_trace`/`event_report`. Локальные коммиты: сначала implementation commit, затем doc-only acceptance commit после clean commit-bound прогонов (без push).

## Нецели

- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, bars/beats/PPQN, GUI и полный DSP-frame rollback.
- Runtime closures/generic values, unbounded queues/history, musical builtins в Kernel, native дубли stdlib algorithms и скрытые fallbacks.
- Новые language/runtime contracts, dependencies, toolchain, CLI commands, execution defaults и 8D implementation.

Новых архитектурных решений задача не требует; существующие ADR 0037 и 0046–0055 достаточны.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Integrated audio | Note/automation/repeat transitions, ADSR/PM, RBJ/one-pole/delay, PCM и bounded output | `test-support/reference/event/audio.rs`: independent mono/automation/envelope/PM/filter/delay recurrences |
| Trace/execution | Exact event frames и NoteOn sequence; VM/safe/Cranelift/partition/reset/backend parity | Hand-written positions и NoteId/frequency/velocity vectors |
| Diagnostics | Late checked source error после host control, код/SourceId/span/sample и rollback/reset | Existing checked source contract и explicit failing input |
| Resources | Exact/over event, delay и VM memory limits | Compiled checked requirements и existing error variants |
| Allocations | VM/safe/Cranelift/Engine render и reset после warm-up | Thread-isolated allocation counters |
| Performance | Все семь 8C workloads, оба optimizers и все execution paths | Фиксированные source graphs, A/A и absolute/same-source gates ADR 0037 |

Expected не вычисляется production stdlib или execution backend. Audio сравнивается bitwise; PCM получается независимым quantize expected samples. Diagnostics проверяют код, `SourceId`, primary byte span и absolute sample.

## Зафиксированный `event_audio_stress`

Все modes используют 48 kHz, block 128, duration 200 ms (9600 frames), trace capacity 256, batch 1, 5 warmup + 31 measured series, stress 256 warmup + 4096 blocks. Compile/lower/JIT/create измеряются отдельно.

- Control: один `event input control: Events<SequencerControl, 1>` без occurrences в canonical timing run.
- Note lane: `Scheduler<NoteEvent, 8>`, `Seq<Timed<NoteStep>, 4>`, loop period 9600: Note(440 Hz, 0.8, 4800) при 0, Rest при 2400, Note(660 Hz, 0.7, 4800) при 4800, Rest при 7200. До 4 pending note mutations на iteration; NoteOn/NoteOff дают до 2 current occurrences на transition.
- Automation lane: `Scheduler<ParameterEvent, 4>`, `Seq<Timed<ParameterEvent>, 2>`: Set(cutoff, 1000) при 0 и LinearTo(cutoff, 3000, 4800) при 4800; period 9600.
- Repeat lane: `Scheduler<Sig, 1>`, payload 0.25 и period 9600. На iteration регистрируются 4 note + 2 automation + 1 repeat schedule operations; максимум 4 canonical current occurrences на frame при совпадении lanes.
- DSP: mono latch + one-parameter position ramp + ADSR(0.005/0.02/0.6/0.05) + `pm_sine_with_trigger(trigger, frequency, envelope + repeat, 0.25)`, gain `velocity * 0.15`; затем RBJ lowpass с automated cutoff/Q 0.707, one-pole lowpass 6000 Hz и `delay(..., 0.001)` = 48 frames; output `dry + delayed * 0.25`.
- Functional matrix читает первые 4801 frames (две ноты и начало ramp второй lane), включая 6 committed canonical occurrences и delay history. Timing/CLI используют все 9600 frames.

Ранее зафиксированные `event_idle`, `event_burst`, `event_policies`, `scheduler_dense`, `scheduler_mutations` сохраняют payload/capacities/density из task 8C.4/8C.5; `pattern_automation` сохраняет graph task 8C.7. После пользовательской PCM-проверки простые workloads дополнены canonical source четырёхнотными мелодиями с ADSR и bounded gains вместо DC/full-scale или steady sine; event counts, policies, capacities и scheduler mutations не изменены. Пороги частот используют phase positions `2400.5/4800.5/7200.5` и release `9000.5`, что совпадает с независимыми integer thresholds `2401/4801/7201` и `9001`. Изменение этих workload contracts не допускается.

## Критерии приёмки

- [ ] Integrated audio/PCM, exact trace positions и diagnostics проходят полную execution matrix.
- [ ] Exact/over resources и zero steady-state allocations подтверждены на implementation commit.
- [ ] Все семь 8C workloads имеют commit-bound parity/timing; required supported Engine A/A ≤5%, p50 ≤666.667 µs, p99 ≤1333.333 µs, offline 200 ms ≤100 ms.
- [ ] Accepted workloads не имеют нового same-source regression >5% при одинаковом harness/host.
- [ ] Root/adapter debug/release/static/doctest/rustdoc и serial allocations зелёные, failed/ignored отсутствуют.
- [ ] Все 8C.1–8C.8 reports закрыты; compatibility breaks, placeholders и hidden fallbacks отсутствуют.
- [ ] Current-state/execution/stdlib docs соответствуют проверенному результату, ограничения перед 8D явны.

## Обязательные команды

```bash
cargo test --test integrated_hardening --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test integrated_hardening --locked
cargo test --test cli --locked
cargo test --test current_events --test scheduler --test stdlib_algorithms --test sequencers --locked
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
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test allocations --locked -- --test-threads=1
git diff --check
```

Release benchmark выполняется для каждого нового workload и для полного accepted corpus с одинаковым harness на baseline/implementation:

```bash
LINEN_BACKEND_BENCH=1 LINEN_BACKEND_BENCH_FILTER=event_audio_stress cargo bench --manifest-path backends/frame-kernel-cranelift/Cargo.toml --bench backend --locked
```

## Отчёт об исполнении

Заполняется только по фактически выполненным проверкам в stage report. Working-tree measurements не выдаются за commit-bound acceptance.
