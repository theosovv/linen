# Этап 7G — SDD, typed DSP scaffold и независимая migration acceptance

- Статус: полная реализация и приёмка 7G завершены 2026-12-12 по `SPEC.md` 0.18.0 и ADR 0030/0031; следующий этап — 8A. Native deletion не выполнялся.
- Исполнитель: агент; первоначальный SDD/scaffold формат был расширен пользователем до полной реализации.
- Основной stage document: `docs/development/stages/stage-07g-dual-source-dsp-migration.md`.
- Связанные ADR: `0030`, `0031`; дополняются `0003`, `0005`–`0009`, `0013`, `0015`–`0017`, `0019`, `0024`–`0026`, `0029`.

## Контекст

- 7F завершён; pre-change HEAD `169c7ca99c0c383b97cdfd14f942cb0989756d56`, clean branch `stage-7G`.
- Pre-change `cargo test --all-targets --locked` прошёл без failed/ignored; historical 7F acceptance — 467 integration + 9 allocation tests (476 total).
- Пользователь выбрал максимальную source migration, общие `Sig64` primitives, отдельный U64/SplitMix64 slice, module-per-family A/B alternatives и native deletion только отдельной задачей после измерений и подтверждения.
- Подготовительная задача фиксирует contracts и проверяемые entry points. Она не объявляет новые types/algorithms работающими и не завершает 7G.

## Задача

1. Обновить SPEC до 0.18.0, создать ADR 0030/0031, task/stage documents и changelog/status записи до production-изменений.
2. Добавить `stdlib/native/mixing.ln` как реальный native baseline wrapper и механически обобщить embedded CLI registry.
3. Подготовить typed syntax/sema/IR/bytecode/VM/DSP representations и mechanical plumbing для ADR 0030.
4. Оставить только четырнадцать перечисленных ниже entry-point заглушек; прежние programs не должны проходить через них.
5. Добавить independent primitive/migration vectors, fixtures, source/native A/B checks и раздельный release benchmark.
6. Измерить готовый initial `gain`/`mix` slice, записать фактический canonical decision и ожидаемые failures остальных slices.
7. Запустить focused/static/full checks; не объявлять непроверенные production slices реализованными.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `stdlib/**`;
- `src/**` только для согласованного scaffold/representations/mechanical plumbing и embedded canonical registry;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `benches/**`, `Cargo.toml` только для migration benchmark target.

Новые dependencies, `Cargo.lock`, toolchain, CI и native deletion запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Native deletion, удаление unqualified builtins, implicit source prelude или hidden compiler redirect к stdlib.
- Generic `Signal<T>`, monomorphization, полноценный runtime control flow, dynamic topology, loops или JIT/SIMD/AOT.
- PM/ADSR/events/voices/probes/inspection и другие возможности 8A–9C.
- Empty stdlib modules, placeholder success, ignored tests, новые tolerances и незадокументированные `todo!()`.
- Массовое переписывание historical fixtures и объявление preparatory diff завершением production 7G.

## Test-facing representations

```text
syntax::TokenKind::{U64Literal, Less..GreaterEqual, Xor, ShiftLeft, ShiftRight}
syntax::ExprKind::{Bool, U64, extended BinaryOp}
syntax::TypeName::{Sig64, U64, Bool}
feedback binder: optional `: Sig | Sig64 | U64`

sema::Type::{Sig64, U64, Bool}
sema::BuiltinId: width-specific conversion/math/phase/select IDs appended after DELAY
sema::ResourceModel::{wide_registers, word_registers, predicate_registers}
TypedExprKind::{Bool, U64, LiftFloatToSig64, typed conversions}

ir::ValueType::{Sig64, U64, Bool}
ir::NodeOp::{typed constants/conversions/math/compare/select/phase/word operations}
existing FeedbackRead/Write use their typed result

bytecode::{WideRegister, WordRegister, PredicateRegister}
Bytecode::{wide_register_count, word_register_count, predicate_register_count}
typed instructions and operands for ADR 0030

vm::{wide/word/predicate preallocated banks}
dsp::{Phase, WideFeedback, WordFeedback}
```

