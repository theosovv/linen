# Этап 8B — Phase modulation

- Статус: **завершён 2026-12-17** по `SPEC.md` 0.30.0 и ADR 0045; functional, backend, resource и performance acceptance зелёные. Следующий production-этап — 8C по отдельной задаче и allowlist.
- Источник требований: `SPEC.md` §4.8.7, §4.10, §5.15, §7.11–§7.12, §9 (8B), §10; ADR 0024, 0030, 0034, 0037, 0040, 0041, 0044 и 0045.
- Точный task/allowlist: `docs/development/tasks/stage-08b-phase-modulation.md`.
- Разблокирует: 8C; последующие этапы по-прежнему требуют отдельных задач.

## Контекст

8A завершил checked `ensure`, source ADSR и полный performance gate. Существующие `Sig64`, finite checks, `phase`, `sin64`, conversions и explicit feedback позволяют выразить PM в canonical source без algorithm-specific Kernel operation. ADR 0045 выбирает `stdlib/oscillators.ln::pm_sine(frequency, index, modulation)` и сохраняет `f64` phase/intermediates ADR 0024.

## Ожидаемый результат после полного 8B

Qualified source `oscillators.pm_sine` вычисляет `sin(2π * phase + index * modulation)` с independent `f64` phase, output-before-update и одной final `f32` conversion. Stationary pair, modulator ADSR и explicit delayed operator feedback совпадают с independent analytic oracles на всех execution paths. Nonfinite inputs получают exact diagnostics до phase update; reset, partition invariance, resources, allocations и real PM performance acceptance зелёные.

## Объём текущего slice

- Детализированные SPEC/ADR/task/stage/changelog/current-state documents.
- Независимый `test-support/reference/pm.rs` и analytic vectors.
- Source-level `tests/phase_modulation.rs`, root/adapter allocation/backend/CLI coverage.
- `fixtures/valid/stage-08b/stationary-pair.ln`, `modulator-envelope.ln` и `operator-feedback.ln`.
- Real `pm_two_operator` workload в существующем backend benchmark с independent expected и batch 1.

Единственная заглушка — отсутствующий exported `oscillators.pm_sine`, поэтому qualified call получает существующий `E2102`. Изменения `src/**`, adapter production code и execution semantics не разрешены.

## Нецели текущего slice

- Production `pm_sine`, заявка работающего PM или завершение 8B.
- Fused intrinsic, новые Kernel/IR/VM operations, fake output и скрытие expected failures.
- Events/voices/retrigger API, FM-01/FM-02, probes, true FM, oversampling, DX7 compatibility и 8C+.

## Контракты реализации

1. `frequency`, `index`, `modulation` проверяются через `ensure_finite32` в этом порядке до вызова `phase`; primary находится на соответствующем check в stdlib.
2. `phase` и PM arithmetic остаются `f64`; output предшествует phase update, а `narrow` выполняется один раз после `sin64`.
3. Все finite `Sig` values допустимы без clamp; negative/zero/high frequency и negative/high index/modulation используют прямую formula.
4. Создание/reset начинает phase с нуля. Bool gate не является retrigger; базовый note-on будущей event/voice модели сбрасывает phases обоих operators.
5. Operator feedback использует только существующий one-sample `feedback`; отдельного feedback parameter и hidden state нет.
6. PM является direct sampled algorithm без anti-aliasing guarantee. Routing остаётся обычным source graph без FM keywords.

## Порядок полной реализации после preparatory slice

1. [x] Реализовать source `pm_sine` с указанным порядком checks/math и устранить заглушку.
2. [x] Завершить PM-specific numeric/diagnostic/state/backend/host/resource acceptance.
3. [x] Выполнить real PM performance gate и полный root/adapter debug/release/static/doctest/rustdoc corpus.
4. [x] Записать фактические результаты и только затем изменить статус этапа и разблокировать 8C.

## Матрица проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Source API | Qualified/unqualified, types, arity, lifts | Явная сигнатура и exact diagnostics |
| PM primitive | Analytic samples, zero/nonzero/negative/high inputs, reset | `PmSine` и direct formula |
| Stationary pair | Fixed vectors, partitions, optimizers, debug/reset | `PmPair` и closed-form recurrence-free vectors |
| Modulator envelope | ADSR-driven index и independent phases | Existing `Adsr` + independent PM |
| Explicit feedback | Initial/delayed recurrence и reset | Direct previous-output recurrence |
| Errors/state | Каждый nonfinite input, priority, late frame, spans, checks-before-`Phase` | `PmError`, source offsets и instruction order |
| State/hosts | Fresh/shared/two Engines, offline/fake realtime, embedded CLI | Bitwise samples/PCM и exact errors |
| Backend/resources | VM/safe/Cranelift, exact/over budget, zero allocations | Common execution contract и resource/allocation counters |
| Performance | Real PM workload, A/A, absolute и same-source gates | Independent PM samples и ADR 0037/0044 |

