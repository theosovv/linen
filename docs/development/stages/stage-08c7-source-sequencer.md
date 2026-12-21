# Подэтап 8C.7 — Source pattern+automation sequencer

- Статус: **завершён 2026-12-21** по `SPEC.md` 0.38.0 и ADR 0046–0055; следующий production подэтап — **8C.8** по отдельной задаче и allowlist.
- Задача и allowlist: [`stage-08c7-source-sequencer.md`](../tasks/stage-08c7-source-sequencer.md).
- Входное состояние: production 8C.6 был завершён; generics, bounded values/CFG, current events, full scheduler, canonical events/notes/automation, source repeat и trigger APIs работали.

## Реализовано

- `stdlib/sequencers.ln`: `schedule_score` для absolute `Seq<Timed<T>, N>`, controlled `play` с one-shot/relative-loop patterns, persistent bounded playback state и zero-based absolute clock.
- `PatternMode`, `SequencerControl` (`Cancel`/`Reset`/`Restart`), dedicated-scheduler clear, checked current/future restart и stopped-until-restart lifecycle.
- `NoteStep` с `Rest` и duration-based NoteOn/NoteOff; per-instance NoteId начиная с 1, допустимый MAX и checked exhaustion без reuse/wrapping.
- `note_resets` и `parameter_resets` с materialized derived occurrences; composition через `events.merge` подаёт pattern events перед reset controls.
- `transpose` поверх canonical `events.map`: frequency ratio, сохранённые NoteId/velocity/time и новые derived EventId/output sequence.
- Checked loop period/offsets и position/duration additions; existing scheduler policies, failed-frame event/control rollback и Engine reset сохраняются.
- Embedded canonical CLI provider и in-memory root/adapter providers включают `stdlib/sequencers.ln`; новые Kernel operations, dependencies и CLI contracts не добавлялись.

## Независимые проверки

- `tests/sequencers.rs`: **15 integration tests** для absolute scores, future/relative loops, empty/zero-capacity patterns, rests/durations, NoteId MAX/exhaustion, exact diagnostics/rollback, transpose/merge, canonical lanes и execution matrix.
- Deterministic generated patterns сравниваются с `test-support/reference/event/sequencer.rs::PatternPlayer`; canonical trace записан вручную. Mono latch, ramps, ADSR и PM expected вычисляются независимыми reference models.
- `tests/cli.rs`: **1 real CLI regression** подтверждает embedded module и аналитические PCM16 impulses на samples 0/96 при block size 3.
- `tests/allocations.rs`: **1 VM/safe regression** для `pattern_automation` render/reset; serial suite — **21/21**.
- `backends/frame-kernel-cranelift/tests/sequencers.rs`: **5 compiled tests** для score/loop, NoteStep, host reset/restart, transpose/merge и integrated ADSR/PM/automation/repeat.
- `backends/frame-kernel-cranelift/tests/allocations.rs`: **1 compiled allocation regression**.
- Integrated fixture проходит blocks `1/3/64/127/128/256`, variable/empty partitions, `None`/`Baseline`, debug stripping, reset/fresh/two Engines, trace on/off/capacities и offline/fake realtime.

## Фактические результаты

- Root debug: **783/783**, root release: **783/783**, 0 failed/ignored.
- Adapter debug: **63/63**, adapter release: **63/63**, 0 failed/ignored.
- Root serial allocations: **21/21**; новый VM/safe scenario и compiled allocation scenario проходят без steady-state allocations.
- Root/adapter fmt и Clippy `-D warnings`: PASS.
- Root doctest **1/1**, adapter doctest 0; root/adapter rustdoc с `-D warnings`: PASS.
- `git diff --check`: PASS. Dependencies, manifests/lockfiles, toolchain, CI и public CLI contracts не изменялись.

## Исправленные дефекты и implementation решения

- Internal generic playback разделяет pattern payload и scheduler payload: `NoteStep` преобразуется в `NoteEvent` без несовместимого unified type parameter.
- Повторная передача inline callback и captured NoteId Store заменена прямым generic/note scheduling в рамках существующего inline lowering; compiler/adapter production не менялись.
- Absolute clock использует `feedback(previous: U64, 0) { previous + 1 } - 1`, поскольку исходный feedback expression возвращает 1 на sample 0. Past restart получает exact source diagnostic на absolute sample.
- NoteId cursor использует selected-arm transition вместо eager вычисления `MAX + 1`; время/duration проверяются до соответствующих scheduler mutations.
- В acceptance исправлены собственные expected для ordered On→Off и saved active NoteId; production backend divergence после этих corrections не осталось.

## `pattern_automation` working-tree evidence

Запущен scoped release harness после финального harness cleanup:

```bash
LINEN_BACKEND_BENCH=1 LINEN_BACKEND_BENCH_FILTER=pattern_automation cargo bench --manifest-path backends/frame-kernel-cranelift/Cargo.toml --bench backend --locked
```

