# 0023. Nominal structured values, erased graph construction и bounded pattern analysis

- Статус: принят для подготовки и реализации 7B; не является отчётом о работающей функциональности.
- Дата: 2026-12-10.
- Связанные документы: `SPEC.md` 0.12.0 §4.6, §5.18, §6.2, §9 (7B), §10.1; ADR 0004, 0007, 0012, 0019, 0021 и 0022.

## Контекст

Этап 7A дал deterministic typed module graph, но algorithm/configuration choices всё ещё требуют дублирования functions или заранее написанных graphs. Для ordinary-language FM routing нужны records, variants и exhaustive `match`. При этом сигнальный IR намеренно не имеет general control flow, а runtime topology статична.

Недостаточно просто добавить syntax. Нужно определить nominal identity, module visibility, concrete variant tags в функциях, evaluation невыбранных arms, roots для structured fields и сложность nested exhaustiveness. Ошибка в любом из этих решений может создать скрытый per-sample branch, потерять eager runtime errors, дублировать state или сделать проверку patterns неограниченной.

Пользователь выбрал подготовительную схему: агент фиксирует контракт, representations/mechanical plumbing и independent tests; человек реализует основной parser, sema, pattern analysis и graph-construction lowering.

## Варианты

1. **Structural record typing.** Позволяет совместимость по field shape, но ослабляет operator/configuration identity и усложняет стабильные diagnostics между modules.
2. **Nominal record/variant types.** Даёт явные TypeId/VariantId/FieldId, естественно расширяет resolved IDs и исключает случайную совместимость одинаковых configurations.
3. **Runtime tagged unions и branch instructions.** Позволяют dynamic choice, но меняют IR/bytecode/VM и противоречат graph-construction-only цели 7B.
4. **Compile-time containers с primitive leaves.** Сохраняют static tag/topology и позволяют fields содержать Float/Sig/Stereo без runtime ADT.
5. **Строить все match arms.** Упрощает незнание tag, но создаёт state/roots невыбранных alternatives и сохраняет их runtime errors.
6. **Выбирать только concrete arm.** Соответствует function instantiation 7A/ADR 0007 и обычному match; все arms всё равно проходят static checking.
7. **Перечислять все nested configurations.** Просто на маленьких примерах, но допускает экспоненциальный Cartesian рост.
8. **Pattern-matrix usefulness с work budget.** Поддерживает nested constructor coverage без явного перечисления configurations и даёт bounded diagnostic на худших inputs.
9. **Lower structured binding в один NodeId.** Невозможно без runtime container op и не поддерживает structured arguments/results; требуется отдельное GraphValue representation.

## Решение

Выбраны варианты 2, 4, 6 и 8. Вариант 9 отклонён: lowering обязан представлять structured value деревом, а не одним NodeId.

### Nominal identity и visibility

- Named records и variants получают compilation-wide `TypeId`; constructors — `VariantId`, fields — `FieldId`. Pattern bindings используют существующий `BindingId`.
- Types/constructors разрешаются в явной module scope. `export type` экспортирует тип и все constructors; qualified paths имеют не более одной точки.
- Type-only references не инстанцируют module. Exported structured values используют прежний first-use mechanism 7A.
- Private named types не могут входить в exported signatures или fields exported types. Используется `E2203`; новые unknown/coverage/field/budget errors получают `E2300`–`E2306`.
- PascalCase named types/constructors отличают unit constructors от lowercase/underscore binding patterns. Это синтаксическое правило, а не resolution heuristic: опечатка constructor не должна становиться catch-all binding.

Точная grammar, spans, field completeness и fail-fast order находятся в `SPEC.md` §4.6/§6.2 и не дублируются здесь.

### Typed representation

```text
TypedTopDecl::Type(TypedTypeDecl)
TypedExprKind::{Record, Variant, FieldAccess, Match}
TypedPatternKind::{Record, Variant, Wildcard, Binding}

Typed constructor  → resolved TypeId / VariantId + ordered typed fields
Typed field        → resolved FieldId
Typed match        → scrutinee + all typed arms
Typed arm          → typed pattern + body + SourceSpan
```

Typed AST сохраняет все arms и source spans даже после доказательства unreachable. Это необходимо для diagnostics и не означает, что все arms попадут в graph. Numeric arm promotion использует существующий явный `Float → Sig` lift; других coercions нет.

`SymbolStorage` владеет type/variant/field definitions вместе с прежними symbols и очищается между semantic compilations. IDs назначаются dependency post-order и source order, не зависят от supplied-source enumeration или hash iteration.

### Erased GraphValue

Graph-construction evaluator и lowering используют концептуально одну форму:

```text
GraphValue<T>
  Scalar(T)
  Record(Vec<(FieldId, GraphValue<T>)>)
  Variant { variant: VariantId, fields: Vec<(FieldId, GraphValue<T>)> }
```

