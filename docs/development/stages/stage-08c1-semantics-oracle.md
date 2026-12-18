# Подэтап 8C.1 — Event semantics, detailed ADR и independent oracle

- Статус: **завершён 2026-12-18** как preparatory semantics/ADR/oracle; production implementation не начата, следующий production подэтап — 8C.2.
- Источник требований: `SPEC.md` 0.32.0 §4.9, §4.11, §5.10, §5.13, §6.2, §7.12, §9 (8C), §10.
- Связанные ADR: 0046–0051.
- Точный task/allowlist: `docs/development/tasks/stage-08c1-semantics-oracle.md`.
- Блокирует: 8C.2 и все последующие 8C.x; 8D остаётся заблокированной полным 8C.

## Контекст

ADR 0046 определил расширенную архитектуру, но до production APIs необходимо закрыть конкретный generic syntax, fixed layout, начальные IDs, host ordering, mutation accounting, rollback и note/trigger boundaries. Независимая модель создаётся до production scheduler и не использует его как expected.

## Ожидаемый результат

Нормативный SPEC 0.32.0 и ADR 0047–0051 однозначно задают входные contracts 8C.2–8C.8. Test-only reference и fixed/generated corpus воспроизводят event/control semantics и проходят в debug/release одновременно со всем прежним corpus. Работающие language events этим результатом не заявляются.

## Объём и allowlist

Разрешены `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`, `docs/**`, `tests/**`, `fixtures/**`, `test-support/**` и test/benchmark scaffolds без production behavior. Выполняются только documentation и independent test-support/integration oracle changes.

Production `src/**`, `stdlib/**`, adapter production/tests, manifests, toolchain и CI не изменяются.

## Нецели

- Production generics/events/scheduler/sequencer и public placeholder APIs.
- Expected failures, ignored tests, dependencies и benchmark/performance acceptance.
- MIDI, realtime input, voices, stable serialization и full DSP rollback.

## Контракты реализации

1. Explicit compile-time generics с полной мономорфизацией и inline-only reducers.
2. Fixed logical layout и checked resources для structured values и bounded containers.
3. Zero-based EventId/sequence, `(at, sequence)` order и due sequence preservation.
4. Uniform mutation accounting, first-touch event/control rollback и fail-stop source errors.
5. Dispatch-staged host policies, original-at watermark, fixed report и deterministic bounded trace.
6. Frequency-based mono notes, transient trigger, position automation и dedicated source reset.
7. Independent hand-written/generated acceptance без production calls.

## Порядок реализации

1. Принять detailed semantics и ADR.
2. Реализовать bounded event/control model.
3. Добавить fixed vectors и generated sequences.
4. Запустить focused и полный root/adapter corpus, записать фактические результаты.

## Матрица проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Types/resources | Nested layouts, empty/exact/over values | Explicit ABI formulas |
| Scheduler | Все operations и simultaneous ordering | Hand-written traces |
| Policies/rollback | Every allowed disposition, failed frame | Pure classifier и pre-frame snapshot |
| Trace | Commit order, overflow, reset | Explicit prefix |
| Notes/automation | Lifecycle, ramps, triggers | Direct state machines |
| Source reset | Dedicated clear и fresh replay | Pattern/latch/bank model |
| Generated | Seeds, partitions, capacities, Engines | Invariants и independent checkpoints |

## Definition of Done

- [x] Все выбранные semantics перенесены в SPEC/ADR без неопределённых решений.
- [x] Fixed vectors покрывают обязательные sample 0/boundaries/operations/policies/reset/retrigger cases.
- [x] Generated corpus детерминирован и не использует production expected.
- [x] Новый и прежний root corpus проходит debug/release/static без failed/ignored.
- [x] Adapter debug/release/static corpus проходит без изменений.
- [x] Отчёт содержит команды, totals, найденные дефекты и ограничения.

## Обязательные команды

Команды перечислены в `docs/development/tasks/stage-08c1-semantics-oracle.md` и включают focused debug/release oracle tests, полный root/adapter debug/release/static/doctest/rustdoc corpus, allocation suite и `git diff --check`.

## Фактические результаты

8C.1 завершён 2026-12-18 как preparatory semantics/ADR/oracle. Созданы ADR 0047–0051 и синхронизированы `SPEC.md` 0.32.0, детальный 8C-документ 0.3 и current-state documents. Независимая модель находится в `test-support/reference/event/**`; ADSR/PM trigger variants сохраняют прежние free-running methods как false wrappers.

| Проверка | Фактический результат |
|---|---|
| `event_oracle` debug/release | **26/26** в каждом профиле |
| `control_oracle` debug/release | **19/19** в каждом профиле |
| `event_properties` debug/release | **6/6** в каждом профиле |
| Root `cargo test --all-targets --locked` | **658 passed, 0 failed/ignored** |
| Root release all-targets | **658 passed, 0 failed/ignored** |
| Adapter debug/release all-targets | **29 passed, 0 failed/ignored** в каждом профиле |
| Root/adapter fmt и Clippy `-D warnings` | PASS |
| Root doctest | **1 passed** |
| Adapter doctest | 0 tests, PASS |
| Root/adapter rustdoc с `-D warnings` | PASS |
| Serial `tests/allocations.rs` | **15 passed, 0 failed/ignored** |
| `git diff --check` | PASS |

Generated corpus использует fixed seeds и проверяет bounded ordering/capacity, EventId uniqueness, partition/reset/two-Engine equivalence, trace-capacity invariance и rollback после поздней ошибки. Hand-written vectors остаются независимым expected для малых cases. Production defects не найдены; в preparatory model исправлены late-clamp report и current-capacity accounting.

Production events, generics, scheduler, stdlib notes/automation и sequencer остаются нереализованными. Test-only reference allocations и full snapshots не являются production resource/performance evidence; benchmarks не запускались. Следующий production подэтап — **8C.2** по отдельной задаче и allowlist.
