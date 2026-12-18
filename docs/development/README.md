# Spec-driven разработка linen

Этот каталог описывает процесс разработки. Языковые и внешние контракты здесь не дублируются: единственным источником правды является [`SPEC.md`](../../SPEC.md).

## Иерархия документов

1. `SPEC.md` определяет синтаксис, семантику, diagnostics, внешние контракты, текущий implementation status и roadmap до Linen Core 0.1.0.
2. [`docs/explainable-fm.md`](../explainable-fm.md) определяет продуктовую проблему, Observe/Explain/Explore, FM Lab и post-0.1 product tracks; не задаёт низкоуровневую numeric semantics.
3. [`docs/linen — подготовка к экосистеме.md`](../linen%20%E2%80%94%20%D0%BF%D0%BE%D0%B4%D0%B3%D0%BE%D1%82%D0%BE%D0%B2%D0%BA%D0%B0%20%D0%BA%20%D1%8D%D0%BA%D0%BE%D1%81%D0%B8%D1%81%D1%82%D0%B5%D0%BC%D0%B5.md) описывает source libraries, instruments, presets, packages, capabilities/resources и device artifacts. Он дополняет, но не заменяет `SPEC.md` или FM product document.
4. `docs/adr/` фиксирует нетривиальные архитектурные решения и их последствия. Direction ADR 0018–0020 не заменяют будущие detailed implementation ADR.
5. `docs/development/stages/` связывает требования этапа с конкретным объёмом изменений, тестами и фактическими результатами.
6. [`backlog.md`](backlog.md) сохраняет обоснованные улучшения вне уже назначенного этапа; обязательные audit items перенесены в 6H и не должны дублироваться как бесхозные «когда-нибудь».
7. Задача по `task-template.md` задаёт небольшой проверяемый шаг и явный allowlist файлов.
8. Код и тесты реализуют уже записанные решения, а не устанавливают новые контракты.

`AGENTS.md` содержит обязательные рабочие правила для ИИ-агентов. При расхождении краткой документации со `SPEC.md` сначала исправляется документация; спорная семантика не выбирается агентом самостоятельно.

## Шаблоны документов

Новые stage-документы создаются по [шаблону этапа](templates/stage.md). Шаблон можно скопировать вручную или вставить через Templater. Obsidian и Templater не являются обязательными для работы с документацией, а их локальные workspace-файлы не должны попадать в репозиторий.

Шаблон задаёт начальный каркас: неприменимые необязательные разделы удаляются, а содержимое заполняется по текущему `SPEC.md`. Завершённые stage-документы задним числом под шаблон не переформатируются.

## Текущее состояние

Завершены этапы 0, 1, 1A, 2, 3, 4, 5, 5D и 6 по `SPEC.md` 0.8.0, а также corrective 6H по `SPEC.md` 0.10.0 и ADR 0021. Реализован production path `source → Typed AST → IR → bytecode → block VM → WAV`, включая пользовательские функции, naive/PolyBLEP-осцилляторы, arithmetic builtins, `Stereo`/`pan`, deterministic noise, one-pole/RBJ lowpass, static-seconds `delay` и `feedback`. 6H добавил structural/resource budgets, стабильный thread-isolated allocation harness, buffered PCM16/flush и poisoned-until-reset VM contract.

Историческая приёмка этапа 6 зафиксировала 297 integration + 3 allocation tests (300 total). Приёмка 6H — 316 integration + 5 allocation tests (321 total) в debug и release, 0 failed/ignored, 35/35 повторов allocation modes. Это подтверждает конкретные measured scenarios и не является универсальной гарантией для будущих hosts. **6H implementation завершена, но commit-bound after-benchmark остаётся открытым release-blocking пунктом Core 0.1 RC; опубликованные working-tree числа не являются current-HEAD performance evidence.**

