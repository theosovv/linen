# Post-review pre-7E corrective

- Статус: завершён 2026-12-12 по `SPEC.md` 0.15.1.
- База независимого audit: `95fdb031ecc88b5ed7ace1e15581d846df038a9f`; HEAD перед началом совпадал, working tree был чистым.
- Источник требований: `SPEC.md` §4.6, §5.16, §6.2, §9 (7A/7B/7E и Core 0.1 DoD), §10.1 и §13–14; ADR 0022/0023/0026/0027.
- Следующий gate: отдельная [`backend/ownership spike-задача`](../tasks/pre-7e-backend-ownership-spike.md), затем production 7E по собственной задаче.

## 1. Scope

Разрешены два узких production fix в `src/sema/check.rs` и `src/module.rs`, regressions/fixtures и documentation corrections. Exhaustiveness/unreachable pattern-matrix algorithm, IR, bytecode, VM state layout, DSP, WAV conversion, CLI commands и public execution API не менялись.

Backend dependency, `play`, production realtime host, events, PM, ADSR, voices, optimizer, probes и ownership redesign не входят в этот corrective. Spike вынесен в отдельную roadmap-задачу с компилирующимся harness и go/no-go до production 7E.

## 2. Nested match: root cause и исправление

При `Unknown` во вложенном поле `ExpansionEvaluator` повторно вызывал `evaluate_unknown_match_arms` для всех arms без фактического значения. Передача `None` теряла известный внешний constructor: например, `B` после известного `A { inner: unknown }` больше не распознавался как `Mismatch`, поэтому `noise(seed)` в невозможной ветке получал ложный `E2107`.

`evaluate_unknown_match_arms` теперь получает `Option<&EvalValue>`. Полностью неизвестный scrutinee использует `None`; частично известное значение сохраняется. Arms с доказанным `Mismatch` пропускаются, `Match`/`Unknown` проверяются в source order с восстановлением arm-local bindings. Последующий `Match` не становится произвольным выбранным значением, если ранняя arm остаётся `Unknown`. Общий function expansion budget сохраняется.

Definition-time validation всех arms и bounded pattern analysis не изменялись. Новых runtime tags/branches, ADT nodes или bytecode instructions нет.

## 3. Provider/budget ordering: root cause и исправление

`Loader::load` вызывал `read_module` до count/depth checks. Поэтому новая missing dependency при исчерпанном budget возвращала `E2201` вместо `E1105`/`E1106` и выполняла provider read.

Для новой canonical dependency count и затем depth теперь проверяются до provider. Budget diagnostic сохраняет import literal span и имеет приоритет над missing/provider error; source не загружается и не добавляется в `SourceMap`. Cached/cycle branch остаётся перед budget checks и сохраняет repeated/depth/cycle semantics. Entry `max_modules = 0` сохраняет прежнее чтение/source registration и empty entry span. Ordinary missing и provider I/O errors при доступных budgets не изменились.

## 4. Добавленные regressions

### Structured

- `spec_4_6_regression_partially_known_match_prunes_only_proven_mismatch`: исходный `wrap(X)` даёт 48 нулевых samples, `wrap(Y)` — 48 единиц; прямые `choose(A { X/Y }, -1)` успешны; noise nodes/state отсутствуют; прямой `choose(B, -1)` сохраняет `E2107`, primary `seed` и direct call secondary.
- `spec_4_6_regression_partially_known_match_preserves_deep_constraints`: `Outer → Middle → Leaf` сохраняет два уровня известных constructors и даёт аналитические 0/1 без noise state.
- `spec_4_6_regression_partially_known_match_binding_retains_known_constructor`: binding arm и вложенный match сохраняют внешний constructor; wildcard остаётся потенциально достижимым; `X/Y` дают 0/1.
- `spec_4_6_regression_partially_known_match_keeps_reachable_and_static_errors`: потенциально достижимый argument-dependent seed и source-independent `noise(-1)` сохраняют `E2107` с exact primary spans.

Минимальный fixture: `fixtures/regression/stage-07b-partially-known-match.ln`. Существующие exhaustiveness, unreachable, static-error и pattern-budget tests не изменены.

### Modules

- `spec_6_2_regression_over_budget_missing_dependency_is_rejected_before_provider_read`: count/depth/both-over получают соответственно `E1105`/`E1106`/`E1105`, точный import span, только entry provider read и entry-only `SourceMap`.
- `spec_10_1_provider_exact_boundaries_and_entry_limits_keep_their_contract`: три unique modules на depth 2 успешно загружаются; `max_modules = 0` entry сохраняет empty span/source; entry без imports допускает depth 0.
- `spec_6_2_provider_missing_and_io_errors_remain_when_budgets_allow_loading`: обычный missing остаётся `E2201`, injected provider error сохраняет typed message и read order.
- `spec_5_16_provider_repeated_diamond_and_cycle_imports_keep_cached_behavior`: repeated/diamond не перечитывают canonical module; cycle сохраняет `E2202`, span и отсутствие повторного read.

