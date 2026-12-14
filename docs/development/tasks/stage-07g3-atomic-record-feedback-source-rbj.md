# Corrective 7G.3 — Atomic record feedback и source RBJ candidate

- Статус: завершено 2026-12-13; scope и ADR 0038 согласованы пользователем, полный DoD принят.
- Основной stage document: `docs/development/stages/stage-07g3-atomic-record-feedback-source-rbj.md`.
- Источники: `SPEC.md` 0.21.0 §4.8.9, §5.20, §9 (7G.3), source-first спека §6/§8.3, ADR 0038.

## Контекст

7G.2 завершён на `d301ccb`; рабочее дерево на начало задачи чистое. Scalar typed feedback не выражает четыре RBJ histories и отдельный materialized output. ADR 0033 недостаточен для endpoint output/next cases. Пользователь выбрал `step(output, next)`, structured output и checked final `narrow` внутри feedback body, а также полную production-реализацию этапа.

## Задача

1. Зафиксировать SPEC 0.21.0 и ADR 0038 с atomic flat record state, раздельными output/next и отсутствием biquad-specific Kernel operation.
2. Реализовать record feedback через parser/sema/Typed AST/IR/bytecode/verifiers/VM/resources и optimizer-safe effect handling.
3. Реализовать `stdlib/filters.ln::biquad_lowpass` с exact native RBJ operation order, сохранив native builtin/mirror/public calls.
4. Добавить independent RBJ oracle, generated multi-state corpus, malicious protocol cases и release measurements.
5. Выполнить полный DoD, записать фактические totals/timings/limitations и обновить current-state documentation.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/adr/README.md`, `docs/adr/0033-flat-record-feedback-atomic-state.md`, `docs/adr/0038-atomic-record-feedback-step-output-next.md`;
- `docs/development/README.md`, `docs/development/dsp-inventory.md`, этот task и `docs/development/stages/stage-07g3-atomic-record-feedback-source-rbj.md`;
- `src/syntax/**`, `src/sema/**`, `src/ir/**`, `src/bytecode/**`, `src/vm/**`;
- `stdlib/filters.ln`;
- `tests/**`, `fixtures/**`, `test-support/**`, `benches/migration.rs`.

Production-код разрешено менять только в перечисленных файлах/каталогах. `src/dsp/**`, `src/main.rs`, `src/engine.rs`, `src/api.rs`, dependencies, toolchain, CI, historical reports и root source-first audit document не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Canonical source switch для RBJ или других algorithms, native deletion и explicit-import break (7G.5–7G.6).
- `FrameKernelIr`, safe/compiled backend, Cranelift, stress corpus и absolute pre-8A gates (7G.4+).
- Generic type system, runtime record ADT/mutation, arbitrary record-producing initial expressions, dynamic allocation и biquad-specific intrinsic.
- Events/ADSR/PM/voices/probes, 8A+, SIMD, fast-math, stable bytecode ABI, source prelude и hidden redirects.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| `step(output, next)` | Parser/sema positive/negative, output records/Stereo/Bool, exact spans | Явные typed shapes и diagnostics |
| Static flat State | Fields Sig/Sig64/U64, constructor initial, declaration ordering | Explicit initial/current vectors |
| Atomic group protocol | First/middle/last failed field, output/narrow errors, no committed prefix | Naive current/next state machine |
| Verifiers | Missing/duplicate/out-of-order/malformed group/field/state/commit/origin | Explicit `IrVerifyError`/`BytecodeVerifyError` |
| Compatibility | Fresh/shared/reset/partitions/debug/None/Baseline/two Engines | Bitwise samples/PCM и exact diagnostics |
| Resources | Sizes 1/2/4/checked maximum, exact/over VM budgets, allocation/reset | Независимо вычисленные counts/bytes |
| RBJ | Impulse/step/high-Q/endpoints/long/nonfinite/native-source | Собственная `f64` RBJ recurrence в test-support |
| Performance | Source/native × None/Baseline; compile/create/VM/E2E | Timed release medians/MAD, environment/A-A evidence |

Expected не вызывает проверяемую production-функцию. Diagnostic tests проверяют code/kind, `SourceId`, primary/secondary spans и label order. Optimized/unoptimized samples/PCM сравниваются bitwise; independent transcendental tolerance не увеличивается.

## Критерии приёмки

- [x] Record feedback реализован end-to-end без placeholders, partial writes и biquad-specific Kernel operation.
- [x] Output отделён от persistent next; оба RBJ endpoint output/next cases доказаны.
- [x] Failed frame оставляет весь group unchanged, включая ошибку последнего field; poison/reset работает.
- [x] Generated sizes 1/2/4/resource maximum и malformed protocols проверены.
- [x] Source RBJ проходит numeric/differential/error/reset/partition/allocation gates.
- [x] Performance измерен и опубликован; native RBJ MAY остаться canonical.
- [x] Полный debug/release/general/compatibility/differential/properties/allocation/static/doctest/rustdoc набор зелёный.
- [x] SPEC/ADR/AGENTS/README/roadmap согласованы; следующий этап только 7G.4.

## Обязательные команды

```bash
cargo test --test record_feedback --locked
cargo test --test source_rbj --locked
cargo test --test cli --locked
cargo test --test filters --locked
cargo test --test migration --locked
cargo test --test bytecode_verify --locked
cargo test --test ir_verify --locked
cargo test --test optimizer --locked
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

Завершено. Record feedback реализован через Typed AST/IR/bytecode/verifiers/VM с atomic two-pass commit; source RBJ и independent oracle проходят полный corpus. Исправлены direct nested lowering и mixed-validity structured output validation. Debug/release all-targets — по **6 library unit + 11 allocation + 515 остальных integration = 532**, 0 failed/ignored; static/doctest/rustdoc зелёные. Benchmark имеет 13/13 parity, но A/A превысил 5%, поэтому accepted same-source baseline не заявлен. Полный diff, measurements, defects и limitations находятся в основном stage document 7G.3. Следующий этап — только 7G.4.
