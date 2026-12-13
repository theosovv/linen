# Corrective 7G.5 — Production execution и canonical source migration

- Статус: реализация по `SPEC.md` 0.23.0 и ADR 0039.
- Источник требований: `SPEC.md` §5.20, §9 (7G.5), §10.2; source-first спека §4–§8.
- Связанные ADR: 0027, 0028, 0030, 0034, 0036, 0037, 0038, 0039.
- Точный task/allowlist: `docs/development/tasks/stage-07g5-production-execution-canonical-source.md`.
- Блокирует: 7G.6 и 8A.

## Контекст и входная точка

Входной HEAD — `d2a3ace` на `stage-7G`, чистое рабочее дерево. 7G.4 выбрал Cranelift candidate по общему `FrameKernelIr` и commit-bound absolute budgets. Safe interpreter отклонён как production candidate. Spike зависит от Core, native-only instructions пока отклоняются kernel lowering, а все source algorithms кроме `gain` ещё не признаны canonical.

Пользователь поручил агенту полный этап, выбрал Core executor contract + отдельный adapter, adapter compiled default на x86-64, generic lowering legacy builtins и один финальный локальный commit без push.

## Ожидаемый результат

- Reference Core/CLI и adapter-created Cranelift/reference Engines используют общий preallocated block contract.
- Adapter `Auto` выбирает Cranelift только на x86-64 Linux и reference на других targets; explicit Cranelift errors не получают fallback.
- Все old builtin instructions и canonical source algorithms исполняются одним universal scalar/state IR.
- Все 13 inventory algorithms canonical source, public examples/FM building blocks используют explicit stdlib imports.
- Offline/realtime parity, diagnostics, reset/poison/state atomicity, checked resources и zero steady-state allocations подтверждены.
- Absolute/same-source performance evidence и полный debug/release/static набор зафиксированы на финальном commit.

## Объём и нецели

Разрешены Core Engine/executor/kernel/realtime boundaries, отдельный production adapter, source/examples/docs и test/benchmark support согласно task allowlist. Root manifests/toolchain/CLI и historical reports не меняются.

Core/CLI compiled default, native deletion, explicit-import break, hidden fallback, algorithm-specific compiled helpers, SIMD/fast-math/AOT/cache/stable ABI, новые targets и 8A+ не входят в этап.

## Порядок реализации

1. [x] Изучены контракты, фактический Engine/spike/stdlib/tests; согласованы API/default/dependency и commit policy.
2. [x] Приняты SPEC 0.23.0, ADR 0039 и точный task.
3. [ ] Реализованы Core executor и supported adapter selection/Engine integration.
4. [ ] Реализован universal legacy lowering с numeric/diagnostic/state parity.
5. [ ] Подключены offline/realtime, canonical examples и обновлён inventory.
6. [ ] Добавлены correctness/resource/allocation regressions и выполнены focused suites.
7. [ ] Выполнены полный debug/release/static набор и release measurements.
8. [ ] Создан финальный commit, повторены clean commit-bound benchmarks и записан фактический результат.

## Матрица проверки

| Область | Обязательные случаи | Oracle |
|---|---|---|
| Backend selection | Core/adapter defaults, explicit Reference/Cranelift, target/errors | Explicit config outcomes |
| Legacy/source algorithms | 13 algorithms, old unqualified calls, None/Baseline, safe/compiled/VM | VM и independent analytic/reference vectors |
| Diagnostics/state | Frequency/position/value/state, origins, first error, unchanged failed state | Existing renderer и independent state machines |
| Engine/hosts | Fresh/shared/two/owned, partitions/reset/poison, WAV/fake callback | Reference Engine/offline output |
| Resources/allocations | Exact/over, create/render/reset/callback, code/working/delay costs | Checked arithmetic и allocation counter |
| Performance | Stress 16, compile/create/VM/E2E, p50/p95/p99, A/A, same-source | ADR 0037 budgets на reference host |

## Фактические результаты

Реализация и приёмка ещё не завершены. Фактические команды, totals, defects, timings и ограничения будут записаны после выполнения; этот статус не является acceptance claim.
