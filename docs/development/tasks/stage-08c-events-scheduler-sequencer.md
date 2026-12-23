# Этап 8C — Typed offline events, scheduler и source sequencer

- Статус: архитектура принята 2026-12-18 по `SPEC.md` 0.31.0 и ADR 0046; preparatory **8C.1** и production **8C.2–8C.7 завершены** по `SPEC.md` 0.38.0 и ADR 0046–0055. Следующий production подэтап — **8C.8** по отдельной задаче и allowlist.
- Источники: `SPEC.md` §4.9, §4.11, §5.10, §5.13, §6.2, §7.12, §8, §9 (8C), §10; ADR 0018–0020, 0030, 0037–0041, 0045, 0046.
- Детальная архитектура: `docs/Linen 8C — события, scheduler и секвенсор — спека.md` 0.2.
- Основной stage document: `docs/development/stages/stage-08c-events-scheduler-sequencer.md`.
- Входное состояние: `1fcac3d8c3259d444ccd8dcc2a8800b8a6eb84de`; 8A/8B завершены, events отсутствуют.

## Задача architecture/documentation slice

1. Согласовать с пользователем расширенный 8C и все решения, влияющие на типы, source syntax, execution, resources, diagnostics и acceptance.
2. Перенести расширенный roadmap и нормативные контракты в `SPEC.md`, принять ADR 0046 и обновить changelog.
3. Привести детальный 8C-документ к согласованной архитектуре без противоречий generics/folds/atomicity/retrigger/reschedule-drop.
4. Создать umbrella task/stage documents и обновить current-state documentation с явным статусом «не реализовано» и ближайшим подэтапом 8C.1.
5. Оставить реализацию каждого 8C.x отдельной последующей задаче с собственным task, allowlist, ADR и acceptance report.

