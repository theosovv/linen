# Этап 8B — Phase modulation

- Статус: **завершено 2026-12-17** по `SPEC.md` 0.30.0 и ADR 0045; полный root/adapter DoD и performance gate пройдены. Следующий этап — 8C по отдельной задаче.
- Источники: `SPEC.md` §4.8.7, §4.10, §5.15, §7.11–§7.12, §8, §9 (8B), §10; ADR 0006, 0009, 0024, 0030, 0034, 0037, 0040, 0041, 0044 и 0045.
- Основной stage document: `docs/development/stages/stage-08b-phase-modulation.md`.
- Входное состояние: ветка `stage-8B`, 8A завершена; source oscillators, ADSR, общие typed execution и scalar/record feedback работают, PM отсутствует.

## Задача preparatory slice

1. Детализировать PM contract в `SPEC.md` и принять ADR 0045: source name/signature, PM против true FM, units, numeric operation order, errors/state protection, reset/retrigger, feedback и aliasing.
2. Добавить независимые `PmSine`/`PmPair` oracles и explicit analytic vectors, не вызывающие production algorithm.
3. Добавить source-level positive/negative/boundary/compatibility tests и fixtures для stationary pair, modulator envelope и explicit one-sample operator feedback.
4. Подготовить root/adapter allocation/backend coverage и real `pm_two_operator` benchmark workload без изменения execution semantics.
5. Запустить preparatory acceptance, зафиксировать точные expected failures и оставить production source function человеку. Не объявлять 8B завершённой.

## Разрешено менять