**6H, 7A, 7B, 7C, corrective 7C.1, 7D, post-review pre-7E corrective, 7E, 7F, 7G и corrective 7G.2 завершены; corrective 7G.1 остановлен для аудита, а следующий и только следующий production-этап — 7G.3.** Backend/ownership spike дал go по ADR 0028, production 7E и baseline optimizer 7F выполнены по отдельным задачам и allowlist. Minimal modules реализованы по `SPEC.md` 0.11.0 и ADR 0022: parser/loader/sema/lowering, explicit CLI filesystem provider, aggregate budgets и cross-file origins проходят полный DoD. Debug и release приёмка 7A — 348 integration + 5 allocation tests, 0 failed/ignored. Основной отчёт: [`stages/stage-07a-minimal-modules.md`](stages/stage-07a-minimal-modules.md). Отчёт 6H находится в [`stages/stage-06h-reliability-and-release-foundations.md`](stages/stage-06h-reliability-and-release-foundations.md).

7B завершён по `SPEC.md` 0.12.0 и ADR 0023: nominal records/variants, nested exhaustive graph-construction `match`, selected-only erased lowering и bounded pattern analysis реализованы. Structured CLI/WAV, Stack/Parallel analytic audio и debug/release acceptance на **395 integration + 6 allocation tests (401 total)**, 0 failed/ignored, задокументированы в [`stages/stage-07b-structured-graph-construction.md`](stages/stage-07b-structured-graph-construction.md).

7C завершён по `SPEC.md` 0.13.0 и ADR 0024/0025: приняты `f64` phase/fused PM, `core-portable`, полный [`DSP inventory`](dsp-inventory.md) и stdlib/alternatives/profile policies. Работает explicit `stdlib/mixing.ln` с dual `gain`/`mix` и source-order builtin shadowing; native paths сохранены. Debug/release acceptance — **410 integration + 7 allocation tests (417 total)**, 0 failed/ignored. Отчёт: [`stages/stage-07c-kernel-numeric-stdlib.md`](stages/stage-07c-kernel-numeric-stdlib.md).

Corrective 7C.1 завершён по `SPEC.md` 0.14.0 и ADR 0026: root-relative `stdlib/**` и embedded canonical CLI provider работают из entry и nested modules в arbitrary physical roots. Identical canonical files допустимы, differing/local unknown conflicts получают `E2204`. Debug/release acceptance — **416 integration + 7 allocation tests (423 total)**, 0 failed/ignored. Отчёт: [`stages/stage-07c1-canonical-stdlib-provider.md`](stages/stage-07c1-canonical-stdlib-provider.md).

Этап 7D завершён по `SPEC.md` 0.15.0 и ADR 0027: opaque `ExecutableProgram`, checked `EngineConfig`, independent borrowing Engines и explicit `render_offline` работают через общий VM path. Canonical `linen render` и совместимый `run` сохраняют WAV/diagnostics/atomic output; compile/create/steady-state allocations измерены отдельно. Историческая acceptance записала **431 integration + 8 allocation tests (439 total)**; dated erratum в [`stage-07d report`](stages/stage-07d-executable-engine-offline-host.md) документирует фактический audited debug результат **432 + 8 = 440** и причину расхождения.

Post-review pre-7E corrective завершён по `SPEC.md` 0.15.1. Partially-known nested match сохраняет известные constraints и исключает только proven `Mismatch` при argument-dependent evaluation; новые over-budget dependencies получают `E1105`/`E1106` до provider read. Debug/release acceptance — **440 integration + 8 allocation tests (448 total)**, 0 failed/ignored. Отчёт: [`stages/stage-pre-7e-corrective.md`](stages/stage-pre-7e-corrective.md).

Этап 7E завершён по `SPEC.md` 0.16.0 и ADR 0028: CPAL 0.18.2, Arc-backed OwnedEngine, общий bounded callback, exact f32/rate/channel negotiation, continuous `play` до Ctrl+C, fail-stop/xrun/error policies и cleanup реализованы. Fake-device/offline parity и repeated allocations проходят; пользователь подтвердил audible RT-01, external release benchmark задокументирован. Debug/release acceptance — **453 integration + 9 allocation tests (462 total)**, 0 failed/ignored. Отчёты: [`backend/ownership spike`](tasks/pre-7e-backend-ownership-spike.md) и [`stage 7E`](stages/stage-07e-minimal-realtime-output.md).

