# 0022. Детерминированные minimal modules с namespace imports и first-use instantiation

- Статус: принят для реализации 7A; не является отчётом о работающей функциональности.
- Дата: 2026-12-04.
- Связанные документы: `SPEC.md` 0.11.0 §4.14, §5.16, §6.1–6.2, §9 (7A), §10.1; ADR 0007, 0012, 0019 и 0021.

## Контекст

Однофайловый compiler path уже сохраняет `SourceId`, resolved IDs, eager roots, fresh per-call state и inner-to-outer origins. Source stdlib и независимые `.ln` libraries требуют настоящей module boundary, но package manager, registry и отдельный stdlib resolver относятся к другим этапам.

ADR 0019 выбрал направление minimal modules, но намеренно не определял syntax, paths, prelude и loading. Эти решения необходимы до parser implementation. Основные ограничения: compiler core получает in-memory sources, filesystem принадлежит host, один source set не зависит от порядка перечисления файлов, imports сами не создают audio state, а aggregate budgets ограничивают весь загруженный graph.

## Варианты

1. **Selective/unqualified imports и textual flattening.** Дают короткие вызовы, но создают collision/re-export правила и затрудняют объяснение происхождения имени.
2. **Только namespace imports с обязательным alias.** Сохраняют явный путь `module.member`, требуют минимальный resolver и не меняют чужие namespaces.
3. **Root-relative paths.** Просты, но внутренние imports независимой library зависят от расположения project root.
4. **Importer-relative paths с canonical root boundary.** Поддерживают переносимые libraries и один canonical ModuleId при разных относительных записях.
5. **Инстанцировать каждый imported module при загрузке.** Простой flattening, но unused import добавляет roots/runtime errors и фактически создаёт состояние от import.
6. **First-use instantiation.** Import только вводит namespace; module graph материализуется при первом фактическом обращении, diamond использует один module instance.
7. **Filesystem calls в resolver.** Скрывают I/O и делают synthetic deterministic tests невозможными без глобального VFS.
8. **Supplied sources/provider boundary.** Core запрашивает canonical logical sources через явную компиляционную границу; CLI отдельно реализует filesystem access.

## Решение

### Syntax и visibility

- Один `.ln` файл является одним модулем. `mod` declarations, nested modules, packages и manifests не добавляются.
- Imports располагаются в начале файла и имеют вид `use "path.ln" as alias;`. Alias обязателен. Selective, unqualified, glob и re-export forms не входят в 7A.
- Экспортируются только top-level value/function declarations через `export let ...;`. Symbols приватны по умолчанию. `export use`, local export и экспорт параметров отсутствуют.
- Value/callee используют `alias.member`; qualified pipeline RHS разрешён по тем же правилам. Namespace не является first-class value/function.
- Entry имеет ровно один финальный `render` и ровно один top-level `out` по прежним правилам. Library не содержит `render`; её `out` является обычным именем без structural output semantics.
- Alias и top-level value/function declarations образуют один local declaration namespace. Одинаковые имена в разных модулях не конфликтуют. Повторный import того же path с другим alias разрешён; duplicate alias отклоняется `E2000`.
- Внутри каждого модуля сохраняются запрет forward references/recursion и существующий builtin collision contract. Импортированный module alias виден после своего import; imports precede declarations.

### Paths и identity

- Import path — отдельный lexical literal, не generic string expression. Escape sequences не поддерживаются. Newline/EOF до closing quote дают `E1003`; содержимое затем проверяется path validator.
- Imports разрешаются относительно parent importer. Корень logical source set — parent entry file. `.` удаляется, `..` поднимается на уровень, но выход за корень запрещён.
- Canonical ModuleId path — relative UTF-8 path с `/`, case-sensitive и обязательным `.ln`. Absolute paths, backslash, drive/colon forms, control characters, empty segments и escaping `..` дают `E2200`.
- Canonical path, а не absolute filesystem path, определяет module identity. Разные записи `./a.ln` и `sub/../a.ln` ссылаются на один module. Одинаковые filenames в разных directories различны.
- `SourceId` остаётся map-local и не становится ModuleId. Типизированный `ModuleId` действителен внутри одной module graph compilation.

### Prelude и resolution

- Prelude состоит только из существующего builtin descriptor registry в каждом module. Ни один `.ln` stdlib module не импортируется неявно. Будущий stdlib использует обычные `use` declarations и тот же resolver.
- Qualified reference разрешается напрямую к глобальному для compilation `BindingId`/`FunctionId`; повторный строковый lookup в importer не создаёт identity.
- Unknown alias/member сохраняет существующие `E2001`/`E2102`. Обращение к существующему private member получает `E2203` и secondary private definition.
- Все loaded modules проходят semantic checks, включая unused imports и uncalled functions. Supplied files, не достижимые из entry, не загружаются и не расходуют budgets.

### Module evaluation