## Definition of Done полного 8B

- [x] Заглушка удалена; source `pm_sine` работает end-to-end без новых algorithm-specific Kernel operations.
- [x] Stationary, modulator-envelope и explicit-feedback vectors проходят.
- [x] Finite domain, nonfinite priority/origins/frame, failed-phase protection и poison/reset проверены.
- [x] Partitions, fresh/shared/two Engines, `None`/`Baseline`, debug stripping и state isolation проходят.
- [x] VM/safe/Cranelift, offline/fake realtime и embedded CLI сохраняют samples/PCM/diagnostics.
- [x] Checked resources и zero steady-state allocations подтверждены.
- [x] Real PM benchmark проходит required A/A, absolute и same-source gates.
- [x] Полный root/adapter debug/release/static/doctest/rustdoc corpus зелёный без ignored tests.
- [x] Только после всех предыдущих пунктов следующий production-этап — 8C.

## Обязательные команды

Preparatory и будущая production-матрица перечислены в task document. Минимальный финальный набор:

```bash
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
```

## Фактические результаты preparatory slice

Preparatory slice завершён 2026-12-17. Изменены только разрешённые documents/tests/fixtures/test-support/benchmark files; `src/**`, adapter production code и `stdlib/oscillators.ln` не изменялись. Поэтому в stdlib отсутствует только согласованный exported `pm_sine`, без фиктивного тела или дополнительных Rust placeholders.

### Проверки и totals

| Команда | Фактический результат |
|---|---|
| `cargo test --test phase_modulation --locked` | **4 passed, 10 expected failed, 0 ignored** из 14 |
| `cargo test --test allocations --locked` | **14 passed, 1 expected failed, 0 ignored** из 15 |
| `cargo test --test cli --locked` | **52 passed, 1 expected failed, 0 ignored** из 53 |
| `cargo test --all-targets --no-fail-fast --locked` | **595 passed, 12 expected failed, 0 ignored = 607** |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test parity --locked` | **12 passed, 1 expected failed, 0 ignored** из 13 |
| Adapter allocations в полном corpus | **4 passed, 1 expected failed, 0 ignored** из 5 |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --no-fail-fast --locked` | **27 passed, 2 expected failed, 0 ignored = 29** |
| Root/adapter `cargo fmt --check` | PASS |
| Root/adapter Clippy `--all-targets --locked -- -D warnings` | PASS |
| `cargo test --doc --locked` | **1/1**, PASS |
| Adapter doctest | 0 tests, PASS |
| Root/adapter rustdoc с `-D warnings` | PASS |
| `git diff --check` | PASS |

Root arithmetic: **607 = 591 current pre-8B tests + 16 new tests**; **595 = 591 + 4 новых passing tests**. Все 591 прежних root tests проходят. Adapter **29 = 27 + 2 новых tests**, все 27 прежних tests проходят. `--no-fail-fast` использован только для полного census; ни один test не пропущен или не ослаблен.

### Independent oracle и expected failures

Три passing reference tests проверяют direct stationary formula против `PmPair`, reset, validation priority и unchanged phase при каждом nonfinite input, large/negative finite domain, modulator-envelope recurrence и explicit previous-output feedback. Четвёртый passing test подтверждает `E2102` для unqualified `pm_sine`.

Root содержит ровно 12 expected failures:

- десять tests в `tests/phase_modulation.rs` достигают `E2102 unknown module member pm_sine` на qualified `oscillators.pm_sine`;
- один root allocation test и один embedded CLI test получают тот же отсутствующий member.

Adapter содержит два expected failures: общий PM samples/errors parity test и compiled PM allocation test. Все failures останавливаются на единственной документированной заглушке до numeric/backend execution; других production defects preparatory slice не обнаружил.

### Оставшиеся ограничения и следующая работа

Production numeric samples, exact runtime diagnostics, checks-before-`Phase`, backend parity, hosts, resources и allocations фактически ещё не проверены, потому что source function отсутствует. Release tests и `pm_two_operator` performance benchmark не запускались; никакой performance verdict или переход к 8C не заявляется.