## Разрешено менять в текущем slice

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`.

Production code, `src/**`, `stdlib/**`, `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`, adapter code/tests, Cargo manifests/lockfiles, toolchain и CI не меняются. Расширение allowlist требуется для каждого отдельного 8C.x.

## Нецели текущего slice

- Production implementation, public Rust APIs, placeholder modules, fake event output и preparatory failing tests.
- Independent oracle implementation и generated test corpus — они назначены 8C.1.
- Detailed implementation ADR для 8C.2+ до старта соответствующих задач.
- MIDI, realtime device event input, voices, probes, stable serialization, tempo maps, GUI и full DSP-frame rollback.
- Dependencies, toolchain/CLI changes и переход к 8D до завершения всех 8C.x.

## Согласованные архитектурные решения

| Область | Контракт | Независимая последующая проверка |
|---|---|---|
| Generics | Explicit compile-time type/const parameters, полная мономорфизация, inline-only reducers с captures | Generated monomorphization/capture/layout tests |
| Payload | Scalar и конечные вложенные records/variants; checked tag/layout и selected-arm runtime match | Independent nested payload vectors и wrong-arm effects |
| Containers | Immutable fixed-length `Seq`; mutable fixed-length `Store` с checked get/set/reset | Fixed reads/writes/bounds/rollback/reference Store |
| Source score | `Seq<Timed<T>, N>` и `at(duration/frame, value)`; EventId назначается при emit/schedule | Hand-written duration/frame boundaries и `E2103` |
| Iteration | Read-only folds и effectful `each_*`; inline bounded CFG `0..N` | Independent naive loops, effect order и error origins |
| Streams | `event input/output/stream`, resolved IDs, entry manifest и explicit same-frame dependencies | Direction/identity/order diagnostics и traces |
| Scheduler | `schedule`/`cancel`/`reschedule`/`find`/`clear`; pending/current capacity `N` | Independent operation sequences и fixed traces |
| Identity/order | Engine EventId, per-store sequence, `(at, sequence)`; reschedule сохраняет ID и меняет sequence | Explicit ID/order vectors и Engine isolation |
| Policies | Default `reject`; explicit `clamp`/`drop`; late reschedule + drop сохраняет original pending | Policy matrix, counters и original-state assertions |
| Atomicity | Полный event/control rollback; существующие DSP guards/poison/reset без полного DSP journal | Failed-frame checkpoints и late-error vectors |
| Trace | Bounded committed prefix; overflow sticky/count/first omitted и semantic invariance | Trace on/off/capacity comparisons |
| Notes | `frequency_hz`/`velocity`, один active NoteId, final gate+trigger, numeric note constants | Independent mono reducer и Off→On/On→Off |
| Automation | Store-backed ParameterBank и position-based `Set`/`LinearTo` | Independent ramps/interruption/unknown IDs |
| Reset | Source reset через dedicated scheduler `clear` + controls; Engine reset == fresh после replay | Pending/ramp/pattern/Engine reset vectors |
| Execution | VM/safe/Cranelift, partitions, optimizers, resources и zero allocations | Общий root/adapter corpus и exact resource accounting |

## Критерии приёмки documentation slice

- [x] Все архитектурные развилки получили явное решение пользователя.
- [x] `SPEC.md` 0.31.0, ADR 0046 и детальный 8C-документ согласованы.
- [x] Полный 8C.1–8C.8 обязателен перед 8D, ближайший подэтап — 8C.1.
- [x] Документация не описывает events/scheduler/sequencer как реализованные.
- [x] Нет production placeholders, новых dependencies или незапрошенных future-stage artifacts.
- [x] Current-state documents и ссылки проверены.
- [x] Запланированные команды действительно запущены, результаты записаны в stage document.

## Обязательные команды текущего slice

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

Release и performance acceptance относятся к production 8C.x и не требуются для этой documentation-only редакции.

## Последующие отдельные задачи

1. **8C.1 (завершён):** normative semantics, detailed ADR и independent reference/generated corpus; [acceptance report](stage-08c1-semantics-oracle.md).
2. **8C.2 (завершён):** compile-time generics, structured payload, `Seq`/`Store`/`Timed`, event declarations; [acceptance report](../stages/stage-08c2-generics-bounded-values.md).
3. **8C.3 (завершён):** bounded CFG folds/each и runtime match; [acceptance report](../stages/stage-08c3-bounded-cfg.md).
4. **8C.4 (завершён):** current events, emit, policies, offline trace и rollback; [acceptance report](../stages/stage-08c4-current-events.md).
5. **8C.5 (завершён):** full bounded scheduler и `clear`; [acceptance report](../stages/stage-08c5-full-scheduler.md).
6. **8C.6 (завершён):** stdlib events/notes/automation, source repeat и trigger APIs; [acceptance report](../stages/stage-08c6-stdlib-algorithms.md).
7. **8C.7 (завершён):** source pattern+automation sequencer и source reset; [acceptance report](../stages/stage-08c7-source-sequencer.md).
8. **8C.8:** integrated hardening, performance и разблокировка 8D.

Каждая задача начинается только после закрытия предыдущего DoD и получает собственный точный allowlist. Этот umbrella task не разрешает их production changes.

## Отчёт об исполнении documentation slice

- Изменённые файлы: `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`, детальный 8C-документ, ADR 0046/index, development README/roadmap, execution notes и umbrella task/stage documents.
- Основные исправления первичного draft: определены compile-time generics и inline-only reducers, runtime variants и bounded CFG, отдельный mutable Store, persistent note latch, event/control-only atomicity, off→on trigger APIs, original-preserving reschedule drop, source reset через `clear`, batch snapshots и bounded trace prefix.
- Выполненные команды и результаты: root **607/607**, adapter **29/29**, 0 failed/ignored; root/adapter fmt, Clippy `-D warnings`, doctests и rustdoc проходят. Relative links и `git diff --check` проходят.
- Найденные дефекты документа: устранены противоречия generic stdlib без generics, erased variants, folds без control flow, Bool-only retrigger и drop/no-eviction; добавлены явные reset variants, release-tail frequency/velocity и bulk `clear` accounting. Production defects в этом slice не проверялись.
- Оставшиеся ограничения: implementation отсутствует; independent reference и generated tests ещё не созданы. Release/performance acceptance не выполнялись. Ближайшая задача — **8C.1**.