- Import не создаёт IR nodes, roots или VM state.
- Entry сохраняет прежнее поведение: все entry top-level values eager и lower в source order.
- Dependency module инстанцируется при первом фактическом lowering-reference к exported value либо при конкретном вызове его функции. Resolution/import/uncalled function body сами по себе не являются instantiation.
- При instantiation все top-level values dependency module lower eager в source order и добавляют evaluation roots. Это сохраняет привычную eager semantics внутри модуля и делает runtime errors видимыми для реально используемого module.
- Один module instance существует в пределах одного compiled graph. Diamond imports и repeated aliases не дублируют module-level values.
- Exported module-level value явно разделяется между consumers. Каждый function call по-прежнему создаёт fresh nodes/state своего body, но captured module-level values сохраняют sharing. Imports не вводят состояние, общее между compilations или VM instances.
- Demand-driven instantiation обходит entry declarations, args слева направо, locals затем result по существующему порядку. Cycles modules запрещены, поэтому recursive module instantiation невозможна.

### Loading, determinism и host boundary

- Core API работает с supplied `ModuleSourceSet`/эквивалентной explicit provider boundary. Parser, resolver, type checker и lowering не открывают файлы.
- Loading начинается с entry и выполняет deterministic DFS по imports в source order. Entry получает `SourceId`/`ModuleId` 0. Повторный canonical module не добавляется повторно.
- Parse/load diagnostics следуют entry-first pre-order DFS. Semantic checks используют dependency post-order DFS, entry последний. Эти порядки не зависят от supplied-file insertion/enumeration order.
- `SourceMap` содержит каждый loaded module с canonical logical path. Definition primary и secondary call spans могут принадлежать разным SourceIds; origins остаются inner-to-outer.
- Missing canonical source — source `E2201` на import literal. CLI entry I/O и не-missing dependency I/O errors остаются host `E5000`; CLI не выполняет parser/resolver logic.
- CLI filesystem provider живёт на host boundary, ограничивает чтение оставшимся aggregate source budget и нормализует только logical relative paths. Filesystem canonicalization, directory listing, symlink location и absolute path не попадают в semantic artifacts.

### Aggregate budgets

- Существующие `max_source_bytes = 16 MiB`, `max_tokens = 100_000`, `max_nodes = 10_000` распределяются между всеми loaded modules суммарно. Imports считаются одним AST node каждый; export modifier/root/identifiers отдельными nodes не являются.
- `ModuleLimits { max_modules = 128, max_depth = 32 }` входит в `CompileConfig`. Entry входит в count и имеет module depth 0. Ровно N разрешено; следующий module/edge отклоняется `E1105`/`E1106` на import literal, а для запрещённого entry — empty entry span.
- `ParserConfig.max_depth = 128` остаётся per-expression structural safety limit, а не складывается между modules. Function expansion evaluator и его limits общие для typed module graph.
- Все суммы и remaining-budget вычитания checked. Over-limit source сохраняет только UTF-8-safe prefix по существующему `E1002` contract.

## Последствия

- Однофайловые facade/API/CLI paths сохраняются. Старые валидные programs, diagnostic codes/spans, IR/bytecode/VM и WAV не меняются.
- Ранее зарезервированные `use`, `export` и `as` получают grammar только в module parser. Новые `.` и quoted path tokens меняют errors только ранее невалидных inputs.
- Typed module graph хранит exports и ModuleIds, а compiled execution representation может сохранять entry `TypedProgram` вместе с общим IR/bytecode. Bytecode ABI и VM instruction set не расширяются.
- First-use instantiation требует module-aware lowering; нельзя просто объединить все declarations всех imports в один eager `TypedProgram`.
- Detailed stdlib layout остаётся 7C. Package versions, registry, lockfile, conditional compilation, stable bytecode ABI и 7B+ не входят в это решение.
- Подготовительный scaffold может оставить только явно перечисленные в stage/task document заглушки. Они не являются завершением 7A и удаляются до production acceptance.

## Проверка

- Positive: values/functions, qualified calls/pipeline, repeated aliases, same basename in different directories, две независимые libraries + entry, analytic audio vectors.
- Visibility: private/unknown alias/member, duplicate alias/declaration/export, malformed import/export forms с code/SourceId/span assertions.
- Graphs: missing, invalid, self/two/three-module cycles, diamond, unused import/supplied file, first-use roots, shared values и fresh function state.
- Origins: definition primary в dependency, cross-module inner-to-outer calls, runtime frame, reset и debug stripping.
- Determinism: permutations supplied files дают одинаковые ModuleIds/SourceIds/typed artifacts/IR/bytecode/diagnostics в одном и разных processes.
- Budgets: source/token/AST/module count/depth zero/exact/over; structural expression depth остаётся отдельным. Все expected counts рассчитываются вручную или независимым lexing, не production loader.
- CLI: real check/run, missing dependency против I/O, bounded reads, logical diagnostics, atomic WAV, repeated processes и block partitions.
- Все прежние integration/allocation/compatibility tests проходят без ослабления. До удаления всех заглушек и выполнения полного DoD этап не отмечается завершённым.
