# Этап 8C — Typed offline events, scheduler и source sequencer

- Статус: **8C.1 semantics/ADR/oracle и production 8C.2–8C.7 завершены** по `SPEC.md` 0.38.0 и ADR 0046–0055. Следующий production подэтап — **8C.8** по отдельной задаче и allowlist.
- Источник требований: `SPEC.md` §4.9, §4.11, §5.10, §5.13, §6.2, §7.12, §9 (8C), §10.
- Связанные ADR: 0018–0020, 0030, 0037–0041, 0045, 0046.
- Точный umbrella task/allowlist: `docs/development/tasks/stage-08c-events-scheduler-sequencer.md`.
- Детальная архитектура: `docs/Linen 8C — события, scheduler и секвенсор — спека.md` 0.2.
- Блокирует: 8D до полного завершения 8C.1–8C.8.

## Контекст

8A завершил Bool-gated ADSR, 8B — source PM и explicit feedback. Исходный 8C содержал только несколько roadmap bullets для note/gate events. Пользователь выбрал расширенный offline-first этап с generic typed events, automation, future scheduler и source sequencer.

Ревью выявило фундаментальные зависимости: generic stdlib невозможна на прежних мономорфных functions, runtime variants требуют собственного representation/match, folds требуют bounded control flow, а одного Bool gate недостаточно для simultaneous Off→On. Эти решения зафиксированы до implementation.

## Ожидаемый результат после полного 8C

На Linen можно объявить typed payload, записать offline score через `Seq<Timed<T>, N>`, обработать simultaneous events bounded folds/each, испустить same-frame event, выполнять schedule/cancel/reschedule/find/clear и получить воспроизводимые audio/EventTrace при разных partitions/backends.

Stdlib реализует notes с frequency/velocity, ParameterBank/ramps, generic transforms и source patterns. Source reset отменяет только собственную серию через dedicated scheduler; Engine reset повторяет fresh Engine после replay inputs. MIDI, voices и realtime device input не входят.

## Объём architecture/documentation slice

Разрешены только `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md` и `docs/**`.

Slice включает:

- согласование всех архитектурных развилок с пользователем;
- `SPEC.md` 0.31.0 и ADR 0046;
- переработанный детальный 8C-документ 0.2;
- umbrella task/stage documents;
- changelog и current-state documents с ближайшим подэтапом 8C.1;
- проверку documentation diff и стандартного root/adapter debug/static corpus.

`src/**`, stdlib, tests/fixtures/test-support/benches, adapter code/tests, manifests, toolchain и CI не изменяются.

## Нецели текущего slice

- Production implementation и объявление working events/scheduler/sequencer.
- Independent oracle и test generators — отдельная задача 8C.1.
- Detailed ADR 8C.2+ до начала соответствующих этапов.
- Public placeholder APIs, fake output, new CLI, dependencies и stable serialization.
- 8D, MIDI, probes, runtime closures и full DSP-frame rollback.

## Контракты реализации

1. **Generics:** explicit compile-time type/const parameters, полная мономорфизация и inline-only reducer/mapper arguments с lexical captures. Runtime generics/closures отсутствуют.
2. **Payload:** scalar и конечные вложенные records/variants. Runtime match исполняет только selected arm.
3. **Values:** immutable fixed-length `Seq`, mutable fixed-length `Store`, `Timed` с duration/frame `at`; все resources checked/preallocated.
4. **Iteration:** read-only `fold_*` и effectful `each_*` через bounded CFG `0..N`; effect/error order сохраняется.
5. **Streams:** `event input/output/stream`, resolved identities, entry-only external manifest и explicit same-frame dependencies.
6. **Scheduler:** pending/current capacity `N`, schedule/cancel/reschedule/find/clear, slot reuse и bounded journal.
7. **Identity:** EventId per Engine, insertion sequence per store, canonical `(at, sequence)` order.
8. **Policies:** default `reject`; explicit `clamp`/`drop`; late reschedule + drop сохраняет original pending.
9. **Atomicity:** полный event/control rollback; DSP сохраняет per-node guards/poison/reset без общего frame journal.
10. **Trace:** bounded committed prefix с non-semantic overflow reporting.
11. **Notes:** frequency/velocity, numeric note constants, один active NoteId и final gate+trigger.
12. **Trigger APIs:** resettable phase, `adsr_with_trigger`, `pm_sine_with_trigger`; free-running functions сохраняются.
13. **Automation:** bounded ParameterBank и position-based ramps с explicit interruption semantics.
14. **Reset:** source reset через dedicated scheduler `clear` и controls; Engine reset охватывает всё execution state.

Полный нормативный текст находится в `SPEC.md` §4.11; детальные examples/resource formulas/test vectors — в architecture document.

## Порядок реализации

