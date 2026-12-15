# Этап 8A — Gate и ADSR

- Статус: **завершено 2026-12-15** по `SPEC.md` 0.28.0; полный root/adapter DoD и performance gate пройдены. Следующий этап — 8B по отдельной задаче.
- Источники: `SPEC.md` 0.25.0 §4.8.7, §4.11, §5.13, §6.2, §7.11–§7.12, §8, §9 (8A), §10; ADR 0041–0044 и актуальные уточнения 0.26.0–0.28.0.
- Основной stage document: `docs/development/stages/stage-08a-gate-adsr.md`.
- Входное состояние: ветка `stage-8A`, 7G.6 завершён, gate/ADSR/`ensure` отсутствуют.

## Задача исходного preparatory slice

1. Детализировать контракт 8A в `SPEC.md` и принять ADR 0041: source `adsr`, runtime parameters, linear position-based transitions, snapshots, retrigger/interruption, invalid parameters, reset и diagnostics.
2. Добавить независимую ADSR state machine и явные analytic vectors, не вызывающие production algorithm.
3. Добавить source-level positive/negative/boundary/compatibility tests и fixture для одной ноты с повторным trigger.
4. Зарегистрировать canonical `stdlib/envelopes.ln` в test/CLI providers и подготовить только механический state scaffold.
5. Запустить preparatory acceptance, зафиксировать точные expected failures и оставить production-реализацию человеку. Не объявлять 8A завершённой.

## Разрешено менять

