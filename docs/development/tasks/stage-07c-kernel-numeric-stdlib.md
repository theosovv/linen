# Задача 7C — Kernel/numeric/stdlib decision gate

## Контекст

- Этап: 7C после полностью завершённого 7B.
- Требования: `SPEC.md` 0.13.0 §4.5, §4.14, §5.13–§5.16, §7, §9 (7C), §10.2 и §13–14.
- Решения: ADR 0024 (`f64` phase/fused PM) и ADR 0025 (inventory/stdblib/shadowing).
- Baseline HEAD: 7B, clean branch `stage-7C`; historical report — 395 integration + 6 allocation tests, фактический pre-change aggregate — 397 + 6 = 403.
- SourceMap/resolved IDs/origins/determinism/resources сохраняются; package/registry/host capabilities не затрагиваются.

## Задача

Принять numeric и Kernel/stdlib decisions, составить полный текущий DSP inventory, добавить `stdlib/mixing.ln` с dual `gain`/`mix`, разрешить source-order builtin shadowing и доказать source/native behavior через independent acceptance.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`;
- `docs/**`;
- `stdlib/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- только production-файл `src/sema/check.rs` для удаления builtin-name collision и source-order user-function resolution.

Другие production files, Cargo manifests, dependencies и toolchain запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Native deletion, canonical stdlib switch и массовая migration 7G.
- Phase type, generic numeric representations, `f64` Sig и oscillator/filter/noise migration.
- Новые DSP/IR/bytecode/VM operations, PM/ADSR/events/voices/probes implementations.
- `ExecutableProgram`/`Engine`, realtime backend, optimizer, `render`/`play`/`inspect` API/CLI.
- Package manager, manifests, registry, special stdlib resolver, implicit prelude imports.
- Placeholders, ignored tests, dependencies, toolchain updates и ослабление прежних numeric tolerances.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| §5.15 numeric gate | Review representation/conversion/wrap/PM/reset/nonfinite/profile decisions | ADR 0024 и существующие analytic vectors |
| §5.13 inventory | Каждый builtin/core primitive имеет implementation/contract/state/numeric/use/layer/oracle/performance fields | Фактические descriptors/NodeOps/tests/fixtures |
| §4.5 shadowing | До/внутри declaration — builtin, после — user; qualified source calls; duplicate users остаются ошибкой | Explicit TypedExpr kinds, exact codes/SourceIds/spans и audio |
| §5.13/ADR 0025 `gain` | Source/native и analytic samples, types, roots/resources | `input * amount`, independent sine formula и native baseline |
| §5.13/ADR 0025 `mix` | Balance boundaries, source/native graph/audio, nonfinite first error | `a * (1 - balance) + b * balance` и explicit vectors |
| §4.14 import policy | Explicit `stdlib/mixing.ln`, builtin-only prelude, source-order permutations | Structural outcomes и exact diagnostics |
| §7.4/§10.1 execution | Blocks `1/3/64/128/256`, variable partitions, reset, debug stripping, zero allocations | Repeated exact output и allocation counter |
| Real CLI | check/run видимого source set, WAV и repeated processes | Independently decoded PCM/analytic samples |

Audio tolerance: `2e-5 + 2e-5 * abs(expected)` для analytic transcendental comparisons. Native/source, pure arithmetic, NodeOps/resources, diagnostics, partitions/reset и PCM сравниваются точно в заявленном same-target profile. Production function не вычисляет собственный expected.

## Критерии приёмки

- [x] Приняты ADR 0024/0025 и полный inventory.
- [x] `stdlib/mixing.ln` реально импортируется и содержит `gain`/`mix` без placeholders.
- [x] Source-order shadowing работает; native builtins сохранены.
- [x] Для всех source candidates записаны baseline/oracle/numeric/state/error/performance acceptance.
- [x] Initial slice проходит analytic/differential/partition/reset/nonfinite/resource/CLI checks.
- [x] Определены layout/naming/prelude/versioning/alternatives/backend profiles и future primitive boundaries.
- [x] Старые valid programs не меняют behavior; intentional collision-rule expansion записан в SPEC/CHANGELOG.
- [x] Полный debug/release/general DoD запущен и прошёл; документация обновлена по факту.

## Обязательные команды

```bash
cargo test --test stdlib --locked
cargo test --test oscillators --locked
cargo test --test modules --locked
cargo test --test cli --locked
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

## Отчёт об исполнении

Завершено 2026-12-11. Изменённые files ограничены allowlist; добавлены ADR 0024/0025, полный inventory, `stdlib/mixing.ln`, 12 stdlib tests, один CLI и один allocation test. Review-доработка закрыла exact signed/zero и nonfinite `gain` vectors, stateful sharing/fresh state, точный analytic PCM и противоречие §4.14. Финальный debug/release aggregate — **410 integration + 7 allocation tests (417 total)**, 0 failed/ignored. Focused/static/doctest/rustdoc/diff checks прошли. Подробные oracles, команды, исправления test-side ошибок и ограничения записаны в `docs/development/stages/stage-07c-kernel-numeric-stdlib.md`.
