# Corrective 7G.6 — Native deletion, explicit-import break и pre-8A acceptance

- Статус: завершено 2026-12-14; implementation commit `e0db04e39a14e97180014dd1177306ac9fd69f8a`, clean pre-8A acceptance пройден.
- Источники: `SPEC.md` 0.23.0 §5.20, §8, §9 (7G.6), §10.2; ADR 0034, 0037, 0039.
- Входной HEAD: `1cf205b`, ветка `stage-7G`, чистое рабочее дерево.
- Accepted same-source baseline: implementation commit `a81a1f5b3b1133d684ad761988645779584f2727` на текущем reference host.
- Пользователь разрешил полный production diff и два локальных commit без push: implementation, затем финальная документация/приёмка.

## Задача

1. Зафиксировать pre-deletion correctness/performance evidence и сохранить все 13 native algorithms как independent test-only oracles без вызовов production DSP.
2. Перевести valid fixtures, generated programs, examples и source-level tests на explicit imports `stdlib/{mixing,oscillators,filters,random}.ln`, пересчитывая ожидаемые SourceIds/spans per fixture.
3. Удалить algorithm-specific BuiltinId/descriptors, Typed/IR/bytecode/lowering/verifier/codegen/VM paths, legacy kernel expansion, native production DSP и `stdlib/native/*.ln`.
4. Сохранить общие arithmetic/conversions/math, compare/select/lazy select, `phase`/`phase_step`/`sample_rate`, bounded delay, scalar/record feedback, stereo/output и execution/resource mechanics.
5. Добавить exact `E2102` regressions для каждого удалённого unqualified name; сохранить остальные positive/negative/boundary checks через canonical source или общие Kernel operations.
6. Обновить adapter/benchmarks, выполнить полный root/adapter debug/release/static/doctest/rustdoc corpus и post-deletion absolute/same-source gates.
7. Создать implementation commit, повторить clean commit-bound acceptance, затем записать фактический report и создать финальный documentation commit. Не выполнять push.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`;
- `src/main.rs`, `src/diagnostic.rs`, `src/render/**`, `src/sema/**`, `src/ir/**`, `src/bytecode/**`, `src/vm/**`, `src/dsp/**`, `src/kernel/**`;
- `stdlib/**`, `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`;
- `backends/frame-kernel-cranelift/**`.

Production-код разрешён только для перечисленного deletion/migration scope. Root `Cargo.toml`/`Cargo.lock`, toolchain и CI не меняются; новые dependencies запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Source prelude, compiler redirects, native aliases/fallback, сохранение old unqualified compatibility или hidden algorithm substitution.
- Изменение Core/CLI reference default, adapter target-based `Auto`, CLI arguments, WAV/PCM и provider conflict rules.
- Fast-math, reassociation, FMA contraction, numeric width/tolerance changes, повышение timing thresholds или удаление/ослабление не связанных проверок.
- Events/ADSR/PM/voices/probes, 8A+, SIMD/AOT/cache/serialization/stable ABI/hot reload, новые target profiles и package infrastructure.
- Рефакторинг соседних модулей и переписывание historical acceptance results.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Explicit-import break | Каждое из 13 удалённых unqualified names получает `E2102` с entry SourceId и exact callee span | Буквальные source offsets |
| Canonical source | Все valid fixtures/examples/generated programs используют явные family imports и компилируются | Per-fixture census и analytic/native vectors |
| Native deletion | В production отсутствуют algorithm BuiltinIds/descriptors, NodeOp/Instruction variants, VM states, DSP и legacy expansions | Source census и compile-time exhaustiveness |
| Numeric/diagnostic/state | Samples/PCM, errors/origins/frame, reset/poison/partitions/state isolation | Independent formulas/fixed vectors в `test-support/reference`, без production DSP |
| Remaining Kernel | Delay/feedback/phase/math/conversions/select/stereo и malformed IR/bytecode checks сохраняют покрытие | Hand-built general-purpose operations и analytic values |
| Backend/hosts | Reference VM, safe oracle и Cranelift adapter проходят общий source corpus, offline/realtime parity | Независимые samples/PCM и common Engine contracts |
| Resources/allocations | Exact/over limits, checked memory, zero steady-state render/reset/callback allocations | Independently checked sizes и allocation counter |
| Performance | `None`/`Baseline`, absolute p50/p99/offline budgets, valid A/A и same-source сравнение с `a81a1f5` | ADR 0037 thresholds и accepted baseline |

Independent transcendental tolerance остаётся `2e-5 + 2e-5*abs(expected)`; same-target source/VM/kernel parity остаётся bitwise там, где это уже зафиксировано. Любой correctness/absolute/same-source no-go останавливает completion и оставляет 8A заблокированной; thresholds не изменяются.

## Критерии приёмки

- [x] 13 algorithm builtins/native mirrors и все production implementation paths удалены.
- [x] Old unqualified calls получают exact ordinary `E2102`; source prelude/redirect отсутствуют.
- [x] Все fixtures/examples/generated programs используют explicit canonical imports; diagnostics пересчитаны per fixture.
- [x] Independent test-only algorithms не вызывают production algorithm code.
- [x] Full functional/backend/resource/allocation/static/doctest/rustdoc corpus зелёный в debug/release без ignored tests.
- [x] Absolute realtime/offline stress и same-source regression gates пройдены на reference host.
- [x] Implementation commit и clean measurements выполнены; report содержит commands/totals/timings/environment/limitations.
- [x] SPEC/ADR/AGENTS/README/roadmap отмечают 7G.6 завершённым и следующим только 8A; финальный documentation commit создан без push.

## Обязательные команды

```bash
cargo test --test compatibility --test differential --test properties --test migration --locked
cargo test --test frame_kernel --test kernel_verify --test kernel_properties --test kernel_state --test kernel_stress --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo fmt --check
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked
cargo test --doc --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
LINEN_BACKEND_BENCH=1 cargo bench --manifest-path backends/frame-kernel-cranelift/Cargo.toml --bench backend --locked
git diff --check
# После implementation commit: повторить release benchmarks и проверить clean tree.
```

## Зафиксированная pre-deletion evidence

- Clean `1cf205b`, Linux x86-64, AMD Ryzen 9 7945HX, Rust 1.99.1, 48 kHz/128 frames; 256 warmup/4096 measured stress blocks, 5 warmup/31 measured micro series.
- Supported Engine `None`: p50/p95/p99 468.986/515.291/586.529 µs, offline 35.996 ms, A/A block/offline 1.653%/1.154%.
- Supported Engine `Baseline`: p50/p95/p99 468.987/491.545/607.902 µs, offline 34.686 ms, A/A block/offline 1.126%/1.788%.
- Оба absolute budgets и A/A пройдены. Accepted 7G.5 reference point остаётся `a81a1f5b3b1133d684ad761988645779584f2727`.

## Отчёт об исполнении

Финальный результат: [`stage-07g6-native-deletion-explicit-import.md`](../stages/stage-07g6-native-deletion-explicit-import.md). Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored. Clean CPU-pinned benchmark на `e0db04e` подтверждает supported Engine p99 311.075/347.881 µs, offline 17.882/18.059 ms в `None`/`Baseline`; все required Engine A/A, absolute и same-source gates пройдены. Следующий этап — только 8A по отдельной задаче. Два локальных commit созданы без push.