Этап 7F завершён по `SPEC.md` 0.17.0 и ADR 0029: `OptimizationLevel::{None, Baseline}` с default `Baseline`, finite scalar folding/hoisting, pure CSE/compaction, constant-rate lift elimination и checked audio-register reuse реализованы. Generated/static optimized/unoptimized parity bitwise, source diagnostics и первый error frame сохраняются. Debug/release acceptance — **467 integration + 9 allocation tests (476 total)**, 0 failed/ignored. Отчёты: [`задача 7F`](tasks/stage-07f-baseline-optimizer.md) и [`stage 7F`](stages/stage-07f-baseline-optimizer.md).

Этап 7G завершён по `SPEC.md` 0.18.0 и ADR 0030/0031: typed `Sig64`/`U64`/`Bool` execution, source oscillator/pan/one-pole/SplitMix64 alternatives и native mirrors реализованы. `gain` принят canonical, остальные candidates retained native по 5% timing budget, RBJ deferred по atomic multi-state. Debug/release acceptance — **489 integration + 11 allocation tests (500 total)**, 0 failed/ignored. Отчёты: [`задача 7G`](tasks/stage-07g-dual-source-dsp-migration.md), [`stage 7G`](stages/stage-07g-dual-source-dsp-migration.md) и обновлённый [`DSP inventory`](dsp-inventory.md).

**Corrective 7G.1 остановлен для аудита.** Lazy pure regions и fused blocks реализованы как эксперимент, но performance gate не пройден. Незавершённый record feedback удалён, RBJ и native deletion не реализованы. Подход, measurements и вопросы для обсуждения находятся в [`stage 7G.1`](stages/stage-07g1-source-execution-and-native-removal.md).

**Corrective 7G.2 завершён по `SPEC.md` 0.20.0 и ADR 0035/0037.** `FusedBlock` и nested executor удалены; lazy pure regions прошли отдельную semantic/verifier/generated приёмку с regression fixes для destination/branch types, branch-local initialization и nested origins. Debug/release all-targets — по **5 library unit + 10 allocation + 496 остальных integration = 511**, 0 failed/ignored. Benchmark зафиксировал absolute timings и 12/12 parity; 10/24 A/A comparisons прошли все 5% diagnostic thresholds, поэтому accepted performance baseline не заявлен. Отчёты: [`task 7G.2`](tasks/stage-07g2-cleanup-semantic-stabilization.md), [`stage 7G.2`](stages/stage-07g2-cleanup-semantic-stabilization.md).

**Corrective 7G.3 завершён по `SPEC.md` 0.21.0 и ADR 0038.** Nonempty flat record State, terminal `step(output, next)`, structured output, atomic typed group commit и source RBJ candidate реализованы; native baseline сохранён. Debug/release all-targets — по **6 library unit + 11 allocation + 515 остальных integration = 532**, 0 failed/ignored. Benchmark имеет 13/13 parity, но A/A превысил 5%, поэтому accepted same-source baseline не заявлен. Документы: [`task 7G.3`](tasks/stage-07g3-atomic-record-feedback-source-rbj.md), [`stage 7G.3`](stages/stage-07g3-atomic-record-feedback-source-rbj.md). Следующий этап — только 7G.4.

**Corrective 7G.4 завершён по `SPEC.md` 0.22.0 и ADR 0036.** Bufferless `FrameKernelIr`, safe interpreter и изолированный Cranelift candidate проходят общий fixed/generated/state/PCM/resource/allocation corpus. Root debug/release — по **6 library unit + 12 allocation + 534 other integration = 552 tests**, Cranelift — по **14 tests**, 0 failed/ignored. Commit-bound `6f926b0c70602342e3e613e6e1dce4e41da95bdf` подтверждает Cranelift absolute stress pass и 92.391/91.959% aggregate improvement; safe production candidate отклонён. Native 5% target не достигнут, noisy A/A задокументирован, accepted same-source baseline отсутствует. Документы: [`task 7G.4`](tasks/stage-07g4-frame-kernel-backend-spike.md), [`stage 7G.4`](stages/stage-07g4-frame-kernel-backend-spike.md). Следующий этап — только 7G.5.

