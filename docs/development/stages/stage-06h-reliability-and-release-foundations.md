# Этап 6H — Reliability и release foundations

- Статус: production и post-review regressions выполнены 2026-12-04; окончательная release-приёмка ожидает привязки after-benchmark к зафиксированному commit.
- Источник требований: `SPEC.md` 0.10.0, разделы 9 (6H), 10 и 14; аудит baseline `ccfa6dcda72a601d94966d7266bcbe1869e478bf`.
- Связанные ADR: направление 0018–0020; detailed implementation [`0021`](../../adr/0021-reliability-budgets-and-vm-poison.md) фиксирует structural depth, budgets, poison/reset, buffering и allocation isolation.
- Предыдущий этап: 6 завершён по `SPEC.md` 0.8.0; исторический [`stage-06-filters-delay-feedback.md`](stage-06-filters-delay-feedback.md) не переписывается.
- Разблокирует: 7A только отдельной задачей с собственным allowlist; 7A–9C в этот diff не входят.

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
- VM после dispatch runtime error явно poisoned до `reset()`; pre-dispatch validation не отравляет VM;
- release/debug regressions и общий набор проходят без ignored/flaky tests;
- README и current-state docs не содержат чрезмерных allocation/realtime/reliability guarantees.

## 3. Объём и разделение работ

Ниже — карта затронутых областей, а не blanket allowlist. Каждая production или agent task обязана иметь собственный точный allowlist.

### 6H.1 — Stack safety

- `src/syntax/parser.rs`, `src/syntax/ast.rs`;
- `src/sema/check.rs`, `src/ir/lower.rs` и связанные Typed representations;
- recursive drop/traversal paths, выявленные reproducer;
- subprocess regression tests/fixtures в debug и release.

Structural depth ограничивается source `E1102` по фактической высоте AST по ADR 0021. Решение охватывает parser, sema, lowering/evaluation и drop. Простое увеличение stack size не засчитывается.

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
- выбранная модель по ADR 0021: dispatch runtime error делает VM poisoned; повторный render, включая empty block, без `reset()` возвращает `VmRuntimeError::Poisoned`, `reset()` восстанавливает documented initial state;
- pre-dispatch block size/layout/index validation poison не устанавливает; transactional rollback не реализуется.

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

- [x] 6H.1–6H.5 имеют production fix либо явно согласованный контракт и regression coverage.
- [x] Debug/release stack-safety regressions завершаются diagnostic, а не abort; recursive drop включён.
- [x] Allocation suite повторяемо стабилен в default, serial и isolated runs; assertions не ослаблены.
- [x] Buffered writer сохраняет WAV compatibility, flush/I/O/atomic behavior и имеет реальный before/after замер.
- [x] Source/token/structural/audio limits срабатывают до соответствующих allocations; overflow paths проверены.
- [x] `check`/`run` configuration behavior документировано и согласовано.
- [x] VM retry без reset либо отклоняется явно, либо имеет проверенную transactional semantics.
- [x] Все старые compatibility fixtures проходят без незадокументированных expected changes.
- [x] Полный suite проходит без ignored/flaky tests; применимые release/platform/docs проверки выполнены.
- [ ] Benchmark numbers относятся к конкретному commit и окружению; исторические данные не выдаются за новые. Окружение и исходные измерения записаны, но after-benchmark пока относится к uncommitted working tree и должен быть подтверждён после фиксации финального дерева.
- [x] README/current-state docs не содержат чрезмерных гарантий; фактические результаты и ограничения записаны ниже.
- [x] Этап 7A в тот же diff не включён.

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

Начальная документационная миграция 2026-12-04 не содержала production-изменений. Ниже — отдельная запись фактической реализации и приёмки в тот же день.

### Production-изменения

