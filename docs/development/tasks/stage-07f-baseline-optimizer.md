# Этап 7F — полная реализация baseline optimizer

- Статус: полная реализация и приёмка завершены 2026-12-12 по `SPEC.md` 0.17.0 и ADR 0029; следующий этап — 7G по отдельной задаче.
- Исполнитель: агент по явному пользовательскому поручению полной реализации 7F.
- Основной stage document: `docs/development/stages/stage-07f-baseline-optimizer.md`.
- Связанные ADR: `0029`, `0004`, `0005`, `0007`, `0009`, `0019`, `0021`, `0027`.

## Контекст

7E завершён, baseline `cargo test --all-targets --locked` перед задачей прошёл: 453 integration + 9 allocation tests, 0 failed/ignored. Текущий lowering/codegen является unoptimized oracle. Пользователь выбрал полную реализацию всех направлений §5.17, bitwise optimized/unoptimized parity и `Baseline` по умолчанию.

## Задача

1. Зафиксировать SPEC 0.17.0, ADR 0029 и task/stage contracts до кода.
2. Добавить `OptimizationLevel::{None, Baseline}` в `CompileConfig`, с `Baseline` по умолчанию.
3. Реализовать finite scalar folding/compile-time hoisting, pure CSE и safe pure-node compaction с verifier после каждого pass.
4. Реализовать minimal constant-rate analysis, scalar forwarding/lift elimination и checked audio-buffer lifetime reuse.
5. Сохранить eager roots, state freshness, origins, random streams, первый runtime error и poison/reset.
6. Добавить generated differential/property/nonfinite/structural/resource tests и representative fixtures.
7. Добавить отдельный release benchmark для compile/create/VM-only/offline end-to-end effects и зафиксировать regression budget.
8. Пройти полный debug/release DoD и обновить current-state documentation по фактическим результатам.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `src/api.rs`, `src/lib.rs`, `src/ir/**`, `src/bytecode/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `benches/**`, `Cargo.toml` только для benchmark target без новых dependencies.

Другие production modules, `Cargo.lock`, toolchain и CI не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- SIMD, JIT, AOT, loop/vector optimizer, reassociation и общий audio arithmetic fusion.
- Control-rate scheduler, изменение VM dispatch/Engine/realtime/host semantics.
- Удаление eager source bindings, CSE stateful/fresh-call operations и изменение diagnostic identity.
- 7G native/source migration или canonical switch, events/PM/voices/probes/inspection и stable bytecode persistence.
- Новые dependencies, CLI flags, ignored tests и увеличение tolerances.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Bitwise parity | Generated/static mono/stereo graphs, partitions, reset, poison | Explicit `OptimizationLevel::None` artifacts и independent analytic/reference cases |
| Folding/hoisting | Finite/signed-zero/nonfinite controls, exact scalar results | Manual f64 expressions и bit patterns |
| Effects/CSE | Pure duplicates и каждый stateful/checked op | Explicit node/state counts и fixed noise/state vectors |
| DCE/eager roots | Transform-generated orphans, unused bindings/args/locals | Existing eager runtime diagnostics и exact root sequence |
| Origins/errors | Frequency/position/state/output, inline/module labels, error after frame 0 | Exact code/SourceId/spans/labels/frame от unoptimized path |
| Rate/lift | Scalar-capable/audio-only/mixed consumers | Existing scalar-vs-audio VM vectors и explicit instruction counts |
| Buffer reuse | Last-use boundaries, same-instruction alias prevention, stereo/feedback/output | Verifier и bitwise unoptimized samples |
| Resources | Registers/state/delay/steady allocations | Независимо посчитанные layout/count bounds |
| Benchmark | Separate compile/create/VM-only/end-to-end, repeated median | External `Instant` harness, не CI timing assertion |
| Compatibility | Все прежние suites и real CLI | Старые analytic samples/PCM/diagnostics |

Optimized/unoptimized сравниваются bitwise. Общий audio tolerance не используется для этих пар и не увеличивается для reference tests.

## Критерии приёмки

- [x] Все выбранные transforms реализованы и имеют verifier/differential/partition/reset/nonfinite/benchmark evidence.
- [x] Все stateful/fresh-call и observable operations классифицированы; state не объединяется.
- [x] `Baseline` используется по умолчанию, `None` сохраняет unoptimized oracle.
- [x] Нет placeholders, ignored/flaky/network tests, новых steady-state allocations или future-stage APIs.
- [x] Representative benchmarks и regression budget записаны; бесполезные transforms исключены.
- [x] Focused и полный debug/release/general/static/doctest/rustdoc наборы прошли.
- [x] Документация и фактический статус совпадают.

## Обязательные команды

```bash
cargo test --test optimizer --locked
cargo test --test compatibility --locked
cargo test --test differential --locked
cargo test --test properties --locked
cargo test --test allocations --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
LINEN_OPTIMIZER_BENCH=1 cargo bench --bench optimizer --locked
git diff --check
```

## Отчёт об исполнении

- Diff ограничен allowlist. `README.md` добавлен отдельным пользовательским расширением; другие production modules, lockfile, dependencies, toolchain и CI не изменялись.
- Реализованы configured folding/hoisting, pure CSE/compaction, constant-rate scalar forwarding/lift elimination и verified audio-register reuse. `Baseline` выбран по умолчанию, `None` сохраняет явный unoptimized oracle.
- Добавлены 14 integration tests, три fixtures и `benches/optimizer.rs` с режимами none/fold/cse/lift/reuse/baseline. Samples/WAV сравниваются с `None` точно.
- Focused/general/static/doctest/rustdoc проверки успешны. Debug/release — **467 integration + 9 allocation = 476**, 0 failed/ignored.
- Release benchmark на задокументированном Linux/AMD/Rust environment показал VM-only improvement 33.2%/21.9% и end-to-end improvement 30.3%/12.1% для stdlib/DSP graphs. Все sample/resource/regression-budget gates выполнены.
- Полная таблица, commit/working-tree limitation, найденные тестовые несоответствия и оставшиеся ограничения записаны в основном stage document. Этап 7F завершён.