Пользователь подтвердил следующий allowlist:

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`;
- `stdlib/oscillators.ln`;
- `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`;
- `backends/frame-kernel-cranelift/tests/**`, `backends/frame-kernel-cranelift/benches/**`.

В текущем agent slice production changes ограничены возможным mechanical scaffold в `stdlib/oscillators.ln`. Выбранная единственная заглушка — отсутствующий exported `pm_sine`; никакого fake DSP output, `todo!()`, `unimplemented!()`, ignored test или hidden fallback нет. `src/**`, adapter production code, `Cargo.toml`, lockfiles, toolchain и CI не меняются. Новые dependencies запрещены. Расширение allowlist требует отдельного согласования.

## Нецели preparatory slice

- Production-реализация `pm_sine`, заявка зелёного 8B DoD или переход к 8C.
- Fused PM builtin, новые IR/bytecode/VM/kernel operations и algorithm-specific native path.
- Event/voice API, runtime note-on retrigger, FM-01/FM-02 acceptance, MIDI, probes, FFT/spectrum, GUI и 8C–9C.
- True linear/exponential/through-zero FM, DX7 compatibility, oversampling, PolyBLEP PM и отдельный operator/feedback API.
- Новые dependencies, toolchain/CLI flags, stable bytecode ABI, package/registry infrastructure и рефакторинг соседних модулей.

## Контракт и независимые проверки

| Требование спецификации | Проверка | Независимый oracle |
|---|---|---|
| §4.10 source API | Qualified call, Float→Sig lifts, wrong types/arity, unqualified `E2102` | Явная сигнатура и source offsets |
| PM formula | Zero/nonzero/negative/high index, stationary samples, output-before-update | Direct `sin(2πphase + index*modulation)` и `PmSine` |
| Two-operator pair | Постоянные frequency/ratio/index, partitions, reset, None/Baseline | `PmPair` с двумя независимыми phase recurrences и closed-form stationary vectors |
| Modulator envelope | Time-varying index при независимых carrier/modulator phases | `reference::envelope::Adsr` + independent modulator/PM |
| Operator feedback | Initial zero, delayed previous output, nonzero amount и reset | Явная recurrence `m[n]=sine_mod[n]+amount*y[n-1]` |
| Numeric domain | Negative/zero/high frequency, negative/high finite index/modulation без clamp | Analytic formula и finite output/state invariants |
| Nonfinite/state protection | Каждый input, priority, late frame, exact SourceId/spans, checks перед `Phase` | Independent `PmError`, source offsets и instruction positions |
| State/execution | Reset, fresh/shared/two Engines, variable partitions, debug stripping, poison | Bitwise samples/PCM и exact diagnostics |
| Host/backend | VM/safe/Cranelift, offline/fake realtime, embedded CLI | Independent samples/PCM и common runtime errors |
| Resources | Одна phase state, exact/over limits, zero steady-state allocations | State counts, checked resource model и allocation counter |
| Performance | Real `pm_two_operator`, both optimizers, supported Engine, A/A и absolute budgets | Independent `PmPair` samples и ADR 0037/0044 methodology |

Expected не вычисляется production `pm_sine`. Diagnostic tests проверяют код, `SourceId`, primary byte span, inner-to-outer secondary chain и absolute frame. Новые ignored/flaky/network-dependent tests запрещены.

## Критерии приёмки preparatory slice

- [x] SPEC 0.30.0, ADR 0045, task/stage docs и changelog согласованы с выбранной семантикой.
- [x] Independent oracle и analytic fixed-vector tests проходят.
- [x] Новые production tests компилируются как Rust и достигают только документированной заглушки `pm_sine`.
- [x] Все прежние tests проходят без изменения expected; новые failures перечислены с фактическими counts.
- [x] Заглушка явно видна, fake output/ignored tests/Rust placeholders отсутствуют.
- [x] `cargo fmt --check`, Clippy, doctest и rustdoc проходят; общий test result не выдаётся за зелёный.
- [x] Отчёт различает preparatory acceptance и оставшийся production DoD; следующий этап остаётся 8B.

## Обязательные команды текущего slice

```bash
cargo test --test phase_modulation --locked
cargo test --test allocations --locked
cargo test --test cli --locked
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

Release tests, PM benchmark и полный production DoD выполняются после ручной реализации. Preparatory expected failures не классифицируются как accepted stage result.

## Оставшаяся реализация

1. Реализовать `stdlib/oscillators.ln::pm_sine` с checks-before-`Phase` и устранить единственную заглушку.
2. Завершить PM-specific diagnostics/backend/CLI/allocation/resource acceptance; при обнаружении production defect добавить minimal regression.
3. Запустить real PM benchmark, required A/A/absolute/same-source gates и полный root/adapter debug/release/static/doctest/rustdoc corpus.
4. Записать фактические totals и только затем обновить current-state как работающую функциональность и разблокировать 8C.

## Отчёт об исполнении

Preparatory slice завершён 2026-12-17. Root full debug census с `--no-fail-fast`: **595 passed, 12 expected failed, 0 ignored = 607**; adapter: **27 passed, 2 expected failed, 0 ignored = 29**. Root содержит **591 current pre-8B + 16 новых tests**; все 591 прежних tests и четыре новых independent/negative tests проходят. Все 27 прежних adapter tests проходят.

`tests/phase_modulation.rs` — **4 passed + 10 expected failed = 14**, root allocations — **14 + 1 = 15**, CLI — **52 + 1 = 53**. Adapter parity — **12 + 1 = 13**, adapter allocations — **4 + 1 = 5**. Все 14 failures достигают только отсутствующего qualified `oscillators.pm_sine` с `E2102`. Ни один test не игнорируется и не ослабляется.

Root/adapter fmt, Clippy `-D warnings`, doctests, rustdoc и `git diff --check` проходят. Release tests и PM benchmark не выполнялись. Полный фактический отчёт находится в основном stage document. Production `pm_sine`, полный 8B DoD и переход к 8C остаются следующей ручной работой.



## Production implementation и functional acceptance — 2026-12-17

Source `pm_sine` реализован пользователем по ADR 0045; агент исправил late-error test vector (`narrow(phase(1))`) и compilation-local `FunctionId` expectations после добавления новой source declaration. Все preparatory stubs устранены.

- `tests/phase_modulation.rs`: **14/14**; root allocations: **15/15**; CLI: **53/53**.
- Root debug/release: по **607/607**, 0 failed/ignored.
- Adapter debug/release: по **29/29**, 0 failed/ignored.
- Root/adapter fmt, Clippy `-D warnings`, doctests и rustdoc: PASS.
- Все numeric/diagnostic/state/backend/host/resource/allocation checks зелёные.

Дополнительный `pm-evolving-demo.ln` успешно проходит реальный offline render. Полный baseline/HEAD PM performance A/B запущен; окончательный отчёт и разблокировка 8C зависят от required A/A, absolute и same-source gates.



## Финальный performance verdict и закрытие задачи

Order-isolated current benchmark содержит **32/32 parity**, **8/8 required supported Engine A/A** и **30/30 common machine-code sizes** против baseline. `pm_two_operator` supported Engine p50/p99 — **4.749/7.124 µs** (`None`) и **4.749/5.937 µs** (`Baseline`), offline 200 ms — **325.320/325.319 µs**; все A/A и absolute budgets пройдены.

Same-source `source_dsp_stress_16`: `None` block/p50/offline изменились на **−11.903%/−4.112%/−9.847%**, `Baseline` — на **+2.714%/+0.975%/+2.251%**; все ниже 5% regression gate. Первый no-go (+5.715% offline) и последующая изоляция PM после общего corpus сохранены в основном stage report. Non-required one-pole diagnostic A/A 5.546% в одном row задокументирован как noise.

Root debug/release — по **607/607**, adapter — по **29/29**, 0 failed/ignored; static/doctest/rustdoc checks зелёные. **Задача 8B закрыта, следующий production-этап — 8C по отдельной задаче и allowlist.**
