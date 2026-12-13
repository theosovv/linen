# 0035. Lazy pure regions как самостоятельный semantic contract и отказ от `FusedBlock`

- Статус: принят и реализован в corrective 7G.2; заменяет ADR 0032. Независимая semantic/verifier/generated приёмка и фактические результаты зафиксированы в stage report 7G.2.
- Дата: 2026-12-13.
- Связанные документы: `SPEC.md` 0.20.0 §4.8.8, §5.17, §7, §9 (7G.2), §10.2; ADR 0004, 0005, 0009, 0029, 0030, 0031 и 0037.

## Контекст

ADR 0032 объединил три разных решения: typed optimizer transforms, lazy pure regions и `FusedBlock`. Аудит commit `3ef1ac8890011fd45225779ed492681c255c68d7` подтвердил функциональную базу, но не подтвердил execution-пользу fusion.

`FusedBlock` меняет только layout списка инструкций. VM повторно вызывает `execute_pure_instruction` для каждой nested instruction, сохраняя per-operation `match`, промежуточные register-buffer writes и дополнительный nested dispatch. Arithmetic count и buffer traffic не уменьшаются; большинство audited source workloads замедляются. Этот WIP artifact не является выпущенным стабильным bytecode ABI.

Lazy select решает другую задачу: он исключает невыбранное чистое вычисление при доказанном отсутствии observable effects. Его семантика должна приниматься отдельно от optimizer layout и будущего execution backend.

## Варианты

1. Сохранить ADR 0032 целиком и продолжать наращивать nested fused groups. Не устраняет per-node buffers и dynamic dispatch. Отклонено.
2. Удалить вместе с fusion и lazy regions. Теряет независимо полезную семантику и существующий numeric coverage. Отклонено.
3. Скрыть выбор native algorithm вместо source execution. Нарушает explicit imports и запрет hidden substitution. Отклонено.
4. Сохранить typed transforms и lazy regions, удалить `FusedBlock`, а общую execution problem решать отдельным kernel/backend этапом. Выбрано.

## Решение

### Самостоятельная lazy semantics

Сохраняются builtins:

```text
lazy_select32(condition: Bool, when_true: Sig, when_false: Sig): Sig
lazy_select64(condition: Bool, when_true: Sig64, when_false: Sig64): Sig64
lazy_select_u64(condition: Bool, when_true: U64, when_false: U64): U64
```

Condition вычисляется первым ровно один раз. Во время каждого frame исполняется только selected branch. Это не short-circuit для checked/stateful expressions: lowering обязан доказать, что все nodes обеих regions рекурсивно `Pure` и что region не переносит eager roots наружу. Иначе используется обычный eager `select*` с прежним left-to-right порядком обеих branches.

Разрешены constants, checked-at-compile lifts, arithmetic/conversions и pure math/compare/select/lazy select. `ensure_finite*`, `phase_step`, `phase`, feedback/state reads/writes, delay, `Pan` и любые checked/stateful/mutating operations вызывают eager fallback. Pure NaN/Inf arithmetic, unchecked narrowing и wrapping U64 operations сохраняют IEEE/typed semantics и сами не создают diagnostic.

Nested lazy regions допускаются. External inputs являются immutable shared values; branch-local temporaries не становятся инициализированными вне selected region. Function inlining сохраняет eager arguments, sharing и fresh per-call state. `OptimizationLevel::None` и `Baseline` исполняют одинаковую lazy semantics.

### IR, bytecode и verifier

`NodeOp::LazySelect`, `Instruction::LazySelect`, `LazyBlock` и `GroupOperand` остаются typed internal representations. Regions хранят ordered instructions и origins. Вложенные regions проверяются рекурсивно.

Verifier обязан отклонять до VM creation:

- non-pure instructions в любом nested region;
- unknown/uninitialized condition, input, output и destination registers;
- несовпадение result/destination types и malformed block output;
- origin count mismatch, unknown `SourceId`, invalid/out-of-bound/non-UTF-8-boundary spans и invalid nested origins;
- использование branch-local temporary как будто оно инициализировано вне region.

Debug stripping не меняет samples, state или первый diagnostic. Runtime poison/reset, absolute error frame, partitions и independent Engines сохраняют существующие contracts.

### Удаление fusion

Из `Baseline`, instruction/artifact model, verifier, VM и reuse logic удаляются:

- `src/bytecode/fuse.rs` и transform `fuse_pure_blocks`;
- `Instruction::FusedBlock`;
- fused-specific structural/origin verification;
- nested fused executor в `Vm::render_into`;
- fused-only reuse exclusions и fusion-specific tests.

Общий helper определения typed instruction output сохраняется в verifier, если он нужен `LazySelect`; его удаление вместе с fusion не должно ослабить initialization checks. `LazyBlock` не является заменой `FusedBlock`: он представляет только условно исполняемые pure regions.

Typed CSE, exact scalar forwarding, checked audio-register reuse и соответствующие resource/parity contracts ADR 0029/0030 сохраняются. Отсутствие fusion не разрешает новые register/state ресурсы вне checked budgets.

### Performance policy

ADR 0031/0034 больше не используют universal native/source 5% gate как deletion law. ADR 0037 определяет correctness, absolute workload и same-source regression gates. Benchmark 7G.2 публикует source/native и `Baseline`-versus-`None` как измерения, а не как скрытое semantic решение.

## Последствия

- Production artifact не содержит `FusedBlock` и nested fused executor.
- `lazy_select*` остаётся доступным только после самостоятельной semantic/verifier приёмки; numeric formulas и public eager `select*` не меняются.
- `OptimizationLevel::None` остаётся semantic oracle. Optimized/unoptimized samples/PCM сравниваются bitwise, diagnostics и первый error frame — точно.
- Record feedback/RBJ, `FrameKernelIr`, backend selection и native deletion остаются отдельными этапами 7G.3–7G.6.
- Stable serialized bytecode ABI, JIT/AOT, SIMD, fast-math и reassociation этим решением не добавляются.

## Проверка

- Selected-only execution для всех widths; condition first; nested true/false regions и external immutable inputs.
- Eager fallback для `ensure_finite*`, `phase_step`, phase/state, delay, `Pan` и mutation, включая eager errors в невыбранной branch.
- Unchecked pure NaN/Inf/overflow в невыбранной branch не вызывает error; обязательная checked path сохраняет code/kind/`SourceId`/primary и secondary spans/label order/absolute frame.
- Optimized/reference bitwise samples и PCM на fixed/generated corpus, partitions, variable blocks, reset/poison, debug stripping, fresh/shared state и independent Engines.
- Malicious typed/verifier/origin cases, checked resources exact/over и zero new steady-state allocations.
- Полный debug/release/general/static/doctest/rustdoc набор и migration benchmark с absolute timings, environment, A/A noise и optimizer-mode reporting.