Минимальный fixture: `fixtures/regression/stage-07a-over-budget-missing.ln`. Recording provider и точный `SourceMap` доказывают отсутствие rejected source read без отдельного flaky allocation assertion. Aggregate source/token/AST suites сохранены.

## 5. Regression-first evidence

До production fixes:

- Новые structured positive/deep/binding tests: **3 failed**, reachable/static control: **1 passed**. Все три failures были ложным `InvalidNoiseSeed`.
- Новый over-budget provider test: **1 failed** с `MissingModule` вместо `ModuleCountLimit`; ordinary missing/I/O, exact/entry и cached/cycle controls: **3 passed**.

После fixes `tests/structured.rs` — **48 passed**, `tests/modules.rs` — **35 passed**, 0 failed/ignored.

## 6. Documentation corrections

- Current-state totals отделены от исходной 7D acceptance. В stage-07d report добавлен dated erratum: audited HEAD фактически дал 432 integration + 8 allocation = 440 в debug; 7D добавил четыре CLI tests вместо посчитанных трёх. Исходная запись 431 + 8 = 439 сохранена как историческая.
- Исправления nested match и provider ordering задокументированы отдельными post-review addenda к 7A/7B; они не приписаны исходной acceptance.
- 6H historical report и открытый checkbox сохранены. Current docs и Core 0.1 DoD явно различают завершённую implementation и открытый release-blocking commit-bound after-benchmark. Старые working-tree numbers не заявлены как current-HEAD evidence.
- Backend/ownership spike вынесен в отдельную задачу; ни backend, ни ownership solution заранее не выбраны.

## 7. Фактическая приёмка — 2026-12-12

### Focused и compatibility

- `cargo test --test structured --locked`: 48 passed.
- `cargo test --test modules --locked`: 35 passed.
- Combined engine/cli/stdlib/reference/compatibility/differential/properties/wav/allocations run: все targets passed; соответственно 10/44/12/4/12/10/10/11/8 tests.
- Existing compatibility expected и diagnostics fixtures не изменены. `reference` использует независимый PCM oracle; generated differential/properties suites прошли.

### Полные debug/release totals

`cargo test --all-targets --locked` и `cargo test --all-targets --locked --release` независимо дали:

- **440 integration + 8 allocation = 448 passed** в каждом profile;
- **0 failed, 0 ignored**;
- doctest отдельно: 1 passed.

### Allocation modes

- Default allocation suite вошёл в оба полных profiles и отдельный focused run: 8/8 passed.
- Serial debug и release: по 8/8 passed.
- Isolated: каждый из восьми tests запущен отдельным процессом в debug и release, **16/16 passed**.
- Existing measured zero-allocation scenarios сохранили assertions; новых timing/performance claims нет.

### Static checks

Прошли `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` и `git diff --check`. Дополнительный local Markdown link check покрыл 147 links в 71 файле, отсутствующих targets нет.

### Real CLI и WAV compatibility

- `check` и `render`/`run` для `fixtures/valid/stage-07b-structured-single.ln`: 48 samples; render block 128 и run block 1 дали идентичный 140-byte WAV, SHA-256 `03f79db98d5271956e0c87d8300404e3dd1daa1b680ccef0819699e51b88571b`.
- `check` и `render`/`run` для `fixtures/valid/stage-07c/main.ln` через embedded stdlib: 480 000 samples; render block 128 и run block 3 дали идентичный 960 044-byte WAV, SHA-256 `d88bb171a1d214e7d8abb2c1834efc71d9654b9ddcd3d502efcda7c48083c260`.
- Real CLI `check` нового partially-known regression fixture успешен. Временные WAV удалены.

## 8. Intentional behavior changes и оставшиеся ограничения

- Ложный argument-dependent `E2107` в доказанно недостижимой partially-known arm исчезает. Reachable argument-dependent и source-independent diagnostics сохраняются.
- Новая over-budget dependency получает `E1105`/`E1106` до provider read вместо competing missing/provider error. Ordinary missing/provider behavior при доступных budgets сохраняется.
- Для unaffected programs diagnostics и WAV подтверждены existing compatibility/reference suites и real CLI comparisons. IR/bytecode/state layout не менялись.
- Core API, production dependencies и pinned toolchain не изменялись.
- Commit-bound 6H after-benchmark остаётся открытым Core 0.1 RC release item. Новый performance benchmark в этом corrective не запускался.
- Backend/ownership compile harness, fake device, real device и audible RT-01 в этом corrective не выполнялись. Они начинаются с отдельного spike; production 7E ещё не начат.

**Итог:** corrective завершён. Следующий блокер перед production 7E — запланированный backend/ownership spike с доказанным compiling ownership и fake-callback result.
