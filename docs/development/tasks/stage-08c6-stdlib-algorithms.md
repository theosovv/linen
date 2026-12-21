# Подэтап 8C.6 — Stdlib events, notes, automation и trigger APIs

- Статус: **завершён 2026-12-21**; следующий production подэтап — **8C.7** по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.36.0 §4.8.7, §4.11, §7.12, §9 (8C); ADR 0041, 0045–0051; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §10, §12–16.
- Входное состояние: production 8C.2–8C.5 завершены; generics, bounded values/CFG, current events и full scheduler работают на VM/safe/Cranelift. Canonical stdlib algorithms этого подэтапа ещё не реализованы.
- Основной будущий acceptance report: `docs/development/stages/stage-08c6-stdlib-algorithms.md`.

## Задача

1. Реализовать canonical `stdlib/events.ln` с generic event transforms поверх существующих folds/effect iteration и bounded output streams.
2. Реализовать `stdlib/notes.ln`: NoteId/NoteEvent/MonoState, named frequencies, persistent one-active-note latch, validation и final gate+trigger.
3. Реализовать `stdlib/automation.ln`: ParameterId/ParameterEvent, bounded Store-backed ParameterBank, Set/LinearTo/ParameterReset и exact position-based ramps.
4. Добавить source `phase_with_reset`, `adsr_with_trigger`, `pm_sine_with_trigger`; сохранить существующие `phase`, `adsr`, `pm_sine` как free-running wrappers с прежними samples/diagnostics.
5. Реализовать bounded source repeat поверх single-event scheduler без native algorithm shortcuts.
6. Добавить independent fixed/generated acceptance для transforms, notes, ramps, triggers и repeat на VM/safe/Cranelift, включая diagnostics, rollback, reset, resources и allocations.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `stdlib/**`;
- `src/**` — сначала общий corrective для inline-only parameters, `wide_u64` и resettable phase; `src/main.rs` дополнительно регистрирует embedded canonical stdlib modules;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `backends/frame-kernel-cranelift/**`;
- `docs/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Расширение `src/**` и adapter production подтверждено пользователем после минимальных probes с `E2310`, `E2100` и `E1000`. Общие primitives сначала фиксируются в `SPEC.md` и ADR 0054. Dependencies, Cargo manifests/lockfiles, toolchain, CI, `benches/**` и публичные CLI-контракты не меняются.

## Нецели

- Source patterns/lanes/score sequencer и dedicated source reset — 8C.7; integrated compatibility/performance gate — 8C.8.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, GUI и полный DSP-frame rollback.
- Runtime closures/generic values, unbounded queues/history, musical builtins в Kernel, native дубли stdlib algorithms и скрытые fallbacks.
- Изменение free-running numeric/diagnostic behavior, dependencies, toolchain и CLI.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Generic transforms | Map/filter/merge/latch, empty/multiple streams, source priority, metadata/order | Hand-written batches и naive event sequences |
| Mono notes | Idle, Off→On, On→Off, mismatched Off, repeated ID, chord, reset, invalid values | `test-support/reference/event/control.rs` и explicit states |
| Trigger phase/PM | Reset frame, held trigger, checks-before-state, free-running equivalence | Independent phase/PM recurrence |
| Trigger ADSR | Rising/falling/explicit trigger, interruption, snapshots, validation | Independent position-based ADSR state machine |
| Automation | Set, zero/positive LinearTo, exact target, interruption, same-frame ramps, reset, unknown ID | Independent position-based ParameterBank |
| Source repeat | Start/period/count boundaries, due/current ordering, capacity/policy, reset | Hand-written scheduled occurrences |
| Execution/resources | VM/safe/Cranelift, partitions, optimizers, stripping, two Engines, exact/over memory, zero allocations | Cross-backend samples/traces/diagnostics и checked formulas |

Expected не вычисляется production stdlib. Diagnostics проверяют код, `SourceId`, primary byte span, secondary origins и absolute sample. Free-running wrappers сравниваются с прежними independent analytic vectors.

## Критерии приёмки

- [x] Generic map/filter/merge/latch и bounded repeat являются canonical Linen source.
- [x] NoteEvent/MonoState и один active NoteId сохраняют exact lifecycle/validation/rollback.
- [x] ParameterBank и position-based ramps сохраняют exact same-frame/target/reset semantics.
- [x] Три trigger API работают; free-running wrappers сохраняют samples и первый diagnostic.
- [x] VM/safe/Cranelift, partitions, optimizers, stripping, independent Engines и offline/fake-realtime зелёные.
- [x] Exact/over resources и zero steady-state allocations подтверждены.
- [x] Существующие tests не удалены, не ослаблены и не пропущены; failed/ignored tests отсутствуют.
- [x] Документация и current state соответствуют фактически проверенному поведению.

## Обязательные команды

Focused suites и финальный corpus:

```bash
cargo test --test stdlib_algorithms --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test stdlib_algorithms --locked
cargo test --test bounded_cfg --test current_events --test scheduler --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
cargo test --test allocations --locked -- --test-threads=1
git diff --check
```

## Отчёт об исполнении

Фактические результаты, independent oracles, исправленные дефекты и allocation нестабильность задокументированы в [`stage-08c6-stdlib-algorithms.md`](../stages/stage-08c6-stdlib-algorithms.md): root debug/release по **766/766**, adapter debug/release по **57/57**, 0 failed/ignored; serial allocations **20/20**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Следующая работа — **8C.7** по отдельной задаче и allowlist.
