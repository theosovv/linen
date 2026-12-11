# Этап 7B — SDD, structured graph scaffold и независимые contract tests

- Статус: подготовительный diff и полный production 7B завершены 2026-12-11; следующий этап — 7C.
- Исполнитель подготовительной задачи: агент.
- Основной parser/sema/pattern-analysis/evaluator/lowering: человек.
- Основной stage document: `docs/development/stages/stage-07b-structured-graph-construction.md`.
- Связанные ADR: `0023`, `0004`, `0007`, `0012`, `0019`, `0021`, `0022`.

## Контекст

- Этап 7A завершён; baseline `cargo test --all-targets --locked` зелёный: 348 integration + 5 allocation tests, дерево до задачи чистое.
- Пользователь явно выбрал SDD + scaffold + tests, nominal types, arbitrary текущие field types, nested ADT + wildcard/binding patterns, PascalCase constructors, selected-only match, exact fields, private-type rejection и отдельный analysis budget.
- Цель — устранить контрактные неоднозначности и подготовить проверяемые точки ручной реализации, а не объявить заглушки работающим production.

## Задача

1. Обновить SPEC до 0.12.0, создать ADR 0023, stage/task documents и compatibility/changelog записи.
2. Добавить syntax/Typed AST/resolved ID/storage/diagnostic/config representations и mechanical facade plumbing.
3. Реализовать lexical `|` поддержку и mechanical helpers без structured runtime operations.
4. Оставить ровно десять перечисленные entry-point заглушки для основной семантики человека.
5. Добавить independent structured contract tests, pattern matrices, analytic Stack/Parallel audio, source-order/budget/origin cases и ordinary-language fixtures.
6. Запустить compile/static/full checks, перечислить ожидаемые failures и не объявлять production 7B завершённым.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/**`;
- `src/**` только для согласованного scaffold/representations/mechanical plumbing;
- `tests/**`, `fixtures/**`, `test-support/reference/**`.

`README.md`, `src/main.rs`, Cargo manifests, toolchain и dependencies запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Основные parser/sema/pattern-analysis/evaluator/lowering algorithms агентом, placeholder success или скрытый fallback.
- Generics/recursive types/rest/literal/or/guard patterns, runtime ADT/branch, arbitrary postfix access и Type.Variant qualification.
- PM/FM-01/FM-02, stdlib/Engine/realtime/optimizer/events/voices/probes, 7C+ и stable bytecode ABI.
- Новые dependencies/toolchain/CLI flags, `src/main.rs`, ignore/delete/ослабление tests или рост tolerances.
- Объявление variants/records/match работающими до production acceptance.

## Test-facing representations

```text
syntax::{TypeDecl, TypeDeclKind, VariantDecl, FieldDecl,
         ConstructorExpr fields, MatchArm, Pattern, PatternKind, FieldPattern}
sema::{TypeId, VariantId, FieldId, Type::{Record,Variant},
       TypedTypeDecl, TypedVariantDecl, TypedFieldDecl,
       TypedExprKind::{Record,Variant,FieldAccess,Match},
       TypedPattern/TypedMatchArm, PatternLimits}
ExportedSymbol::{Value,Function,Type,Variant}
CompileConfig.patterns = PatternLimits { max_analysis_steps: 100_000 }
TokenKind::Pipe
ErrorCode::{UnknownType,NonExhaustiveMatch,UnreachablePattern,UnknownField,
            MissingField,DuplicateField,PatternAnalysisLimit}
```

Точные нестабильные Rust fields могут уточняться человеком без изменения independent expected. Structured value lowering обязан перейти к GraphValue<NodeId>; один NodeId не является достаточным final representation для structured arguments/results.

## Десять явных временных заглушек

1. `syntax::parser::Parser::parse_type_declaration`.
2. `syntax::parser::Parser::parse_constructor`.
3. `syntax::parser::Parser::parse_match_expression`.
4. `sema::check::resolve_named_type`.
5. `sema::check::check_type_declaration`.
6. `sema::check::check_constructor`.
7. `sema::check::check_field_access`.
8. `sema::check::check_match`.
9. `sema::check::ExpansionEvaluator::evaluate_structured_expression`.
10. `ir::lower::lower_structured_expression`.

Каждая достижима только новым stage-7B syntax/Typed variant. Старые programs не содержат новых заглушек. Все десять удаляются до production-завершения этапа.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| §4.3/§4.6 syntax | types/constructors/match/patterns/spans, malformed и PascalCase | Explicit AST/tokens/offsets |
| Nominal/modules | IDs, equal shapes, exports/private signatures, type-only imports | Explicit IDs/codes/SourceIds/spans |
| Fields/typing | exact/unknown/missing/duplicate, lifts, projections, arm results | Declared field/types table и explicit Typed AST |
| Coverage/budget | unit/record/nested, wildcard/binding, missing/unreachable, zero/exact/over | Hand-built matrices и manual cell counts |
| Evaluation/lowering | selected-only, generic/concrete, eager leaves, sharing/fresh, origins | Explicit graph/root/state counts и runtime controls |
| §9 FM reference | Operator/Algorithm Stack/Parallel с dynamic fields | Independent recurrence и analytic samples |
| §5.11/§7 | permutations/repeated process/partitions/reset/strip/CLI | Structural equality и repeated exact output |
| Compatibility | все прежние tests/fixtures/WAV/CLI | Старые expected; документированный pipe token break |

Expected не вычисляется production structured parser/sema/lowering. Audio использует independent phase/frequency recurrence. Diagnostics проверяют structured code, SourceId и byte spans; multi-source cases создают synthetic in-memory sources. Fixture files дополнительно служат production CLI/reference scenarios.

## Критерии приёмки

- [x] Изменения ограничены allowlist и выбранным stage-7B контрактом.
- [x] Ровно десять `todo!`, никаких других placeholders или ignored tests.
- [x] Tests покрывают normal/edge/error/determinism/budget/origin cases с independent expected.
- [x] Все прежние behavioral tests и allocation scenarios проходят без ослабления; pipe vector соответствует новой спеке.
- [x] Все targets компилируются, static/doc checks запущены, ожидаемые failures перечислены.
- [x] Документация не обещает работающий production 7B до ручной реализации.

## Обязательные команды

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

Дополнительно выполняется поиск `todo!`/`unimplemented!` в `src` и прежних compatibility/allocation suites.

## Отчёт об исполнении — 2026-12-10

- Изменённые files ограничены allowlist: SPEC/ADR/stage/task/status documents, mechanical `src` scaffold, tests/fixtures и test-support reference. `README.md`, `src/main.rs`, Cargo manifests, dependencies и toolchain не изменены.
- Добавлены 29 structured integration tests и один real CLI test, шесть fixture files и independent Stack/Parallel reference. Oracles не вызывают production structured parser/sema/lowering для expected.
- Все targets компилируются. `cargo fmt --check`, `git diff --check`, clippy `-D warnings`, doctest (1 passed) и rustdoc `-D warnings` успешны.
- Aggregate: **378 integration + 5 allocation = 383; 357 passed, 26 expected failed, 0 ignored**. Все 353 прежних tests проходят. Structured suite — 4 passed/25 expected failed; CLI — 35 passed/1 expected failed.
- Failures ограничены `parse_type_declaration` (18 structured), `parse_constructor` (4 structured + 1 CLI), `parse_match_expression` (2) и `resolve_named_type` (1). Остальные шесть заглушек пока недостижимы.
- В `src` ровно десять документированных `todo!`, `unimplemented!()` отсутствует. Placeholder success, ignored tests и hidden fallback отсутствуют.
- Подготовительные review-исправления касались только test helpers/oracles и conventional clippy auto-deref; прежних production defects не обнаружено.
- Оставшиеся ограничения: десять заглушек, основной parser/sema/pattern-analysis/evaluator/lowering, real structured CLI/audio/origins/budgets и полный production DoD не выполнены. Production 7B не завершён.


## Parser production slice — 2026-12-11

- Реализованы `parse_type_declaration`, `parse_constructor`, `parse_match_expression` и supporting variants/patterns/context helpers. Все три parser-заглушки удалены; остаются семь sema/lowering `todo!`.
- Добавлены scoped constructor/scrutinee handling, exact AST/spans, malformed diagnostics, depth/node boundaries, non-default SourceId и module export/qualified-pattern checks. Diff ограничен parser/tests и progress docs из отдельного allowlist.
- Structured suite: **13 passed, 20 expected failed только на sema**. Parser/functions/modules: **26/26/28 passed**. Полный aggregate: **384 integration + 5 allocation = 389; 368 passed, 21 expected failed, 0 ignored**.
- Compile/static/doctest/rustdoc/diff checks и прежние compatibility/allocation suites успешны. Оставшиеся failures относятся к `check_type_declaration`, `resolve_named_type` и `check_match`.
- Следующая задача — nominal sema/type declarations. Полный production 7B и structured CLI/audio не заявлены.


## Production acceptance — 2026-12-11

- Реализованы все оставшиеся sema/evaluator/lowering entry points. Все десять исходных временных заглушек и parser stubs удалены; `todo!`/`unimplemented!` в `src` отсутствуют.
- После review-исправлений structured suite — **44 passed**; real structured CLI работает. Финальный aggregate — **395 integration + 6 allocation = 401; 401 passed, 0 failed, 0 ignored** в debug и release.
- Static/fmt/clippy/doctest/rustdoc/diff checks и прежние compatibility/allocation suites успешны. Добавлен regression `fixtures/regression/stage-07b-feedback-previous.ln` для evaluator feedback binding.
- Полный production DoD выполнен. Следующий этап — 7C по отдельной задаче и allowlist.
