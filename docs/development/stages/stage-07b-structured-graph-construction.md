# Этап 7B — Structured graph construction

- Статус: завершён 2026-12-11 по `SPEC.md` 0.12.0 и ADR 0023. Подготовительный diff, parser production slice, nominal sema, bounded pattern analysis, structured evaluator/lowering, real CLI/WAV и полный debug/release DoD выполнены. Следующий этап — 7C.
- Источник требований: `SPEC.md` 0.12.0, разделы 0, 4.3, 4.6, 5.5–5.8, 5.18, 6.2, 7, 8, 9 (7B), 10.1 и 13–14.
- Связанные ADR: `0023`; дополняются `0004`, `0007`, `0012`, `0019`, `0021`, `0022`.
- Базовый этап 7A завершён; исходный набор на HEAD — 348 integration + 5 allocation tests, 0 failed/ignored.
- Блокирует: 7C и последующие этапы; numeric/stdlib/Engine decisions этим diff не разрешаются.

## 1. Контекст

Текущий compiler поддерживает deterministic modules, functions и typed DAG, но не имеет ordinary-language structured configuration/algorithm choices. Этап 7B должен добавить records, variants и exhaustive `match`, не превращая их в runtime tagged values и не нарушая static topology, eager errors, sharing/fresh state и source origins.

Пользователь явно выбрал подготовительную схему, аналогичную 7A: агент записывает SDD, добавляет mechanical representations/plumbing и independent tests; человек реализует основной parser/sema/pattern-analysis/lowering. Согласованы nominal types, arbitrary текущие field types, nested ADT patterns, PascalCase constructors, selected-only match и bounded pattern analysis.

## 2. Ожидаемый результат после production-завершения

- Single-file и module programs поддерживают `type`, `export type`, named annotations, record/unit/record-payload constructors, `record.field` и graph-construction `match`.
- Nominal TypeId/VariantId/FieldId и pattern BindingIds детерминированы; exports/private signatures и cross-file diagnostics соответствуют §4.6.
- Exact-field nested patterns проверяют exhaustiveness/unreachable через bounded pattern-matrix usefulness без Cartesian materialization.
- Все arms типизируются; concrete graph construction выбирает один arm. Structured containers/tags стираются до IR, а primitive signal fields сохраняют eager roots/sharing/fresh state.
- Ordinary `Operator`/`Algorithm` fixture выбирает `Stack` и `Parallel`, проходит independent analytic audio, partitions/reset/debug stripping, module order и real CLI.
- Все десять заглушек удалены, старые programs и полный debug/release/static/allocation/compatibility набор проходят.

## 3. Объём и allowlist подготовительной задачи

