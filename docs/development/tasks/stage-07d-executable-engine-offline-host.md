# Этап 7D — полная реализация `ExecutableProgram`, `Engine` и offline host

- Статус: полная реализация и приёмка завершены 2026-12-11; следующий этап — 7E по отдельной задаче.
- Исполнитель: агент по явному пользовательскому поручению полной реализации 7D.
- Основной stage document: `docs/development/stages/stage-07d-executable-engine-offline-host.md`.
- Связанные ADR: `0027`, `0020`, `0005`, `0014`, `0021`.

## Контекст

- Corrective 7C.1 завершён; baseline HEAD зелёный: 416 integration + 7 allocation tests, 0 failed/ignored.
- Текущий `render` создаёт VM внутри монолитного offline loop, а `CompiledProgram` предоставляет публичные mutable artifacts.
- Пользователь выбрал полную реализацию вместо preparatory scaffold, sample-rate compile binding + creation check и `run` как совместимый alias `render`.
- Для сохранения dependency direction дополнительно разрешён реальный `src/engine.rs`.

## Задача

1. Обновить SPEC до 0.15.0, принять ADR 0027 и создать stage/task documents с compatibility/changelog записью.
2. Добавить opaque `ExecutableProgram`, `EngineConfig`, borrowing `Engine`, structured creation errors и executable compile facade.
3. Перевести offline WAV loop на Engine, сохранив legacy `render` как wrapper и добавив explicit `render_offline`.
4. Добавить `linen render`; сохранить `linen run` как alias без warning или изменения существующих flags/stdout/diagnostics/exit codes.
5. Добавить independent execution/config/error/reference/WAV/CLI/allocation tests и выполнить полный debug/release DoD.
6. Не оставлять временные заглушки и не объявлять 7D завершённым до фактической приёмки.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `src/engine.rs`, `src/api.rs`, `src/lib.rs`, `src/render/mod.rs`, `src/main.rs`;
- `tests/**`, `fixtures/**`, `test-support/**` по необходимости.

Другие production files, включая `src/vm/**`, `src/bytecode/**`, `src/dsp/**`, `src/ir/**`, `src/sema/**`, `src/syntax/**`, `src/render/wav.rs`, Cargo manifests/lockfile и toolchain, не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Audio device/`play`, realtime callbacks, events, voices, ADSR, PM, probes, analysis и inspection.
- Optimizer, source DSP migration/canonical switch, stable serialized bytecode, persistence loader или package infrastructure.
- Re-lowering/resampling при `create_engine`, новые language syntax/diagnostic codes, dependencies/toolchain.
- Удаление низкоуровневого `CompiledProgram`/VM test API, массовый refactor существующих tests или ослабление expected/tolerances.
- Placeholder success, `todo!()`, `unimplemented!()`, ignored tests и скрытые fallback.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| SPEC §5.8.1 executable | Single/module/provider compile; private validated ownership; debug stripping | Существующие verifiers и structural artifacts |
| ADR 0027 config | Valid/mismatch rates, zero block, block override, delay/VM limits | Explicit typed variants, codes, SourceId/spans и manual bytes |
| Engine blocks/state | Mono/stereo, empty/odd/oversized, partitions, reset, independent Engines | Analytic formulas/fixed vectors и absolute frame indices |
| Poison/errors | Dispatch failure, empty/nonempty retry, reset, offline localization | `VmRuntimeError` variants и exact `E4001` labels |
| Offline WAV | Explicit Engine host, legacy wrapper, mono/stereo, limits, I/O/flush | Independent PCM16 bytes и test-only reference |
| CLI §6.1 | `render`/`run`, flags/report/exit/atomic/repeated processes, `check` separation | Identical CLI results и independently decoded WAV |
| Allocations §10.1 | Separate compile/create/render regions, warmup, poison/reset | Thread-isolated counter; compile/create > 0, measured render/reset = 0 |
| Compatibility | Весь прежний corpus | Старые expected без ослабления |

Expected не вычисляется проверяемым Engine/offline host. Audio использует analytic/test-only reference; diagnostics проверяют structured code, SourceId, primary/secondary spans и frame. Allocation assertions и formatting находятся вне measured region.

## Критерии приёмки

- [x] Production execution использует один Engine path; offline renderer — его consumer.
- [x] Opaque executable и checked creation работают для single/module/provider sources.
- [x] Block/output/poison/reset/runtime diagnostics соответствуют существующему VM contract.
- [x] `render` и совместимый `run` создают прежний WAV; `check` не создаёт Engine.
- [x] Compile/create/steady-state render allocations измерены отдельно.
- [x] Нет placeholders, ignored tests, новых dependencies или future-stage APIs.
- [x] Focused/general/debug/release/static/doctest/rustdoc checks фактически прошли.
- [x] Документация и фактические результаты обновлены по факту.

## Обязательные команды

```bash
cargo test --test engine --locked
cargo test --test wav --locked
cargo test --test cli --locked
cargo test --test reference --locked
cargo test --test compatibility --locked
cargo test --test differential --locked
cargo test --test properties --locked
cargo test --test allocations --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

## Отчёт об исполнении — 2026-12-11

- Изменённые files ограничены allowlist; добавлены `src/engine.rs`, `tests/engine.rs`, ADR 0027 и stage/task documents. Другие core modules, dependencies и toolchain не изменялись.
- Реализованы opaque executable, borrowing preallocated Engine, checked creation, single/module/provider compile, explicit offline host и совместимые `render`/`run`. Legacy low-level API сохранён и его renderer переведён на Engine.
- Добавлены 15 integration tests: 10 Engine, 3 CLI, 1 independent reference PCM и 1 generated partition/reset property; добавлен 1 separate allocation test. Существующие tests не удалены, не ослаблены и не игнорируются.
- Все focused checks, полный debug/release corpus, fmt/clippy/doctest/rustdoc и diff checks прошли. Каждый full profile — **431 integration + 8 allocation tests (439 total)**, 0 failed/ignored.
- Placeholders и `todo!`/`unimplemented!` отсутствуют. Preexisting production defects не обнаружены.
- Ограничения: fixed executable sample rate, continuous Engine stream, нестабильный Rust API, отсутствие timing benchmarks и всех future 7E+ features. Полный фактический отчёт находится в основном stage document.


## Post-review erratum — 2026-12-12

Исходный отчёт выше сохранён как историческая запись. В действительности 7D добавил 16 integration tests: 10 Engine, 4 CLI, 1 reference PCM и 1 generated property. Независимый debug-запуск audited HEAD дал 432 integration + 8 allocation = 440 вместо записанных 431 + 8 = 439. Подробности и текущая приёмка находятся в [`../stages/stage-07d-executable-engine-offline-host.md`](../stages/stage-07d-executable-engine-offline-host.md) и [`../stages/stage-pre-7e-corrective.md`](../stages/stage-pre-7e-corrective.md).
