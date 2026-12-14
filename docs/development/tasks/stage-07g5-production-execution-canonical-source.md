# Corrective 7G.5 — Production execution и canonical source migration

- Статус: завершено 2026-12-13; полный DoD и clean commit-bound acceptance приняты, следующий этап только 7G.6.
- Основной stage document: `docs/development/stages/stage-07g5-production-execution-canonical-source.md`.
- Источники: `SPEC.md` 0.23.0 §5.20, §9 (7G.5), §10.2; source-first спека §4–§8; ADR 0039.
- Входной HEAD: `d2a3ace`, ветка `stage-7G`, чистое рабочее дерево.

## Задача

1. Добавить owned preallocated `EngineExecutor` contract и сохранить reference Core/CLI defaults.
2. Продвинуть isolated Cranelift spike в supported adapter crate с `Auto`/`Reference`/`Cranelift` selection и общими Engine/offline/realtime APIs.
3. Расширить legacy algorithm instructions в общий `FrameKernelIr` без native calls/fallback и сохранить exact numeric/diagnostic/state behavior.
4. Объявить все 13 source inventory algorithms canonical, перевести public examples/FM building blocks на explicit imports и обновить inventory/docs.
5. Добавить полный correctness/resource/allocation/backend corpus и прогнать absolute/same-source gates ADR 0037.
6. Выполнить debug/release/static DoD, создать один финальный локальный commit без push и повторить clean commit-bound benchmarks.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`;
- `src/api.rs`, `src/engine.rs`, `src/lib.rs`, `src/realtime.rs`, `src/render/**`, `src/kernel/**`, при непосредственной необходимости `src/vm/**`;
- `stdlib/**`, `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`;
- `spikes/frame-kernel-cranelift/**` для переноса/удаления старого spike;
- новый `backends/frame-kernel-cranelift/**`, включая собственные `Cargo.toml`/`Cargo.lock`.

Root `Cargo.toml`/`Cargo.lock`, toolchain, CI, `src/main.rs`, `src/dsp/**`, `src/bytecode/**`, `src/ir/**`, `src/sema/**`, `src/syntax/**` и historical reports не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Core/CLI compiled default, CLI backend flags и dependency inversion/workspace-рефакторинг.
- Native deletion, удаление `stdlib/native`, source prelude, compiler redirect и explicit-import compatibility break (7G.6).
- Algorithm-specific compiled functions, native fallback или automatic fallback после lowering/codegen/create errors.
- SIMD, fast-math, reassociation, FMA contraction, numeric tolerance changes, AOT packaging, caching, serialization, stable ABI, hot reload и новые target profiles.
- Events/ADSR/PM/voices/probes, 8A+, package infrastructure и production-grade cross-platform realtime claims.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Executor/default selection | Core reference, adapter Auto/Reference/Cranelift, unsupported target, no error fallback | Explicit backend/config outcomes |
| Legacy lowering | Все old unqualified algorithms на VM/safe/compiled, endpoints/errors/reset | Existing VM и independent reference formulas |
| Numeric/diagnostics | Bitwise samples/PCM; exact code/kind/SourceId/spans/labels/frame | Independent fixed vectors и VM oracle |
| Atomic state | One-pole/RBJ invalid input/output/next, unchanged state, poison/reset | Independent naive state machines |
| Engine/hosts | Borrowing/owned/two Engines, offline WAV и fake callback parity | Root reference Engine/offline output |
| Resources/allocations | Exact/over limits, creation отдельно, render/reset/callback steady-state | Independently checked sizes и allocation counter |
| Canonical migration | Все 13 algorithms explicit source imports в public examples | Inventory census и real compile/render |
| Performance | None/Baseline stress, compile/create/VM/E2E, p50/p95/p99, A/A | ADR 0037 absolute thresholds и valid same-source baseline |

Expected не вызывает проверяемую implementation. Independent transcendental tolerance остаётся `2e-5 + 2e-5*abs(expected)`; same-target VM/kernel parity побитовый там, где существующий contract bitwise. Старые fixtures без canonical assignment не массово переписываются до 7G.6.

## Критерии приёмки

- [x] Core/CLI сохраняют reference default; adapter supported path имеет documented target-based Auto и explicit reference/Cranelift.
- [x] Все legacy и canonical source algorithms работают через общий IR без native/VM fallback.
- [x] Samples/PCM/diagnostics/state/reset/partitions/resources/allocations проходят общий corpus.
- [x] Offline и fake/realtime host используют adapter-created OwnedEngine через общий bounded path.
- [x] Все 13 algorithms отмечены canonical source; public examples используют explicit imports.
- [x] Absolute stress и same-source gates приняты либо no-go явно останавливает 7G.6.
- [x] Полный root/adapter debug/release/general/static/doctest/rustdoc набор зелёный.
- [x] Создан один локальный commit без push; clean commit-bound benchmarks и фактический report записаны.

## Обязательные команды

```bash
cargo test --test frame_kernel --test kernel_verify --test kernel_properties --test kernel_state --test kernel_stress --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo fmt --check
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked
cargo test --doc --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
LINEN_BACKEND_BENCH=1 cargo bench --manifest-path backends/frame-kernel-cranelift/Cargo.toml --bench backend --locked
# После финального commit: повторить оба release benchmark и проверить clean tree.
git diff --check
```

## Отчёт об исполнении

Завершено в commit `a81a1f5b3b1133d684ad761988645779584f2727` без push. Core executor и отдельный supported Cranelift adapter работают через общие Engine/offline/realtime contracts; legacy instructions раскрываются в общий IR, все 13 algorithms canonical source. Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored; fmt/clippy/doctest/rustdoc зелёные.

Clean commit-bound supported Engine stress: `None` p50/p95/p99 470.183/522.425/559.233 µs, offline 34.861 ms; `Baseline` 471.365/497.486/560.414 µs, offline 34.514 ms. Оба absolute budgets и все required Engine A/A пройдены; первый accepted source baseline зафиксирован. Migration benchmark имеет 13/13 parity, но 6/26 A/A и не принимается как baseline. Исправлены source one-pole Nyquist history и realtime error priority. Полный diff, commands, environment, compile/create costs, defects и limitations находятся в основном stage document.