- В semantic evaluator scalar представляет Known либо DependsOnParameters; в lowering scalar содержит NodeId. Точные Rust types нестабильны.
- Field vectors сохраняют source evaluation order; FieldId обеспечивает lookup. Nominal type остаётся доступен через Typed AST/SymbolStorage.
- Record/variant constructors и projections не создают NodeOp. Identifier reference возвращает сохранённое дерево, а не повторно вычисляет fields.
- Variant tag известен при concrete graph construction. `match` находит selected arm по tag/patterns и lower только его body. Runtime tag, discriminator register и branch instruction не существуют.
- Match над structured parameter в uncalled function проверяется по type без выбранного arm. Concrete call передаёт фактическое GraphValue; source-independent checks уже выполнены, argument-dependent evaluation выбирает только фактическую ветку.

### Eager roots, sharing и origins

Существующие primitive programs сохраняют roots без изменений. Для structured values:

1. Top-level/local bindings и user-call arguments добавляют все primitive leaves рекурсивно в source depth-first order.
2. Match scrutinee и field-access receiver добавляют все leaves до selection/projection, включая fields, которые результат не использует.
3. Pattern bindings ссылаются на существующие leaves/subtrees и сами не добавляют roots.
4. Empty/unit structured values не добавляют roots. Duplicate roots допустимы и обозначают sharing; nodes/state не дублируются.
5. Только selected arm создаёт собственные nodes/roots/state. Невыбранный arm не может вызвать runtime error, хотя его static type/source-independent errors остаются обязательными.
6. Все primitive leaves достижимы из roots. Origins созданных signal nodes остаются на исходных expressions и сохраняют inner-to-outer call chain по ADR 0007.

IR/bytecode verifiers не получают structured operations. Их существующие invariants применяются к полностью erased DAG.

### Pattern-matrix analysis и budget

Exhaustiveness и unreachable используют один usefulness algorithm:

- matrix row соответствует arm, columns — текущим structured fields;
- constructor specialization выбирает nominal constructor и раскрывает exact payload fields в declaration order;
- record имеет один constructor, variant — declaration-ordered constructor set;
- wildcard/binding не создаёт constraints и при specialization порождает необходимые wildcard columns;
- primitive columns не имеют constructor patterns и покрываются только wildcard/binding;
- каждая row проверяется на usefulness относительно предыдущих rows для `E2302`; отдельный wildcard usefulness query определяет `E2301`;
- analysis не материализует Cartesian product вложенных configurations.

`CompileConfig.patterns.max_analysis_steps` имеет default `100_000`. Перед посещением каждого source или synthesized matrix cell расходуется один шаг; ровно N разрешено, следующий даёт `E2306` до дальнейшей работы/allocation. Primary — полный match. Analysis выполняется один раз на definition; concrete arm selection не перезапускает exhaustiveness и не расходует pattern budget.

Parser продолжает ограничивать structural height и число Expr/Pattern nodes. Function expansion budget отдельно ограничивает concrete/generic expression traversal. Эти budgets не подменяют друг друга.

### Подготовительный scaffold

Разрешены representations, `|` token, ErrorCode/PatternLimits plumbing и ровно десять entry-point заглушек из stage/task 7B. Они достижимы только новой grammar/Typed variants и не являются placeholder success. Existing single-file/module paths без 7B syntax не проходят через них.

Production acceptance требует удалить все десять заглушек. Expected-red preparatory tests не засчитываются как зелёный этап.

## Последствия

- Обычные declarations выражают static FM algorithms без FM-specific compiler types/keywords. Обязательный Stack/Parallel fixture не утверждает PM semantics и не заменяет FM-01/FM-02.
- Structured values могут группировать dynamic signals, но signal values не способны изменить tag или topology.
- Existing IR/bytecode/VM/WAV не меняются. Новые capabilities/resource descriptors не требуются, поскольку новых runtime ops нет.
- Nominal IDs и eager leaf rules расширяют нестабильные Rust artifacts без stable serialization ABI.
- Exact-field patterns без `..` сознательно ограничивают 7B. Rest/literal/or/guard patterns, recursive/forward types, generics и arbitrary postfix access требуют отдельных контрактов.
- Pattern work получает собственный проверяемый resource limit; его значение не является peak-memory или benchmark claim.
- Старые programs сохраняют semantics. Намеренный lexical break ограничен одиночным `|`; diagnostics для прежних валидных inputs не меняются.

## Проверка

- Syntax: все declarations/constructors/patterns, exact SourceIds/spans, malformed forms, PascalCase, pipe/token boundaries, depth/node zero/exact/over.
- Sema: nominal equality, unknown/duplicate/missing fields, arm promotion, pattern bindings/scopes, non-exhaustive/unreachable order, private exports/signatures и cross-module labels.
- Pattern analysis: unit/record/nested variants, wildcard/binding, minimal uncovered witness, duplicate coverage, matrix budget zero/exact/over и отсутствие Cartesian materialization.
- Evaluation/lowering: selected-only graph/runtime errors, eager unused fields, record sharing, fresh calls, generic unknown tag/concrete selection, structured arguments/results и достижимость всех nodes.
- Modules/determinism: exported types/constructors, type-only imports, supplied permutations, repeated compilations/processes и cross-file origins.
- Audio: independent Stack/Parallel recurrence и analytic samples, runtime signal fields, partitions `1/3/64/128/256`, variable partitions, reset и debug stripping.
- Compatibility: все прежние tests, кроме явно задокументированного pipe token vector; общий static/doctest/rustdoc/allocation/debug/release набор. До production acceptance все ожидаемые failures и заглушки перечисляются открыто.