Следующая работа — реализовать `stdlib/oscillators.ln::pm_sine` по ADR 0045, устранить все 12 root и 2 adapter expected failures, затем выполнить полный debug/release/performance DoD. **8B остаётся текущим production-этапом.**



## Production implementation и functional acceptance — 2026-12-17

`stdlib/oscillators.ln::pm_sine` реализован как source function поверх трёх `ensure_finite32`, общей `phase`, двух `wide`, typed arithmetic, `sin64` и одного final `narrow`. Checks precede `Phase`; дополнительный feedback, второй phase state и algorithm-specific Kernel operations отсутствуют. Все 12 root и 2 adapter preparatory failures устранены.

Исправлены два test-facing ожидания, выявленные полным corpus:

- late-error vector использует `narrow(phase(1))`, чтобы передать `Sig` в `index` и достичь запланированной runtime ошибки на frame 4096;
- добавление новой source function сдвинуло compilation-local `FunctionId` последующих пользовательских declarations на один; обновлены точные ожидаемые `function_len` и IDs в `tests/functions.rs`, а origin chains и остальные assertions сохранены.

Полный functional/static corpus:

| Проверка | Результат |
|---|---|
| `tests/phase_modulation.rs` | **14/14**, 0 ignored |
| Root allocations | **15/15** |
| Root CLI | **53/53** |
| Root debug `--all-targets --locked` | **607/607**, 0 failed/ignored |
| Root release `--all-targets --release --locked` | **607/607**, 0 failed/ignored |
| Adapter debug `--all-targets --locked` | **29/29**, 0 failed/ignored |
| Adapter release `--all-targets --release --locked` | **29/29**, 0 failed/ignored |
| Root/adapter fmt и Clippy `-D warnings` | PASS |
| Root doctest | **1/1**; adapter — 0 tests, PASS |
| Root/adapter rustdoc `-D warnings` | PASS |

Stationary/envelope/feedback samples, exact nonfinite origins/priority/frame, checks-before-`Phase`, resources, zero allocations, VM/safe/Cranelift, offline/fake realtime и embedded CLI подтверждены. Дополнительный listening fixture `fixtures/valid/stage-08b/pm-evolving-demo.ln` проходит реальный `check`/offline render на 48 kHz: 16 секунд stereo, 768000 frames, без nonfinite/full-scale samples; он не заменяет independent analytic acceptance.

Real PM performance и same-source A/B выполняются отдельно; до их verdict статус полного 8B не меняется.



## Performance acceptance — методика и pre-8B baseline

Baseline взят как `git archive` чистого `bb30add54f426ae5c98307a28e268bad495a5dad` в isolated `target/tmp` copy; текущий HEAD измеряется с задокументированным 8B working-tree diff. Оба runs выполняются последовательно через `taskset -c 8` на Linux x86-64, AMD Ryzen 9 7945HX, Rust 1.99.1, bench profile. Root lock FNV-1a `3f85e87369eba79f`, adapter lock `c553d5f30658f6f5`; clocksource — `hpet`.

`CONFIG` одинаков: 48 kHz, 128 frames, 5 warmup/31 measured series, batch 16 только `gain`/`mix`, batch 1 для остальных workloads. Stress использует 256 warmup и 4096 measured blocks; reset находится вне timed intervals. Baseline harness содержит 15 workloads, текущий добавляет `pm_two_operator`; общие 15 используют ту же scoped methodology. Git-строки `ENV` внутри isolated baseline обнаруживают outer repository и поэтому не используются как baseline identity; identity задаётся явно названным archive commit выше.

Baseline имеет **30/30 parity** и **8/8 valid supported Engine A/A** с учётом `gain`, `mix`, stress и one-pole diagnostic. Его supported Engine absolute stress проходит в обоих modes:

| Mode | TIMING block median | Stress p50/p95/p99 | Offline 200 ms | Absolute |
|---|---:|---:|---:|---|
| `None` | 285.587 µs | 260.022 / 706.454 / 821.623 µs | 21.444 ms | PASS |
| `Baseline` | 238.953 µs | 244.574 / 256.447 / 261.195 µs | 17.963 ms | PASS |

VM/safe absolute failures и отдельные invalid A/A у safe/compiled diagnostic rows не относятся к supported Engine gate и сохраняются как measurement limitations. Итоговый verdict появится после текущего run и common-workload A/B; historical accepted numbers не подменяют этот run.



