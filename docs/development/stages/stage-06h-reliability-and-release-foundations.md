# Этап 6H — Reliability и release foundations

- Статус: спецификация принята, production-этап не реализован.
- Источник требований: `SPEC.md` 0.9.0, разделы 9 (6H), 10 и 14; аудит baseline `ccfa6dcda72a601d94966d7266bcbe1869e478bf`.
- Связанные ADR: направление 0018–0020; detailed implementation ADR создаются только при необходимости отдельных задач.
- Предыдущий этап: 6 завершён по `SPEC.md` 0.8.0; исторический [`stage-06-filters-delay-feedback.md`](stage-06-filters-delay-feedback.md) не переписывается.
- Блокирует: 7A–9C и Core 0.1.0; не разрешает начать 7A в том же diff.

## 1. Контекст

Этап 6 завершил production path с filters/delay/feedback и прошёл историческую приёмку. Последующий аудит выявил reliability/performance пробелы, которые нельзя переносить в modules, ADT, events и probes. 6H является corrective stage: он устраняет конкретные дефекты и уточняет contracts без изменения продуктового roadmap или ретроспективного аннулирования этапа 6.

Подтверждённые области:

1. left-deep binary/pipeline chains не учитываются текущей parser depth metric и могут привести к stack overflow в рекурсивных traversals;
2. process-wide allocation suite нестабилен между runs, несмотря на стабильные isolated scenarios;
3. `src/render/mod.rs` записывает каждый PCM16 sample отдельным `write_all` (BUF-001);
4. source/token/structural/audio resource budgets не закрывают все пути до allocations;
5. после runtime error VM не имеет явного poison/rollback contract: `sample_index` не продвигается, но часть node state уже могла измениться;
6. release/platform/fuzz/docs/benchmark verification требует усиления к Core 0.1.0.

## 2. Ожидаемый результат

После завершения 6H:

- валидный и malformed source завершается diagnostic, а не process abort, независимо от формы binary/pipeline chain;
- allocation measurements повторяемы в default, serial и isolated runs и различают harness/VM allocations;
- PCM16 writer буферизован на library renderer boundary без изменения WAV bytes, frame indices, quantization, diagnostics или atomic publish;
- source bytes, tokens, structural AST и audio buffer/register resources ограничиваются до соответствующих allocations с checked arithmetic;
- VM после runtime error либо явно poisoned до `reset()` (предпочтительно), либо имеет отдельно обоснованный transactional rollback;
- release/debug regressions и общий набор проходят без ignored/flaky tests;
- README и current-state docs не содержат чрезмерных allocation/realtime/reliability guarantees.

## 3. Объём и разделение работ

Ниже — карта затронутых областей, а не blanket allowlist. Каждая production или agent task обязана иметь собственный точный allowlist.

### 6H.1 — Stack safety

- `src/syntax/parser.rs`, `src/syntax/ast.rs`;
- `src/sema/check.rs`, `src/ir/lower.rs` и связанные Typed representations;
- recursive drop/traversal paths, выявленные reproducer;
- subprocess regression tests/fixtures в debug и release.

Structural depth либо ограничивается source diagnostic, либо обрабатывается плоскими/итеративными representations. Решение должно охватывать parser, sema, lowering/evaluation и drop. Простое увеличение stack size не засчитывается.

### 6H.2 — Allocation measurement

- `tests/allocations.rs` и непосредственно необходимый test-support;
- measured region/process/thread isolation, полный warmup и failure diagnostics;
- повторяемость default, serial и isolated runs.

Нельзя объявлять production VM allocating без отдельного воспроизведения. Нельзя удалять или ослаблять assertions ради зелёного CI.

### 6H.3 — BUF-001

- `src/render/mod.rs`, `src/render/wav.rs` и при необходимости `src/main.rs` только для host integration;
- buffering на library renderer boundary, явный flush и I/O error propagation;
- сохранение atomic publish;
- before/after benchmark на одном окружении и bytes/hash comparison совместимого WAV.

