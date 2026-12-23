# Подэтап 8C.3 — Bounded CFG folds/each и runtime match

- Статус: **завершён 2026-12-20** по `SPEC.md` 0.34.0 и ADR 0046–0048; следующий production подэтап — **8C.4** по отдельной задаче и allowlist.
- Источники: `SPEC.md` §4.11, §5.13, §7.12, §9 (8C), §10; ADR 0046–0048; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §8C.3.
- Задача и allowlist: [`stage-08c3-bounded-cfg.md`](../tasks/stage-08c3-bounded-cfg.md).
- Входное состояние: production 8C.2 был завершён; bounded loops, inline reducers и selected-arm runtime match отсутствовали.

## Реализовано

- Inline-only `(parameters) => expression` reducers с inferred `BindingId`/types, lexical captures и запретом escaping runtime values. `fold_seq`/`fold_events` read-only; `each_seq`/`each_events` имеют только internal effect result без public source `Unit`.
- Structured bounded CFG в IR, typed bytecode и `FrameKernelIr`: loop index, multi-leaf accumulator, preallocated `next` registers, multi-output arm regions и result projections. Code/resource size тела не зависит от capacity; runtime closures и iteration allocations отсутствуют.
- Preallocated indexed `Seq` storage в reference VM, safe state и Cranelift helpers. `seq_get` использует checked dynamic index вместо цепочки selects; sequence elements сохраняют left-to-right single evaluation и sharing.
- Read-only folds, ascending effect iteration, structured accumulators, nested loops и exhaustive selected-arm runtime match для nominal variants, nested patterns и `Option<T>` с `None`/`Some(T)`.
- Рекурсивные sema/IR/bytecode/kernel read-only и layout checks, unified top-level+nested diagnostic origin indices, reset, first-touch Store rollback и checked loop-frame memory. Sequential frames используют maximum active bytes, nested frames складываются.
- `None`/`Baseline` сохраняют samples и первую ошибку: optimizer и audio buffer reuse не переупорядочивают structured CFG. Debug stripping удаляет origins, сохраняя source index count и behavior.

## Независимые проверки

- `tests/bounded_cfg.rs`: **22 fixed/generated integration tests** для empty/single/multiple, structured accumulators, Option/nested patterns, selected-arm errors/effects, nested loops, event declarations, stateful iteration, exact/over resources, malformed verifiers и capacity-independent body size.
- `backends/frame-kernel-cranelift/tests/bounded_cfg.rs`: **5 backend tests** для scalar/stateful folds/each, selected-arm origins, Option и nested loops.
- `src/vm/execute.rs`: **1 unit regression** для rollback к prior committed frame после ошибки во время loop.
- `tests/allocations.rs`: **1 allocation regression** для bounded CFG render/reset на reference VM и safe interpreter.
- Expected задаются hand-written samples, naive ascending recurrences и exact diagnostic code/SourceId/span/sample index. Generated folds используют fixed vectors; production function не является собственным oracle.

Покрыты `None`/`Baseline`, block sizes `1/2/3/64/256`, debug stripping, nested delay/Store resources, malformed read-only and result-layout descriptors, late reducer errors и VM/safe/Cranelift parity.

## Фактические результаты

- Root debug: **707/707**, root release: **707/707**, 0 failed/ignored.
- Adapter debug: **37/37**, adapter release: **37/37**, 0 failed/ignored.
- Root serial allocation suite: **17/17**.
- `cargo fmt --check`, root/adapter Clippy `-D warnings`, doctests и rustdoc проходят.
- `git diff --check` проходит. Новых dependencies, toolchain или CLI contract changes нет.

## Исправленные дефекты

- Dynamic `seq_get` больше не разворачивается по capacity: indexed storage и remap всех `Seq` operands работают также при baseline buffer reuse.
- Nested variant payload нормализуется рекурсивно до union layout; malformed mixed constructors отклоняются до execution.
- Region-local/outer `NodeId` lookups, nested state IDs/counts и static Store initial используют checked global descriptors вместо sparse direct indexing.
- Nested source origins сохраняют reducer/arm spans и общий count после debug stripping; selected-arm checked failures получают точный primary span.
- Sequential loop frames учитываются по maximum active bytes, nested frames — по сумме; delay budget включает control regions.
- Runtime Option patterns и event declaration identifiers получили typed runtime/evaluator semantics без unknown constant bindings.

## Оставшиеся ограничения

- Host event input/output dispatch, `emit`, current-event identity/policies, EventReport/Trace и nonempty host batch population назначены 8C.4. В 8C.3 event loops работают с current-batch abstraction и пустыми pre-host batches.
- `Scheduler`, notes/automation/trigger APIs, source sequencer и integrated performance acceptance назначены 8C.5–8C.8.
- Runtime generic values/closures, user generic type declarations, unbounded collections, MIDI, voices и full DSP-frame rollback не добавляются.

Все критерии приёмки 8C.3 выполнены. Следующая работа — **8C.4** по отдельной задаче и allowlist.
