# Этап 7A — SDD, minimal modules scaffold и независимые contract tests

- Статус: подготовительный diff и проверки выполнены 2026-12-04; production 7A остаётся ручной следующей задачей.
- Исполнитель подготовительной задачи: агент.
- Основной module parser/loader/sema/lowering: человек.
- Основной stage document: `docs/development/stages/stage-07a-minimal-modules.md`.
- Связанные ADR: `0022`, `0019`, `0012`, `0007`, `0021`.

## Контекст

- Этап 6H завершён; baseline `cargo test --all-targets --locked` зелёный: 316 integration + 5 allocation tests, дерево до задачи чистое.
- Пользователь явно выбрал SDD + scaffold + tests, namespace imports с обязательным alias, importer-relative canonical paths, builtin-only prelude, first-use instantiation и aggregate limits 128 modules/depth 32.
- Цель — устранить контрактные неоднозначности и подготовить проверяемые точки ручной реализации, а не объявить заглушки работающим production.

## Задача

1. Обновить SPEC до 0.11.0, создать ADR 0022, stage/task documents и compatibility/changelog записи.
2. Добавить module/path/source-set/AST/Typed AST/config/diagnostic representations и mechanical facade plumbing.
3. Реализовать path normalization/source-set utilities и lexical quoted-path/dot support без generic strings.
4. Оставить ровно четыре перечисленные entry-point заглушки для основной семантики человека.
5. Добавить independent module contract tests, analytic audio vectors, source-order/budget/origin cases и две независимые library fixtures + entry.
6. Запустить compile/static/full checks, перечислить ожидаемые failures и не объявлять production 7A завершённым.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/**`;
- `src/**` только для согласованного scaffold/representations/mechanical plumbing;
- `tests/**`, `fixtures/**`, `test-support/reference/**`.

`README.md`, Cargo manifests, toolchain и dependencies запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- Основные parser/loader/resolver/type-checker/lowering algorithms агентом, placeholder success или скрытый fallback.
- Package/manifest/registry/network, selective/re-export forms, stdlib layout, 7B+ и stable bytecode ABI.
- Новые dependencies/toolchain/CLI flags, ignore/delete/ослабление tests или рост tolerances.
- Перевод existing single-file CLI на неработающий scaffold или объявление modules работающими до production acceptance.

## Test-facing representations

```text
ModulePath / ModuleId / ModuleSourceSet / ModuleLimits
ModuleGraph / ParsedModule / ResolvedImport
syntax::{Module, ModuleKind, ModuleTopDecl, ImportDecl, ModulePathLiteral}
Identifier.namespace: Option<Box<Identifier>>
sema::{TypedModuleGraph, TypedModule, TypedModuleTopDecl, ExportedSymbol}
CompileConfig.modules = ModuleLimits { max_modules: 128, max_depth: 32 }
TokenKind::{ModulePath,Dot}
ErrorCode::{InvalidModulePathLiteral,ModuleCountLimit,ModuleDepthLimit,
            InvalidModulePath,MissingModule,ModuleCycle,PrivateModuleMember}
check_modules / compile_modules + owning outcomes
```

Точные нестабильные Rust fields могут уточняться человеком без изменения independent expected. ModuleId не заменяет SourceId; resolved BindingId/FunctionId уникальны внутри compilation.

## Четыре явные временные заглушки

1. `syntax::parser::parse_module_with_config`.
2. `module::load_module_graph`.
3. `sema::check::check_modules`.
4. `ir::lower::lower_modules`.

Каждая достижима только новым stage-7A API. Старые single-file paths не содержат новых заглушек. Все четыре удаляются до production-завершения этапа.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| §4.14 syntax | imports/exports/qualified spans, malformed forms | Explicit AST/tokens/offsets |
| Paths/source set | normalization, invalid/escape/duplicate, same basename | Hand-written strings и exact error variants |
| §5.16 graph | missing/cycles/diamond/repeated aliases/unused files | Explicit canonical graph/order и exact diagnostics |
| Visibility/sema | private/unknown/duplicates, values/functions, entry rules | Codes/SourceIds/primary/secondary spans |
| Evaluation/origins | first-use/eager/sharing/fresh, compile/runtime origins | Node/root counts, analytic samples и explicit spans |
| §10.1 budgets | source/token/AST/module count/depth zero/exact/over | Manual counts и independent lexer |
| §5.11/§7 | supplied permutations/repeated process/partitions/reset/strip | Structural equality и repeated exact output |
| Compatibility | все прежние tests/fixtures/WAV/CLI | Старые expected без изменений |

Expected не вычисляется production module loader/lowering. Для audio используется непосредственная analytic sine formula. Diagnostics проверяют structured code, SourceId, byte spans и call order. Multi-source tests создают synthetic in-memory sources; fixture files дополнительно служат production CLI/reference scenarios.

## Критерии приёмки

- [x] Изменения ограничены allowlist и выбранным stage-7A контрактом.
- [x] Ровно четыре `todo!`, никаких других placeholders или ignored tests.
- [x] Tests покрывают normal/edge/error/determinism/budget/origin cases с independent expected.
- [x] Все прежние tests и allocation scenarios проходят без ослабления.
- [x] Все targets компилируются, static/doc checks запущены, ожидаемые failures перечислены.
- [x] Документация не обещает работающий production 7A до ручной реализации.

## Обязательные команды

```bash
cargo test --all-targets --locked --no-run
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --test modules --locked --no-fail-fast
cargo test --all-targets --locked --no-fail-fast
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

Дополнительно выполняется поиск `todo!`/`unimplemented!` в `src` и прежних compatibility/allocation suites.

## Отчёт об исполнении — 2026-12-04

- Изменённые файлы ограничены согласованным allowlist: SPEC/ADR/stage/task/status documents, mechanical `src` scaffold, `tests/diagnostics.rs`, новый `tests/modules.rs` и три `fixtures/valid/stage-07a` files. README, Cargo manifests, toolchain, dependencies и `src/main.rs` не изменены.
- Добавлены 23 module integration tests. Независимые oracles: hand-written paths/spans/counts, independent lexing, manual AST count, structural source-order equality, explicit graph counts и analytic sine samples. Multi-source cases создаются в памяти; fixture test использует checked-in sources без внешнего I/O.
- Все targets компилируются. `cargo fmt --check`, `git diff --check`, clippy `-D warnings`, doctest (1 passed) и rustdoc `-D warnings` успешны.
- Aggregate: **339 integration + 5 allocation tests; 322 integration + 5 allocation passed (327 total), 17 expected failed, 0 ignored**. Все 316 прежних integration + 5 allocation tests проходят. Module suite: 6 passed, 17 failed только на `parse_module_with_config` (3) и `load_module_graph` (14).
- Подготовительные ошибки относились к test helper shadowing/span selection и conventional clippy `len_without_is_empty`; они исправлены без изменения production semantics. Дефектов прежнего production-кода не выявлено.
- Оставшиеся ограничения: четыре документированные заглушки, основной parser/loader/sema/lowering, real CLI provider/check/run, working audio/origin/budget scenarios и полный DoD не выполнены. `check_modules`/`lower_modules` пока не достигаются из tests. Production 7A не завершён.