**Corrective 7G.5 завершён по `SPEC.md` 0.23.0 и ADR 0039.** Owned `EngineExecutor`, supported Cranelift adapter с `Auto`/`Reference`/`Cranelift`, universal legacy lowering и canonical source всех 13 algorithms реализованы. Core/CLI сохраняют reference default; adapter `Auto` выбирает Cranelift на x86-64 Linux и reference на остальных targets без error-triggered fallback. Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored. Commit `a81a1f5b3b1133d684ad761988645779584f2727` подтверждает absolute stress и первый accepted source baseline: supported Engine p99 559.233/560.414 µs, offline 34.861/34.514 ms, aggregate improvement 91.094/91.315%; required Engine A/A валидны. Migration benchmark имеет 13/13 parity, но 6/26 valid A/A и не принимается как baseline. Документы: [`task 7G.5`](tasks/stage-07g5-production-execution-canonical-source.md), [`stage 7G.5`](stages/stage-07g5-production-execution-canonical-source.md) и [`execution/backends`](../execution.md). Следующий этап — только 7G.6.

**Corrective 7G.6 завершён 2026-12-14 по `SPEC.md` 0.24.0 и ADR 0034/0037.** Все 13 algorithm-specific builtins/native mirrors, dedicated IR/bytecode/VM/DSP paths и legacy kernel expansion удалены; old unqualified calls получают exact `E2102`, canonical source остаётся единственным production algorithm path. Independent native oracles находятся только в `test-support/reference`. Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored. Clean `e0db04e39a14e97180014dd1177306ac9fd69f8a` подтверждает supported Engine p99 311.075/347.881 µs и offline 17.882/18.059 ms в `None`/`Baseline`; все required A/A, absolute и same-source gates пройдены, новый accepted baseline установлен. Документы: [`task 7G.6`](tasks/stage-07g6-native-deletion-explicit-import.md), [`stage 7G.6`](stages/stage-07g6-native-deletion-explicit-import.md). Следующий этап — только 8A по отдельной задаче.

Pre-8A infrastructure/docs corrective добавляет отдельный обязательный `frame-kernel-cranelift` CI job с полным fmt/Clippy/debug/release/doctest/rustdoc corpus для манифеста adapter. Root CI сохранён без ослаблений.

**Этап 8A завершён 2026-12-15 по `SPEC.md` 0.28.0 и ADR 0041–0044.** Общий `Ensure`, source linear `adsr`, scalar refactor и named static `U64` initial реализованы; обе исходные заглушки устранены. Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Финальный graph сократился на 58.2%/55.0%, working bytes — на 47.0%/39.6%. Scoped baseline/HEAD benchmark прошёл required Engine A/A и absolute budgets; same-source stress p50 улучшился на 2.512%/3.980%, offline — на 2.336%/7.064% в `None`/`Baseline`. Полный DoD и performance gate пройдены; следующий этап — **8B** по отдельной задаче. Документы: [`task 8A`](tasks/stage-08a-gate-adsr.md), [`stage 8A`](stages/stage-08a-gate-adsr.md).

**Этап 8B завершён 2026-12-17 по `SPEC.md` 0.30.0 и ADR 0045.** Source `pm_sine`, stationary two-operator PM, modulator ADSR и explicit one-sample operator feedback реализованы без новых Kernel operations. Root debug/release — по **607 tests**, adapter — по **29 tests**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Order-isolated benchmark имеет **32/32 parity**, **8/8 required supported Engine A/A** и **30/30 common machine-code sizes**. Supported Engine PM p50/p99 — **4.749/7.124 µs** (`None`) и **4.749/5.937 µs** (`Baseline`), offline 200 ms — **325.320/325.319 µs**. Same-source Baseline block/p50/offline — **+2.714%/+0.975%/+2.251%**; absolute и regression gates пройдены. Полный DoD завершён, следующий production-этап — **8C** по отдельной задаче. Документы: [`task 8B`](tasks/stage-08b-phase-modulation.md), [`stage 8B`](stages/stage-08b-phase-modulation.md).