- 6H.1: `Expr` хранит checked structural height. Binary, calls и desugared pipeline учитывают фактические children; default `max_depth = 128`, следующий уровень возвращает `E1102` с operator/opening span. Проверки покрывают zero/exact/over, mixed children, parser/sema/lowering/drop и subprocess debug/release.
- 6H.2: allocation counter принимает только current measured thread, все counter tests разделяют lock, VM operations имеют полный warmup, assertions находятся вне measured region. Same-thread control обнаруживает ровно одну intentional allocation; parallel control подтверждает исключение чужой allocation.
- 6H.3: library `render` использует `BufWriter` для header и PCM16, явно вызывает `flush` после успеха и возвращает `RenderError::Io`. Mono/stereo bytes, variable blocks, write/flush errors, первый runtime diagnostic и CLI atomic cleanup покрыты тестами.
- 6H.4: добавлены `max_source_bytes = 16 MiB`, `max_tokens = 100_000` включая EOF и `max_vm_memory_bytes = 64 MiB`. CLI читает не более source limit + 1 byte; library сохраняет только UTF-8-safe prefix в over-limit outcome. VM checked aggregate включает scalar registers, Vec headers, audio payloads и state slots до verifier/runtime allocations. Delay contents сохраняют отдельный budget. Добавлены `E1002`, `E1104`, `E4005`.
- 6H.5: dispatch error отравляет VM; empty/nonempty retry возвращает `Poisoned`, а `reset()` восстанавливает registers, states и absolute index. Pre-dispatch validation сохраняет VM usable. Regression повторяет аналитически нулевой prefix и ошибку на frame 75 после reset.
- 6H.6: CI дополнен serial allocation и полным release suite. `BUILTINS` стал immutable `static`: release testing выявил, что прежний `const` не сохраняет pointer identity между lookup paths. Исходный assertion не изменён и теперь проходит.
- Post-review 6H.4: CLI отображает `VmCreateError::SizeOverflow` как source-free `E4002` с exit `2` и очищает temporary output. При oversized input определённая invalid UTF-8 ошибка внутри разрешённого prefix сохраняет `E5000`; `E1002` применяется к валидному prefix и к незавершённому на boundary symbol, продолжение которого находится уже сверх лимита. Добавлены CLI regressions для обоих исправлений и UTF-8 boundary cases.

### Baseline reproducers

На исходном production-коде HEAD `30593d1d5e3f2aebd5a20e1c791cbbbdff7a42f0`:

- 4000 binary operators: debug subprocess завершился `SIGABRT` со stack overflow, release завершился успешно;
- 4990 binary operators: debug и release завершились `SIGABRT` со stack overflow;
- после исправления 128 binary/pipeline levels успешны, а 4990 получают structured `E1102` без abort в обоих profiles;
- исходный allocation suite на этой машине прошёл baseline repeats, поэтому нестабильность между runs здесь не воспроизведена. Исправление адресует подтверждённую thread-isolation проблему harness, а не выдуманную production allocation.

### Исходная общая приёмка

Ниже сохранены исторические результаты до post-review CLI corrections; они не обновляются ретроспективно. Финальный набор из раздела 8 был выполнен после исходных production-изменений. `cargo fmt --check`, clippy `-D warnings`, doctest, rustdoc `-D warnings` и `git diff --check` прошли. Debug и release `cargo test --all-targets --locked` независимо дали:

- 316 integration + 5 allocation tests = 321 passed;
- 0 failed, 0 ignored;
- doctest: 1 passed;
- локальная Markdown link check: 52 files, 85 local links, 0 missing; внешние ссылки по сети не запрашивались;
- старые compatibility/differential/properties/CLI fixtures и expected сохранились.

Allocation suite дополнительно выполнен пять раз default, пять раз serial и по пять isolated process runs для каждого из пяти тестов: **35/35 успешных команд**. Все measured VM render/reset deltas равны нулю; control allocations различены корректно.

### Post-review приёмка CLI corrections

После исправления `E4002` и UTF-8/source-limit ordering на текущем uncommitted working tree выполнены:

- `cargo test --locked --test cli`: 31 passed, 0 failed, 0 ignored;
- `cargo test --all-targets --locked` и отдельно `cargo test --all-targets --locked --release`: каждый profile дал 318 integration + 5 allocation tests = 323 passed, 0 failed, 0 ignored;
- `cargo fmt --check`, clippy `-D warnings`, doctest (1 passed), rustdoc `-D warnings` и `git diff --check` прошли.

Новые regressions покрывают определённую invalid UTF-8 ошибку внутри limit, invalid byte сверх limit, valid codepoint через boundary, `usize::MAX` block size, exit codes и temporary/output cleanup. Исходная 35/35 allocation серия не повторялась; полный allocation suite прошёл в обоих profiles. Commit не создавался, поэтому эти результаты не закрывают commit-bound benchmark item.

### BUF-001 и VM-only benchmark

Окружение обеих серий одинаковое:

- baseline code: HEAD `30593d1d5e3f2aebd5a20e1c791cbbbdff7a42f0`; after: тот же HEAD + исходный uncommitted 6H working tree до post-review CLI corrections, коммит не создавался;
- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, release profile;
- Linux `7.3.5-2-cachyos`, x86_64, AMD Ryzen 9 7945HX;
- `fixtures/valid/stage-03-benchmark.ln`: 48 000 Hz, 60 seconds, mono, 2 880 000 frames;
- graph: 13 IR nodes, 14 bytecode instructions, 4 scalar + 10 audio registers, 2 state slots; events/voices/probes/optimizer отсутствуют;
- block sizes `1`, `3`, `64`, `128`, `256`; пять повторов, медиана;
- end-to-end команда использует реальный CLI run/WAV output и `--force`. VM-only benchmark отдельно измеряет compile, `create_vm` и render без WAV I/O.

End-to-end времена указаны в секундах как median wall / user / system; RTF вычислен как `60 / median wall`:

| Block | Before wall/user/system | After wall/user/system | Wall speedup | After RTF |
|---:|---:|---:|---:|---:|
| 1 | 5.593265 / 0.852817 / 4.738868 | 0.308894 / 0.290540 / 0.014032 | 18.107× | 194.241× |
| 3 | 5.517240 / 0.802028 / 4.710742 | 0.290751 / 0.279535 / 0.010729 | 18.976× | 206.362× |
| 64 | 5.199210 / 0.726366 / 4.450704 | 0.266408 / 0.256222 / 0.009580 | 19.516× | 225.219× |
| 128 | 5.200297 / 0.756954 / 4.425012 | 0.267364 / 0.254767 / 0.011895 | 19.450× | 224.413× |
| 256 | 5.381971 / 0.734655 / 4.657514 | 0.270740 / 0.252137 / 0.014094 | 19.879× | 221.615× |

Все before/after deterministic WAV outputs имели SHA-256 `fb440c62a881fe34e87fa81bd4872744fd3a2a467cf299e7c23534e52a91bfe8`; полные bytes baseline и after совпали во всех 25 измеренных after runs.

VM-only результаты, медианы пяти повторов в секундах:

| Block | Compile | VM creation | VM render | Render RTF |
|---:|---:|---:|---:|---:|
| 1 | 0.000013 | 0.000002 | 0.263516 | 227.690× |
| 3 | 0.000013 | 0.000002 | 0.241704 | 248.237× |
| 64 | 0.000014 | 0.000004 | 0.231283 | 259.422× |
| 128 | 0.000009 | 0.000004 | 0.229378 | 261.577× |
| 256 | 0.000011 | 0.000002 | 0.230464 | 260.344× |

Это предварительные локальные измерения исходного uncommitted working tree, а не финальная commit-bound приёмка, универсальный performance gate или production realtime guarantee. После фиксации финального дерева after-числа и WAV hash должны быть подтверждены для конкретного commit. Независимый native/source и optimizer on/off benchmark не применимы: таких paths в 6H нет.

#### Повторный post-review benchmark — 2026-12-04