Точные нестабильные Rust fields могут уточняться человеком без изменения source syntax, numeric formulas, diagnostics и independent expected. Старые BuiltinId/NodeOp/instruction semantics и stable public API не меняются.

## Четырнадцать явных временных заглушек

1. `syntax::lexer::Lexer::lex_u64_literal`.
2. `syntax::parser::Parser::parse_bool_literal`.
3. `syntax::parser::Parser::parse_extended_binary_expression`.
4. `syntax::parser::Parser::parse_feedback_binder_annotation`.
5. `sema::check::check_extended_binary`.
6. `sema::check::check_extended_feedback`.
7. `ir::lower::lower_stage7g_builtin`.
8. `ir::lower::lower_extended_feedback`.
9. `bytecode::codegen::generate_stage7g_node`.
10. `bytecode::verify::verify_stage7g_instruction`.
11. `vm::execute::execute_stage7g_instruction`.
12. `dsp::phase::Phase::next_sample`.
13. `dsp::state::WideFeedback::write`.
14. `dsp::state::WordFeedback::write`.

Каждая достижима только новым stage-7G syntax/Typed/IR/bytecode variant. Старые programs не содержат новых заглушек. Все четырнадцать удаляются до production-завершения соответствующих slices; `unimplemented!()` и placeholder success запрещены.

## Целевые stdlib/source slices

| Slice | Реальные deliverables | Gate |
|---|---|---|
| 7G.0 | SPEC/ADR/scaffold, `stdlib/native/mixing.ln`, tests/benchmark | Старые tests зелёные; initial measurements записаны |
| 7G.1 | `Sig64`/`Bool`, conversions/math/select/phase, typed feedback, VM/verifiers | Independent primitive/typed/resource/nonfinite vectors |
| 7G.2 | `stdlib/oscillators.ln`, source `pan`, native mirrors | Exact native/source waveforms/pan, partitions/reset/errors/performance |
| 7G.3 | `stdlib/filters.ln` и native mirror | Exact recurrence, multi-state failed-frame safety, long/high-Q/performance |
| 7G.4 | U64 execution, `stdlib/random.ln` и native mirror | Exact SplitMix64 stream/reset/wrap/shift/performance |
| 7G.5 | Per-primitive decisions и accepted public examples | Полный DoD без обязательного deletion |

Empty target modules не создаются заранее. Source algorithms появляются вместе с production slice человека.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| §4.8.7 syntax/types | U64/hex/bool/precedence/feedback annotations, malformed/mixed types | Explicit tokens/AST/types/codes/SourceIds/spans |
| Numeric conversions | Signed zero, NaN/Inf, f32 overflow, U64 max/seed | IEEE casts и явные bit/value vectors |
| Compare/select/math | Ordered/NaN/eager branches, f32/f64 math | Direct Rust-independent expected formulas/fixed values |
| Phase/oscillators | Zero/negative/Nyquist/high frequency, long render, waveform boundaries | Independent `f64` recurrence и analytic waveform formulas |
| PolyBLEP | Strict boundaries, shifted rounding, negative/high rate | Independent correction formula и existing spectral acceptance |
| Pan | `-2/-1/0/1/2`, channels/errors | Independent equal-power f32 formula |
| Filters | Impulse/step/endpoints/high-Q/nonfinite/reset | Independent f64 recurrence и analytic impulse |
| U64/noise | Wrapping, shifts, XOR, seed/reset/repeated streams | Independently рассчитанный SplitMix64 `u64` state |
| Typed feedback | Single/multi-state, failed write ordering, fresh/shared | Explicit state history и unchanged failed-state vectors |
| Migration | Native/source A/B, optimizer modes, partitions/reset/PCM | Native baseline плюс independent expected, не production self-oracle |
| Registry/modules | Symmetric imports, identical/conflicting/unknown paths | Exact E2201/E2204 behavior и source IDs |
| Resources | Typed register/state/memory counts, verifier corruption | Independently посчитанный layout и max budget boundaries |
| Performance | Compile/create/VM-only/end-to-end, 9 repetitions/median | External `Instant` release harness, не CI timing assertion |

