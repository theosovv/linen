# Этап 6 — Фильтры, delay и feedback

- Статус: спецификация принята 2026-11-24; подготовительная SDD/scaffold/test-facing задача завершена 2026-12-02; production-алгоритмы, review-исправления и финальная приёмка завершены 2026-12-04.
- Источник требований: `SPEC.md` 0.8.0, разделы 0, 4.8.5–4.8.6, 5.5–5.8, 6.2–6.5, 7–10, 13–14 и этап 6 в разделе 9.
- Связанные ADR: `0008`, `0017`; сохраняются `0001`–`0007`, `0009`, `0011`–`0016`.
- Базовый этап 5D завершён; его исторические отчёты не переписываются.
- Блокирует: завершение filters/delay/feedback; не разрешает этап 7 в том же diff.

## 1. Контекст

После 5D production path поддерживает функции, mono/stereo, deterministic noise и явные PolyBLEP-осцилляторы. Этап 6 добавляет динамические фильтры, статический delay с предварительно вычисляемой памятью и общий feedback с доказуемой односемпловой задержкой. Пользователь выбрал подготовительную схему: агент пишет SDD, mechanical representations/plumbing, independent references/tests и явно перечисленные заглушки; человек реализует основной parser/sema/lowering и DSP transitions.

## 2. Ожидаемый результат после production-завершения

- `one_pole_lowpass(input, cutoff)` и `biquad_lowpass(input, cutoff, q)` работают через source → Typed AST → IR → bytecode → VM → WAV по ADR 0017.
- `delay(input, seconds)` использует checked static seconds → frames conversion, preallocated zeroed ring buffer и total memory budget по ADR 0008.
- `feedback(previous, initial) { body }` возвращает текущий body, а `previous` содержит body предыдущего frame; paired read/write разделяют fresh/resettable state.
- NaN/Inf не записываются в filter/delay/feedback state; runtime diagnostics сохраняют code, origins и absolute frame index.
- Все новые ops получают descriptors, resources/capabilities, verifiers, independent reference, differential/property/block/reset/allocation и compatibility coverage.
- Все предыдущие samples/WAV/diagnostics проходят без незадокументированных изменений.

## 3. Объём и allowlist подготовительной задачи

