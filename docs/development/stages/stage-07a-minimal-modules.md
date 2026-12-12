# Этап 7A — Minimal modules

- Статус: завершён 2026-12-10 по `SPEC.md` 0.11.0 и ADR 0022. Подготовительный diff, production parser/loader/sema/lowering, explicit CLI provider, regression-исправления и полный debug/release DoD выполнены.
- Источник требований: `SPEC.md` 0.11.0, разделы 0, 4.14, 5.1–5.8, 5.11, 5.16, 6.1–6.2, 7, 8, 9 (7A), 10.1 и 13–14.
- Связанные ADR: `0022`; дополняются `0007`, `0012`, `0019`, `0021`.
- Базовый этап 6H завершён; исходный набор на HEAD — 316 integration + 5 allocation tests, 0 failed/ignored.
- Блокирует: 7B и последующие этапы; package/stdlib layout и другие future stages не разрешаются этим diff.

## 1. Контекст

Текущий production path работает с одним `SourceFile`, хотя `SourceMap`, typed IDs и origins уже поддерживают несколько источников. Для независимых source libraries нужны explicit imports/exports, module identity, deterministic loading и cross-file semantics. Пользователь выбрал подготовительную схему: агент фиксирует SDD, mechanical representations/plumbing, path/lexing utilities и independent contract tests; человек реализует основной module parser/loader/sema/lowering.

## 2. Ожидаемый результат после production-завершения

- Один entry и несколько supplied `.ln` modules компилируются через `use "path.ln" as alias;`, `export let` и qualified `alias.member`.
- Entry-only `render`/`out`, private-by-default declarations, builtin-only prelude и отсутствие implicit stdlib imports соответствуют §4.14.
- Imports разрешаются importer-relative в пределах entry root; canonical paths, missing/cycle/duplicate/private diagnostics и SourceIds детерминированы.
- Import без использования не добавляет IR/state. First-use module instantiation, eager module values, diamond sharing и fresh function state соответствуют ADR 0022.
- Aggregate source/token/AST/module-count/depth budgets работают на loaded graph; существующий expression depth остаётся отдельным.
- Cross-module compile/runtime diagnostics сохраняют definition primary и inner-to-outer origins. Две независимые libraries и entry дают analytic expected audio.
- Library API и real CLI `check`/`run` работают с одним source set независимо от file order, block partition и repeated process. Package manager/registry/manifests отсутствуют.

## 3. Объём и allowlist подготовительной задачи

