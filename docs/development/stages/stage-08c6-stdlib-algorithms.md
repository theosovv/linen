# Подэтап 8C.6 — Stdlib events, notes, automation и trigger APIs

- Статус: **завершён 2026-12-21** по `SPEC.md` 0.37.0 и ADR 0046–0051/0054; следующий production подэтап — **8C.7** по отдельной задаче и allowlist.
- Задача и allowlist: [`stage-08c6-stdlib-algorithms.md`](../tasks/stage-08c6-stdlib-algorithms.md).
- Входное состояние: production 8C.5 был завершён; generics, bounded values/CFG, current events и full scheduler работали, canonical source algorithms этого подэтапа отсутствовали.

## Реализовано

- `stdlib/events.ln`: generic `map`, `filter_map`, `filter`, `merge`, Store-backed `latch` и bounded source `repeat` поверх single-event scheduler. Materialized derived output использует обычный `emit`: исходные occurrences/identity неизменны, derived occurrences получают новые EventId/output sequence в source order.
- `stdlib/notes.ln`: NoteId/NoteEvent/MonoState, named frequencies, `mono_idle`, read-only `fold_mono` и persistent one-active-note `latch_mono` с exact gate+trigger, release-tail frequency/velocity и checked domains.
- `stdlib/automation.ln`: ParameterId/ParameterEvent, bounded Store-backed bank, deterministic linear lookup, Set/LinearTo/ParameterReset и position-based ramps с U64 position/duration и exact target boundary.
- `phase_with_reset`, `stdlib/envelopes.ln::adsr_with_trigger` и `stdlib/oscillators.ln::pm_sine_with_trigger`; existing `phase`, `adsr`, `pm_sine` сохраняют free-running samples/diagnostics.
- Общий corrective по ADR 0054: compile-time inline function parameters `(T) => U` с captured generic environment, eager structured `select_value`, явный `wide_u64` и resettable phase на VM/safe/Cranelift.
- Embedded canonical CLI provider и in-memory test provider включают новые stdlib modules.

## Независимые проверки

- `tests/stdlib_algorithms.rs`: **18 integration tests** для explicit conversion vectors, inline substitution/captures, transforms/derived identity, mono lifecycle, exact ramps, source repeat, trigger ADSR/PM, diagnostics, resources и integrated execution matrix.
- `tests/allocations.rs`: **1 regression** для repeat + note latch + automation на VM/safe с zero steady-state allocations.
- `backends/frame-kernel-cranelift/tests/stdlib_algorithms.rs`: **6 compiled tests** для conversions/reset phase, canonical transforms, repeat+notes, repeat+automation и analytic PM trigger.
- Expected получены из explicit vectors, `test-support/reference/event/control.rs`, independent ADSR/PM recurrences и direct analytic formulas. Production stdlib не используется как собственный oracle.
- Integrated fixture проходит blocks `1/3/64/127/128/256`, `None`/`Baseline`, VM/safe, reset и debug stripping. Adapter fixtures исполняют canonical `.ln` algorithms на Cranelift.

## Фактические результаты

- Root debug: **766/766**, root release: **766/766**, 0 failed/ignored.
- Adapter debug: **57/57**, adapter release: **57/57**, 0 failed/ignored.
- Root serial allocation suite: **20/20**; новый VM/safe stdlib allocation regression проходит.
- Root/adapter fmt и Clippy `-D warnings`: PASS.
- Root doctest **1/1**, adapter doctest 0; root/adapter rustdoc с `-D warnings`: PASS.
- `git diff --check`: PASS. Dependencies, manifests/lockfiles, toolchain, CI, benches и CLI contracts не изменялись.

## Исправленные дефекты

- Generic unification больше не создаёт self-binding `T := T` при pass-through inline parameters; устранён stack overflow.
- Inline substitution сохраняет type/const environment исходной lambda при вложенной мономорфизации. Event payload types инстанцируются внутри generic bounded loops.
- Nested lowering получает наследуемую `node_types` таблицу для structured selects по outer leaves.
- Nested `emit`/`schedule`/`store_set` codegen использует типы назначенных registers вместо top-level-only node lookup.
- Bytecode verifier и state initialization учитывают resettable phase; Cranelift получает отдельный checked helper.
- Source repeat захватывает positive period и регистрирует следующее событие уже после первой current occurrence. Automation сбрасывает scan cursor перед каждым advance.
- Точные compilation-local FunctionId/inventory assertions обновлены из-за добавленной canonical source function и трёх общих builtins; semantics прежних programs не изменена.

## Проверочная нестабильность

Один полный root debug allocation run повторно зафиксировал существующий `bounded Store render` delta 1. Focused serial rerun, полная serial suite **20/20** и последующие полные root debug/release прошли без изменения теста или production-кода. Эта нестабильность задокументирована; новых ignored/flaky tests не добавлено.

## Оставшиеся ограничения

- Source patterns/lanes/score sequencer и dedicated source reset назначены 8C.7; integrated compatibility/performance acceptance — 8C.8.
- В этом подэтапе не выполнялись commit-bound performance measurements; новые functional/resource/allocation results не являются performance verdict.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps и полный DSP-frame rollback не добавляются.
- Полный 8C и разблокировка 8D не объявляются.

Все критерии приёмки 8C.6 выполнены. Следующая работа — **8C.7** по отдельной задаче и allowlist.