**Этап 8C — архитектура принята 2026-12-18 по `SPEC.md` 0.31.0 и ADR 0046, implementation не начат.** Расширенный offline-first этап включает compile-time generics, runtime structured payloads, bounded `Seq`/`Store`/`Timed`, bounded CFG folds/each, typed streams, full scheduler с `clear`, policies, event/control rollback, bounded trace, frequency-based notes, trigger APIs, automation и source sequencer. Полный 8C.1–8C.8 обязателен перед 8D; ближайший подэтап — **8C.1** по отдельной задаче и allowlist. Документы: [`architecture`](../Linen%208C%20%E2%80%94%20%D1%81%D0%BE%D0%B1%D1%8B%D1%82%D0%B8%D1%8F%2C%20scheduler%20%D0%B8%20%D1%81%D0%B5%D0%BA%D0%B2%D0%B5%D0%BD%D1%81%D0%BE%D1%80%20%E2%80%94%20%D1%81%D0%BF%D0%B5%D0%BA%D0%B0.md), [`ADR 0046`](../adr/0046-expanded-offline-events-scheduler-sequencer.md), [`task 8C`](tasks/stage-08c-events-scheduler-sequencer.md) и [`stage 8C`](stages/stage-08c-events-scheduler-sequencer.md).

**Pre-0.1 RC — production VM retirement and execution cleanup:** **planned / blocked by 8A–9C and retirement gates**. Отдельный будущий этап следует после 9C и до 0.1 RC: production становится compiled-only, safe scalar interpreter переносится в `test-support`, Core/CLI перестают зависеть от bytecode VM, target contract становится явным, а полные correctness/realtime/allocation/performance gates обязательны. Удаление VM — обязательный pre-RC cleanup; невыполнение gates задерживает RC. До этого этапа generic VM остаётся Core/CLI default и не удаляется во время 8A–9C; следующий implementation stage — 8C.1. Стратегия и gates: [ADR 0040](../adr/0040-retire-bytecode-vm-before-0-1-rc.md).

Roadmap: **7A–7G → 7G.2 cleanup → 7G.3 record/RBJ → 7G.4 kernel/backend → 7G.5 production/canonical source → 7G.6 deletion/pre-8A → 8A–8B → 8C.1–8C.8 → 8D → 9A–9C → pre-0.1 RC production VM retirement and execution cleanup → Core 0.1.0**. Minimal modules, начальная source stdlib, `ExecutableProgram`/`Engine`, один minimal realtime backend и baseline optimizer входят в 0.1. MIDI, FM Lab GUI, playable standalone, VST3 и hardware — после 0.1. Нормативные языковые и внешние контракты находятся в `SPEC.md`; стратегия и placement pre-RC cleanup зафиксированы в ADR 0040 и актуальном roadmap.

`inspect`, events, voices, probes, spectrum export и FM Lab пока не реализованы. Multi-file programs работают с 7A, initial source stdlib — с 7C, root-relative embedded CLI stdlib — с corrective 7C.1, `ExecutableProgram`/`Engine` и offline `render` — с 7D, OwnedEngine/CPAL `play` — с 7E, baseline optimizer — с 7F, typed execution и measured source alternatives — с 7G. Расширенный 8C имеет принятую architecture/umbrella documents, но не working implementation. Не создавайте stage documents-пустышки 8–9, detailed ADR с непринятыми решениями или placeholder modules заранее.

Завершённые reports:

- [Этап 0](stages/stage-00-foundation.md), [этап 1](stages/stage-01-syntax.md), [этап 1A](stages/stage-01a-ecosystem-foundation.md);
- [этап 2](stages/stage-02-types-interpreter-wav.md), [этап 3](stages/stage-03-ir-bytecode-vm.md), [этап 4](stages/stage-04-functions-blocks-pipeline.md);
- [этап 5](stages/stage-05-basic-oscillators-stereo.md), [5D](stages/stage-05d-polyblep-anti-aliasing.md), [этап 6](stages/stage-06-filters-delay-feedback.md);
- [корректирующий этап 6H](stages/stage-06h-reliability-and-release-foundations.md);
- [этап 7A](stages/stage-07a-minimal-modules.md), [этап 7B](stages/stage-07b-structured-graph-construction.md), [этап 7C](stages/stage-07c-kernel-numeric-stdlib.md), [corrective 7C.1](stages/stage-07c1-canonical-stdlib-provider.md);
- [этап 7D](stages/stage-07d-executable-engine-offline-host.md);
- [этап 7E](stages/stage-07e-minimal-realtime-output.md);
- [этап 7F](stages/stage-07f-baseline-optimizer.md), [этап 7G](stages/stage-07g-dual-source-dsp-migration.md), [corrective 7G.2](stages/stage-07g2-cleanup-semantic-stabilization.md), [corrective 7G.3](stages/stage-07g3-atomic-record-feedback-source-rbj.md), [corrective 7G.4](stages/stage-07g4-frame-kernel-backend-spike.md), [corrective 7G.5](stages/stage-07g5-production-execution-canonical-source.md), [corrective 7G.6](stages/stage-07g6-native-deletion-explicit-import.md);
- [post-review pre-7E corrective](stages/stage-pre-7e-corrective.md);
- [этап 8A](stages/stage-08a-gate-adsr.md), [этап 8B](stages/stage-08b-phase-modulation.md).

## Цикл работы

1. **Определить текущий этап.** Следующий этап нельзя начинать, пока не выполнен Definition of Done предыдущего. Внутри задачи перечисляются пункты спецификации и нецели.
2. **Проверить полноту контракта.** Если поведение не определено однозначно, работа останавливается и человеку задаётся вопрос. Изменение наблюдаемого поведения сначала согласуется и вносится в `SPEC.md` вместе с changelog.
3. **Зафиксировать архитектуру.** Для нетривиального решения создаётся только относящийся к текущему этапу ADR. Direction ADR не разрешают implementation и не заменяют detailed numeric/module/backend contracts.
4. **Выдать узкую задачу.** В ней указываются разрешённые файлы, запрет production-изменений для тестовых задач, независимые oracles и команды проверки. Шаблон: [`task-template.md`](task-template.md).
5. **Реализовать минимальный diff.** Существующие контракты и тесты не ослабляются. Найденные побочные идеи переносятся в отдельную задачу, а не реализуются попутно.
6. **Проверить результат.** Сначала запускаются релевантные тесты, затем `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --all-targets --locked`, `cargo test --doc --locked` и rustdoc с предупреждениями как ошибками.
7. **Записать фактический результат.** В документе этапа отмечаются выполненные команды, найденные дефекты и ограничения. Незапущенная проверка не считается пройденной.
8. **Завершить этап.** Все пункты DoD из `SPEC.md` и release checklist должны быть выполнены. Статус этапа меняется на `завершён` только после этого.

## Правила изменения контрактов

- Новая возможность начинается с изменения спецификации человеком или с его явного поручения.
- Каждый сознательный контрактный break получает запись в `SPEC.md` и корневом `CHANGELOG.md`.
- Если новое требование затрагивает завершённый этап, его исторические проверки не переписываются как будто требование существовало изначально. Создаётся корректирующий stage document с текущим пробелом, объёмом миграции, compatibility rules и отдельным DoD.
- Старые compatibility fixtures не переписываются под новое поведение без такого изменения.
- Каждый исправленный дефект получает минимальный regression test с независимым expected.
- Рефакторинг без смены поведения не требует новой семантики, но требует полного набора проверок.
- Numeric representation, native/source migration, optimizer и host separation проверяются как потенциальные render compatibility changes, а не как автоматически безопасный refactor.

## Работа с ИИ-агентами

По умолчанию агент работает в режиме read-only для production-кода и может менять только `tests/`, `fixtures/` и непосредственно необходимый test-support. Любое другое изменение требует явного allowlist в задаче.

Основной lexer/parser, type checker, IR, VM, DSP и оптимизации пишет человек. Агенту делегируются тесты, генераторы, ревью и разрешённый спецификацией бойлерплейт. Для product/architecture задач агент дополнительно читает `docs/explainable-fm.md` и direction ADR 0018–0020. Это не разрешает реализовывать 6H–9C, package/registry infrastructure, GUI или новые host adapters без отдельной явной задачи. Подробные ограничения находятся в `SPEC.md`, раздел 8, и в `AGENTS.md`.