Пользователь подтвердил следующий allowlist:

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`;
- `stdlib/**`, `src/main.rs`;
- `src/sema/**`, `src/ir/**`, `src/bytecode/**`, `src/vm/**`, `src/dsp/**`, `src/kernel/**`;
- `backends/frame-kernel-cranelift/**`;
- `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`.

В текущем agent slice production changes ограничены регистрацией `stdlib/envelopes.ln` в `src/main.rs` и mechanical state scaffold в этом файле stdlib. Основные compiler/VM/DSP changes и тело `adsr` выполняет человек. `Cargo.toml`, lockfiles, toolchain и CI не меняются; новые dependencies запрещены. Расширение allowlist требует отдельного согласования.

## Исходные две заглушки preparatory slice

1. `ensure(condition: Bool): Bool` был специфицирован и покрыт source-level tests без production implementation. Последующий implementation slice завершил descriptor/IR/bytecode/verifiers/VM, `FrameKernelIr`, safe interpreter и Cranelift; эта заглушка устранена.
2. `stdlib/envelopes.ln` содержит только private `AdsrState` representation. Экспортируемая `adsr` отсутствует, поэтому qualified call получает существующий `E2102` на полном `envelopes.adsr`.

Фиктивный нулевой DSP output, `todo!()`, `unimplemented!()`, ignored tests и скрытые fallback запрещены. До production-завершения 8A остаётся устранить заглушку `adsr`.

## Нецели исходного preparatory slice

- Полная production-реализация `ensure`/`adsr`, verifier/codegen/backend implementation и заявка зелёного 8A DoD.
- Exponential/other curves, live изменение активного segment, одновременные note events, MIDI, PM, voices, probes и 8B–9C.
- Native ADSR/algorithm-specific intrinsic, event sequencer, host callbacks, graph rebuild или per-sample source function calls.
- Новые dependencies, toolchain/CLI flags, stable bytecode ABI, package/registry infrastructure и рефакторинг соседних модулей.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| `ensure` | `true` возвращает `true`; `false` даёт `E4001` frame 0 с exact entry SourceId/span | Буквальная condition и source offsets |
| Одна нота | Attack/Decay/Sustain/Release boundary samples и повторный trigger | Явные дроби и separate `reference::envelope::Adsr` |
| Position formula | Integer/fractional durations, target через `ceil(duration)` | Прямая `start + (target-start)*(k/duration)` без repeated rate accumulation |
| Interruption/retrigger | Falling в Attack/Decay, rising в Release, current level и полное время нового segment | Fixed gate sequences и independent state machine |
| Zero/equal segments | Zero A/D/R, equal start/target, cascade до output, initial high | Явные sample maps |
| Validation | NaN/Inf/negative/sustain bounds/over-`2^53`, каждый frame, сигнатурный порядок | Independent parameter errors и exact stdlib/entry spans |
| Snapshot | Изменение параметра не меняет активный segment, invalid новое значение всё равно ошибка | Time-varying phase-driven controls и independent snapshots |
| State/execution | Reset, partitions, fresh/shared/two Engines, None/Baseline, debug stripping, poison | Bitwise samples/PCM и exact diagnostics |
| Host/backend | Offline WAV, embedded CLI, VM/safe/Cranelift parity | Independent samples/PCM и common execution errors |
| Resources | Checked register/state counts, exact/over limits, zero steady-state allocations | Independently computed sizes и allocation counter |

Expected не вычисляется production `adsr` или production `ensure`. Diagnostic tests проверяют код, `SourceId`, primary byte span и inner-to-outer secondary chain. Новые ignored/flaky/network-dependent tests запрещены.

## Критерии приёмки подготовительного slice

- [x] SPEC 0.25.0, ADR 0041, task/stage docs и changelog согласованы с выбранной семантикой.
- [x] Independent oracle и его analytic fixed-vector tests проходят.
- [x] Новые production tests компилируются как Rust и достигают только двух документированных заглушек.
- [x] Все прежние tests проходят без изменения expected; новые failures перечислены с фактическими counts.
- [x] Две заглушки явно видны, fake output/ignored tests/placeholders в Rust отсутствуют.
- [x] `cargo fmt --check`, Clippy, doctest и rustdoc проходят; общий test result не выдаётся за зелёный.
- [x] Отчёт различает preparatory acceptance и оставшийся production DoD; следующий этап остаётся 8A.

## Обязательные команды текущего slice

```bash
cargo test --test envelopes --locked
cargo test --test allocations --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test parity --locked
cargo fmt --check
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --all-targets --no-fail-fast --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --no-fail-fast --locked
cargo test --doc --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
git diff --check
```

Release tests и полный production DoD выполняются после ручной реализации. Preparatory expected failures не классифицируются как accepted stage result.

## Оставшаяся реализация

1. Реализовать `stdlib/envelopes.ln::adsr` на record feedback и position-based recurrence, устранив последнюю заглушку.
2. Завершить ADSR-specific backend/CLI/allocation/performance acceptance и при необходимости дополнить её malformed verifier cases.
3. Прогнать полный root/adapter debug/release/static/doctest/rustdoc corpus, записать фактические totals и обновить README/current-state только работающей функциональностью.

## Отчёт об исполнении

Подготовительный slice выполнен. Root full debug census с `--no-fail-fast`: **558 passed, 13 expected failed, 0 ignored = 571 total**; adapter: **23 passed, 2 expected failed, 0 ignored = 25 total**. Все 555 прежних root tests и три independent-oracle tests проходят. Failures достигают только отсутствующих `adsr`/`ensure`; fmt, Clippy, doctests, rustdoc и `git diff --check` проходят. Полный фактический отчёт и оставшиеся ограничения находятся в основном stage document. 8A не завершена этим slice, release/performance acceptance не заявляется.



## Приёмка implementation slice `Ensure`

Пользователь поручил проверить и завершить уже начатую реализацию. Allowlist расширен на `src/render/mod.rs` и `src/realtime.rs`; остальные изменения остались в исходном 8A allowlist.

- `Ensure` подключён через descriptor, IR/bytecode lowering/codegen/verifiers, reference VM, `FrameKernelIr`, safe interpreter и Cranelift. `CheckFailed` отображается в `E4001` с полным `ensure` origin и absolute frame; realtime сохраняет и восстанавливает ту же ошибку.
- Исправлены три дефекта начальной реализации: codegen сохранял `condition` вместо allocated `dst`, kernel verifier требовал инициализации destination до его определения, Cranelift не имел operation/failure mapping. Дополнительно `instruction_output` научился возвращать predicate result `Ensure`.
- Добавлены regressions для allocated result register, unknown/uninitialized predicates, IR/kernel Bool types, malformed lazy regions, eager fallback, CSE/eager roots, VM/safe/Cranelift diagnostics, realtime round-trip и zero allocations.
- Root debug и release: **570 passed, 11 ADSR-only expected failed, 0 ignored = 581 total** в каждом профиле.
- Adapter debug и release: **25 passed, 2 ADSR-only expected failed, 0 ignored = 27 total** в каждом профиле.
- `cargo fmt --check`, Clippy с `-D warnings`, doctests и rustdoc проходят для root и adapter. `git diff --check` проходит.

`Ensure` завершён. Оставшиеся failures относятся только к отсутствующему exported `adsr`; 8A и её полный DoD не завершены.



## Приёмка scalar refactor

- Реализация использует `seconds_to_samples`, именованные `IDLE`/`ATTACK`/`DECAY`/`SUSTAIN`/`RELEASE`, одну пару `fresh`/`skip` на segment и одну группу `active`/`next_frame`/`reached` для advance. Record-значения остались только в initial state и `step`.
- Добавлены semantic tables для sub-sample/integer/fractional durations, отсутствия peak-sample, latched sustain и Decay/Release snapshots. Root debug/release — **587/587**, adapter — **27/27**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные.
- Graph сократился на 57.9% nodes в `None` и 54.8% в `Baseline`; working bytes сократились на 46.8%/39.4%. ADSR Engine — 19.563/25.360 µs/block и 1516.194/1778.589 µs/200 ms в `None`/`Baseline`. Оба absolute stress budgets пройдены.
- Performance gate не пройден: required `gain/none` A/A — 8.824%, `mix/baseline` A/A — 5.970% (>5%), same-source p50 regression — +14.22%/+15.92% (>5%). Полный performance baseline не принимается. Полный DoD 8A и переход к 8B не разблокированы.



## Performance measurement corrective — ADR 0043

Пользователь выбрал исправление batch sampling после подтверждённого HPET quantization; allowlist не расширяется. Изменения ограничены `backends/frame-kernel-cranelift/benches/backend.rs` и текущими SPEC/ADR/stage/task documents.

До нового acceptance run зафиксированы 16 repetitions на timed series, прежние 5 warmup/31 series, 128-frame blocks, 200 ms offline intervals, 5% A/A/regression и absolute budgets. Reset находится вне timed interval; per-call stress distribution сохраняется. Baseline `e0db04e` и HEAD измеряются одинаковым harness. Повышать threshold, выбирать backend вместо supported Engine или объявлять gate пройденным до фактического A/B запрещено.


### Уточнение scope — ADR 0044

Global batch 16 показал A/A 0.217%/0.222% на `gain/none`, но complete HEAD benchmark превысил 30-минутный timeout на длительных VM/safe stress series. Это не performance verdict. ADR 0044 заранее ограничивает batch 16 только `gain`/`mix`; остальные workloads возвращаются к batch 1. Outer series, backends, parity, required gates и 4096-block stress distribution не сокращаются. Baseline и HEAD запускаются заново с идентичным scoped harness.


### Scoped A/B и диагностика one-pole

Complete scoped HEAD: 30/30 parity, 6/6 required Engine A/A, absolute budgets PASS. Baseline: 28/28 parity и 6/6 required Engine A/A. Stress p50 regression — +0.493%/+1.990%, offline — +1.428%/+1.975% в `None`/`Baseline`; все 28 общих graph/code-size identities совпадают.

Полный common-workload check выявил `one_pole_lowpass/baseline` Engine block 2.709 → 3.627 µs (+33.887%) при low-level compiled 2.681 → 2.662 µs и offline 229.150 → 232.712 µs. Это блокирует общий same-source verdict. В оба harness добавлен repeat/A/A только для диагностики этого workload; batch и required thresholds не меняются, regression не исключается.


## Приёмка ADR 0042 — named static `U64` initial

`EvalValue::U64` и identifier static evaluation реализованы. `stdlib/envelopes.ln::IDLE` используется в record initial; named literal/checked initial и reset проходят, runtime U64 arithmetic initial получает exact `E2100`/`SourceId`/span. Root debug/release — **589/589**, adapter — **27/27**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Performance gate 8A отдельно остаётся no-go. Финальный ADSR graph после named initial: 328/248 nodes и 3499/2867 working bytes в `None`/`Baseline`; итоговое сокращение от исходной реализации — 58.2%/55.0% nodes и 47.0%/39.6% working bytes.



## Финальный отчёт и разблокировка 8B

Все implementation slices и performance corrective завершены. Scoped baseline/HEAD harness соответствует ADR 0044; required Engine A/A — 6/6 у каждого run, дополнительная one-pole диагностика доводит total до 8/8. Baseline parity — 28/28, HEAD — 30/30; все общие graph identities и code sizes совпадают.

Same-source `source_dsp_stress_16`: p50 236.275 → 230.339 µs (`None`, −2.512%) и 238.649 → 229.151 µs (`Baseline`, −3.980%); offline 17.529 → 17.120 ms и 18.185 → 16.900 ms. Absolute budgets и 5% gates пройдены. Accepted same-source workload соответствует 7G.6; дополнительный micro max-check является диагностикой, а не новым hard gate.

Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored. `tests/envelopes.rs` — 19/19, `tests/record_feedback.rs` — 15/15. Root/adapter fmt, Clippy `-D warnings`, doctests, rustdoc и `git diff --check` зелёные. Изменения остались в разрешённом allowlist; dependencies/toolchain/CI не менялись, commits/push не выполнялись.

Финальные measurements, timing-noise ограничения, compile/create и resource tables находятся в основном stage document. **Задача 8A закрыта; следующий production-этап — 8B по отдельной задаче и allowlist.**