Native/source arithmetic, U64 streams, state/frame indices, PCM, partitions/reset и optimized/unoptimized pairs сравниваются точно. Independent transcendental audio использует существующий `2e-5 + 2e-5 * abs(expected)` без увеличения.

Canonical source принимается только при numeric/resource/zero-allocation gates и не более 5% median VM-only/end-to-end regression в corresponding optimization mode. Physical typed registers могут отличаться и публикуются; delay bytes и logical state equations не меняются.

## Критерии приёмки подготовительной задачи

- [x] Изменения ограничены allowlist и ADR 0030/0031.
- [x] Не более четырнадцати документированных `todo!`; других placeholders/ignored tests нет.
- [x] Initial native mirror реально работает через library и embedded CLI.
- [x] Tests имеют independent expected и покрывают normal/edge/error/determinism/resource cases.
- [x] Все прежние behavioral/allocation tests проходят без ослабления.
- [x] Benchmark различает native/source и `None`/`Baseline`, измеряет compile/create/VM-only/end-to-end.
- [x] Initial `gain`/`mix` benchmark запущен; фактические numbers/decision записаны.
- [x] Compile/static/doctest/rustdoc/diff checks запущены, все ожидаемые failures перечислены.
- [x] Документация не обещает production 7G или deletion до ручной реализации и acceptance.

## Обязательные команды

```bash
cargo test --all-targets --locked --no-run
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --test migration --locked --no-fail-fast
cargo test --test stdlib --locked
cargo test --test cli --locked
cargo test --test compatibility --locked
cargo test --test differential --locked
cargo test --test properties --locked
cargo test --test allocations --locked
cargo test --all-targets --locked --no-fail-fast
cargo test --all-targets --release --locked --no-run
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
git diff --check
```

Дополнительно выполняется поиск `todo!`/`unimplemented!` в `src`, проверка ровно четырнадцати разрешённых заглушек и `git status`. Production acceptance после ручной реализации обязан повторить полный debug/release suite без failures и benchmark каждого accepted family.

## Отчёт об исполнении

- Diff ограничен согласованным `src/**`, SDD/docs, `stdlib/**`, tests/fixtures/test-support и `benches/migration.rs` с отдельным bench target. Dependencies, lockfile, toolchain, CI и native deletion не изменялись.
- Реализованы все ADR 0030 primitives, typed register/state/verifier/VM layers и source oscillator/pan/one-pole/SplitMix64 algorithms. RBJ получил `deferred` по atomic multi-state причине; native mirror сохранён.
- Добавлены 16 migration integration tests, один real CLI и один allocation test. Все четырнадцать первоначальных временных `todo!` удалены; `todo!`/`unimplemented!` в `src` отсутствуют, ignored tests нет.
- Финальный debug и release: **489 integration + 11 allocation = 500**, 0 failed/ignored в каждом. Focused/static/doctest/rustdoc/fmt/diff checks успешны.
- После отдельных compile/create и `CompiledProgram → Engine → WAV` measurements с 21 repetition/median `gain` получил `migrated`; остальные algorithms — `retained native` по 5% budget, RBJ — `deferred`. Source alternatives и native baselines сохранены.
- Полная benchmark environment/table, baseline discrepancy, исправления test-side errors и ограничения записаны в `docs/development/stages/stage-07g-dual-source-dsp-migration.md`; migration outcome также добавлен в `docs/development/dsp-inventory.md`.
- Следующий этап — 8A по отдельной задаче. Удаление native и изменение unqualified/prelude compatibility требуют нового пользовательского подтверждения.
