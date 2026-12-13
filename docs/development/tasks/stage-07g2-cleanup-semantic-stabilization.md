# Corrective 7G.2 — Cleanup и semantic stabilization

- Статус: завершён 2026-12-13; implementation и полный DoD приняты от audited commit `3ef1ac8890011fd45225779ed492681c255c68d7`.
- Основной stage document: `docs/development/stages/stage-07g2-cleanup-semantic-stabilization.md`.
- Связанные ADR: `0030`, `0031`, `0032`, `0034`, `0035`, `0037`.

## Контекст

Corrective 7G.1 остановлен для аудита. Typed primitives и source algorithms сохраняются; lazy pure regions получают независимую приёмку. `FusedBlock` не устраняет per-node buffers/dynamic dispatch и удаляется как неудачный WIP experiment. Roadmap разделяет record state, backend, production migration и deletion на 7G.3–7G.6.

## Задача

1. Зафиксировать audit verdict, SPEC 0.20.0, ADR 0035/0037 и roadmap 7G.2–7G.6 без retroactive edits исторических reports.
2. Удалить `FusedBlock` из `Baseline`, instruction/verifier/runtime/reuse, сохранив typed optimizer и все non-fusion semantics.
3. Заменить fusion-only tests semantic equivalents и расширить независимую lazy-матрицу SPEC §8.2 приложенной source-first спеки.
4. Расширить migration benchmark absolute timings, environment/lock metadata, A/A noise и Baseline-vs-None reporting.
5. Выполнить focused и полный debug/release/static/doctest/rustdoc/allocation/benchmark DoD, записать фактические suites/totals и удалённые WIP APIs.

## Разрешено менять

- `SPEC.md`, `AGENTS.md`, `README.md`, `CHANGELOG.md`;
- `docs/adr/README.md`, `docs/adr/0031-measured-source-dsp-migration.md`, `docs/adr/0032-typed-lazy-pure-regions-and-fused-blocks.md`, `docs/adr/0034-source-only-dsp-explicit-import-breaking-change.md`;
- `docs/adr/0035-lazy-pure-regions.md`, `docs/adr/0037-source-dsp-performance-acceptance.md`;
- `docs/development/README.md`, этот task и `docs/development/stages/stage-07g2-cleanup-semantic-stabilization.md`;
- `src/bytecode/codegen.rs`, `src/bytecode/fuse.rs` (только удаление), `src/bytecode/instruction.rs`, `src/bytecode/reuse.rs`, `src/bytecode/verify.rs`, `src/vm/execute.rs`;
- `src/ir/lower.rs`, `src/ir/verify.rs` только для подтверждённых новыми tests lazy semantic/verifier дефектов;
- `tests/migration.rs`, `tests/optimizer.rs`, `tests/compatibility.rs`;
- `benches/migration.rs`.

Production-код разрешено менять только в перечисленных файлах. Dependencies, `Cargo.toml`, `Cargo.lock`, toolchain, CI, fixtures, stdlib, public native/source algorithms и исторические stage reports не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Atomic record feedback, `Step.output`/`Step.next` implementation и source RBJ (7G.3).
- `FrameKernelIr`, safe/compiled backend, Cranelift и stress corpus implementation (7G.4).
- Production backend selection, canonical switches и public example migration (7G.5).
- Native deletion, explicit-import breaking change и pre-8A acceptance (7G.6).
- Events/ADSR/PM/voices/probes, 8A+, SIMD, fast-math, JIT/AOT packaging, stable bytecode ABI и hidden fallback.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Fused removal | Нет enum variant/transform/nested executor; прежние optimizer transforms работают | Структурный bytecode layout и полный non-fusion corpus |
| Lazy selected-only | Все widths, condition first, nested true/false, unselected pure NaN/Inf | Явные analytic values и `None` samples |
| Eager fallback | Checked/state/delay/Pan/mutation cases | Exact diagnostic/code/spans/frame и structural eager `select*` |
| Verifier/origins | Malicious types/regions/registers/origins | Явные `BytecodeVerifyError` variants |
| Compatibility | None/Baseline, partitions/reset/poison/stripping/fresh/shared/Engines | Bitwise samples/PCM и exact diagnostics |
| Benchmark | Source/native, None/Baseline, absolute units, A/A, environment | Повторный идентичный measurement и опубликованные formulas |

Expected не вычисляется проверяемой production-функцией. Diagnostic tests проверяют code/kind, `SourceId`, primary/secondary spans и label order. Audio comparisons используют bitwise там, где требует существующий optimized/unoptimized contract, без увеличения tolerances.

## Критерии приёмки

- [x] В production artifact нет `FusedBlock` и nested fused executor.
- [x] Все pre-existing non-fusion semantics сохранены; fusion-only deletions имеют semantic replacements.
- [x] Lazy проходит самостоятельную §8.2 матрицу, включая malicious verifier/origin cases.
- [x] Benchmark воспроизводимо выводит source/native, None/Baseline, absolute units, environment, A/A и Baseline-vs-None.
- [x] Полный debug/release/general/compatibility/differential/properties/allocation/static/doctest/rustdoc набор зелёный.
- [x] Stage report перечисляет удалённые WIP APIs, сохранённые semantic tests, фактические totals/measurements и limitations.
- [x] Roadmap разрешает только 7G.3; 8A остаётся заблокированной до 7G.6.

## Обязательные команды

```bash
cargo test --test migration --locked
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
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
git diff --check
```

## Отчёт об исполнении

Завершено. `FusedBlock` и nested executor удалены; lazy получил 27-test migration suite с generated/verifier/origin coverage и три regression fix. Debug/release all-targets — по **5 library unit + 10 allocation + 496 остальных integration = 511**, 0 failed/ignored; doctest/static/rustdoc зелёные. Isolated release/bench run зафиксировал absolute timings и 12/12 parity, но только 10/24 A/A comparisons прошли все 5% diagnostic thresholds, поэтому accepted performance baseline не заявлен. Полный diff, measurements и limitations находятся в основном stage document 7G.2. Следующий этап — только 7G.3.