### Первый current A/B: PM pass, common-stress no-go и order isolation

Первый current run завершил **32/32 parity** и **10/10 valid supported Engine A/A**. `pm_two_operator` прошёл independent parity и absolute budgets в обоих modes: supported Engine p50/p99 — **4.749/5.937 µs**, offline 200 ms — **327.686/324.129 µs** в `None`/`Baseline`; A/A — **0.462%/0.362%** и **0.705%/0.367%** block/offline соответственно.

Однако первый A/B не принят как final: общий `source_dsp_stress_16` в `Baseline` показал TIMING block **238.953 → 251.772 µs (+5.365%)** и offline **17.963 → 18.990 ms (+5.715%)**, превысив 5% same-source gate. В `None` block/offline улучшились на 15.486%/14.985%. Все **30/30 common machine-code sizes** и graph/resource counts совпали, поэтому codegen regression не подтверждён.

До повторного run обнаружен methodological конфликт: новый PM workload был вставлен непосредственно перед stress и его compile/JIT/render выполнялся внутри общего mode corpus. Следующий harness сохраняет все workloads/modes/series/thresholds, но выполняет PM после обоих modes общего pre-8B corpus. Это сохраняет исходную последовательность accepted rows и изолирует их от нового JIT workload. Первый no-go не переписывается как pass; повторный current run обязан пройти тот же A/B против уже измеренного baseline.



### Финальный order-isolated A/B и verdict

Повторный current run с PM после общего corpus содержит **32/32 parity** и **8/8 valid required supported Engine A/A** (`gain`, `mix`, `source_dsp_stress_16`, `pm_two_operator` в каждом mode). Все **30/30 common machine-code sizes** совпадают с baseline. Required A/A у baseline также валидны; absolute budgets проходят у обоих runs.

| `pm_two_operator` supported Engine | `None` | `Baseline` |
|---|---:|---:|
| Nodes / instructions | 36 / 37 | 36 / 34 |
| Values / states / working bytes | 36 / 2 / 1064 | 36 / 2 / 1064 |
| Machine-code bytes | 832 | 832 |
| TIMING block median | 3.961 µs | 3.970 µs |
| Stress p50/p95/p99 | 4.749 / 5.937 / 7.124 µs | 4.749 / 5.937 / 5.937 µs |
| Offline 200 ms | 325.320 µs | 325.319 µs |
| Engine A/A block/offline | 0.467% / 1.101% | 0.234% / 0.365% |
| Absolute budget | PASS | PASS |

Source compile — 157.910/162.660 µs, lowering — 7.124/7.123 µs, JIT — 356.190/347.878 µs, Engine creation — 362.126/355.002 µs в `None`/`Baseline`; compile/create отделены от steady-state. PM absolute p99 и offline используют менее 1% соответствующих budgets.

| Same-source stress | Baseline `bb30add` | Final current | Change | Gate |
|---|---:|---:|---:|---|
| `None` TIMING block | 285.587 µs | 251.593 µs | −11.903% | PASS |
| `None` stress p50 | 260.022 µs | 249.330 µs | −4.112% | PASS |
| `None` offline | 21.444 ms | 19.333 ms | −9.847% | PASS |
| `Baseline` TIMING block | 238.953 µs | 245.437 µs | +2.714% | PASS |
| `Baseline` stress p50 | 244.574 µs | 246.958 µs | +0.975% | PASS |
| `Baseline` offline | 17.963 ms | 18.367 ms | +2.251% | PASS |

Final stress p95/p99 — 357.373/381.119 µs в `None` и 296.824/321.758 µs в `Baseline`; все p99 и offline absolute budgets проходят. Aggregate compiled-vs-VM block improvement текущего corpus — 90.504%/91.783% в `None`/`Baseline`.

Один non-required diagnostic `one_pole_lowpass/none` Engine A/A имеет block **5.546%**, offline **0.000%** и отмечен invalid; required PM/stress/gain/mix A/A остаются валидными. Как и в 8A, one-pole A/A является диагностикой, а не accepted hard gate. Safe interpreter и отдельные VM rows также сохраняют timing noise и не заявляются realtime-ready. Эти ограничения не скрываются и не меняют thresholds.

**Performance gate и полный 8B DoD завершены.** Результат относится к задокументированному working tree на `bb30add`; новый commit не создавался. Следующий production-этап — **8C** по отдельной задаче и allowlist.
