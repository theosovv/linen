# Этап 6 — SDD, filters/delay/feedback scaffold и независимые contract tests

- Статус: подготовительная задача завершена 2026-12-02; production 6 остаётся ручной следующей задачей.
- Исполнитель подготовительной задачи: агент.
- Основной parser/sema/lowering/DSP: человек.
- Основной stage document: `docs/development/stages/stage-06-filters-delay-feedback.md`.
- Связанные ADR: `0008`, `0017`.

## Контекст

- Этап 5D завершён; исходный `cargo test --all-targets --locked` запущен и зелёный, дерево до задачи чистое.
- Пользователь явно выбрал one-pole + RBJ lowpass, static Float seconds для delay, связанный feedback со встроенным 1-frame delay, fail-fast state protection и total delay-buffer budget 64 MiB.
- Duration literals вне `render` не добавляются. Dynamic delay и другие filter modes не входят.
- Цель — устранить контрактные неоднозначности и подготовить проверяемые точки ручной реализации, а не объявить заглушки работающим production.

## Задача

1. Обновить SPEC до 0.8.0, создать ADR 0008/0017, stage/task documents и compatibility/changelog записи.
2. Добавить builtin/AST/Typed AST/IR/bytecode/VM/DSP representations и mechanical descriptor/config/codegen/verifier/state plumbing.
3. Оставить ровно девять перечисленных entry-point заглушек для основной семантики человека.
4. Добавить independent filters/delay/feedback reference, fixed-seed generation, analytic/state/resource tests, positive/negative/boundary cases и fixtures.
5. Запустить compile/static/full checks, перечислить ожидаемые failures и не объявлять production 6 завершённым.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/**`;
- `src/syntax/**`, `src/sema/**`, `src/ir/**`, `src/bytecode/**`, `src/dsp/**`, `src/vm/**`, `src/render/**`;
- `src/api.rs`, `src/diagnostic.rs`;
- `src/main.rs` — только default-инициализация delay budget в `RenderConfig`;
- `tests/**`, `fixtures/**`, `test-support/reference/**`.

Production разрешён только как representations, descriptors, mechanical plumbing и явные заглушки. `README.md`, Cargo manifests, toolchain, dependencies и другие paths запрещены.

## Нецели

- Основные parser/sema/lowering/DSP algorithms агентом, placeholder success или скрытый fallback.
- Dynamic/fractional delay, suffix duration вне render, другие filters, probes UI/backend и следующие этапы.
- Новые dependencies/toolchain/CLI flags, ignore/delete/ослабление tests или рост tolerances.
- Объявление новых возможностей работающими или этапа завершённым в подготовительном diff.

## Test-facing representations

```text
BuiltinId::{ONE_POLE_LOWPASS,BIQUAD_LOWPASS,DELAY}
NodeOp::{OnePoleLowpass,BiquadLowpass,Delay,FeedbackRead,FeedbackWrite}
Instruction::{OnePoleLowpass,BiquadLowpass,Delay,FeedbackRead,FeedbackWrite}
dsp::{OnePoleLowpass,BiquadLowpass,Delay}
ExprKind::Feedback / TypedExprKind::Feedback
RuntimeCapability::Delay
ErrorCode::{InvalidDelay,DelayMemoryLimit} -> E2108/E4004
RenderConfig/VmConfig.max_delay_buffer_bytes = 67_108_864
```

Точные нестабильные Rust fields могут уточняться человеком без изменения independent expected. Feedback state identity должна быть типизированной/проверяемой, а read/write разделяют один StateId.

## Девять явных временных заглушек

1. `syntax::parser::parse_feedback`.
2. `sema::check::check_feedback`.
3. `sema::check::checked_delay_frames`.
4. `ir::lower::lower_stage6_builtin`.
5. `ir::lower::lower_feedback`.
6. `ir::verify_delay_budget`.
7. `dsp::OnePoleLowpass::next_sample`.
8. `dsp::BiquadLowpass::next_sample`.
9. `dsp::Delay::next_sample`.

Каждая достижима только новым stage-6 operation. Старые paths не содержат новых глобальных заглушек. Все девять удаляются до production-завершения этапа.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| ADR 0017 — one-pole | initial/impulse/step/interior/endpoints | Explicit `a × (1−a)^n` и fixed vectors |
| ADR 0017 — biquad | normalized coefficients/recurrence/Q boundaries | Separate RBJ formulas и fixed vectors |
| Runtime protection | NaN/Inf, error origin/frame, unchanged state/reset | Explicit transition expectations |
| ADR 0008 — delay | seconds conversion, ring delay, memory budget | Explicit shifted arrays и byte sums |
| ADR 0008 — feedback | initial/previous body, scope/sharing/fresh/reset | Hand-written recurrence |
| §5.5–§5.7 | descriptors, IR/bytecode/VM, origins/resources/state | Exact enums/counts/spans/corruption errors |
| §7.4–§7.6 | partitions/reset/reference/generated corpus | Independent test-support implementation |
| Compatibility | все прежние tests/fixtures/WAV/CLI | Старые expected без изменений |

Expected не вычисляется production DSP. Reference реализует formulas/state machines отдельно и сам проверяется analytic vectors. Diagnostics проверяют code, SourceId, primary/call spans и frame index. Audio использует существующий abs+rel tolerance.

## Критерии приёмки

- [x] Изменения ограничены allowlist и выбранным stage-6 контрактом.
- [x] Ровно девять `todo!`, никаких других placeholders или ignored tests.
- [x] Tests покрывают normal/edge/error/state/resource/verifier cases с independent expected.
- [x] Все прежние tests и allocation scenarios проходят без ослабления.
- [x] Все targets компилируются, static/doc checks запущены, ожидаемые failures перечислены.
- [x] Документация не обещает работающий production 6 до ручной реализации.

## Обязательные команды

```bash
cargo test --all-targets --locked --no-run
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked --no-fail-fast
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

Дополнительно выполняется поиск `todo!`/`unimplemented!` в `src`, отдельные stage-6 suites и прежние compatibility/allocation tests.

## Отчёт об исполнении — 2026-12-02

- Изменённые файлы ограничены согласованным allowlist и отдельно разрешённым `src/main.rs` только для default delay budget. SPEC/ADR/stage/task/status documents, mechanical `src` plumbing, tests/fixtures и test-support/reference обновлены; README, Cargo manifests, toolchain и CLI options не изменены.
- Добавлены 30 integration tests, один allocation test, шесть fixtures, independent transitions и fixed-seed generators. Oracles: analytic one-pole formula, separate RBJ recurrence, explicit delay arrays/bytes, hand-written feedback recurrence, exact spans/IDs/state/layout и direct DFT.
- Все targets компилируются. `cargo fmt --check`, `git diff --check`, clippy `-D warnings`, doctest (1 passed) и rustdoc `-D warnings` успешны.
- Aggregate: **284 integration + 3 allocation tests; 265 integration + 2 allocation passed, 20 expected failed, 0 ignored**. Все 254 прежних integration + 2 allocation tests проходят. Failures достигают только девяти документированных заглушек; подробное распределение находится в stage document §12.
- Найденные подготовительные ошибки относились к tests/oracles и были исправлены без изменения production-семантики. Дефектов прежнего production-кода не выявлено.
- Оставшиеся ограничения: основной parser/sema/lowering/DSP, production spectral/allocation/real CLI и полный DoD не выполнены. Подготовительная задача завершена; production 6 не завершён.