Environment: HEAD `afabc7e8aed0d0c3c526fb5b63ce9b67dcd15004` с изменениями рабочего дерева, Rust `1.99.1`, release/bench, Linux x86-64, AMD Ryzen 9 7945HX, 32 logical CPUs, HPET. Graph hash `f48bd462668d71ca`; 48 kHz, block 128, 200 ms/9600 frames, 5 warmup + 31 measured series, batch 1, stress 256 warmup + 4096 blocks. Compile/lower/JIT/create измеряются отдельно от steady-state. В обоих modes graph содержит 718 nodes/705 instructions, working bytes 19195 и common code size 66760. **9600/9600 bitwise parity в каждом mode** подтверждены на VM/safe/Cranelift/supported Engine и independent reference.

| Mode | Engine create p50 | Block p50/MAD | Stress p50/p95/p99 | Offline 200 ms | Engine A/A block/offline | Absolute |
|---|---:|---:|---:|---:|---:|---|
| `None` | 20650.877 µs | 95.300/0.260 µs | 100.921/110.420/117.544 µs | 7190.347 µs | 1.689%/1.280% | PASS |
| `Baseline` | 19993.107 µs | 94.261/0.492 µs | 97.360/106.858/112.794 µs | 7127.420 µs | 0.850%/1.021% | PASS |

Required supported Engine A/A ≤5%, p50 ≤666.667 µs, p99 ≤1333.333 µs и offline ≤100 ms проходят в обоих modes. Source compile p50 — 12226.915/12629.414 µs, lower — 1239.552/1241.926 µs, JIT — 19851.818/19520.558 µs в `None`/`Baseline`.

Diagnostics вне required supported Engine verdict: direct compiled Baseline A/A имеет block 4.705% и offline **5.085%** (`valid=false`), safe absolute budget — `false` в обоих modes (stress p50 954.597/947.473 µs). Safe production execution ранее отклонён по ADR 0036; эти строки не подменяют supported Engine result и не скрываются. Полный integrated same-source/commit-bound verdict остаётся на 8C.8.

## Corrective: audible fixtures, 2026-12-21

Пользовательская PCM-проверка выявила два fixture-дефекта: `stage-08c7-sequencer.ln` содержал только **2 ненулевых samples из 192**, а `stage-08c7-pattern-automation.ln` — непрерывный PM с **15 full-scale samples** и RMS 23272.750. Production sequencer semantics это не затрагивало.

- Simple fixture теперь содержит one-shot C4/E4/G4/A4 melody за 400 ms, ADSR 0.005/0.01/0.6/0.02 и bounded `envelope × velocity × 0.2`. Новый PCM: **13434/19200 nonzero**, peak 4973, full-scale 0; каждое из четырёх note windows имеет положительный RMS.
- Pattern fixture использует note/automation/repeat period 4800, Note durations 2400, ramp duration 2400 и bounded `state.velocity × 0.15`. Новый PCM: **9598/9600 nonzero**, peak 3932, full-scale 0.
- CLI regression обновлён для проверки nonzero count, отсутствия full-scale samples и RMS каждого note window. VM/safe/Cranelift allocation scenarios и полный root/adapter debug/release/static corpus повторно проходят: root **783/783**, adapter **63/63**.

Scoped benchmark повторён на новом graph hash `284bce5ddf26d7df`: 722 nodes, 709 instructions, working bytes 19215, common code size 67240. **9600/9600 bitwise parity** подтверждены в обоих modes на VM/safe/Cranelift/supported Engine и independent recurrence с новыми ADSR/timing/gain.

| Mode | Engine create p50 | Block p50/MAD | Stress p50/p95/p99 | Offline 200 ms | Engine A/A block/offline | Absolute |
|---|---:|---:|---:|---:|---:|---|
| `None` | 21699.018 µs | 100.108/0.556 µs | 99.728/122.284/165.025 µs | 7498.549 µs | 0.464%/0.647% | PASS |
| `Baseline` | 21544.583 µs | 98.892/0.380 µs | 99.727/106.851/111.600 µs | 7487.831 µs | 0.459%/2.845% | PASS |

Required supported Engine A/A и absolute budgets проходят в обоих modes. Direct compiled A/A также валиден: `None` 0.277%/1.476%, `Baseline` 0.157%/3.475% для block/offline. Safe absolute budget остаётся `false` (stress p50 937.913/950.968 µs), как и раньше зафиксировано для rejected safe production candidate. Прежние graph/results выше сохранены как historical evidence; новые числа остаются working-tree evidence.

## Оставшиеся ограничения

- Measurements относятся к задокументированному working tree и не являются commit-bound accepted performance baseline.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps и полный DSP-frame rollback не добавляются.
- Полный 8C и разблокировка 8D не объявляются; интегральный event+PM+ADSR+filters/delay и release performance gate назначены 8C.8.

Все критерии приёмки 8C.7 выполнены с указанными scoped evidence и diagnostics. Следующая работа — **8C.8** по отдельной задаче и allowlist.