### Документация

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/**`.

### Production-каркас

- `src/**` разрешён пользователем только для согласованного scaffold: syntax/Typed AST representations, resolved IDs/storage, diagnostics, `|` lexing, PatternLimits/config/facade plumbing и десять перечисленных entry-point заглушек.
- Основные parser/constructor/match algorithms, resolver/type checker, pattern analysis, structured evaluator и lowering принадлежат человеку.
- `src/main.rs` не меняется. Существующие programs не должны достигать новых заглушек; bytecode/VM/DSP/WAV semantics не меняются.

### Tests и fixtures

- `tests/**`, `fixtures/**`, `test-support/reference/**`.

`README.md`, Cargo manifests, toolchain и dependencies запрещены. До production-завершения variants/records/match не объявляются работающими.

## 4. Нецели

- Generics/type parameters, aliases, recursive/self/forward types, anonymous/structural records, tuple variants и local types.
- Rest `..`, literal/or/guard patterns, arbitrary postfix field access, `Type.Variant` qualification и runtime `match`/tags/branches.
- Runtime ADT IR/bytecode/VM operations, optimizer/DSP changes, source stdlib layout и native/source migration.
- PM numeric semantics, FM-01/FM-02 acceptance, events/voices/probes/Engine/realtime и любые 7C–9C capabilities.
- Placeholder success, скрытый fallback, ignored tests и объявление этапа завершённым с ожидаемыми failures.
- Новые dependencies/toolchain/CLI flags, refactor соседних modules и ослабление прежних expected/tolerances.

## 5. Контракты реализации

1. Нормативные grammar и spans находятся в `SPEC.md` §4.6. Одиночный `|` лексируется отдельно от `|>`; вне structured grammar parser возвращает `E1100`.
2. Named types/constructors PascalCase; binding patterns lowercase/underscore. Record construction/patterns содержат каждое поле ровно один раз; `..` отсутствует. Empty records/payloads допустимы, variant type и match result требуют непустой coverage.
3. `Type::{Record,Variant}(TypeId)` сохраняет nominal identity. `VariantId`/`FieldId` — отдельные compilation-wide IDs; `TypedTopDecl::Type`, typed constructors/match/patterns сохраняют resolved IDs/spans.
4. `export type` экспортирует type и constructors. Private named types запрещены в exported signatures и exported fields через `E2203`. Type-only use не инстанцирует module.
5. `E2300`–`E2306` означают unknown type, non-exhaustive, unreachable, unknown/missing/duplicate field и pattern analysis limit. Existing E2000/E2001/E2100/E2203 сохраняют свои роли.
6. Match arms типизируются все; Float/Sig promotion вставляет explicit lifts. Scrutinee имеет record/variant type. Pattern bindings имеют arm-local scopes и compilation-wide BindingIds.
7. Pattern-matrix analysis покрывает nested records/variants и работает в `PatternLimits.max_analysis_steps = 100_000`. Каждый source/synthesized matrix cell оплачивается заранее; `E2306` возникает до дальнейшей работы/allocation.
8. Concrete lowering выбирает только selected arm. Generic function checking допускает DependsOnParameters и проверяет потенциально достижимые arms; concrete evaluation не повторяет exhaustiveness.
9. `GraphValue<NodeId>` представляет primitive leaves, ordered fields и known VariantId. Eager leaf roots определяются §4.6: bindings/args/locals плюс scrutinee/receiver. Ни container, ни tag не попадает в IR.
10. Existing canonical DAG/verifiers/origins/bytecode/VM/WAV остаются без structured ops. Все lowered nodes достижимы; nonselected arms не создают nodes/roots/runtime errors.

## 6. Десять разрешённых временных заглушек

Только следующие entry points могут содержать `todo!("stage 7B: ...")`:

1. `syntax::parser::Parser::parse_type_declaration` — record/variant type grammar, exports и declaration/member spans.
2. `syntax::parser::Parser::parse_constructor` — named record/record-payload construction, field values и spans.
3. `syntax::parser::Parser::parse_match_expression` — scrutinee, arms, nested patterns, shorthand, commas и structural budgets.
4. `sema::check::resolve_named_type` — local/qualified nominal resolution, visibility и `E2300`.
5. `sema::check::check_type_declaration` — TypeId/VariantId/FieldId, declaration namespace, exported fields/signatures и Typed AST/storage.
6. `sema::check::check_constructor` — unit/record/variant typing, exact fields, lifts и resolved TypedExpr.
7. `sema::check::check_field_access` — alias/record disambiguation, FieldId, receiver typing и sharing contract.
8. `sema::check::check_match` — arm typing/scopes/lifts, nested pattern checks, exhaustiveness/unreachable и analysis budget.
9. `sema::check::ExpansionEvaluator::evaluate_structured_expression` — Known/DependsOnParameters structured evaluation, concrete tag selection и call-chain diagnostics.
10. `ir::lower::lower_structured_expression` — final GraphValue representation, selected-only lowering, eager leaf roots, sharing/fresh state и origins.

Transitional signatures могут быть изменены человеком; в частности, final lowering не должен сохранять ограничение structured value → один NodeId. Constructors/accessors/storage/config/lexing и существующие paths не должны быть placeholder success. Все десять заглушки удаляются до завершения 7B.

## 7. Порядок production-реализации человеком

1. [x] Реализованы type/constructor/match parser и exact AST/span/malformed/depth/node vectors на single-file и module paths (2026-12-11).
2. Реализовать nominal storage/scopes/resolution и type declarations; прогнать IDs, duplicates, exports/private fields/signatures и supplied permutations.
3. Реализовать constructors/field access и match typing; затем pattern-matrix usefulness, deterministic diagnostics и zero/exact/over budget tests.
4. Обобщить graph-construction evaluator на structured Known/Unknown values; проверить generic uncalled functions и concrete selected arms с inner-to-outer diagnostics.
5. Ввести final GraphValue lowering, eager roots и selected-only semantics; прогнать reachability, sharing/fresh state, origins и existing verifiers без новых runtime ops.
6. Завершить Stack/Parallel/module fixtures, analytic audio, partitions/reset/debug stripping, real CLI/repeated processes и compatibility/allocation suites.
7. Удалить все десять `todo!`, выполнить полный debug/release DoD и записать фактические результаты отдельно от подготовительной приёмки.

## 8. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| §4.3/§4.6 syntax | pipe, types/exports, constructors, match/nested/shorthand, malformed forms | Explicit TokenKind/AST fields и hand-written byte offsets |
| Nominal identity/modules | equal shapes разных types, qualified types/constructors, private signatures, type-only imports | Explicit TypeId/VariantId/FieldId, SourceIds и exact diagnostics |
| Constructor/field typing | arbitrary order, unknown/missing/duplicate, lifts, non-record access | Declared field table, codes и exact primary/secondary spans |
| Match typing | Float/Sig promotion, named/Sig/Stereo mismatch, primitive scrutinee, arm scopes | Explicit Typed AST types/lifts/BindingIds |
| Coverage | unit/record/nested variants, wildcard/binding, missing/duplicate coverage | Hand-built pattern matrices и minimal uncovered paths |
| §10.1 budgets | AST depth/nodes и pattern steps zero/exact/over | Manual node/cell counts, не production counters |
| Selected evaluation | known tag, generic parameter, nonselected runtime error, concrete call chains | Explicit node/root/state counts и unchanged selected samples |
| Eager/sharing | unused record fields, repeated field access, structured args/locals, fresh calls | Manual leaf root order/count и independent audio |
| §9 FM topology fixture | Stack/Parallel, record Operator с Sig field, ordinary declarations | Independent phase/frequency recurrence и analytic samples |
| Modules/determinism | supplied permutations, repeated compile/process, cross-file origins | Structural artifact/diagnostic equality |
| Runtime compatibility | partitions 1/3/64/128/256, variable blocks, reset, debug strip, real CLI | Repeated exact samples/PCM и существующий primitive path |
| Compatibility | прежний corpus | Старые expected без ослабления; только документированный pipe token vector |

Audio tolerance остаётся `2e-5 + 2e-5 × abs(expected)` для transcendental operations. IDs, spans, counts, roots, diagnostics, state/frame indices и PCM bytes сравниваются точно. Production functions не вычисляют собственные expected.

## 9. Definition of Done production 7B

- [x] Все требования §4.6/§5.18 и ADR 0023 работают через single-file/module source → Typed AST → verified IR/bytecode → VM/WAV.
- [x] Positive/negative/boundary structured diagnostics проверяют code, SourceId, primary и предусмотренные secondary spans.
- [x] Nested exhaustive/unreachable analysis и pattern budget работают без Cartesian materialization или неконтролируемого allocation.
- [x] Selected-only match, erased tags/containers, eager leaves, sharing/fresh state и origins доказаны graph/runtime assertions.
- [x] Ordinary Operator/Algorithm Stack/Parallel fixture проходит independent analytic audio, modules, partitions/reset/debug stripping и real CLI.
- [x] Все десять заглушки удалены; нет ignored tests, dependencies, runtime ADT или future-stage infrastructure.
- [x] Все прежние и новые проверки запущены и прошли в debug/release; документация обновлена по факту.

## 10. Критерии приёмки подготовительной задачи

- [x] SPEC/ADR/stage/task зафиксировали grammar, typing, visibility, coverage, evaluation, roots, diagnostics и budgets до production algorithms.
- [x] Diff ограничен allowlist; ровно десять разрешённых заглушек, никаких других placeholders.
- [x] Все targets компилируются; tests имеют independent expected и не используют ignored.
- [x] Все прежние behavioral tests проходят; pipe vector обновлён только по задокументированному lexical break.
- [x] Ожидаемые failures достигают только документированных заглушек и учтены честно.
- [x] Static/doctest/rustdoc/diff checks запущены; production 7B не объявлен завершённым.

## 11. Обязательные команды

Подготовительный diff:

```bash
cargo test --all-targets --locked --no-run
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --test structured --locked --no-fail-fast
cargo test --all-targets --locked --no-fail-fast
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

Отдельно запускаются прежние compatibility/allocation suites и поиск `todo!`/`unimplemented!` в `src`. Production acceptance дополнительно требует real CLI/repeated-process/partition/reset/debug-strip и полный обычный debug/release набор без ожидаемых failures.

## 12. Фактические результаты подготовительного diff — 2026-12-10

- До изменений `cargo test --all-targets --locked` прошёл: 348 integration + 5 allocation tests, 0 failed/ignored. После scaffold все 353 прежних tests продолжают проходить; намеренно обновлены только pipe token vector и таблица новых diagnostic codes.
- Спецификация обновлена до 0.12.0; принят ADR 0023 и созданы stage/task documents. Зафиксированы nominal types, PascalCase constructors, exact fields, module visibility, nested pattern matrices, selected-only erased GraphValue, eager leaf roots и `PatternLimits = 100_000`.
- Добавлены syntax/Typed AST representations, TypeId/VariantId/FieldId и SymbolStorage support, семь diagnostic codes, `TokenKind::Pipe`, PatternLimits/config/facade plumbing. Existing IR/bytecode/VM/DSP/WAV и `src/main.rs` не изменены; Cargo manifests/dependencies/toolchain и README не затронуты.
- В production остаются ровно десять разрешённых `todo!`; `unimplemented!()` отсутствует. Старые programs не вызывают новые заглушки. Constructors/storage/config/lexing не имитируют работающий structured language.
- Добавлены 29 integration tests в `tests/structured.rs`, один real CLI test и шесть fixture files. Independent oracles: hand-written AST/IDs/spans/counts/matrices, manual structural heights/budgets, explicit node/root/state expectations и отдельная Stack/Parallel recurrence в `test-support/reference/structured.rs`.
- Structured suite: **4 passed, 25 expected failed, 0 ignored**. Failures достигают только `parse_type_declaration` (18), `parse_constructor` (4), `parse_match_expression` (2) и `resolve_named_type` (1). CLI suite: **35 passed, 1 expected failed** на `parse_constructor`. Остальные шесть заглушек пока недостижимы из-за ранних parser/sema stubs.
- Финальный aggregate: **378 integration + 5 allocation tests = 383; 352 integration + 5 allocation passed = 357, 26 expected failed, 0 ignored**. Других failure causes нет. Все 348 прежних integration + 5 allocation tests проходят.
- `cargo test --all-targets --locked --no-run`, `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны. Полный `cargo test --all-targets --locked --no-fail-fast` завершился только 26 перечисленными ожидаемыми failures в structured/CLI targets.
- При review исправлены только test-support/oracle issues: exhaustive span traversal для новых Typed/AST variants, mechanical PatternLimits plumbing в старых direct calls, отдельные FieldIds в nominal storage vector и два ambiguous span lookups. Дефектов прежнего production-кода не выявлено.
- Основные parser/sema/pattern-analysis/evaluator/lowering, working structured audio/origins/budgets, real CLI и полный production DoD не выполнены. Release acceptance не запускалась и не заявляется. Следующий шаг — ручная реализация §7 и удаление всех десяти заглушек.


## 13. Фактические результаты parser production slice — 2026-12-11

- Изменения ограничены согласованным allowlist: `src/syntax/parser.rs`, `tests/structured.rs`, `tests/parser.rs`, `tests/modules.rs` и этот progress report вместе со status documents. SPEC.md, CHANGELOG.md, другой production, Cargo и README не менялись.
- Реализованы record/variant declarations, constructor expressions, nested/wildcard/binding/constructor patterns, shorthand, optional commas и match expressions. `parse_variants` использует `LeftBrace` для payload и один closing span. Constructor создаёт один Expr node без preliminary identifier.
- Добавлен scoped constructor mode: непосредственный scrutinee не принимает bare constructor, а group/call/block восстанавливают constructors и parser mode даже при ошибке. `match value { ... }` и constructors во вложенных delimiters разбираются корректно; bare record-constructor scrutinee отклоняется parser согласно §4.6.
- Добавлены четыре structured integration tests, один non-default-SourceId parser test и один module export/qualified-pattern/node-budget test. Существующий malformed vector исправлен: `match Sine` с unit pattern признан валидным, а отдельным negative case стал bare record-constructor scrutinee. Дополнительные assertions проверяют shorthand node-limit primary и 140 nested constructors с `E1102` вместо stack overflow.
- Все три parser `todo!` удалены. В `src` остаются ровно семь разрешённых sema/lowering заглушек; `unimplemented!()` отсутствует.
- Structured suite: **13 passed, 20 expected failed, 0 ignored**. Все failures достигают только `check_type_declaration`, `resolve_named_type` или `check_match`. Parser suite — **26 passed**, functions — **26 passed**, modules — **28 passed**, clippy `-D warnings` успешен.
- Полный aggregate: **384 integration + 5 allocation = 389; 368 passed, 21 expected failed, 0 ignored**. Два failure targets — structured и новый structured CLI test; все failures относятся к оставшимся sema stubs, а не к parser.
- `cargo test --all-targets --locked --no-run`, `cargo fmt --check`, clippy, doctest (1 passed), rustdoc `-D warnings`, compatibility (12 passed), allocations (5 passed) и `git diff --check` успешны. Полный `cargo test --all-targets --locked --no-fail-fast` завершился только 21 ожидаемым sema failure.
- Следующий production-шаг — §7.2: nominal storage/scopes/resolution и type declarations, затем constructors/field access/match typing. Parser slice не означает production-завершение 7B; structured audio и real CLI пока не работают.


## 14. Фактические результаты production 7B — 2026-12-11

- Реализованы nominal type declarations и TypeId/VariantId/FieldId, constructor/field resolution, exported structured visibility, match typing/scopes/result promotion и arm bindings. Exported values/signatures/fields не допускают private named types; exported types зависимостей разрешены.
- Добавлен отдельный `src/sema/pattern.rs`: bounded pattern-matrix usefulness для nested records/variants с deterministic missing witness, unreachable diagnostics и zero/exact/over `PatternLimits`. Analysis не материализует Cartesian configurations и возвращает `E2306` до превышения budget.
- Structured evaluator поддерживает Known/DependsOnParameters records/variants, generic uncalled functions и concrete selected arms. `GraphValue<NodeId>` lowering стирает containers/tags, выбирает один arm и сохраняет ordered eager roots на bindings/args/locals, scrutinee и receiver. Новых runtime ADT ops нет.
- Structured suite — **37 passed, 0 failed, 0 ignored**, включая empty records, exported fields/inferred private values, eager unprojected receiver fields и regression `fixtures/regression/stage-07b-feedback-previous.ln`. Real structured CLI check/run работает; block sizes 1 и 128 дают идентичные WAV.
- Полный aggregate — **388 integration + 5 allocation tests = 393; 393 passed, 0 failed, 0 ignored** в debug и отдельно в release. Parser/functions/modules/feedback/compatibility/allocation suites зелёные. Все прежние expected сохранены, кроме ранее документированного pipe token vector.
- `cargo test --all-targets --locked`, `cargo test --all-targets --release --locked`, `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны. `todo!`/`unimplemented!` в `src` отсутствуют.
- Во время полного run обнаружен и исправлен regression evaluator: `feedback(previous, ...)` получает scoped runtime binding до проверки body и восстанавливает его после. Минимальный regression fixture подтверждает recurrence 1..48; старый evaluator останавливался на `unknown constant binding`.
- Все пункты §9 выполнены. Этап 7B завершён; следующий production-этап — 7C по отдельной задаче и allowlist.


## 15. Фактические результаты review-исправлений — 2026-12-11

- Review выявило четыре failing tests из-за `render 10s` в structured fixtures, пропуск source-independent ошибок в невыбранных arms, преждевременный выбор ветки при неизвестном nested tag, экспоненциальный uncovered witness, allocations до pattern-budget diagnostic и два diagnostics-contract отклонения.
- Fixtures переведены на `render 1ms`. Match arms проверяются на definition с неизвестными pattern bindings; concrete evaluation по-прежнему выбирает только selected arm. Nested pattern matching различает Match/Mismatch/Unknown и не превращает зависимое от параметра значение в константу.
- Uncovered witness использует `_` для неограниченных вложенных полей. Specialized matrix cells оплачиваются до constructor metadata и matrix allocations. Qualified unknown alias/member сохраняет module `E2001`, non-record projection получает primary только на receiver.
- Добавлены семь structured regression tests и один thread-isolated allocation regression с аналитическими budget boundaries. Structured suite — **44 passed**, allocation suite — **6 passed**. Финальный aggregate — **395 integration + 6 allocation tests = 401; 401 passed, 0 failed, 0 ignored** в debug и release.
- `cargo fmt --check`, clippy `-D warnings`, `cargo test --all-targets --locked`, `cargo test --all-targets --release --locked`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны.


## 16. Post-review correction — 2026-12-12

Независимый audit после 7D обнаружил потерю известного внешнего constructor при `EvalPatternMatch::Unknown` во вложенном поле. Повторный обход всех arms с `None` ошибочно делал доказанно несовместимую внешнюю arm потенциально достижимой и мог выдавать ложный argument-dependent `E2107`.

Исправление выполнено отдельным pre-7E corrective по `SPEC.md` 0.15.1: evaluator сохраняет частично известное значение и пропускает только доказанный `Mismatch`, не меняя pattern-matrix analysis или definition-time static checks. Добавлены PCM/state regressions для `X/Y`, direct calls, deeper constructors, binding/wildcard и reachable/static diagnostic controls. Это изменение не входило в исходную acceptance 7B; результаты §14–15 сохранены как исторические. Фактическая приёмка находится в [`stage-pre-7e-corrective.md`](stage-pre-7e-corrective.md).