1. **8C.1 — semantics/ADR/oracle (завершён).** Independent reference и fixed/generated vectors готовы до production APIs; [acceptance report](stage-08c1-semantics-oracle.md).
2. **8C.2 — generics и bounded values (завершён).** Structured layouts, containers, Timed и event declarations; [acceptance report](stage-08c2-generics-bounded-values.md).
3. **8C.3 — bounded CFG (завершён).** Folds/each, inline reducers и runtime match на всех execution paths; [acceptance report](stage-08c3-bounded-cfg.md).
4. **8C.4 — current events (завершён).** Input/output, emit, policies, rollback, report/trace; [acceptance report](stage-08c4-current-events.md).
5. **8C.5 — full scheduler (завершён).** Pending lifecycle, все operations, clear и generated acceptance; [acceptance report](stage-08c5-full-scheduler.md).
6. **8C.6 — stdlib algorithms (завершён).** Events/notes/automation, source repeat и trigger APIs на Linen; [acceptance report](stage-08c6-stdlib-algorithms.md).
7. **8C.7 — source sequencer (завершён).** Patterns, loop/reset, lanes, transforms и canonical fixtures; [acceptance report](stage-08c7-source-sequencer.md).
8. **8C.8 — integrated hardening.** Compatibility, resources, performance и разблокировка 8D.

Каждый подэтап получает отдельные task/stage/ADR updates и начинается только после закрытия предыдущего DoD.

## Матрица проверки полного 8C

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Generics/layout | Monomorphization, captures, nested variants, invalid recursion | Explicit layouts и hand-written type cases |
| Seq/Store/Timed | Runtime elements, get/set/bounds/reset, duration/frame | Naive containers и explicit positions |
| Folds/match | Empty/multiple loops, effects, selected arms, late errors | Naive ascending loops и direct state transitions |
| Events/scheduler | Simultaneous events, IDs/order, cancel/reschedule/find/clear | Independent scheduler и hand-written traces |
| Policies/rollback | Every allowed policy, original pending, failed-frame checkpoint | Independent disposition/report model |
| Trace | Prefix overflow, on/off/capacity invariance | Explicit committed prefix |
| Notes/trigger | Frequency/velocity, chord, Off→On/On→Off, phase/ADSR | Independent mono reducer, envelope и PM recurrence |
| Automation | Set/LinearTo/interruption/reset/unknown IDs | Independent position-based ramps |
| Source reset | Pending series, note latch, ramps, pattern/NoteId state | Independent score/pattern model |
| Execution | Partitions, reset, Engines, optimizers, VM/safe/Cranelift | Samples/PCM/traces/state checkpoints |
| Resources | Exact/over limits, zero steady-state allocations | Checked formulas и allocation counter |

## Definition of Done полного 8C

- [ ] 8C.1–8C.8 имеют закрытые acceptance reports без blockers.
- [x] Generic source stdlib, runtime structured payload и bounded CFG работают без runtime closures/generics.
- [x] Scheduler, policies, rollback, trace и reset проходят fixed/generated corpus.
- [x] Notes/automation/trigger APIs и source sequencer реализованы на Linen с independent oracles.
- [ ] Audio/traces/diagnostics совпадают на обязательной execution matrix.
- [ ] Resources, zero allocations и commit-bound performance gates пройдены.
- [ ] Нет failed/ignored tests, placeholders, hidden fallbacks или undocumented compatibility breaks.
- [ ] Только после всего перечисленного следующий production-этап — 8D.

## Обязательные команды documentation slice

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
git diff --check
```

Полный release/performance corpus обязателен для соответствующих production 8C.x и 8C.8, но не для этой documentation-only редакции.

## Фактические результаты architecture/documentation slice

Architecture/documentation slice завершён 2026-12-18. Изменены только разрешённые `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md` и `docs/**`; production code, stdlib, tests, manifests и CI не менялись.

Созданы и согласованы:

- детальная архитектура 8C 0.2 с canonical source example;
- `SPEC.md` 0.31.0 и ADR 0046;
- umbrella task/stage documents с полным 8C.1–8C.8;
- diagnostic/resource/testing/performance contracts и current-state links.

| Проверка | Фактический результат |
|---|---|
| Root `cargo fmt --check` | PASS |
| Root Clippy `--all-targets --locked -- -D warnings` | PASS |
| Root `cargo test --all-targets --locked` | **607 passed, 0 failed/ignored** |
| Root `cargo test --doc --locked` | **1 passed**, PASS |
| Root rustdoc с `-D warnings` | PASS |
| Adapter `cargo fmt --check` | PASS |
| Adapter Clippy `--all-targets --locked -- -D warnings` | PASS |
| Adapter `cargo test --all-targets --locked` | **29 passed, 0 failed/ignored** |
| Adapter doctest | 0 tests, PASS |
| Adapter rustdoc с `-D warnings` | PASS |
| Relative Markdown links в 9 changed/current files | PASS |
| `git diff --check` | PASS |

Release tests и performance benchmarks не запускались: эта редакция меняет только документацию и не содержит implementation для новых проверок. Events, scheduler, generics, folds, automation и sequencer остаются нереализованными. Следующая работа — отдельная задача **8C.1** с independent reference и generated corpus.