### Документация

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`;
- `docs/**`.

### Production-каркас

- `src/syntax/**`, `src/sema/**`, `src/ir/**`, `src/bytecode/**`, `src/dsp/**`, `src/vm/**`, `src/render/**`;
- `src/api.rs`, `src/diagnostic.rs`;
- `src/main.rs` — только инициализация `RenderConfig.max_delay_buffer_bytes` по умолчанию, без CLI-изменений.

Production агента ограничен descriptors, enum/representation variants, configuration/resource plumbing, mechanical codegen/verifier/VM dispatch и заглушками из §6. Основные parser/sema/lowering и числовые algorithms принадлежат человеку.

### Tests и oracles

- `tests/**`, `fixtures/**`, `test-support/reference/**`.

`README.md`, `Cargo.toml`, `Cargo.lock`, toolchain, dependencies, CLI options и module/package infrastructure не меняются. До production-завершения новые возможности нельзя объявлять работающими.

## 4. Нецели

- Highpass/bandpass/multimode filters, SVF/ladder, coefficient smoothing и другие filter algorithms.
- Dynamic/fractional/interpolated delay, duration literals вне `render`, sample-based public delay API и изменение CLI.
- Higher-order functions, anonymous closures, arbitrary cyclic IR, dynamic graph/topology и feedback без встроенной односемпловой задержки.
- Probes backend/UI, events, variants/records, modules/stdlib, stable bytecode ABI и последующие этапы.
- Новые dependencies/toolchain, ignored tests, повышение tolerances или placeholder success.
- Объявление этапа завершённым до удаления всех заглушек и выполнения полного DoD.

## 5. Контракты реализации

1. Добавляются `BuiltinId` для `one_pole_lowpass`, `biquad_lowpass` и `delay` с сохранением numeric IDs прежних builtins. Descriptors содержат сигнатуры, statefulness, capabilities и fixed resources; dynamic delay frames принадлежат конкретному IR node.
2. `RuntimeCapability::Delay` применяется к delay/feedback. `NodeDescriptor` дополнительно сообщает call-specific delay frames без unchecked byte multiplication.
3. Filter state использует `f64`, delay/feedback state — `f32`. Все state updates атомарны относительно runtime errors; reset не выделяет память.
4. Delay seconds проверяются при declaration и каждой function конкретизации. `E2104`/`E2105` имеют общий Float-приоритет, `E2108` обозначает finite non-positive/rounded-to-zero, `E4002` — frame overflow, `E4004` — protective total buffer budget.
5. `check` выполняет intrinsic delay validation с 48 000 Hz, но не применяет 64 MiB protective budget. Compile/run используют выбранный sample rate и configured budget; ноль запрещает delay.
6. Feedback binder получает resolved `BindingId`, виден только в body и обозначает предыдущий body sample. Initial — checked Float; body — Sig с обычным Float lift. Feedback read/write получают один StateId и проходят явные pairing/order verifier rules.
7. Runtime `E4001` использует full-call origin у filters/delay, body origin у feedback write и absolute frame index. На ошибочном frame состояние не меняется.
8. Existing eager roots, one-time arguments, sharing/fresh state, inner-to-outer calls, debug stripping и sample-major execution сохраняются.

## 6. Разрешённые временные заглушки

Только следующие entry points могут содержать `todo!("stage 6: ...")`:

1. `syntax::parser::parse_feedback` — grammar, spans и AST construction связанного feedback-блока.
2. `sema::check::check_feedback` — scope/resolved binder, initial/body typing и Typed AST construction.
3. `sema::check::checked_delay_frames` — concrete seconds validation и checked sample-rate conversion с diagnostics.
4. `ir::lower::lower_stage6_builtin` — one-time lowering filters/delay и call-specific frames/origins.
5. `ir::lower::lower_feedback` — paired read/write lowering, state identity, roots и origins.
6. `ir::verify_delay_budget` — canonical checked total delay-buffer accounting и `E4004`.
7. `dsp::OnePoleLowpass::next_sample` — one-pole parameters/endpoints/equation/atomic state.
8. `dsp::BiquadLowpass::next_sample` — RBJ coefficients/endpoints/recurrence/atomic state.
9. `dsp::Delay::next_sample` — checked ring-buffer read/write/cursor transition.

Constructors/reset/accessors, descriptors, AST/Typed AST/IR/bytecode representations, mechanical verifier/codegen/VM plumbing и feedback read/write transitions не должны быть placeholder success. Прежние programs не проходят через новые заглушки. Все девять удаляются до завершения этапа 6.

## 7. Порядок production-реализации человеком

1. Реализовать feedback parser/sema и checked delay seconds; прогнать syntax/scope/type/diagnostic vectors, включая functions и call origins.
2. Реализовать lowering filters/delay/feedback и delay-budget verification; проверить exact graphs, pairing, state ownership и canonical error order.
3. Реализовать три DSP transitions по ADR 0008/0017 без общего кода с independent reference; прогнать analytic impulse/step/boundary/nonfinite cases.
4. Удалить все девять `todo!`, прогнать generated differential/properties, long/reset/partition/debug-strip/allocation scenarios.
5. Выполнить real CLI `check`/`run` для filters/delay/feedback, runtime/atomic errors, repeated-process determinism и разные sample rates/block sizes.
6. Записать фактические результаты отдельным разделом, обновить README только после реальной работы и отметить этап завершённым после полного DoD.

## 8. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| ADR 0017 — descriptors/typing | names, signatures, lifts, conflicts, negative types | Exact descriptors, IDs, codes и spans |
| One-pole | impulse/step, interior, zero/negative/Nyquist/high cutoff | `a × (1−a)^n`, step sum и fixed arrays |
| RBJ lowpass | impulse/step, coefficient normalization, Q clamp/endpoints | Отдельная RBJ recurrence и analytic transfer |
| Runtime state | NaN/Inf input/params/state, reset, long render | Exact error frame/origin и unchanged-state vectors |
| ADR 0008 — delay seconds | finite positive, rounding half, zero/negative/rounded-zero/overflow | Explicit seconds×rate calculations, `E2105/E2108/E4002` |
| Delay runtime/resources | frames 1/2/3/N, ring wrap, zero budget/exact/over | Explicit shifted arrays и `frames×4` sums |
| Feedback | initial/previous recurrence, body lift, scopes, fresh/sharing/reset | Hand-written recurrence/fixed arrays |
| IR/bytecode | read/write pairing, cycles, registers/state/origins/corruption | Explicit graphs/instructions и typed errors |
| Cross-cutting | partitions, differential/properties, debug strip, allocations | Independent reference и exact repeated samples |
| Compatibility | все 254 прежних integration + 2 allocation tests | Старые expected без ослабления |

Audio tolerance остаётся `2e-5 + 2e-5 × abs(expected)` для production/reference с одинаковыми специфицированными `f64` transitions. Counts, spans, IDs, state/frame indices, enum/layout и PCM bytes сравниваются точно. Любое отдельное spectral tolerance обосновывается без изменения общего audio tolerance.

## 9. Definition of Done production 6

- [x] Все три builtins и feedback работают через production source → WAV и соответствуют каждой формуле/branch ADR.
- [x] Positive/negative/boundary vectors, sample-rate rounding, nonfinite errors и unchanged-on-error state проверены.
- [x] Delay initial/reset/ring wrap и total memory budget, включая zero/exact/over и VM creation, проверены.
- [x] Feedback initial/one-frame delay/scopes/read-write verification/fresh/sharing/reset проверены.
- [x] Origins, descriptors, resources/capabilities, verifiers и debug stripping покрыты.
- [x] Independent reference, generated differential/properties, variable partitions и long renders проходят.
- [x] Steady-state `render_into`/`reset` остаются allocation-free.
- [x] Все девять временных заглушек удалены; нет ignored tests, новых dependencies или future-stage infrastructure.
- [x] Real CLI check/run/WAV, runtime/atomic error и repeated-process determinism проверены.
- [x] Узкие и общие проверки запущены и прошли; README/docs описывают только фактическую функциональность.

## 10. Критерии приёмки подготовительной задачи

- [x] SPEC/ADR/stage/task зафиксировали контракт до production-алгоритмов.
- [x] Diff ограничен allowlist; ровно девять разрешённых заглушек, никаких других placeholders.
- [x] Все targets компилируются; новые tests имеют independent expected и не используют ignored.
- [x] Все 254 прежних integration + 2 allocation tests проходят.
- [x] Ожидаемые failures достигают только документированных заглушек и учтены честно.
- [x] Статический набор, doctest и rustdoc запущены; production 6 не объявлен завершённым.

## 11. Обязательные команды

Подготовительный diff:

```bash
cargo test --all-targets --locked --no-run
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked --no-fail-fast
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

Дополнительно отдельно запускаются новые filter/delay/feedback suites и прежние compatibility/allocation scenarios. Финальная приёмка после production-реализации использует обычный `cargo test --all-targets --locked` без ожидаемых failures, real CLI scenarios и полный DoD.

## 12. Фактические результаты подготовительной задачи — 2026-12-02

- Спецификация обновлена до 0.8.0; приняты ADR 0008/0017 и созданы stage/task documents. Зафиксированы exact one-pole/RBJ equations и endpoints, static delay seconds → frames, total 64 MiB budget, feedback recurrence и fail-fast unchanged-on-error state.
- Добавлены три builtin descriptors с сохранением прежних numeric IDs, AST/Typed AST/IR/bytecode representations, `Delay` capability, config/resource plumbing, mechanical codegen/verifiers и VM state/dispatch. `src/main.rs` получил только default 64 MiB после отдельного согласования allowlist.
- В production остаются ровно девять разрешённых `todo!`; `unimplemented!()` отсутствует. Старые paths не вызывают их. Constructors/reset/accessors и feedback read/write работают; manual feedback bytecode/reset и IR/bytecode corruption tests проходят.
- Independent reference содержит отдельные filter/delay/feedback transitions и сам проходит analytic one-pole step, RBJ recurrence, exact delay shift и feedback recurrence. Добавлены fixed-seed generators, direct-DFT acceptance, 30 integration tests, один allocation test и шесть fixtures.
- `filters`: 3 passed, 6 expected failed; `delay`: 3 passed, 6 expected failed; `feedback`: 5 passed, 3 expected failed. Дополнительные ожидаемые failures: allocations 1, compatibility 1, differential 2, properties 1.
- Финальный aggregate: **284 integration + 3 allocation tests = 287; 265 integration + 2 allocation passed (267 total), 20 expected failed, 0 ignored**. Все 254 прежних integration + 2 allocation tests проходят. Прежние audio/WAV expected не изменены; механически обновлены только counts 12→15 descriptors и 24→26 diagnostic codes с явными новыми variants.
- `cargo test --all-targets --locked --no-run`, `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны. Полный `--no-fail-fast` завершился только с перечисленными ожидаемыми failures.
- Подготовительные исправления касались test helpers/oracles: exact budget 40/39 bytes, manual missing-write setup, independent impulse input и standard `FRAC_1_SQRT_2`. Дефектов прежнего production-кода не выявлено.
- Основные parser/sema/lowering/DSP, `lower_feedback`, `check_feedback`, `verify_delay_budget`, real CLI/WAV и полный production DoD не проверены/не завершены. Некоторые заглушки пока недостижимы из tests из-за более раннего parser/sema stub. Следующий шаг — ручная реализация по §7 и отдельная финальная приёмка без ожидаемых failures.

## 13. Фактические результаты production 6 — 2026-12-04

- Реализованы parser/sema/lowering и DSP transitions для обоих фильтров, checked delay seconds → frames, ring buffer, paired feedback read/write, origins, verifiers и total delay-buffer budget. Все девять подготовительных заглушек удалены; `todo!()`/`unimplemented!()` в `src` отсутствуют.
- Review выявил два дефекта, которые исправлены с regression-покрытием: checked `f32` conversion `feedback` initial теперь предшествует проверке тела для known literal/function/local values и сохраняет per-call origins; bytecode verifier отклоняет individual и суммарное delay `frames × 4` overflow через `DelayBufferSizeOverflow`. Добавлен `fixtures/regression/stage-06-feedback-initial-error-order.ln` и ручной corruption vector.
- Добавлены source-level recurrence/body-lift/per-call diagnostics, filter full-call origins и absolute frame 75, sample-rate 48 000/8 000 quantization, `check` без protective budget, debug stripping и долгий feedback render на 480 000 frames с побайтовым сравнением WAV при block sizes 128/16.
- `filters`: **10 passed**; `delay`: **12 passed**; `feedback`: **13 passed**; `cli`: **27 passed**; `compatibility`: **12 passed**; differential/properties/allocations также зелёные. Финальный aggregate: **297 integration + 3 allocation tests = 300; 300 passed, 0 failed, 0 ignored**. Все 254 прежних integration + 2 allocation tests проходят без ослабления expected.
- `cargo test --all-targets --locked`, `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны. Первый clippy прогон после review выявил `collapsible_if`; запись исправлена, полный набор повторён успешно.
- Реальные CLI `check`/`run` покрывают filters/delay/feedback fixtures и создают корректные mono PCM16 WAV на 48 frames для 1 ms fixtures и 480 000 frames для долгого feedback. Независимые процессы при block sizes 1/256 дали идентичные WAV bytes. Runtime `E4001` на frame 75 с `--force` сохранил существующий output; temporary files отсутствуют.
- Все пункты §9 выполнены. Новых dependencies, ignored tests, placeholders и future-stage infrastructure нет. Исторические результаты §12 не переписывались. Этап 6 завершён; этап 7 в diff не входит.
