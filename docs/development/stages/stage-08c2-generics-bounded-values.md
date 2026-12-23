# Подэтап 8C.2 — Compile-time generics и bounded values

- Статус: **завершён 2026-12-19** по `SPEC.md` 0.33.0 и ADR 0046–0047; следующий production подэтап — **8C.3** по отдельной задаче и allowlist.
- Источники: `SPEC.md` §4.9, §4.11, §5.10, §6.2, §9 (8C), §10; ADR 0046–0051, прежде всего ADR 0047.
- Задача и allowlist: [`stage-08c2-generics-bounded-values.md`](../tasks/stage-08c2-generics-bounded-values.md).
- Входное состояние: preparatory 8C.1 и independent event/control oracle завершены; production generics/bounded values/events отсутствовали.

## Реализовано

- Explicit и inferred type/const generic arguments с полной мономорфизацией inline source functions, включая exported generic functions, expected-result inference, nested closing `>>` и zero-argument constructors с обязательными explicit types.
- Interned typed `Seq`/`Store`/`Events`/`Timed`/`Option` types, compiler-recognized `None`/`Some(T)`, runtime records/variants с checked tags и `Timed.at`/`Timed.payload` projections.
- Fixed logical ABI для scalar/record/variant/container layouts с checked arithmetic, zero-sized values и checked capacity overflow.
- Immutable `Seq` с left-to-right single evaluation и sharing, dynamic checked `seq_get`, preallocated mutable `Store` со static initial, fresh identity, checked `store_get`/`store_set`, returned stored value и deterministic reset.
- First-touch Store checkpoints: failed frame откатывает current Store state, committed предыдущих frames сохраняется; reset восстанавливает initial без steady-state allocations.
- `event input`/`event output`/`event stream` с resolved `StreamId`, entry-only external declarations, deterministic metadata и `Events<T, N>` payload/capacity validation.
- `max_event_memory_bytes` в `RenderConfig`/`EngineConfig`/`VmConfig`, source-free `E4013`, combined non-delay VM + event logical memory через `E4005`.
- `E2100`, `E2103`, `E2307`–`E2311`, `E4005`, `E4010`, `E4013` с required SourceId/span/sample metadata и inner-to-outer origins.

Execution проходит через общий source → typed graph → IR → typed bytecode → verified executable path. VM, safe `FrameKernelIr` interpreter и Cranelift adapter сохраняют samples, checked Store state, первый diagnostic и resource outcomes. Runtime generic ABI, heap collections и steady-state allocation paths отсутствуют.

## Независимые проверки

- `tests/bounded_values.rs`: **22 fixed/generated integration tests** для generic inference/export, nested layouts, zero/exact/over capacities, static/runtime Seq, Store state/reset/isolation, Timed positions, event declarations, resources, optimizers, debug stripping и lazy fallback.
- `backends/frame-kernel-cranelift/tests/bounded.rs`: **3 backend tests** для samples, reset, bounds identity/origin и partition parity.
- `src/vm/execute.rs` и `src/kernel/state.rs`: **2 unit regressions** для failed-frame Store rollback с сохранением prior commit.
- `tests/allocations.rs`: **1 allocation regression** для bounded render/reset без steady-state allocations.
- Expected задаются hand-written layouts, explicit samples/state transitions, independent capacity formulas и exact diagnostic code/SourceId/span/sample index; production function не является собственным oracle.

Покрыты `None`/`Baseline`, variable blocks, debug stripping, two Engines, static initial rejection, zero-sized values, malformed IR/kernel Store descriptors, nested generic syntax, eager lazy fallback и capacity `2^53` для zero-sized payload.

## Фактические результаты

- Root debug: **683/683**, root release: **683/683**, 0 failed/ignored.
- Adapter debug: **32/32**, adapter release: **32/32**, 0 failed/ignored.
- Root serial allocation suite: **16/16**.
- `cargo fmt --check`, root/adapter Clippy `-D warnings`, doctests и rustdoc проходят.
- `git diff --check` проходит. Новых dependencies, toolchain или CLI contract changes нет.

## Исправленные дефекты

- Const closing `>` больше не разбирается как comparison; nested `>>` поддержан без изменения operator paths.
- Expected-result inference ограничен generic definitions, поэтому прежние non-generic parameter secondary spans сохраняются.
- Structured runtime projection возвращает unknown value вместо panic; dynamic bounded variant match отклоняется `E2310` до 8C.3, а прежние graph-construction matches сохранены.
- CSE/remapping Store initial leaves, active/inactive variant zero leaves и lazy NodeId lookups исправлены.
- Store bounds сохраняют resolved Store identity; Store rollback и pre-frame checkpoint accounting добавлены на всех execution paths.
- Store creation в lazy candidate использует eager fallback без panic; large zero-sized capacity использует checked U64 arithmetic без artificial `2^53−1` capacity limit.

## Оставшиеся ограничения

- Bounded CFG folds/each, inline reducers и selected-arm runtime `match` назначены 8C.3.
- Host event dispatch, `emit`, current events, policies, EventReport/Trace и mutation budget назначены 8C.4.
- `Scheduler`, notes/automation/trigger APIs, source sequencer и integrated performance acceptance назначены 8C.5–8C.8.
- Runtime generic values/closures, user generic type declarations, unbounded collections, MIDI, voices и full DSP-frame rollback не добавляются.

Все критерии приёмки 8C.2 выполнены. Следующая работа — **8C.3** по отдельной задаче и allowlist.
