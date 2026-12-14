# Corrective 7G.1 — Source execution, record state и native removal

- Статус: остановлено для аудита; production acceptance не заявлен.
- Исполнитель: агент.
- Основной stage document: `docs/development/stages/stage-07g1-source-execution-and-native-removal.md`.
- Связанные ADR: `0032`, `0033`, `0034`.

## Контекст

7G завершён и исторически сохранён. Пользователь выбрал source-only DSP и explicit-import breaking change. Новая задача исправляет generalized execution overhead, добавляет atomic multi-state и только затем удаляет algorithm-specific native paths.

## Задача

1. Зафиксировать SPEC 0.19.0 и ADR 0032–0034.
2. Добавить typed CSE/forwarding/reuse, lazy pure regions и verified fused blocks.
3. Реализовать flat record feedback с atomic group commit и перенести RBJ.
4. Доказать optimized/unoptimized и native/source parity, resource/allocations и 5% performance budget.
5. После acceptance удалить algorithm-specific builtins/native paths/public native mirrors и перевести programs на явные imports.
6. Повторить полный debug/release/general/static/doctest/rustdoc/diff DoD и записать фактические результаты.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `src/**`, `stdlib/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `benches/**`, `Cargo.toml` только для benchmark targets.

Dependencies, `Cargo.lock`, toolchain, CI, JIT/AOT и target-specific backends запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Source prelude, compiler redirects к stdlib и сохранение old unqualified DSP calls.
- JIT/AOT, stable bytecode ABI, dynamic delay-line, events/PM/voices/probes и 8A+.
- Удаление general `phase`, bounded delay, stereo/output, execution/math primitives или independent test-only baselines.
- Deletion до functional/performance acceptance или игнорирование failed 5% gate.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Lazy pure regions | Pure/nested/conditional execution; checked/stateful eager fallback | Explicit operation counts и output/errors |
| Fused blocks | Layout/verifier/origin/execution parity | `OptimizationLevel::None` artifacts и samples |
| Typed optimizer | CSE/forwarding/reuse, resources, reset/nonfinite | Bitwise unoptimized samples/PCM и exact diagnostics |
| Record feedback | Static initial/types, group verifier, two-phase commit | Explicit next-state history и unchanged failed state |
| RBJ | Impulse/step/high-Q/endpoints/nonfinite/reset | Independent `f64` RBJ recurrence и native baseline |
| Source-only migration | Explicit imports, old-name `E2102`, all algorithm families | Independent test-only native/reference |
| Performance | Corresponding native/source and optimizer modes | Paired release measurements и 5% budget |
| Compatibility | WAV/CLI/Engine/realtime/resources/allocations | Старые contracts вне удалённых DSP names |

## Критерии приёмки

- [ ] Lazy pure regions исполняют только selected pure work; effect fallback и verifier checks доказаны.
- [ ] Fused blocks и typed optimizer сохраняют bitwise samples/PCM и exact diagnostics/reset/first error.
- [ ] Record feedback атомарен; RBJ source совпадает с independent baseline.
- [ ] 5% median VM-only/end-to-end gate пройден в corresponding modes.
- [ ] Algorithm-specific builtins/native mirrors удалены; old names получают `E2102`.
- [ ] Все fixtures/programs используют explicit imports; independent test-only baseline сохранён.
- [ ] Полный debug/release/static/doctest/rustdoc/diff набор прошёл без placeholders/ignored tests.

## Обязательные команды

```bash
cargo test --test migration --locked
cargo test --test optimizer --locked
cargo test --test filters --locked
cargo test --test cli --locked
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
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
git diff --check
```

## Отчёт об исполнении

Corrective остановлен для аудита. Lazy pure regions и verified fused blocks реализованы как эксперимент; незавершённый record feedback удалён. RBJ и native deletion не выполнялись. Полный debug/release/static набор после cleanup проходит **490 integration + 11 allocation = 501**, 0 failed/ignored. Performance gate 5% не достигнут. Подход, measurements и вопросы для обсуждения находятся в `docs/development/stages/stage-07g1-source-execution-and-native-removal.md`.