Окружение, fixture и release profile совпадают с конфигурацией выше. Baseline собран из `git archive` HEAD `30593d1d5e3f2aebd5a20e1c791cbbbdff7a42f0` с отдельным target directory; after — текущее uncommitted 6H working tree, включая post-review CLI corrections. Commit по-прежнему не создавался. Обе версии собраны через `cargo build --release --locked` с rustc 1.99.1.

Для каждого block size выполнен один warm-up на сторону, затем пять measured runs на сторону. Before/after чередовались AB/BA. Измеритель использовал Python `time.perf_counter()` для wall time и `resource.getrusage(RUSAGE_CHILDREN)` для user/system time. Каждый run выполнял реальный CLI `run` с atomic WAV output и `--force`; hash/length проверялись вне measured region. Ниже — медианы пяти повторов, секунды; speedup — `before median wall / after median wall`.

| Block | Before wall/user/system | After wall/user/system | Wall speedup | After RTF |
|---:|---:|---:|---:|---:|
| 1 | 8.477969 / 1.604686 / 6.833108 | 0.310078 / 0.298057 / 0.009909 | 27.341× | 193.500× |
| 3 | 8.295214 / 1.542970 / 6.727503 | 0.275672 / 0.271233 / 0.007980 | 30.091× | 217.650× |
| 64 | 8.143396 / 1.504868 / 6.641674 | 0.271296 / 0.265599 / 0.006257 | 30.017× | 221.161× |
| 128 | 7.929866 / 1.481709 / 6.447774 | 0.274288 / 0.266132 / 0.008031 | 28.911× | 218.748× |
| 256 | 8.064552 / 1.493454 / 6.504162 | 0.268773 / 0.259366 / 0.009086 | 30.005× | 223.237× |

Все 50 measured outputs и 10 warm-ups имели длину 5 760 044 bytes и одинаковый SHA-256 `fb440c62a881fe34e87fa81bd4872744fd3a2a467cf299e7c23534e52a91bfe8`. Таким образом, before/after и все block partitions дали совместимый deterministic WAV. Прежний исторический wall time не использовался как before для этой paired-серии.

VM-only harness связан с текущей release library и использует тот же fixture. Compile включает полный facade compile; creation включает только `create_vm`; render — все `render_into` calls для 2 880 000 frames без WAV I/O. Host scratch allocation и assertions находятся вне render timing. Для каждого block size выполнен один warm-up и пять measured iterations; ниже — медианы в секундах. Harness проверил 13 IR nodes, 14 bytecode instructions, 4 scalar + 10 audio registers, 2 state slots и итоговый sample index.

| Block | Compile | VM creation | VM render | Render RTF |
|---:|---:|---:|---:|---:|
| 1 | 0.000043 | 0.000004 | 0.263430 | 227.764× |
| 3 | 0.000045 | 0.000004 | 0.247003 | 242.912× |
| 64 | 0.000044 | 0.000004 | 0.239067 | 250.976× |
| 128 | 0.000049 | 0.000005 | 0.243511 | 246.396× |
| 256 | 0.000039 | 0.000004 | 0.238027 | 252.073× |

Эти числа являются повторно измеренным текущим working-tree результатом, но не становятся commit-bound до фиксации дерева. Временные binaries, harness, WAV и logs после записи результатов удаляются.

### Оставшиеся ограничения

- Windows/macOS CI не добавлялся и не запускался; GitHub Actions remote run для обновлённого workflow не проверялся. Локальный Linux release suite прошёл.
- Полноценный parser/compiler fuzzing не добавлялся. Существующие deterministic generated/property corpus проходят, но не выдаются за fuzzing campaign.
- Resource budgets ограничивают facade/host и последующие VM allocations; они не отменяют ответственность caller за уже выделенные arbitrary inputs.
- After-benchmark пока не привязан к commit; соответствующий DoD item и окончательная release-приёмка остаются открытыми. Commit не создавался по условиям post-review задачи.
- 7A и последующие language/host features не реализованы. 7A требует закрытия оставшегося 6H release item и отдельной задачи с allowlist.