Историческое наблюдение и baseline: [`../backlog.md`](../backlog.md) и [`stage-03-ir-bytecode-vm.md`](stage-03-ir-bytecode-vm.md). Это не новые benchmark numbers текущего HEAD.

### 6H.4 — Input и resource budgets

- host source input boundary и `src/syntax/lexer.rs`;
- structural AST safety из 6H.1;
- `src/vm/config.rs`, `src/vm/execute.rs`, `src/bytecode/verify.rs` и связанные config/resource paths;
- checked `block_size × audio_register_count × sample_size` и остальные buffer/register arithmetic;
- согласованная конфигурация `check`/`run` в `src/api.rs`/`src/main.rs` без неожиданно разных sample rate/budgets при одинаковом заявленном config.

Source byte limit применяется до чтения/распределения полного input там, где это возможно на host boundary. Token budget действует во время lexing, а не после построения полного `Vec<Token>`.

### 6H.5 — VM post-error contract

- `src/vm/execute.rs`, `src/render/mod.rs` и runtime error tests;
- предпочтительная модель: runtime error делает VM poisoned; повторный render без `reset()` отклоняется явно, `reset()` восстанавливает documented initial state;
- transactional block rollback допускается только при отдельном обосновании и полной реализации.

Нельзя оставлять implicit partial state, когда absolute index не продвинулся, а oscillator/filter/delay/feedback/noise/register state частично изменился.

### 6H.6 — Verification infrastructure

До Core 0.1 SHOULD быть добавлены:

- release smoke/regression tests;
- Windows/macOS CI в дополнение к Ubuntu через отдельную инфраструктурную задачу;
- parser/compiler fuzzing после стабилизации budgets;
- актуальные VM-only и end-to-end render benchmarks;
- docs links и current-state consistency checks.

### Ручная и агентская работа

Человек принимает structural/runtime contracts и реализует основные parser/sema/lowering/VM/DSP/render changes. Агентам по отдельным задачам делегируются regression reproducers, subprocess/allocation harness, independent WAV/resource vectors, review, docs links и разрешённый mechanical boilerplate. Production-изменения агента требуют явного allowlist и не разрешены этим stage document сами по себе.

## 4. Нецели

- Этапы 7A–9C, modules/imports, variants/records, Engine/hosts, optimizer, events, PM, voices, probes и GUI.
- Новые builtins, diagnostic codes или CLI flags без отдельного контракта; если исправление требует нового diagnostic contract, он сначала согласуется в `SPEC.md`.
- Dependencies/toolchain changes без отдельной задачи.
- Массовый рефакторинг compiler/VM/DSP, dynamic graph, new WAV format или изменение numeric tolerances.
- Удаление/ослабление тестов, `#[ignore]`, скрытие allocation failures или увеличение stack size как единственное исправление.
- Объявление production-grade realtime, universal cross-platform bitwise output или новых performance achievements без измерений.

## 5. Порядок реализации

1. Зафиксировать минимальные subprocess reproducers для stack safety и VM post-error state; повторно измерить allocation suite и BUF-001 baseline.
2. Завершить 6H.1 во всех recursive/drop paths и проверить debug/release.
3. Стабилизировать 6H.2 без ослабления assertions; задокументировать источник любых production allocations отдельно от harness.
4. Реализовать 6H.3 с WAV compatibility и benchmark.
5. Закрыть 6H.4 до allocations и согласовать `check`/`run` configuration behavior.
6. Зафиксировать и реализовать 6H.5, затем выполнить общий compatibility/differential/properties/CLI набор.
7. Выполнить применимые 6H.6 checks, обновить current-state docs и записать фактические результаты. Только после полного DoD разрешить 7A отдельной задачей.

Каждый пункт MAY быть разделён на маленькие independently verified tasks, но 6H не считается завершённым частичными исправлениями.