### Документация

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/**`.

### Production-каркас

- `src/**` разрешён пользователем только для согласованного scaffold: module/path/source-set representations, AST/Typed AST metadata, diagnostic variants, aggregate config plumbing, library facade composition и механические helpers.
- Основные parser/loader/resolver/type-checking/lowering algorithms принадлежат человеку. Existing single-file path, DSP, bytecode и VM semantics не меняются.
- `src/main.rs` в подготовительном diff не переводится на неработающий module path; real CLI остаётся обязательным production-шагом.

### Tests и fixtures

- `tests/**`, `fixtures/**`, `test-support/reference/**`.

`README.md`, Cargo manifests, toolchain и dependencies не меняются. До production-завершения modules не объявляются работающими.

## 4. Нецели

- Selective/unqualified/glob imports, re-export, nested `mod`, generic strings и module expressions.
- Package/manifest/registry/lockfile/semver/network/cache, conditional compilation и stable package/bytecode ABI.
- Public stdlib layout или implicit stdlib prelude, native/source DSP migration, variants/records/match и любые 7B–9C capabilities.
- Изменение VM/DSP/WAV numeric contracts, CLI options или существующего single-file facade.
- Placeholder success, скрытый fallback, ignored tests и объявление этапа завершённым с ожидаемыми failures.

## 5. Контракты реализации

1. `ModulePath` хранит canonical root-relative UTF-8 identity. `ModuleSourceSet` содержит один entry и supplied sources; duplicate canonical paths отклоняются до compilation. Supplied order не задаёт ModuleId/SourceId.
2. Lexer распознаёт quoted module path и qualified dot без generic strings. Unterminated/newline path — `E1003`; semantic path errors — `E2200`.
3. `syntax::Module` отдельно представляет imports, export wrappers и optional render. Qualified `Identifier` сохраняет namespace и полный span; существующий `Program` остаётся совместимым.
4. `ModuleGraph` назначает typed ModuleIds deterministic DFS. `SourceMap` хранит canonical logical path каждого loaded source; unreachable supplied files не добавляются.
5. `TypedModuleGraph` хранит per-module declarations/exports с глобальными для compilation BindingIds/FunctionIds. Entry `TypedProgram` остаётся доступным compiled renderer без изменения `CompiledProgram` layout.
6. Module-aware lowering реализует first-use instantiation и roots ADR 0022. Нельзя flatten-lower все imported values без учёта unused imports.
7. `CompileConfig.modules = ModuleLimits { max_modules: 128, max_depth: 32 }`; source/token/AST budgets общие. Over-limit diagnostics получают конкретный source/span и не выделяют оставшийся graph.
8. Diagnostic codes `E1003`, `E1105`, `E1106`, `E2200`–`E2203` добавляются без переиспользования старых кодов. Existing unknown/duplicate/type/runtime codes сохраняются.
9. `check_modules`/`compile_modules` владеют SourceMap/SymbolStorage в outcomes и используют тот же IR/bytecode verifiers/render path. Точные нестабильные Rust fields могут уточняться человеком без изменения observable expected.
10. Production CLI получает explicit filesystem source-provider adapter на host boundary. Core parser/resolver/sema/lowering не импортирует filesystem/environment/network/clock APIs.

## 6. Четыре разрешённые временные заглушки

Только следующие entry points могут содержать `todo!("stage 7A: ...")`:

1. `syntax::parser::parse_module_with_config` — entry/library grammar, imports/exports, qualified names, spans и module AST construction.
2. `module::load_module_graph` — deterministic DFS, supplied-source lookup, canonical target resolution, cycle/missing/path diagnostics, SourceMap population и aggregate budgets.
3. `sema::check::check_modules` — per-module scopes, exports/visibility, qualified resolved IDs, entry typing и TypedModuleGraph.
4. `ir::lower::lower_modules` — first-use instantiation, eager roots, module-level sharing/fresh calls и cross-module origins.

Constructors/path normalization/source-set utilities, lexer tokens, representations, outcome/facade plumbing и существующие verifiers не должны быть placeholder success. Старые single-file programs не проходят через новые заглушки. Все четыре удаляются до завершения 7A.

## 7. Порядок production-реализации человеком

1. Реализовать module parser и прогнать exact AST/span/malformed vectors. Сохранить old `parse` behavior для прежних programs.
2. Реализовать supplied-source loader и budgets; прогнать paths/missing/cycles/order/count/depth/source/token/AST cases.
3. Реализовать module sema и visibility; проверить global resolved IDs, duplicate/private/unknown diagnostics и все modules, включая unused imports.
4. Реализовать module-aware lowering; проверить unused import, first-use eager roots, diamond/repeated aliases, shared values/fresh calls, analytic samples и origins.
5. Добавить CLI filesystem provider на host boundary без compiler logic в `main`; выполнить real check/run/missing/I/O/atomic/repeated-process scenarios.
6. Удалить все четыре `todo!`, прогнать compatibility/differential/properties/allocation/debug/release checks и записать фактические результаты отдельным разделом.

## 8. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| §4.14 syntax/spans | imports/exports, value/callee/pipeline, malformed forms | Explicit AST fields и byte offsets |
| Paths/identity | `.`/`..`, same basename, absolute/escape/backslash/colon/extension | Hand-written canonical strings/errors |
| Loading/diagnostics | missing, self/2/3-cycle, duplicate aliases, private/unknown | Exact codes, SourceIds, primary/secondary spans |
| Determinism | supplied permutations, repeated process, repeated aliases | Structural equality artifacts/diagnostics и canonical DFS order |
| Evaluation | unused import, first-use roots, diamond values, fresh functions | Explicit node/root counts и analytic samples |
| Cross-file origins | compile-time definition error и runtime frequency error | Exact definition/call spans, inner-to-outer order и frame 0 |
| Aggregate budgets | source/token/AST/module count/depth zero/exact/over | Manual byte/node counts и independent lexing |
| Audio/VM | две libraries, partitions 1/3/64/128/256, reset/strip | `0.5 × sin(2π × 480n/48000)` и exact repeated bytes |
| Compatibility | все 316 прежних integration + 5 allocation tests | Старые expected без ослабления |

Audio tolerance остаётся `2e-5 + 2e-5 × abs(expected)` там, где используется transcendental function. Counts, paths, IDs, spans, diagnostic order, state/frame indices и PCM bytes сравниваются точно.

## 9. Definition of Done production 7A

- [x] Все требования §4.14/§5.16 и ADR 0022 работают через library source set → verified IR/bytecode → VM/WAV.
- [x] Positive/negative/boundary module diagnostics проверяют code, SourceId и primary/related spans.
- [x] Source/token/AST/module-count/depth budgets имеют zero/exact/over coverage и срабатывают до неограниченного allocation.
- [x] Imports не создают state; first-use/eager roots/diamond sharing/fresh calls доказаны graph и sample assertions.
- [x] Cross-module origins, runtime frame, reset, partitions и debug stripping проходят.
- [x] Permutations supplied files и repeated processes дают equivalent artifacts/diagnostics; absolute paths не входят в semantic artifacts.
- [x] Две независимые `.ln` libraries + entry и real CLI check/run/atomic/missing/I/O scenarios работают.
- [x] Все четыре заглушки удалены; нет ignored tests, dependencies, package/registry или future-stage infrastructure.
- [x] Все прежние и новые проверки запущены и прошли; документация обновлена по факту.

## 10. Критерии приёмки подготовительной задачи

- [x] SPEC/ADR/stage/task зафиксировали syntax, paths, prelude, evaluation, diagnostics и budgets до production algorithms.
- [x] Diff ограничен allowlist; ровно четыре разрешённые заглушки, никаких других placeholders.
- [x] Все targets компилируются; tests имеют independent expected и не используют ignored.
- [x] Все 316 прежних integration + 5 allocation tests проходят.
- [x] Ожидаемые failures достигают только документированных заглушек и учтены честно.
- [x] Static/doctest/rustdoc/diff checks запущены; production 7A не объявлен завершённым.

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

Отдельно запускаются `cargo test --test modules --locked`, прежние compatibility/allocation suites и поиск `todo!`/`unimplemented!` в `src`. Production acceptance дополнительно требует real CLI/repeated-process/partition/reset/debug-strip и полный обычный набор без ожидаемых failures.

## 12. Фактические результаты подготовительного diff — 2026-12-04

- Спецификация обновлена до 0.11.0; принят ADR 0022 и созданы stage/task documents. Зафиксированы namespace imports/exports, importer-relative canonical paths, builtin-only prelude, first-use/eager/sharing semantics, deterministic loading/semantic order, новые diagnostics и aggregate limits 128 modules/depth 32.
- Добавлены рабочие `ModulePath` normalization/resolution, `ModuleSourceSet` с canonical duplicate detection, ModuleId/Graph/AST/Typed AST representations, `CompileConfig.modules`, quoted-path/dot lexing, семь diagnostic codes и `check_modules`/`compile_modules` facade plumbing. Existing single-file path и `src/main.rs` не изменены.
- В production остаются ровно четыре разрешённые `todo!`: `parse_module_with_config`, `load_module_graph`, `check_modules`, `lower_modules`. `unimplemented!()` отсутствует; старые paths не вызывают новые заглушки.
- Добавлены 23 integration tests в `tests/modules.rs` и три fixture files для entry + двух независимых libraries. Oracles: hand-written canonical paths/errors, exact tokens/spans/counts, independent lexing для aggregate tokens, manual AST count 8, structural equality при permutations, explicit node counts и непосредственная analytic sine formula.
- Module suite: **6 passed, 17 expected failed, 0 ignored**. Три parser tests достигают `parse_module_with_config`; остальные 14, включая fixture test, достигают `load_module_graph`. Других failure causes не наблюдается. `check_modules` и `lower_modules` пока недостижимы из-за раннего loader stub.
- Финальный aggregate: **339 integration + 5 allocation tests = 344; 322 integration + 5 allocation passed (327 total), 17 expected failed, 0 ignored**. Все 316 прежних integration + 5 allocation tests проходят без изменения expected.
- `cargo test --all-targets --locked --no-run`, `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны. Полный `cargo test --all-targets --locked --no-fail-fast` завершился только с перечисленными 17 module failures.
- Первый clippy прогон потребовал conventional `ModuleSourceSet::is_empty` рядом с `len`; метод и utility assertion добавлены, повторный clippy прошёл. Дефектов прежнего production-кода не выявлено.
- Основные module parser/loader/sema/lowering, работающие module audio/origins/budgets, real CLI provider/check/run/atomic/repeated-process и полный DoD не проверены/не завершены. Следующий шаг — ручная реализация §7 и удаление всех четырёх заглушек.

## 13. Фактические результаты production 7A — 2026-12-10

- Пользователь отдельно поручил агенту полную production-реализацию после завершения подготовительного diff. Реализованы entry/library parser, qualified values/calls/pipeline, deterministic loader, aggregate budgets, cross-module resolver/type checker, first-use lowering и explicit `ModuleSourceProvider`/`FsModuleProvider` host boundary.
- Loader назначает ModuleIds/SourceIds в entry-first DFS, различает missing/invalid/cycle/provider failures и ограничивает source/token/AST/module count/depth на всём loaded graph. Sema использует dependency post-order и compilation-wide BindingIds/FunctionIds. Lowering сохраняет unused-import elimination, eager roots при first use, diamond sharing и fresh per-call state.
- CLI `check`/`run` работают с реальными `.ln` dependencies без compiler logic в `main`. Entry error compatibility сохранена; missing dependency — `E2201`/exit 1, invalid UTF-8/другие host failures — `E5000`/exit 2. Atomic runtime failure в dependency сохраняет существующий WAV и не оставляет temporary files.
- Все четыре подготовительные заглушки удалены; `todo!()`/`unimplemented!()` в `src` отсутствуют. Игнорируемых tests, новых dependencies, package/registry или future-stage infrastructure нет.
- Review выявил и исправил связанный parser defect: direct call теперь заряжает ровно один AST node после аргументов, без preliminary callee expression. `fixtures/regression/stage-07a-direct-call-node-budget.ln` проверяет exact/over budgets и primary call span. Clippy потребовал сгруппировать declaration dependencies в context; поведение не менялось.
- Повторное review 2026-12-10 выявило ещё четыре проблемы, исправленные до окончательной приёмки: valid fixture возвращён к согласованному `render 1ms`; cached module targets проходят depth check для каждого import edge; importer resolution ограничен parent entry через root-relative paths; dependency self-cycle больше не получает secondary на ведущий к модулю import. Добавлены regression fixtures `stage-07a-cached-module-depth`, `stage-07a-entry-root` и `stage-07a-dependency-self-cycle`; новые assertions в существующих tests падали на старой реализации и проверяют exact codes/SourceIds/spans, а также positive nested-root control.
- Добавлены покрытия library `out`, unused loaded semantic errors, duplicate exports, unknown/cross-kind references, first-use через function call, loader IDs/depths и четыре real CLI tests. Module suite — **27 passed**; CLI suite — **35 passed**; parser suite — **25 passed**.
- Финальный aggregate: **348 integration + 5 allocation tests = 353; 353 passed, 0 failed, 0 ignored** в debug и отдельно в release. Все прежние tests проходят без ослабления expected.
- `cargo test --all-targets --locked`, `cargo test --all-targets --release --locked`, `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` успешны. Real CLI повторные процессы с block sizes 128/1 производят идентичные 140-byte PCM16 WAV для 48-frame fixture.
- Все пункты §9 выполнены. Этап 7A завершён; следующий production-этап — 7B по отдельной задаче и allowlist.


## 14. Post-review correction — 2026-12-12

Независимый audit после 7D подтвердил, что для новой canonical dependency provider вызывался до module count/depth checks. Over-budget missing dependency могла получить `E2201` вместо `E1105`/`E1106` и выполняла provider read.

Исправление выполнено отдельным pre-7E corrective по `SPEC.md` 0.15.1: новые dependencies проверяют count затем depth до provider, а cached/cycle/entry behavior сохраняется. Добавлены recording-provider regressions для exact/over boundaries, missing/I/O priority, repeated/diamond/cycle и entry cases. Это изменение не входило в исходную acceptance 7A; результаты §13 сохранены как исторические. Фактическая приёмка находится в [`stage-pre-7e-corrective.md`](stage-pre-7e-corrective.md).