## 6. Матрица проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| 6H.1 — stack safety | Left/right-deep binary и pipeline chains на/над budget; sema/lowering/drop; debug/release subprocess | Дочерний process завершается structured diagnostic/success, не abort; минимальный crash reproducer падает на старом HEAD |
| 6H.2 — allocations | Default, serial, isolated repeats; warmup; intentional harness/production allocation controls | Счётчики стабильны между runs; источник контрольной allocation идентифицируется отдельно |
| 6H.3 — buffered writer | Mono/stereo, variable blocks, quantization/nonfinite, flush/write errors, atomic destination | Независимо рассчитанные WAV bytes и hash старого/нового совместимого output; before/after measurements |
| 6H.4 — source/token budgets | Zero/exact/over limits, malformed UTF-8/input, token bomb, no full Vec before rejection | Явные byte/token counts и первый diagnostic без чтения сверх boundary |
| 6H.4 — audio budgets | Register/block/channel/delay combinations, `usize`/`isize` overflow, before-allocation rejection | Независимая checked arithmetic и typed errors без capacity panic/OOM |
| 6H.4 — config consistency | Одна program/config через `check`/`run`, sample-rate-dependent delay/duration | Одинаковый semantic result при одинаковом заявленном config; protective-only limits различаются явно |
| 6H.5 — post-error | Ошибка после ранних stateful instructions в block; retry без reset; reset → render | Independent initial-state/reference render и явный poison error либо доказанный rollback |
| Compatibility | Все старые fixtures, diagnostics codes/spans, partitions, PCM/CLI atomic behavior | Прежние expected без незадокументированных изменений |
| 6H.6 — verification | Release suite, docs links, current HEAD benchmarks, platform CI при добавлении | Фактические logs/artifacts на конкретном commit и environment |

Для DSP сохраняется формула `abs(actual - expected) <= abs_tol + rel_tol × abs(expected)` и существующие tolerances. Counts, spans, diagnostic kinds, frame indices и WAV bytes сравниваются точно.

## 7. Definition of Done

- [ ] 6H.1–6H.5 имеют production fix либо явно согласованный контракт и regression coverage.
- [ ] Debug/release stack-safety regressions завершаются diagnostic, а не abort; recursive drop включён.
- [ ] Allocation suite повторяемо стабилен в default, serial и isolated runs; assertions не ослаблены.
- [ ] Buffered writer сохраняет WAV compatibility, flush/I/O/atomic behavior и имеет реальный before/after замер.
- [ ] Source/token/structural/audio limits срабатывают до соответствующих allocations; overflow paths проверены.
- [ ] `check`/`run` configuration behavior документировано и согласовано.
- [ ] VM retry без reset либо отклоняется явно, либо имеет проверенную transactional semantics.
- [ ] Все старые compatibility fixtures проходят без незадокументированных expected changes.
- [ ] Полный suite проходит без ignored/flaky tests; применимые release/platform/docs проверки выполнены.
- [ ] Benchmark numbers относятся к конкретному commit и окружению; исторические данные не выдаются за новые.
- [ ] README/current-state docs не содержат чрезмерных гарантий; фактические результаты и ограничения записаны ниже.
- [ ] Этап 7A в тот же diff не включён.

## 8. Обязательные команды приёмки

Для каждой задачи сначала запускаются её узкие regression suites. Финальный набор этапа:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --locked --release
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

Allocation suite повторяется в default, serial и isolated режимах с сохранёнными результатами. CLI atomic/repeated-process и BUF-001 benchmark выполняются на задокументированном окружении. Platform CI и fuzzing запускаются по мере фактического добавления, а не объявляются существующими заранее.

## 9. Фактические результаты

Production-работа не выполнялась. На 2026-12-04 создан только current stage document в рамках документационной миграции; ни один пункт 6H.1–6H.6 не отмечен реализованным. Результаты будущих проверок, обнаруженные дефекты и ограничения должны быть добавлены отдельными фактическими записями без переписывания истории.
