# linen — спецификация проекта

> Единый источник правды для синтаксиса, семантики, diagnostics, внешних контрактов, текущего implementation status и roadmap до Linen Core 0.1.0. Любое изменение скоупа, архитектуры, синтаксиса, семантики и контрактов — сначала в этот документ, потом в код.
> Продуктовая UX-концепция Explainable FM находится в `docs/explainable-fm.md`; архитектурные решения — в `docs/adr/`.

- Версия спецификации: 0.39.0
- Дата: 2026-12-22
- Рабочее название: **linen**
- Репозиторий: `https://github.com/theosovv/linen`
- Расширение файлов: `.ln`
- Исполняемый файл: `linen`
- Основной язык реализации: **Rust**
- Характер проекта: исследовательский некоммерческий проект для собственной разработки без дедлайна
- Способ разработки: архитектура и основной код — вручную; ИИ-агенты — тесты, тестовые генераторы, разрешённый бойлерплейт и ревью
- Целевой release: **Linen Core 0.1.0** после corrective stage 6H и этапов 7A–9C
- Продуктовое направление после Core 0.1.0: **Explainable FM Lab → standalone FM synthesizer → VST3 → hardware device**
- Состояние реализации: этапы 0, 1, 1A, 2, 3, 4, 5, корректирующий подэтап 5D и этап 6 завершены по спецификации 0.8.0; corrective 6H завершён по спецификации 0.10.0; этап 7A завершён по спецификации 0.11.0 и ADR 0022; этап 7B завершён по спецификации 0.12.0 и ADR 0023. Этап 7C завершён по спецификации 0.13.0 и ADR 0024/0025, corrective 7C.1 — по 0.14.0 и ADR 0026. Этап 7D завершён по спецификации 0.15.0 и ADR 0027: opaque `ExecutableProgram`, checked `EngineConfig`, independent preallocated Engines, explicit offline host и canonical `linen render` работают; `run` сохранён как совместимый alias. Production path `source set → Typed module graph → IR → bytecode → ExecutableProgram → Engine → WAV` поддерживает minimal modules, structured graph construction, существующие DSP/stdlib, source diagnostics и streaming PCM16. Post-review pre-7E corrective завершён по 0.15.1: исправлены partially-known nested match и provider/budget ordering. Этап 7E завершён по 0.16.0 и ADR 0028: pinned CPAL/Ctrl+C, Arc-backed OwnedEngine, bounded realtime callback, exact f32/rate/channel negotiation, continuous `linen play` до Ctrl+C, fake-device/offline parity, fail-stop/xrun/error lifecycle, audible RT-01 и callback benchmark реализованы и приняты. Debug/release приёмка 7E — **453 integration + 9 allocation tests (462 total)**, 0 failed/ignored. Этап 7F завершён по спецификации 0.17.0 и ADR 0029: configured baseline optimizer с bitwise optimized/unoptimized parity, pure CSE/folding/compaction, lift elimination и buffer reuse реализован и измерен. Debug/release приёмка 7F — **467 integration + 9 allocation tests (476 total)**, 0 failed/ignored. Этап 7G завершён по спецификации 0.18.0 и ADR 0030/0031: typed primitives, source alternatives и measured per-algorithm decisions приняты. `gain` получил canonical source switch; остальные candidates retained native по 5% performance budget, RBJ deferred по atomic multi-state причине. Debug/release приёмка 7G — **489 integration + 11 allocation tests (500 total)**, 0 failed/ignored. Native deletion не выполнялся. Corrective 7G.1 остановлен для аудита: lazy pure regions и fused blocks реализованы как эксперимент, record feedback/RBJ и source-only migration не завершены. Native deletion не выполнялось, functional/performance acceptance не пройден. Corrective 7G.2 завершён по спецификации 0.20.0 и ADR 0035/0037: `FusedBlock` и nested executor удалены, lazy pure regions прошли независимую semantic/verifier/generated приёмку, а universal native/source 5% deletion gate заменён correctness/absolute/same-source gates для последующих этапов. Debug/release all-targets — по **5 library unit + 10 allocation + 496 остальных integration = 511**, 0 failed/ignored; doctest/rustdoc/static зелёные. Isolated benchmark зафиксировал 12/12 parity и absolute timings, но только 10/24 A/A comparisons прошли все 5% diagnostic thresholds, поэтому accepted performance baseline не установлен. Roadmap до 8A разделён на завершённый 7G.2 cleanup, 7G.3 atomic record feedback/source RBJ, 7G.4 `FrameKernelIr`/backend spike, 7G.5 production execution/canonical source и 7G.6 native deletion/pre-8A acceptance. Corrective 7G.3 завершён по спецификации 0.21.0 и ADR 0038: atomic flat record feedback с terminal `step(output, next)`, structured output, effect-only group commit и source RBJ candidate реализованы и проходят независимую приёмку. Debug/release all-targets — по **6 library unit + 11 allocation + 515 остальных integration = 532**, 0 failed/ignored; doctest/rustdoc/static зелёные. Benchmark зафиксировал 13/13 parity и RBJ absolute timings, но A/A превысил 5%, поэтому accepted performance baseline не установлен и native RBJ остаётся canonical. Corrective 7G.4 завершён по спецификации 0.22.0 и ADR 0036: bufferless `FrameKernelIr`, safe interpreter, verifier/resources/origins и изолированный Cranelift candidate реализованы; Cranelift выбран для 7G.5 по commit-bound absolute gates, safe production candidate отклонён. Root debug/release — по **552 tests**, Cranelift — по **14 tests**, 0 failed/ignored. Единственный следующий этап — 7G.5; этапы 8A–9C остаются целями 0.1, причём 8A заблокирована до полного 7G.6. Corrective 7G.5 завершён по спецификации 0.23.0 и ADR 0039: owned `EngineExecutor`, supported Cranelift adapter, universal legacy lowering и canonical source всех 13 algorithms реализованы. Core/CLI сохраняют reference default, adapter `Auto` выбирает compiled execution на x86-64 Linux, а native deletion остаётся отдельным 7G.6. Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored. Commit `a81a1f5b3b1133d684ad761988645779584f2727` подтверждает supported Engine absolute stress в `None`/`Baseline`: p99 559.233/560.414 µs, offline 34.861/34.514 ms и aggregate improvement 91.094/91.315%; все required Engine A/A валидны, первый accepted source baseline установлен. Migration benchmark имеет 13/13 parity и 6/26 valid A/A, поэтому отдельным baseline не является. Corrective 7G.6 завершён по спецификации 0.24.0 и ADR 0034/0037: 13 algorithm-specific builtins/native mirrors, dedicated IR/bytecode/VM/DSP paths и legacy expansion удалены, old unqualified calls получают exact `E2102`, canonical source является единственным production algorithm path. Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored. Clean commit `e0db04e39a14e97180014dd1177306ac9fd69f8a` подтверждает supported Engine p99 311.075/347.881 µs и offline 17.882/18.059 ms в `None`/`Baseline`; все required Engine A/A, absolute и same-source gates пройдены, новый accepted source baseline установлен. Следующий и только следующий production-этап — 8A по отдельной задаче и allowlist. Спецификация 0.25.0 и ADR 0041 детализируют Gate/linear ADSR, общий checked predicate `ensure`, position-based boundaries, snapshots и validation. Preparatory slice содержал документы, independent oracle/tests и две явно задокументированные заглушки. Последующий implementation slice завершил общий `Ensure` через descriptor/IR/bytecode/verifiers/VM/render/realtime, `FrameKernelIr`, safe interpreter и Cranelift с exact `CheckFailed` diagnostics и zero-allocation coverage. Root debug/release — по **570 passed + 11 ADSR-only expected failed = 581**, adapter — по **25 passed + 2 ADSR-only expected failed = 27**, 0 ignored. Source `adsr` реализован после `Ensure`; обе исходные заглушки устранены. Root debug/release functional corpus содержит **589 tests**, adapter — **27 tests**, 0 failed/ignored. Scalar refactor и named static initial сократили nodes на 58.2%/55.0% и working bytes на 47.0%/39.6% в `None`/`Baseline`. Functional corpus — **589 tests**, adapter — **27 tests**, 0 failed/ignored. ADR 0042 реализован: named static `U64` constants допускаются в record feedback initial, runtime initial по-прежнему отклоняется. ADR 0043/0044 задают scoped performance sampling для HPET: required Engine A/A валидны, absolute budgets пройдены, same-source stress p50 улучшился на 2.512%/3.980%, offline — на 2.336%/7.064% в `None`/`Baseline`. Полный DoD 8A завершён; после него следующим production-этапом была **8B** по отдельной задаче и allowlist. Спецификация 0.30.0 и ADR 0045 завершили 8B: source `pm_sine`, stationary pair, modulator envelope и explicit feedback реализованы. Root debug/release — по **607 tests**, adapter — по **29 tests**, 0 failed/ignored. Order-isolated benchmark прошёл **32/32 parity**, **8/8 required Engine A/A**, absolute и same-source gates; спецификация 0.31.0 и ADR 0046 расширяют 8C до typed events, bounded `Seq`/`Store`, compile-time generics, bounded CFG folds/each, full scheduler, policies, automation и source sequencer; полный 8C.1–8C.8 обязателен перед 8D. Preparatory 8C.1 завершён по спецификации 0.32.0 и ADR 0047–0051 с 51 independent fixed/generated tests. Production 8C.2 завершён по спецификации 0.33.0 и ADR 0046–0047: compile-time generics, structured layouts, Seq/Store/Timed, event declarations, checked resources, rollback и VM/safe/Cranelift parity реализованы; root debug/release по 683 tests и adapter по 32 tests без failed/ignored. Production 8C.3 завершён по спецификации 0.34.0 и ADR 0046–0048: inline-only reducers, read-only folds, effectful iteration, structured bounded CFG и selected-arm runtime match реализованы на VM/safe/Cranelift без runtime closures или capacity unrolling. Root debug/release по 707 tests и adapter по 37 tests без failed/ignored. Production 8C.4 завершён по спецификации 0.35.0 и ADR 0046–0050/0052: current streams, offline input/output, same-frame emit, IDs/order, policies, rollback, EventReport/Trace и zero-allocation execution реализованы на VM/safe/Cranelift. Root debug/release по 726 tests и adapter по 45 tests без failed/ignored. Production 8C.5 завершён по спецификации 0.36.0 и ADR 0046–0050/0052/0053: `Scheduler<T, N>`, pending/current lifecycle, `schedule`/`cancel`/`reschedule`/`find`/`clear`/`events`, slot reuse, policies, rollback, reset и generated corpus реализованы на VM/safe/Cranelift. Root debug/release по 747 tests и adapter по 51 tests без failed/ignored. Production 8C.6 завершён по спецификации 0.37.0 и ADR 0046–0051/0054: canonical events/notes/automation, source repeat, trigger APIs и общие compile-time/numeric primitives реализованы; root debug/release по **766 tests**, adapter по **57 tests**, serial allocations **20/20**, 0 failed/ignored. Production подэтап **8C.7** завершён по спецификации 0.38.0 и ADR 0046–0055: canonical source sequencer, patterns/lanes/rests, typed controls, NoteId/reset streams и canonical traces реализованы; root debug/release по **783 tests**, adapter по **63 tests**, serial allocations **21/21**, 0 failed/ignored. Working-tree `pattern_automation` проходит parity и supported Engine AA/absolute budgets; integrated commit-bound performance verdict остаётся на **8C.8** по отдельной задаче и allowlist

## 0. Как читать документ

Документ должен быть самодостаточным для код-агента без доступа к переписке.

Термины имеют следующую силу:

- **MUST / обязан** — обязательное требование; нарушение считается дефектом или требует нового согласованного изменения спецификации.
- **SHOULD / следует** — требование по умолчанию; отступление нужно обосновать и зафиксировать.
- **MAY / можно** — необязательная возможность.
- **Реализовано** — подтверждено кодом и проверками на текущем HEAD.
- **Цель 0.1** — обязательная часть будущего Linen Core 0.1.0, но ещё не работающая функциональность.
- **После 0.1** — направление, которое нельзя реализовывать внутри этапов 6H–9C без отдельной ревизии roadmap.
- **Целевой язык** — описывает направление развития, но не разрешает реализовывать будущие возможности досрочно.

Если спецификация противоречит коду, источником правды для требуемого поведения является спецификация, но текущий status не переписывается как будто код уже соответствует ей. Если спецификация противоречит сама себе или не даёт однозначного ответа, агент обязан остановиться и запросить решение, а не выбирать семантику самостоятельно.

[`docs/explainable-fm.md`](docs/explainable-fm.md) определяет пользовательскую проблему, продуктовые режимы Observe/Explain/Explore и post-0.1 product tracks. [`docs/linen — подготовка к экосистеме.md`](docs/linen%20%E2%80%94%20%D0%BF%D0%BE%D0%B4%D0%B3%D0%BE%D1%82%D0%BE%D0%B2%D0%BA%D0%B0%20%D0%BA%20%D1%8D%D0%BA%D0%BE%D1%81%D0%B8%D1%81%D1%82%D0%B5%D0%BC%D0%B5.md) дополняет эту спецификацию контрактами source libraries, instruments, presets, packages, capabilities/resources и device artifacts. Оба документа дополняют, но не заменяют `SPEC.md` и не разрешают реализацию без отдельной задачи.

### Версии и артефакты

Версия этого файла является редакционной версией спецификации, а не версией готового release. Linen language version, Linen Core 0.1.0, bytecode/VM version, FM Lab/synthesizer version и preset/instrument format version различаются. Наличие `0.1.0` в `Cargo.toml` во время разработки не означает, что Core 0.1.0 уже выпущен.

### Главные инварианты проекта

1. **Один и тот же `.ln`-файл или module source set при одинаковой конфигурации даёт одинаковый по семантике звук независимо от размера аудиоблока.**
2. Размер блока, control rate и оптимизации не являются частью наблюдаемой семантики языка.
3. Топология графа статична во время обычного рендера. Динамические значения текут по заранее построенному графу.
4. Любой цикл в сигнальном графе должен проходить через явный примитив задержки или `feedback`.
5. Аудиоruntime после инициализации не выполняет скрытых выделений памяти в steady-state.
6. Пользовательский ввод не должен приводить к panic, зависанию, process abort или неконтролируемому росту памяти.
7. Новые этапы не должны ломать программы и тесты предыдущих этапов без явного изменения спецификации и записи в changelog.
8. Код-агент не изменяет production-код ради того, чтобы заставить тест пройти, если задача была только на тесты.
9. Tokens, AST, Typed AST, IR и diagnostics сохраняют `SourceSpan` с `SourceId`; идентификатор источника действителен только внутри явной компиляции.
10. Внутренние стадии компилятора получают загруженные источники и конфигурацию явно и не выполняют файловый, сетевой или консольный I/O.
11. Одинаковые логические источники, зависимости, конфигурация и явный seed дают детерминированный результат; абсолютные пути, системное время и порядок обхода хеш-таблиц на него не влияют.
12. Resolved definitions используют типизированные ID в явно заданной области видимости, а не строки в глобальном namespace.
13. Typed AST → typed DAG IR → typed register bytecode, verifiers, inner-to-outer origins, fresh per-call/per-voice state и deterministic reset сохраняются при всех последующих изменениях.
14. Compilation, validated executable artifact, preallocated execution и host I/O разделяются; offline и realtime hosts не переопределяют DSP semantics.
15. Probes и explanation/UI слои не изменяют основной output, diagnostic ordering или первый runtime error.
16. Explainability не оправдывает ослабление numeric, resource, state-protection или compatibility contracts.

## 1. Видение

**Linen — статически типизированный функциональный DSP-язык со статическим графом, проверяемым IR/bytecode и детерминированным runtime, который позволяет проследить путь от исходного выражения до состояния узла и конкретного sample.**

Первый законченный продуктовый сценарий — **Explainable FM**: пользователь может понять, как algorithm, ratio, modulation index и envelopes формируют тембр. Linen не превращается в FM-specific язык и не добавляет FM concepts как специальные keywords компилятора. FM operators и algorithms SHOULD выражаться обычными языковыми declarations и source-library композициями.

Ценность создаёт сочетание:

- детерминированного исполнения и source-to-sample прослеживаемости;
- typed graph, явного state и checked resources;
- probes, числового анализа и explanation metadata;
- одинаковой patch semantics для offline, realtime и будущего device profile;
- перехода **Observe → Explain → Explore** от наблюдения сигнала к причинной цепочке и безопасному исследованию параметров.

Продуктовая проблема, границы аналитических объяснений и UX после Core 0.1.0 описаны в `docs/explainable-fm.md`. Сам GUI не входит в Core 0.1.0.

### 1.1. Цели Linen Core 0.1.0

- Завершить corrective stage 6H и устранить подтверждённые reliability/performance пробелы baseline до расширения языка.
- Сохранить существующие инварианты typed IR/bytecode, origins, reset, block invariance, checked resources и deterministic output.
- Добавить минимальные modules/imports/exports, deterministic module loading и source-aware cross-file diagnostics без package manager.
- Добавить variants, records и exhaustive `match` для structured graph construction без hidden per-sample branch.
- Провести DSP inventory и зафиксировать границы Kernel intrinsics, source stdlib, native/target implementations и external analysis/host libraries.
- Разделить compilation, validated executable artifact, preallocated execution и hosts через `ExecutableProgram` и `Engine`.
- Сохранить offline WAV renderer и добавить один минимальный реально звучащий desktop audio device vertical slice.
- Добавить correctness-first baseline optimizer до массового переноса DSP в `.ln`.
- Начать source stdlib и перенести подходящие algorithms через dual implementation, differential tests и numeric/performance acceptance.
- Добавить детерминированные gate/ADSR, offline events, voices и явную phase-modulation модель для двухоператорных FM patches.
- Добавить probes, waveform/spectrum export и machine-readable inspection metadata.
- Проверить язык минимум на FM-01, FM-02 и realtime RT-01, а не только на isolated builtins.
- Сохранить исследовательский характер проекта и ручную разработку основного compiler/VM/DSP.

### 1.2. Нецели Linen Core 0.1.0

Core 0.1.0 не включает:

- playable standalone application с законченным UX, GUI FM Lab, web UI или обязательный windowing toolkit;
- VST3/CLAP/AU или другой plugin format;
- production-grade кроссплатформенный audio backend, гарантию отсутствия xruns на произвольном hardware и полноценный device control UI;
- MIDI keyboard/file backend;
- hot reload, automatic state migration между несовместимыми graphs и LSP;
- JIT, обязательный SIMD или AOT/embedded code generation;
- package manager, registry, remote packages и plugin marketplace;
- stable serialized bytecode format или долговременную bytecode compatibility;
- полный DX7-compatible шестиоператорный синтезатор и presets с долговременным форматом;
- custom PCB или окончательную hardware platform;
- одинаковый floating-point output на всех CPU/OS без отдельного deterministic profile.

Эти направления не запрещены навсегда: FM Lab, standalone, VST3 и hardware являются post-0.1 product tracks. Минимальные modules, source stdlib, `ExecutableProgram`/`Engine`, baseline optimizer и reference realtime output, наоборот, входят в 0.1.

Общие нецели проекта сохраняются: Linen не заменяет DAW или язык общего назначения, не добавляет filesystem/network/system side effects в DSP-выражения, не соревнуется по количеству синтаксических возможностей и не ставит производительность выше корректной семантики.

### 1.3. Принцип развития

Каждый этап до 0.1 обязан приближать хотя бы один результат: надёжный compiler/VM, переносимую source stdlib, независимые source libraries, разделённые execution hosts, выразительный instrument graph, детерминированные notes/voices/PM либо probes и FM reference programs.

Сначала создаётся маленькая работающая вертикаль, затем внутренняя реализация заменяется без скрытого изменения наблюдаемого поведения:

```text
source → typed artifacts → verified executable → preallocated Engine
                                             ├── offline host / WAV / analysis
                                             └── reference realtime host / RT-01
```

Независимый test-only reference остаётся oracle и не вызывает production VM/DSP. Добавление language features ради полноты языка не является самостоятельным оправданием этапа.

## 2. Скоуп

### 2.1. Реализовано: Beep и этапы 0–6

Первый законченный сценарий остаётся действующим:

```linen
use "stdlib/oscillators.ln" as oscillators;

let out = oscillators.sine(440) * 0.1;
render 2s;
```

```bash
linen run beep.ln --output beep.wav
```

Результат — монофонический PCM16 WAV, 48 000 Гц, длительность ровно 2 секунды. Текущий production path использует Typed AST, verified IR/bytecode и block VM; временный naive production interpreter удалён после parity на этапе 3.

Реализованы:

- source-aware lexer/parser, diagnostics, `SourceMap`/`SourceSpan` и явный `CompileSession`;
- `Float`, `Sig`, `Stereo`, checked compile-time arithmetic и явный `Float → Sig` lift;
- immutable `let`, пользовательские функции, nested blocks, pipeline, sharing и fresh per-call state;
- typed DAG IR, typed register bytecode, verifiers, origins, preallocated block VM и deterministic reset;
- `sine`, `phasor`, naive `saw`/`square`/`triangle`, отдельные `saw_polyblep`/`square_polyblep`;
- `gain`, `mix`, `stereo`, equal-power `pan`, explicit-seed SplitMix64 `noise`;
- one-pole/RBJ lowpass, static-seconds `delay` с memory budget и `feedback` с односемпловой задержкой;
- streaming mono/stereo PCM16 WAV, CLI `check`/`run` и atomic publish;
- integration/differential/property/compatibility tests и independent test-support reference.

Историческая приёмка этапа 6 зафиксировала 297 integration + 3 allocation tests. Последующий аудит выявил пробелы stack/resource safety, нестабильность process-wide allocation suite, небуферизованную PCM16-запись и неявный VM post-error contract. Они не отменяют завершение этапа 6, но обязательны для corrective stage 6H до этапа 7A.

Этап 7A добавил пользовательские multi-file programs, imports/exports и deterministic module loading. Этап 7B добавил nominal records/variants и exhaustive erased `match`. Этап 7C принял numeric/Kernel inventory, добавил явно импортируемый `stdlib/mixing.ln` с dual `gain`/`mix` и source-order builtin shadowing; native builtins сохранены. Corrective 7C.1 добавил root-relative `stdlib/**`, embedded canonical CLI provider и `E2204` для differing/local unknown conflicts. Этап 7D добавил opaque `ExecutableProgram`, preallocated borrowing `Engine`, checked execution config, explicit offline Engine host и `linen render` с совместимым `run` alias. Этап 7E добавил Arc-backed `OwnedEngine`, CPAL reference output, общий bounded callback и continuous `linen play` до Ctrl+C по ADR 0028. Этап 7F добавил default `Baseline` optimizer с `OptimizationLevel::None` oracle, finite scalar folding, pure CSE/compaction, constant-rate lift elimination и checked audio-register reuse; optimized/unoptimized samples/PCM/diagnostics сохраняют зафиксированный bitwise/exact contract. Этап 8A добавляет общий checked predicate `ensure`, source `stdlib/envelopes.ln` с per-frame Bool gate и linear ADSR, position-based boundaries, checked runtime parameters и atomic record state. Этап 8B добавляет source `stdlib/oscillators.ln::pm_sine`, stationary two-operator PM, modulator envelope и explicit delayed operator feedback с independent analytic acceptance. `inspect`, events, voices, probes, spectrum export и FM Lab пока не реализованы.

### 2.2. Цель 0.1: завершённый Linen Core

До Core 0.1.0 последовательно добавляются:

1. 6H — reliability и release foundations;
2. 7A — minimal modules;
3. 7B — variants, records и graph-construction `match`;
4. 7C — Kernel/numeric/stdlib decision gate;
5. 7D — `ExecutableProgram`, `Engine` и offline host;
6. 7E — один minimal realtime output backend;
7. 7F — baseline optimizer;
8. 7G — measured dual source DSP migration, canonical-switch decisions и расширение начальной source stdlib;
9. 7G.2 — cleanup `FusedBlock` и независимая semantic stabilization lazy pure regions;
10. 7G.3 — atomic record feedback с раздельными `Step.output`/`Step.next` и source RBJ candidate;
11. 7G.4 — общий bufferless `FrameKernelIr` и time-boxed backend decision spike;
12. 7G.5 — production execution, absolute performance gates и canonical source migration;
13. 7G.6 — native deletion, explicit-import break и полная pre-8A acceptance;
14. 8A–8B — gate/ADSR и PM; расширенный 8C.1–8C.8 — typed events, scheduler и source sequencer; 8D — deterministic polyphony;
15. 9A–9C — probes, analysis/export и inspection manifest;
16. 0.1 RC — FM-01/FM-02, RT-01, compatibility, docs и release benchmarks.

Перечисление не разрешает реализацию без отдельной задачи и allowlist. Точные gates и DoD находятся в §9.

### 2.3. После 0.1

- **Explainable FM Lab:** одноголосный two-operator visual/offline инструмент с Observe/Explain/Explore.
- **Standalone:** полноценный realtime profile, MIDI adapter, live controls, presets и desktop UX поверх того же `Engine`.
- **VST3:** отдельный host adapter, не открывающий независимый audio device внутри plugin callback.
- **Hardware:** checked device artifact и target runtime после сравнения VM/AOT, memory, CPU и numeric profiles.
- **Product-driven tooling:** расширенная stdlib, hot reload, LSP, SIMD, AOT и JIT только после соответствующих product/performance gates.
- **Ecosystem:** local packages, lockfile, reproducible offline builds, registry и versioned device distribution только при наличии реального consumer.

### 2.4. Явный out of scope ближайших этапов

- классы, наследование, `any`, exceptions, `null` и `undefined`;
- изменяемые переменные в сигнальных выражениях и неявный `Signal<T> → T`;
- обобщённый `flatMap`/`join`, меняющий граф во время рендера;
- неявные сетевые, файловые и консольные side effects;
- криптография, аккаунты, базы данных, серверы и distributed systems;
- native dynamic libraries в обычных source packages и общий plugin framework;
- install scripts, arbitrary shell commands и сетевые запросы во время graph construction;
- `linen add/install/publish`, manifest parser, registry, semver resolver и глобальный package cache;
- стабильный публичный bytecode ABI и преждевременный `no_std` runtime;
- FM-specific keywords и зависимость DSP semantics от GUI, MIDI или конкретного host.

## 3. Термины

| Термин | Значение |
|---|---|
| Linen Core | Release-состав: frontend/modules, type system, Typed AST, IR, bytecode, VM, Kernel primitives, source stdlib, `ExecutableProgram`/`Engine`, diagnostics, probes, inspection API и reference host adapters. |
| Kernel / Core intrinsics | Минимальные primitives, задающие вычислительную, numeric, state, event, voice и probe semantics; не обязаны быть реализованы на Linen. |
| Source stdlib | Версионируемые вместе с Core `.ln`-модули с явными imports; reusable DSP algorithms, не требующие статуса compiler builtin. |
| Source library | Исходные функции, типы и константы, компилируемые вместе с программой. Не native binary и не device package. |
| External library | Rust/C/C++ или иная библиотека host/analysis/backend слоя; не становится частью DSP semantics только потому, что вызывается host. |
| `ExecutableProgram` | Opaque validated результат компиляции с executable representation, resources и metadata; не является автоматически stable serialized bytecode. Реализовано в 7D. |
| `Engine` | Preallocated execution instance конкретной программы и конфигурации; выполняет blocks через ограниченный API `render_into`, не владеет audio device и файлами. Реализовано в 7D. |
| Host adapter | Offline renderer, audio device host, будущий VST3 или embedded host; владеет I/O и lifecycle, но не переопределяет DSP semantics. |
| Instrument model | Entry point, events, voices, parameter descriptors, capabilities/resources и patch semantics; не GUI и не host API. |
| Instrument / Preset | Законченный entry point с параметрами/capabilities и отдельные значения параметров по stable IDs. Будущие артефакты с независимыми версиями. |
| FM operator | Осциллятор с собственной фазой и параметрами уровня/модуляции, используемый как carrier и/или modulator в зависимости от graph topology. |
| Carrier | Operator, output которого достигает audible output напрямую или через последующую обработку. |
| Modulator | Operator, output которого управляет фазой/частотой другого operator; operator может участвовать в нескольких routes. |
| Algorithm | Заданная на graph-construction этапе topology operators и routes, а не per-sample `match`. |
| Phase modulation, PM | Модель `sin(2π × phase + index × modulation)`; базовая модель первого FM reference path. Цель 8B. |
| Frequency modulation, FM в узком смысле | Изменение instantaneous frequency; не должно неявно подменяться PM. |
| Sideband | Spectral component на частоте `fc ± k × fm` для простой stationary operator pair. |
| Probe | Именованная pass-through точка наблюдения за сигналом, не меняющая основной output. Цель 9A. |
| Explanation metadata | Машинночитаемые связи probe/node/source/operator/parameter для host UI; не текстовые подсказки, зашитые в VM. Цель 9C. |
| FM Lab | Будущий одноголосный visual/offline инструмент для исследования FM; первый продуктовый срез после Core 0.1.0. |
| Standalone | Будущее realtime desktop application с MIDI, polyphony и presets. |
| Device profile | Ограниченный execution profile и artifact для будущего embedded target; не текущий `no_std` runtime. |
| Device package | Отдельно версионируемый проверенный artifact с VM/capability/resource metadata для embedded target. Будущий артефакт. |
| Семпл | Одно мгновенное значение аудиосигнала. В текущей VM представлено `f32`; для stereo sample index означает frame index. |
| Sample rate | Количество frames в секунду. По умолчанию 48 000 Гц. |
| Аудиоблок | Последовательность frames, обрабатываемая за один вызов VM/Engine. Размер блока не входит в семантику языка. |
| `SourceId` | Компактный детерминированный индекс источника внутри создавшей его `SourceMap`. Независимые карты могут выдавать равные ID. ID действителен только в исходной карте или её идентичной копии и не является package/module ID. |
| `SourceFile` | Загруженный UTF-8 текст, `SourceId`, логическое имя и line index. |
| `SourceMap` | Владеющая источниками коллекция одной компиляции; связывает `SourceId` с `SourceFile`. |
| `SourceSpan` | `SourceId` и полуинтервал байтовых offsets `[start, end)` внутри соответствующего источника. |
| `CompileSession` | Явный владелец sources, compile configuration и symbol storage; diagnostics sink добавляется только вместе с recovery. |
| `BindingId` / `FunctionId` / `BuiltinId` | Типизированные идентификаторы resolved definitions в явно заданной области, а не глобальные строки. |
| `NodeOrigin` | Происхождение IR-узла: primary `SourceSpan`, цепочка call spans либо явный merged/unknown origin. |
| `Float` | Числовое значение этапа построения графа либо скалярное значение runtime. Во frontend литералы сначала представляются как `f64`. |
| `Sig` | Псевдоним `Signal<Float>` в целевом языке; в реализованных этапах — мономорфный аудиосигнал. |
| `Event<T>` | Цель 8C: occurrence с typed payload `T`, per-Engine `EventId`, absolute `at: U64` и per-store insertion `sequence: U64`. Static source value до назначения identity называется `Timed<T>`. |
| Узел | Операция сигнального графа: константа, арифметика, осциллятор, фильтр и т. п. |
| DAG | Направленный ациклический граф. Основной IR не содержит скрытых циклов. |
| Состояние узла | Фаза, история фильтра, буфер задержки и другие данные, сохраняемые между вызовами. |
| Graph construction | Однократное построение графа из типизированной программы до начала рендера. |
| Graph rate | Внутренняя классификация `Const`, `Control`, `Audio`; не является отдельной пользовательской типовой системой на старте. |
| IR | Промежуточное представление между типизированным AST и байткодом. |
| Bytecode | Типизированные инструкции регистровой VM. |
| VM | Текущий исполнитель bytecode, обрабатывающий скаляры и аудиоблоки. |
| Reference interpreter | Независимая наивная реализация семантики для differential-тестов. Не вызывает production VM/DSP. |
| Oracle | Независимый способ получить ожидаемый результат: аналитическая формула, фиксированный вектор или reference. |
| Voice | Экземпляр инструмента с собственным состоянием и временем жизни. Цель 8D. |
| Рендер | Вычисление программы на заданном интервале времени; запись WAV принадлежит offline host. |
| Совместимость | Сохранение поведения программ и диагностических контрактов предыдущих этапов. API compatibility и render compatibility рассматриваются отдельно. |

## 4. Язык linen

### 4.1. Общая модель

linen — выражение-ориентированный язык с неизменяемыми привязками. Основная программа не содержит последовательности императивных действий: она связывает имена со значениями и описывает выходной сигнал.

Синтаксическая цель:

- из TypeScript: стрелочные функции, типы через `:`, записи в фигурных скобках, знакомые вызовы;
- из OCaml: `let`, последнее выражение блока как результат, variants, `match`, pipeline `|>`;
- из DSP-языков: сигнал как первоклассное значение, состояние узлов, явная задержка в обратной связи.

Точки с запятой обязательны после `let` и директивы `render`. Последнее выражение блока не завершается `;` и является результатом блока. Чувствительности к отступам нет.

### 4.2. Пример целевого синтаксиса

Этот пример демонстрирует направление, но не является заданием реализовать всё сразу:

```linen
use "stdlib/filters.ln" as filters;
use "stdlib/mixing.ln" as mixing;
use "stdlib/oscillators.ln" as oscillators;

type Wave =
  | Sine
  | Saw
  | Pulse { duty: Float };

let oscillator = (wave: Wave, freq: Sig): Sig =>
  match wave {
    | Sine => oscillators.sine(freq),
    | Saw => oscillators.saw(freq),
    | Pulse { duty } => oscillators.sine(freq * duty),
  };

let supersaw = (freq: Sig): Sig =>
  oscillators.saw(freq * 0.997) + oscillators.saw(freq) + oscillators.saw(freq * 1.003);

let cutoff = oscillators.sine(0.25) * 900 + 1400;

let out =
  supersaw(110)
  |> filters.one_pole_lowpass(cutoff)
  |> mixing.gain(0.1);

render 4s;
```

### 4.3. Лексический контракт Beep

- Исходник — UTF-8.
- Идентификаторы: `[A-Za-z_][A-Za-z0-9_]*`.
- Идентификаторы чувствительны к регистру.
- Число: `DIGIT+ ("." DIGIT+)? ([eE] [+-]? DIGIT+)?`.
- Отрицательное число — унарный оператор и число, а не отдельный литерал.
- Длительность: число с непосредственно следующим суффиксом `ms` или `s`: `250ms`, `2s`, `0.5s`.
- Суффикс длительности должен заканчиваться на границе идентификатора: следующий символ не может входить в `[A-Za-z0-9_]`. Lexer выделяет duration независимо от контекста, а parser отклоняет его вне `render` как `E1100`.
- Незавершённая экспонента или дробная часть, повторная точка и непосредственное присоединение identifier-символов к числу (`123abc`, `1sfoo`) — `E1001`. Primary span охватывает весь непрерывный malformed literal, а не только последний символ.
- Синтаксически корректный литерал не отклоняется из-за переполнения `f64`: `1e999` и `1e999s` могут представляться как infinity и не являются `E1001`. На этапе 2 обычный нечисловой `Float` отклоняется как `E2105`, а нечисловая длительность — как `E2103` по правилам §4.4.
- Комментарий: от `//` до конца строки.
- Пробелы, табуляции и переводы строк разделяют токены, но не несут семантики.
- Неизвестный символ — ошибка лексера, а не silently ignored token. Его primary span охватывает весь UTF-8 code point.
- Резервированные слова Beep: `let`, `render`, `Float`, `Sig`, `true`, `false`.
- `out` — контекстно специальное имя верхнеуровневой привязки, а не отдельный token лексера.
- Для будущей совместимости резервируются: `type`, `match`, `mod`, `use`, `export`, `package`, `from`, `as`, `feedback`, `event`, `mut`, `where`. В исходной однофайловой Beep grammar это было только лексическим резервированием: keyword на месте identifier отклоняется обычным `E1100`. Module parser 7A добавил grammar для `use`/`export`/`as`; этап 7B добавляет `type`/`match` по §4.6 на single-file и module paths. Остальные reserved words не получают новые declarations попутно.
- Начиная с 7B одиночный `|` лексируется как отдельный token для variant/match grammar, а `|>` остаётся pipeline token. Вне разрешённого grammar `|` получает parser `E1100`; прежний lexer `E1000` для одиночного pipe сознательно изменён.
- `SourceSpan` хранит `SourceId` и полуинтервал байтовых offsets `[start, end)`. Диагностика дополнительно вычисляет 1-based line и column через соответствующий `SourceFile`; column считает Unicode scalar values, а не байты. LF и CRLF считаются одним переводом строки, lone CR — whitespace в той же строке, tab — один символ колонки.

EBNF Beep:

```ebnf
program         = { let_decl }, render_decl ;
let_decl        = "let", identifier, [ ":", type_name ], "=", expr, ";" ;
render_decl     = "render", [ "-" ], duration, ";" ;
type_name       = "Float" | "Sig" ;

expr            = additive_expr ;
additive_expr   = multiplicative_expr, { ("+" | "-"), multiplicative_expr } ;
multiplicative_expr
                = unary_expr, { ("*" | "/"), unary_expr } ;
unary_expr      = [ "-" ], postfix_expr ;
postfix_expr    = primary_expr, [ call_suffix ] ;
call_suffix     = "(", [ expr, { ",", expr } ], ")" ;
primary_expr    = number
                | identifier
                | "(", expr, ")" ;
```

Дополнительные синтаксические ограничения Beep:

- вызываться может только имя, а не произвольное выражение;
- `render` встречается ровно один раз и является последним объявлением;
- ровно одна верхнеуровневая привязка имеет имя `out`;
- остальные верхнеуровневые привязки вычисляются в порядке исходника;
- прямых и косвенных ссылок вперёд нет;
- повторное связывание имени на одном уровне запрещено;
- пользовательские функции и локальные блоки в Beep отсутствуют;
- `true` и `false` зарезервированы, но булевы выражения до соответствующего этапа не реализуются.

На этапе 1 parser проверяет грамматику, вызов только по имени, ровно один финальный `render` и ровно один `out`. Повторное связывание остальных имён, неизвестные имена и функции, ссылки вперёд, типы, arity и знак/положительность длительности на этом этапе не проверяются. Поэтому `let out: Float = unknown(1, 2); render -1s;` является допустимым входом этапа 1 и отклоняется соответствующими проверками этапа 2.

### 4.4. Типы Beep

| Тип | Семантика |
|---|---|
| `Float` | Число, известное на этапе построения графа. |
| `Sig` | Поток `f32`, вычисляемый во время рендера. |

Во frontend числовой литерал и compile-time арифметика используют `f64`. Литерал и каждая compile-time операция обязаны давать конечный `f64`; NaN/Inf — ошибка `E2105`. Конечный `f64` может превышать диапазон `f32` в промежуточной compile-time арифметике. При каждом lowering `Float → Sig` выполняется checked conversion: если `value as f32` бесконечен, это ошибка `E2105`. Обычное IEEE-округление и underflow конечного значения к нулю не считаются переполнением. Primary span `E2105` — literal, unary/binary expression либо lifted expression, значение которого отклонено.

Историческая встроенная функция Beep до 7G.6:

```text
sine(freq: Sig): Sig
```

Начиная с 7G.6 это canonical source function `stdlib/oscillators.ln::sine`: программа явно импортирует `use "stdlib/oscillators.ln" as oscillators;` и вызывает `oscillators.sine(freq)`. Old unqualified `sine` получает обычный `E2102`; сигнатура и numeric contract алгоритма сохраняются.

Допускается автоматический lift `Float → Sig`, если ожидается `Sig`. Lift создаёт константный сигнал и явно представлен узлом `LiftFloatToSig` в Typed AST. Обратное неявное преобразование запрещено.

Правила операторов:

| Выражение | Результат |
|---|---|
| `Float + Float`, `Float - Float`, `Float * Float`, `Float / Float` | `Float` |
| `Sig op Sig` | `Sig` |
| `Float op Sig`, `Sig op Float` | `Sig`, скаляр автоматически поднимается |
| `-Float` | `Float` |
| `-Sig` | `Sig` |

Дополнительно:

- деление compile-time константы на ноль — ошибка `E2104`; она диагностируется до общей проверки конечности результата;
- деление динамического сигнала на ноль следует IEEE 754 и может создать нечисловое значение;
- renderer обязан обнаружить NaN/Inf на выходе и завершиться с `E4001`, содержащей zero-based sample index;
- `out` ожидает тип `Sig`; явная аннотация `out`, если она есть, должна быть `Sig`, а выражение `Float` автоматически поднимается;
- длительность `render` после учёта unit и optional minus должна быть конечной и строго положительной; `0ms`, отрицательная и нечисловая длительность — `E2103`;
- длительность в семплах вычисляется как `round(duration_seconds * sample_rate)`; округление половин выполняется от нуля;
- длительность, которая после округления даёт ноль семплов, отклоняется как `E2103`;
- mathematical sample count должен помещаться в `u64`, а PCM data size и RIFF chunk size — в соответствующие 32-bit fields; переполнение — `E4002`;
- `check` вычисляет sample count с default sample rate 48 000 Гц, `compile`/`run` — с явно выбранным sample rate;
- `max_output_seconds` является protective render limit, а не языковым ограничением. Фактическая положительная длительность больше лимита отклоняется перед записью как `E4003`; `check` этот лимит не применяет. Нулевой лимит допустим и отклоняет любую программу;
- `Bool → Float`, `Bool → Sig` и другие неявные преобразования отсутствуют.

### 4.5. Функции, блоки и pipeline — текущий этап 4

Синтаксис:

```linen
let mix_signals = (a: Sig, b: Sig, balance: Sig): Sig =>
  a * (1 - balance) + b * balance;

let shaped = (x: Sig): Sig => {
  let amplified = x * 2;
  let limited = amplified |> clamp(1);

  limited * 0.5
};
```

Расширение грамматики этого этапа:

```ebnf
program         = { top_decl }, render_decl ;
top_decl        = let_decl | function_decl ;
function_decl   = "let", identifier, "=", "(", [ params ], ")",
                  ":", type_name, "=>", (expr | block_expr), ";" ;
params          = param, { ",", param } ;
param           = identifier, ":", type_name ;
block_expr      = "{", { let_decl }, expr, "}" ;

expr            = pipeline_expr ;
pipeline_expr   = additive_expr,
                  { "|>", identifier, [ call_suffix ] } ;
primary_expr    = number
                | identifier
                | "(", expr, ")"
                | block_expr ;
```

`block_expr` обязан содержать итоговое `expr`; пустой блок и блок, заканчивающийся только объявлением, недопустимы. Для вызова функции используются те же `postfix_expr` и `call_suffix`, но callee по-прежнему должен быть именем. Пользовательские функции объявляются только на верхнем уровне.

Семантика:

- сигнатура параметров и возвращаемого типа обязательна;
- типы локальных `let` выводятся, аннотация разрешена;
- при ожидаемом результате `Sig` возвращаемый `Float` поднимается по тем же правилам, что и в аргументах;
- функции видны только после объявления; вызовы вперёд и рекурсия запрещены;
- имена параметров уникальны внутри сигнатуры;
- повторное связывание в одном scope запрещено, а во вложенном блоке разрешено shadowing внешнего имени;
- функция вызывается на этапе построения графа, а не отдельно для каждого семпла;
- каждый вызов создаёт свежие экземпляры всех stateful-узлов тела;
- `let`-привязка вычисляется один раз при построении графа и обозначает sharing результата;
- прямая и косвенная рекурсия первоначально запрещены;
- функции не хранятся в `Sig`, не возвращают функции и не принимают функции до отдельного этапа;
- вызовы остаются именованными;
- перегрузки пользовательских функций отсутствуют;
- количество и типы аргументов проверяются до lowering.

Pipeline является синтаксическим сахаром:

```linen
x |> f          ≡ f(x)
x |> f(a, b)    ≡ f(x, a, b)
```

В правой части pipeline допускается только имя функции и опциональный список аргументов. Pipeline левоассоциативен и имеет более низкий приоритет, чем `+` и `-`. Desugaring происходит в parser в обычный named call: LHS становится первым аргументом, затем следуют явные RHS args. Отдельного Typed AST/IR/runtime pipeline node нет.

Дополнительные контракты этапа 4:

- Пример `shaped` выше демонстрирует только синтаксис: `clamp` не является builtin этапа 4 и получает обычную `E2102`, пока не будет определён отдельным этапом.
- Lexer распознаёт `{`, `}`, `=>` и `|>` как отдельные tokens. Одиночный `|` остаётся `E1000`; `=` без `>` не является `=>`.
- Function declaration span включает `let` и завершающий `;`; parameter span включает имя, `:`, type annotation; block span включает braces. Полный desugared pipeline call span начинается у LHS и заканчивается RHS, а `callee.span` содержит только RHS identifier.
- Function declaration считается одним AST declaration node; parameters и их annotations отдельными AST nodes не являются. Block является одним `Expr`, его locals считаются declarations. Function body имеет expression root глубины `0`; вложенный block увеличивает depth, pipeline сам глубину не увеличивает.
- Program сохраняет top-level declarations в исходном порядке. Структурный `out` ищется только среди top-level value bindings; local `out` является обычным именем. Function declarations внутри blocks запрещены.
- `BindingId` однозначно идентифицирует top-level binding, parameter или local `let` в одной компиляции; `FunctionId` отдельно идентифицирует пользовательскую функцию. Повторное использование definition сохраняет ID, одинаковые имена в разных scopes получают разные IDs.
- Функция видит свои параметры/locals и ранее объявленные top-level values/functions. Захваченный top-level binding сохраняет sharing. Поздние declarations и текущая функция в собственном теле невидимы, поэтому forward calls и прямая/косвенная рекурсия отклоняются resolution.
- Параметры и `let` непосредственно тела функции образуют один scope; явно вложенный block создаёт дочерний scope и разрешает shadowing внешнего value binding.
- Пользовательские top-level values/functions используют единый namespace для duplicate-проверки. Начиная с 7C builtin descriptors образуют prelude и не запрещают одноимённую пользовательскую function. Как и прежде, function становится видимой только после успешной проверки declaration: ранние calls и её собственное тело разрешают имя ко builtin, а последующие unqualified calls сначала ищут пользовательскую function и лишь затем builtin. Qualified `alias.member` всегда разрешается к exported source definition и не ищет builtin. Это сознательное расширение ранее invalid programs, а не изменение resolution прежних valid programs; duplicate пользовательских declarations остаются `E2000`, self/recursion не разрешаются. Value binding с именем builtin остаётся допустимым по прежним правилам.
- Function name в value position не является first-class value; value binding в callee position не становится функцией. Anonymous functions отсутствуют.
- Тело каждой функции проходит semantic checks даже без вызовов. Невызванная функция не создаёт IR nodes/roots.
- Каждый аргумент вычисляется слева направо ровно один раз на вызов, даже если параметр не используется. Parameter reference обозначает sharing результата аргумента. Подстановка и повторное инстанцирование аргумента при каждом reference запрещены.
- Каждый local `let` внутри вызванного тела вычисляется один раз в порядке исходника, даже если результат не используется. Eager values аргументов и locals включаются в IR evaluation roots по §5.6, поэтому их runtime errors не исчезают.
- Каждый вызов заново инстанцирует собственные expression nodes тела и создаёт свежие stateful-узлы; captured/shared nodes не дублируются. Expansion ограничивается `FunctionLimits` и `E2106` по §10.1.
- Тело типизируется с типами, но без concrete values параметров. Значение `DependsOnParameters` не является ошибкой generic body. Известные literals/operations, деление на известный ноль, нечисловые результаты и lifts проверяются при объявлении.
- При каждой конкретизации вызова все Float arguments/locals/result и inserted lifts проверяются с concrete values по §4.4. Ошибка, зависящая от аргументов, получает primary span конкретного выражения в теле и secondary call spans от внутреннего к внешнему вызову; независимая ошибка невызванной функции имеет definition primary без chain.

Подробная архитектура инстанцирования, roots и origins зафиксирована в ADR 0007.

### 4.6. Variants, records и match — этап 7B

Этап 7B добавляет nominal named record/variant types и статический `match`. Подготовительный scaffold и production-реализация завершены: syntax, sema, pattern analysis, graph-construction evaluator и erased lowering проверены независимыми contract tests.

```linen
use "stdlib/oscillators.ln" as oscillators;

type Operator = {
  frequency: Float,
  index: Float,
  level: Sig,
};

type Wave =
  | Sine
  | Saw
  | Pulse { duty: Float };

type Algorithm =
  | Stack { carrier: Operator, modulator: Operator }
  | Parallel { left: Operator, right: Operator };

let oscillator = (wave: Wave, freq: Sig): Sig =>
  match wave {
    | Sine => oscillators.sine(freq),
    | Saw => oscillators.saw(freq),
    | Pulse { duty } => oscillators.sine(freq * duty),
  };
```

Пример показывает только graph-construction semantics: он не добавляет `pulse` builtin, не задаёт PM numeric model и не является FM-01/FM-02 acceptance.

#### Грамматика и spans

```ebnf
program          = { let_decl | function_decl | type_decl }, render_decl ;
module_top_decl  = [ "export" ], (let_decl | function_decl | type_decl) ;
type_decl        = "type", type_name, "=", type_body, ";" ;
type_body        = record_body | variant_body ;
record_body      = "{", [ field_decl, { ",", field_decl }, [ "," ] ], "}" ;
variant_body     = "|", variant_decl, { "|", variant_decl } ;
variant_decl     = constructor_name, [ record_body ] ;
field_decl       = identifier, ":", type_ref ;
type_ref         = "Float" | "Sig" | "Stereo" | named_path ;
named_path       = identifier, [ ".", identifier ] ;

primary_expr     = number
                 | named_path
                 | constructor_expr
                 | match_expr
                 | "(", expr, ")"
                 | block_expr ;
constructor_expr = named_path, "{",
                   [ field_value, { ",", field_value }, [ "," ] ], "}" ;
field_value      = identifier, ":", expr ;
match_expr       = "match", expr, "{", { match_arm }, "}" ;
match_arm        = "|", pattern, "=>", expr, [ "," ] ;
pattern          = "_"
                 | binding_identifier
                 | named_path, [ record_pattern_body ] ;
record_pattern_body
                 = "{", [ field_pattern, { ",", field_pattern }, [ "," ] ], "}" ;
field_pattern    = identifier, [ ":", pattern ] ;
```

- `type` и `match` получают grammar на обычном single-file и module paths. `export type` разрешён только на top level; local type declarations отсутствуют. Imports по-прежнему предшествуют всем declarations, а `render`/`out` rules не меняются.
- Одиночный `|` является отдельным token наряду с `|>`. Вне variant declaration и match arm parser отклоняет его как `E1100`; прежний lexer `E1000` для этого символа сознательно заменён новым token contract.
- `type_name` и `constructor_name` обязаны начинаться с ASCII `A`–`Z` и затем следовать обычному identifier grammar. Нарушение — `E1100` на имени. `Float`/`Sig` остаются keywords; имя `Stereo` нельзя назначить пользовательскому типу, такое declaration получает `E2000` без source secondary и с note о builtin type.
- `binding_identifier` начинается с ASCII `a`–`z` либо `_`; одиночный `_` — wildcard и ничего не связывает. Это различает unit constructor и binding без heuristic по уже resolved значению. Неизвестный PascalCase constructor в expression/pattern получает `E2001`, а не превращается в binding. Обычные `let`/parameter names не получают нового capitalization restriction.
- Named path содержит не более одной точки. В type position это локальный type либо `alias.Type`. В value/pattern position — локальный constructor либо `alias.Constructor`; `Type.Variant` qualification не добавляется. Record field access использует тот же `record.field` token form и разрешается sema по resolved namespace/value kind.
- Field access разрешён только для одного имени `record.field`. Arbitrary postfix access, `a.b.c`, `make().field` и field access через module value без промежуточного binding (`alias.config.field`) не входят в 7B. Вложенные значения можно извлекать nested patterns либо последовательными local bindings. Import alias имеет приоритет над одноимённым local value при разрешении `alias.member`, сохраняя module compatibility.
- Record type и variant payload используют один field grammar. Unit variants не имеют braces; record-payload variants используют `Constructor { ... }`. Tuple variants, positional fields, anonymous record types, type aliases, record update syntax и construction shorthand не добавляются.
- Empty record/payload `{}` допустим. Variant type обязан содержать хотя бы один constructor. Empty `match` допустим синтаксически и получает semantic non-exhaustive diagnostic, поскольку все разрешённые named types имеют хотя бы одно значение.
- Construction обязан содержать каждое поле ровно один раз, в любом порядке; shorthand `{ field }` в construction отсутствует. Constructor patterns также содержат каждое поле ровно один раз. Pattern shorthand `{ duty }` эквивалентен `{ duty: duty }`; имя shorthand обязано быть допустимым binding identifier. Rest pattern `..`, literal/or/guard patterns отсутствуют.
- Full type declaration span начинается `type` и включает `;`; `export` входит только в enclosing module declaration span. Variant span начинается constructor name и включает payload braces, но не ведущий `|`. Field declaration span включает имя, `:` и type. Constructor expression/pattern span включает path и braces. Match expression span идёт от `match` до `}`; arm span — от `|` до конца body, исключая optional comma. Pattern shorthand сохраняет одинаковый span имени поля и созданного binding.
- Constructor expression, непосредственно используемый как `match` scrutinee, заключается в parentheses. Это устраняет ambiguity между его braces и braces match. Parser находится в match-scrutinee context и не принимает там bare constructor expression.

#### Types, declarations и modules

- Records и variants nominal: совпадение field names/types не делает два record types равными. `TypeId` идентифицирует named type, `VariantId` — constructor, `FieldId` — resolved field. IDs compilation-wide, zero-based и детерминированы; они не заменяют `SourceId`, `ModuleId`, `BindingId` или `FunctionId`.
- `Type` расширяется `Record(TypeId)`/`Variant(TypeId)`. Type annotations, local inference, function parameters/results и `let` поддерживают named types. Generics, type parameters, recursive/self/forward type references и local type declarations не добавляются. Named type становится видимым только после успешной проверки полного declaration.
- Type name и все variant constructors входят в тот же top-level declaration namespace, что imports, values и functions. Duplicate type/constructor/value/function/alias — `E2000` с primary второго имени и secondary первого. Одинаковые имена в разных modules не конфликтуют. Field names имеют namespace конкретного record/payload; одинаковые fields разных types разрешены, duplicate field — `E2305`.
- `export type` экспортирует type и все его constructors как единое целое; selective constructor export отсутствует. `alias.Type` допустим в annotations, `alias.Constructor` — в values/patterns. Private type/constructor access использует `E2203` с primary qualified path и secondary private declaration.
- Named types в exported value/function signatures обязаны быть exported независимо от того, попали ли они туда через annotation либо inference. Поля exported record/variant также обязаны ссылаться только на exported named types. Нарушение — `E2203`: primary — type annotation либо inferred value expression, secondary — private type name. Primitive `Float`/`Sig`/`Stereo` не требуют export.
- Semantic order остаётся dependency post-order DFS; внутри module declarations и variant/field IDs назначаются в source order. Type-only import/reference/constructor не инстанцирует module и не создаёт roots/state. Обращение к exported value, содержащему structured value, сохраняет first-use module instantiation 7A.
- Structured values могут содержать `Float`, `Sig`, `Stereo` и ранее объявленные named records/variants. Это не создаёт runtime ADT: container и variant tag существуют только во frontend/graph construction, а primitive signal fields остаются обычными typed DAG values.

#### Expressions и typing

- Unit constructor в value position является значением своего variant type. `Record { ... }` создаёт named record; `Variant { ... }` — record-payload variant. Constructor resolution предшествует field validation и вычислению values.
- После resolution fields проверяются в source order: unknown field — `E2303`, второй экземпляр — `E2305`; затем missing fields сообщаются одной `E2304` в declaration order. Только после shape checks field values типизируются слева направо. Каждый value вычисляется ровно один раз, включая неиспользуемые впоследствии fields.
- Field values получают declared field types; существующий explicit `Float → Sig` lift применяется. `record.field` допустим только для named record, не для variant без предварительного pattern match. Unknown field — `E2303`; receiver другого типа — `E2100`. Projection сохраняет sharing и не вычисляет receiver повторно.
- `match` scrutinee обязан иметь named record/variant type. `Float`/`Sig`/`Stereo` scrutinee отклоняется `E2100`; runtime signal никогда не становится условием выбора constructor. Scrutinee вычисляется один раз до выбора arm.
- Constructor pattern обязан относиться к типу scrutinee; mismatch — `E2100` на pattern. Pattern fields проходят те же unknown/duplicate/missing checks. Каждый arm имеет дочерний scope; pattern bindings получают новые compilation-wide `BindingId`, могут shadow outer values и не создают новых runtime values. Duplicate binding внутри одного pattern — `E2000`.
- Wildcard и binding покрывают любой значение разрешённого scrutinee type. Record constructor является единственным constructor своего nominal record type и поэтому покрывает все records при покрытых payload fields. Variant coverage учитывает вложенные record/variant patterns рекурсивно.
- Все arms, включая semantically unreachable и невыбранные при конкретном graph construction, проходят type checking. Их result types обязаны совпадать, кроме существующего numeric promotion: комбинация `Float`/`Sig` даёт `Sig`, и каждый `Float` arm получает явный lift. `Stereo` и named types не смешиваются с другими types. Result mismatch — `E2100` на несовместимом arm body с secondary на первый arm body.
- После pattern typing проверяется unreachable в arm source order, затем exhaustiveness. `E2302` имеет primary полного unreachable pattern. `E2301` имеет primary полного match expression и note с минимум одним uncovered constructor path; variant names приводятся в declaration order. Empty match на любом разрешённом scrutinee получает `E2301`. Эти diagnostics не содержат `sample_index`.

#### Graph-construction evaluation

- Variant tag обязан быть известен при конкретном инстанцировании graph. `match` над parameter в uncalled function типизируется без выбора arm; при каждом concrete call tag определяется из фактического structured argument. Отсутствие runtime representation tag является обязательным инвариантом, а не optimization option.
- В IR lower только выбранный arm. Невыбранные arms не создают IR nodes, evaluation roots, state или runtime errors. Все source-independent semantic/type errors всё равно обнаруживаются при checking; argument-dependent checks относятся только к фактически конкретизированным calls/arms.
- Record/variant construction и field projection сами не создают IR nodes. Lowering представляет structured value как дерево primitive `NodeId` leaves с resolved `FieldId`/`VariantId`; один identifier reference возвращает сохранённое дерево без повторного инстанцирования.
- На каждой существующей eager-границе top-level/local binding и user-call argument roots содержат все primitive leaves structured value в source evaluation order, рекурсивно depth-first. Unit/empty structured value не добавляет root. Для обычного `Float`/`Sig`/`Stereo` прежний root не меняется.
- Match scrutinee и field-access receiver являются дополнительными eager-границами: все их primitive leaves получают roots до selected arm/projection, чтобы unused fields не исчезали из runtime error semantics. Pattern bindings не добавляют roots. Повторная ссылка на уже shared leaves MAY создавать duplicate roots по аналогии с существующими eager argument roots, но не дублирует nodes/state.
- Во время generic function checking с неизвестным structured parameter проверяются все потенциально достижимые arms; значения `DependsOnParameters` не являются ошибкой. При concrete evaluation обходится только selected arm. `FunctionLimits` продолжает ограничивать expanded expression visits, включая structured expressions и потенциально достижимые arms при generic checking.
- При частично известном structured значении сопоставление pattern с фактическим значением имеет три результата: `Match`, доказанный `Mismatch` либо `Unknown` из-за неизвестного вложенного поля. При argument-dependent evaluation тело пропускается только для доказанного `Mismatch`; `Match` и `Unknown` остаются потенциально достижимыми и проверяются в source order. Известные constructor/field constraints сохраняются при каждом сопоставлении, включая binding arms. Если любая более ранняя arm остаётся `Unknown`, последующий `Match` не выбирается как единственный результат. Arm-local values/bindings изолированы, а общий function expansion budget не сбрасывается между arms. Source-independent checks всех arms при definition этим правилом не ослабляются.
- Новых IR/bytecode/VM operations для records, variants, tags, field access или `match` нет. Existing verifiers обязаны принимать получившийся primitive DAG; все nodes остаются достижимыми из roots, origins и inner-to-outer call chains сохраняются.

Core 0.1.0 MUST содержать compile-time reference fixture, где record описывает operator/parameter configuration, variant выбирает минимум две FM topologies и `match` строит static graph. Обязательный 7B fixture использует ordinary `Operator`/`Algorithm` declarations и различает `Stack`/`Parallel` routing через существующие oscillators/arithmetic. Он проверяет только static structured construction, не утверждает PM semantics и не заменяет будущие FM-01/FM-02. Одинаковый variant/config даёт тот же verified graph semantics, а runtime signals не меняют topology. Специальные compiler types или keywords `FmOperator`/`FmAlgorithm` не добавляются.

Динамические sound changes используют signal values и отдельные runtime primitives. Если появится `select(condition, a, b)`, обе ветки существуют в графе и имеют заранее определённое состояние; его сигнатура требует отдельного контракта. Generics добавляются только по отдельному минимальному контракту. Подробная архитектура erasure, pattern matrix analysis и budgets зафиксирована в ADR 0023.

### 4.7. Реактивность

Реактивность linen означает, что значение параметра может меняться во времени:

```linen
use "stdlib/filters.ln" as filters;
use "stdlib/oscillators.ln" as oscillators;

let cutoff = oscillators.sine(0.25) * 900 + 1400;
let out = oscillators.saw(110) |> filters.one_pole_lowpass(cutoff);
render 4s;
```

Никаких `subscribe`, observers и ручных callbacks нет. Компилятор строит граф один раз, после чего значения передаются между узлами.

Ограничения:

- топология не меняется от значения сигнала;
- размер блока не влияет на результат по семантике;
- control rate — внутренняя оптимизация, а не отдельная пользовательская модель выполнения;
- изменение топологии допускается только в явно определённых механизмах будущих этапов: создание/завершение voice, переключение инструмента, hot reload;
- hot reload является функцией runtime и не входит в чистую семантику выражений.

Концептуально `Signal<T>` похож на функцию `Time → T`, но физически представляется узлами и буферами. Пользователь не может извлечь произвольное значение `T` из `Signal<T>` без явно определённой операции.

Обобщённый `flatMap` для сигналов не входит в язык: динамическая смена графа на каждом значении несовместима с предсказуемым DSP-runtime.

### 4.8. Функциональность, состояние и детерминизм

Пользовательские функции строят граф и не выполняют скрытый I/O. DSP-узлы могут иметь внутреннее состояние, но оно принадлежит экземпляру узла и не является разделяемой изменяемой переменной.

Начальное состояние каждого узла определяется его контрактом. Для `sine`:

- phase — `f64`, измеряется в периодах;
- начальная phase = `0`;
- текущее значение выхода: `sin(2π × phase) as f32`;
- после вычисления семпла phase увеличивается на `freq/sample_rate`, где runtime `freq` переводится в `f64`;
- phase приводится к диапазону `[0, 1)` через Euclidean modulo;
- при отрицательной частоте используется корректный modulo, а не отрицательный остаток;
- нулевая частота при исходном состоянии даёт постоянный ноль;
- конечная частота выше Nyquist не является ошибкой: синус дискретизируется по той же формуле и естественным образом даёт aliasing;
- нечисловая частота приводит к `E4001` с primary span frequency expression и zero-based sample index; phase не изменяется на ошибочном семпле;
- каждый вызов имеет независимое состояние; canonical implementation находится в `stdlib/oscillators.ln`, independent native oracle — в `test-support/reference`, а CLI/WAV не задают DSP semantics.

Повторный рендер того же скомпилированного графа после `reset()` обязан начинаться с исходного состояния. Случайные узлы будущих этапов должны иметь явный seed или получать его из явного `RenderConfig`. Скрытый системный random запрещён. Подробный state transition зафиксирован в ADR 0006.

Циклы разрешены только через узлы с задержкой. Конструкция вида `let x = x + 1` невозможна из-за отсутствия forward reference. На этапе 6 `feedback` содержит обязательную односемпловую задержку и явное начальное состояние по §4.8.6 и ADR 0008.

Исторические разделы 4.8.1–4.8.5 фиксируют native implementation и внешние contracts соответствующих этапов. Упоминания algorithm-specific descriptors, dedicated IR/bytecode ops и фиксированных native register/state counts относятся к implementation до 7G.6. Текущие canonical algorithms находятся в явно импортируемых source modules по §5.20; их numeric formulas, state transitions, diagnostics и reset contracts сохраняются через общие Kernel primitives.

### 4.8.1. Базовые осцилляторы и arithmetic builtins — этап 5

Этап 5 добавляет descriptors и builtins:

```text
phasor(freq: Sig): Sig
saw(freq: Sig): Sig
square(freq: Sig): Sig
triangle(freq: Sig): Sig
gain(input: Sig, amount: Sig): Sig
mix(a: Sig, b: Sig, balance: Sig): Sig
```

`Float` аргументы автоматически поднимаются в `Sig` по §4.4. Каждый frequency-based осциллятор хранит независимую phase `f64` в периодах с начальным значением `0.0`. На каждом frame сначала проверяется конечность runtime frequency, затем вычисляется output из текущей phase, после чего phase обновляется:

```text
phase = (phase + f64(freq) / sample_rate).rem_euclid(1.0)
```

Формулы новых осцилляторов до преобразования результата в `f32`:

| Builtin | Формула текущего output | Начальный output |
|---|---|---:|
| `phasor` | `phase` | `0` |
| `saw` | `2 × phase − 1` | `-1` |
| `square` | `+1`, если `phase < 0.5`; иначе `−1` | `+1` |
| `triangle` | `4 × phase − 1`, если `phase < 0.5`; иначе `3 − 4 × phase` | `-1` |

- `saw` — rising naive saw; `triangle` начинается с `-1`, поднимается до `+1` на phase `0.5` и затем опускается.
- Нулевая частота повторяет начальное значение; отрицательная частота использует Euclidean modulo; конечная частота выше Nyquist не отклоняется.
- Эти узлы намеренно не band-limited и дают естественный aliasing. PolyBLEP или другой anti-aliasing не заменяет их скрыто и требует отдельного подэтапа/контракта.
- Нечисловая frequency возвращает `E4001` с primary frequency expression, zero-based frame index и call origins; phase ошибочного узла не меняется.
- Каждый вызов и каждое function-body инстанцирование получают fresh state; shared bindings сохраняют один узел. `reset()` возвращает phase к нулю.
- Phase узлы используют один audio register, один state slot и одну `f64` phase; capability — `CoreAudio`. Подробности и oracles — ADR 0013.

`gain` и `mix` являются descriptor-driven graph-construction sugar:

```text
gain(input, amount)       = input × amount
mix(a, b, balance)        = a × (1 − balance) + b × balance
```

`balance` не clamp’ится: `0` выбирает `a`, `1` выбирает `b`, остальные конечные значения интерполируют или экстраполируют по указанной формуле. Dynamic operations сохраняют IEEE 754; нечисловой результат обнаруживается на output. Аргументы lower’ятся слева направо ровно один раз. Повторное использование `balance` в формуле обозначает sharing его `NodeId`, а не повторное инстанцирование. Synthetic arithmetic nodes получают полный call span и текущий origin chain; отдельных runtime instructions/state у sugar нет.

### 4.8.2. `Stereo`, `stereo` и `pan` — этап 5

Грамматика type annotations этапа 5 расширяется:

```ebnf
type_name = "Float" | "Sig" | "Stereo" ;
```

Добавляются builtins:

```text
stereo(left: Sig, right: Sig): Stereo
pan(input: Sig, position: Sig): Stereo
```

`Stereo` распознаётся контекстно только в type annotation и не становится новым reserved word: одноимённый identifier вне аннотации сохраняет прежнее поведение. `Stereo` — мономорфное значение ровно из двух `Sig` каналов. Оно допускается в bindings, function parameters/results и annotations по общим resolved-ID/sharing правилам. `out` принимает `Sig` или `Stereo`; явная аннотация `out` обязана соответствовать значению. `Float` выражение по-прежнему может подняться только в mono `Sig`. Неявные `Sig → Stereo`, `Float → Stereo`, `Stereo → Sig`, автоматическое дублирование mono и downmix запрещены. Arithmetic/unary operators над `Stereo` отсутствуют; `gain` и `mix` принимают только `Sig`.

`stereo` вычисляет left, затем right ровно один раз. Оба канала сохраняют независимые values и origins. Stereo binding/function values участвуют в eager roots и sharing так же, как mono values.

`pan` использует equal-power law:

```text
p = clamp(position, -1, +1)
angle = (p + 1) × π / 4
left  = input × cos(angle)
right = input × sin(angle)
```

Center даёт `sqrt(1/2)` на канал; position вне диапазона clamp’ится. Нечисловая position возвращает `E4001` с primary position expression, frame index и call origins. Нечисловой input распространяется по IEEE и обнаруживается на output. `pan` stateless и требует два audio registers.

Typed AST/IR получают `Stereo` type, IR — `Stereo`/`Pan` ops. Codegen использует явную пару audio registers, а bytecode — `OutputLayout::{Mono,Stereo}` и финальную mono/stereo output instruction. Обычные instructions не записывают dedicated output registers; verifiers проверяют оба канала, инициализацию и layout. Stereo ops получают `RuntimeCapability::Multichannel`; generic multichannel не добавляется. Подробная архитектура — ADR 0014.

VM output interleaved:

```text
mono:   M0, M1, M2, ...
stereo: L0, R0, L1, R1, ...
```

`block_size` — maximum frames на render call независимо от channel count. Для stereo длина output slice обязана быть чётной и не превышать `block_size × 2`; нарушение — typed VM error до dispatch. Пустой slice остаётся no-op. `sample_index`, runtime diagnostic index и `RenderReport.samples` считают frames; в mono это прежнее число samples. Output channels проверяются left перед right на каждом frame. Все buffers/scratch preallocated, debug stripping не меняет channels или samples.

### 4.8.3. Детерминированный `noise` — этап 5

```text
noise(seed: Float): Sig
```

Seed вычисляется при graph construction и обязан быть конечным целым в `0..=9_007_199_254_740_991` (`2^53−1`), после чего точно представляется как `u64`. Finite fractional, отрицательный и out-of-range seed — `E2107`; `-0` эквивалентен `0`. `E2104`/`E2105` сохраняют приоритет для ошибок compile-time expression. Parameter-dependent seed проверяется при каждой function конкретизации: primary остаётся seed expression в определении, call spans добавляются inner-to-outer. Известные seeds проверяются и в невызванных функциях.

`RandomStreamId` равен явному seed и не зависит от `NodeId`, `SourceId`, `BindingId`, function/call index, instruction index, memory address, inlining, optimization или debug info. Равные seeds намеренно дают одинаковые последовательности; каждый noise node имеет независимое state и fresh per-call экземпляр. `reset()` восстанавливает исходный stream.

Алгоритм — SplitMix64 с wrapping unsigned `u64` arithmetic:

```text
state = seed
next_sample:
    state = state + 0x9E3779B97F4A7C15
    z = state
    z = (z XOR (z >> 30)) × 0xBF58476D1CE4E5B9
    z = (z XOR (z >> 27)) × 0x94D049BB133111EB
    z = z XOR (z >> 31)
    value = float32(z >> 40) / 8388608.0 − 1.0
    return value
```

Используются верхние 24 бита результата; output находится в `[-1, 1)`. Один transition выполняется на frame независимо от block/channel layout. IR хранит checked constant seed input и `RandomStreamId`; verifier проверяет их согласованность, а bytecode сохраняет stream ID. Noise требует один audio register, один state slot и state для initial/current `u64`; capability — `CoreAudio`. Системный random и скрытый seed в `RenderConfig` запрещены. Точный контракт и vectors — ADR 0015.

### 4.8.4. Явные PolyBLEP-осцилляторы — корректирующий подэтап 5D

Подэтап 5D добавляет два algorithm-specific builtins:

```text
saw_polyblep(freq: Sig): Sig
square_polyblep(freq: Sig): Sig
```

Они не заменяют naive `saw`/`square`, не меняют `sine`/`phasor`/`triangle` и не управляются глобальным `RenderConfig` или общим algorithm selector. Название называет конкретный алгоритм и не обещает идеальный band-limit. Другие anti-aliasing algorithms требуют отдельной спецификации и ADR. Будущая явно импортируемая stdlib может предоставлять обёртки и композиции; modules/imports/stdlib в 5D не реализуются. Новый низкоуровневый builtin допускается только после отдельного обоснования, почему алгоритм нельзя разумно выразить существующим языком и почему ему нужны собственные VM state/codegen/performance.

Оба узла хранят независимую phase `f64` в периодах с начальным значением `0.0`. Frequency проверяется до output/update; NaN/Inf дают существующую `E4001` с primary frequency expression, zero-based frame index и call origins, не меняя phase. Для конечной frequency все промежуточные вычисления коррекции используют `f64`:

```text
phase_step = f64(freq) / sample_rate
dt = abs(phase_step)
t = phase                              # [0, 1)

if dt == 0 or dt > 0.5:
    B(t, dt) = 0
else if t < dt:
    x = t / dt
    B(t, dt) = 2*x - x*x - 1
else if t > 1 - dt:
    x = (t - 1) / dt
    B(t, dt) = x*x + 2*x + 1
else:
    B(t, dt) = 0
```

Сравнения `t < dt` и `t > 1 - dt` строгие. `dt == 0.5` использует PolyBLEP; `dt == 0` и `dt > 0.5` явно отключают коррекцию и используют naive waveform на текущей phase без runtime-ошибки. Это предотвращает перекрытие двухточечных зон коррекции выше Nyquist и не является скрытым fallback.

Формулы output до одного преобразования результата в `f32`:

```text
saw_naive = 2*t - 1
saw_polyblep = saw_naive - B(t, dt)

square_naive = +1, если t < 0.5; иначе -1
square_shifted = t + 0.5, если t < 0.5; иначе t - 0.5
square_polyblep = square_naive + B(t, dt) - B(square_shifted, dt)
```

Shifted phase использует именно ветвь, а не `(t + 0.5).rem_euclid(1.0)`: при `t` чуть ниже `0.5` сумма в `f64` может округлиться до `1.0`; в этом случае применяется правая ветвь `B(1.0, dt)`, без преждевременного перехода к нулю и противоположной поправки.

После вычисления output phase обновляется signed величиной независимо от коррекции:

```text
phase = (phase + phase_step).rem_euclid(1.0)
```

Отрицательная frequency меняет направление phase update, но ширина коррекции использует `abs(phase_step)`. Нулевая frequency повторяет naive waveform текущей phase; в исходном состоянии это `-1` для saw и `+1` для square. Первый sample с ненулевой `abs(freq) <= sample_rate/2` равен `0` для обоих новых узлов. Exactly-Nyquist использует PolyBLEP, above-Nyquist output совпадает с соответствующим naive waveform на той же phase.

Каждый вызов получает fresh state по общим function rules, shared binding сохраняет один узел, `reset()` возвращает phase к нулю. Каждый узел требует один audio register, один state slot и одну `f64` phase; capability — `CoreAudio`. Дополнительные tables, buffers, delay, latency и steady-state allocations отсутствуют. Origin узла — frequency expression с inner-to-outer call chain. Точная архитектура, граница будущей stdlib и spectral acceptance — ADR 0016.

### 4.8.5. One-pole и RBJ lowpass — этап 6

Этап 6 добавляет builtins:

```text
one_pole_lowpass(input: Sig, cutoff: Sig): Sig
biquad_lowpass(input: Sig, cutoff: Sig, q: Sig): Sig
```

`Float` аргументы автоматически поднимаются в `Sig`. Каждый вызов и каждое function-body инстанцирование получают свежую историю; shared binding сохраняет один узел. Input и параметры проверяются на конечность на каждом frame в порядке объявления аргументов: input, затем cutoff, затем q. NaN/Inf возвращают `E4001` с primary span полного builtin call, inner-to-outer call origins и zero-based frame index; состояние не меняется.

Для конечного cutoff используется `nyquist = sample_rate / 2`. При `cutoff <= 0` оба фильтра выдают ноль и очищают историю; при `cutoff >= nyquist` оба выдают input и очищают историю. Difference equations применяются только внутри открытого интервала `(0, nyquist)`. Для biquad конечный Q ограничивается снизу `Q = max(q, f32::EPSILON as f64)` без верхнего clamp.

Внутренние вычисления и история фильтров используют `f64`; input переводится из `f32`, результат преобразуется в `f32` после вычисления. Новые output и все элементы истории проверяются на конечность, включая результат conversion, до одного атомарного state commit. Нечисловой результат даёт ту же `E4001` без изменения старого состояния. `reset()` очищает историю. Каждый узел требует один audio register, один state slot и capability `CoreAudio`; logical state — одна `f64` у one-pole и четыре `f64` у biquad.

One-pole начинается с `y_prev = 0` и внутри рабочего диапазона использует:

```text
a = 1 − exp(−2π × cutoff / sample_rate)
y = y_prev + a × (x − y_prev)
y_prev = y
```

Для impulse `x = [1, 0, 0, ...]` внутри диапазона независимый expected — `y[n] = a × (1 − a)^n`.

Biquad использует прямую RBJ lowpass form с начальным `x1 = x2 = y1 = y2 = 0`:

```text
w0 = 2π × cutoff / sample_rate
alpha = sin(w0) / (2 × Q)
cos_w0 = cos(w0)

b0 = ((1 − cos_w0) / 2) / (1 + alpha)
b1 = (1 − cos_w0) / (1 + alpha)
b2 = b0
a1 = (−2 × cos_w0) / (1 + alpha)
a2 = (1 − alpha) / (1 + alpha)

y = b0 × x + b1 × x1 + b2 × x2 − a1 × y1 − a2 × y2
x2 = x1
x1 = x
y2 = y1
y1 = y
```

Coefficient normalization выполняется именно через общий `a0 = 1 + alpha`; все промежуточные values — `f64`. Coefficient smoothing, highpass/bandpass и другие filters не добавляются. Origin обоих runtime nodes — полный builtin call. Подробная архитектура и проверки — ADR 0017.

### 4.8.6. Статический delay и feedback — этап 6

#### Delay

```text
delay(input: Sig, seconds: Float): Sig
```

`seconds` известен при graph construction и выражается в секундах; суффиксы `s`/`ms` вне `render` не добавляются. Общие `E2104`/`E2105` сохраняют приоритет для compile-time arithmetic и нечисловых значений. Конечное seconds обязано быть строго положительным. Frame count вычисляется как `round(seconds × sample_rate)` с половинами от нуля; ноль, отрицательное значение, `-0` и округление в ноль дают новую `E2108` с primary seconds expression и активной inner-to-outer call chain. Mathematical frame count обязан помещаться в `usize`, иначе возвращается `E4002` с тем же origin. `check` использует 48 000 Hz, compile/run — выбранный sample rate. Parameter-dependent seconds проверяются при каждой function конкретизации; известные values проверяются и в невызванных функциях.

Delay владеет ring buffer ровно из `frames` нулевых `f32` и zero-based write cursor. На каждом frame сначала проверяется input. NaN/Inf возвращают `E4001` с primary полного delay call, call origins и absolute frame index без изменения buffer/cursor. Для конечного input:

```text
output = buffer[cursor]
buffer[cursor] = input
cursor = (cursor + 1) mod frames
```

Следовательно `y[n] = 0` при `n < frames`, затем `y[n] = x[n − frames]`; минимальная задержка — один frame. `reset()` заполняет buffer нулями и возвращает cursor к нулю без allocations. Каждый delay получает один audio register, один state slot, fixed cursor state и call-specific `delay_buffer_frames`; capability — `Delay`.

`RenderConfig` и `VmConfig` содержат `max_delay_buffer_bytes: usize = 67_108_864` (64 MiB). Budget ограничивает сумму checked `frames × size_of::<f32>()` всех delay lines и не включает Rust enum/Vec overhead. Ноль разрешён и запрещает любой delay. Превышение при compile/run — `E4004` с primary seconds expression первого delay, который превышает оставшийся budget в canonical lowering order, и call chain. `check` этот protective budget не применяет. VM creation повторно проверяет budget ручного/повреждённого bytecode до выделения delay buffers и возвращает typed creation error. Frames не clamp’ятся, нового CLI flag нет.

#### Feedback

Грамматика primary expression расширяется:

```ebnf
feedback_expr = "feedback", "(", identifier, ",", expr, ")", block_expr ;
primary_expr  = number | identifier | "(", expr, ")" | block_expr | feedback_expr ;
```

Пример:

```linen
let out = feedback(previous, 0) {
  input + previous * 0.5
};
```

Initial обязан иметь тип `Float` и проходит общие checked `f64` и checked `f32` conversion правила с `E2104`/`E2105`; Sig initial запрещён. Body ожидает `Sig`, поэтому Float body автоматически поднимается. Self-name имеет тип `Sig`, получает собственный `BindingId` и виден только в body; оно невидимо в initial и снаружи. Binder и locals непосредственно body образуют один scope, duplicate запрещён, shadowing внешнего имени и вложенные blocks следуют общим правилам. Feedback остаётся expression и не является function/higher-order call.

Feedback содержит обязательную задержку ровно один frame. Для initial `i` и body `f(previous)`:

```text
state = i before first frame

previous = state
current = f(previous)
state = current
output = current
```

Таким образом `previous[0] = initial`, а `previous[n] = current[n − 1]` при `n > 0`. Отдельный `delay` для безопасности не обязателен и нужен только для более длинной истории. Мгновенный self-cycle отсутствует по построению; неиспользованный self-name не меняет protocol.

IR получает paired `FeedbackRead`/`FeedbackWrite`, codegen — две instructions с общим `StateId`. Read создаётся до body и не зависит от текущего body; write ссылается на state identity и вычисленный body, возвращает current и сохраняет обычный canonical evaluation order. Verifier требует ровно один read и один write в правильном порядке для каждого feedback state; прежнее правило строго предшествующих inputs отклоняет повреждённые мгновенные циклы.

Initial сохраняется как `f32`. Нечисловой current при write возвращает `E4001` с primary итогового body expression, call origins и absolute frame index; state не меняется. Read origin — полный feedback expression. Каждый feedback expression и каждое function инстанцирование получают fresh state, shared binding сохраняет одну pair, `reset()` восстанавливает initial. Пара требует один state slot и один `f32`; capability — `Delay`, дополнительные buffers и steady-state allocations отсутствуют. Подробная архитектура — ADR 0008.

### 4.8.7. Typed numeric DSP primitives — этап 7G

Этап 7G расширяет execution kernel общими primitives, необходимыми для максимальной source DSP migration по ADR 0030. Это специфицированный, но ещё не реализованный контракт. Прежние `Float`, `Sig`, `Stereo`, native builtins и их formulas сохраняются на dual phase.

#### Типы и conversions

```text
Float   graph-construction finite f64
Sig     per-frame f32
Sig64   per-frame f64
U64     per-frame unsigned 64-bit word
Bool    per-frame predicate
Stereo  ровно два Sig channels
```

`Sig64`, `U64` и `Bool` контекстно распознаются в type annotations и не резервируются как keywords. Они допускаются в bindings, functions и structured fields с обычными resolved IDs, sharing и fresh-state rules. `out` принимает только `Sig`/`Stereo`; wide/word/bool output отклоняется `E2100` до lowering. `Bool` не может быть feedback state в 7G.

Implicit conversions ограничиваются `Float → Sig` по прежним checked правилам и exact finite `Float → Sig64`. `Float → U64` отсутствует. `Sig ↔ Sig64`, любые conversions с `U64`/`Bool` и смешанная numeric arithmetic требуют явных operations; неявное narrowing запрещено. Typed AST/IR получают отдельные conversion nodes с исходными spans.

Kernel primitives имеют width-specific names:

```text
wide(input: Sig): Sig64
wide_u64(input: U64): Sig64
narrow(input: Sig64): Sig
narrow_u64(input: U64): Sig
u64(seed: Float): U64
sample_rate(): Sig64
ensure_finite32(input: Sig): Sig
ensure_finite64(input: Sig64): Sig64
```

`wide` выполняет `f32 → f64`, `wide_u64` — явный `u64 → f64` по обычному Rust/IEEE conversion, `narrow` — `f64 → f32`, `narrow_u64` — `u64 → f32` с обычным IEEE/Rust conversion, включая NaN/Inf/overflow там, где они представимы. `wide_u64` всегда возвращает finite value; integers выше `2^53` могут округляться без clamp или скрытой ошибки. Эти conversions не добавляют finite check. `sample_rate()` возвращает validated nonzero `u32` rate как `f64`.

`ensure_finite*` возвращает неизменное finite value; NaN/Inf даёт `E4001` с primary полного check call, inner-to-outer origins и absolute zero-based frame. Отдельная check operation позволяет source algorithm завершить все проверки до state write. `u64` принимает только graph-construction finite integer `0..=2^53−1`; `-0` эквивалентен `0`, ошибка domain — `E2107`, а `E2104`/`E2105` сохраняют приоритет.

#### U64 literals и operators

Hex literal состоит из `0x`/`0X` и 1–16 ASCII hex digits и создаёт exact `U64` constant. Empty/malformed/overflow literal получает `E1001` с primary полного непрерывного literal. Decimal U64 literals, другие bases, underscores и unary numeric interpretation через signed value не добавляются; decimal static seeds используют `u64(Float)`.

`Sig64` поддерживает unary `-`, `+`, `-`, `*`, `/` через IEEE `f64` в исходном порядке. `U64` поддерживает unary `-`, `+`, `-`, `*` modulo `2^64`; division отсутствует. `^` — XOR. `<<`/`>>` — wrapping left/logical-right shift с count `rhs & 63`; shift не вызывает panic или host-dependent behavior.

Comparisons `<`, `<=`, `>`, `>=`, `==`, `!=` над одним типом `Sig`, `Sig64` или `U64` возвращают `Bool`. Float comparisons следуют IEEE, включая false ordered comparisons с NaN, `NaN != NaN` и равенство signed zeros. U64 comparisons точные. Static `Float` comparisons и Bool arithmetic не входят в slice.

```text
select32(condition: Bool, when_true: Sig, when_false: Sig): Sig
select64(condition: Bool, when_true: Sig64, when_false: Sig64): Sig64
select_u64(condition: Bool, when_true: U64, when_false: U64): U64
```

Condition вычисляется первым, branches — слева направо ровно один раз. Обе branches eager: select не пропускает state updates/errors и не меняет topology. `true`/`false` становятся Bool literals. Comparison grammar non-associative; `a < b < c` получает `E1100`. Приоритет от высокого к низкому: существующая additive arithmetic, XOR, shifts, comparisons, pipeline.

Этап 8A дополнительно специфицирует общий checked predicate:

```text
ensure(condition: Bool): Bool
```

`ensure(true)` возвращает `true`; `ensure(false)` возвращает `E4001` с absolute zero-based frame index и primary полного `ensure` call, сохраняя inner-to-outer secondary origins. Condition вычисляется ровно один раз. `ensure` не выполняет скрытую finite/domain-проверку других values и не заменяет `ensure_finite32`/`ensure_finite64`; false condition обозначает failed checked domain и использует существующий код `E4001` без нового diagnostic code.

`Ensure` имеет один predicate result register и не имеет state. Это checked operation, а не pure math: CSE/folding запрещены, а внутри lazy pure region она требует eager fallback по §4.8.8. Typed IR/bytecode/verifiers, reference VM, `FrameKernelIr`, safe interpreter и Cranelift adapter обязаны сохранять condition/result types, полный valid origin, error instruction/frame, poison/reset, resources и zero steady-state allocations. Контракт принят вместе с ADR 0041. Production `Ensure` реализован во всех перечисленных execution paths; `CheckFailed` сохраняет instruction/operation и absolute frame, source diagnostic использует полный `ensure` call. Positive/negative/malformed/optimizer/lazy/backend/realtime/resource tests и debug/release corpus подтверждают реализацию.

#### Math и phase

```text
sin32(input: Sig): Sig
cos32(input: Sig): Sig
min32(a: Sig, b: Sig): Sig
max32(a: Sig, b: Sig): Sig
sin64(input: Sig64): Sig64
cos64(input: Sig64): Sig64
exp64(input: Sig64): Sig64
abs64(input: Sig64): Sig64
min64(a: Sig64, b: Sig64): Sig64
max64(a: Sig64, b: Sig64): Sig64
phase(freq: Sig): Sig64
phase_with_reset(reset: Bool, freq: Sig): Sig64
phase_step(freq: Sig): Sig64
```

Math вызывает соответствующую `f32`/`f64` Rust operation и сохраняет IEEE result без дополнительного finite check или reassociation. `min`/`max` соответствуют `f32::min/max` и `f64::min/max`. Source algorithm обязан сохранять baseline operation order и final conversion.

`phase` владеет общей recurrence, но не waveform:

```text
phase_step = f64(frequency) / f64(validated sample_rate)
output = current f64 phase
next_phase = (phase + phase_step).rem_euclid(1.0)
```

Initial/reset — `0.0`, successful update сохраняет `[0,1)`. Output предшествует update, downstream operations frame видят returned current phase. Frequency проверяется до output/update; NaN/Inf возвращает `E4001` с primary frequency expression, absolute frame и неизменной phase. Negative/zero/high frequency и fresh/shared/reset rules совпадают с прежними oscillators. `phase_step` выполняет ту же checked conversion и division без state. ADR 0024 сохраняет `f64` numeric semantics и отдельный PM gate 8B; PM primitive в 7G не создаётся.

`phase_with_reset` использует одну независимую f64 phase и тот же state/resource contract. Сначала проверяется finite frequency; ошибка оставляет phase unchanged. Затем current равен `0` при `reset=true` либо saved phase при false, current возвращается до update, а next вычисляется той же `(current + f64(freq) / sample_rate).rem_euclid(1.0)` формулой. Reset frame поэтому выводит ноль и выполняет обычный first update. Existing `phase(freq)` сохраняет прежние samples и diagnostics. Общий primitive принят ADR 0054 для trigger APIs и не содержит musical semantics.

#### Typed feedback

```ebnf
feedback_expr = "feedback", "(", identifier, [ ":", feedback_type ],
                ",", expr, ")", block_expr ;
feedback_type = "Sig" | "Sig64" | "U64" ;
```

Отсутствие аннотации сохраняет прежний `Sig` contract. `Sig64` initial — static finite `Float` с exact widening; `U64` initial — exact U64 literal либо checked static `u64(Float)`. Runtime initial запрещён. Binder и body имеют annotated type, initial хранится для reset отдельно от current state. Каждый expression/call получает fresh one-frame state и general eager roots.

`Sig`/`Sig64` write проверяет finite current до commit; ошибка получает body origin и absolute frame без изменения соответствующего state. `U64` write выполняет defined wrapping state transition. Все states preallocated и reset не выделяет память.

Feedback атомарен на один slot и не создаёт неявную транзакцию группы. Multi-state source filter обязан сначала вычислить output/all next histories, проверить их и final `f32` conversion через `ensure_finite*`, затем выполнить writes. Этот порядок проверяется native/source failed-frame comparisons; arbitrary cross-slot transaction primitive не добавляется.

### 4.8.8. Lazy pure regions — corrective 7G.2

`lazy_select32`, `lazy_select64` и `lazy_select_u64` имеют те же типы, что eager `select*`, но вычисляют только выбранную branch. Condition вычисляется первым ровно один раз. Compiler обязан доказать, что каждый node обеих branch regions рекурсивно `Pure` и не имеет eager roots вне selected result; иначе используется обычный eager select с прежним порядком condition → when_true → when_false. Lazy semantics одинакова в `None` и `Baseline` и не зависит от instruction grouping.

Lazy regions допускают constants, lifts, arithmetic/conversions и pure math/compare/select/lazy select. Checked/stateful/mutating operations, `ensure_finite*`, `phase_step`, phase/state/delay/`Pan` запрещены и вызывают eager fallback. Pure NaN/Inf arithmetic и overflow conversion допускаются, поскольку не возвращают diagnostic сами по себе. Nested regions проверяются рекурсивно, external inputs immutable, branch-local temporaries не считаются инициализированными вне selected region, inlining сохраняет sharing/fresh semantics.

IR/bytecode verifier проверяет typed condition/destination/output, initialization, recursive purity, полный valid origin side table и вложенные regions до VM creation. Debug stripping не меняет execution. Optimized/unoptimized samples/PCM совпадают bitwise, diagnostic code/kind/SourceId/primary/secondary spans/label order и первый error frame — точно. Poison/reset, partitions, resources и independent Engines сохраняют общие contracts. Подробности и самостоятельная acceptance matrix — ADR 0035.

`Baseline` сохраняет typed CSE/forwarding/reuse, но не объединяет instructions во `FusedBlock`. Экспериментальный `Instruction::FusedBlock`, transform `fuse_pure_blocks`, fused-specific verifier/reuse branches и nested fused executor удалены в 7G.2: grouping не уменьшал arithmetic/buffer traffic и повторно исполнял каждую nested instruction через общий pure interpreter. `None` остаётся semantic oracle; удаление WIP layout не меняет numeric semantics, eager/lazy source behavior или stable serialized ABI, который по-прежнему отсутствует. ADR 0032 заменён ADR 0035.

### 4.8.9. Atomic flat record feedback — corrective 7G.3

**Статус:** реализовано и принято в corrective 7G.3 по ADR 0038, который заменяет ADR 0033. Parser/sema/Typed AST, typed IR/bytecode, verifiers, VM/resources, source RBJ и independent acceptance работают на текущем HEAD.

Record feedback использует существующий `feedback` syntax с nominal record annotation и terminal `step(output, next)`:

```ebnf
feedback_expr = "feedback", "(", identifier, [ ":", feedback_type ],
                ",", expr, ")", block_expr ;
feedback_type = "Sig" | "Sig64" | "U64" | named_path ;
step_expr     = "step", "(", expr, ",", expr, ")" ;
```

`step_expr` распознаётся контекстно только как непосредственный result block body при record binder. `step` не становится reserved word, builtin или general-purpose function. Scalar feedback сохраняет прежний contract `output == next`; record feedback expression имеет type `Step.output`, а self-name — State type.

Persistent `State` — nonempty flat nominal record с ordered fields `Sig`, `Sig64`, `U64`. `Float`, `Bool`, `Stereo`, nested records/variants в State запрещены. Initial обязан быть constructor того же record со всеми fields и static values: finite `Float` для `Sig`/`Sig64`, exact U64 literal либо checked static `u64(Float)` для `U64`; `Sig` дополнительно проходит checked `f32` conversion. Constructor values вычисляются слева направо. Runtime initial и произвольные record-producing initial expressions не поддерживаются.

Начиная со спецификации 0.26.0 и ADR 0042 `U64` initial дополнительно принимает identifier, который детерминированно разрешается в разрешённое static значение через ранее объявленный binding. Literal и checked `u64(Float)` создают `EvalValue::U64(value)`; runtime expressions создают `EvalValue::runtime()` и отклоняются. Static evaluation не выполняет arbitrary constant folding и не допускает runtime state/host dependencies. Reset и создание state используют фактическое значение identifier. Это additive extension ранее invalid named constants; diagnostics `E2100` сохраняет primary invalid initial expression.

`step` вычисляет output затем next слева направо. Output допускает `Sig`, `Sig64`, `U64`, `Bool`, `Stereo` и nominal records, рекурсивно содержащие такие runtime leaves; несколько values и nested output records сохраняют erased graph-construction representation. `Float`, variants и output без runtime leaves запрещены. Next обязан иметь ровно тот же State type. Все conversions, необходимые public result algorithm, выполняются в output expression до `step`; RBJ передаёт checked `Sig` sample и отдельно сохраняет `f64` output в next history. Downstream conversions после feedback не входят в state transaction. Shape/type violations используют `E2100`, существующие initial diagnostics сохраняются.

На каждом frame group reads возвращают previous fields, output/final conversions и next expressions вычисляются до commit, group writes только материализуют next values в typed registers. Commit сначала проверяет flattened output leaves в source order (`Sig`/`Sig64` finite), затем все next fields в declaration order. Только после успеха второй проход атомарно обновляет весь current State; output не добавляет persistent field и не читается как previous на следующем frame. Nonfinite output/next на commit возвращает `E4001` с primary полного `step` expression и absolute frame; более ранняя checked operation сохраняет собственный первый diagnostic. Любая ошибка оставляет все current fields unchanged и poison VM до reset.

IR получает compilation-local `StateGroupId`, per-field `FeedbackGroupRead`/`FeedbackGroupWrite` и effect-only `FeedbackGroupCommit` с внутренним `Unit` result. Commit содержит ordered write NodeIds и flattened output NodeIds и является graph root. `Unit` не имеет source type, register или output representation. Next expressions вычисляются в source order, writes создаются в declaration order. Bytecode использует typed operands/registers и per-field `StateId`; group operations не участвуют в CSE/folding/lazy pure regions. Audio reuse сохраняет output/next values до commit.

Verifier обязан проверить ordered group/field/state indices, ровно один read/write каждого state field, единственный commit после готовности output/final conversions, полный ordered field set и отсутствие partial/missing/duplicate/out-of-order writes, operations после commit и invalid origins. Fresh per-call/shared binding/two Engines, reset, partitions, debug stripping, checked resources exact/over и zero steady-state allocations являются обязательной приёмкой. Source RBJ сохраняет exact source-first §6.2 operation order: `cutoff <= 0` возвращает ноль, `cutoff >= Nyquist` — текущий input, и обе ветки одновременно очищают next histories. Endpoint tests отдельно доказывают output/next и отсутствие persistent output state.

### 4.9. Единицы измерения

`Hz`, `Seconds`, `Samples` рассматриваются как будущие номинальные типы. Полноценная dimensional analysis в ближайшие этапы не входит. До отдельного ADR пользовательские частоты и время используют `Float`; суффиксы `s` и `ms` разрешены в `render`, включая отсутствие duration-суффиксов у `delay` на этапе 6. Специфицированный для 8C `at(duration, value)` дополнительно принимает duration literal и выполняет checked lowering во absolute frame по §4.11; generic scheduler использует только `U64` positions.

Язык и instrument documentation SHOULD различать:

- absolute frequency в Hz и note frequency;
- dimensionless frequency ratio;
- detune в cents, если появится;
- modulation index в radians;
- operator output level;
- время в samples на execution boundary и seconds на user-facing boundary.

FM explanation MUST NOT называть modulation index просто «громкостью модулятора». Для простой PM pair он управляет распределением spectral energy; audible loudness и brightness являются следствием, а не полным определением.

### 4.10. Phase modulation — этап 8B

**Статус:** реализовано и принято по ADR 0045; source `pm_sine`, stationary pair, modulator envelope и explicit feedback проходят полный functional/backend/resource/performance DoD. Следующий production-этап — 8C. Первый FM reference path MUST использовать явную **phase modulation**, а не неявно смешивать PM и true FM.

Canonical public algorithm — source function с обязательным qualified import:

```text
stdlib/oscillators.ln::pm_sine(
    frequency: Sig,
    index: Sig,
    modulation: Sig
): Sig
```

`frequency` измеряется в Hz, `index` — peak phase deviation в radians, `modulation` — dimensionless waveform sample. Frequency ratio является dimensionless параметром two-operator graph, а не отдельным аргументом primitive: fixture вычисляет modulator frequency как `carrier_frequency * ratio`. Unqualified `pm_sine` builtin, FM-specific keywords/types, source prelude и algorithm-specific Kernel/IR/bytecode/VM operations не добавляются.

Математическая модель:

```text
y[n] = sin(2π × phase[n] + index[n] × modulation[n])

phase[0] = 0 после создания/reset
phase[n + 1] = euclidean_modulo(
    phase[n] + frequency[n] / sample_rate,
    1
)
```

На каждом frame source function обязана сохранить следующий observable порядок:

```text
checked_frequency  = ensure_finite32(frequency)
checked_index      = ensure_finite32(index)
checked_modulation = ensure_finite32(modulation)
current_phase      = phase(checked_frequency)
phase_deviation    = f64(checked_index) * f64(checked_modulation)
angle              = (2.0 * f64::consts::PI) * current_phase + phase_deviation
output             = f32(sin(angle))
```

Все три checks выполняются в порядке signature до stateful `phase`. Общая `phase` повторно проверяет frequency по существующему контракту, возвращает current phase до update и сохраняет invariant `[0,1)` после успешного update. Phase и PM intermediates используют `f64`; `wide` применяется к index/modulation отдельно, а единственный `narrow` выполняется после `sin64`. Промежуточный `f32` phasor, fast-math, reassociation и block-sized phase updates запрещены.

Домен и numeric profile:

- negative, zero и above-Nyquist finite frequency сохраняют существующую oscillator семантику;
- любые finite `f32` index и modulation, включая отрицательные и высокие values, допустимы без clamp или скрытого approximate branch;
- `f64` product двух finite `f32` modulation operands и добавление ограниченного `2π * phase` не переполняют `f64`; finite angle даёт конечный output в `[-1,1]` после одной final conversion;
- `core-portable` и analytic tolerance `abs(actual - expected) <= 2e-5 + 2e-5 * abs(expected)` сохраняются; same-target VM/safe/Cranelift с одинаковым operation order сравниваются bitwise;
- direct sampled PM не является bandlimited oscillator и не обещает отсутствие aliasing или perceptual-quality при high frequency/index. Oversampling, PolyBLEP substitution, sideband/FFT explanation, true linear/exponential/through-zero FM и DX7 compatibility не входят в 8B.

Diagnostics и состояние:

- NaN/Inf любого input возвращают `E4001` с absolute zero-based frame; при нескольких invalid inputs priority — `frequency`, `index`, `modulation`;
- primary — полный соответствующий `ensure_finite32(frequency|index|modulation)` call в `stdlib/oscillators.ln`; inner-to-outer secondary chain включает фактический пользовательский `oscillators.pm_sine(...)` call;
- все checks и их потенциальный первый diagnostic предшествуют `Phase` в verified execution, поэтому ошибочный input не обновляет carrier phase;
- VM poison/reset, partial output и debug-stripping сохраняют общие contracts. Создание instance и `reset()` начинают phase с `0.0`; fresh calls и Engines имеют независимый state, shared binding разделяет один instance;
- базовый note-on/retrigger будущей event/voice модели начинает phases обоих operators с нуля до первого output ноты; free-running/phase-preserving retrigger требует отдельного контракта. В 8B event/voice API и implicit retrigger по Bool gate отсутствуют.

Operator feedback разрешается только как композиция существующего explicit one-sample `feedback`, например previous operator output с коэффициентом добавляется к текущему `modulation`. Initial/reset, finite write и poison rules остаются общими. Отдельный feedback parameter, zero-delay cycle, скрытое дополнительное PM state и DX7 feedback mode не добавляются.

8B обязан проверить stationary two-operator pair с постоянными frequency/ratio/index, pair с index от source ADSR и explicit delayed operator feedback. Expected вычисляется независимой recurrence/непосредственной PM formula, не production operator. Acceptance включает partitions `1/3/64/128/256` и variable blocks, reset/debug stripping, fresh/shared/two Engines, `None`/`Baseline`, reference VM/safe/Cranelift, offline/fake realtime, embedded CLI PCM, exact/over resources и zero steady-state allocations. FM-01/FM-02, event/voice retrigger, probes и polyphony не объявляются реализованными этим этапом.

### 4.11. Время, envelopes, events и voices — цели 8A/8C/8D

Независимо от MIDI и audio host язык обязан иметь детерминированную модель:

- gate on/off и `Attack → Decay → Sustain → Release`;
- события с временем, после lowering привязанным к sample timeline;
- явный порядок одновременных событий;
- поведение retrigger и прерывания attack/decay/release;
- независимость от block partition;
- независимое envelope state для каждого voice;
- reset, восстанавливающий исходное состояние;
- отсутствие allocations в audio steady-state после инициализации заданного voice capacity.

Offline sequencer является обязательным oracle и acceptance path. MIDI не нужен для доказательства этой семантики и переносится после Core 0.1.0. Минимальный realtime host 7E использует ту же execution semantics, но не заменяет offline event oracle; event input не имитируется до фактической реализации 8C.

Полифония в Core 0.1.0 — прежде всего deterministic execution feature, а не заявление production-grade realtime voice count. Контракт 8D обязан определить:

- compile-time или initialization-time voice capacity;
- voice allocation, повторное использование slots и release completion;
- независимые phase/envelope/filter/delay/probe states;
- deterministic voice stealing и порядок событий при нехватке voices;
- voice identity, достаточную для последующей адресации `probe + voice_id`;
- отсутствие роста памяти от числа сыгранных нот;
- reset всего voice pool.

Конкретный voice-stealing algorithm и event tie-order остаются предметом соответствующих ADR. MIDI keyboard и realtime voice management UI не входят в эти этапы.

#### Gate и linear ADSR — этап 8A

**Статус:** реализовано и принято по ADR 0041–0044. Общий `Ensure`, source `adsr`, scalar refactor и named static `U64` initial работают; functional/backend/resource/performance acceptance и полный DoD 8A зелёные. Следующий этап — 8B по отдельной задаче.

Canonical source module — `stdlib/envelopes.ln` с обязательным явным import:

```linen
use "stdlib/envelopes.ln" as envelopes;

let envelope = envelopes.adsr(gate, attack, decay, sustain, release);
```

```text
adsr(gate: Bool, attack: Sig, decay: Sig, sustain: Sig, release: Sig): Sig
```

Gate является per-frame `Bool`, не MIDI/event object. `attack`, `decay` и `release` задаются в секундах, `sustain` — линейным уровнем `[0,1]`. Public parameters имеют `Sig = f32`; после проверки они расширяются в `Sig64 = f64`. Level, start, target, position и duration используют `f64` без промежуточного narrowing. Output один раз проходит `narrow` в `f32` и checked output/state path. Offline event input и tie-order принадлежат 8C, voice creation/capacity — 8D; 8A не создаёт их placeholder APIs.

**Validation и snapshot.** Все numeric parameters проверяются на каждом frame, включая frames, где активный segment использует ранее сохранённое значение:

1. `attack`: finite, `>= 0`, `attack * sample_rate <= 2^53`;
2. `decay`: finite, `>= 0`, `decay * sample_rate <= 2^53`;
3. `sustain`: finite, `>= 0`, `<= 1`;
4. `release`: finite, `>= 0`, `release * sample_rate <= 2^53`.

Проверки выполняются в указанном порядке через `ensure_finite32(parameter)` и общий `ensure(condition)` из §4.8.7. Нарушение возвращает `E4001` с absolute frame и primary соответствующего check expression в `stdlib/envelopes.ln`; secondary содержат активные source calls inner-to-outer. Envelope state не изменяется на ошибочном frame, execution poisoned до `reset()`. Предел `2^53` гарантирует точное представление integer position/duration в `f64` до завершения segment. `-0` допускается как ноль и нормализуется к `+0` при snapshot.

Проверенные значения фиксируются на входе в segment: `attack` — при входе в Attack, `decay` и `sustain` — при входе в Decay, в том числе после мгновенного Attack, `release` — при входе в Release. Sustain хранит target, зафиксированный при входе в Decay, и не читает параметр повторно. Изменение parameter во время активного segment не меняет его recurrence, но invalid новое значение всё равно даёт ошибку благодаря проверке каждый frame.

**Gate.** Initial/reset state — `Idle`, previous gate `false`, level `+0`. Rising edge — `gate && !previous_gate`; falling edge — `!gate && previous_gate`. Rising в любом state начинает Attack с текущего level; удержание high не создаёт retrigger. Falling в активном state начинает Release с текущего level. Release заканчивается на `+0` и переходит в Idle; следующий rising после release начинает новую ноту. Rising во время Release прерывает её без сброса level. Новый Attack/Decay/Release после прерывания занимает полное заданное время от captured current level до target. Previous gate обновляется только после успешного frame. Одновременные note-off/note-on одним Bool не представляются и не получают скрытый tie-order до 8C.

**Position-based segments.** Moving segment хранит captured `start`, `target`, `duration = seconds × sample_rate` и integer `position = 0`. До target level вычисляется заново в точном порядке операций:

```text
level(k) = start + (target - start) * (k / duration)
```

Targets: Attack — `1`, Decay — captured `sustain`, Release — `+0`. Repeated `level += rate` для изменения observable level не используется, поэтому cumulative addition rounding не сдвигает boundary.

На каждом frame сначала обрабатываются gate edge и вход в segment. `seconds == 0` или `start == target` мгновенно завершает moving segment: Attack переходит в Decay, Decay — в Sustain, Release — в Idle. Мгновенные переходы образуют конечный cascade `Attack → Decay → Sustain` либо `* → Release → Idle` и выполняются до output. Sustain/Idle не имеют timed transition.

После instantaneous transitions output равен текущему level. Для активного moving segment затем вычисляется `next_position = position + 1`:

- при `next_position >= duration` next level равен target, position/duration подготавливаются к входу в следующий segment на следующем frame;
- иначе next level вычисляется по формуле с `next_position`, segment продолжается.

При `duration > 0` и `start != target` начальный level наблюдается на entry frame, а target — через `N = ceil(duration)` frames. Следующий segment входит на boundary frame; если он мгновенный, его target может определить output того же frame. Например, при 8192 Hz, gate high на frames `0..1023`, `attack = 0.03125`, `decay = 0.0625`, `sustain = 0.5`, `release = 0.03125`:

```text
0      Attack 0
1      1/256
256    Decay 1
512    0.75
768    Sustain 0.5
1024   Release 0.5
1280   Idle 0
4096   следующий rising: Attack 0
```

**State/execution.** ADSR реализуется source algorithm поверх одного fresh record-feedback group на вызов и общих `U64`/`Sig64` operations. Algorithm-specific native ADSR builtin, runtime record ADT, host callback, graph rebuild и per-sample source function call запрещены. Shared binding сохраняет group, separate calls и Engines получают независимый state. Все parameter checks завершаются до group commit; output/final conversion и next floating fields проверяются до atomic commit, failed frame оставляет весь envelope state unchanged. Reset восстанавливает initial state без allocations.

Block partitions, `None`/`Baseline`, debug stripping, offline/fake realtime и supported Cranelift execution сохраняют samples/PCM, первый diagnostic и checked resources. `Ensure` получает полный descriptor/IR/bytecode/verifier/VM/`FrameKernelIr`/backend contract по §4.8.7 и ADR 0041. Steady-state `render_into`, reset и reference callback не выделяют память. Source implementation сравнивается с independent position-based state machine и явными analytic vectors, а не с production-самосравнением.

#### Typed offline events, scheduler и source sequencer — этап 8C

**Статус:** production 8C.2–8C.6 завершены по спецификациям 0.33.0–0.37.0 и ADR 0046–0054; production подэтап **8C.7** завершён по спецификации 0.38.0 и ADR 0055 (canonical `stdlib/sequencers.ln`, patterns/lanes/rests, typed Cancel/Reset/Restart, NoteId/reset streams и transpose на Linen; историческая приёмка 8C.7 — root debug/release по 783 tests и adapter по 63 tests). Canonical `stdlib/events.ln`, `stdlib/notes.ln`, `stdlib/automation.ln`, generic transforms, one-active-note latch, position ramps, source repeat и trigger phase/ADSR/PM работают на Linen на VM/safe/Cranelift. Сейчас идёт **8C.8 integrated hardening** (ADR 0056 и ADR 0058 review hardening по `SPEC.md` 0.39.0); полный 8C.1–8C.8 обязателен перед 8D. Детальный contract и canonical source example находятся в `docs/Linen 8C — события, scheduler и секвенсор — спека.md` и ADR 0058; каждый подэтап получает отдельную задачу, allowlist и acceptance report.

**Compile-time generics и payload.** Generic function использует существующую function form с explicit parameters после `=`:

```linen
let second = <T, const N: U64>(input: Seq<T, N>, index: U64): T =>
  seq_get(input, index);
let answer = second<Sig, 3>([0.1, 0.2, 0.3], u64(1));
```

`const` — contextual keyword только в generic parameter list. Type/const parameters полностью мономорфизируются при graph construction. Вызов содержит полный generic argument list либо опускает его целиком при однозначном выводе из arguments/expected type; partial list запрещён. При выводе `T`/`U` generic-функции с `(T) => U` параметром лямбда проверяется с expected result только когда result type уже полностью инстанцирован, иначе тело лямбды выводит свой тип само, после чего `unify_types` связывает `U`. Лямбда с ещё несвязанными типами параметров откладывается в inference pass после остальных конкретных аргументов (сохраняя их порядок), чтобы последующие конкретные аргументы сначала связали `T`; runtime вычисление аргументов остаётся строго left-to-right. Constructor без value arguments, включая `scheduler<T, N>()`, требует явных arguments. Const `N` — checked nonnegative static U64 и не является runtime value; decimal literal допустим только в этом static context и не добавляет decimal U64 runtime literals. Ошибка вывода/types использует `E2100`, invalid capacity — `E2308`.

Traits, higher-rank types, runtime generics, dynamic dispatch, first-class runtime functions и user generic type declarations отсутствуют. Generic functions могут экспортироваться и мономорфизируются при first use. Inline reducer/mapper имеет форму `(state, event) => expression`, выводится из collection/initial, захватывает только lexical immutable values и не может escape в runtime value.

Начиная с 8C.6 function parameter может иметь explicit compile-time function annotation `(T) => U` либо `(State, Event<T>) => State`. Такой parameter принимает anonymous inline function либо совместимый inline-only parameter и вызывается по имени внутри function body. Фактическое typed body подставляется при graph-construction inlining/мономорфизации с обычными source origins, left-to-right evaluation и lexical immutable captures. Function annotation запрещена для result, binding/record/variant fields, payload, Seq/Store elements и host values; runtime closure, function pointer, dynamic dispatch и allocation не создаются. Read-only fold допускает только фактически read-only подставленное тело (read-only проверка подставляет фактические тела лямбд для inline function parameters и учитывает side effects их call arguments); mutation/stateful DSP сохраняет `E2310`. Подробный contract — ADR 0054 и ADR 0058.

Для conditional source transitions добавляется eager `select_value(condition: Bool, when_true: T, when_false: T): T` с checked finite runtime layout и одинаковым nominal type ветвей. Condition и обе ветви вычисляются слева направо ровно один раз. Records, runtime variants и Option рекурсивно раскладываются на существующие scalar `Select` nodes по fields/tag/payload; containers/control/inline values запрещены. Effects обеих ветвей выполняются до selection, поэтому operation не является lazy. Generic inference использует expected result и типы ветвей по обычным правилам.

Materialized source `map`/`filter` оставляют исходные occurrences и их `(at, EventId, sequence)` неизменными, а derived output материализуется обычным `emit`: derived occurrences получают новые EventId и output per-store sequence с сохранением порядка source batch. Merge выполняет такие же derived emissions в явном source-priority порядке. Отдельного metadata-preserving transport или повторного использования EventId в другой queue нет.

`RuntimeValue` включает `Bool`, `U64`, `Sig`, `Sig64`, `EventId` и конечные вложенные nominal records/variants. `EventPayload` исключает `EventId` и control/container values; `Option<T>` имеет `None`/`Some(T)` и допускается при допустимом `T`. `Event`, `Timed`, result records, `Events`, `Scheduler`, `Seq`, `Store`, runtime strings, functions, host pointers и recursive/unknown-size layouts не могут быть event payload. Unsupported layout получает `E2307`, recursive layout/invalid reducer — `E2310`. Runtime variants имеют checked tag/max-payload layout. Numeric transport сохраняет floating bit patterns и не выполняет musical validation; consumer проверяет finite/domain до собственного state commit.

**Bounded values и source score.** `Seq<T, N>` — immutable fixed-length runtime sequence с preallocated storage. При каждом фактическом evaluation sequence expression elements вычисляются слева направо один раз; sharing не повторяет evaluation, невыбранная branch его не выполняет. Append/resize/set отсутствуют. `Store<T, N>` — отдельное mutable fixed-length storage с fresh per-call/per-Engine identity, static initial values и operations `store_from_seq`, `store_get`, `store_set`; `store_from_seq` принимает только доказанный graph-construction static initial, `store_set` возвращает сохранённое value, reset восстанавливает initial без allocation. Store mutations входят в event/control rollback.

`N = 0` допустим для `Seq`, `Store`, `Events` и `Scheduler`; empty Seq требует явного `T`, empty Store не имеет valid index, empty event storage принимает только overflow disposition. Negative/fractional/runtime/unrepresentable capacity и checked-byte overflow получают `E2308` до allocation.

`Timed<T>` содержит absolute `at: U64` и payload без EventId/sequence. Offline score — `Seq<Timed<T>, N>`:

```linen
let score = [at(0s, first), at(250ms, second), at(u64(480), third)];
```

Duration lowering использует finite nonnegative seconds, `round(seconds × sample_rate)` с halves away from zero и exact-position limit `2^53−1`; `-0` даёт frame 0. Invalid duration получает `E2103` на duration literal. Explicit `U64` frame сохраняет полный domain без float conversion. `Timed<T>` имеет fields `at` и `payload`. `seq_get`, `store_get` и `store_set` проверяют index до read/mutation и возвращают `E4010` с absolute frame.

**Fixed logical layout и resources.** Layout одинаков для VM/safe/Cranelift и не зависит от Rust `size_of`, pointer width или backend: `Bool` — size 1/alignment 1, `Sig` — 4/4, `U64`/`Sig64`/`EventId` — 8/8, variant tag — 4/4. `align_up` и все size computations checked. Record fields располагаются в declaration order с per-field alignment; record alignment — максимум fields, size выравнивается. Empty record имеет size 0/alignment 1. Variant хранит u32 tag с offset 0 и union максимального aligned constructor payload; payload offset — `align_up(4, max_payload_alignment)`, alignment — `max(4, payload_alignment)`, total size выравнивается. `Timed<T>` содержит U64 `at` затем aligned payload. `Event<T>` содержит U64 `id`, `at`, `sequence` затем aligned payload; alignment не меньше 8. Exhaustion cursor занимает 16 bytes/alignment 8 (`next`, `exhausted`, padding).

```text
seq_live_bytes(T, N)       = N × size(T)
store_live_bytes(T, N)     = 2 × N × size(T)             // initial + current
batch_header_bytes         = 24                          // length + sequence cursor
batch_live_bytes(T, N)     = 24 + N × size(Event<T>)
scheduler_header_bytes     = 32                          // two lengths + sequence cursor
scheduler_live_bytes(T,N)  = 32 + 2 × N × size(Event<T>) // pending + current
report_bytes               = 16 + 24 × queue_reason_entries
```

Каждый active event-loop frame дополнительно содержит 16-byte index/length header, snapshot (для event loop — `N × size_Event`), accumulator и reducer locals; Seq loop использует header, accumulator/locals и материализованную immutable Seq (её storage уже учтён глобально в `sequences` вкладе и не дублируется в `frame_bytes`). Static loop nesting определяет максимум одновременно active frames: `control_bytes` — максимум по путям вложенности суммы `frame_bytes`, а между sibling loops и `match` arms берётся `max`. Journal добавляет один worst-case pre-frame snapshot event/control collections и fixed cursor/report/trace metadata. Static descriptors и type metadata принадлежат executable и не дублируются per Engine; host trace storage учитывается отдельно.

Чтобы `event_memory_bytes` было точно пересчитываемо из executable descriptors/blocks на всех verifiers и backends без доверия одному `usize` полю, бюджетный total 8C.8 вычисляется по canonical flattened slot layout (ADR 0058): `leaf_layout` равен `(1,1)` для `Bool`, `(4,4)` для `Sig`, `(8,8)` для `U64`/`Sig64`/`EventId` (`GroupOperand::Scalar` — `(8,8)`); `size_Event` дескриптора потока/scheduler — `record_layout` размера для списка `[U64; 3] ++ payload_leaves` (кратен 8; для scalar и пустого payload равен `size(Event<T>)`); `element_budget_size` Store/Seq — `record_layout` размера logical layouts `leaf_types` (для scalar элемента равен `size(T)`). Тогда вклад каждого stream descriptor — `2 × (24 + N × size_Event)` плюс `2 × 16` watermark для `Input`, вклад scheduler descriptor — `2 × (32 + 2 × N × size_Event)`, вклад каждого Store descriptor — `3 × N × element_budget_size` (live 2× + journal 1×), вклад каждого materialized Seq descriptor — `N × element_budget_size`, result scratch — `40 × result_call_count` (emit/schedule/reschedule/find). `loop frame_bytes`:
`with_snapshot = 16 + (N_stream × size_Event_stream для event loop, иначе 0)`; `with_accumulator = align_up(with_snapshot, acc_align) + acc_size` (`acc` — `record_layout` accumulator leaf layouts либо `Layout(0, 1)` при пустом accumulator); `frame_bytes = align_up(with_accumulator, 8) + sum(logical size loop next slots)` (`reducer_locals` = сумма logical размеров `next` value slots итерации). Полный `event_memory_bytes` — сумма перечисленных вкладов, `control_bytes` и, при непустом `events`, `2 × 16 + 2 × report_bytes(4 × events.len()) + 2 × 40` (при пустом `events` fixed current additions равны нулю). `payload_layout_bytes` остаётся информационным nominal полем и в budget calculation не используется.

`max_event_memory_bytes` ограничивает event-specific Engine memory и при превышении возвращает source-free `E4013`. Сумма existing non-delay VM working memory и этого event memory подчиняется `max_vm_memory_bytes`/`E4005`, delay — отдельному `E4004`. Runtime budget checks используют пересчитанное из проверенных входов checked значение, а не переданное поле; bytecode и kernel verifiers требуют точного равенства `event_memory_bytes` пересчитанному checked итогу (расхождение отклоняется verifier-ом до allocations/execution). Все byte-size произведения и суммы (включая `2 ×` live+checkpoint и суммы по коллекциям) checked; любой byte-size overflow в source compilation получает `E2308` на capacity/loop span до allocations и не паникует. Invalid policy/resource config получает `E4013` до рабочих Engine allocations/render. `max_event_mutations_per_frame` допускает 0.

**Current-event execution и offline API.** Executable representations хранят ordered stream descriptors с resolved QueueId, direction, capacity, logical layout и flattened payload leaves. `EventConfig` задаёт mutation limit, per-queue/reason policies и optional trace capacity при создании Engine; default — `u64::MAX`, reject и disabled trace. Существующие constructors используют этот default. Host-owned `OfflineEventInput` сохраняет original ordinals, staged classification и future `Timed` values между blocks; `Engine::render_with_events_into` выполняет offline/fake-device dispatch без steady-state allocations; `Engine` и `OwnedEngine` предоставляют read-only `event_trace()`/`event_report()`, а `RealtimeCallback` аддитивно предоставляет те же `event_trace()`/`event_report()` поверх внутреннего `OwnedEngine`, чтобы fake-realtime path проверял trace/report parity. Host payload — checked flattened scalar leaves с явными Sig/Sig64 bit patterns. Typed `ScheduleResult`, `ScheduleDisposition` и `EventReason` используют nominal record/variant semantics; emit возвращает `Current` либо `Dropped(CurrentOverflow)` в 8C.4.

При наличии event/scheduler descriptors current и first-touch checkpoint учитываются по `2 × batch/scheduler budget` выше. Дополнительно учитываются `2 × 16` Engine EventId cursor, `2 × report_bytes` с одной entry на каждый queue descriptor × reason, `2 × 40` trace metadata, `2 × 16` watermark на external input и `40` result scratch на syntactic `emit`/`schedule`/`reschedule`/`find` result call site; verifiers также требуют, чтобы число `emit_payloads` entries равнялось числу таких result-call инструкций и `event_loops` биективно соответствовали event `BoundedLoop` descriptors, исключая неучтённые буферы. Без event descriptors fixed current additions равны нулю. Trace record storage принадлежит host (предвыделяется с checked `try_reserve_exact`, невозможная capacity получает typed `E4013` config error без panic) и не входит в Engine working memory. Подробности physical execution и API — ADR 0052 и ADR 0058.

**Folds, runtime match и effects.** `fold_seq`/`fold_events` read-only; `each_seq`/`each_events` допускают event/store/DSP effects и возвращают только internal effect result, не public source `Unit`. Все формы используют inline-only bodies и bounded runtime CFG loop с фактическим length `0..N`; runtime closures, allocations от iterations и обязательное unrolling отсутствуют. Initial/captures вычисляются один раз до фактически выполняемого loop; accumulator/effects идут в ascending index либо `(at, sequence)` order, первая ошибка сохраняет исходный origin. Empty fold возвращает initial, empty each не вызывает body.

Read-only fold запрещает mutations и stateful DSP sema/verifier-ом как `E2310`; nonmutating checked validation разрешена. Каждый syntactic stateful DSP call site внутри effectful body получает один fresh state на enclosing monomorphized call/Engine и обновляется один раз на фактическую iteration, а не создаёт `N` states. Event loops фиксируют ordered batch snapshot при входе; emit/reschedule/clear во время `each_events` не добавляет, не удаляет и не переупорядочивает iterations snapshot и влияет только на последующие consumers/operations.

Exhaustive runtime match использует checked nominal IDs/layout, вычисляет scrutinee один раз и исполняет только selected arm, включая её checks/effects. Невыбранные arms не создают instructions, errors или mutations. Malformed tag/layout отклоняется verifier-ом до execution. Bytecode и kernel verifiers также принимают `EventRead` только внутри lexical body enclosing event `BoundedLoop` с совпадающим `control` и `index` именно этого цикла (capture внешнего loop во вложенном цикле допустим) и отвергают любую перезапись активного loop `index` register внутри его тела; IR/bytecode/kernel `read_only` проверки одинаково отвергают stateful `Phase`/`PhaseWithReset`, DSP feedback, `StoreSet`, event mutations и не-pure `BoundedLoop` в `read_only` цикле.

Event streams объявляются как:

```text
event input name: Events<T, N>;
event output name: Events<T, N>;
event stream name: Events<T, N>;
```

External input/output допускаются только в entry и образуют deterministic manifest в declaration order; internal streams разрешены в modules. Resolved `StreamId`/`QueueId` следует declaration order, `SchedulerId` — fresh graph-construction instantiation order. Direction и payload проверяются sema; invalid declaration/manifest identity получает `E2311`, wrong direction/operation type — `E2309`.

Operations одного resolved stream/scheduler/Store образуют verified effect chain в source evaluation order после inline expansion. Stream argument consumer является explicit dependency: `emit` и `schedule(at == current)` видны downstream на том же sample только операциям, следующим за successful producer; последующий emit не меняет уже вычисленный consumer result. Cross-stream global event bus отсутствует, merge задаёт source priority явно. Zero-delay cycles запрещены; feedback/delay разрывают циклы по существующим правилам. Event/store mutations, mutation-dependent reads, checked operations и effectful loops не участвуют в CSE/folding/removal/reordering/lazy pure regions.

**Scheduler и ordering.** `Events<T, N>` — bounded current-sample batch. `Scheduler<T, N>` дополнительно хранит не более `N` pending future events, current-due batch capacity `N`, ordered lookup metadata и bounded rollback journal:

```text
Event<T> { id: EventId, at: U64, sequence: U64, payload: T }
ScheduleResult { id: EventId, disposition: ScheduleDisposition }
MutationResult { id: EventId, disposition: MutationDisposition }

emit(output, value): ScheduleResult
schedule(scheduler, at: U64, value): ScheduleResult
cancel(scheduler, id: EventId): Bool
reschedule(scheduler, id: EventId, new_at: U64): MutationResult
find(scheduler, id: EventId): Option<Event<T>>
clear(scheduler): U64
events(scheduler): Events<T, N>
```

Dispositions — `Pending`, `Current`, `Clamped { reason, original_at }`, `Dropped { reason }` и только для mutation `Missing`. `Clamped.original_at` сохраняет requested position, Event содержит фактический `at`. `Dropped(reason)` не является silent success.

EventId и per-store sequence начинаются с 0. Cursor хранит `next: U64` и `exhausted: Bool`; MAX выдаётся один раз, следующая попытка возвращает `E4012`, wraparound/reuse отсутствует. Reset возвращает cursors к 0. Каждая source попытка emit/schedule получает EventId до disposition. Dropped attempt сохраняет ID в result, но не получает sequence/occurrence; reject откатывает cursor с frame. Due dispatch сохраняет EventId и последний pending/reschedule sequence и не выделяет новых значений. Order внутри store — `(at ASC, sequence ASC)`; EventId не используется для sorting. Cross-stream ordering задаёт только явный merge с source priority.

Reschedule сохраняет ID/payload и при фактической mutation назначает новый sequence, включая `new_at == old_at`. Future→future сохраняет pending slot и не требует новой pending capacity; future→current требует current slot и создаёт один current dispatch trace record без дополнительного reschedule record; future→past применяет late policy. Dropped reschedule по любой причине сохраняет исходный pending event с прежними at/sequence/payload. Уже accepted events не вытесняются.

`clear` удаляет все pending events одного scheduler, возвращает count и не меняет current/dispatched occurrences. Cancel/reschedule/find работают только с pending events и возвращают false/Missing/None для current/dispatched/cancelled/unknown ID. Clear считается одной scheduler-level mutation независимо от count, включая empty clear.

Одну mutation учитывают каждый вызов emit/schedule/cancel/reschedule/clear/store_set, включая missing/empty/drop, каждое dispatched host occurrence, включая drop/clamp, и каждый due scheduler occurrence. `find`, `events`, seq/store get, folds и trace overflow budget не расходуют. Source operation имеет порядок:

1. Structural/index/domain validation (`E4010` или checked source domain error).
2. Mutation budget (`E4011`).
3. EventId allocation для emit/schedule (`E4012`).
4. Late policy, затем current/pending capacity (`E4007`/`E4009`).
5. Sequence allocation при фактической insertion (`E4012`) и mutation.

Reschedule пропускает шаг 3. Любая ошибка откатывает предыдущие operations того же frame; clamp/drop не подменяют mutation/identity errors.

**Host policies, failed frame и trace.** Policies задаются immutable per resolved queue × reason до steady-state; queue определяет direction. Default — `reject`. Late input/schedule/reschedule допускает reject/clamp/drop, out-of-order host input — все три, current/pending overflow — reject/drop, mutation budget — только reject. Clamp overflow и любая mutation-budget policy, кроме reject, получают `E4013` до allocations/render.

Host владеет future `Timed` values и input-order metadata до dispatch. Watermark каждого input queue — максимум original `at` среди итоговых не-dropped accepted/clamped inputs; dropped/rejected inputs его не изменяют. До graph каждого frame host input проверяется в исходном input order: сначала выбирается первичная причина `Late` (`input.at < current_sample`) иначе `OutOfOrder` (`input.at < watermark`) иначе `Accepted` и применяется её policy; затем для каждого итогового не-dropped input с factual `classification.at == current_sample` (включая Late Clamp и `OutOfOrder` Clamp с `at == current_sample`) в том же input order проверяется current capacity против числа уже принятых current-bound inputs этого dispatch. Late clamp переносит новое event на current (`classification.at = current_sample`), OutOfOrder clamp сохраняет `input.at`; канонический порядок current batch по `(at, sequence)` при равном current `at` совпадает с input order sequence. При overflow применяется `CurrentOverflow` policy (`Reject` или `Drop`), поэтому итоговый `current` никогда не превышает declared capacity `N` и физический буфер не переполняется. Итоговый не-dropped watermark становится `max(previous, original_at)`; одинаковый `at` сохраняет input order.

Host pre-dispatch reject (включая host Late/OutOfOrder/CurrentOverflow Reject) возвращает typed error без Engine mutation/report counters и poison с полным rollback staging. Accepted/clamp/drop входят в frame transaction и откатываются при последующей ошибке. Dropped host input не получает EventId/sequence и не попадает в trace; accepted/clamped current inputs получают IDs при фактической вставке в current. Non-dropped future input остаётся host-owned до due (`classification.at == current_sample`) и до этого кадра не расходует mutation budget и не создаёт report/ID/trace; при фактической current insertion он получает Engine EventId/per-store sequence, одну mutation и trace record, а его сохранённый clamp report записывается на кадре insertion. Source reject получает source origin/sample index и poison/rollback.

`EventReport` содержит для каждого `(queue, reason)` fixed saturating clamped/dropped counters со sticky overflow flags и первый affected `(sample, queue, reason, policy)`. Counter entry занимает 24 bytes, first-affected slot — 16. Clamp/drop не создают DSP diagnostic; reject не увеличивает эти counters. На одно событие одинаково считаются host и source: обычный `Clamped` даёт один Clamp counter своей reason; `Late`/`OutOfOrder` Clamp, за которым последовал `CurrentOverflow Drop` (итоговый disposition `Dropped{CurrentOverflow}`), даёт и Clamp counter применённого clamp, и Drop counter `CurrentOverflow`; прямой `Drop` без предшествующего clamp даёт только Drop counter. Failed frame и reset восстанавливают/очищают report.

В начале frame ephemeral current batches предыдущего sample очищаются и создаётся logical event/control checkpoint. При первом mutation каждого stream/scheduler/Store сохраняется его полное pre-frame состояние; cursors/report/trace сохраняются один раз. Повторные mutations и bulk clear используют тот же bounded checkpoint. External inputs обрабатываются до due schedulers, затем source graph выполняется в verified effect order.

Failed frame не копирует audio output, не продвигает sample index и полностью откатывает streams/schedulers/Stores/EventId/per-store sequence/counters/report/trace cursor. Engine poisoned до reset. Mutations ранее committed frames сохраняются. Для остального DSP сохраняются существующие per-node guards и poison/reset; полного transactional rollback oscillator/filter/delay/feedback states нет. Host pre-dispatch input rejection не poison Engine и не меняет state.

`EventTrace` — явно включённый host-owned bounded prefix successfully committed occurrences `(queue, at, sequence, EventId, payload bits)`. Disabled trace не записывает и не сообщает overflow; enabled zero-capacity trace опускает каждое occurrence. Commit order: external current inputs в entry manifest order; due scheduler occurrences по ascending fresh `SchedulerId` и `(at, sequence)`; current source effects в verified effect order, включая emit/schedule-current и future/current dispatch. Current input/emit/schedule записываются на текущем frame; future schedule записывается только при фактическом due dispatch на фактическом `at`; cancelled/cleared/dropped occurrences отсутствуют. Reschedule future/future не создаёт record, future/current создаёт один dispatch record без дополнительного reschedule record. Trace сохраняет первые `capacity` records, далее обновляет sticky `trace_overflow`, saturating omitted count/counter-overflow и first omitted sample. Overflow и разные capacities не меняют scheduler, Stores, audio, policies или diagnostics. Trace metadata/cursor откатываются с frame, reset очищает records/cursor/overflow; host повторно подаёт external inputs явно. Host formatting/allocation находятся вне Linen/host-owned steady-state path.

**Notes и retrigger.** Stdlib определяет:

```text
NoteId = { value: U64 }
NoteEvent =
  | NoteOn  { note_id: NoteId, frequency_hz: Sig, velocity: Sig }
  | NoteOff { note_id: NoteId }
  | NoteReset

MonoState = {
  active_note: Option<NoteId>,
  frequency_hz: Sig,
  velocity: Sig,
  gate: Bool,
  trigger: Bool,
}

mono_idle(frequency_hz: Sig): MonoState
```

`mono_idle` не имеет active note, velocity `+0`, gate/trigger `false` и сохраняет явную frequency для Release tail/free-running graph. Persistent initial frequency обязана быть graph-construction static. Latch проверяет saved frequency finite `> 0` и velocity finite `[0,1]` на каждом frame; NoteOn проверяет те же domains до mutation. Invalid values получают `E4001` до reducer commit; static nonfinite lift сохраняет прежний compile-time diagnostic. Именованные ноты — обычные exported `Float` constants, например `A4 = 440`; MIDI note numbers и обязательная tuning map отсутствуют.

`notes.latch_mono(events, initial)` хранит active NoteId и последние frequency/velocity в persistent bounded Store; read-only `fold_mono` выполняет одну transition внутри latch. На входе каждого batch transient `started=false`. NoteOn заменяет active note/values и устанавливает started; matching NoteOff очищает active/started и сохраняет frequency/velocity; mismatched NoteOff игнорируется; NoteReset очищает active/started и сохраняет values. Повторный NoteId начинает новый lifecycle. `gate = active_note.is_some()` после batch, `trigger = gate && started`: Off→On даёт true/true, On→Off — false/false, chord выбирает последний NoteOn, все occurrences остаются в trace. Trigger не переносится в следующий frame. Persistent `store_set` выполняется только если итоговый `folded` отличается от сохранённого состояния по latch полям; неизменяющий Store batch (включая пустой) не расходует mutation budget, а возвращаемое значение `latch_mono` всегда равно `folded`.

Sequencer выдаёт NoteId с 1 монотонно без reuse; MAX допустим, следующая попытка возвращает source `E4001` через checked source operation. Source/Engine reset восстанавливает next NoteId к 1. NoteId отделён от EventId.

Добавляются `phase_with_reset`, `adsr_with_trigger` и `pm_sine_with_trigger`. Resettable phase сначала проверяет finite frequency, выводит 0 на trigger frame и затем выполняет обычный first update; ошибка оставляет phase unchanged. `adsr_with_trigger` сохраняет ADR 0041 validation/snapshots/recurrence: Attack начинается при `gate && (trigger || !previous_gate)`, falling — `!gate && previous_gate`. Explicit trigger повторяет полный Attack с captured current level при held gate; `gate=false` запрещает trigger Attack и даёт ordinary Release. Trigger на каждом high frame означает retrigger на каждом таком frame.

`pm_sine_with_trigger` выполняет frequency/index/modulation checks до phase reset/output/update. Event-driven pair подаёт один trigger в modulator `phase_with_reset` и carrier PM, поэтому successful retrigger начинает обе phases с нуля. Текущие `phase`, `adsr`, `pm_sine` являются free-running эквивалентами с false reset/trigger и не меняют прежнее поведение.

**Automation и source reset.** `ParameterEvent` содержит `Set`, `LinearTo` и `ParameterReset { parameter }` с resolved `ParameterId`, bounded Store-backed ParameterBank и deterministic linear lookup. Unknown ID и nonfinite current/target/value получают `E4001` до mutation соответствующего entry; поздняя ошибка откатывает ранние same-frame operations. Set фиксирует value и отменяет ramp. LinearTo duration 0 эквивалентен Set; duration > 0 сохраняет current как start, position 0 и target, entry frame возвращает start. ParameterReset выполняет ordinary Set(declared initial).

После output successful frame active ramp advance вычисляет `start + (target - start) × (position / duration)` без repeated accumulation. Position/duration хранятся как `U64` для increment/comparison и exact target boundary; только numerator/denominator formula преобразуются через `wide_u64` по ADR 0054. При `next_position >= duration` target присваивается напрямую, поэтому f64 rounding не сдвигает target frame. Target достигается ровно через `duration` frames после entry. Новый event того же parameter использует value после предыдущих operations того же frame; второй ramp на entry frame первого начинается от того же current value, поскольку advance ещё не выполнялся. В `automation.apply` advance entry банка перезаписывается через `store_set` только если `lookup` для `parameter.value` нашёл ровно одну entry (`matches == 1`) и `next_state` отличается от `state` хотя бы одним scalar полем (для активного ramp всегда меняется `position` или `active`; для неактивного — только при `output != current`); индекс entry вычисляется `lookup` без вспомогательного Store-курсора. Все nonmutating finite/lookup операции выполняются каждый кадр до выбора записи, а итоговые `output`/`current` и содержимое Store идентичны безусловной записи. Поэтому idle-кадр bank (`0` входных events и `0` изменяющих записей) делает `0` `store_set` и не расходует mutation budget, включая при `max_event_mutations_per_frame = 0`. Host name→ParameterId mapping является explicit adapter/fixture data и не зависит от 9C.

Static score использует absolute `Seq<Timed<T>, N>` и регистрируется один раз по explicit registration state. Loop pattern хранит relative offsets меньше period и материализует iterations с absolute `iteration_start + offset`; empty pattern не создаёт events. One-shot регистрируется один раз, repeat строится source scheduling следующих single events. Каждый sequencer владеет отдельным scheduler и bounded Store.

Canonical `stdlib/sequencers.ln` по ADR 0055 определяет `PatternMode = OneShot | Loop { period }`, `SequencerControl = Cancel | Reset | Restart { start }` и `NoteStep = Rest | Note { frequency_hz, velocity, duration }`. `schedule_score` регистрирует absolute score при первом evaluation. `play` первоначально armed на declared start; controlled one-shot использует absolute positions и start как registration frame, loop — relative offsets. `play_notes` создаёт ordered NoteOn/NoteOff с per-instance NoteId и не создаёт events для Rest. `note_resets` и `parameter_resets` материализуют reset controls; `transpose` использует canonical map, сохраняет NoteId/velocity/time и создаёт derived EventId/output sequence.

Cancel выполняет dedicated `clear` и оставляет sequencer stopped до Restart, не сбрасывая note latch/automation. Reset дополнительно восстанавливает registration/iteration/next NoteId; note/automation reset streams подаются после pattern stream через explicit merge, поэтому simultaneous current history сохраняется, а reducer получает NoteReset/ParameterReset последними. Restart проверяет `start >= current frame`, очищает собственный pending, вооружает pattern на новый absolute start и восстанавливает next NoteId к 1, но сам не создаёт musical reset controls. Zero loop period, offset вне period, past restart и wrapping position/duration addition получают source `E4001` до соответствующей mutation. Zero note duration допустим; NoteId MAX выдаётся один раз, следующая попытка получает source `E4001` без wrapping.

Source reset вызывает `clear` только собственного scheduler, сохраняет current/dispatched history, передаёт NoteReset/ParameterReset controls, восстанавливает pattern/iteration/registration/next NoteId и оставляет sequencer stopped до explicit restart с новым absolute start. NoteReset даёт ordinary gate=false/Release; ParameterReset восстанавливает initial. Source reset не откатывает committed audio/trace и не обнуляет DSP phase или absolute playback clock. Engine reset независимо восстанавливает audio/event/Store/scheduler/IDs/report/trace/pattern/registration/note/automation/playback-clock state и после явной повторной подачи external inputs воспроизводит fresh Engine.

**Execution и acceptance.** VM/safe/Cranelift обязаны сохранять audio/PCM, event traces, pending scheduler/Store state, policy results, первый diagnostic и resource outcomes. Partitions `1/3/64/127/128/256`, variable blocks, `None`/`Baseline`, debug stripping, fresh/shared/two Engines, offline/fake realtime, exact/over resources и zero steady-state allocations обязательны применимо к каждому подэтапу. Independent reference и hand-written/generated traces обязательны; production scheduler/sequencer не является собственным oracle.

### 4.12. Probes, inspection и explanation — цели 9A–9C

Иллюстративная, не окончательная форма probe:

```linen
let observed = probe("operator_2", operator_2);
```

Семантическая цель:

- `probe` является pass-through и возвращает наблюдаемый signal;
- имя уникально в определённой instrument/probe namespace; duplicate/invalid names получают source diagnostic;
- probe identity детерминирована внутри compiled artifact;
- явное probe name является пользовательским ключом; числовой internal ID не обещает глобальную стабильность между версиями;
- probe сохраняет origin и channel/type metadata;
- probes могут быть включены diagnostic backend без изменения основного output.

Для одного compiled program, backend target, config, event sequence и seed:

1. probes off/on MUST NOT изменять `out` samples;
2. число и порядок probes MUST NOT изменять `out`;
3. block partitions MUST NOT изменять output или последовательность probe samples;
4. reset MUST сбрасывать capture state согласно контракту;
5. diagnostic capture MUST NOT скрывать первый runtime diagnostic или менять его sample index;
6. обычный release audio path MUST NOT содержать diagnostic full-history buffers;
7. audio steady-state MUST NOT выполнять unbounded allocation или blocking I/O ради probes;
8. cross-platform bitwise equivalence не обещается без отдельного deterministic profile.

Для одного target и одного compiled artifact SHOULD требоваться bitwise equality PCM16 output с probes off/on, а не только субъективная близость звука.

Минимальная логическая inspection data model, не stable JSON ABI:

```text
ProbeDescriptor
  probe_id
  stable_name
  value_kind
  channel_count
  source_origin
  optional_voice_scope
  optional_operator_id

ProbeSummary
  sample_rate
  frame_count
  peak_per_channel
  rms_per_channel
  nonfinite_count
  first_nonfinite_sample

ProbeChunk
  probe_id
  optional_voice_id
  start_sample
  frame_count
  interleaved_samples

InspectionManifest
  language_version
  program_fingerprint_or_equivalent
  probe_descriptors
  parameter_descriptors
  graph_route_metadata
  resource_usage
  capabilities
```

Точный Rust API и serialization format определяются этапом 9C. Человекочитаемый `inspect` не является stable ABI; машиночитаемый output появляется только после versioning contract. Parameter descriptors включаются, если parameter model реализована; иначе это явно post-0.1 поле без placeholder API.

До заявления «spectrum работает» этап 9B MUST определить input channel selection, frame/window length, window function и coefficients, scaling/normalization, FFT size и handling non-power-of-two, frequency bin mapping, magnitude или magnitude dB, impulse/sine analytic vectors, NaN/Inf behavior и timestamp/start sample окна. Spectrum UI не входит в Core 0.1.0, но export и numerical contract входят.

Core обязан предоставлять факты для explanation: source expression → node/probe, signal routes, operator/probe graph location, voice/sample identity, external parameter links и resources/capabilities. Core НЕ обязан знать про «Brightness», «Metalness», sideband UI, colors или window layout. Explanation engine MUST NOT определять звуковую семантику.

### 4.13. Parameters и Guided macros — будущая граница

Будущий `ParameterDescriptor` логически содержит:

```text
stable_parameter_id
display_name
value_type
default
domain_or_range
unit
smoothing_policy
group
documentation
source_origin
```

До отдельного parameter contract annotation syntax и UI не добавляются; reference patches используют явные values и functions. Parameter descriptor не создаёт placeholder поля в executable API заранее.

Guided macros относятся к post-0.1 FM Lab и обязаны раскрываться в обычные parameter mappings. Непрозрачный macro, который нельзя разложить в исходные parameters, противоречит explainability.

### 4.14. Minimal modules — этап 7A

Этап 7A добавляет отдельный module parsing path, сохраняя существующий однофайловый `Program` facade. Один `.ln` файл является одним модулем; `mod` declarations, nested modules, packages и manifests не добавляются.

```linen
// main.ln
use "lib/math.ln" as math;
use "lib/osc.ln" as osc;

let out = osc.tone(480) |> math.scale(0.5);
render 1ms;
```

```linen
// lib/math.ln
export let scale = (input: Sig, amount: Sig): Sig => input * amount;
```

```linen
// lib/osc.ln
use "stdlib/oscillators.ln" as oscillators;

export let tone = (freq: Sig): Sig => oscillators.sine(freq);
```

Расширение грамматики:

```ebnf
entry_module    = { import_decl }, { module_top_decl }, render_decl ;
library_module  = { import_decl }, { module_top_decl } ;
module_top_decl = [ "export" ], (let_decl | function_decl) ;
import_decl     = "use", module_path, "as", identifier, ";" ;
module_path     = '"', { path_character }, '"' ;

qualified_identifier = identifier, ".", identifier ;
primary_expr    = number
                | identifier
                | qualified_identifier
                | "(", expr, ")"
                | block_expr ;
```

Qualified identifier допускается как value reference, named callee и RHS pipeline. `x |> alias.f(a)` desugars в `alias.f(x, a)` с сохранением полного call span и namespace/member spans. Разрешён ровно один namespace separator: `a.b.c`, arbitrary member access и вызов произвольного expression не добавляются. Generic string expressions не добавляются; quoted module path вне `use` получает обычный `E1100`.

Лексические правила module path:

- открывающая и закрывающая `"` входят в token span, а значение token содержит текст между ними без escape processing;
- escape sequences не поддерживаются; backslash остаётся содержимым и затем отклоняется path validation как `E2200`;
- LF, CRLF либо EOF до closing quote — `E1003`; primary начинается открывающей quote и заканчивается перед line break либо на EOF;
- `.` является отдельным token для qualified names. Запись `.5` сохраняет прежний `E1000` на точке, а не превращается в float literal.

Структурные правила:

- Imports находятся до всех value/function declarations. Alias обязателен; selective (`use ... { name }`), unqualified, glob и re-export forms отсутствуют. `use` после declaration и `export use` — `E1100`.
- `export` разрешён только перед top-level `let` value/function declaration. Локальные values, parameters и imports нельзя экспортировать. Symbols приватны по умолчанию.
- Entry сохраняет требования ровно одного финального `render` и ровно одного top-level `out`. `render` в library — `E2004` с primary keyword; library `out` является обычным binding без output semantics.
- Imports, values и functions не являются первоклассными namespace values. Bare alias в value/callee position получает обычный `E2001`/`E2102`.
- Alias и top-level value/function declarations образуют один local declaration namespace. Duplicate alias либо collision с declaration — `E2000` с primary второго alias/identifier и secondary первого definition. Одинаковые имена в разных modules не конфликтируют.
- Повторный import одного canonical module с разными aliases разрешён и не дублирует module. Duplicate alias запрещён даже для того же path.
- Внутри каждого module сохраняются source-order visibility, запрет self/forward references и recursion, eager args/locals и все type rules прежних этапов. Imports precede declarations и видны после своего объявления.
- Prelude каждого module содержит только существующий builtin descriptor registry. Ни один `.ln` stdlib source не импортируется неявно; stdlib использует обычный `use` и тот же resolver. Одноимённые пользовательские functions и builtins следуют source-order shadowing §4.5; import order не меняет resolution других modules.

Paths и identity:

- Обычный import разрешается относительно parent importer. Начиная с corrective 7C.1 quoted path, начинающийся с `stdlib/`, разрешается от logical source-set root из entry и любого nested module; все такие consumers получают один canonical `ModuleId`. Специальный статус определяется исходным prefix до normalization: `./stdlib/...` остаётся importer-relative.
- Logical root source set совпадает с parent entry file. `.` удаляется, `..` поднимается на уровень; выход за root запрещён. Root-relative stdlib resolution не разрешает escaping `..` и не меняет остальные importer-relative paths.
- Canonical module path — nonempty case-sensitive UTF-8 relative path с `/` и обязательным расширением `.ln`; имя файла перед расширением непустое. Absolute paths, backslash, drive/colon forms, control characters, empty segments и escaping `..` — `E2200` с primary полного quoted path literal.
- `./a.ln` и `sub/../a.ln` обозначают один canonical ModuleId. Одинаковые filenames в разных directories различны. Физический absolute path, filesystem canonicalization и directory enumeration не входят в ModuleId.
- `ModuleId` — типизированный compilation-local index, отдельный от map-local `SourceId`. `SourceMap` содержит canonical logical path каждого loaded module и все SourceSpans сохраняют исходный SourceId.

Resolution и evaluation:

- Qualified reference разрешается напрямую к compilation-wide `BindingId`/`FunctionId` definition в исходном module. Private declarations недоступны importer; повторный строковый global namespace не создаётся.
- Unknown alias/member в value position — `E2001`, в callee position — `E2102`, с primary полного qualified name для unknown member и primary alias для unknown alias. Existing private member — `E2203` с primary полного qualified name и secondary private declaration.
- Все loaded modules проходят semantic checks, включая unused imports и uncalled functions. Supplied sources, не достижимые imports из entry, не загружаются, не проверяются и не расходуют budgets.
- Import сам не создаёт IR nodes, evaluation roots или VM state. Entry top-level values сохраняют прежнюю eager semantics.
- Dependency module инстанцируется при первом фактическом lowering-reference к exported value либо при конкретном вызове его функции. Resolution, import и uncalled function body не инстанцируют module.
- При instantiation все top-level values dependency module lower eager в source order и становятся evaluation roots. Один compiled graph содержит не более одного instance каждого module; repeated aliases и diamond imports не дублируют module-level values.
- Exported module-level value явно разделяется consumers. Каждый function call создаёт fresh state собственного body, а captured module-level values сохраняют sharing. Состояние не разделяется между compilations или VM instances.
- Demand-driven instantiation сохраняет существующий deterministic обход: entry declarations в source order, args слева направо, locals затем result. Module cycles запрещены; cycle diagnostics и aggregate loading определяются §5.16/§6.2.

Package versions, registry, lockfile, build scripts, conditional compilation, stable package/bytecode ABI и public stdlib layout не входят в 7A. Подробная архитектура loading/evaluation — ADR 0022.

## 5. Архитектура

### 5.1. Общий pipeline

Реализованный путь этапов 3–6:

```text
CLI check / run
      │ host boundary: read one source file
      ▼
CompileSession: SourceMap + CompileConfig
      ▼
Lexer → parser → resolver/type checker
      ▼
Typed AST + resolved IDs + SourceSpans
      ▼
Lowering → typed DAG IR + NodeOrigin → IR verifier
      ▼
Codegen → typed register bytecode + debug origins → bytecode verifier
      ▼
Preallocated block VM → streaming PCM16 WAV host
```

Целевая архитектура 7A–7E:

```text
Entry .ln + imported .ln modules + host-supplied source identities
                              │
                              ▼
┌─────────────────────────────────────────────────────┐
│ Compiler: load → parse → typecheck → lower → verify │
│ typed AST → typed DAG IR → typed register bytecode  │
└─────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────┐
│ ExecutableProgram                                   │
│ validated code + origins + resources + capabilities │
│ + parameters/probes/routes metadata                 │
└─────────────────────────────────────────────────────┘
                              │ create/preallocate
                              ▼
┌─────────────────────────────────────────────────────┐
│ Engine                                              │
│ reset → events/control input → render_into(buffer)  │
│ deterministic state; no filesystem/device/GUI       │
└─────────────────────────────────────────────────────┘
          │                         │
          ▼                         ▼
┌──────────────────────┐   ┌──────────────────────────┐
│ Offline host         │   │ Realtime device host     │
│ analysis/probes/WAV  │   │ callback/start/stop/xrun │
└──────────────────────┘   └──────────────────────────┘
          │                         │
          └────────────┬────────────┘
                       ▼
          Future adapters поверх того же Engine:
          VST3 host / embedded host; MIDI → event input

Host analysis/UI → waveform/spectrum/graph/explanation
```

На этапе 2 использовался короткий путь `Typed AST → naive sample interpreter → WAV`; временный production-интерпретатор был удалён после parity на этапе 3. Независимый reference находится в `test-support/reference`, не разделяет production evaluation/DSP и сохраняется как oracle. Архитектура Typed AST/lift и граница интерпретатора зафиксированы в ADR 0003.

`SourceMap` уже на однофайловом пути использует модель, которая 7A расширит на несколько источников. Loading выполняется только на host/project boundary. Resolver получает готовые `SourceFile` и логические module IDs, но не загружает и не скачивает зависимости.

`linen check`, `linen render` и `linen play` являются разными сценариями над общей схемой: проверка source, offline rendering и realtime playback. Разделение MUST NOT требовать stable bytecode file: достаточно in-memory `ExecutableProgram`. ADR 0027 определяет exact 7D API и сохраняет существующий `run` как совместимый alias; ADR 0028 определяет CPAL backend, Arc-backed OwnedEngine, callback и realtime lifecycle 7E.

### 5.2. Принципы архитектуры

1. **Один crate на старте.** Модули разделяют ответственность; workspace из множества crates не создаётся без реальной необходимости.
2. **Направленные зависимости.** Более ранняя стадия компилятора не знает о более поздней.
3. **Явные представления.** Tokens, AST, Typed AST, IR и Bytecode — разные типы, а не одна универсальная структура с множеством optional-полей.
4. **Верификация границ.** После lowering, каждого оптимизационного pass и codegen в test/debug-сборках запускается соответствующий verifier.
5. **Семантические тесты через библиотеку.** CLI-тесты проверяют только CLI-контракт, а не дублируют весь компилятор.
6. **Никаких глобальных mutable singletons.** Конфигурация, sources, builtins, состояние VM, diagnostics и symbol storage передаются явно. Глобальные interner, текущий файл и random запрещены.
7. **Никаких скрытых fallback.** Ошибочная программа не превращается в тишину, `SourceId` с отсутствующим в данной `SourceMap` индексом не подменяется другим источником, а неизвестная инструкция не игнорируется. ID из независимой карты с совпадающим существующим индексом находится вне контракта API и не считается detectable unknown ID.
8. **Production и test oracle неразделимы по назначению, но разделены по коду.** Differential-тест не должен вычислять ожидаемое значение той же функцией, которую проверяет.
9. **Оптимизация не меняет семантику.** Для каждого pass существует differential/property suite.
10. **Сначала корректность, затем скорость.** Любая оптимизация сопровождается доказательством эквивалентности на существующем наборе тестов.
11. **Source identity сохраняется.** Tokens, AST, Typed AST, IR и diagnostic labels содержат `SourceSpan`; `SourceId` не смешивается с абсолютным путём, module/package identity или адресом Rust-структуры.
12. **Нет скрытого I/O.** Parser, resolver, type checker, lowering и VM получают in-memory входы и не обращаются к filesystem, environment, current working directory, сети, stdout или системным часам.
13. **Детерминированный порядок.** Diagnostics и artifacts упорядочиваются явным стабильным ключом; недетерминированный обход `HashMap` не влияет на output.
14. **Resolved identity вместо строк.** Resolver выдаёт типизированные IDs с явной областью уникальности. Два одинаковых имени в разных будущих модулях не конфликтуют сами по себе.
15. **Runtime отделён от продуктов.** Verified program, VM и будущий Engine не зависят от CLI, WAV, audio device, MIDI, plugin host, display или GPIO; host adapter подключается снаружи.
16. **Один execution contract.** Offline и realtime hosts используют один Engine path для одинаковых input/config; host buffering, device underruns и file errors не подменяют DSP diagnostics.
17. **Никакого I/O в audio callback.** Callback не компилирует source, не загружает modules, не выполняет filesystem/network I/O, не ждёт control/UI thread и не выделяет память в Linen/host-owned steady-state path.
18. **UI не задаёт DSP.** Explanation engine и UI используют verified artifacts/descriptors, но не определяют graph layout или numeric semantics и не получают необработанный audio-rate поток через blocking channel в callback.
19. **MIDI — adapter.** Внешние MIDI events адаптируются к самостоятельной note/event model; MIDI не является источником её семантики.
20. **VST3 — отдельный host.** Plugin callback не реализуется через открытие независимого audio device.
21. **FM — композиция.** FM-specific operator/algorithm concepts SHOULD жить в instrument/source-library слое; Kernel получает только общие DSP/state primitives с самостоятельным контрактом.
22. **Нет lazy resource growth.** `ExecutableProgram` нельзя исполнять без проверки resources/config; Engine не выделяет память лениво от числа сыгранных нот или probe history.

### 5.3. Структура репозитория

```text
linen/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── SPEC.md                    # единственный источник правды
├── README.md
├── src/
│   ├── lib.rs                 # небольшой библиотечный facade
│   ├── main.rs                # только CLI entry point
│   ├── source.rs              # SourceId, SourceFile, SourceMap, SourceSpan
│   ├── module.rs              # ModuleId/Path, supplied sources, deterministic graph loading (7A)
│   ├── api.rs                 # CompileSession и check/compile/executable facade
│   ├── engine.rs              # ExecutableProgram, EngineConfig и preallocated Engine (7D)
│   ├── diagnostic.rs          # Diagnostic, severity, коды ошибок, source rendering
│   ├── syntax/
│   │   ├── mod.rs
│   │   ├── token.rs
│   │   ├── lexer.rs
│   │   ├── ast.rs
│   │   └── parser.rs
│   ├── sema/
│   │   ├── mod.rs
│   │   ├── resolve.rs
│   │   ├── types.rs
│   │   ├── builtins.rs
│   │   └── check.rs
│   ├── ir/
│   │   ├── mod.rs
│   │   ├── graph.rs
│   │   ├── lower.rs
│   │   ├── optimize.rs             # configured baseline IR transforms (7F)
│   │   └── verify.rs
│   ├── bytecode/
│   │   ├── mod.rs
│   │   ├── instruction.rs
│   │   ├── codegen.rs
│   │   ├── reuse.rs                # audio buffer lifetime allocation (7F)
│   │   └── verify.rs
│   ├── vm/
│   │   ├── mod.rs
│   │   ├── config.rs
│   │   ├── state.rs
│   │   └── execute.rs
│   ├── dsp/
│   │   ├── mod.rs
│   │   ├── oscillator.rs
│   │   └── ...                # добавляется по мере необходимости
│   ├── realtime.rs            # CPAL reference device host и общий realtime callback (7E)
│   └── render/
│       ├── mod.rs
│       └── wav.rs
├── tests/
│   ├── common/mod.rs
│   ├── source.rs
│   ├── modules.rs             # synthetic multi-source contracts (7A)
│   ├── lexer.rs
│   ├── parser.rs
│   ├── sema.rs
│   ├── ir_verify.rs
│   ├── bytecode_verify.rs
│   ├── vm.rs
│   ├── engine.rs              # executable/Engine/offline host contracts (7D)
│   ├── realtime.rs            # fake-device/offline parity и realtime lifecycle (7E)
│   ├── wav.rs
│   ├── cli.rs
│   ├── differential.rs
│   ├── properties.rs
│   ├── compatibility.rs
│   └── regression.rs
├── test-support/
│   └── reference/             # независимый reference interpreter
├── fixtures/
│   ├── valid/
│   ├── invalid/
│   ├── diagnostics/
│   ├── audio/
│   └── regression/
├── benches/
├── docs/
│   ├── linen — подготовка к экосистеме.md
│   ├── language.md
│   ├── architecture.md
│   ├── testing.md
│   ├── development/
│   └── adr/
└── .github/workflows/ci.yml   # либо локальный CI-скрипт без GitHub
```

Это целевая карта, а не требование создать все файлы заранее. Пустые модули и placeholder-файлы запрещены: файлы появляются вместе с реальной функциональностью. `source.rs` и `api.rs` создаются на этапе 1A; остальные отсутствующие модули ждут своих этапов.

### 5.4. Ответственность модулей и разрешённые зависимости

| Модуль | Ответственность | Не должен |
|---|---|---|
| `source` | Source identity, loaded text, logical names, line index | Открывать файлы, знать о parser/packages или назначать module identity |
| `diagnostic` | Diagnostic, severity, коды, source rendering | Зависеть от parser, VM и CLI; выбирать источник по строковому имени |
| `syntax` | Tokens, AST, lexer, parser, SourceSpans | Проверять типы, строить IR, обрабатывать WAV или выполнять I/O |
| `module` | ModuleId/Path, supplied source set, deterministic graph loading и aggregate frontend budgets | Открывать файлы, проверять типы, назначать BindingId/FunctionId или знать о VM/packages |
| `sema` | Resolved IDs, scopes, module exports/namespaces, builtin descriptors, типы, Typed AST | Знать о bytecode/буферах, загружать файлы или использовать строку как глобальную identity |
| `ir` | Типизированный DAG, NodeOrigin, lowering, verifier | Парсить исходник и исполнять инструкции |
| `bytecode` | Инструкции, codegen, verifier, optional debug origin | Содержать DSP-формулы или объявлять преждевременный stable ABI |
| `dsp` | Числовые алгоритмы и state transitions | Знать о lexer/parser/CLI/host I/O |
| `vm` | Registers, buffers, dispatch, node state | Принимать решения о типах исходного языка или зависеть от WAV/plugin host |
| `engine` | Opaque executable, EngineConfig, preallocated Engine lifecycle и structured execution errors | Выполнять compilation/lowering, WAV/device/GUI I/O или добавлять собственную DSP semantics |
| `render` | Offline Engine render loop, WAV, runtime diagnostics | Создавать Engine в explicit host path, изменять семантику узлов или владеть audio device |
| `realtime` | Общий bounded callback, CPAL device negotiation/lifecycle, xrun/error/report | Менять DSP/VM semantics, выполнять I/O/log/clock/wait/allocation в callback или знать о CLI parsing |
| `api` | CompileSession, check/compile/executable composition и facade re-exports | Дублировать логику стадий, скрывать глобальное состояние или открывать device |
| `main` | Args, exit codes, файлы, host boundary; после 7E — reference device lifecycle | Содержать логику компилятора или DSP в callback |

Разрешённая цепочка зависимостей:

```text
source ← diagnostic ← syntax ← module ← sema ← ir ← bytecode ← vm ← engine ← render ← {api, realtime} ← main

dsp ← vm
```

`dsp` используется VM, а не IR. IR хранит только операцию и её типовую сигнатуру. Общие примитивы вроде `NodeId` должны принадлежать конкретному слою, а не выноситься в бесконечный `utils.rs`.

### 5.5. Typed AST, resolved IDs и builtins

Typed AST сохраняет структуру исходника и добавляет:

- `BindingId` конкретной локальной/глобальной привязки вместо повторного поиска по строке;
- тип каждого выражения;
- resolved `BuiltinId`, а начиная с этапа 4 — `FunctionId`;
- исходный `SourceSpan` у declarations, expressions и render;
- явную операцию `LiftFloatToSig`, вставленную type checker.

На этапе 2 существовал один плоский top-level scope. Начиная с этапа 4 `BindingId` выдаётся детерминированно при обходе top-level declarations, параметров и locals начиная с нуля и уникален внутри compilation; повторное использование definition сохраняет ID. `FunctionId` имеет отдельный zero-based index space в порядке function declarations. Typed AST сохраняет порядок `TypedTopDecl::{Binding,Function}`, различает builtin/user calls и явно представляет typed blocks, params и locals. Невызванные function declarations остаются в Typed AST, но не имеют собственного evaluation root. С 7B `TypedTopDecl::Type` добавляет nominal type declarations, а `TypeId`/`VariantId`/`FieldId` имеют отдельные compilation-wide index spaces; typed constructors/patterns ссылаются на них напрямую. Pattern bindings используют обычный `BindingId`.

Неявные преобразования не должны восстанавливаться lowering по догадке: они уже явно присутствуют в Typed AST. ID уникален в явно заданной области компиляции, не является адресом Rust-структуры или random UUID и не влияет на звук через порядок обхода. Строковое имя остаётся частью lookup и diagnostics. `CompileSession` явно владеет `SymbolStorage`, а source-level compile outcome сохраняет storage вместе с `SourceMap` и результатом. Будущий fully-qualified symbol строится из логического module/package ID и локального имени, а не из абсолютного пути.

Для builtins используется статическая таблица descriptors, а не unrelated `match` с повторным перечислением сигнатур:

```text
BuiltinDescriptor
  id: BuiltinId
  name
  signature
  purity/determinism class
  statefulness
  required capabilities
  resource model
  documentation name
```

На этапе 2 обязательны ID, имя, сигнатура, purity/determinism, statefulness и documentation name. Capability и resource classification добавляются вместе с соответствующим IR op не позднее этапа 3; до появления limited target не создаётся пустой универсальный enum всех будущих возможностей. Динамически загружаемые Rust builtins не поддерживаются.

### 5.6. Сигнальный IR

IR — типизированный граф, близкий к SSA по духу, но без преждевременной поддержки общего SSA/control flow. Этап 3 использует canonical topological DAG без optimization passes.

Концептуальные сущности:

```text
Graph
  nodes: Vec<Node>
  roots: Vec<NodeId>
  output: NodeId
  render_samples: u64

Node
  id: NodeId
  op: NodeOp
  result_type: ValueType
  origin: NodeOrigin

NodeOrigin
  primary: SourceSpan
  inlined_from: Vec<CallOrigin>          # пусто без inlining

CallOrigin
  function: FunctionId
  call_span: SourceSpan                  # полный direct/pipeline call

NodeOp (этапы 3–6)
  ConstFloat(f64)
  LiftFloatToSig(NodeId)
  Neg(NodeId)
  Add(NodeId, NodeId)
  Sub(NodeId, NodeId)
  Mul(NodeId, NodeId)
  Div(NodeId, NodeId)
  Sine(NodeId)
  Phasor(NodeId)
  Saw(NodeId)
  Square(NodeId)
  SawPolyblep(NodeId)       # подэтап 5D
  SquarePolyblep(NodeId)    # подэтап 5D
  Triangle(NodeId)
  Stereo(NodeId, NodeId)
  Pan(NodeId, NodeId)
  Noise { seed: NodeId, stream: RandomStreamId }
  OnePoleLowpass { input: NodeId, cutoff: NodeId }
  BiquadLowpass { input: NodeId, cutoff: NodeId, q: NodeId }
  Delay { input: NodeId, seconds: NodeId, frames: usize }
  FeedbackRead { initial: NodeId }
  FeedbackWrite { state: NodeId, value: NodeId }  # state ссылается на FeedbackRead
```

Требования:

- `NodeId` — zero-based Vec index, стабильный только внутри одной конкретной версии графа; `Node.id` совпадает с фактическим index;
- каждый input ссылается на существующий узел с индексом строго меньше consuming node, поэтому canonical graph ацикличен и не требует topological sort в codegen. `FeedbackWrite.state` также обязан ссылаться на строго предшествующий `FeedbackRead`; это state identity, а не чтение текущего body;
- `ValueType` включает `Float`, `Sig` и начиная с этапа 5 `Stereo`. `ConstFloat` и scalar arithmetic имеют тип `Float`; `LiftFloatToSig` переводит `Float` в `Sig`; signal arithmetic сохраняет `Sig`; phase ops принимают и возвращают `Sig`; `Stereo`/`Pan` принимают `Sig` inputs и возвращают `Stereo`; `Noise.seed` — checked `Float` constant, а результат — `Sig`;
- filter inputs имеют тип `Sig`, результат — `Sig`. `Delay.input` — `Sig`, `Delay.seconds` — checked `Float` constant, `frames > 0`, результат — `Sig`. Согласованность seconds/frames с выбранным sample rate проверяется lowering. `FeedbackRead.initial` — checked finite `Float` constant, представимый как `f32`; `FeedbackRead`/`FeedbackWrite` и `FeedbackWrite.value` имеют тип `Sig`; paired state разделяет один logical slot;
- входы binary IR operation имеют одинаковый тип, совпадающий с результатом: mixed arithmetic уже содержит явные `LiftFloatToSig` nodes. `Stereo` не участвует в arithmetic/unary ops. Scalar arithmetic остаётся `f64`, audio channels — `f32`;
- `roots` содержит value каждого top-level binding в declaration order, включая bindings, не используемые в `out`. Начиная с этапа 4 он также содержит value каждого user-call аргумента и каждого local `let` в момент eager-вычисления; внутренние roots предшествуют root enclosing binding. Это сохраняет вычисление и runtime-error ordering даже неиспользуемых parameters/locals. Несколько roots могут содержать один `NodeId` как sharing. Для structured values 7B вместо одного container root добавляются все primitive leaves в source depth-first order; match scrutinee и field receiver являются дополнительными eager-границами по §4.6. Type declarations, unit variants и empty containers не создают root;
- `output` — value binding `out`, обязан входить в `roots` и иметь тип `Sig` или `Stereo`; `render_samples` копируется из Typed AST и означает frames. Structured `out` отклоняется sema до IR;
- все узлы verified graph достижимы хотя бы из одного root. Unreachable pure nodes, созданные transform, удаляются compaction до следующей проверки; effectful unreachable node является internal optimizer invariant error;
- lowering обрабатывает declarations, arguments и operands слева направо. Identifier reference повторно использует `NodeId` resolved binding; `Group` прозрачен. User call инстанцирует тело по ADR 0007: args до входа в функцию, locals в исходном порядке, fresh body/state nodes на каждый вызов. Arithmetic sugar этапа 5 сохраняет one-time args и sharing. Feedback lowering создаёт read до body и write после body по ADR 0008. Сам lowering не выполняет CSE, constant folding или reordering; configured optimizer применяет отдельные verified passes по §5.17;
- после оптимизирующего pass в будущем ID могут измениться;
- каждый исходный IR-узел имеет валидный primary `SourceSpan`; origin не влияет на звук. Без inlining `inlined_from` пуст. При inlining chain упорядочен от внутреннего к внешнему вызову, каждый `CallOrigin` содержит resolved `FunctionId` и полный call span;
- аргументы получают origin своего call-site/outer context, но не frame вызываемой ими функции. Shared/captured nodes не переписывают origin;
- origin всех frequency-based oscillator nodes указывает на frequency expression; origin `Pan` — на position expression для стабильной `E4001`. Origin filters/delay — полный builtin call; origin feedback read — полный feedback expression, write — итоговое body expression. Полный call span остаётся в Typed AST и `inlined_from`. Origin остальных и synthetic arithmetic nodes соответствует их Typed expression либо полному builtin call по ADR 0013;
- `RandomStreamId` в `Noise` согласован с checked constant seed по ADR 0015 и не выводится из NodeId;
- `verify` дополнительно проверяет каждый inline call span, delay domain/frames и feedback pairing/order. `FunctionId` соответствие определению проверяется через Typed AST/`SymbolStorage` и lowering tests;
- после optimization нельзя сохранять заведомо ложный span: при объединении узлов сохраняется точный origin либо явный merged/unknown origin по правилам соответствующего ADR;
- source origin используется diagnostics/debug info, но может отсутствовать в compact production bytecode;
- сериализуемый стабильный формат IR на старте отсутствует.

Каждый добавленный IR op имеет центральный descriptor с runtime capability и resource model. Существующие capabilities — `CoreAudio`, начиная с этапа 5 `Multichannel` для `Stereo`/`Pan` и начиная с этапа 6 `Delay` для delay/feedback; пустое перечисление будущих возможностей не создаётся. `ResourceModel` указывает scalar registers, audio registers, state slots и fixed logical state bytes на node. Const/scalar ops требуют один scalar register; lift/signal ops — один audio register; каждый phase oscillator дополнительно требует один state slot и одну `f64` phase. `Stereo`/`Pan` требуют два audio registers без state; `Noise` — один audio register, один state slot и initial/current `u64`. Filters требуют один audio register/state slot и одну либо четыре `f64`; scalar feedback сохраняет существующие resource rules, причём только read учитывает slot в resource sum. Record feedback учитывает typed register и один state slot на field у read с теми же per-type state bytes, что scalar feedback, typed register без state у write и ноль registers/state у effect-only `Unit` commit. `NodeDescriptor` отдельно сообщает `delay_buffer_frames`; checked bytes и total budget вычисляются без переполнения. Arithmetic sugar получает resources фактически lowered nodes. Metadata согласованы с builtin descriptors; audio buffer bytes дополнительно зависят от maximum block size.

`verify(graph, sources)` возвращает структурированную ошибку и проверяет IDs, input references/order, типы, finite constants, roots/output и channel type, reachability, seed/stream consistency, delay/feedback invariants и разрешимость origins в исходной `SourceMap`, включая offsets и UTF-8 boundaries. Нарушение — internal compiler invariant с typed compile error и CLI exit `3`, а не source diagnostic, молчаливый fallback или panic на пользовательской программе. Отдельная `verify_delay_budget(graph, limit)` возвращает source `E4004` до VM allocation по ADR 0008. Подробная архитектура — ADR 0004, 0008, 0013–0017.

### 5.7. Bytecode и VM

VM регистровая и блочная. Различаются typed scalar registers (`f64`), audio registers (`f32` buffers), node state slots и один либо два dedicated output audio registers. `ScalarRegister`, `AudioRegister` и `StateId` имеют отдельные zero-based index spaces. Каждый audio register хранит один канал; `Stereo` value занимает явную пару registers.

Bytecode этапов 3–6:

```text
Bytecode
  instructions: Vec<Instruction>
  scalar_register_count: usize
  audio_register_count: usize
  state_count: usize
  output: OutputLayout
  debug_origins: Option<Vec<NodeOrigin>>

OutputLayout  Mono(AudioRegister)
            | Stereo { left: AudioRegister, right: AudioRegister }

ConstScalar   dst_scalar, value: f64
Lift          dst_audio, src_scalar
NegScalar     dst_scalar, src_scalar
NegAudio      dst_audio, src_audio
BinaryScalar  op, dst_scalar, lhs_scalar, rhs_scalar
BinaryAudio   op, dst_audio, lhs_operand, rhs_operand
Sine          dst_audio, freq_operand, state
Phasor        dst_audio, freq_operand, state
Saw           dst_audio, freq_operand, state
Square        dst_audio, freq_operand, state
SawPolyblep   dst_audio, freq_operand, state    # подэтап 5D
SquarePolyblep dst_audio, freq_operand, state   # подэтап 5D
Triangle      dst_audio, freq_operand, state
MakeStereo    dst_left, dst_right, src_left, src_right
Pan           dst_left, dst_right, input_operand, position_operand
Noise         dst_audio, stream: RandomStreamId, state
OnePoleLowpass dst_audio, input_operand, cutoff_operand, state
BiquadLowpass  dst_audio, input_operand, cutoff_operand, q_operand, state
Delay         dst_audio, input_operand, frames: usize, state
FeedbackRead  dst_audio, initial: f32, state
FeedbackWrite dst_audio, value_operand, state
SetOutput     src_audio
SetStereoOutput src_left, src_right

Operand       Scalar(ScalarRegister) | Audio(AudioRegister)
```

Физический layout закреплён ADR 0005, 0008, 0014, 0017, 0029 и 0038 и не является stable ABI. Unoptimized codegen выделяет scalar register на scalar node, один audio register на mono audio node и пару на stereo node в canonical order. Oscillator/noise/filter/delay nodes получают последовательные уникальные `StateId`; каждая scalar feedback read/write pair получает один общий `StateId`, связанный с `FeedbackRead` node identity. Record feedback получает compilation-local `StateGroupId`, ordered field indices и один общий read/write `StateId` на field; commit не получает destination register. Dedicated output layout получает один или два registers. Ровно одна финальная `SetOutput`/`SetStereoOutput` копирует каналы в dedicated output registers; другие instructions не пишут в них. `Baseline` может удалять materialized lifts и переиспользовать ordinary audio registers по §5.17 без изменения state/output semantics.

Unoptimized codegen сохраняет explicit lifts и использует audio operands для signal arithmetic и oscillator/pan/filter/delay/feedback inputs. Verifier и VM также допускают scalar `Operand` у mono audio operations; scalar path и signal path при baseline forwarding обязаны совпадать bitwise. `Baseline` передаёт eligible lifted constants как scalar operands и материализует lift только для audio-only consumers/output. Скалярные вычисления используют `f64`, audio channels — `f32`; dynamic division сохраняет IEEE 754. `Noise` не получает runtime operand: checked stream ID переносится из IR. `Delay` переносит checked positive frames, но не читает seconds во время render.

`debug_origins = Some` содержит ровно один валидный `NodeOrigin` на instruction. Codegen получает origin полного out value для финальной output instruction отдельно от output node, поэтому oscillator/pan origin не подменяет полный out span. `None` обозначает compact bytecode. Stripping debug info не меняет instructions, state/register/channel/delay layout или звук. Bytecode не считается стабильным ABI; любой сохраняемый формат, если появится отдельной задачей, имеет явную bytecode/VM version.

Правила bytecode verifier:

- тип и диапазон каждого register index проверяются до исполнения; каждый input инициализирован предыдущей instruction;
- operands соответствуют instruction, `ConstScalar` finite, dedicated output registers не записываются обычными instructions;
- каждый `StateId` существует и все state slots покрыты. Oscillator/noise/filter/delay state принадлежит ровно одной instruction; feedback state — ровно одной `FeedbackRead` и одной последующей `FeedbackWrite`, без других consumers;
- `Delay.frames > 0`; checked total `frames × size_of::<f32>()` не переполняется. Protective budget дополнительно проверяется с `VmConfig` перед runtime allocations;
- существует ровно одна финальная output instruction с инициализированными src channels, согласованным `OutputLayout` и in-range dedicated outputs;
- stereo instructions проверяют оба dst/src registers; noise stream является допустимым explicit ID;
- structural verifier не требует `SourceMap`; origin verifier дополнительно проверяет количество и валидность retained spans в исходной карте;
- structural verifier хранит только фактически встреченные initialized indices и не выделяет память пропорционально декларированным count-fields;
- любая повреждённая программа возвращает structured verifier error до dispatch, а не молчаливую тишину или panic.

Правила VM:

- `VmConfig` содержит validated `sample_rate`, `block_size`, `max_delay_buffer_bytes` и `max_vm_memory_bytes`; block size является maximum frames и включает обязательные размеры `1`, `3`, `64`, `128`, `256`; нулевой delay budget разрешён;
- audio register содержит буфер максимальной frame length, выбранной при создании VM; все buffers/registers/state выделяются при создании, arithmetic overflow, Vec capacity limits, общий non-delay VM budget по §10.1 и total delay budget проверяются до verifier metadata и runtime allocations;
- `render_into(&mut [f32])` принимает mono samples либо interleaved stereo по ADR 0014. Пустой блок — no-op; odd stereo slice и превышение `block_size × channels` — typed error до dispatch;
- для каждого frame instructions исполняются в Vec order, затем VM переходит к следующему frame. Scalar instructions, оставшиеся после finite compile-time folding, повторяются на каждом frame без отдельного runtime scheduler. Это сохраняет fail-fast порядок reference и делает первый runtime diagnostic независимым от block partition;
- состояние узла индексируется отдельным `StateId`, а не `NodeId` или номером инструкции; feedback read/write намеренно разделяют один проверенный ID;
- каждый phase oscillator вызывает свой production DSP transition на каждом frame. Nonfinite frequency возвращает structured VM error с instruction/state/absolute frame index и не меняет phase ошибочного oscillator;
- `Pan` аналогично сообщает nonfinite position с origin instruction и frame index. `Noise` продвигает explicit SplitMix64 stream один раз на frame;
- filters, delay и feedback write проверяют вход/параметры/новое состояние по §4.8.5–§4.8.6. Нечисловое значение возвращает structured VM error с instruction/state/absolute frame index; state, delay buffer и cursor не меняются на ошибочном frame;
- финальная output instruction возвращает structured `NonFiniteOutput` с absolute frame index до перехода к следующему frame. Stereo проверяет left, затем right. Все bindings текущего frame уже вычислены, поэтому прежний приоритет parameter errors над output error сохраняется;
- VM отслеживает absolute zero-based frame index между variable-size calls. После успешного dispatch dedicated channels копируются в caller slice с interleaving;
- после ошибки во время dispatch VM poisoned; любой retry, включая empty block, возвращает `VmRuntimeError::Poisoned` до `reset()` и не выполняет dispatch; pre-dispatch block validation ошибки poison не устанавливают;
- `reset()` очищает poison, сбрасывает registers при необходимости, возвращает всё node/random/filter/feedback state в начальное состояние, зануляет delay buffers/cursors без allocations и сбрасывает absolute frame index;
- steady-state `render_into`, включая poison response, не выделяет память и не обращается к файловой системе, stdout, environment, сети и системным часам;
- VM не использует размер текущего блока для изменения алгоритма, кроме выбора эквивалентного vectorized/scalar пути в будущем;
- VM core не импортирует CLI, `render` и не знает о WAV, VST, display, GPIO или конкретном windowing toolkit;
- любая неподдерживаемая или повреждённая инструкция — ошибка verifier/runtime, не молчаливый fallback.

VM errors не содержат source `Diagnostic`. Production renderer использует retained origins для `E4001` frequency/position и stage-6 node-state diagnostics; structured nonfinite output он локализует полным span out value. Filter/delay errors используют полный builtin call, feedback write — body origin. Parameter diagnostic получает primary в определении и secondary labels из `inlined_from` в порядке inner-to-outer, сохраняя code и frame index. Отсутствие необходимого origin после stripping является явной internal/render error, а не поводом выбрать другой span. Обычный production compile сохраняет origins; mono diagnostics прежних программ не меняются.

Renderer выделяет один interleaved scratch block вне steady-state loop, разбивает checked `render_samples` (frames) на variable chunks с учётом channel count и сохраняет protective output/delay limits, streaming WAV, PCM16 и atomic publish. Подробная архитектура — ADR 0005, 0008, 0014 и 0017.

### 5.8. Библиотечный facade

Основные сценарии тестов используют библиотеку, а не запускают процесс:

```text
check(source, config)       → diagnostics или успех
compile(source, config)     → CompiledProgram или diagnostics
check_modules(source_set, config)
                            → TypedModuleGraph или diagnostics
compile_modules(source_set, config)
                            → CompiledProgram или diagnostics
create_vm(program, config)  → VM
render(program, config, Write)
                          → RenderReport или diagnostics
```

Точные Rust-сигнатуры определяются вручную при реализации. Требования к facade:

- простой `check`/`compile` создаёт `CompileSession` с одним источником; source-aware вариант принимает явное logical name и конфигурацию. `check` выполняет name/type/duration checks, но может сохранять syntax AST как успешный результат. На этапе 2 `compile` возвращал Typed AST; начиная с этапа 3 `CompiledProgram` дополнительно содержит verified IR и bytecode;
- source-level outcome владеет `SourceMap` вместе с `Result`, чтобы returned AST/diagnostic не оставались без источника. Compile outcome также сохраняет `SymbolStorage` для returned resolved IDs. Session-based caller удерживает сам session и передаёт только её IDs. Result из outcome разрешается через карту того же outcome или её идентичную копию;
- compile outcome различает source `Diagnostic` и structured internal IR/bytecode verifier errors. Первые сохраняют source exit `1`; вторые являются compiler bugs и дают CLI exit `3`, не подменяются пользовательской diagnostic или panic. Точные Rust-сигнатуры нестабильны;
- `SourceId` является map-local индексом. Независимые `SourceMap` могут выдавать равные ID, поэтому передача ID в другую session/outcome находится вне контракта API. Lookup, session и renderer проверяют наличие индекса, а не происхождение ID. Unknown `SourceId` означает отсутствующий в данной карте индекс и возвращает typed session/render error, а не diagnostic с неразрешимым span; foreign same-index ID не обязан обнаруживаться;
- `CompileSession` владеет `SourceMap`, `CompileConfig` и `SymbolStorage`. `CompileConfig` содержит `max_source_bytes`, parser limits (depth/nodes/tokens), `FunctionLimits { max_call_depth: 128, max_expanded_nodes: 10_000 }`, с 7A `ModuleLimits { max_modules: 128, max_depth: 32 }`, с 7B `PatternLimits { max_analysis_steps: 100_000 }` и с 7F `OptimizationLevel`; default optimization — `Baseline`, а `None` сохраняет unoptimized differential oracle. Source limit применяется до полного `SourceMap` allocation, token limit — во время lexing. Diagnostics возвращаются явно через `Result` при fail-fast либо через явный sink после появления recovery;
- Multi-source `check_modules`/`compile_modules` получают один `ModuleSourceSet` с явным entry и supplied in-memory sources. Их outcomes владеют той же SourceMap/SymbolStorage, что и returned graph/diagnostics. Loader начинается только с entry, игнорирует unreachable supplied files и не выполняет I/O; filesystem provider является отдельной host boundary;
- `compile` получает явный `RenderConfig` для sample-rate-dependent проверок и сохраняет его в compiled program. Source-free `RenderConfigError` отличается от source `Diagnostic`; protective max-seconds применяется только перед render;
- parser и последующие стадии получают уже загруженный текст/`SourceId` и не открывают файлы;
- diagnostics не выводятся в stdout из глубины компилятора;
- renderer разрешает primary span через `SourceMap`, которой принадлежат все label IDs; отсутствующий в карте индекс и невалидный offset являются явной ошибкой, а не поводом выбрать другой источник или вызвать panic;
- запись WAV принимает `Write`, поэтому тестируется через `Vec<u8>` без временных файлов;
- CLI является тонкой обёрткой и единственным текущим host boundary для чтения `.ln`;
- внутренние AST/IR не экспортируются как стабильный публичный API без необходимости.

#### 5.8.1. `ExecutableProgram`, `Engine` и hosts — этап 7D

Execution boundary использует отдельный `engine` слой между VM и offline host. Нестабильный Rust facade включает:

```text
compile_executable(source, RenderConfig)
compile_executable_with_config(logical_name, source, CompileConfig, RenderConfig)
compile_executable_modules(source_set, CompileConfig, RenderConfig)
compile_executable_modules_with(provider, entry, CompileConfig, RenderConfig)
    -> owning outcome<ExecutableProgram> | configuration error

ExecutableProgram::create_engine(EngineConfig) -> Result<Engine<'_>, EngineCreateError>
Engine::reset()
Engine::render_into(&mut [f32]) -> Result<(), EngineRuntimeError>
render_offline(&mut Engine, Write, max_output_seconds) -> Result<RenderReport, RenderError>
```

`ExecutableProgram` opaque для unchecked mutation: он приватно владеет уже проверенным `CompiledProgram`, предоставляет immutable `as_compiled()` metadata/artifact access и controlled `strip_debug_info()`, но не public unchecked constructor или mutable bytecode access. Новые compile functions используют обычный source/module pipeline и IR/bytecode/origin verifiers. Их outcomes сохраняют `SourceMap`, `SymbolStorage` и существующие source/provider/internal error variants. Существующие `compile*`/`CompiledProgram`/`create_vm` остаются нестабильным низкоуровневым API для verifier/reference/VM tests и не становятся stable ABI. Начиная с 7E `Arc<ExecutableProgram>` дополнительно создаёт `OwnedEngine` с `Send + 'static` ownership для realtime callback. Приватный VM source либо заимствует bytecode, либо хранит shared immutable executable owner через `Arc`; deep clone, self-reference, leak, global singleton и unchecked mutation отсутствуют. `OwnedEngine` предоставляет тот же config/program/sample_index/reset/render contract и общий dispatch, а borrowing `Engine` сохраняется без изменений observable behavior.

`EngineConfig` содержит:

```text
sample_rate: u32 = 48_000
block_size: usize = 128
max_delay_buffer_bytes: usize = 64 MiB
max_vm_memory_bytes: usize = 64 MiB
```

- Sample rate фиксируется в executable при compilation/lowering, поскольку `delay` уже содержит checked static frames. `EngineConfig.sample_rate` обязан совпадать с ним; mismatch возвращает `EngineCreateError::SampleRateMismatch` до VM allocations. Re-lowering и resampling при creation отсутствуют.
- Invalid rate/zero block используют существующий `VmConfigError` и CLI `E4000`. `EngineConfig.block_size` и memory budgets MAY отличаться от сохранённого compile-time `RenderConfig`; block size является maximum frames конкретного Engine.
- Creation порядок: config validation → sample-rate match → source-aware `ir::verify_delay_budget` с `EngineConfig.max_delay_buffer_bytes` → VM structural/size/resource checks → allocations. Compile-time `RenderConfig.max_delay_buffer_bytes` также применяется как прежде, поэтому effective delay usage проходит обе проверки. Creation-time превышение возвращает `EngineCreateError::Diagnostic` с существующей `E4004`, точным seconds SourceId/span и inner-to-outer origins. Non-delay `E4005` и size overflow остаются source-free.
- Текущая VM поддерживает все существующие bytecode capabilities; structural verifier повторно проверяет code при создании. Limited target selector, voice capacity, probe limits, event input и placeholders соответствующих API до этапов 8–9 не создаются.

`Engine<'program>` заимствует executable artifacts и владеет preallocated `Vm<'program>` без self-referential ownership, `unsafe` или скрытого cloning. Он предоставляет `program()`, `config()`, `sample_index()`, `reset()` и `render_into()`. Несколько Engines одного executable имеют полностью независимое mutable state. `EngineRuntimeError` является alias `VmRuntimeError`, сохраняя structured instruction/state/frame indices. Engine представляет непрерывный stream и не завершается автоматически по `render.render_samples`; finite duration принадлежит offline host, который вызывает ровно declared frames. Повторный render с начального состояния требует явного `reset()` или нового Engine.

Engine не добавляет второго DSP contract:

- mono samples и interleaved stereo, frame-based block limits, empty no-op и pre-dispatch odd/oversized validation соответствуют §5.7 и ADR 0014;
- любая dispatch error poison Engine до `reset`; последующий empty/nonempty call возвращает `Poisoned` без dispatch/allocation. Pre-dispatch validation не poison и не продвигает state/index;
- failed block не копируется в caller slice и не продвигает absolute index; partial internal state не является transactional rollback;
- `reset()` очищает poison, registers и все oscillator/noise/filter/delay/feedback states и сбрасывает absolute frame index;
- steady-state render/reset/poison response не выделяют память и не выполняют filesystem/network/environment/console/clock I/O.

`render_offline` принимает уже созданный Engine и не выполняет compile/create. Он применяет explicit `max_output_seconds` до записи, выделяет один interleaved scratch и `BufWriter`, сохраняет streaming PCM16/RIFF, checked sizes, explicit flush и retained-origin `E4001` diagnostics. Host write/flush errors остаются `RenderError::Io` и не подменяют первый DSP diagnostic. Прежний `render(&CompiledProgram, writer)` остаётся compatibility wrapper: создаёт Engine из сохранённого `RenderConfig` и вызывает тот же offline loop. Production CLI использует явные compile → create_engine → render_offline стадии.

WAV writer остаётся offline host concern. Audio device host владеет device lifecycle. Будущие realtime/VST3/embedded hosts используют тот же Engine, но имеют собственные artifact/config constraints. Stable serialized bytecode и загрузчик непроверенных artifacts не создаются. Allocations измеряются отдельно для compile, Engine creation и steady-state render. Подробности и alternatives — ADR 0027.

#### 5.8.2. Minimal realtime output — этап 7E

Этап 7E даёт реальное воспроизведение скомпилированной программы через один поддерживаемый desktop audio backend. Это архитектурный и numerical acceptance slice, а не production readiness claim. Detailed backend/ownership/lifecycle решение зафиксировано ADR 0028 после обязательного компилирующегося spike.

Reference backend — CPAL `=0.18.2`; Ctrl+C обрабатывается `ctrlc = "=3.5.4"` без изменения pinned toolchain. Reference support matrix ограничена default output device, interleaved `f32`, mono/stereo, точными executable sample rate и output channel count. Automatic resampling, sample-format conversion, mono duplication, downmix и arbitrary device topologies отсутствуют. Другие platforms/hosts считаются непроверенными до собственной приёмки.

`linen play <input.ln> [--sample-rate <hz>] [--block-size <n>]` использует defaults 48 000 Hz и 128 frames. Source loading, compilation и verification завершаются до stream construction/start. После compilation default output device обязан предоставить `f32` supported config с exact rate/channels; requested block обязан входить в объявленный `SupportedBufferSize::Range`. `Unknown` range и unsupported combination отклоняются source-free `E4006` с exit `2`. Stream получает `BufferSize::Fixed(requested)`; negotiated size запрашивается для report, но не считается гарантированным callback bound.

`OwnedEngine` и все audio/output buffers создаются до stream construction. CPAL data/error callbacks требуют `Send + 'static`; owned execution удовлетворяет им без `unsafe`, leaks, globals или deep clone. Существующий borrowing offline API сохраняется.

MUST:

- один общий `RealtimeCallback` используется CPAL и deterministic fake device;
- callback выполняет только bounded slice partitioning, `OwnedEngine::render_into` и non-blocking atomic accounting; compile, module loading, filesystem/network/environment/clock I/O, blocking logging и ожидание UI/control thread запрещены;
- Linen Engine и host-owned callback path не выделяют память в steady-state; internal CPAL/backend allocations вне этого path не входят в measured claim;
- каждый interleaved host buffer разбивается на chunks не более `EngineConfig.block_size × channels`, включая actual buffers больше requested fixed block; empty — no-op, partial/variable partitions сохраняют samples и первый diagnostic;
- odd stereo buffer невозможен при корректной negotiated config и является terminal host layout error `E4006`; failed/current buffer обнуляется;
- первый Engine runtime error terminal: structured error сохраняется, весь текущий и промежуточные callbacks до cleanup получают нули, stream останавливается, CLI локализует прежнюю `E4001` с SourceId/span/frame и exit `1`; успешная тишина вместо ошибки запрещена;
- error slots preallocated и используют `try_lock`; callback не ждёт lock и не теряет первый runtime error;
- CPAL `ErrorKind::Xrun` на output увеличивает xrun и underrun counters и продолжает stream; все остальные stream errors terminal, сохраняются по значению и возвращают source-free `E4006`/exit `2`;
- setup/enumeration/build/play/pause errors также являются `E4006`/exit `2`; host errors не подменяют первый DSP diagnostic;
- Ctrl+C handler только устанавливает atomic stop flag. Control thread вне callback вызывает `pause`, затем уничтожает stream; callback/OwnedEngine освобождаются до возврата host. Clean пользовательский Ctrl+C даёт exit `0` и report;
- каждый новый start создаёт fresh OwnedEngine; прежний execution state не переиспользуется. Declared `render` frames и offline `max_output_seconds` не останавливают continuous play;
- report содержит device/backend, rate/channels, requested/negotiated blocks, callbacks/frames и xruns/underruns;
- fake-device expected получается через отдельный offline Engine или independent reference, не через второй вызов того же callback;
- audible RT-01 и benchmark документируются с OS/device/backend/config. Benchmark использует внешний timing wrapper с preallocated history и фиксирует deadline, callback duration distribution, requested/actual blocks, graph, xruns/underruns и repetitions; обычный callback не содержит clock/history;
- заявление ограничивается проверенным backend/environment; короткий smoke без xruns не является hard-realtime или glitch-free guarantee.

MIDI, live UI controls, parameter smoothing, events, hot reload и обработка всех device topologies остаются вне этапа. Подробные alternatives и drop-order — ADR 0028.

### 5.9. Стек и зависимости

| Слой | Решение | Причина |
|---|---|---|
| Язык | Rust stable | Контроль памяти, выразительные enum, подходящий runtime для будущего real-time |
| Core compiler/VM/DSP/WAV | Собственная реализация на `std` | Основная цель проекта — изучить эти механизмы |
| CLI | `std` или небольшой argument parser по решению ADR | CLI не является предметом исследования |
| Reference realtime host | CPAL `=0.18.2`, `ctrlc = "=3.5.4"` по ADR 0028 | Один проверенный device vertical slice и Ctrl+C lifecycle; Core compiler/VM/DSP от них не зависят |
| Тесты | Встроенный Rust test harness | Нулевая дополнительная инфраструктура для базового набора |
| Property tests | `proptest` как dev-dependency | Генерация выражений, блоков и malformed input |
| Snapshots | Только при необходимости, как dev-dependency | Полезны для diagnostics, но не должны заменять семантические assertions |
| CI | Форматирование, clippy, все тесты | Защита от регрессий |
| DSP/parser/WAV dependencies | Запрещены без изменения спеки | Нельзя заменять ядро проекта готовой библиотекой |

Версия Rust фиксируется в `rust-toolchain.toml` при создании репозитория. Агент не повышает toolchain и не добавляет зависимости без явного разрешения. `Cargo.lock` коммитится.

### 5.10. ADR и нумерация

Каждый ADR создаётся только когда решение требуется текущему этапу или согласованной смене направления. Принятые ADR 0001–0017 сохраняют исторический смысл; номер 0010 не использовался и не считается принятым контрактом.

Продуктовый поворот фиксируют ровно три direction-level ADR:

- `0018-explainable-fm-direction.md` — универсальный Core и Explainable FM как первый product scenario;
- `0019-modules-kernel-and-source-stdlib.md` — minimal modules, Kernel/source stdlib boundaries и migration gates;
- `0020-executable-engine-and-host-adapters.md` — `ExecutableProgram → Engine → hosts` и minimal realtime slice.

Эти ADR фиксируют направление, а не завершённую реализацию. Detailed module, numeric/PM, CLI/backend, optimizer, event/voice, probe и serialization решения получают последующие свободные номера вместе с соответствующими этапами. ADR 0024 фиксирует `f64` phase/fused oscillator-PM numeric gate 7C, ADR 0025 — Kernel inventory, initial stdlib layout и builtin shadowing, ADR 0026 — canonical embedded stdlib и root-relative imports corrective 7C.1, ADR 0027 — exact executable/Engine/offline host и `run` compatibility 7D, ADR 0028 — CPAL reference backend, owned realtime execution и host lifecycle 7E, ADR 0029 — correctness-first baseline optimizer и bitwise observability 7F, ADR 0030 — typed `Sig64`/`U64` execution и generalized feedback 7G, ADR 0031 — historical module-per-family migration и measured canonical decisions 7G. ADR 0032 заменён ADR 0035: lazy pure regions являются самостоятельным semantic/optimization contract, а `FusedBlock` отклонён. ADR 0033 заменён ADR 0038: 7G.3 использует nonempty flat State, terminal `step(output, next)`, structured output и effect-only atomic group commit. ADR 0034 реализует и принимает source-only deletion/explicit-import break в 7G.6, а его universal 5% performance-часть заменена ADR 0037. ADR 0037 задаёт absolute product budgets и same-source regression gates. ADR 0036 принят и реализован для 7G.4: bufferless typed `FrameKernelIr`, safe scalar interpreter, verifier/origin/resource contracts и отдельный x86-64 Cranelift spike с изолированной unsafe boundary прошли общий corpus; Cranelift выбран candidate для 7G.5 по commit-bound correctness/absolute evidence, safe production candidate отклонён по performance gates. ADR 0039 принят и реализован для 7G.5: owned `EngineExecutor`, отдельный supported Cranelift adapter с target-based `Auto`, universal legacy lowering и canonical source всех inventory algorithms прошли полный corpus и установили первый accepted source baseline. ADR 0040 назначает обязательный compiled-only production VM retirement после 8A–9C и до 0.1 RC. ADR 0041 принят и реализован для 8A: source linear ADSR использует runtime `Sig` parameters, full-time position-based segments, snapshots и общий checked predicate `ensure`; functional и performance acceptance завершены. ADR 0042 дополняет его additive contract: named `U64` constants допускаются в record feedback initial только при доказанном static значении literal или checked `u64(Float)`. ADR 0043 задаёт batched performance sampling для coarse clocksource с прежними A/A/regression thresholds, absolute budgets и обязательным одинаковым harness в A/B; ADR 0044 ограничивает batch 16 только `gain`/`mix`, сохраняя batch 1 и полный corpus для остальных workloads. ADR 0045 принят и реализован для 8B: source `stdlib/oscillators.ln::pm_sine(frequency, index, modulation)` использует общие `f64` phase/math primitives, checks-before-phase, полный finite `Sig` domain и explicit delayed feedback без новых Kernel operations; полный functional и performance DoD завершён. ADR 0046 принимает расширенную архитектуру 8C: compile-time generics, runtime structured payload, bounded `Seq`/`Store`/`Timed`, bounded CFG folds/each, current/future events, Engine EventId/per-store sequence, policies, event/control rollback, bounded trace, frequency-based notes, trigger APIs и source reset. Production 8C.2–8C.7 завершены; следующий production подэтап — 8C.8. ADR 0047 принимает explicit generic syntax, bounded values и fixed logical ABI/resources и реализован для production 8C.2; ADR 0048 — bounded CFG folds/each и selected-arm runtime match для production 8C.3; ADR 0049 — zero-based EventId/sequence, uniform mutation accounting и first-touch event/control rollback для production 8C.4–8C.5; ADR 0050 — dispatch-staged host policies, original-at watermark, bounded report и deterministic trace order для production 8C.4–8C.5; ADR 0051 — explicit-idle source notes, position automation, trigger APIs и source/Engine reset для последующих 8C.6–8C.7. ADR 0052 реализует current-event execution/offline host boundary в 8C.4, ADR 0053 — общие scheduler descriptors, pending storage, result scratch и execution в 8C.5. ADR 0054 принимает и реализует для 8C.6 compile-time `(T) => U` parameters, eager structured `select_value`, явный `wide_u64` и resettable phase; canonical stdlib algorithms и acceptance завершены. ADR 0055 принят и реализован для 8C.7: canonical source pattern sequencer использует dedicated schedulers, bounded playback/NoteId Stores, typed Cancel/Reset/Restart и materialized note/automation reset streams без новых Kernel operations; functional/resource/allocation acceptance и scoped supported Engine benchmark завершены. ADR 0056 принят для bulk scheduler due-prefix dispatch и ordered append fast path в общем `EventState` без изменения semantics. ADR 0057 отклонён по measurements и откачен. ADR 0058 принят для review hardening внутри 8C.8 (origin parity, verifier/budget integrity, host policy/report унификация, `(T) => U` inference/read-only, idle Store writes и fake-realtime trace/report getters); текущий подэтап — **8C.8**.

### 5.11. Детерминированная компиляция и случайность

Одинаковые логические входы обязаны давать одинаковый компиляторный результат:

```text
source files с logical names
+ dependency contents
+ language/config version
+ explicit render seed, когда появляется random
= deterministic result
```

Не должны влиять:

- абсолютный путь проекта и current working directory;
- порядок directory listing;
- hash randomization и недетерминированный порядок обхода `HashMap`;
- системное время, timestamp, hostname, locale и текущий пользователь;
- network availability;
- адреса Rust-структур, random UUID и случайные `NodeId`.

Перед сериализацией или выводом коллекции diagnostics/artifacts сортируются по явному стабильному ключу. Timestamp не включается в patch artifact по умолчанию. Повторная компиляция проверяется в одном process и в разных processes.

Random/noise получает явный seed и стабильную stream identity по ADR до реализации соответствующего узла. Звук не должен зависеть от `NodeId`, номера инструкции, memory address, inlining, optimization или порядка обхода графа. `SourceId` также не является random seed и не влияет на звук.

### 5.12. Границы будущей экосистемы

Следующие артефакты не смешиваются:

| Артефакт | Основной контракт |
|---|---|
| Source library | Исходные функции/типы/константы, компилируемые вместе с программой; совместимость определяется исходным API и lockfile содержимым |
| Project | Локальные modules, dependencies и main/instrument на desktop compiler |
| Instrument | Явный entry point, inputs/outputs, parameter descriptors, presets, capabilities, resources и reference render |
| Preset | Значения параметров по stable parameter IDs и ссылка на совместимый instrument; не меняет граф |
| Device package | Отдельно версионируемый verified bytecode с VM/capability/resource metadata для ограниченной VM |
| Native host extension | OS-specific машинный код только в отдельном privileged формате, не в обычном source package |

Различаются **language version**, **bytecode/VM version**, **package version** и **compiler version**. Совпадение чисел не доказывает совместимость. Source library не имеет отдельного stable binary ABI и не считается автоматически пригодной для устройства.

Будущий `ParameterDescriptor` содержит stable parameter ID, display name, тип, default, domain, unit, smoothing policy, group и documentation. Preset ссылается на ID, а не позицию; host automation и hardware controls используют одну модель; изменение smoothing не перестраивает граф и не вызывает allocations в audio steady-state. Annotation syntax и UI сейчас не добавляются.

Capabilities описывают требования runtime, а language features — требования frontend. Каждый новый IR op получает capability classification до появления limited targets. `TargetDescriptor` будущего target задаёт supported VM versions/capabilities, sample rates, nodes, state bytes, voices, delay memory, channels и realtime constraints без разбросанных `if is_embedded`.

Для restricted target resource analysis обязан дать точное значение или доказуемый верхний предел nodes, state slots/bytes, audio buffers, delay memory, voices, event queues и channels. Программа без доказуемого лимита отклоняется diagnostic до исполнения, а не доводится до OOM. Полный resource analysis не входит в Beep, но ресурсы не скрываются в глобальных runtime services.

Обычный source package не имеет install scripts, shell, сетевого или произвольного файлового доступа, native libraries, top-level host side effects и права отключать verifier/limits или менять compiler options проекта. Локальная разработка не требует registry. Порядок будущих этапов: multi-file project → modules/exports → local path packages → manifest → lockfile/content hashes → reproducible offline builds/cache → read-only registry → publishing → device distribution.

API compatibility и render compatibility проверяются отдельно. Изменение DSP algorithm, random streams, event ordering, smoothing или optimizer behavior не маскируется под internal refactor; instrument фиксирует dependencies, reference render и явные числовые tolerances. Подробные roadmap, package security и test matrix находятся в документе подготовки к экосистеме и не разрешают реализацию раньше отдельных этапов.

Минимальные modules и начальная source stdlib входят в Core 0.1.0 через 7A/7C/7G. Local packages, lockfile, registry и device distribution остаются post-0.1; их прежняя последовательность не должна задерживать module identity и importable source algorithms.

### 5.13. Kernel, source stdlib и external libraries — цель 7C

Цель — не минимальное число строк Rust любой ценой, а минимальный **semantic kernel**, поверх которого algorithms можно читать, заменять и проверять. Перенос на Linen обязателен только там, где он естественно сохраняет типовую и numeric semantics, resource bounds и приемлемую производительность.

| Слой | Кандидаты | Критерий размещения |
| --- | --- | --- |
| Kernel / intrinsics | Арифметика и numeric conversions, signal representation, static topology, explicit feedback, bounded delay/state access, stereo/output layout, events/voices/probes primitives, target-specific operations | Без primitive невозможно или неоправданно сложно выразить семантику; либо fused/target operation необходим для доказанного numeric/performance contract |
| Source stdlib `.ln` | `gain`, `mix`, `pan`, routing, naive oscillators, PolyBLEP, filters, envelopes, FM operators/algorithms и их альтернативы | Algorithm полностью выражается через public language semantics и проходит analytic/differential/resource/performance acceptance |
| Native optimized implementation | Fused oscillator/PM, vectorized filter или target intrinsic | Оптимизация доказанного bottleneck; сохраняет observable contract и проверяется против source/native reference |
| Host/external | WAV, audio devices, MIDI, VST3, FFT/windowing для UI, GUI, storage, GPIO | I/O, host integration или analysis, а не обязательная часть source DSP language |

Этап 7C MUST содержать inventory каждого существующего builtin: текущая реализация, observable contract, state, numeric representation, использование, candidate layer, migration oracle и performance risk. Классификация принимается по каждому primitive, а не разовой декларацией.

Специальные случаи:

- `phasor`, `sine` и PM нельзя переносить до numeric gate §5.15;
- `noise(seed)` переносится в `.ln` только при достаточных unsigned/bitwise/state primitives и доказанном deterministic stream; иначе остаётся Kernel primitive;
- ADSR переносится в stdlib только если event/state semantics не требует скрытых runtime-костылей;
- FFT и spectrum UI SHOULD реализовываться в analysis/host layer;
- WAV/MIDI/audio/VST не становятся `.ln` stdlib ради dogfooding.

Решение 7C фиксируется ADR 0025 и полным `docs/development/dsp-inventory.md`. Inventory сопоставляет каждый builtin и базовый semantic primitive с фактической реализацией, observable contract, state, numeric representation, existing usage, candidate layer, independent oracle и performance risk. Для source candidates дополнительно обязательны native baseline, exactness/tolerance, reset/error и performance acceptance method из inventory.

Начальный public layout — `stdlib/mixing.ln` с реальными `gain(input, amount) = input * amount` и `mix(a, b, balance) = a * (1 - balance) + b * balance`. Source set импортирует его явно как `use "stdlib/mixing.ln" as mixing;`; путь является root-relative по §4.14. In-memory host явно предоставляет stdlib source в logical source-set root. Компилятор не добавляет sources сам и не выполняет filesystem/environment/current-directory lookup. Prelude остаётся builtin-only.

Начиная с corrective 7C.1 CLI содержит canonical stdlib registry через compile-time embedding; начальный registry состоит только из `stdlib/mixing.ln`. CLI возвращает embedded content независимо от physical entry location и не ищет stdlib в parent directories, current working directory, environment или install paths. Весь CLI `stdlib/**` namespace зарезервирован: byte-identical regular file canonical module допустим и используется как embedded source, а differing file, directory, symlink либо local path без embedded counterpart получает source-free `E2204` с exit `2`. Unknown path без local conflict получает обычный `E2201`. Regular canonical file сравнивается не более чем на один byte сверх embedded length; host I/O failures остаются `E5000`. Local override и silent precedence отсутствуют; alternatives используют другие explicit paths вне reserved namespace. Stdlib живёт в том же repository и версионируется вместе с Core; отдельный package/binary ABI и registry не создаются.

Native `gain`/`mix` descriptors остаются baseline. Их source implementations являются dual path уже в 7C, но canonical switch и возможное native deletion выполняются только по 7G acceptance. Same-name functions разрешены по §4.5, поэтому explicit `mixing.gain`/`mixing.mix` не требуют временного vocabulary или hidden replacement.

Alternatives выбираются explicit module paths/aliases. Текущий единственный numeric/backend profile `core-portable` определён §5.15/ADR 0024 и не имеет публичного selector. Будущая optimized implementation выбирается явной compile-time configuration и включается в executable/verification metadata при фактической реализации corresponding API; placeholder profile fields не добавляются.

Для последующих этапов Kernel обязан предоставить либо явно обосновать source-level primitives: 8A — sample-accurate gate/event input, envelope segment/time state, checked parameters, retrigger/interruption и per-voice reset; 8C — compile-time generic event forms, finite structured layouts, fixed `Seq`/`Store`, checked `Timed` positions, bounded CFG iteration, typed streams/schedulers, explicit order/identity, rollback и bounded observability; 8D — initialization-time voice capacity, fresh state, deterministic allocation/release/stealing и voice identity; 9A — pass-through probe identity, names/metadata и preallocated diagnostic capture. Source ADSR не может скрывать недостающие runtime semantics через host callbacks, graph rebuild или посемпловый function call. Точные names/signatures принимаются соответствующими этапами.

### 5.14. Dual-implementation migration и alternatives — этап 7G

Перенос algorithm в stdlib, canonical switch и удаление native — три отдельных решения. Пользователь выбрал максимальную source migration при сохранении numeric/resource/performance contracts. Целевой module layout по ADR 0031:

```text
stdlib/constants.ln              # общие математические и algorithm-specific numeric constants
stdlib/mixing.ln                 # gain/mix/pan
stdlib/oscillators.ln            # sine/phasor/naive/PolyBLEP
stdlib/filters.ln                # one-pole/RBJ lowpass
stdlib/random.ln                 # SplitMix64
stdlib/native/{mixing,oscillators,filters,random}.ln
```

`stdlib/constants.ln` экспортирует общие numeric constants, используемые canonical source modules через обычный root-relative explicit import. Модуль содержит только static `Float`/`U64` values и не имеет state или runtime side effects. Перенос литералов в него сохраняет точные значения, порядок floating-point operations, samples/PCM и diagnostics; он не добавляет implicit prelude.

Modules появляются только с реальными implementations. Source/native family exports имеют одинаковые names/signatures; A/B comparison использует разные explicit imports/aliases. `stdlib/native/mixing.ln` является первым механическим baseline wrapper. Embedded CLI registry включает только фактически существующие canonical files и сохраняет ADR 0026 conflict behavior. Prelude остаётся builtin-only; hidden redirects, monkey-patching и import-order semantics запрещены.

Для каждого algorithm порядок MUST быть следующим:

1. зафиксировать observable/native baseline: samples, state transitions, reset, errors, resource use;
2. добавить `.ln` implementation и явный import;
3. сравнить native/source на analytic vectors и fixed-seed differential corpus с independent expected;
4. проверить partitions, reset, repeated process, nonfinite behavior, fresh/shared state и debug stripping;
5. проверить typed verifiers, optimized/unoptimized parity, resources и zero new steady-state allocations;
6. измерить compile/create, VM-only и offline end-to-end performance native/source с `None` и `Baseline` раздельно;
7. переключить canonical public examples только после numeric/resource/performance acceptance;
8. удалить native production path лишь отдельной задачей с пользовательским подтверждением, independent test-only oracle и отдельным compatibility решением.

Historical 7G делился на implementation slices 7G.0–7G.5 (harness, typed base, oscillators/pan, filters, U64/random, final inventory). Эти внутренние labels относятся к завершённому 7G и не совпадают с последующим corrective roadmap 7G.1–7G.6. U64 не блокирует float migration; 8A–9C не реализуются попутно.

Canonical comparison сопоставляет одинаковые optimization modes. Historical 7G использовал regression budget zero new steady-state allocations, no delay-memory/logical-state changes, checked typed resources и не более 5% median VM-only/end-to-end regression; его per-algorithm decisions остаются historical evidence. Начиная с corrective 7G.2 universal native/source 5% больше не является migration/deletion law: ADR 0037 требует correctness/resource gates всегда, absolute realtime/offline stress и same-source regression для последующих canonical/deletion decisions, а native/source ratio публикует как diagnostic target. 7F no-register-growth сохраняется для optimizer on/off одной implementation; native/source typed register/physical feedback-slot counts могут отличаться и публикуются с resource deltas. Timing methodology — §10.2.

После historical slices зафиксированы `migrated`, `retained native` либо `deferred`; эти записи не переписываются. Big-bang cleanup и субъективная похожесть звука не принимаются. Новый pre-8A roadmap последовательно требует 7G.3 record/RBJ, 7G.4 общий kernel/backend, 7G.5 canonical source всех inventory algorithms и 7G.6 native deletion с explicit-import break. Любое удаление unqualified builtins остаётся сознательным compatibility break и запрещено до полного 7G.6 DoD.

### 5.15. Numeric/phase decision gate — обязателен в 7C

До переноса oscillators/PM в `.ln` и до удаления соответствующего native path этап 7C обязан завершить отдельный numeric ADR. Существующую точность `f64` phase нельзя случайно понизить через `phasor → Sig<f32> → sin_phase`.

ADR обязан сравнить минимум:

- полноценные `f64` signals/state;
- отдельный `Phase`/phase representation с checked conversions;
- fused PM/oscillator intrinsic;
- parameterized/generic numeric representations;
- разные target numeric profiles при сохранении явно заявленного contract.

Выбор обязан определить representation и диапазон phase, conversions, accumulation/wrap, `2π`, sample rate arithmetic, audio output conversion, NaN/Inf policy, reset/retrigger, deterministic profile, analytic tolerances и допустимость platform-specific optimized paths. До этого решения `f32` compatibility и «всё написано на Linen» не имеют приоритета над звуковой корректностью.

Решение 7C — ADR 0024: сохраняются runtime `Sig = f32` и независимая oscillator `f64` phase в периодах `[0, 1)`. В 7C ownership phase и oscillator/PM intermediate arithmetic оставался в fused/native Kernel, а source ownership требовал нового ADR. ADR 0030 в 7G разрешает source composition через общие `phase: Sig → Sig64`, typed math и generalized feedback, сохраняя запрет narrowing и exact recurrence. ADR 0045 выбирает source `pm_sine` для 8B без смены numeric base; generic `Signal<T>` по-прежнему не добавляется.

На каждом frame output предшествует update. Runtime frequency сначала проверяется и преобразуется `f32 → f64`, validated `u32` sample rate — точно в `f64`; `phase_step = frequency / sample_rate`, `next_phase = (phase + phase_step).rem_euclid(1.0)`. Sine использует `sin((2.0 * f64::consts::PI) * phase)` и один final `f32` conversion. Source `stdlib/oscillators.ln::pm_sine(frequency: Sig, index: Sig, modulation: Sig): Sig` в 8B использует `phase_deviation = f64(index) * f64(modulation)` в radians peak phase deviation, `angle = (2.0 * f64::consts::PI) * phase + phase_deviation` и `sin(angle) as f32` по ADR 0045.

Все numeric inputs PM проверяются на конечность в порядке `frequency → index → modulation` до output/state update; ошибка `E4001` содержит absolute frame и не меняет state. Source function выполняет отдельные `ensure_finite32` checks до `phase`, а primary/secondary origins определяются §4.10. Создание instance/voice, reset и базовый retrigger начинают phase с `0.0`; free-running/phase-preserving retrigger требует отдельного контракта. VM poison/reset остаётся неизменным.

Канонический profile называется `core-portable`. Одинаковый artifact/config/event sequence сохраняет operation order и state transitions на одном target/profile; bitwise equality transcendental output на всех CPU/OS не обещается. Portable analytic audio использует существующий `abs_tol = rel_tol = 2e-5`; pure arithmetic/conversions, diagnostics и state/frame indices сравниваются точно по независимому contract. Same-target implementations с одинаковым operation order обязаны совпадать bitwise. Fast-math, implicit reassociation/narrowing и block-sized phase updates запрещены. Platform optimized path допускается только через явный profile/config, analytic/differential/partition/reset/nonfinite/resource acceptance и benchmark с записью в artifact/verification metadata.

### 5.16. Минимальная module system — этап 7A

Modules входят в Core 0.1.0, потому что source stdlib и независимые algorithm libraries без них не имеют практической границы. Пользовательский syntax, visibility, paths, prelude и evaluation определяются §4.14 и ADR 0022. Минимальный architecture scope:

- multi-file `ModuleSourceSet` с одним явным entry module и typed compilation-local `ModuleId`;
- explicit exports и namespace imports с обязательными aliases; private declarations недоступны importer;
- builtin-only prelude и обычный resolver для будущих explicit stdlib imports, без скрытого stdlib resolver;
- deterministic canonical module identity, root-relative `stdlib/**` и resolution order/diagnostics независимо от filesystem/supplied-source enumeration и importer directory;
- `SourceMap` покрывает каждый loaded module; `SourceId`/spans и inner-to-outer origins работают через module boundaries;
- missing modules, cycles, duplicate exports/names и invalid paths получают bounded source-aware diagnostics по §6.2;
- source/token/AST/module-count/module-depth budgets действуют на весь loaded graph суммарно по §10.1;
- repeated compilation одного source set даёт structurally equivalent typed artifact и одинаковую diagnostics ordering;
- compiler core работает с supplied module sources; CLI/host владеет filesystem loading и bounded host reads;
- unused supplied files не загружаются. Все loaded modules проверяются semantically, но import без фактического использования не создаёт IR/state.

Loading начинается с entry и выполняет DFS по imports в source order. Entry получает ModuleId и SourceId 0; новые loaded modules получают индексы в entry-first pre-order. Повторный canonical target использует существующие IDs. Parse/load fail-fast order совпадает с этим DFS. Semantic checks выполняются dependency post-order DFS с imports в source order, entry последний. Поэтому порядок supplied files не влияет на IDs, resolved symbols, diagnostics или artifacts.

Core MAY предоставлять explicit source-provider boundary для host loading, но parser/resolver/type checker/lowering не вызывают filesystem напрямую. Missing canonical dependency является source diagnostic; другие host I/O failures не маскируются под missing module. CLI logical root — parent entry file, canonical logical paths используют `/`, а absolute physical paths не попадают в semantic artifacts. CLI stdlib registry является embedded и описан §5.13; local conflict является source-free host error `E2204`, а не missing module.

Diamond imports не создают неявное глобальное состояние. First-use instantiation, eager roots и sharing определяются §4.14. Модули не имеют скрытых top-level host side effects. DoD включает минимум две независимые `.ln` libraries и entry program, source-order differential, cross-file origins и real CLI scenarios.

Package versions, remote registry, lockfile, build scripts, conditional compilation и stable package ABI НЕ входят в минимальный этап. Подготовительный scaffold был заменён production-реализацией; фактический полный DoD зафиксирован в §9 и stage document 7A.

### 5.17. Baseline optimizer — этап 7F

В 0.1 нужен не максимально оптимизирующий compiler, а небольшой correctness-first набор преобразований, который делает композиционный `.ln` DSP практичным. Этап реализует отдельные slices:

- finite scalar constant folding/compile-time hoisting с исходным порядком каждой `f64` operation;
- dead-node elimination как compaction вновь unreachable pure nodes с сохранением всех eager roots/output и state effects;
- CSE только доказанно чистых computations; stateful calls, `Pan` runtime check и fresh per-call state нельзя объединять;
- buffer lifetime analysis/reuse без same-instruction aliasing и с отдельными dedicated outputs;
- minimal constant-rate inference для explicit `Float`/lift, scalar forwarding и lift elimination через существующие typed operands.

`CompileConfig.optimization` имеет `OptimizationLevel::{None, Baseline}`; default — `Baseline`. `None` сохраняет unoptimized graph/codegen как differential oracle. Прямые lowering/codegen entry points остаются низкоуровневыми test seams, а configured single/module/executable compile применяет выбранный режим.

Каждый lowered `NodeOp` классифицируется как `Pure`, `Checked`, `Stateful` или `StateMutation`. Только `Pure` участвует в CSE/compaction. Phase oscillators, noise, filters, delay и feedback read являются `Stateful`, feedback write — `StateMutation`, `Pan` — `Checked`; независимые состояния не сливаются даже при одинаковых аргументах или seeds.

Scalar folding заменяет operation на `ConstFloat` только при finite результате, сохраняет signed zero и не выполняет reassociation. Audio arithmetic не сворачивается и не переводится в `f64`. CSE использует deterministic typed keys и bitwise constant identity, сохраняет первый canonical representative и его origin. Число/порядок roots не меняются; source binding не считается dead только потому, что main output от него не зависит.

Constant-rate slice не вводит general control-rate scheduler. Scalar forwarding выполняет тот же `f64 → f32` cast у consumer, что и исходный `Lift`; audio-only `NegAudio`, `MakeStereo` и output получают materialized lift. Buffer reuse строит deterministic `[definition, last_read]` intervals для sample-major instruction order, запрещает dst/src alias в одной instruction, сохраняет различные stereo destinations и не переиспользует dedicated output registers.

Каждое преобразование MUST иметь verifier invariants, optimized/unoptimized differential corpus, partition/reset/nonfinite tests и benchmark. Verifier запускается до и после каждого pass. Optimizer не должен превращать `NaN` в другой diagnostic, менять SourceId/spans/label order или sample index первой ошибки, сливать независимые oscillator/filter/delay/feedback states или удалять будущий observable probe только потому, что main output от него не зависит.

Optimized/unoptimized mono/stereo samples и PCM/WAV bytes на одинаковых sources/config/partitions сравниваются bitwise; reset и random streams повторяются точно. Diagnostic code/kind, SourceId, primary/secondary spans и порядок labels совпадают, первый error frame сохраняется. `NodeId`, instruction/register/state indices могут меняться и не являются observable identity. Существующий audio tolerance применяется к independent transcendental/reference comparisons, но не к optimized/unoptimized парам.

Transforms внедряются маленькими independently verified slices. Измеримая польза — уменьшение nodes/instructions/registers либо воспроизводимое timing improvement; отсутствие пользы является причиной не включать transform в `Baseline`. Benchmark отдельно измеряет compile/create, VM-only steady-state и offline end-to-end на representative stdlib/DSP graphs. Regression budget до historical 7G: zero new steady-state allocations, отсутствие роста state/delay/audio-register resources и не более 5% median VM-only/end-to-end regression на representative corpus; последующие source migration/deletion gates определяются ADR 0037.

Corrective 7G.2 удаляет экспериментальный `FusedBlock` из `Baseline`: nested list grouping не уменьшал arithmetic, per-node buffer traffic или dynamic dispatch и потому не соответствует требованию измеримой пользы. Typed CSE/forwarding/reuse и lazy selected-region semantics сохраняются и проверяются независимо по ADR 0035. Общая производительность source graphs решается через bufferless `FrameKernelIr`/backend decision в 7G.4, а не новыми nested enum wrappers.

SIMD, JIT, AOT, полный loop/vector optimizer, reassociation, audio constant folding и general control-rate execution не входят в baseline. Подробности и rejected alternatives — ADR 0029.

### 5.18. Structured graph construction — этап 7B

Архитектура 7B ограничивается syntax/sema/graph-construction lowering и не добавляет runtime structured data:

```text
Tokens/AST: TypeDecl, Constructor, Match, Pattern + SourceSpan
      ↓
Typed AST: TypeId / VariantId / FieldId / BindingId
           resolved constructors, typed patterns, explicit arm lifts
      ↓
Graph construction: GraphValue<NodeId>
           primitive leaf / ordered record fields / known variant tag
      ↓ selected arm only; containers/tags erased
Существующий canonical DAG → bytecode → block VM
```

- `SymbolStorage` владеет deterministic type/variant/field definitions вместе с прежними binding/function symbols. `Scopes` разрешает local/module names без глобального строкового namespace; typed artifacts сохраняют resolved IDs и все source spans.
- AST/Typed AST различают type declarations, constructor expressions, match arms и patterns. `TypedPattern` хранит resolved constructor/field/binding IDs. `TypedExprKind::Match` сохраняет все typed arms для diagnostics и последующих checks, хотя lowering выбирает один.
- Концептуальное `GraphValue<T>` содержит `Scalar(T)`, ordered `Record` fields либо `Variant { variant: VariantId, fields }`. В evaluator `T` представляет Known/DependsOnParameters primitive values; в lowering — `NodeId`. Точные нестабильные Rust-сигнатуры определяет человек, но ordered source evaluation, sharing и erased tags обязательны.
- Existing `NodeOp`, `ValueType`, `Instruction`, VM state и output layout не расширяются structured variants. Type declarations сами не создают roots. Eager leaf roots и дополнительные scrutinee/receiver roots определяются §4.6.
- Exhaustiveness/unreachable analysis использует pattern-matrix usefulness над resolved nominal constructors. Record constructor специализируется в ordered payload columns; variant constructor — в tag и payload columns; wildcard/binding не создаёт constructor constraints. Primitive nested fields не имеют constructor patterns и покрываются wildcard/binding.
- Алгоритм MUST NOT материализовать Cartesian product всех вложенных configurations. Каждый посещённый matrix cell, включая synthesized wildcard/specialized cells, заранее расходует один `PatternLimits.max_analysis_steps`. Превышение до следующего analysis allocation — `E2306` на полном match. Analysis выполняется один раз на checked match, а не на каждый concrete call; выбор известного arm при конкретизации не повторяет exhaustiveness.
- `CompileConfig.patterns = PatternLimits { max_analysis_steps: 100_000 }`. Ноль разрешает только analysis без matrix cells; любой первый cell отклоняется `E2306`. Exact/over tests используют явно посчитанный одноклеточный case. Existing parser depth/node/token и function expansion budgets сохраняются и не суммируются с pattern steps как будто это один ресурс.
- Все analysis collections имеют deterministic declaration/source order; `HashMap` iteration не определяет diagnostic, missing witness, IDs или graph. User input отклоняется diagnostic, а не panic/stack overflow/unbounded matrix growth.
- Подготовительный scaffold может содержать только десять entry-point заглушек, перечисленных в stage/task documents 7B. Старые programs не проходят через них. Все заглушки удаляются до production acceptance.

Подробности и rejected alternatives — ADR 0023. Общие архитектурные инварианты ADR 0004/0007/0012/0022 сохраняются; будущие numeric/Engine/optimizer decisions этим этапом не принимаются.

### 5.19. Typed wide/word execution — этап 7G

ADR 0030 расширяет существующий typed pipeline без generic numeric system и stable bytecode ABI:

- `sema::Type` и IR `ValueType` получают `Sig64`, `U64`, `Bool`; Typed AST явно хранит literals/conversions и typed feedback. `BuiltinId` новых primitives добавляется после существующих IDs, поэтому прежняя descriptor identity сохраняется.
- `ResourceModel` дополнительно различает `wide_registers`, `word_registers`, `predicate_registers` и фактический typed state. IR `NodeOp` получает constants/conversions/math/compare/select/phase/word operations; существующие arithmetic/feedback variants используют result type для выбора execution representation.
- Bytecode получает отдельные zero-based `WideRegister` (`f64`), `WordRegister` (`u64`) и `PredicateRegister` (`bool`) index spaces и соответствующие count fields. Старые scalar/audio/output layouts не меняются. Typed operands не допускают неявного mixed-width use.
- Verifier проверяет диапазоны/инициализацию всех register banks, result/input types, state ownership и ровно один read/write для typed feedback. Повреждённые instructions отклоняются до VM allocations/dispatch; origin verifier сохраняет все новые spans.
- VM preallocates wide/word/predicate Vec buffers и typed states при создании. `max_vm_memory_bytes` включает Vec headers и `block_size × size_of::<f64/u64/bool>()` payloads новых banks; checked arithmetic/capacity rules и zero steady-state allocations сохраняются. Reset детерминированно очищает registers и восстанавливает initial state.
- Optimization classification: pure constants/conversions/math/compare/select, checked `ensure_finite*`/`phase_step`, stateful `phase`/feedback read, mutating feedback write. CSE использует typed keys; первый scaffold MAY не добавлять новые pure keys, но не должен классифицировать checked/stateful operation как удаляемую pure. Folding разрешён только exact operation без изменения error order; U64 folding строго wrapping.
- `None` и `Baseline` сравниваются bitwise по samples/PCM и точно по diagnostics/first error. Native/source exactness определяется ADR 0030, а independent transcendental tolerance остаётся прежним.

Подготовительный scaffold ограничивается четырнадцатью entry-point заглушками из task/stage documents 7G. Старые programs не проходят через них; все заглушки удаляются до production acceptance соответствующих slices.

### 5.20. Source-first execution и explicit-import break — corrective roadmap 7G.2–7G.6

Source-first граница сохраняется: oscillator waveforms, routing/pan, filters, random algorithms и последующие effects развиваются как source libraries; Kernel содержит общие numeric/execution/state primitives. Новый algorithm variant не должен требовать собственных `BuiltinId`, `NodeOp`, bytecode instruction и VM match arm. Typed primitives ADR 0030, dual source/native modules и independent analytic/differential oracles сохраняются до отдельной финальной миграции.

**7G.2** удаляет только неудачный `FusedBlock` и стабилизирует lazy semantics по ADR 0035. **7G.3** отдельно добавляет atomic flat record feedback с `Step.output`/`Step.next` и source RBJ candidate без biquad-specific intrinsic. **7G.4** строит общий bufferless scalar `FrameKernelIr` и выполняет time-boxed safe interpreter/Cranelift decision spike по отдельному ADR 0036. **7G.5** делает выбранный backend supported execution path с explicit configuration/reference fallback, переводит все inventory algorithms в canonical source и проходит absolute/same-source budgets. **7G.6** последним переносит native algorithms в independent test-only oracles, удаляет public algorithm builtins/native mirrors и выполняет explicit-import breaking change/pre-8A acceptance.

`FrameKernelIr` является целью 7G.4, а не реализованной функциональностью 7G.2. Он обязан представлять typed SSA/virtual scalar `f32`/`f64`/`u64`/`bool` values, explicit acyclic/branch control flow для pure lazy regions, ordered checked/stateful effects, preallocated scalar/record/delay state layout, origin side table и checked resources. Stereo остаётся двумя `Sig` channels. В отличие от текущей block VM, промежуточные arithmetic temporaries не получают отдельные `Vec` buffers и per-sample register writes; nested `FusedBlock` не воссоздаётся. Один lowering обслуживает любой поддерживаемый source graph без algorithm-specific compiled functions.

Reference VM остаётся portability fallback и execution oracle. Core `ExecutableProgram`/Engine/CLI constructors сохраняют reference default. Отдельный supported Cranelift adapter использует нестабильный owned `EngineExecutor` contract и предоставляет `ExecutionBackend::{Auto, Reference, Cranelift}`: default `Auto` выбирает Cranelift на `x86_64-unknown-linux-gnu` и reference VM на остальных targets, а explicit `Cranelift` вне supported target возвращает ошибку. Backend errors не вызывают скрытый fallback. В 7G.6 legacy algorithm instructions и их expansion удалены; canonical source сразу использует общие scalar/state operations `FrameKernelIr` без вызовов native DSP. Hidden per-algorithm redirect запрещён. Все consumers одного kernel IR сохраняют eager roots/left-to-right effects, lazy selected-only control flow, checked failures до запрещённого state mutation, atomic record commit, absolute diagnostic frame/origins, poison/reset и state isolation. Compilation/executable creation/helper resolution завершаются до audio steady-state; callback не компилирует, не загружает code, не выделяет память и не выполняет blocking I/O. Подробности constructor/default/dependency и legacy expansion — ADR 0039.

`OptimizationLevel::None` остаётся semantic baseline. Same-target bitwise parity обязателен там, где source/native или optimizer paths сейчас bitwise; существующий independent transcendental tolerance не расширяется. `u64` overflow строго wrapping, `narrow`/`narrow_u64`, nonfinite behavior и checked Rust math helpers не меняются без independently доказанного equivalence contract. Fast-math, reassociation, FMA contraction и numeric width changes ради benchmark запрещены. Core crate сохраняет `forbid(unsafe_code)`; возможный optional unsafe compiled adapter требует отдельной ADR/security границы и не разрешён в 7G.2.

В 7G.6 algorithm-specific builtins `sine`, `phasor`, naive `saw`/`square`/`triangle`, `gain`, `mix`, `pan`, `noise`, PolyBLEP pair и оба lowpass filters удаляются из descriptors/lowering/bytecode/VM/production DSP вместе с public native mirrors. Их old unqualified calls получают обычный `E2102` на callee; source prelude и compiler redirects запрещены. Programs обязаны импортировать canonical source modules явно. Expected SourceIds/spans обновляются per-fixture при миграции, breaking change записывается в changelog.

Kernel после миграции сохраняет arithmetic/conversions/math, compare/select/lazy select, phase/sample-rate, bounded delay, scalar/record feedback, stereo/output и execution/resource mechanics. Native numeric baselines существуют только в `test-support/reference` и не вызывают production code. Полный correctness/resource/allocation/backend suite, absolute stress budgets и same-source regression gates ADR 0037 обязательны до deletion; при любом no-go public compatibility сохраняется, deletion останавливается и 8A остаётся заблокированной. Подробности — ADR 0034/0035/0036/0037/0038/0039.

## 6. Внешние контракты

### 6.1. CLI

CLI scenarios:

```bash
linen check input.ln
linen render input.ln --output output.wav
linen render input.ln --output output.wav --sample-rate 48000 --block-size 128
linen render input.ln --output output.wav --max-seconds 3600 --force
linen run input.ln --output output.wav  # совместимый alias render
linen play input.ln --sample-rate 48000 --block-size 128  # continuous до Ctrl+C
```

Целевые команды, которые не реализованы и не должны объявляться работающими до соответствующих этапов:

```bash
linen inspect tokens input.ln              # цель 9C
linen inspect ast input.ln                 # цель 9C
linen inspect ir input.ln                  # цель 9C
linen inspect bytecode input.ln            # цель 9C
```

`check` остаётся source-checking сценарием, `render` — offline host, `play` — reference realtime host. Этап 7D вводит `render` как каноническую offline command. Существующий `run` сохраняется как alias с тем же parser, options, stdout report, diagnostics, WAV и exit codes; deprecation warning не добавляется. Этап 7E задаёт `play --sample-rate/--block-size` и continuous Ctrl+C lifecycle по §5.8.2/ADR 0028: source/DSP errors сохраняют exit `1`, host/config `E4006` — exit `2`, clean Ctrl+C — exit `0` с report. Declared duration и `--max-seconds` к play не применяются. Фактический implementation status фиксируется в §0/§9, а не выводится из наличия этого контракта.

Правила:

- `--output` обязателен для `render` и `run`;
- `--sample-rate` по умолчанию `48000`, допустимый диапазон `8000..=384000`;
- `--block-size` по умолчанию `128`. На этапе 2 допустимо любое ненулевое значение, представимое как `usize`, включая `1`, `3`, `64`, `128`, `256`; посемпловый interpreter не меняет алгоритм от block size. С появлением VM допустимый диапазон уточняется её контрактом, но обязан включать перечисленные значения;
- `--max-seconds` по умолчанию `600`, принимает `u64` и переопределяет защитный лимит длительности; `0` допустим и запрещает любой положительный render;
- некорректные numeric values для `--sample-rate`, `--block-size` и `--max-seconds` — source-free `E4000` с exit code `2`; отсутствующие/duplicate options и unknown flags — обычная usage error с exit code `2`;
- `--force` требуется для перезаписи существующего файла; попытка перезаписи без него — `E5000` с exit code `2`;
- успешный `check` ничего не печатает;
- успешный `render`/`run` печатает в stdout короткий report: output path, samples, sample rate и duration;
- diagnostics идут в stderr, machine-readable output и `inspect` — в stdout;
- на этапах 1 и 1A `check` выполнял только lexer, parser и структурные проверки из §4.3. Начиная с этапа 2 `check` также выполняет name/type/duration checks с sample rate 48 000 Гц, но не применяет protective max-seconds и не создаёт Engine;
- ошибка исходника, типов или рендера даёт exit code `1`; ошибка использования, конфигурации `E4000` или чтения UTF-8 файла — exit code `2`, файловая ошибка использует `E5000`;
- человекочитаемая source diagnostic содержит код, logical source name и 1-based line/column primary span; однофайловый CLI использует `file_name`, а не absolute/canonical path. Файловая `E5000` может содержать фактический путь как host I/O diagnostic. Source-free `E4000`/`E5000` не получают искусственный span. Полное оформление не является стабильным snapshot-контрактом;
- module source loading реализована в 7A без package CLI и новых flags. Entry CLI argument задаёт physical entry и logical root его parent; imports загружаются importer-relative через host provider с canonical paths §4.14. Missing dependency — source `E2201` с exit `1`; entry I/O и прочие dependency I/O failures — source-free `E5000` с exit `2`. Host читает каждый source в пределах оставшегося aggregate byte budget, не использует directory enumeration как semantic input и не переносит absolute paths в SourceMap. Parser/resolver logic остаётся вне `main`; `linen add/install/publish`, manifest и registry commands остаются post-0.1;
- человекочитаемый `inspect` не является стабильным snapshot-контрактом, если явно не указано обратное;
- `render`/`run` сначала пишет во временный файл в той же директории и переименовывает только после успешного завершения; temporary file удаляется при ошибке;
- после ошибки не остаётся видимого частичного `.wav`, а существующий destination не должен быть испорчен;
- CLI не исполняет компиляторную логику самостоятельно.

Exit codes:

| Код | Значение |
|---|---|
| `0` | Успех |
| `1` | Ошибка исходника, проверки типов или рендера |
| `2` | Ошибка использования CLI, source-free конфигурации `E4000` или файлового I/O `E5000` |
| `3` | Внутренний инвариант нарушен; это bug компилятора |

Пользовательская ошибка не должна приводить к panic и exit code `101` от Rust.

### 6.2. Diagnostics

Source diagnostic содержит:

```text
severity: Error | Warning | Note
code: стабильная строка E####
message: короткое основное сообщение
primary: SourceSpan + пояснение
secondary: ноль или более связанных SourceSpans
notes: дополнительные подсказки
sample_index: optional zero-based u64 для runtime diagnostics
```

`sample_index` обязан присутствовать у `E4001`, а после реализации 8C — также у source runtime `E4007`–`E4012`; у остальных текущих source diagnostics он отсутствует. Structured assertions не извлекают его из человекочитаемого текста. Source-free configuration (включая `E4013` invalid policy/resource/executor configuration) и host I/O errors используют собственные typed errors (`EventConfigError`, `VmCreateError`/`EngineCreateError` config/memory variants или `VmRuntimeError::Event` с `operation = None` для host/executor error) и не получают искусственный `SourceSpan` или `Diagnostic.sample_index`. В CLI source-free `E4013` конфигурационные ошибки выводятся как `error[E4013]: ...` с exit code `2` (не как internal exit `3`). Source runtime event diagnostic (`E4007`–`E4012`) на VM/safe/Cranelift имеет одинаковый primary `origin.primary` (полный offending operation call), `SourceId`, `sample_index` и secondary `inlined_from`; label не содержит raw Debug struct или внутренний instruction/operation index.

Каждый label сохраняет `SourceId`; offsets интерпретируются только внутри этого источника. `SourceMap` связывает span с `SourceFile` и его logical name. Одинаковые offsets и одинаковые logical names у разных synthetic sources в одной карте не смешивают diagnostics. Все label IDs передаются renderer вместе с создавшей их картой или её идентичной копией; IDs из независимых карт могут совпадать и не имеют проверяемого provenance. Lookup/rendering отсутствующего в карте индекса ID или offset вне UTF-8/source boundaries возвращает явную ошибку, а не panic или silently selected source. Foreign same-index ID находится вне контракта и не обязан давать typed error.

Категории кодов:

| Диапазон | Категория |
|---|---|
| `E1000–E1999` | Лексер и парсер |
| `E2000–E2999` | Имена, типы и языковая семантика |
| `E3000–E3999` | IR, bytecode и внутренние verifier |
| `E4000–E4999` | Конфигурация и runtime |
| `E5000–E5999` | CLI и I/O |

Начальный набор:

| Код | Ситуация |
|---|---|
| `E1000` | Неизвестный символ |
| `E1001` | Некорректный числовой литерал или duration |
| `E1002` | Превышен `max_source_bytes` |
| `E1003` | Незавершённый quoted module path literal |
| `E1100` | Неожиданный token |
| `E1101` | Отсутствует обязательный `;` |
| `E1102` | Превышен лимит вложенности выражения |
| `E1103` | Превышен лимит числа AST-узлов |
| `E1104` | Превышен `max_tokens` во время lexing |
| `E1105` | Превышен aggregate `max_modules` |
| `E1106` | Превышен aggregate `max_module_depth` |
| `E2000` | Повторная привязка имени |
| `E2001` | Неизвестное имя |
| `E2002` | Отсутствует `out` |
| `E2003` | Более одного `out` |
| `E2004` | Отсутствует или неверно расположен `render` |
| `E2100` | Несовпадение типов |
| `E2101` | Неверное количество аргументов |
| `E2102` | Неизвестная функция |
| `E2103` | Некорректная длительность |
| `E2104` | Compile-time деление на ноль |
| `E2105` | Нечисловой compile-time `Float` или значение, которое нельзя представить конечным `f32` при lift |
| `E2106` | Превышен лимит глубины или числа expression visits при инстанцировании пользовательских функций |
| `E2107` | Finite `noise` seed не является целым в `0..=2^53−1` |
| `E2108` | Finite `delay` seconds неположительны или округляются в ноль frames |
| `E2200` | Некорректный canonical module path |
| `E2201` | Imported module отсутствует в supplied sources |
| `E2202` | Цикл module imports |
| `E2203` | Обращение к private module member, включая type/constructor, либо private named type в exported structured API |
| `E2204` | Локальный source конфликтует с reserved embedded stdlib namespace CLI |
| `E2300` | Неизвестный named type |
| `E2301` | Неполный `match` / non-exhaustive pattern coverage |
| `E2302` | Unreachable pattern |
| `E2303` | Неизвестное record/payload field |
| `E2304` | Отсутствует обязательное record/payload field |
| `E2305` | Повторное record/payload field |
| `E2306` | Превышен `PatternLimits.max_analysis_steps` |
| `E2307` | Цель 8C: unsupported event/sequence payload layout |
| `E2308` | Цель 8C: invalid static sequence/event/store capacity |
| `E2309` | Цель 8C: event direction или operation type mismatch |
| `E2310` | Цель 8C: invalid fold/scheduler usage или recursive event type |
| `E2311` | Цель 8C: invalid event declaration/manifest identity |
| `E4000` | Некорректный sample rate, block size или numeric render option |
| `E4001` | NaN/Inf в audio parameter, на защищённом filter/delay/feedback transition, failed checked predicate `ensure` или на любом output channel |
| `E4002` | Переполнение длительности, sample/frame count или RIFF/PCM sizes |
| `E4003` | Превышен protective `max_output_seconds` |
| `E4004` | Превышен protective `max_delay_buffer_bytes` |
| `E4005` | Превышен `max_vm_memory_bytes` для non-delay VM working memory |
| `E4006` | Realtime device/backend configuration, stream lifecycle или fatal host error |
| `E4007` | Цель 8C: late event rejected |
| `E4008` | Цель 8C: out-of-order event rejected |
| `E4009` | Цель 8C: event current/pending capacity rejected |
| `E4010` | Цель 8C: sequence/store index out of bounds |
| `E4011` | Цель 8C: event/control mutation/rollback limit exceeded |
| `E4012` | Цель 8C: event identity/sequence exhausted |
| `E4013` | Цель 8C: invalid event policy/resource/executor configuration (source-free typed error, без Linen span и `Diagnostic.sample_index`) |
| `E5000` | Файловая ошибка |

Для 8C `E2307` указывает unsupported payload type annotation/constructor, `E2308` — invalid capacity argument, `E2309` — полный operation call или event declaration с wrong direction/type, `E2310` — recursive type либо invalid inline reducer/fold body, `E2311` — имя/declaration с invalid manifest identity. Source `E4007`, `E4009`, `E4011` и `E4012` получают primary полного offending emit/schedule/cancel/reschedule/clear/store operation call; `E4010` — полный seq/store get/set call. Host `E4007`–`E4009` не получают Linen span и содержат queue, original offending `at`, reason/policy и capacity, когда применимо. Source runtime `E4007`–`E4012` содержат absolute zero-based `sample_index`, resolved queue/scheduler/store identity, offending `at`/EventId/capacity/operation по применимости и inner-to-outer source chain. `E4013` является source-free configuration diagnostic; NoteId source exhaustion использует checked source `E4001`, а не переиспользует EventId identity.

После появления кода его смысл нельзя незаметно переиспользовать для другой ошибки. Точный текст можно улучшать, но snapshot обновляется осознанно и отдельным изменением.

Lexer и parser этапов 1 и 1A завершаются на первой ошибке без recovery. Primary `SourceSpan` выбирается детерминированно:

- `E1100` — неожиданный token, включая token с `SourceId`, отличным от ожидаемого в source-aware arbitrary token stream; на EOF — пустой span в конце соответствующего исходника;
- `E1101` — пустой span в начале token, на месте которого ожидался `;`, либо в EOF;
- `E1002` — source byte limit: в library API outcome сохраняет только prefix до последней UTF-8 boundary `<= max_source_bytes`, а primary — пустой span на конце этого prefix; на CLI host boundary возвращается source-free `E1002` с logical file name, фактическим лимитом и обнаруженным минимумом `max_source_bytes + 1`, поскольку полный source намеренно не читается и не добавляется в `SourceMap`;
- `E1102` — открывающий token nested expression либо binary/pipeline operator, который требует превысить лимит структурной глубины;
- `E1103` — token, с которого начинается AST-узел сверх лимита;
- `E1104` — первый token, включая EOF, который превышает lexing-time token budget; primary — полный span этого token;
- `E4005` — source-free ошибка превышения общего non-delay VM working-memory budget с requested/limit byte counts; renderer и CLI не относят её к internal compiler invariant;
- отсутствующий `render` — `E2004` с пустым EOF span; неверно расположенный `render` — `E2004` с primary span его keyword; объявление, которое следует за ранним `render`, указывается как secondary;
- отсутствующий `out` — `E2002` с primary span keyword финального `render`;
- повторный `out` — `E2003` с primary span второго идентификатора `out` и secondary span первого.

Структурные проверки выполняются после синтаксического разбора; сначала проверяется наличие и положение `render`, затем наличие и уникальность `out`. Поэтому пустой файл даёт `E2004`, а не `E2002`. Этот порядок и повторный результат не зависят от source physical path или hash randomization. Перед recovery/несколькими diagnostics их ordering получает отдельный явный контракт.

Семантические проверки также fail-fast и начинаются только после успешных structural checks. Top-level values/functions обрабатываются в порядке исходника. Duplicate name сначала проверяется среди предыдущих пользовательских declarations, затем value/body разрешается без текущего declaration в scope и только после успеха binding/function добавляется в storage. Поэтому self/forward value reference — `E2001`, self/forward callee — `E2102`, а duplicate на текущем declaration имеет приоритет над ошибками value/body. Parameters проверяются слева направо до тела; тело функции проверяется при declaration даже без вызовов. Вызов сначала разрешает callee (`E2102`), затем проверяет arity (`E2101`), затем аргументы слева направо. Feedback initial проверяется до введения self-name и body; binder/body затем образуют собственный scope по §4.8.6. После value проверяется аннотация binding; `render` проверяется последним.

Primary `SourceSpan` семантических diagnostics детерминирован:

- `E2000` — identifier повторного top-level binding/function/type/constructor/alias, feedback binder, parameter или local; identifier первого пользовательского definition — secondary, если он существует. Совпадение function name только с builtin descriptor начиная с 7C не является `E2000`: действует source-order shadowing §4.5;
- `E2001` — unresolved value identifier, включая self/forward reference, feedback self-name в initial/вне body и function name в value position;
- `E2102` — unknown/self/forward callee identifier или value binding в callee position; `E2101` — callee identifier известной функции с неверной arity;
- `E2100` в аргументе — expression аргумента; для user function соответствующая parameter annotation является secondary. При несовместимой обычной аннотации — value expression, annotation — secondary; для запрещённой явной `out: Float` — сама annotation. Если `out` аннотирован `Sig` или `Stereo`, а значение имеет другой audio type, primary — value expression, annotation — secondary. При несовпадении function result primary — итоговое body expression, return annotation — secondary. Sig initial у feedback отклоняется по primary initial expression;
- `E2104` — zero divisor expression; `E2105` — нечисловой literal/unary/binary expression, feedback initial либо lifted expression, чья checked `f32` conversion переполняется;
- `E2107` — полное seed expression `noise` с finite fractional, negative или out-of-range значением; если ошибка выявлена конкретизацией, primary остаётся в теле определения;
- `E2108` — полное seconds expression `delay` с finite non-positive или rounded-to-zero значением; `E4002` для delay frame overflow и `E4004` для превышения budget используют тот же primary;
- если `E2104`/`E2105`/`E2107`/`E2108`/`E4002`/`E4004` выявлены конкретизацией вызова, primary остаётся в теле определения, а secondary содержат full call spans активного стека от внутреннего к внешнему;
- `E2106` — полный direct/desugared pipeline call, чья конкретизация превысила depth/node budget; активные outer calls являются secondary в порядке inner-to-outer;
- `E2103`, `E4002`, `E4003` для render — duration literal без optional minus; delay seconds использует собственное expression правило выше;
- `E4001` при нечисловом output channel — value expression `out`; при нечисловой frequency — expression соответствующего аргумента любого oscillator; при нечисловой pan position — position expression; на filter/delay transition — полный builtin call; при feedback write — итоговое body expression; при false checked predicate — полный `ensure` call. Runtime origin добавляет secondary full call spans в порядке inner-to-outer. Все случаи содержат фактический zero-based `sample_index`, который начиная с этапа 5 означает frame index. Stereo output проверяется left перед right.

Module diagnostics 7A детерминированы и source-aware:

- `E1003` — quoted module path от opening quote до последнего содержимого перед LF/CRLF либо до EOF; closing quote отсутствует в span. Пустой незакрытый literal имеет span opening quote;
- `E1105`/`E1106` — quoted import literal, который требует превысить aggregate module count/depth. Если `max_modules = 0` отклоняет entry, primary — пустой span в offset 0 entry source. Entry имеет depth 0 и входит в count;
- Для новой canonical dependency module count и затем depth проверяются до `provider.read_module`. Исчерпанный budget возвращает соответственно `E1105`/`E1106` на import literal с приоритетом над missing/provider error; provider не вызывается, source bytes не загружаются и не расходуют aggregate source budget. Cached canonical module повторно не расходует count и не вызывает provider, но сохраняет cycle/depth checks для текущего import edge. Entry `max_modules = 0` сохраняет отдельное поведение с empty entry span. При доступных budgets missing source остаётся `E2201`, а provider failure сохраняет host/provider error;
- aggregate `E1002` использует UTF-8-safe prefix текущего over-limit module и существующее empty-prefix-end правило; aggregate `E1104` — первый token сверх оставшегося budget, aggregate `E1103` — начало declaration/expression сверх оставшегося budget. Import declaration считается одним AST node, export modifier отдельным node не является;
- `E2200`/`E2201` — полный quoted import path literal, включая quotes. Некорректный entry logical path является typed source-set/host configuration error до source compilation; source diagnostic с фиктивным span не создаётся;
- `E2204` — source-free host/configuration diagnostic конфликта differing local file/directory/symlink с reserved embedded stdlib namespace CLI; primary span не создаётся, CLI возвращает exit `2`. Unknown stdlib path без conflict сохраняет source-aware `E2201`;
- `E2202` — quoted import literal, закрывающий цикл. Secondary содержат import literals активного пути от entry к текущему module в порядке root-to-leaf; self-cycle secondary не имеет. Повторный import уже завершённого module не является cycle;
- duplicate import alias использует `E2000`: primary второй alias, secondary первый alias либо colliding declaration. Duplicate exports остаются обычными duplicate declarations внутри module;
- unknown alias — `E2001`/`E2102` с primary alias; unknown qualified member — тот же value/callee code с primary полного `alias.member`. `E2203` — полный qualified name существующего private member и secondary identifier его private definition;
- parse/load fail-fast порядок — entry-first pre-order DFS по imports в source order; semantic fail-fast порядок — dependency post-order DFS, entry последний. Permutations supplied files не меняют выбранную первую diagnostic, её labels или SourceIds. SourceIds назначаются в том же deterministic load pre-order, entry = 0.

Structured diagnostics 7B детерминированы и source-aware:

- PascalCase violations type/variant names — `E1100` на имени. Duplicate type/constructor/top-level name и duplicate binding внутри pattern используют существующий `E2000`; primary — второе имя, secondary — первое. Пользовательский тип `Stereo` получает `E2000` без source secondary.
- `E2300` — полный named path в type position. Unknown constructor в value/pattern position остаётся `E2001`; unknown alias/member сохраняет module rules 7A. Wrong constructor/scrutinee/receiver/arm type — `E2100` на соответствующем pattern, scrutinee, receiver либо arm body.
- `E2303` — identifier неизвестного field. `E2305` — identifier второго field с secondary первого. `E2304` — constructor path; secondary указывает первое missing field declaration, а note перечисляет все missing fields в declaration order. Shape checks завершаются до checking field values/subpatterns.
- `E2302` — полный unreachable pattern. `E2301` и `E2306` — полный match expression; `E2301` содержит note минимум с одним uncovered path, `E2306` — configured limit. Все patterns/arms сначала проходят resolution/type checking в source order; затем unreachable проверяется по arms слева направо, затем exhaustiveness. Pattern budget проверяется перед обработкой каждого matrix cell.
- Private qualified type/constructor использует существующий `E2203` с primary полного path и secondary private declaration. Private named type в exported signature — `E2203` на type annotation либо inferred value expression и secondary на private type name. Та же visibility rule применяется к полям exported types.
- Cross-module labels сохраняют исходные SourceIds. Structured semantic errors, возникшие при concrete function evaluation, получают существующий inner-to-outer call chain; static pattern analysis выполняется на definition и не создаёт per-call diagnostics. Ни один новый code не содержит structured `sample_index`.

Специфицированные 8C diagnostics получают следующие source contracts при фактической реализации: `E2307` — unsupported payload type annotation; `E2308` — capacity expression; `E2309` — event declaration либо полная operation с неверным direction/type; `E2310` — полный fold/scheduler expression или recursive type annotation; `E2311` — второй duplicate/invalid declaration с secondary первым declaration. Runtime `E4007`–`E4009` используют primary полного emit/schedule/reschedule call, host pre-dispatch variants остаются source-free typed errors с queue identity/offending input position. `E4010` — полный `seq_get`/Store call; `E4011` — полная operation, превысившая mutation/journal limit; `E4012` — полный emit/schedule call, исчерпавший identity/sequence. `E4013` source-free typed configuration/executor error (в CLI `error[E4013]` и exit `2`, не source `Diagnostic` и не internal exit `3`). Runtime errors содержат absolute `sample_index`, offending `at`/capacity/EventId когда применимо и inner-to-outer source calls. Clamp/drop/trace overflow не создают искусственный source diagnostic и не меняют первый DSP error.

`E4003` проверяется после успешной компиляции и до записи WAV header. `E4004` проверяется при compile/run до VM delay allocation и, как protective limit, не применяется `check`. Общий VM budget `E4005` проверяется до VM allocations и также не применяется `check`; это source-free render/configuration error с requested/limit и CLI exit `2`. `E4000`, файловая `E5000` и host-boundary `E1002` являются source-free host/configuration errors; для них не создаётся фиктивный span. Library over-limit `E1002` использует отдельное UTF-8-safe правило выше. Точные сообщения не закрепляются, но codes, spans, sample index и fail-fast порядок стабильны.

### 6.3. WAV

Backend записывает:

- RIFF/WAVE с базовым 44-byte header;
- PCM, format tag `1`;
- один канал для `out: Sig` либо два канала для `out: Stereo`;
- 16 бит на семпл канала;
- little-endian;
- sample rate из `RenderConfig`;
- количество frames заранее вычислено из `render`;
- потоковая запись без хранения всего аудио в памяти;
- `frames × channels × 2`, `36 + data_size` и `data_size` вычисляются checked до записи и обязаны помещаться в соответствующие `u32` RIFF fields; overflow — `E4002` с primary span duration.

Header использует channels `1/2`, block align `channels × 2` и byte rate `sample_rate × channels × 2`. Stereo PCM interleaving — `L0,R0,L1,R1,...`; каждый канал квантуется независимо. Mono header и PCM bytes прежних программ не меняются. Channel count выбирается только явным output type, а не длиной данных.

Преобразование `f32 → i16`:

1. если значение NaN или Inf — runtime error `E4001`;
2. clamp в `[-1.0, 1.0]`;
3. `(value * 32767.0).round()`, где половины округляются от нуля;
4. преобразование в `i16`;
5. запись двух little-endian байтов.

Dithering отсутствует. Форматы кроме mono/stereo PCM16 добавляются отдельным контрактом. Тесты заголовка и interleaving используют независимо рассчитанные байты, а не вызов того же WAV-writer для получения expected. Отдельная low-level quantization function возвращает typed nonfinite error, а render преобразует его в `E4001` с source span/frame index.

### 6.4. RenderConfig

Концептуальные поля:

```text
sample_rate: u32 = 48000
block_size: usize = 128
max_output_seconds: u64 = 600
max_delay_buffer_bytes: usize = 67_108_864
deterministic: true
```

`sample_rate` находится в `8000..=384000`. На этапе 2 `block_size` обязан быть ненулевым; посемпловый интерпретатор принимает любое такое значение, представимое как `usize`, и не использует его для изменения алгоритма. Некорректная конфигурация — source-free `E4000`.

`max_output_seconds` — защита CLI/render от случайного чрезмерно долгого рендера, а не ограничение языка. Значение может быть увеличено явной опцией; ноль допустим. Если фактическая `duration_seconds > max_output_seconds`, до записи возвращается `E4003` с primary span duration. `check` этот лимит не применяет.

`max_delay_buffer_bytes` — защита compile/run и VM creation от чрезмерной delay-памяти по §4.8.6. Он ограничивает сумму `frames × 4` всех delay lines, допускает ноль и не применяется `check`. Превышение — `E4004` с primary соответствующего seconds expression; значение не приводит к clamp или изменению delay frames. CLI flag в этапе 6 не добавляется.

Текущий runtime всегда детерминирован; отдельного runtime switch, который мог бы отключить детерминизм, не существует. Поле `deterministic` в концептуальной модели означает инвариант, а не обязательный Rust-field до появления random. Изменение block size не меняет язык, начальное состояние или random seed. Sample rate влияет только на явно определённые time/phase conversions, включая checked delay seconds → frames.

Этап 7D дополнительно вводит `EngineConfig` по §5.8.1. `RenderConfig` сохраняется как compile/legacy offline config, включая default block/memory values и `max_output_seconds`; `EngineConfig` отдельно задаёт concrete Engine block/memory limits и повторяет sample rate для checked match. `max_output_seconds` передаётся explicit `render_offline` как host limit и не входит в Engine. Нулевой `EngineConfig.max_vm_memory_bytes` отклоняет creation как `E4005`; нулевой delay budget разрешён и отклоняет любую программу с delay через `E4004`.

### 6.5. Стабильность контрактов

| Контракт | Уровень стабильности |
|---|---|
| Синтаксис уже реализованных программ | Не ломать без изменения спеки и changelog; резервирование четырёх слов в 0.2.0 — задокументированный break |
| Типовые правила | Не ослаблять/усиливать неявно |
| Коды diagnostics | Стабильны после введения |
| `SourceId` | Детерминированный map-local индекс; действителен только в создавшей его `SourceMap` или её идентичной копии. Независимые карты могут выдавать равные ID; не глобальный package/module ID |
| Byte offsets и диагностический смысл `SourceSpan` | Стабильны; Source identity обязательна |
| Порядок diagnostics/artifacts | Детерминирован по явному контракту |
| Точное оформление diagnostics | Можно улучшать с осознанным snapshot update |
| CLI flags уже реализованных команд | Не переименовывать без changelog |
| WAV PCM16 conversion | Стабилен |
| Внутренние Rust-структуры | Нестабильны; можно рефакторить при сохранении внешнего поведения |
| Текстовый IR/bytecode inspect | Нестабилен до отдельного контракта |
| Сохраняемый bytecode | Не stable ABI; формат и VM version явны с первой persisted версии; in-memory `ExecutableProgram` 7D не требует persistence |
| `ExecutableProgram`/`Engine` Rust API | Нестабилен до отдельного контракта; opaque validated executable не разрешает unchecked bytecode mutation |
| Inspection/probe metadata | Логическая модель 9C не является stable JSON ABI; machine-readable output требует явного versioning contract |
| Language/Core/VM/package/compiler/FM product versions | Независимы; совпадение номеров не означает совместимость |
| Порядок NodeId после оптимизаций | Нестабилен и не является random stream identity |
| Точные битовые значения `sin` на всех платформах | Не гарантируются; используются числовые допуски |

API compatibility и render compatibility не подменяют друг друга: успешная компиляция пакета не доказывает сохранение звука, а совпадение render не отменяет source API contract.

## 7. Стратегия тестирования

### 7.1. Главная цель

Тестовая система должна позволять менять внутреннюю архитектуру без массового переписывания тестов и одновременно быстро находить семантические регрессии.

Тесты делятся на две группы:

1. **Контрактные** — проверяют язык, diagnostics, CLI, WAV и поведение VM. Они должны переживать рефакторинг.
2. **Внутренние unit-тесты** — проверяют конкретный алгоритм или verifier. Они могут меняться вместе с модулем, но не должны быть единственной защитой контракта.

Запрещено превращать все тесты в snapshots внутренних структур: это сделает любой рефакторинг дорогим, а бессмысленное обновление snapshots — нормой.

### 7.2. Слои тестов

| Слой | Что проверяет | Основной oracle |
|---|---|---|
| SourceMap unit | Source identity, logical names, line index, `SourceSpan` | Явно созданные synthetic sources и offsets |
| Lexer unit | Tokens, `SourceSpan`, malformed input | Явно перечисленные tokens/spans |
| Parser unit | Структура выражений, приоритеты, ошибки, единый SourceId | Семантические assertions по AST |
| Sema unit | Resolved IDs, scopes, типы, lift, сигнатуры, builtin descriptors | Явно ожидаемый тип/ID/код ошибки |
| Diagnostics golden | Код, SourceId, primary byte span, текст | Отобранные snapshots и явные vectors |
| Deterministic compilation | Повторные diagnostics/artifacts в одном и разных processes | Байтовое/структурное равенство при одинаковых logical inputs |
| IR verifier | Неверные ссылки, типы, циклы, origin | Вручную повреждённые графы |
| Bytecode verifier | Неверные registers, arity, state, versions | Вручную повреждённые программы |
| DSP numerical | Семплы, частота, RMS, спектр, state | Аналитические значения и независимые формулы |
| VM contract | Исполнение, reset, errors | Явные векторы и reference interpreter |
| Differential | AST interpreter против VM | Независимый reference |
| Property | Инварианты на множестве входов | Математическое свойство |
| WAV unit/integration | Header, little-endian, quantization, length | Независимо рассчитанные байты |
| CLI integration | Args, streams, exit codes, atomic output, logical source name | Запуск binary |
| Compatibility | Все программы прошлых этапов | Зафиксированные контракты |
| Regression | Каждый исправленный bug | Минимальный reproducer |
| Fuzz | Отсутствие panic/hang/OOM на malformed input | Инвариант безопасного завершения |
| Capability/resource | Classification, static bounds, target rejection до execution | Явная feature matrix и независимо посчитанный bound |
| Modules (7A) | Imports/exports, cycles/missing/duplicates, source order, cross-file origins, aggregate budgets | Эквивалентность artifacts/diagnostics при перестановке supplied sources |
| Structured graphs (7B) | Nominal types, constructors/fields, nested patterns, exhaustiveness/unreachable, selected-only lowering, eager leaves, module visibility, pattern budgets | Явные AST/IDs/spans, independent coverage vectors, explicit node/root counts и analytic audio |
| Native/source migration (7G) | Typed primitives, samples/PCM, state/reset/errors, optimizer/resources/performance каждого algorithm | Analytic/fixed baseline, independent `f64`/`u64` recurrence плюс независимый native/source differential |
| Optimizer (7F) | Optimized/unoptimized, purity/state effects, origins, first-error sample | Differential/property corpus и verifier invariants |
| Execution/host (7D–7E) | Compile/create/render separation, config rejection, offline/fake-device parity, host errors | Offline Engine или independent reference, не второй вызов того же callback |
| Events/voices (8A–8D) | ADSR boundaries, tie-order, partitions, reset, voice isolation/stealing | Analytic envelope/PM vectors и fixed event sequences |
| Probes/analysis (9A–9C) | Output off/on/order/partition/reset, summaries, FFT, metadata origins | Independent formulas/vectors и основной output без diagnostic capture |
| Realtime (7E) | Bounded callback allocations/work, fake-device partitions, audible RT-01, xrun reporting | Offline Engine parity и documented environment measurements |
| Reliability (6H) | Debug/release subprocess crashes, repeated allocation runs, VM poison/reset, stream cleanup | Diagnostic вместо abort, stable repeated counts и exact state contract |
| Benchmark | Производительность и allocations | Отдельный harness, не flaky CI assertion |

### 7.3. Обязательные тесты Beep

#### Источники и детерминированные diagnostics

- один `SourceFile` проходит через ту же `SourceMap`-модель, что и несколько synthetic sources;
- два источника в одной карте с одинаковым logical name и одинаковыми offsets различаются по `SourceId`;
- ID выдаются детерминированно внутри session и не используются как глобальные package/module IDs; независимые карты с одинаковым порядком добавления могут выдавать равные ID, которые не используются друг в друге;
- пустой, обычный и EOF `SourceSpan`, reversed offsets, отсутствующий в карте индекс `SourceId`, offset вне source и не-UTF-8 boundary;
- Unicode scalar columns, LF, CRLF, lone CR и tab через line index;
- primary diagnostic renderer выбирает источник по ID и явно сообщает об отсутствующем индексе или невалидном offset без panic; foreign same-index IDs не используются как negative cases, поскольку такие вызовы вне контракта;
- lexer/parser получают in-memory source и явный `SourceId`; arbitrary tokens из другого источника дают детерминированный `E1100`, а не смешанный span или panic;
- одинаковый `check` повторяется в одном process и в разных processes с одинаковым результатом и порядком diagnostics;
- физический absolute path не попадает в structured semantic artifact; однофайловый CLI показывает logical `file_name`;
- текущие compiler stages не содержат filesystem, network, environment, system-time и current-directory calls.

#### Лексер

- пустой файл;
- whitespace, LF и CRLF;
- комментарий в конце файла без newline;
- все допустимые числа: `0`, `42`, `0.5`, `42.0`, `1e3`, `1.2e-3`;
- durations: `1ms`, `2s`, `0.5s`;
- отсутствие пробела между числом и буквой вне duration;
- unknown ASCII и non-ASCII символ;
- корректные `SourceId`, byte spans и line/column;
- все reserved words, включая `export`, `package`, `from`, `as`; identifiers `exported`, `package1`, `from_`, `as2` остаются identifiers;
- новый reserved word на месте имени даёт `E1100` с primary span keyword;
- унарный минус как отдельный token;
- отсутствие бесконечного цикла на malformed token.

#### Парсер

- приоритет `*` перед `+`;
- левая ассоциативность `a - b - c` и `a / b / c`;
- скобки;
- унарный минус и его приоритет;
- вызов `oscillators.sine(440)` после явного canonical import; old unqualified `sine(440)` получает `E2102` на callee;
- отсутствующий аргумент, лишняя запятая и незакрытая скобка;
- отсутствующий `;`;
- `render` не на последнем месте;
- отсутствующий `render`;
- отсутствующий и повторный `out`;
- выражение на верхнем уровне вне `let`;
- все AST/declaration/expression spans сохраняют исходный `SourceId`, включая EOF и synthetic token streams.

#### Типы и имена

- `let x = 1;` имеет `Float`;
- `let x = oscillators.sine(1);` после explicit import имеет `Sig`;
- `Float` автоматически поднимается в аргументе canonical `oscillators.sine`;
- смешанная арифметика `Float`/`Sig` даёт `Sig`, включая lift с каждой стороны оператора;
- `out = Float` допускается через lift;
- несуществующее и самоссылочное имя;
- прямая и косвенная ссылка вперёд;
- дублирование имени, включая приоритет duplicate над ошибками value;
- неизвестная функция и приоритет unknown callee/arity перед аргументами;
- неверная arity;
- несовместимая обычная аннотация и `out` с аннотацией `Float`;
- деление константы на ноль;
- нечисловой literal/compile-time result, конечный `f64` с переполнением при `f32` lift, допустимый большой промежуточный `f64` и underflow;
- нулевая, отрицательная, переполненная, rounded-to-zero и нечисловая длительность;
- protective max-seconds отдельно от языковой проверки длительности;
- детерминированные `BindingId` в плоском top-level scope, а повторное использование определения сохраняет ID; nested scopes и `FunctionId` проверяются на этапе 4;
- каждый сохранённый общий Kernel builtin, включая `phase`, имеет полный `BuiltinDescriptor`, а Typed AST ссылается на `BuiltinId`, не выполняя повторный строковый resolution; 13 удалённых algorithm names не имеют descriptors и получают exact `E2102`;
- каждый Typed AST node, включая inserted lifts и render, сохраняет валидный `SourceSpan`.

#### Числовая семантика

Для `sample_rate = 48000` и явно импортированного `oscillators.sine(480)` период равен 100 семплам. Проверяются начальные значения:

```text
n = 0   →  0
n = 25  →  1
n = 50  →  0
n = 75  → -1
n = 100 →  0
```

Также проверяются:

- усиление `* 0.1`;
- нулевая, отрицательная и конечная выше-Nyquist частота;
- фаза остаётся конечной на длинном рендере;
- длительность `2s` даёт ровно `96000` семплов;
- `1ms` при 48 кГц даёт `48` семплов;
- повторный рендер после reset повторяет результат;
- NaN/Inf на выходе и в frequency диагностируются с правильными primary span и structured sample index, без изменения phase на ошибочном семпле;
- независимый reference проходит аналитические vectors и не вызывает production DSP/interpreter;
- 5D: `saw_polyblep`/`square_polyblep` проверяются посемплово вне и внутри обеих зон коррекции, на wrap и half-cycle discontinuity, при строгих границах `t=dt`, `t=1-dt`, `t=0.5`, а также при `dt=0`, `dt=0.5` и `dt>0.5`;
- 5D: отрицательная frequency, signed phase update, initial samples, nonfinite error без phase update, block partitions, reset, long render, sharing/fresh state и debug stripping покрываются отдельно от naive tests;
- 5D: independent reference реализует формулы §4.8.4 отдельно от production DSP и сам проходит fixed analytic vectors.

Spectral acceptance 5D дополняет посемпловые tests. При sample rate 48 000 Hz, frequency 1001 Hz и 48 000 frames direct DFT сравнивает naive и PolyBLEP magnitudes на bins `[48, 96, 144, 857, 905, 953, 1049, 1097, 1145, 1858, 1906, 1954]`. Для каждой формы saw/square сумма квадратов magnitudes у PolyBLEP обязана быть не менее чем на 20 dB ниже naive. Нулевая alias energy, RMS-only comparison или изменение этого набора без обоснования не засчитываются как успешная проверка.

Этап 6 требует независимые impulse/step vectors для обоих filters, analytic one-pole response и отдельно записанную RBJ recurrence; cutoff/Q endpoint и nonfinite/state-commit cases; delay seconds conversion, ring wrap, memory zero/exact/over boundaries; feedback initial/previous recurrence и read/write verifier corruption. Для каждого stateful узла проверяются block sizes `1/3/64/128/256`, variable partitions, reset, long render, sharing/fresh state, debug stripping и allocation-free steady-state. Independent reference реализует формулы §4.8.5–§4.8.6 отдельно от production и сам проходит fixed vectors.

#### WAV

- размер PCM16 mono файла: `44 + samples × 2` байта для базового header;
- корректные RIFF chunk sizes;
- sample rate, channels, bits per sample, byte rate и block align;
- quantization для `-1`, `-0.5`, `0`, `0.5`, `1`;
- clipping значений меньше `-1` и больше `1` на уровне отдельной функции преобразования;
- little-endian порядок байтов;
- ошибка рендера не оставляет итогового частичного файла.

### 7.4. Независимость от размера блока

После появления VM это центральный property/contract test.

Для каждой программы из набора:

```text
render entire program with block_size = 1
render entire program with block_size = 3
render entire program with block_size = 64
render entire program with block_size = 128
render entire program with block_size = 256
```

Результаты сравниваются по семплам в пределах установленного допуска. Для чистых арифметических программ можно требовать точного совпадения. Для трансцендентных функций и сложных фильтров используется числовой допуск.

Дополнительно тестируются блоки случайной длины: один рендер получает последовательность блоков `[1, 7, 2, 128, 3, …]`, другой — только `[128]`. Семантика обязана совпасть.

Нельзя писать VM так, чтобы фаза, огибающая или фильтр обновлялись один раз за блок, если их контракт требует обновления на каждом семпле.

### 7.5. Differential-тестирование

Reference interpreter:

- находится в test-support;
- работает по одному семплу;
- использует простую очевидную реализацию;
- не вызывает bytecode, VM dispatch или production optimization;
- по возможности не разделяет state-machine код с production DSP;
- поддерживает только явно перечисленное подмножество языка.

Для каждой поддерживаемой программы сравниваются независимый reference и текущий production VM. На этапе 3 дополнительно использовался трёхсторонний parity с naive production interpreter до его удаления; этот исторический backend не сохраняется как скрытый production fallback.

Последующие этапы добавляют отдельные сравнения:

1. unoptimized и optimized VM на одном graph/config;
2. native и `.ln` implementation на analytic/fixed-seed corpus;
3. offline Engine и fake realtime host на одинаковых input/config/partitions;
4. probes off/on и разные probe orders по основному output;
5. repeated process и module source order в рамках заявленного deterministic profile.

Native и `.ln` implementations не могут быть единственными expected друг для друга: совместная ошибка должна выявляться analytic/fixed baseline. Fake-device expected получается из offline Engine или independent reference, а не из второго вызова того же callback без контрольного baseline.

Генератор программ создаёт конечные арифметические выражения ограниченной глубины, lift, вызовы осцилляторов и допустимые `let`-привязки. Деление в генераторе ограничивается безопасным диапазоном, кроме отдельных тестов NaN/Inf.

При расхождении сохраняется минимизированный `.ln` fixture, конфигурация, block sizes и первый отличающийся sample index.

### 7.6. Property-based тесты

Минимальные свойства:

- лексер на произвольном UTF-8/byte input либо завершается tokens, либо diagnostic; никогда не зацикливается и не паникует;
- parser не паникует на произвольной последовательности tokens, включая отсутствие EOF и смешанные `SourceId`; чужой источник даёт детерминированный `E1100`;
- одинаковые logical sources/config дают одинаковые diagnostics/artifacts в одном и разных processes независимо от physical path и hash randomization;
- смена session-local `SourceId` без изменения logical input не меняет языковую семантику или звук;
- каждый созданный lexer/parser/lowered `SourceSpan` разрешается в исходный UTF-8 source и имеет правильный `SourceId`;
- `a + b` эквивалентно `b + a` для конечных Float в допустимом диапазоне;
- `a * 1` эквивалентно `a`, `a + 0` эквивалентно `a` с оговорками IEEE 754 для signed zero/NaN;
- скобки не меняют результат уже разобранного выражения;
- compile-time arithmetic согласуется с независимым `f64` вычислением;
- VM reset восстанавливает детерминированность;
- block partition не меняет результат;
- verifier принимает все программы, созданные корректным codegen;
- verifier отклоняет однузначно повреждённые ID, типы и циклы;
- optimization сохраняет output согласно numeric contract соответствующего pass; baseline 7F требует bitwise optimized/unoptimized parity;
- sample count не зависит от block size.

Свойства не должны быть тавтологиями вида `production(x) == production(x)` или expected, полученным через проверяемую функцию.

### 7.7. Fuzzing

Обязательный уровень без отдельного fuzzer: property-тесты со случайными входами и фиксированным seed, плюс regression corpus.

Отдельный fuzzing этап добавляет:

- arbitrary bytes → lexer/parser;
- случайные token streams → parser;
- случайные Typed AST/IR → verifier;
- случайный bytecode → bytecode verifier;
- случайные конфигурации block sizes → VM.

Требования:

- пользовательский input не вызывает panic;
- malformed input не приводит к бесконечному циклу;
- существуют лимиты глубины выражения, количества узлов и длительности;
- каждый найденный crash становится regression fixture;
- fuzzing не является обязательным долгим шагом каждого pull request; короткий corpus запускается в CI, длинный — вручную.

### 7.8. Числовые допуски

Для сравнения аудио используется общий helper:

```text
abs(actual - expected) <= abs_tol + rel_tol × abs(expected)
```

Правила:

- целые counts, spans, PCM bytes и enum сравниваются точно;
- compile-time `f64` arithmetic получает собственный узкий допуск;
- начальный ориентир для простого `f32` audio differential: `abs_tol = 2e-5`, `rel_tol = 2e-5`;
- для фильтров, FFT и специальных алгоритмов допуск выбирается отдельно и обосновывается;
- нельзя увеличивать глобальный tolerance, чтобы скрыть регрессию;
- нельзя сравнивать только RMS: разные сигналы могут иметь одинаковую энергию;
- помимо семплов, при необходимости проверяются первый различающийся индекс, peak, RMS, частота и спектральные свойства;
- точный hash всего WAV может использоваться только на закреплённой platform/toolchain и не заменяет переносимые numerical tests.

### 7.9. Regression и compatibility

Каждый bug оформляется по схеме:

1. минимальный reproducer добавляется до или вместе с исправлением;
2. тест падает на старой версии;
3. исправление делает его зелёным;
4. fixture остаётся в `fixtures/regression`;
5. описание содержит симптом и проверяемый инвариант, а не только номер задачи.

`tests/compatibility.rs` запускает действующие fixtures всех завершённых этапов. При добавлении нового этапа старые fixtures не переписываются под новое поведение. Изменение expected допускается только если сознательно изменилась спецификация; такое изменение должно быть отдельно видно в diff и changelog.

### 7.10. Правила качественных тестов для агента

- Каждый тест проверяет конкретное требование спеки.
- Ожидаемое значение рассчитывается независимо или задано явно.
- Проверяются как нормальные, так и граничные случаи.
- Для diagnostic проверяются код, `SourceId` и primary byte span, а не только факт наличия ошибки.
- Multi-source tests используют synthetic in-memory sources; одинаковые logical names не служат source identity.
- Повторный результат проверяется в одном и разных processes; в semantic artifacts не попадают absolute paths, timestamps и недетерминированный порядок коллекций.
- Для DSP проверяется несколько характеристик, если одной недостаточно.
- Тесты не зависят от текущего времени, случайного seed без фиксации, сети и внешних аудиофайлов.
- Нельзя добавлять `#[ignore]`, удалять падающие тесты или уменьшать генератор ради зелёного CI.
- Нельзя менять production API только ради удобства теста; необходимый test seam сначала обсуждается.
- Нельзя массово обновлять snapshots без перечисления причины по каждой группе.
- Test helpers не должны дублировать production алгоритм настолько буквально, чтобы повторять его ошибку.

### 7.11. Чек-лист добавления новой возможности

#### Новый DSP/builtin-узел

1. В спеке зафиксированы сигнатура, типы, начальное состояние, update на семпл, edge cases и поведение при NaN/Inf.
2. Сначала добавлены числовые векторы и отрицательные type tests.
3. Builtin получает `BuiltinId` и полный для текущего этапа descriptor; type checker и documentation используют одну сигнатуру.
4. Для узла определены purity/determinism, statefulness, runtime capability и resource model в объёме текущего этапа.
5. Добавлены IR op, валидный `NodeOrigin` и проверки verifier.
6. Добавлены bytecode op/codegen/verifier, если узел уже не выражается существующими операциями.
7. Реализовано состояние и block execution без скрытых host services.
8. Добавлен независимый reference oracle.
9. Проверены block sizes, reset, длинный рендер и граничные параметры.
10. Random/noise узел дополнительно получает ADR о seed и stable stream identity, независимой от NodeId/inlining/optimization.
11. Добавлены compatibility fixture, render regression и документация; API и render compatibility рассмотрены отдельно.
12. Все предыдущие тесты пройдены без изменения expected.

#### Новый синтаксис

1. Обновлены EBNF, приоритеты, reserved words и примеры в спеке.
2. Добавлены lexer/parser positive и negative tests.
3. Проверены `SourceId`, byte spans, diagnostics и их детерминированный порядок.
4. Описаны типовые правила, resolved IDs и lowering/origin.
5. Старые fixtures разбираются без изменений, кроме отдельно задокументированного contract break.
6. Добавлены malformed-input, multi-source и property cases.
7. Резервирование слова без реализации grammar не добавляет declarations, imports, exports или package semantics попутно.

#### Новый optimization pass

1. До и после pass запускается verifier.
2. Доказано, какие инварианты сохраняются.
3. Есть differential suite против неоптимизированного графа.
4. Случайные графы покрывают комбинации узлов.
5. Origin остаётся точным либо явно merged/unknown, но не заведомо ложным.
6. Random streams и diagnostics не зависят от новых NodeId, порядка обхода или удаления debug info.
7. Запрещено «исправлять» ожидаемый звук без объяснения численной разницы.
8. Бенчмарк отделён от функциональной приёмки.
9. DCE учитывает observable probes/output и state effects; CSE не объединяет stateful/fresh-call operations.
10. Ошибка `NaN`/Inf сохраняет diagnostic kind и первый sample index; независимые oscillator/filter/delay states не сливаются.

### 7.12. Обязательные эквивалентности и oracles Core 0.1

Для каждого релевантного FM fixture проверяются:

- partition A == partition B;
- reset → render == fresh render;
- probes off == probes on по основному output;
- probe order A == probe order B по основному output;
- repeated process == previous process в рамках заявленного deterministic profile;
- voice A без взаимодействия не меняет voice B;
- module source order A == module source order B по artifact semantics и diagnostics ordering;
- native == migrated `.ln` в рамках заявленного exactness/tolerance contract;
- optimization on/off не меняет результат сверх согласованного numeric contract и не меняет diagnostic ordering;
- offline Engine == fake realtime host при одинаковых config/input/partitions;
- realtime start/stop/start не сохраняет состояние, которое должен сбрасывать documented lifecycle.

PM samples вычисляются непосредственно по специфицированной формуле, ADSR boundary vectors задаются аналитически, FFT проверяется на sine, impulse и составном stationary signal. Sideband explanation проверяется отдельно от FFT: analytic model, measured spectrum и approximation не подменяют друг друга. Production probe summary не используется как expected для самого себя.

Для event-capable programs 8C дополнительно обязаны trace/audio equality across partitions and backends, reset → render == fresh render после повторной подачи external inputs, trace on/off/capacity invariance, independent Engines, exact scheduler/Store checkpoints и event/control rollback на failed frame. Independent reference моделирует scheduler, Store, policies и source patterns без production calls; hand-written traces проверяют sample 0, simultaneous events, reschedule/drop, clear, source reset и Off→On/On→Off. Production EventTrace или sequencer не используется как expected для самого себя.

## 8. Разделение работы: человек и код-агенты

### 8.1. Основной принцип

Проект существует в том числе для того, чтобы человек самостоятельно разобрался в языке, компиляторе, VM и DSP. Поэтому агент **не является основным разработчиком ядра**. Его роль — усиливать проверку, убирать механическую работу и находить пробелы.

| Вид работы | Человек | Агент по явной задаче |
|---|---|---|
| Синтаксис и семантика | Принимает решение | Может указать на неоднозначность |
| Архитектура модулей | Принимает решение | Может делать read-only ревью |
| Lexer/parser/type checker | Пишет основной код | Пишет тесты и fixtures |
| IR/bytecode/VM | Пишет основной код | Пишет verifiers tests, generators, regression repro |
| DSP-алгоритмы | Пишет основной код | Готовит аналитические векторы и независимые тесты |
| Оптимизации | Проектирует и реализует | Проверяет эквивалентность и пишет benchmarks |
| Unit/integration/property tests | Ревьюит | Основная зона агента |
| Fuzz generators | Ревьюит | Основная зона агента |
| CLI parsing | Может делегировать | Разрешён как бойлерплейт |
| `Debug`/`Display`, механические enum helpers | Может делегировать | Разрешено в ограниченном diff |
| CI и benchmark harness | Может делегировать | Разрешено без новых сервисов |
| Документация и примеры | Утверждает | Может готовить по спеке |
| Массовый рефакторинг | Выполняет сам или отдельно поручает | По умолчанию запрещён |

### 8.2. Право агента на изменение файлов

Каждая задача агенту должна содержать allowlist файлов или каталогов. Если allowlist не указан, действует режим **read-only + тесты**: можно менять только `tests/`, `fixtures/` и test-support, прямо необходимый для тестов.

Агент обязан остановиться и запросить расширение границ, если для задачи нужно менять другие файлы.

По умолчанию запрещено:

- реализовывать отсутствующую production-функциональность, чтобы тест стал зелёным;
- менять спеку, ADR и языковые контракты;
- добавлять зависимости или повышать toolchain;
- менять публичные API и CLI;
- рефакторить смежные модули;
- форматировать весь репозиторий ради небольшого изменения;
- удалять, ослаблять или пропускать тесты;
- увеличивать numeric tolerances без обоснования;
- обновлять snapshots группами без перечня изменений;
- создавать placeholders для будущих этапов;
- оставлять dead code, `todo!()`, `unimplemented!()` и `unreachable!()` на путях, достижимых пользовательским вводом.

### 8.3. Если тест упал

Агент действует в следующем порядке:

1. проверить, какой пункт спеки тестируется;
2. убедиться, что expected получен независимо;
3. минимизировать reproducer;
4. определить, это ошибка production-кода, ошибка нового теста или сознательное изменение контракта;
5. если ошибка production-кода — оставить падающий regression test и сообщить, не исправляя ядро без разрешения;
6. если ошибка теста — исправить только тест и объяснить, почему старый expected был неверен;
7. если противоречит спека — остановиться и сформулировать вопрос с вариантами семантики.

Зелёный CI сам по себе не является оправданием изменения теста или спеки.

### 8.4. Definition of Done для задачи агента

- Diff ограничен разрешёнными файлами.
- Новые тесты действительно проверяют названное требование.
- Нет тавтологических expected и общего production/test oracle там, где требуется независимость.
- Нет новых ignored/flaky/network-dependent тестов.
- Запущены релевантные тесты и затем общий набор.
- Команды и их результат перечислены честно; незапущенное не выдаётся за проверенное.
- Падающие старые тесты не скрыты.
- Все новые regression fixtures имеют понятные имена.
- Изменения не реализуют будущие этапы попутно.
- Краткий отчёт содержит: добавленные проверки, найденные дефекты, оставшиеся ограничения.

### 8.5. Готовый prompt: только тесты

```text
Прочитай SPEC.md, особенно разделы [РАЗДЕЛЫ].
Задача: добавить тесты для [КОНКРЕТНЫЙ КОНТРАКТ].

Разрешено менять только:
- [ФАЙЛЫ/КАТАЛОГИ].

Production-код менять запрещено.
Сначала перечисли проверяемые инварианты и независимый oracle для каждого.
Затем добавь тесты, включая граничные и ошибочные случаи.
Не используй production-функцию для вычисления собственного expected.
Не добавляй зависимости, ignore и не ослабляй существующие проверки.
Если найдёшь дефект production-кода, добавь минимальный regression test,
не исправляй ядро и отдельно опиши дефект.
В конце запусти [КОМАНДЫ] и перечисли результат.
```

### 8.6. Готовый prompt: бойлерплейт

```text
Прочитай SPEC.md и [ADR].
Нужно механически добавить [БОЙЛЕРПЛЕЙТ] без изменения семантики.

Разрешено менять только: [ФАЙЛЫ].
Запрещено рефакторить соседний код, менять API, добавлять возможности
и зависимости. Сохрани существующий стиль.
Добавь или обнови только непосредственно связанные тесты.
После изменения покажи краткий diff и результаты [КОМАНД].
```

### 8.7. Готовый prompt: read-only ревью

```text
Проведи read-only ревью [МОДУЛЬ] на соответствие SPEC.md.
Ничего не изменяй.
Ищи только: нарушения семантики, непроверенные граничные случаи,
скрытые allocations, зависимость от block size, проблемы reset,
невалидные состояния IR/bytecode и тавтологичные тесты.
Для каждой находки дай: серьёзность, пункт спеки, минимальный reproducer,
почему это дефект. Не предлагай общий рефакторинг без конкретной причины.
```

### 8.8. Общие команды проверки

Базовый набор:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

По мере появления реальных suites добавляются `cargo test --test compatibility --locked`, `cargo test --test differential --locked` и `cargo test --test properties --locked`; несуществующие targets заранее не вызываются. Source/determinism suites обязательны там, где затронуты соответствующие инварианты. Долгие fuzzing и benchmarks не должны блокировать каждый небольшой шаг, но запускаются перед завершением соответствующего этапа.

## 9. Поэтапный план реализации

Этапы выполняются последовательно. Нельзя начинать следующий, пока DoD предыдущего не выполнен. Оценки по времени намеренно не заданы: важнее законченные небольшие версии.

Для каждого этапа:

- человек реализует основной production-код;
- агенту выдаются отдельные небольшие задачи на тесты/бойлерплейт;
- перед началом создаются или обновляются только необходимые ADR;
- завершение этапа включает полный compatibility suite;
- новые возможности, возникшие «по пути», переносятся в backlog, а не добавляются автоматически.

### Этап 0 — Каркас и правила проверки

**Цель:** минимальный Rust-проект, в котором можно развивать компилятор и тесты без последующей смены инфраструктуры.

**Production:**

- создать crate, `lib.rs`, `main.rs`;
- зафиксировать toolchain;
- добавить базовые `Span`, `Diagnostic`, severity и error codes;
- определить высокоуровневый facade без заглушек будущих стадий;
- настроить форматирование и clippy;
- добавить CI или локальный проверочный скрипт.

**Агенту можно:**

- подготовить CI/boilerplate по allowlist;
- добавить smoke-тесты diagnostics и тестовые helpers для spans;
- проверить, что пустой проект не содержит ложных placeholder API.

**DoD:**

- `cargo test`, `cargo fmt --check` и clippy проходят;
- diagnostics можно проверять без запуска CLI;
- нет модулей, созданных «на будущее» без кода;
- спека находится в репозитории как `SPEC.md`.

### Этап 1 — Lexer, parser и синтаксические diagnostics

**Цель:** команда `linen check` распознаёт Beep-синтаксис и выдаёт синтаксические ошибки, но ещё не рендерит звук.

**Production:**

- tokens и spans;
- ручной lexer;
- AST с исходными позициями;
- recursive descent parser с заданными приоритетами;
- объявления `let`, `out` и `render` как синтаксические формы;
- безопасное завершение на malformed input;
- fail-fast diagnostics без recovery на первой ошибке;
- настраиваемые лимиты глубины вложенности выражений и числа AST-узлов с defaults `128` и `10_000` соответственно.

**Агенту можно:**

- написать lexer/parser unit tests;
- подготовить valid/invalid fixtures;
- добавить generator случайных token streams;
- написать CLI-тесты exit codes и stderr.

**DoD:**

- все примеры Beep разбираются в ожидаемую структуру;
- ошибки содержат код и корректный primary span;
- CRLF и комментарии не ломают позиции;
- parser не паникует на fuzz/property corpus;
- нет implementation type checking или звука «попутно».

### Этап 1A — SourceMap и явный контекст компиляции

**Статус:** завершён по `SPEC.md` 0.2.1. Этап 2 начинается только по явной задаче. Подробный контракт и фактическая приёмка: `docs/development/stages/stage-01a-ecosystem-foundation.md`; архитектурное решение: ADR 0012.

**Цель:** устранить однофайловые ограничения завершённых этапов 0–1 до появления Typed AST и IR, не реализуя модульную или пакетную систему.

**Production:**

- добавить `SourceId`, `SourceFile`, `SourceMap`, `SourceSpan` и line index в базовый `source` module;
- перевести tokens, AST и diagnostic labels на `SourceSpan`, сохранив byte offsets и diagnostic codes;
- явно передавать `SourceId` в lexer/parser; детерминированно отклонять смешанный arbitrary token stream без panic;
- создать реальный `CompileSession` с `SourceMap` и `CompileConfig`; простой `check` создаёт один in-memory источник;
- разрешать diagnostics через `SourceMap` и logical source name; отсутствующие в карте индексы ID/invalid offsets обрабатывать явно;
- зафиксировать map-local область `SourceId`: независимые карты могут выдавать равные ID, а передача ID в чужую карту находится вне контракта; глобальный provenance не добавляется;
- оставить файловый I/O только в CLI host boundary, использовать logical `file_name` для однофайлового source diagnostic;
- зарезервировать `export`, `package`, `from`, `as` как token kinds без добавления module/package grammar;
- гарантировать детерминированный порядок diagnostics и отсутствие влияния absolute path/hash iteration/system time/network.

**Агенту можно:**

- подготовить SourceMap/SourceSpan positive, negative и boundary tests;
- создать synthetic multi-source и duplicate-logical-name fixtures;
- проверить распространение `SourceId` через tokens/AST/diagnostics и renderer;
- добавить repeated-process determinism и logical-path CLI tests;
- обновить keyword vectors и compatibility fixtures с явно зафиксированным break;
- провести read-only review скрытого I/O и недетерминированных коллекций.

**DoD:**

- один файл использует ту же `SourceMap`-модель, что и несколько synthetic sources;
- два `SourceFile` в одной карте однозначно различаются diagnostics даже при одинаковых logical names и offsets;
- map-local область `SourceId`, возможность равных ID в независимых картах и смысл unknown index задокументированы в SPEC/ADR/Rust API;
- все tokens, AST nodes и diagnostic labels сохраняют правильный `SourceId`; LF/CRLF/Unicode locations не изменились;
- parser/lexer/renderer не выполняют I/O и не выбирают источник по имени или absolute path;
- повторный `check` в одном и разных processes детерминирован;
- четыре новых keyword получают token/negative tests; остальные старые programs и diagnostic codes сохраняют expected;
- текущий `check` остаётся fail-fast и не выполняет type checking, name resolution или звук;
- нет module/package CLI, manifest parser, loader, registry, network, plugins и пустых future abstractions;
- подробный stage DoD и общий набор проверок выполнены; только после этого начинается этап 2.

### Этап 2 — Типы, наивный интерпретатор и Beep WAV

**Статус:** завершён 2026-11-20 по спецификации 0.3.0. Resolver/type checker, Typed AST/lifts, `sine`, наивный interpreter, streaming WAV и `run` реализованы; regression-исправления и приёмка выполнены. Контракт, исторические результаты подготовки и итоговый отчёт: `docs/development/stages/stage-02-types-interpreter-wav.md`. На момент завершения этапа 2 этап 3 ещё не был начат.

**Цель:** первая законченная вертикаль `source → sound`.

**Production:**

- name resolution в порядке объявлений с `BindingId`, `BuiltinId`, плоским top-level scope и явным symbol storage в session;
- Typed AST с `SourceSpan` и resolved IDs;
- базовый статический `BuiltinDescriptor` для `sine`;
- типы `Float` и `Sig`;
- явный `LiftFloatToSig` в Typed AST;
- type checking операторов, `sine` и `out`;
- проверка `render`, compile-time Float, sample count и protective render limit;
- наивный sample interpreter;
- `sine` с определённой фазовой семантикой;
- streaming PCM16 WAV-writer;
- `linen run` и атомарная запись результата;
- runtime NaN/Inf diagnostics с structured sample index.

**Агенту можно:**

- написать type-checking tests;
- подготовить аналитические sine vectors;
- независимо проверить WAV bytes;
- написать integration и CLI tests;
- подготовить отдельный reference interpreter для дальнейших этапов.

**DoD:**

- Beep example создаёт WAV ровно на 96 000 семплов;
- частота и усиление проверены численно;
- все обязательные тесты Beep из §7.3 реализованы;
- Typed AST сохраняет resolved `BindingId`/`BuiltinId`, типы, lifts и `SourceSpan`; IDs детерминированы в плоском top-level scope, а повторное использование definition сохраняет ID;
- базовый descriptor `sine` полон и используется type checker без дублирования сигнатуры;
- пользовательская ошибка не вызывает panic;
- повторный запуск даёт тот же звук и не зависит от физического пути/порядка hash iteration/block size;
- invalid source и runtime failure не создают итоговый WAV;
- FunctionId, nested scopes и другие возможности этапов 3–4 не реализованы досрочно;
- `README` содержит только реально работающий пример.

### Этап 3 — IR, bytecode и блочная VM

**Статус:** завершён 2026-11-21 по спецификации 0.4.0. Приняты ADR 0004/0005; lowering, verifiers, codegen, block VM и renderer migration реализованы, naive interpreter удалён после parity. Все 180 integration tests, allocation harness и общий набор проходят; benchmark baseline зафиксирован. Контракт, измерения и DoD: `docs/development/stages/stage-03-ir-bytecode-vm.md`. На момент завершения этапа 3 этап 4 ещё не был начат; его текущий статус зафиксирован ниже отдельно.

**Цель:** заменить production interpreter блочной VM без изменения языка, runtime diagnostics и WAV-контракта.

**Production:**

- Typed AST → signal IR с валидным `NodeOrigin` у каждого исходного узла;
- canonical topological `NodeId`, sharing resolved bindings и evaluation roots для всех top-level bindings в declaration order, включая unused;
- graph и bytecode verifiers, включая проверку origin;
- capability/resource classification фактически добавленных IR ops в продолжение builtin descriptors;
- scalar/audio registers;
- state slots;
- codegen и optional debug origin;
- block VM;
- переменная длина блока;
- `reset()`;
- production WAV renderer переводится на VM;
- наивный production interpreter удаляется только после полного parity;
- любой новый persisted bytecode получает явный format/VM version; stable ABI не объявляется.

**Агенту можно:**

- создать verifier tests с вручную повреждёнными графами и bytecode;
- написать block-partition и reset tests;
- проверить валидность `SourceSpan`/`NodeOrigin`, capability coverage и неизменность звука без debug info;
- расширить differential generator;
- добавить allocation-counting test harness для steady-state;
- подготовить disassembly fixtures только для отобранных случаев.

**DoD:**

- все Beep fixtures проходят без изменения expected;
- VM совпадает с reference на согласованном corpus;
- block sizes `1`, `3`, `64`, `128`, `256` и случайные partitions дают эквивалентные samples и одинаковые первые runtime diagnostics с code/span/sample index;
- reset повторяет исходный рендер;
- verifier отклоняет повреждённые программы до dispatch без panic; экстремальные runtime sizes возвращают typed error до allocation;
- unused bindings вычисляются через roots в прежнем declaration order, их runtime errors и diagnostics не исчезают;
- каждый исходный IR node имеет валидный origin; `SetOutput` сохраняет полный out value span, а удаление debug info не меняет звук;
- каждый добавленный IR op имеет capability/resource classification в объёме текущих targets, без пустого универсального future enum;
- steady-state `render_into` не выделяет память;
- Beep CLI и diagnostics не изменились;
- benchmark baseline измерен, но не выдаётся за универсальную метрику.

### Этап 4 — Функции, блоки и pipeline

**Статус:** завершён 2026-11-21 по спецификации 0.5.0. Принят ADR 0007; parser/sema/lowering, lexical scopes, eager roots, sharing/fresh state, call origins, per-call Float checks и expansion limits реализованы. Все 208 integration tests, allocation harness, общий набор и реальные CLI сценарии проходят. Контракт, историческая подготовка и финальная приёмка: `docs/development/stages/stage-04-functions-blocks-pipeline.md`. На момент завершения этапа 4 этап 5 ещё не был начат; его текущий статус зафиксирован ниже отдельно.

**Цель:** функциональная композиция графов с локальным выводом типов.

**Production:**

- пользовательские функции с обязательными сигнатурами и resolved `FunctionId`;
- lexical scopes и `BindingId` без глобального строкового namespace;
- локальные `let`;
- блоки-выражения с последним выражением;
- локальный type inference;
- pipeline desugaring;
- создание свежего state на каждый вызов;
- `inlined_from`/call origin для узлов, созданных через вызовы, если lowering использует inlining;
- запрет recursion и higher-order функций на этом этапе.

**Агенту можно:**

- написать scope/shadowing/inference tests;
- проверить sharing и свежесть состояния через observable test probes/reference;
- сгенерировать вложенные выражения и вызовы;
- подготовить diagnostics snapshots для сигнатур, scopes, arity и несовместимых типов.

**DoD:**

- пример `mix`, пользовательские композиции `sine` и блоки работают согласно спеке;
- два вызова одной функции не делят node state;
- повторное использование одной `let`-привязки сохраняет sharing;
- pipeline эквивалентен явному вызову;
- resolved `FunctionId`/`BindingId` и call/origin chains ссылаются на правильные определения и `SourceSpan`; одинаковые строки в разных nested scopes получают разные `BindingId`, а повторное использование definition сохраняет ID;
- recursion и forward calls получают понятную стабильную compile error;
- arguments/locals вычисляются eager и один раз, unused values сохраняют runtime errors через roots;
- per-call Float/lift errors сохраняют definition primary и inner-to-outer call chain;
- expansion depth/node limits, включая zero/exact/over boundary, исключают неограниченный graph growth;
- предыдущие fixtures, block-invariance, reset, differential/properties и zero-allocation tests проходят.

### Этап 5 — Базовые осцилляторы и стерео

**Статус:** завершён 2026-11-22 по спецификации 0.6.0. Приняты ADR 0013/0014/0015; реализованы и проверены точные waveform formulas, arithmetic sugar, явный `Stereo`, interleaved frames, equal-power pan и explicit-seed SplitMix64 noise. Все временные заглушки удалены, 239 integration tests и allocation harness проходят, полный DoD выполнен. Контракт, историческая подготовка и финальная приёмка: `docs/development/stages/stage-05-basic-oscillators-stereo.md`.

**Цель:** превратить Beep в небольшой офлайн-синтезатор, не добавляя пока события и GUI.

**Production, отдельными маленькими шагами:**

- 5A: `phasor`, наивные rising `saw`, 50% `square`, `triangle` с формулами §4.8.1 и явно задокументированным aliasing;
- 5A: `gain(input, amount)` и `mix(a, b, balance)` как arithmetic sugar с one-time args/sharing;
- 5B: явный `Stereo`, `stereo(left, right)`, stereo output и interleaved channel contract по §4.8.2;
- 5B: `pan(input, position)` с equal-power law и clamp position;
- 5C: `noise(seed)` после ADR 0015, explicit `RandomStreamId`, SplitMix64, `E2107` и независимые numeric vectors;
- каждый новый op получает origins, verifier rules, capability/resource metadata, reference/differential/property/reset/block coverage;
- PolyBLEP или другой anti-aliasing — только отдельный последующий подэтап, не скрытая замена наивного узла.

**Агенту можно:**

- подготовить waveform vectors на discontinuities и вне их;
- проверять период, symmetry, DC offset, peak и RMS в дополнение к посемпловым tests;
- подготовить spectral tests для будущего aliasing/PolyBLEP подэтапа без реализации AA;
- расширить independent reference и fixed-seed generator;
- проверить channel order, frame partitions и WAV interleaving;
- подготовить SplitMix64/seed/RandomStreamId vectors и explicit verifier corruption cases.

**DoD:**

- сигнатуры, formulas и начальные состояния §4.8.1–§4.8.3 реализованы и проверены аналитически;
- каждый stateful узел проходит block sizes `1/3/64/128/256`, variable partitions, reset, zero/negative/high/nonfinite input cases по контракту;
- gain/mix не дублируют stateful args; function sharing/fresh state и origins сохраняются;
- `Stereo` type/out, pan law, left-before-right errors, interleaved VM/WAV и checked RIFF sizes работают;
- noise seed boundaries/`E2107`, stream identity, independent state и fixed SplitMix64 vectors проходят;
- reference и production совпадают посемплово в пределах допуска на согласованном corpus;
- прежние 208 integration tests, mono WAV/PCM/CLI/atomic/determinism и allocation contracts сохраняются;
- наивный и anti-aliased вариант не выдаются за один и тот же алгоритм; AA не входит в текущий production diff;
- все временные заглушки удалены, общий набор и real CLI mono/stereo/noise scenarios проходят, полный stage DoD выполнен.

#### Подэтап 5D — Явный 2-point PolyBLEP

**Статус:** спецификация 0.7.0 и ADR 0016 приняты, подготовительная SDD/test-facing задача завершена 2026-11-22. Production `saw_polyblep`/`square_polyblep` реализованы, все три заглушки удалены, полный DoD выполнен 2026-11-24. Исторический DoD базового этапа 5 выше относится только к 5A–5C.

**Production:**

- добавить `saw_polyblep(freq)` и `square_polyblep(freq)` по точным формулам §4.8.4, не меняя naive nodes;
- добавить отдельные descriptors, IR/bytecode ops и VM states с одной `f64` phase, `CoreAudio`, origins и существующей `E4001`;
- сохранить explicit branch `dt == 0 || dt > 0.5` без коррекции и PolyBLEP на `dt == 0.5`;
- расширить independent reference, fixed-seed generation, analytic/spectral/reset/partition/verifier/allocation coverage;
- после полного parity удалить три разрешённые подготовительные заглушки и выполнить real CLI/atomic/determinism scenarios.

**Агенту можно по подготовительной задаче:**

- зафиксировать SPEC/ADR/stage/task и compatibility break для одноимённых function declarations;
- механически добавить descriptors, representations, codegen/verifier/VM plumbing и только три явные заглушки: `lower_stage5d_builtin`, `SawPolyblep::next_sample`, `SquarePolyblep::next_sample`;
- подготовить independent formulas/reference, analytic vectors, direct-DFT acceptance и generated tests.

**DoD 5D:**

- оба новых builtins работают через source → WAV и посемплово соответствуют §4.8.4 на всех correction/frequency branches;
- naive samples и все прежние fixtures/WAV/diagnostics не изменены;
- block sizes `1/3/64/128/256`, variable partitions, reset, long render, sharing/fresh state, origins, verifiers и debug stripping проходят;
- fixed spectral acceptance даёт не менее 20 dB alias-energy reduction для каждой формы, не заменяя analytic vectors;
- generated differential/properties и allocation harness покрывают новые ops; steady-state allocations остаются нулевыми;
- все три заглушки удалены, нет ignored tests/dependencies/future-stage infrastructure;
- общий набор и real CLI check/run/atomic/repeated-process scenarios проходят, документация обновлена по факту.

Подробный контракт и разделение работ: `docs/development/stages/stage-05d-polyblep-anti-aliasing.md`. Другие AA algorithms, stdlib/modules и этап 6 в этот diff не входят.

### Этап 6 — Фильтры, delay и feedback

**Статус:** завершён 2026-12-04 по спецификации 0.8.0 и ADR 0008/0017. Подготовительная задача, production filters/delay/feedback, review-исправления и полный DoD завершены.

**Цель:** состояние сложнее фазы и безопасные циклы.

**Production:**

- `one_pole_lowpass` с точной exponential difference equation и отдельный RBJ `biquad_lowpass` по §4.8.5;
- dynamic Sig cutoff/Q, явные endpoint rules, `f64` history и atomic fail-fast state updates через `E4001`;
- `delay(input, seconds: Float)` с checked static seconds → frames, zeroed ring buffer, `E2108` и существующими `E2105`/`E4002` по §4.8.6;
- configurable total `max_delay_buffer_bytes` с default 64 MiB, `E4004` и повторной проверкой перед VM allocation;
- `feedback(previous, initial) { body }` с обязательной встроенной односемпловой задержкой, paired read/write и checked `f32` initial;
- descriptors, origins, verifier rules, capabilities/resources, independent reference и reset/block/allocation coverage;
- probes на уровне внутренних tests, если нужны для диагностики состояния, без публичного probe backend/UI.

**Агенту можно по подготовительной задаче:**

- зафиксировать SPEC/ADR/stage/task и compatibility breaks для имён новых builtins;
- механически добавить descriptors, representations, config/codegen/verifier/VM plumbing и только девять заглушек, перечисленных в stage/task document;
- рассчитать impulse/step response независимо и реализовать test-only reference;
- добавить stability/block-invariance properties, длинные renders/reset, delay budget и feedback pairing/cycle corruption tests;
- добавить analytic spectral/transfer acceptance после выбора фильтров без замены посемпловых tests.

**DoD:**

- impulse/step responses совпадают с независимыми analytic/reference values на всех filter/cutoff/Q branches;
- delay rounding, initial zeros, ring wrap, reset и memory zero/exact/over/overflow cases проверены;
- мгновенный цикл и повреждённые feedback pairs отклоняются verifier;
- feedback имеет explicit initial и встроенную односемпловую задержку, fresh/sharing/reset semantics и body-origin runtime errors;
- NaN/Inf не записываются в filter/delay/feedback state, diagnostics сохраняют code/origin/frame и ошибочный transition не меняет state;
- блоки любой допустимой длины и variable partitions не меняют samples или первый diagnostic;
- independent reference, generated differential/properties, debug stripping и zero-allocation render/reset проходят;
- все девять заглушек удалены, общий набор и real CLI/atomic/repeated-process scenarios проходят;
- все прошлые DSP fixtures проходят без незадокументированных expected changes.

Подробный контракт и разделение работ: `docs/development/stages/stage-06-filters-delay-feedback.md`. Dynamic delay, другие filters, duration literals вне render, modules/stdlib и этап 7 в этот diff не входят.

### Этап 6H — Reliability и release foundations

**Статус:** завершён по спецификации 0.10.0. Это corrective stage после этапа 6 и перед 7A. Он не переписывает историческую приёмку этапа 6 и не добавляет языковые возможности этапов 7–9. Фактическая приёмка и измерения находятся в stage document.

**Цель:** устранить подтверждённые аудитом reliability/performance пробелы baseline до добавления modules, ADT, events и probes.

#### 6H.1. Stack safety

Длинная left-deep binary chain не увеличивает текущий parser depth metric, после чего рекурсивные traversals могут аварийно завершить process через stack overflow.

Требуется:

- валидный source не должен вызывать process abort независимо от формы binary/pipeline chain;
- structural depth ограничивается source `E1102` по фактической высоте AST, включая binary/desugared pipeline; точная метрика и compatibility break зафиксированы в §10.1 и ADR 0021;
- ограничение checked AST/Typed AST охватывает sema, lowering/evaluation и recursive drop, а не только parser;
- regression запускается в subprocess в debug и release;
- простое увеличение stack size не считается исправлением.

#### 6H.2. Allocation measurement

Process-wide allocation suite нестабилен между повторными runs, хотя isolated scenarios стабильны. Это не доказывает production allocation, но делает CI недетерминированным.

Требуется:

- изолировать measured region/process/thread корректно: общий lock для всех counter-based тестов и thread-local guard исключают allocations параллельного test harness;
- отделить harness allocations от VM call и сохранять fixture/operation/before/after/delta при failure;
- добавить warmup всего необходимого test path;
- при failure сохранять полезную диагностику источника allocation;
- подтвердить повторяемость default, serial и isolated runs;
- не объявлять production VM allocating без отдельного воспроизведения;
- не удалять и не ослаблять allocation assertions ради зелёного CI.

#### 6H.3. BUF-001 — buffered PCM16 writer

Renderer вызывает `write_all` для каждого двухбайтового PCM16 sample.

Требуется:

- `io::BufWriter` на library renderer boundary, а не только в CLI; buffer не растёт от длительности WAV;
- сохранить точные bytes, frame indices, quantization и nonfinite diagnostics;
- явно вызвать `flush` после успешного render и вернуть его ошибку как `RenderError::Io`; failing render сохраняет первый diagnostic без преждевременного explicit flush;
- сохранить atomic publish;
- приложить before/after benchmark на одном окружении;
- сравнить output WAV по bytes/hash для совместимого deterministic case.

#### 6H.4. Input и resource budgets

Требуется закрыть как минимум:

- source byte limit на host input boundary;
- token budget во время lexing, а не после построения полного `Vec<Token>`;
- structural AST safety из 6H.1;
- общий checked audio buffer/register budget до VM allocations;
- checked `block_size × audio_register_count × sample_size` и связанные overflow paths;
- понятную конфигурацию `check`/`run`, чтобы одинаковая программа и одинаковый заявленный config не проверялись с неожиданно разными sample rate/budgets.

Для локального CLI это reliability improvement; для будущих LSP/server/untrusted patches — обязательная защита от resource exhaustion.

#### 6H.5. VM post-error contract

Для 0.1 выбрана модель poisoned VM по ADR 0021:

- любая ошибка после начала dispatch отравляет VM; повторный `render_into`, включая empty block, до `reset()` возвращает `VmRuntimeError::Poisoned` без allocations;
- ошибки block size/interleaved layout/index arithmetic, обнаруженные до dispatch, не отравляют VM;
- `reset()` очищает poison и восстанавливает registers, node state и absolute sample index;
- caller output failed block не копируется, sample index не продвигается, transactional rollback не заявляется.

Недопустимо оставлять неявное состояние, при котором `sample_index` не продвинулся, а internal oscillator/filter/delay/feedback state уже частично изменился и доступен для retry.

#### 6H.6. Verification infrastructure

До release 0.1 SHOULD появиться:

- release smoke/regression tests;
- Windows/macOS CI в дополнение к Ubuntu;
- parser/compiler fuzzing после стабилизации budgets;
- актуальные VM-only и end-to-end render benchmarks;
- проверка docs links и актуальности current-state sections.

Исторические benchmark numbers нельзя выдавать за характеристики нового HEAD без повторного измерения.

#### DoD 6H

- Все пять технических пробелов 6H.1–6H.5 имеют production fix либо явно согласованный контракт и regression coverage.
- Полный suite проходит без ignored/flaky tests.
- Debug/release stack-safety regressions завершаются diagnostic, а не abort.
- Allocation suite повторяемо стабилен.
- Buffered writer сохраняет output compatibility и сопровождается реальным замером.
- Resource limits срабатывают до соответствующих allocations.
- VM retry без reset либо отклоняется явно, либо имеет проверенную transactional semantics.
- README текущего состояния не содержит чрезмерных гарантий.
- Этап 7A в тот же diff не включён.

Подробный scope и test matrix: `docs/development/stages/stage-06h-reliability-and-release-foundations.md`.

### Этап 7A — Minimal modules

**Статус:** завершён 2026-12-10 по спецификации 0.11.0 и ADR 0022. Подготовительный SDD/scaffold/test-facing diff, production parser/loader/sema/lowering, CLI provider, review-исправление AST budget и полная приёмка выполнены. Все четыре временные заглушки удалены.

Реализовать семантику §4.14/§5.16: multi-file source set, один entry module, namespace imports/exports/aliases, deterministic loading, cross-file diagnostics и aggregate budgets. Source-provider boundary не выполняет скрытый filesystem I/O; stdlib использует тот же resolver.

**Production, отдельными маленькими шагами:**

- module lexer/parser с quoted paths, qualified names, export wrappers, entry/library structural rules и exact spans;
- canonical `ModulePath`/`ModuleSourceSet`, deterministic supplied-source loader, cycle/missing diagnostics, SourceMap/ModuleId assignment и aggregate budgets;
- per-module resolver/type checker с private-by-default exports и compilation-wide BindingIds/FunctionIds;
- module-aware lowering с first-use instantiation, eager module roots, diamond sharing, fresh function calls и cross-module origins;
- explicit CLI filesystem provider, bounded reads, source/host error separation и сохранение atomic WAV/repeated-process behavior;
- две независимые `.ln` libraries + entry, analytic audio и полный compatibility/determinism/resource suite.

**Агенту можно по подготовительной задаче:**

- зафиксировать SPEC/ADR/stage/task и diagnostics/budget contracts;
- механически добавить representations, path/source-set utilities, lexer tokens, config/outcome/facade plumbing и ровно четыре заглушки: `parse_module_with_config`, `load_module_graph`, `check_modules`, `lower_modules`;
- подготовить synthetic multi-source contract tests, analytic audio vectors, source-order/budget/origin cases и library fixtures;
- не переводить existing single-file CLI на неработающий scaffold и не реализовывать основную module semantics.

**DoD:**

- imports/exports/namespaces/aliases и builtin-only prelude соответствуют §4.14; module grammar принят до parser implementation;
- cycles/missing/duplicates/invalid paths дают bounded source-aware diagnostics с точными SourceIds/spans и deterministic fail-fast order;
- origins переживают cross-module inlining/lowering и указывают на правильные file/span;
- aggregate source/token/AST/module-count/module-depth budgets проверяются на всём loaded graph, включая zero/exact/over;
- differential fixtures собирают один source set разными порядками supplied files и получают equivalent artifact/diagnostics;
- unused imports не создают state; first-use/eager roots/diamond sharing/fresh calls проверены;
- минимум две независимые `.ln` libraries и entry program работают через library API и real CLI с analytic expected audio;
- package manager/registry не добавлены; все четыре подготовительные заглушки удалены и полный общий набор проходит.

Подробный контракт, allowlist и фактические результаты: `docs/development/stages/stage-07a-minimal-modules.md`.

### Этап 7B — Structured graph construction

**Статус:** завершён 2026-12-11 по спецификации 0.12.0 и ADR 0023. Подготовительный diff, parser production slice, nominal sema, bounded pattern analysis, structured evaluator/lowering и полный debug/release DoD выполнены. Все десять временных заглушек удалены.

Реализовать type declarations, nominal records/variants, pattern checking, exhaustiveness, unreachable-pattern diagnostics и graph-construction-only `match` по §4.6/§5.18. Generics добавляются только по отдельному минимальному контракту.

**Production, отдельными маленькими шагами:**

- structured grammar на single-file/module paths: type/export declarations, constructors, limited record field access, match/patterns, exact spans и checked AST height/node accounting;
- deterministic TypeId/VariantId/FieldId, nominal resolution, export/private rules, structured function signatures и source-aware fail-fast diagnostics;
- typed constructor/match/pattern representations, exact-field checks, arm result promotion, nested pattern-matrix exhaustiveness/unreachable и `PatternLimits`;
- graph-construction evaluator для Known/DependsOnParameters structured values и selected-arm semantics при concrete calls;
- `GraphValue<NodeId>` lowering с erased containers/tags, ordered eager leaf roots, sharing/fresh state, valid origins и unchanged primitive IR/bytecode/VM;
- ordinary `Operator`/`Algorithm` reference fixture с `Stack`/`Parallel`, analytic audio, module/source-order determinism, partitions/reset/debug stripping, real CLI и полный compatibility suite.

**Агенту можно по подготовительной задаче:**

- зафиксировать SPEC/ADR/stage/task, diagnostics, evaluation/root semantics и analysis budgets;
- механически добавить syntax/Typed AST representations, resolved IDs/storage, `|` lexing, diagnostic codes, config/facade plumbing и только десять явных заглушек ниже;
- подготовить independent syntax/sema/pattern/graph/audio/module/budget tests и ordinary-language FM topology fixtures;
- не реализовывать основные parser/sema/pattern-analysis/lowering algorithms и не переводить существующие programs на placeholder success.

**Десять разрешённых временных заглушек:**

1. `syntax::parser::Parser::parse_type_declaration`;
2. `syntax::parser::Parser::parse_constructor`;
3. `syntax::parser::Parser::parse_match_expression`;
4. `sema::check::resolve_named_type`;
5. `sema::check::check_type_declaration`;
6. `sema::check::check_constructor`;
7. `sema::check::check_field_access`;
8. `sema::check::check_match`;
9. `sema::check::ExpansionEvaluator::evaluate_structured_expression`;
10. `ir::lower::lower_structured_expression`.

Transitional Rust-сигнатуры могут уточняться человеком, но final lowering обязан поддерживать structured arguments/results через `GraphValue`, а не ограничиваться одним NodeId. Все десять `todo!` удаляются до завершения 7B.

**DoD:**

- отсутствующий вариант и unreachable pattern получают стабильные source-aware `E2301`/`E2302` с точными SourceIds/spans и deterministic fail-fast order;
- unknown/missing/duplicate fields, unknown types, private types/constructors и analysis limit получают задокументированные codes/spans;
- nested record/variant coverage работает без Cartesian materialization и превышает configured budget через `E2306` до неконтролируемого роста;
- `match` не создаёт скрытого per-sample branch или runtime tag; только selected arm создаёт nodes/roots/state;
- records/variants могут содержать текущие primitive/structured types; eager leaf roots, sharing и fresh per-call state сохраняются;
- record описывает operator/parameter configuration, variant выбирает `Stack`/`Parallel` через ordinary language declarations и analytic reference audio;
- одинаковый variant/config и permutations supplied sources дают тот же verified graph semantics; runtime signals не меняют topology;
- module exports/private signatures, cross-file origins, function concretization, partitions, reset, debug stripping и real CLI проходят;
- все десять заглушки удалены; полный debug/release compatibility/static/allocation suite проходит без ignored tests;
- подготовительные и production фактические результаты записаны отдельно, этап не объявляется завершённым по одному scaffold.

Подробный контракт, allowlist и фактические результаты: `docs/development/stages/stage-07b-structured-graph-construction.md`.

### Этап 7C — Kernel/numeric/stdlib decision gate

**Статус:** завершён 2026-12-11 по спецификации 0.13.0 и ADR 0024/0025. Numeric/Kernel/stdlib decisions, dual `gain`/`mix`, shadowing и полный debug/release DoD реализованы и приняты. Следующий этап — 7D. Это не разрешение удалить builtins.

**Production/source slice:**

- принять `f64` phase/fused oscillator-PM numeric gate и `core-portable` profile по §5.15;
- составить полный inventory и принять Kernel/stdlib/native/host classification по §5.13;
- добавить `stdlib/mixing.ln` с dual source `gain`/`mix`, explicit imports и сохранёнными native baselines;
- разрешить source-order builtin shadowing по §4.5 без native deletion или изменения прежних valid programs;
- доказать initial slice independent analytic/native-source/graph/resource/partition/reset/nonfinite/allocation/real-CLI checks.

**Агенту можно по этой задаче:** подготовить SPEC/ADR/inventory/stage/tests/fixtures и механически изменить только `src/sema/check.rs` для согласованного shadowing. Другие core algorithms, dependencies, future-stage APIs и canonical migration не входят в allowlist.

**DoD:**

- каждый существующий DSP primitive занесён в inventory и классифицирован по §5.13;
- для каждого source candidate заданы native baseline, independent oracle, numeric tolerance/exactness, state/reset/error contract и performance acceptance method;
- принят numeric ADR §5.15; неявный `f64 → f32` phase narrowing запрещён;
- определены `stdlib/mixing.ln`, naming/import policy, builtin-only prelude и versioning вместе с Core;
- определены explicit alternatives и backend profiles без global monkey-patching;
- определены primitives, необходимые ADSR/events/voices/probes, без скрытых runtime hacks;
- утверждённые ADR/inventory/fixtures и минимальный importable stdlib slice с реальными `gain`/`mix` существуют;
- source-order shadowing и отсутствие implicit stdlib resolution проверены, native builtins сохранены;
- отсутствуют непроверенные deletion diffs и empty placeholder modules;
- полный debug/release/general/compatibility/allocation набор прошёл, фактические результаты записаны в stage report.

Подробный контракт и приёмка: `docs/development/stages/stage-07c-kernel-numeric-stdlib.md`; inventory: `docs/development/dsp-inventory.md`.

### Corrective 7C.1 — Canonical embedded stdlib provider

**Статус:** завершён 2026-12-11 по спецификации 0.14.0 и ADR 0026. Root-relative stdlib, embedded CLI provider, `E2204` и полный debug/release DoD реализованы и приняты. Исторические результаты 7C сохраняются. Следующий этап — 7D.

**Production/source slice:**

- разрешить root-relative `stdlib/**` из entry и nested modules по §4.14 без изменения остальных importer-relative paths;
- предоставить canonical `stdlib/mixing.ln` через embedded CLI registry без physical entry-root copies и filesystem discovery;
- зарезервировать CLI `stdlib/**` и отклонять local conflict как source-free `E2204` с exit `2`; unknown path без conflict сохраняет `E2201`;
- сохранить explicit supplied sources для in-memory hosts, builtin-only prelude и все compiler/resource contracts.

**Агенту можно по этой задаче:** изменить только `src/module.rs`, `src/main.rs`, `src/diagnostic.rs`, SPEC/ADR/current documentation и tests/fixtures/test-support. Другие production files, dependencies и future-stage APIs запрещены.

**DoD:**

- исходный `fixtures/valid/stage-07c/main.ln` запускается через CLI без local stdlib и даёт точный analytic PCM;
- entry и nested modules получают один canonical root-relative module с deterministic ModuleId/SourceIds;
- arbitrary physical roots и repeated processes сохраняют artifacts/WAV при отсутствии conflict;
- differing local file/directory/symlink получает `E2204`, unknown stdlib path — `E2201` с exact SourceId/quoted span, failed run не публикует output;
- non-stdlib imports, in-memory provider, resource budgets, origins и builtin-only prelude сохраняют поведение;
- полный debug/release/general/compatibility/allocation/static набор прошёл, результаты записаны отдельно от historical 7C.

Подробный контракт и приёмка: `docs/development/stages/stage-07c1-canonical-stdlib-provider.md`; решение: ADR 0026.

### Этап 7D — `ExecutableProgram`, `Engine` и offline host

**Статус:** завершён 2026-12-11 по спецификации 0.15.0 и ADR 0027. Executable/Engine/offline host, canonical `render`, совместимый `run`, independent reference/WAV/partition/reset/config и separate allocation acceptance реализованы. Debug/release — **431 integration + 8 allocation tests (439 total)**, 0 failed/ignored. Следующий этап — 7E по отдельной задаче.

Post-review erratum 2026-12-12: исходная запись сохранена, но независимый debug-запуск audited HEAD дал **432 integration + 8 allocation = 440**; 7D добавил четыре CLI tests вместо посчитанных трёх. Текущая приёмка после post-review fixes находится в [`pre-7E corrective report`](docs/development/stages/stage-pre-7e-corrective.md).

Ввести opaque validated executable handle и preallocated Engine lifecycle по §5.8.1. Проверка execution config/resources происходит до allocations/start. Event input не имитируется до 8C.

**Production:**

- добавить `engine` layer, opaque `ExecutableProgram`, `EngineConfig`, borrowing `Engine` и structured creation/runtime errors;
- добавить single/module/provider `compile_executable*` facade с owning outcomes, сохранив низкоуровневый `CompiledProgram`/VM test API;
- перевести offline WAV на explicit `render_offline(&mut Engine, ...)`; legacy `render` становится wrapper над тем же Engine;
- добавить canonical `linen render` и сохранить `linen run` как alias без warning и изменения прежних flags/stdout/diagnostics/exit codes;
- проверить sample-rate match, independent block/memory config, source-aware delay budget, non-delay budget и все runtime/reset/poison/layout cases;
- измерить allocations отдельно для compile, Engine creation и steady-state render.

**Агенту можно по явной задаче полной реализации:** изменить только `src/engine.rs`, `src/api.rs`, `src/lib.rs`, `src/render/mod.rs`, `src/main.rs`, SPEC/current docs и tests/fixtures/test-support по согласованному allowlist. Временные заглушки не создаются; VM/DSP/IR/bytecode algorithms, dependencies и future-stage APIs не входят в diff.

**DoD:**

- существующий execution path переведён на общий Engine; Typed AST reference остаётся независимым oracle;
- `ExecutableProgram` opaque для unchecked mutation; single/module/provider compile и independent Engines работают;
- `reset`, `render_into`, block/output layout и VM poison/error contract описаны и проверены без скрытых режимов;
- sample-rate mismatch, invalid config, delay/VM budgets и overflow отклоняются до соответствующих allocations с typed/source-aware errors;
- offline WAV renderer стал consumer Engine; WAV bytes/PCM/I/O/flush semantics сохранены;
- `linen check` и `linen render` используют разные стадии общего pipeline; `run` остаётся совместимым alias;
- отсутствуют обязательный serialized bytecode file и преждевременный stable ABI;
- одинаковый source/config и фактически поддерживаемые inputs дают одинаковый PCM через прежний reference path там, где он сохранён, и новый offline host;
- allocations измеряются отдельно для compile/create/render;
- нет placeholders/ignored tests; полный debug/release/general/compatibility/static/doctest/rustdoc набор прошёл, фактические результаты записаны в stage report.

Подробный контракт, allowlist и приёмка: `docs/development/stages/stage-07d-executable-engine-offline-host.md`; решение: ADR 0027.

### Этап 7E — Minimal realtime output

**Статус:** завершён 2026-12-12 по спецификации 0.16.0 и ADR 0028. Backend/ownership spike дал go; OwnedEngine, CPAL host, continuous `play`, fake-device/offline parity, repeated callback allocations, fail-stop/xrun/error lifecycle, user-confirmed audible RT-01 и external callback benchmark реализованы и приняты. Debug/release — **453 integration + 9 allocation tests (462 total)**, 0 failed/ignored. Следующий этап — 7F по отдельной задаче.

До production implementation отдельная задача [`pre-7e-backend-ownership-spike.md`](docs/development/tasks/pre-7e-backend-ownership-spike.md) обязана доказать компилирующимся harness фактические backend callback bounds и безопасную ownership/lifetime/drop-order схему для `ExecutableProgram`/`Engine`. Она выбирает backend через новый detailed ADR, проверяет fake-callback/offline parity и даёт go/no-go для начала 7E. Сам по себе spike не начинает и не завершает production 7E; audible RT-01 остаётся приёмкой 7E.

Выбраны CPAL `=0.18.2`, `ctrlc = "=3.5.4"`, Arc-backed `OwnedEngine`, exact f32/rate/channel negotiation и continuous `linen play` до Ctrl+C по §5.8.2 и ADR 0028. `linen play` компилирует и проверяет программу до stream construction/start, создаёт OwnedEngine и передаёт bounded blocks в общий callback. Existing borrowing Engine/offline WAV сохраняются. Source-free realtime host/configuration/lifecycle errors используют новый `E4006`; runtime diagnostics сохраняют `E4001`.

**Production:**

- добавить shared immutable executable ownership и `OwnedEngine: Send + 'static` без deep clone/unsafe/leak/global state;
- реализовать общий allocation-free callback с fixed/variable/empty/partial/oversized partition support и fake-device/offline parity;
- добавить CPAL default-output negotiation, explicit xrun/fatal error policy, start/Ctrl+C/stop/drop lifecycle и structured report;
- добавить `play --sample-rate/--block-size`, retained-origin runtime diagnostics и exact CLI exits;
- проверить OwnedEngine creation/callback allocations, independent instances/reset/restart, real RT-01 и external callback timing benchmark.

**DoD:**

- fake-device host вызывает тот же callback/render path с разными partitions и сравнивает samples с offline Engine;
- callback проходит repeated allocation checks и не содержит blocking I/O/compile/module loading;
- реализованы явные start/stop/error/xrun policies и корректное завершение без dangling audio thread;
- OwnedEngine ownership/drop order доказан компилирующимся CPAL harness, borrowing offline API и прежние WAV/diagnostics сохранены;
- проведён audible RT-01 smoke минимум на одной документированной конфигурации;
- benchmark фиксирует callback duration distribution, block size/sample rate, graph, xruns и underruns;
- отсутствие xruns в коротком smoke не объявляется доказательством hard realtime;
- MIDI, GUI, live source reload и parameter automation остаются вне DoD.

Подробный контракт, allowlist и фактические результаты: `docs/development/stages/stage-07e-minimal-realtime-output.md`; решение: ADR 0028.

### Этап 7F — Baseline optimizer

**Статус:** завершён 2026-12-12 по спецификации 0.17.0 и ADR 0029. Все configured transforms, generated/nonfinite/verifier/resource/allocation checks и release benchmarks приняты. Debug/release — **467 integration + 9 allocation tests (476 total)**, 0 failed/ignored. Следующий этап — 7G по отдельной задаче.

Реализовать configured correctness-first slices по §5.17 до массовой source DSP migration: finite scalar folding/compile-time hoisting, pure CSE с safe compaction, minimal constant-rate scalar forwarding/lift elimination и audio-buffer lifetime reuse. `CompileConfig::default()` использует `Baseline`; `OptimizationLevel::None` сохраняет unoptimized oracle.

**DoD:**

- определён numeric/observability contract optimized vs unoptimized: samples/PCM bitwise на одном target/config, diagnostic code/kind/SourceId/spans/label order и первый error frame точно; внутренние IDs могут перенумеровываться;
- все stateful/fresh-call operations классифицированы как `Pure`/`Checked`/`Stateful`/`StateMutation`; только pure computations участвуют в CSE/compaction;
- IR/bytecode verifiers до/после каждого pass принимают только корректные transformed artifacts; origins, eager roots, delay budget и first-error sample сохраняются;
- property/differential tests сравнивают optimized/unoptimized на generated graphs, required/variable partitions, reset/poison/debug stripping и nonfinite inputs;
- benchmarks разделяют compile/create, VM-only и offline end-to-end effects на representative stdlib/DSP graphs и фиксируют resource deltas;
- regression budget задан до migration: zero new steady-state allocations, no state/delay/register growth и не более 5% median VM-only/end-to-end regression;
- transforms без измеримого уменьшения nodes/instructions/registers или воспроизводимого timing improvement не включаются;
- отсутствуют placeholders/ignored tests; полный debug/release/general/compatibility/static/doctest/rustdoc набор прошёл, фактические результаты записаны в stage report.

Подробный контракт, allowlist и приёмка: `docs/development/stages/stage-07f-baseline-optimizer.md`; решение: ADR 0029.

### Этап 7G — Dual source DSP migration

**Статус:** завершён 2026-12-12 по спецификации 0.18.0 и ADR 0030/0031. Debug/release — **489 integration + 11 allocation tests (500 total)**, 0 failed/ignored. На момент historical acceptance следующим назывался 8A; последующий audit заменил это текущим corrective roadmap 7G.1–7G.6 без изменения historical results.

Выполнить максимальную source stdlib migration по §5.14 через общие typed primitives §4.8.7/§5.19. Начальный slice — routing/gain/mix; затем oscillators/pan, filters и отдельный U64/SplitMix64. Kernel сохраняет только общие arithmetic/conversions/math/compare/select, phase/state/delay/feedback, stereo/output и execution/resource mechanics либо native paths, retained по измеренной причине.

**Slices:**

- 7G.0 — SPEC/ADR, native mirrors, scaffold, independent tests и release harness;
- 7G.1 — `Sig64`/`Bool`, conversions/math/select/phase и typed `Sig64` feedback;
- 7G.2 — source/native oscillators и equal-power pan;
- 7G.3 — source one-pole и RBJ native baseline; атомарная multi-state migration RBJ получила `deferred`;
- 7G.4 — U64 literals/operators/feedback и source SplitMix64;
- 7G.5 — per-primitive canonical decisions, accepted public examples и final inventory.

**DoD:**

- native и `.ln` paths сосуществуют до acceptance; differential oracle не вызывает expected из проверяемой implementation;
- typed syntax/sema/IR/bytecode/verifiers/VM/resources покрывают ADR 0030, а все четырнадцать preparatory заглушек удалены;
- каждый algorithm проходит analytic/differential/reset/partition/nonfinite/optimizer/resource/allocation tests и release benchmark;
- canonical source проходит zero-allocation/delay/logical-state gates и не более 5% median VM-only/end-to-end regression в каждом corresponding optimization mode; typed resource deltas опубликованы;
- public examples и FM building blocks используют accepted явные stdlib imports; source/native alternatives существуют как разные modules/exports;
- по итогам каждого slice зафиксировано `migrated`, `retained native` по numeric/performance причине либо `deferred`;
- полный debug/release/general/compatibility/differential/properties/allocation/static/doctest/rustdoc набор прошёл без placeholders/ignored tests;
- доказан source stdlib path и честная классификация оставшихся intrinsics; массовое удаление native DSP не требуется и не выполняется без отдельной пользовательской задачи.

Подробный контракт, allowlist, удалённые preparatory stubs и фактическая приёмка: `docs/development/stages/stage-07g-dual-source-dsp-migration.md`; решения: ADR 0030/0031. `gain` — canonical migrated, остальные candidates — retained native по timing, RBJ — deferred по atomic multi-state.

### Corrective 7G.1 — Source execution, record state и native removal

**Статус:** остановлено для аудита; lazy/fused реализован как эксперимент, record feedback/RBJ и native deletion не выполнены.

Реализовать typed CSE/forwarding/reuse, lazy pure regions и verified fused blocks по ADR 0032; flat record feedback с atomic group commit и source RBJ по ADR 0033; затем measured source-only migration и explicit-import breaking change по ADR 0034.

**DoD:**

- lazy regions исполняют только selected pure work, checked/stateful branches сохраняют eager semantics, fused/optimizer output и diagnostics побайтово/точно совместимы с `None`;
- record feedback проверяет initial/types/group structure и не оставляет частично обновлённое state после ошибки; RBJ совпадает с independent `f64` baseline;
- corresponding native/source 5% median VM-only/end-to-end gate пройден до deletion;
- algorithm-specific builtins/native mirrors удалены, old unqualified names получают `E2102`, все fixtures используют явные imports;
- полный debug/release/general/compatibility/differential/properties/allocation/static/doctest/rustdoc набор прошёл без placeholders/ignored tests, фактические результаты записаны в corrective stage report.

Подробный контракт: `docs/development/stages/stage-07g1-source-execution-and-native-removal.md`.

### Corrective 7G.2 — Cleanup и semantic stabilization

**Статус:** завершён 2026-12-13 по спецификации 0.20.0 и ADR 0035/0037. Debug/release all-targets — по **5 library unit + 10 allocation + 496 остальных integration = 511**, 0 failed/ignored. `FusedBlock` удалён, lazy независимо принят; следующий этап — 7G.3 по отдельной задаче. Benchmark measurements и A/A limitation записаны в stage report.

- Зафиксировать audit verdict новым stage document, сохранив historical 7G.1 report без retroactive edits.
- Заменить ADR 0032 решением 0035: lazy pure regions оцениваются отдельно, `FusedBlock` rejected/superseded.
- Удалить `FusedBlock` из `Baseline`, instruction/verifier/runtime/reuse как WIP experiment; fusion-specific tests заменить semantic equivalents на том же corpus.
- Сохранить typed primitives ADR 0030, source algorithms, typed optimizer и independent oracles.
- Сохранить `lazy_select*` только после самостоятельной матрицы: selected branch only, condition first, nested true/false, external immutable inputs, eager fallback для checked/state/delay/mutation, pure nonfinite в невыбранной branch, exact eager diagnostics, optimized/reference parity и malicious verifier/origin cases.
- Расширить migration benchmark absolute timings, environment/lock metadata, A/A noise и Baseline-vs-None reporting по ADR 0037.
- Обновить AGENTS/SPEC/current development roadmap: после завершения единственный следующий этап — 7G.3, не 8A.

**DoD:** production artifact не содержит `FusedBlock` и nested fused executor; все pre-existing non-fusion semantics сохранены, lazy имеет собственные tests; полный debug/release/static suite зелёный; benchmark воспроизводимо показывает source/native, None/Baseline, absolute units и environment; report явно перечисляет удалённые WIP APIs, semantic replacements, фактические totals/measurements и limitations.

Подробный контракт: `docs/development/tasks/stage-07g2-cleanup-semantic-stabilization.md` и `docs/development/stages/stage-07g2-cleanup-semantic-stabilization.md`.

### Corrective 7G.3 — Atomic record feedback и source RBJ candidate

**Статус:** завершён 2026-12-13 по спецификации 0.21.0 и ADR 0038. Debug/release all-targets — по **6 library unit + 11 allocation + 515 остальных integration = 532**, 0 failed/ignored; полный static/doctest/rustdoc набор зелёный. Source RBJ проходит correctness/resource/allocation/repeated-process corpus; native остаётся canonical. Benchmark 13/13 parity, но A/A не прошёл 5% diagnostic threshold. Следующий этап — только 7G.4.

ADR 0038 заменяет 0033 и фиксирует раздельные `Step.output`/`Step.next` через terminal `step(output, next)` по §4.8.9 отдельно от optimizer/backend. Реализовать parser/sema/IR/bytecode/verifier/VM/resource support flat record feedback и `stdlib/filters.ln::biquad_lowpass(input: Sig, cutoff: Sig, q: Sig): Sig` с exact native RBJ operation order. Сохранить native RBJ candidate/baseline и current public calls; добавить independent RBJ oracle и полный multi-state corpus. Подробный контракт и фактический статус: `docs/development/tasks/stage-07g3-atomic-record-feedback-source-rbj.md` и `docs/development/stages/stage-07g3-atomic-record-feedback-source-rbj.md`.

**DoD:** source RBJ проходит numeric/differential/error/reset/partition/allocation gates; failed frame оставляет group полностью unchanged; отсутствуют partial writes, placeholders и biquad-specific Kernel operation; отдельно доказаны оба endpoint output/next cases, последний failed field не оставляет committed prefix, generated flat-record sizes 1/2/4/resource maximum и malformed protocols проверены; performance измерен и опубликован, native RBJ MAY остаться canonical; полный suite зелёный, roadmap разрешает только 7G.4.

### Corrective 7G.4 — `FrameKernelIr` и backend decision spike

**Статус:** завершён 2026-12-13 по спецификации 0.22.0 и ADR 0036. Cranelift выбран production candidate для 7G.5; safe interpreter отклонён как production candidate и сохранён experimental test executor. Root debug/release all-targets — по **6 library unit + 12 allocation + 534 other integration = 552 tests**, Cranelift debug/release — по **14 tests**, 0 failed/ignored; static/doctest/rustdoc зелёные. Commit-bound `source_dsp_stress_16` на `6f926b0c70602342e3e613e6e1dce4e41da95bdf` проходит absolute budgets в `None`/`Baseline`: compiled p99 517.665/587.717 µs, offline 32.001/32.212 ms, aggregate improvement 92.391/91.959%. Native 5% diagnostic target не достигнут; accepted same-source baseline не установлен из-за A/A limitations. Production default и Engine/CLI integration не меняются; следующий этап только 7G.5.

Принять ADR 0036 с bufferless `FrameKernelIr`, verifier, origin/error mapping и target/security profile по §5.20. Построить safe scalar interpreter из того же IR и покрыть все operations source algorithms, включая RBJ group commit. В отдельном experimental diff/feature проверить один Cranelift target profile без изменения Core `forbid(unsafe_code)` или pinned toolchain. Добавить deterministic `source_dsp_stress_16` и measurements ADR 0037. Зафиксировать production candidate либо no-go с evidence.

**DoD:** ни один spike не стал скрытым production default; safe/compiled candidates сравниваются на одном IR/corpus; malformed IR отклоняется verifier, resource/steady-state contracts доказаны; report содержит commit-bound absolute timings, p50/p95/p99, compile/create, A/A, allocations/parity и resource/security costs; ADR явно выбирает backend, отклоняет его либо требует следующий отдельный spike; SIMD/AOT packaging/hot reload/stable ABI отсутствуют; при no-go deletion и 8A остаются заблокированными.

### Corrective 7G.5 — Production execution и canonical source migration

**Статус:** завершён 2026-12-13 по спецификации 0.23.0 и ADR 0039. Root debug/release — по **6 library unit + 12 allocation + 537 other integration = 555 tests**, adapter — по **24 tests**, 0 failed/ignored; static/doctest/rustdoc зелёные. Commit-bound supported Engine `None`/`Baseline`: p50 470.183/471.365 µs, p95 522.425/497.486 µs, p99 559.233/560.414 µs, offline 34.861/34.514 ms, absolute budgets и required A/A пройдены; aggregate improvement 91.094/91.315%. Первый accepted source baseline зафиксирован на `a81a1f5b3b1133d684ad761988645779584f2727`; следующий этап только 7G.6.

Реализовать owned preallocated `EngineExecutor` contract и отдельный supported Cranelift adapter. Существующие Core Engine/offline/realtime/CLI constructors сохраняют reference VM default. Adapter `Auto` использует Cranelift default на `x86_64-unknown-linux-gnu` и reference VM на остальных targets; `Reference` и `Cranelift` выбираются явно, а ошибки target/lowering/codegen/create не получают скрытого fallback. Общие Engine, offline WAV и bounded realtime callback обслуживают оба execution paths.

До 7G.6 раскрыть все legacy algorithm instructions в общий `FrameKernelIr`: общие `Phase`, `Sig64`/`U64` feedback, scalar math/select и checked error classes сохраняют old unqualified calls, numeric formulas, source instructions и первый error без native calls. RBJ получает четыре kernel feedback slots и выполняет все checks до первого write.

Сделать canonical source все algorithms inventory: `gain`, `mix`, `pan`, `sine`, `phasor`, naive oscillators, PolyBLEP pair, one-pole, RBJ и noise. Перевести public examples/FM building blocks на explicit stdlib imports, обновить DSP inventory/execution docs и прогнать absolute stress/same-source budgets ADR 0037. Native builtins/mirrors и old source compatibility сохраняются до 7G.6. Точный allowlist: `docs/development/tasks/stage-07g5-production-execution-canonical-source.md`.

**DoD:** все algorithms имеют canonical source и проходят correctness matrix; adapter production execution проходит absolute §10.2 budgets в `None`/`Baseline`, reference VM остаётся рабочей; hidden algorithm substitution/native fallback отсутствуют; zero steady-state allocations и checked resources подтверждены на reference/compiled offline/realtime paths; docs различают Core/adapter defaults, targets/fallback/limitations; полный root/adapter debug/release/static набор и clean commit-bound benchmarks зелёные; только после этого разрешается 7G.6.

### Corrective 7G.6 — Native deletion, explicit-import break и pre-8A acceptance

**Статус:** завершён 2026-12-14 по спецификации 0.24.0 и ADR 0034/0037. Root debug/release — по **6 library unit + 12 allocation + 537 other integration = 555 tests**, adapter — по **24 tests**, 0 failed/ignored; static/doctest/rustdoc зелёные. Clean commit-bound `e0db04e39a14e97180014dd1177306ac9fd69f8a`: supported Engine `None`/`Baseline` p50 242.211/238.649 µs, p95 295.640/293.265 µs, p99 311.075/347.881 µs, offline 17.882/18.059 ms; absolute budgets, все required Engine A/A и same-source regression gates пройдены. Новый accepted source baseline установлен; следующий и только следующий production-этап — 8A по отдельной задаче.

Перенести все native algorithms в independent `test-support/reference`, если это ещё не сделано. Удалить algorithm-specific descriptors/lowering/bytecode/VM/production DSP и `stdlib/native/*.ln` по ADR 0034/0037. Удалить public builtins `sine`, `phasor`, naive `saw`/`square`/`triangle`, `gain`, `mix`, `pan`, `noise`, PolyBLEP pair и оба lowpass filters, сохранив общие phase/phase_step, delay, feedback, math/conversions/select и output mechanics. Для old unqualified calls гарантировать обычный `E2102` на callee; мигрировать valid fixtures per-fixture на explicit imports и обновить changelog как intentional breaking change.

**DoD:** production Kernel не содержит перечисленных algorithm-specific builtins/implementations; test-only oracle не вызывает production algorithm code; все fixtures/examples используют explicit source imports без source prelude/redirect; полный functional/backend/resource/allocation/static/doctest/rustdoc набор зелёный в debug/release; absolute performance и same-source regression gates пройдены на reference host; report содержит commands, suites/totals, absolute timings/p99/environment/remaining target limitations; SPEC/ADR/AGENTS/README/roadmap согласованы, и только теперь следующий production-этап — 8A.

8A не добавляет algorithm-specific native ADSR builtin. Gate/envelope algorithm, transitions и curves размещаются в source instrument/library layer поверх общих primitives; реализация gate/ADSR/PM/events/voices в 7G.2–7G.6 запрещена.

### Этап 8A — Gate и ADSR

**Статус:** **завершён 2026-12-15** по спецификации 0.28.0 и ADR 0041–0044. Общий `Ensure`, source `adsr`, scalar refactor и named static `U64` initial реализованы; functional/backend/resource/performance acceptance и полный DoD зелёные. Следующий production-этап — 8B по отдельной задаче и allowlist.

Реализовать состояния/transitions, время каждого segment, sustain, release, retrigger, прерывание attack/decay/release, zero-length/equal-endpoint segments, nonfinite/invalid parameters и reset по §4.11. Public algorithm находится в `stdlib/envelopes.ln`, использует runtime `Sig` parameters, linear full-time position-based transitions и snapshots. Общий `ensure(Bool): Bool` проходит descriptor/IR/bytecode/verifiers/VM/`FrameKernelIr`/Cranelift без native ADSR operation и имеет exact `CheckFailed` diagnostics во VM/render/realtime/safe/compiled paths. Обе исходные заглушки устранены; `stdlib/envelopes.ln::adsr` использует record feedback и position-based recurrence без algorithm-specific native operation.

**DoD:** одна нота имеет явно вычисленные boundary samples и повторный trigger после release; соблюдаются analytic vectors, fractional/zero/equal boundaries и block partition invariance. Прерывания сохраняют current level и полное время нового segment; validation каждый frame, snapshot, exact code/SourceId/spans/frame, poison/reset и atomic state protection проверены. Source implementation сравнивается с independent analytic state machine. Fresh/shared/two Engines, `None`/`Baseline`, debug stripping, VM/safe/Cranelift, offline/fake-device/CLI, checked resources и zero steady-state allocations проходят полный root/adapter debug/release/static/doctest/rustdoc corpus. Обе заглушки удалены; только после этого следующий production-этап — 8B.

### Этап 8B — Phase modulation

**Статус:** **завершён 2026-12-17** по спецификации 0.30.0 и ADR 0045. Source `pm_sine`, stationary pair, modulator ADSR и explicit delayed feedback реализованы; root debug/release — по **607 tests**, adapter — по **29 tests**, 0 failed/ignored. Order-isolated benchmark имеет **32/32 parity**, **8/8 required supported Engine A/A**, **30/30 common machine-code sizes**; PM и same-source absolute/regression gates пройдены. Следующий production-этап — 8C по отдельной задаче и allowlist.

Реализовать source `pm_sine(frequency: Sig, index: Sig, modulation: Sig): Sig` по §4.10 и ADR 0045 поверх существующих finite checks, `phase`, `wide`, typed arithmetic, `sin64` и `narrow`. Новый algorithm-specific Kernel builtin или dedicated IR/bytecode/backend operation не требуется. Checks-before-`Phase`, exact origins/error priority, полный finite domain, output-before-update и одна final conversion являются обязательными.

**DoD:** работают stationary two-operator PM с постоянными frequency/ratio/index, PM с modulator ADSR и operator feedback через explicit one-sample delayed feedback. Fixture stationary pair вычисляет expected непосредственно по формуле, не вызывая production operator. Zero/nonzero/negative/high index, negative/zero/high frequency, nonfinite каждого input, validation priority, unchanged failed phase, reset и state isolation покрыты independent oracle и production tests. Полный partitions/reset/debug/fresh/shared/two-Engine/`None`/`Baseline`/VM/safe/Cranelift/offline/fake-realtime/CLI/resource/allocation corpus зелёный в root/adapter debug/release без ignored tests. Real `pm_two_operator` benchmark проходит required A/A, absolute realtime/offline и действующие same-source gates; compile/create измеряются отдельно. Обе исходные FM scenarios и feedback работают end-to-end, заглушка устранена; только после этого следующий production-этап — 8C.

### Этап 8C — Typed offline events, scheduler и source sequencer

**Статус:** production 8C.2 завершён 2026-12-19 по спецификации 0.33.0 и ADR 0046–0047. Production 8C.3 завершён по спецификации 0.34.0 и ADR 0046–0048: inline-only reducers, read-only folds, effectful iteration, structured bounded CFG и selected-arm runtime match реализованы на VM/safe/Cranelift без runtime closures или capacity unrolling. Root debug/release по 707 tests и adapter по 37 tests без failed/ignored. Production 8C.4 завершён по спецификации 0.35.0 и ADR 0046–0050/0052: current streams, offline input/output, same-frame emit, IDs/order, policies, rollback, EventReport/Trace и zero-allocation execution реализованы на VM/safe/Cranelift. Root debug/release по 726 tests и adapter по 45 tests без failed/ignored. Production 8C.5 завершён по спецификации 0.36.0 и ADR 0046–0050/0052/0053: `Scheduler<T, N>`, pending/current lifecycle, `schedule`/`cancel`/`reschedule`/`find`/`clear`/`events`, slot reuse, policies, rollback, reset и generated corpus реализованы на VM/safe/Cranelift. Root debug/release по 747 tests и adapter по 51 tests без failed/ignored. Production 8C.6 завершён по спецификации 0.37.0 и ADR 0046–0051/0054: canonical events/notes/automation, source repeat, trigger APIs и общие compile-time/numeric primitives реализованы; root debug/release по **766 tests**, adapter по **57 tests**, serial allocations **20/20**, 0 failed/ignored. Production подэтап **8C.7** завершён по спецификации 0.38.0 и ADR 0055: canonical source patterns/lanes/rests, typed controls, NoteId/reset streams и canonical traces реализованы; root debug/release по **783 tests**, adapter по **63 tests**, serial allocations **21/21**, 0 failed/ignored. Сейчас выполняется **8C.8** integrated hardening, включая ADR 0056 и ADR 0058 review hardening по спецификации 0.39.0; task/allowlist — `docs/development/tasks/stage-08c8-integrated-hardening.md`. Полный 8C.1–8C.8 обязателен перед 8D.

8C расширяет исходный Offline events/sequencer до generic typed events и source algorithms по §4.11. Kernel переносит bounded typed data и execution, но не знает MIDI, notes, parameter names или musical patterns. `Seq<T, N>` и `Store<T, N>` имеют fixed static length и preallocated storage; `Timed<T>` записывается через `at(duration/frame, value)`. Compile-time generics и inline-only reducer arguments полностью мономорфизируются; runtime closures/generics отсутствуют. Records/variants получают checked finite layout и selected-arm runtime match. Read-only folds и effectful `each_*` используют bounded CFG loops.

Current batches, stream directions, same-frame dependencies и explicit effect ordering обязательны. Scheduler реализует `schedule`, `cancel`, `reschedule`, `find`, `clear`; EventId монотонен per Engine, insertion sequence — per store, order — `(at, sequence)`. Reschedule сохраняет ID и получает новый sequence; late reschedule + drop сохраняет original pending. Policies `reject`/`clamp`/`drop` имеют default `reject` и immutable per-queue configuration. Failed frame полностью откатывает event/control state без общего DSP-frame journal. Bounded EventTrace сохраняет committed prefix и не меняет semantics при overflow.

Stdlib реализует generic transforms, NoteEvent с `frequency_hz`/`velocity`, один active NoteId, ParameterBank/LinearTo и source patterns. Named notes являются numeric `Float` constants. `phase_with_reset`, `adsr_with_trigger`, `pm_sine_with_trigger` добавляются без изменения free-running APIs. Source reset использует dedicated scheduler `clear` и note/automation reset controls; Engine reset повторяет fresh Engine после повторной подачи inputs.

**Последовательность и DoD подэтапов:**

1. **8C.1 — semantics/ADR/oracle (завершён):** нормативные source/type/time/order/ID/policy/reset contracts, independent reference и hand-written/generated vectors готовы без production placeholders; 51 новый test и полный root/adapter corpus проходят.
2. **8C.2 — generics и bounded values (завершён):** structured layouts, `Seq`/`Store`/`Timed`, event declarations, checked resources, rollback и exact diagnostics работают; root debug/release по **683 tests**, adapter по **32 tests**, 0 failed/ignored.
3. **8C.3 — bounded CFG (завершён):** read-only folds, effect iteration, inline-only reducers и selected-arm runtime match проходят VM/safe/Cranelift parity; root debug/release по **707 tests**, adapter по **37 tests**, 0 failed/ignored.
4. **8C.4 — current events (завершён):** offline input/output, same-frame emit, IDs/order, policies, rollback, EventReport/Trace и zero allocations работают; root debug/release по **726 tests**, adapter по **45 tests**, 0 failed/ignored.
5. **8C.5 — full scheduler (завершён):** pending/current lifecycle, все operations, slot reuse, clear, policies, rollback, reset и generated corpus зелёные; root debug/release по **747 tests**, adapter по **51 tests**, 0 failed/ignored.
6. **8C.6 — stdlib algorithms (завершён):** generic transforms, notes/automation, trigger APIs, exact ramps и source repeat реализованы на Linen и проходят independent acceptance; root debug/release по **766 tests**, adapter по **57 tests**, serial allocations **20/20**, 0 failed/ignored.
7. **8C.7 — source sequencer (завершён):** canonical `stdlib/sequencers.ln`, empty/nonempty patterns, lanes, rests, one-shot/loop, merge/map/transposition, typed Cancel/Reset/Restart, NoteId/reset controls и canonical traces работают по ADR 0055. Root debug/release по **783 tests**, adapter по **63 tests**, serial allocations **21/21**, 0 failed/ignored; working-tree `pattern_automation` проходит parity и required supported Engine AA/absolute gates. Acceptance report — `docs/development/stages/stage-08c7-source-sequencer.md`.
8. **8C.8 — integrated hardening:** event+PM+ADSR+filters/delay, полный root/adapter debug/release/static corpus, resources/allocations и commit-bound performance gates зелёные.

Каждый подэтап получает отдельные task/stage/ADR updates и не начинается до закрытия предыдущего. MIDI, realtime device event input, voices, stable serialization, tempo maps, runtime closures и full DSP rollback не входят. Только завершение всех восьми DoD разблокирует **8D**. Полный детальный contract: `docs/Linen 8C — события, scheduler и секвенсор — спека.md` и `docs/development/stages/stage-08c-events-scheduler-sequencer.md`.

### Этап 8D — Offline deterministic polyphony

**Статус:** цель 0.1, не реализован. Сохраняет прежний 8C под новым номером.

- Capacity задаётся до audio steady-state.
- Каждый voice получает fresh state.
- Voice allocation/release/stealing детерминированы.
- Voice identity пригодна для последующего voice-scoped probe namespace; фактические probes здесь не реализуются.
- Повторный render после reset эквивалентен первому.
- Число прошедших нот не увеличивает allocated voice state сверх capacity.

MIDI backend не является DoD и переносится после Core 0.1.0 в standalone host adapter.

### Этап 9A — Probe core

**Статус:** цель 0.1, не реализован.

Реализовать pass-through probes, уникальные names/deterministic IDs, typed/channel metadata, voice-scoped capture, full/ring buffers только в diagnostic backend, peak/RMS/nonfinite и first invalid sample по §4.12.

**DoD:** output equivalence с probes off/on и разными orders, partition/reset/event-order tests, неизменный первый diagnostic и отсутствие unbounded allocations/blocking I/O.

### Этап 9B — Analysis и export

**Статус:** цель 0.1, не реализован. Принадлежит analysis/host стороне Core release и не расширяет Kernel или `.ln` DSP semantics.

- Samples/WAV и waveform data export.
- FFT numerical contract и analytic vectors по §4.12.
- Frequency bins и scaling.
- Сравнение двух renders.
- Привязка analysis window к absolute sample range.

UI и spectrogram rendering не обязаны; spectrogram data MAY быть получен host из серии окон.

### Этап 9C — Inspection manifest

**Статус:** цель 0.1, не реализован.

- `inspect` API для существующих tokens/AST/IR/bytecode по мере фактической поддержки.
- Probe descriptors и origins.
- Parameter descriptors, если parameter model реализована; иначе явно post-0.1 без placeholder.
- Graph routes и voice/probe mapping.
- Capabilities/resources.
- Машинночитаемый output только после versioning contract; человекочитаемый inspect не объявляется stable ABI.

### 0.1 RC — Сквозная приёмка

Release candidate обязан содержать минимум два законченных `.ln` FM reference programs:

- **FM-01:** два operators, постоянные ratio/index, gate и carrier output;
- **FM-02:** два operators, modulator и carrier envelopes, offline note sequence;
- **FM-03 MAY:** offline polyphony или feedback, если соответствующий контракт завершён и стабилен.

Для каждого обязательного fixture:

- source program, config/sample rate и event sequence, если есть;
- expected output от independent reference или analytic model;
- block partition, reset/repeated-process и probes off/on equivalence;
- probe summary и spectrum sanity checks;
- source-origin inspection;
- отсутствие скрытого UI/device кода в DSP/Engine;
- сборка из нескольких source modules с explicit stdlib imports;
- optimized/unoptimized equivalence в рамках numeric contract;
- offline host и fake realtime host parity на одинаковых input/config.

Отдельный **RT-01** содержит простую bounded continuous или presequenced program, проходит `check → compile → Engine → fake device` и реально воспроизводится через `linen play` на документированном reference environment. RT-01 не требует MIDI/GUI и не используется для universal voice-count claim.

### Definition of Done Core 0.1.0

Core 0.1.0 готов только когда:

- [ ] 6H завершён полностью.
- [ ] Commit-bound BUF-001/VM-only after-benchmark подтверждён на зафиксированном release tree с окружением, repetitions/median и WAV compatibility; числа из uncommitted 6H working tree не используются как release evidence.
- [ ] Этапы 7A–7G, 8A–8D и 9A–9C имеют собственные stage docs и фактическую приёмку.
- [ ] Modules обеспечивают deterministic multi-file loading, aggregate budgets и cross-file origins; package registry не добавлен попутно.
- [ ] DSP inventory и numeric phase ADR приняты; каждый оставшийся native primitive имеет явное обоснование слоя.
- [ ] Source stdlib реально импортируется reference programs; migrated algorithms прошли dual-implementation acceptance.
- [ ] `ExecutableProgram`/`Engine` разделяют compile/create/render; offline WAV работает через общий execution path.
- [ ] Минимальный `linen play` и один reference device backend работают; fake-device/offline parity и audible RT-01 подтверждены без universal realtime claims.
- [ ] Baseline optimizer имеет differential verification и measured purpose; optimized output соответствует numeric contract.
- [ ] Все production paths реализованы без заглушек и заготовленных красных tests.
- [ ] Старые compatibility fixtures проходят без незадокументированных expected changes.
- [ ] FM-01 и FM-02 воспроизводятся независимо от block partitions и после reset.
- [ ] Probes не меняют output и не скрывают diagnostics.
- [ ] FFT/spectrum проверены independent vectors.
- [ ] Resource budgets и VM/Engine error contract задокументированы и проверены.
- [ ] Полный debug и release verification проходит.
- [ ] Allocation suite стабилен при повторных запусках, включая отдельный realtime callback harness.
- [ ] Benchmarks измерены на конкретном release commit с полной конфигурацией; source/native и offline/realtime результаты не смешаны.
- [ ] README отделяет реализованное от FM Lab/standalone/MIDI/VST/device roadmap.
- [ ] Нет заявления production-grade cross-platform realtime, MIDI/GUI/plugin/device readiness.
- [ ] Нет packages/registry/hot reload/LSP/JIT/обязательного SIMD/AOT, добавленных попутно.
- [ ] `SPEC.md`, `CHANGELOG.md`, ADR index и development docs согласованы.

### После Core 0.1.0 — product-driven tracks

1. **Track A — Explainable FM Lab:** одноголосный offline two-operator Lab → Observe/Explain/Explore → четыре operators только после доказанной пользы двух → reversible Guided macros → algorithm comparison/parameter sweep.
2. **Track B — Standalone:** non-RT control thread, non-blocking control/audio exchange, parameter updates/smoothing, MIDI adapter, расширенная backend matrix, soak tests, measured voice capacity, presets и desktop UX поверх Engine.
3. **Track C — Tooling/performance:** stdlib expansion, rate/fusion/buffer optimizations, hot reload, LSP, SIMD, AOT и JIT по product/profile gates.
4. **Track D — VST3:** отдельный host поверх Engine после stable standalone; общий event/parameter/patch semantics, без audio device backend внутри plugin callback.
5. **Track E — Hardware:** desktop compiler → checked instrument/device artifact → target runtime; development board и измерения предшествуют выбору Linux SoC/MCU и custom PCB.

Post-0.1 gates:

| Возможность | Gate |
| --- | --- |
| Parameter update | Отдельный control contract; значения проверяются и сглаживаются без смены graph; это не hot reload |
| Source hot reload | Компиляция/verification вне audio thread → preallocate/reset нового Engine → bounded crossfade на block boundary → доказанно non-blocking switch → освобождение старого Engine вне callback; compile failure сохраняет прежний Engine |
| State migration | Не обещать в первой версии; phase/envelope/delay migration требует отдельного compatibility contract |
| LSP | Тот же frontend/module loader, cancellation и strict budgets; не отдельный compiler с другой семантикой |
| SIMD | По профилю конкретного kernel; target dispatch и numeric differences фиксируются явно |
| AOT | Исследовать перед device profile: desktop compile → verified target artifact → limited runtime с deterministic/numeric compatibility |
| JIT | Только при доказанной невозможности достичь целей VM/AOT/SIMD; не prerequisite standalone/hardware и не заменяет portable reference |
| Stable bytecode/package registry | Только при реальном distribution consumer; in-memory compilation 0.1 не оправдывает эти formats |

## 10. Производительность и ресурсные бюджеты

Все числовые результаты в README должны быть реально измерены. Ниже — действующие contracts, цели и способ измерения, а не заранее обещанные достижения. Аудит после этапа 6 выявил незакрытую left-deep structural recursion, нестабильный process-wide allocation harness, небуферизованный PCM16 writer, отсутствие общего audio register budget и неявный VM post-error contract. В 6H эти пробелы закрыты по ADR 0021; фактические проверки и ограничения записаны в current-state документации.

### 10.1. Обязательные бюджеты

- VM steady-state: **0 heap allocations** на `render_into` после инициализации.
- Рендер: память не растёт линейно от длительности WAV; используется потоковая запись.
- Audio state: память ограничена графом, размером delay buffers и числом voices.
- Parser: `ParserConfig` ограничивает фактическую structural height выражения (`max_depth = 128`), число AST-узлов (`max_nodes = 10_000`) и tokens во время lexing (`max_tokens = 100_000`, включая EOF). Leaf имеет height `0`; unary/group/block/feedback/call добавляют один уровень к максимальному child height, binary — к `max(left, right)`, а desugared pipeline учитывается как получившийся call. Начиная с 7B constructor добавляет один уровень к максимальному field value, match — к максимуму scrutinee, pattern heights и arm bodies; pattern constructor аналогично добавляет один уровень к nested field patterns. AST хранит checked heights, поэтому left/right-deep chains и nested patterns не вычисляют высоту рекурсивно после parsing. Лимит `N` допускает height `0..=N`; следующий уровень даёт `E1102` с primary на opening/minus token по прежним nested rules, на binary/pipeline operator либо на `match`/constructor opening, создавший превышение. Sema/lowering/evaluation/drop получают ограниченное дерево. Подробности — ADR 0021 и 0023.
- Подсчёт AST-узлов включает каждую `let`/`render`/function/type declaration, каждый `Expr` и каждый source `Pattern`, включая группирующие скобки, blocks и wildcard; корневой `Program`/`Module`, identifiers, parameters, variant/field declarations, match arms и payload длительности отдельными узлами не считаются. Import по-прежнему считается одним node, export modifier — нулём. Лимит `N` допускает `N` таких узлов, следующий даёт `E1103`.
- Function expansion: `CompileConfig.functions` содержит `FunctionLimits { max_call_depth = 128, max_expanded_nodes = 10_000 }`. Активный user call имеет глубину `1`, builtins глубину не увеличивают. Лимит `N` допускает `N` вложенных user calls, следующий даёт `E2106` до дальнейшего recursion.
- Node budget подсчитывает каждый Typed expression visit при конкретизации пользовательского вызова, включая arguments/body, identifiers/groups/blocks и повторные visits в разных вызовах. Обычные expressions вне user call budget не расходуют. Лимит `N` допускает `N` visits, следующий даёт `E2106` до создания следующего expanded узла. Ноль для depth или nodes запрещает пользовательские вызовы, но не меняет программы только с builtins.
- Budget применяется и к конкретизируемым вызовам внутри тел невызванных функций. Обход детерминирован: declarations в исходном порядке, args слева направо, locals затем result. Экспоненциальная композиция отклоняется до неконтролируемого allocation.
- Runtime: sample/frame count и размеры buffers проверяются на overflow до выделения. Каждый delay имеет checked positive static frames, а суммарный `frames × 4` ограничен `RenderConfig`/`VmConfig.max_delay_buffer_bytes` (default 64 MiB) до delay allocation; ноль запрещает delay, превышение — `E4004`, `check` protective budget не применяет.
- 6H.4 source bytes: `CompileConfig.max_source_bytes = 16 * 1024 * 1024`. Library проверяет длину до добавления полного source в `SourceMap`; over-limit outcome содержит только UTF-8-safe prefix и `E1002` по §6.2. CLI читает не более `N + 1` bytes через bounded reader и не использует metadata как единственную проверку. Ровно `N` bytes допустимо; byte `N + 1` отклоняется до полного чтения. Нулевой source budget допускает только empty source. Невалидный UTF-8 в пределах лимита остаётся `E5000`.
- 6H.4 tokens: lexer проверяет budget до каждого `Vec::push`, включая EOF. Ровно `max_tokens` допустимо; следующий token получает `E1104` с его полным span. Нулевой token budget отклоняет EOF. Parser передаёт свой явный config в lexer, standalone `lex` использует default.
- 6H.4 VM memory: `RenderConfig`/`VmConfig.max_vm_memory_bytes = 64 * 1024 * 1024` ограничивает сумму `scalar_register_count × size_of::<f64>()`, `audio_register_count × size_of::<Vec<f32>>()`, `audio_register_count × block_size × size_of::<f32>()` и `state_count × size_of::<Option<NodeState>>()`. Все operations checked и выполняются вместе с `isize::MAX` capacity checks до VM allocations. Exact fit допустим, ноль запрещает VM, превышение возвращает typed `VmCreateError::VmMemoryLimit` и source-free `E4005` с exit `2`. Delay contents сохраняют отдельный `max_delay_buffer_bytes`; budget не означает peak RSS или allocator rounding.
- 6H.4 config consistency: `CompileSession::check` явно использует 48 000 Hz и не применяет protective output/delay/VM memory limits. `compile`, `create_vm` и `render` используют один сохранённый `RenderConfig`, включая sample rate, block size и оба memory budgets. Новых CLI flags нет; `check` остаётся 48 000 Hz, а `run` использует выбранный sample rate.
- Modules 7A: `CompileConfig.modules = ModuleLimits { max_modules = 128, max_depth = 32 }`. Entry входит в module count и имеет depth 0; ровно N modules/edges разрешено, следующий даёт `E1105`/`E1106`. Существующие `max_source_bytes = 16 MiB`, `ParserConfig.max_tokens = 100_000` и `max_nodes = 10_000` являются суммарными budgets всех loaded modules: imports считаются одним AST node, export modifier отдельным node не является. Unreachable supplied files не расходуют budgets. `ParserConfig.max_depth = 128` остаётся per-expression structural limit и не суммируется между modules. Function expansion evaluator общий для typed module graph. Все сложения/remaining-budget вычитания checked; diagnostics и spans определяются §6.2.
- Structured graphs 7B: `CompileConfig.patterns = PatternLimits { max_analysis_steps = 100_000 }`. Каждый visited source/synthesized pattern-matrix cell расходует один шаг до соответствующей работы/allocation. Ровно N шагов разрешено, следующий возвращает `E2306` на полный match. Ноль допускает analysis без cells и отклоняет первый cell. Pattern matrices не материализуют Cartesian product configurations; recursive type references запрещены, а checked AST depth/node limits ограничивают исходные patterns. Analysis выполняется один раз на checked match; concrete arm selection не перезапускает pattern budget.
- Engine 7D: `EngineConfig` sample rate совпадает с executable, block size > 0, delay и non-delay VM budgets проверяются до соответствующих allocations по §5.8.1. Текущие structural verifier/VM покрывают все существующие capabilities. Voice/probe limits и combined future resource usage появляются только вместе с реальными features этапов 8–9; placeholder fields не создаются.
- Realtime 7E: Linen Engine и host-owned callback path не выделяют память в steady-state и выполняют только bounded work; ограничения backend документируются отдельно.
- Typed DSP 7G: после реализации ADR 0030 `max_vm_memory_bytes` дополнительно ограничивает `wide_register_count × (size_of::<Vec<f64>>() + block_size × size_of::<f64>())`, `word_register_count × (size_of::<Vec<u64>>() + block_size × size_of::<u64>())` и `predicate_register_count × (size_of::<Vec<bool>>() + block_size × size_of::<bool>())`. Checked additions/multiplications и создание всех banks выполняются до соответствующих allocations. Typed state входит в существующий `state_count × size_of::<Option<NodeState>>()`; delay contents остаются отдельным budget. Прежние scalar/audio terms не меняются.
- Events 8C: каждый concrete payload/layout, `Seq`/`Store`/`Timed`, current/pending storage, bounded CFG frame, event/control journal и policy/report/trace state подчиняются checked arithmetic и explicit combined resource budget. Fixed logical ABI и live-memory formulas определены §4.11/ADR 0047; first-touch rollback добавляет один worst-case pre-frame event/control snapshot по ADR 0049. `EngineConfig` получает real `max_event_memory_bytes` и `max_event_mutations_per_frame` только при реализации соответствующих подэтапов. Event-specific limit использует `E4013`, combined non-delay VM + event memory сохраняет `E4005`. Host trace имеет отдельную declared capacity и не входит в Engine working memory. Reset, loops, dispatch, policy и rollback не выделяют память в Linen/host-owned steady-state.
- Обычный тестовый набор: детерминированные seed и отсутствие сетевых/внешних зависимостей.

### 10.2. Benchmark methodology

Для каждого benchmark фиксируются:

- commit и diff status;
- toolchain;
- CPU, core count и OS;
- release/bench profile и lockfile identity;
- sample rate;
- block sizes;
- граф и число узлов;
- длительность;
- allocations;
- realtime factor для офлайн-рендера;
- graph и число operators/voices/probes;
- event sequence;
- allocations и peak RSS, если заявляются;
- compile, Engine creation и steady-state render time отдельно;
- VM-only time отдельно от WAV I/O и audio device overhead;
- native/source implementation и optimizer on/off, если сравниваются;
- для realtime — callback duration distribution, deadline, xruns/underruns, device/backend и метод измерения;
- median/MAD и метод повторов, p50/p95/p99 для block stress, а также A/A repeated identical measurement для оценки timing noise.

Сначала измеряется baseline наивной VM. Конкретный performance budget следующего этапа выбирается по baseline. CI на общем shared runner не должен падать из-за небольшого шума времени; строгие performance gates требуют стабильного окружения. Функциональная эквивалентность проверяется отдельно и всегда. Исторические benchmark numbers не выдаются за характеристики нового HEAD без повторного измерения; source/native и offline/realtime результаты не смешиваются.

Для 7G.2+ native/source benchmark сопоставляет одинаковые `OptimizationLevel` (`None` отдельно, `Baseline` отдельно), дополнительно выводит Baseline-vs-None внутри каждой implementation, absolute µs, долю 128-frame block interval и долю 200 ms audio duration. Публикуются typed register/state/resource deltas, graph identity/hash, commit/tree, OS/CPU/core count/toolchain/profile/lock identity. Micro/E2E использует не менее 5 warmup series и 31 measured series с median/MAD; compile, Engine creation, VM-only steady-state и offline end-to-end WAV render разделяются. Timing block `128`, sample rate `48_000`, graph/duration/repetitions и environment записываются в stage report. A/A повторяет идентичный workload; noise выше 5% делает прогон непригодным для hard acceptance на reference host, но не становится flaky functional CI assertion. Optimizer on/off одной implementation сохраняет 7F no-register-growth; native/source typed registers/physical feedback slots могут отличаться только в пределах checked VM budget и с явной публикацией deltas.

Для coarse clocksource, где короткий timed interval сопоставим с наблюдаемым clock quantum, ADR 0043/0044 разрешают заранее зафиксированный scoped batch без изменения 5% gates. В 8A только `gain` и `mix` используют batch 16: block series измеряет 2048 последовательных 128-frame blocks и делит elapsed на 2048, offline series измеряет 16 последовательных 200 ms renders того же graph и делит elapsed на 16. Остальные workloads сохраняют исходные 128 blocks и один 200 ms render, включая `adsr` и `source_dsp_stress_16`. Batch зависит только от заранее названного workload, а не от полученного A/A. Reset выполняется между series вне timed interval; compile/create не включаются. Сохраняются 5 warmup/31 measured series, полный VM/safe/compiled/Engine corpus, offline/WAV path и per-call stress distribution с 256 warmup/4096 measured blocks. Report обязан опубликовать scoped policy, batch каждой timing row, repetitions и clocksource, а same-source A/B выполнять одинаковым harness. Batched `gain`/`mix` offline означает average continuous-stream 200 ms interval без reset между внутренними intervals; historical measurements и незавершённые timeout runs не переписываются.

Universal 5% native/source corresponding-mode gate historical 7G заменён ADR 0037: numeric/diagnostic/state correctness и allocation/resource/reset/partition обязательны всегда; canonical source/deletion дополнительно требуют absolute realtime/offline stress и same-source regression не более 5% против последнего accepted source baseline на том же reference host. Native/source 5% остаётся опубликованной diagnostic target для compiled spike, а не самостоятельным разрешением или запретом deletion. Если accepted baseline отсутствует, первый accepted source result становится baseline. Compile/create публикуются отдельно и не скрываются в callback/VM-only timing.

Pre-8A stress corpus 7G.4+ содержит deterministic `source_dsp_stress_16`: для `i = 0..15`, `f_i = 240 + 17*i`, `seed_i = 42 + 7919*i`, `raw_i = 0.20*saw_polyblep(f_i) + 0.10*square_polyblep(2*f_i) + 0.02*noise(seed_i)`, `filtered_i = one_pole_lowpass(biquad_lowpass(raw_i, 1200 + 31*i, 0.707), 4000)`, output — сумма sixteen independent chains / 16. Это 16 развёрнутых mono DSP chains, не voice engine/FM benchmark; generator/source text фиксируются в benchmark support. Hard corpus дополнительно содержит pan/sine/PolyBLEP/one-pole/RBJ/noise, nested lazy PolyBLEP и record-state error/reset cases.

Для canonical source stress на reference host, 48 kHz/128 frames, steady-state VM/kernel-only: block interval `B = 2666.667 µs`, median block `≤ 666.667 µs`, p99 block `≤ 1333.333 µs`; block stress использует 256 warmup и 4096 measured blocks после стабилизации. Offline 200 ms render того же graph с compile excluded имеет median `≤ 100 ms`. Также обязательны zero new steady-state allocations, checked resources, corpus parity и отсутствие нового >5% same-source regression на любом accepted workload. Synthetic proxy не доказывает FM/polyphony/VST3/device readiness; после 8B/8D real FM/voice corpus повторяет product acceptance. Если correctness/absolute budgets не пройдены, native deletion и 8A остаются заблокированными.

Начиная с 8B backend corpus содержит `pm_two_operator`: `oscillators.pm_sine(480, 1.5, oscillators.sine(960))` при 48 kHz, block 128 и offline 200 ms. Independent oracle использует две `f64` phase recurrences и непосредственную PM formula. Для supported Engine в `None`/`Baseline` обязаны output parity, A/A не более 5%, median block `<= 666.667 µs`, p99 `<= 1333.333 µs`, offline `<= 100 ms`, zero steady-state allocations и отсутствие нового >5% same-source regression на accepted workloads. PM использует batch 1 по ADR 0044 и выполняется после обоих optimizer modes общего pre-8B corpus, чтобы его compile/JIT/render не изменял последовательность accepted workloads; compile/create публикуются отдельно. Финальная приёмка 2026-12-17: **32/32 parity**, **8/8 required supported Engine A/A**, **30/30 common machine-code sizes**; PM supported Engine p50/p99 — **4.749/7.124 µs** (`None`) и **4.749/5.937 µs** (`Baseline`), offline 200 ms — **325.320/325.319 µs**. Same-source stress block/p50/offline изменения — **−11.903%/−4.112%/−9.847%** и **+2.714%/+0.975%/+2.251%** соответственно; absolute и regression gates пройдены. Полный evidence — `docs/development/stages/stage-08b-phase-modulation.md`.

Начиная с 8C benchmark corpus различает `event_idle`, `event_burst`, `scheduler_dense`, `scheduler_mutations`, `event_policies`, `pattern_automation` и `event_audio_stress`. Каждая 8C.x task до запуска фиксирует concrete payload layout, current/pending capacities, events/frame, pending density, mutations/frame, pattern length, trace capacity, graph и duration; одного названия workload недостаточно для acceptance. Сохраняются supported Engine absolute budgets `p50 <= 666.667 µs`, `p99 <= 1333.333 µs`, offline 200 ms `<= 100 ms`, required A/A и same-source regression не более 5%, отдельные compile/JIT/create и zero steady-state allocations. Trace on/off/capacity и partition parity являются functional gates, а не настройками для выбора более быстрого результата. Performance numbers принимаются только на зафиксированном implementation commit.

## 11. Диагностика и наблюдаемость

Наблюдаемость linen — это не серверные метрики, а способность объяснить, что произошло с программой и сигналом.

### Уже на ранних этапах

- стабильные error codes;
- source spans;
- `inspect tokens/ast/ir/bytecode` как цель 9C по мере фактической поддержки, без stable ABI по умолчанию;
- counts узлов, registers и state slots;
- sample index для runtime errors;
- понятный internal invariant message для ошибок компилятора.

### После VM

- опциональные compile-stage timings вне жаркого пути;
- счётчик allocations в специальном test build;
- differential report с первым расхождением;
- block partition и seed в каждом failure report.

### Цель 9A–9C: probes, analysis и inspection

- waveform/spectrum export;
- peak/RMS/nonfinite по каждому probe;
- сравнение двух рендеров;
- локализация узла по source span;
- source/node/probe/operator/parameter routes, voice/sample identity и resource/capability metadata;
- явное различие analytic model, measured data и approximation на explanation слое.

В audio steady-state нет обычного логирования. Любой trace должен быть отдельным diagnostic режимом с заранее выделенными буферами либо выполняться вне audio callback. Diagnostic capture не меняет основной output и первый runtime error; UI не получает необработанный audio-rate поток через blocking channel в callback.

## 12. Риски и способы ограничения

| Риск | Последствие | Решение |
|---|---|---|
| Scope creep | Проект никогда не доходит до работающего звука | Beep первым; жёсткие нецели; один этап за раз |
| Слишком амбициозная типовая система | Компилятор становится сложнее всего остального проекта | Локальный inference, сигнатуры функций, никаких subtyping/общего HM сразу |
| Тесты зависят от AST/IR layout | Любой рефакторинг ломает десятки tests | Контрактные semantic tests; snapshots только для выбранных diagnostics |
| Expected считается production-кодом | Одинаковый bug в expected и actual | Независимые vectors и reference interpreter |
| Состояние обновляется на блок | Результат зависит от block size | Центральный block-partition suite |
| Reset неполный | Повторный рендер отличается | State contract и reset tests для каждого узла |
| Агент дописывает ядро | Человек теряет основную цель проекта | Allowlist файлов, tests-by-default, запрет production fixes без поручения |
| Агент ослабляет тесты | Регрессии скрываются | Запрет ignore/delete/tolerance changes; regression-first workflow |
| Преждевременная оптимизация | Сложность и новые баги до стабильной семантики | Сначала verifier и differential, потом каждый pass |
| Плавающие аудиотесты | Нестабильный CI | Аналитические проверки, abs+rel tolerances, никаких универсальных WAV hashes |
| Скрытый random | Невоспроизводимые failures | Явный seed и RenderConfig |
| Мгновенные циклы | Невозможно упорядочить граф | Только delay/feedback и verifier |
| NaN/Inf распространяются | Тишина, повреждение состояния, сложная локализация | Runtime diagnostic с sample index; позднее probes |
| Ранняя полифония/MIDI | Взрыв сложности событий и voices | Сначала offline gate, секвенсор, затем voices, затем MIDI |
| Избыток crates и абстракций | Больше навигации, чем полезного кода | Один crate; новые модули только с реальной ответственностью |
| Попытка спроектировать всё будущее сразу | Спека раздувается, решения оказываются неверными | Детальные контракты обязательны для текущего этапа; будущее требует ADR |
| Сначала закончить «идеальный язык» | FM product никогда не проверяет архитектуру | FM fixtures в 7–9, RT-01 в 0.1 и FM Lab сразу после 0.1 |
| Расширение 0.1 превращается в несколько releases | Проект надолго теряет показуемый результат | Маленькие vertical slices и fixed scope 7A–9C; production backend/LSP/JIT/registry вне release |
| Только spectrum analyzer | Пользователь видит результат, но не понимает причину | Observe/Explain/Explore как три разных требования |
| Смешение PM и true FM | Непредсказуемый звук и неверные объяснения | Явный PM ADR и формула до production |
| «Всё на Linen» разрушает numeric semantics | Дрейф phase, другой тембр и несовместимые renders | Numeric gate 7C; fused intrinsic допустим; никакого скрытого `f64 → f32` |
| Преждевременная чистка DSP | Потеря совместимости и independent baseline | Inventory + dual implementation + analytic/differential acceptance перед удалением |
| Минималистский Kernel становится случайным набором builtins | Stdlib невозможно стабильно развивать | Классификация по observable contract и выразимости, а не языку реализации |
| Monkey-patching algorithms | Одинаковый source звучит по-разному от порядка imports | Explicit modules/aliases/profiles и artifact metadata |
| GUI определяет язык | Runtime и host становятся неразделимы | Core 0.1 без GUI; descriptors и inspection API вместо UI callbacks |
| Device backend проникает в VM | VST/offline/embedded получают конфликтующую семантику | Единый Engine и отдельные hosts; VST не использует device backend |
| Realtime smoke принят за production readiness | Ложные обещания стабильности и voice count | Ограниченный RT-01, documented environment и soak/xrun/callback measurements |
| Probes меняют DSP | Недостоверная диагностика | Bitwise/equivalence tests и diagnostic-only buffers |
| Polyphony через общий state | Зависимость нот друг от друга | Fresh per-voice state и voice-scoped probes |
| Guided macros скрывают причинность | Пользователь снова не понимает звук | Каждый macro раскрывается в обычные parameter mappings |
| Hardware выбран слишком рано | Численная модель и память не помещаются | Сначала standalone benchmark и AOT/VM comparison, затем dev board/device profile |
| Документация обгоняет код | Ложные ожидания и невозможность проверить status | Явные метки «реализовано / цель 0.1 / после 0.1» |
| Исторические отчёты переписаны | Теряется проверяемость процесса | Только новые corrective/current docs; исторические stage reports не переписывать |

## 13. Правила работы с этим документом

1. Актуальная спека хранится как `SPEC.md` в корне репозитория.
2. Любое изменение наблюдаемого поведения сначала описывается здесь: синтаксис, типы, diagnostics, CLI, WAV, DSP edge cases.
3. Нетривиальное архитектурное решение дополнительно получает ADR: контекст, варианты, решение, последствия, способ тестирования.
4. Агент не меняет спеку без явной задачи на изменение спеки.
5. Если для реализации не хватает контракта, это блокер, а не приглашение выбрать поведение самостоятельно.
6. Будущие этапы не реализуются заранее через пустые traits, generic wrappers и placeholder files.
7. Каждый этап завершается обновлением только реально работающих примеров в README и language docs.
8. Каждый bug получает regression test. Каждый сознательный контрактный break получает changelog entry.
9. Рефакторинг без изменения поведения не требует новой семантики, но должен пройти полный compatibility suite.
10. Любая оптимизация считается изменением с потенциальным влиянием на численное поведение и требует differential-проверки.
11. Спека не должна описывать несуществующие возможности как уже работающие: статус этапа указывается явно.
12. При расхождении упрощённой документации и SPEC.md приоритет у SPEC.md; упрощённую документацию затем исправляют.

### Формат changelog-записи

```text
[Дата] [Версия спеки]
- Изменение:
- Причина:
- Затронутые контракты:
- Совместимость:
- Новые/изменённые тесты:
- Связанный ADR:
```

### Общий release checklist этапа

- [ ] Все задачи этапа реализованы без скрытых заглушек.
- [ ] Добавлены positive, negative и boundary tests.
- [ ] Regression и compatibility suites зелёные.
- [ ] `SourceId`/`SourceSpan` сохранены через все существующие stages; multi-source diagnostics не смешиваются.
- [ ] Нет скрытого I/O, absolute-path identity или зависимости output от hash iteration; repeated-process determinism проверен.
- [ ] Resolved IDs, builtin metadata, origin, capabilities и resources покрыты в объёме существующих стадий.
- [ ] Block-invariance и reset проверены там, где есть аудио/state.
- [ ] Нет новых ignored tests и неоправданного роста tolerances.
- [ ] Verifiers покрывают новые внутренние инварианты.
- [ ] Документация содержит только работающие примеры.
- [ ] Изменения спеки и ADR отражены в changelog.
- [ ] Агентские изменения ограничены разрешёнными файлами и прошли ревью.
- [ ] Modules/source stdlib/Engine/realtime/optimizer добавляются только в назначенных этапах; package/registry/plugin infrastructure не добавлена преждевременно.
- [ ] Probes/UI не меняют output и первый diagnostic там, где соответствующие стадии существуют.
- [ ] Offline/realtime/native/source/optimizer parity проверен в объёме затронутых contracts.
- [ ] Следующий этап не начат внутри текущего diff.

## 14. Ближайший практический порядок действий

1. Сохранить исторические отчёты этапов 0–7F и существующие ADR. Их historical verification results не переписываются как current-HEAD results; post-review corrections оформляются датированными addenda/errata, а фактическая текущая приёмка находится в активных current-state documents.
2. **6H, 7A, 7B, 7C, corrective 7C.1, 7D, post-review pre-7E corrective, 7E, 7F, 7G, corrective 7G.2, 7G.3, 7G.4, 7G.5 и 7G.6 завершены.** Corrective 7G.1 остановлен для аудита и сохранён как historical experiment. После 7G.6 следующим production-этапом была **8A** по отдельной задаче и allowlist. Спецификация 0.24.0 и ADR 0034/0037 завершили native deletion/explicit-import break; clean `e0db04e39a14e97180014dd1177306ac9fd69f8a` прошёл полный corpus и установил новый accepted source baseline после absolute, required A/A и same-source gates. Спецификация 0.20.0 и ADR 0035/0037 зафиксировали удаление `FusedBlock`, независимую приёмку lazy pure regions и absolute/same-source performance policy; спецификация 0.21.0 и ADR 0038 завершили atomic record feedback/source RBJ candidate. Спецификация 0.22.0 и ADR 0036 завершили bufferless `FrameKernelIr`, safe/compiled spike и выбрали Cranelift candidate для supported execution 7G.5; safe candidate отклонён по performance. Спецификация 0.23.0 и ADR 0039 завершили supported executor/adapter, universal legacy lowering и canonical migration; clean `a81a1f5b3b1133d684ad761988645779584f2727` установил первый accepted source baseline после absolute и A/A gates. Canonical migration и native deletion выполняются только последовательными 7G.5–7G.6. Commit-bound 6H after-benchmark и commit-bound 7E timing evidence остаются release-blocking пунктами Core 0.1 RC; прежние working-tree benchmarks и noisy A/A 7G.4 не являются accepted same-source baseline. На момент до 8C события ещё были целью этапа; сейчас events реализованы в 8C.2–8C.7, а voices и probes остаются последующими этапами. Спецификация 0.28.0 и ADR 0041–0044 завершили 8A: общий `Ensure`, source `adsr`, scalar refactor, named static `U64` initial и scoped performance sampling реализованы. Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored. Required Engine A/A, absolute budgets и same-source stress gates пройдены; p50 улучшился на 2.512%/3.980%, offline — на 2.336%/7.064% в `None`/`Baseline`. Полный DoD 8A завершён; после него следующим production-этапом была **8B** по отдельной задаче и allowlist. Спецификация 0.30.0 и ADR 0045 завершили 8B: source `pm_sine`, stationary pair, modulator envelope и explicit feedback реализованы. Root debug/release — по **607 tests**, adapter — по **29 tests**, 0 failed/ignored. Order-isolated benchmark прошёл **32/32 parity**, **8/8 required Engine A/A**, absolute и same-source gates; спецификация 0.31.0 и ADR 0046 расширяют 8C до typed events, bounded `Seq`/`Store`, compile-time generics, bounded CFG folds/each, full scheduler, policies, automation и source sequencer; полный 8C.1–8C.8 обязателен перед 8D. Preparatory 8C.1 завершён по спецификации 0.32.0 и ADR 0047–0051 с 51 independent fixed/generated tests. Production 8C.2 завершён по спецификации 0.33.0 и ADR 0046–0047: compile-time generics, structured layouts, Seq/Store/Timed, event declarations, checked resources, rollback и VM/safe/Cranelift parity реализованы; root debug/release по 683 tests и adapter по 32 tests без failed/ignored. Production 8C.3 завершён по спецификации 0.34.0 и ADR 0046–0048: inline-only reducers, read-only folds, effectful iteration, structured bounded CFG и selected-arm runtime match реализованы на VM/safe/Cranelift без runtime closures или capacity unrolling. Root debug/release по 707 tests и adapter по 37 tests без failed/ignored. Production 8C.4 завершён по спецификации 0.35.0 и ADR 0046–0050/0052: current streams, offline input/output, same-frame emit, IDs/order, policies, rollback, EventReport/Trace и zero-allocation execution реализованы на VM/safe/Cranelift. Root debug/release по 726 tests и adapter по 45 tests без failed/ignored. Production 8C.5 завершён по спецификации 0.36.0 и ADR 0046–0050/0052/0053: `Scheduler<T, N>`, pending/current lifecycle, `schedule`/`cancel`/`reschedule`/`find`/`clear`/`events`, slot reuse, policies, rollback, reset и generated corpus реализованы на VM/safe/Cranelift. Root debug/release по 747 tests и adapter по 51 tests без failed/ignored. Production 8C.6 завершён по спецификации 0.37.0 и ADR 0046–0051/0054: canonical events/notes/automation, source repeat, trigger APIs и общие compile-time/numeric primitives реализованы; root debug/release по **766 tests**, adapter по **57 tests**, serial allocations **20/20**, 0 failed/ignored. Production 8C.7 завершён по спецификации 0.38.0 и ADR 0055: canonical source sequencer, patterns/lanes/rests, typed controls и reset streams реализованы; root debug/release по **783 tests**, adapter по **63 tests**, serial allocations **21/21**, 0 failed/ignored. Working-tree `pattern_automation` проходит required supported Engine gates; integrated commit-bound verdict и следующий production подэтап — **8C.8** по отдельной задаче и allowlist.
3. [`Backend/ownership spike`](docs/development/tasks/pre-7e-backend-ownership-spike.md) завершён с **go**: exact backend/version, компилирующиеся callback bounds, OwnedEngine/drop order, fake-callback parity и allocation evidence зафиксированы. Production 7E и audible RT-01 завершены отдельной задачей; полный отчёт находится в [`stage 7E`](docs/development/stages/stage-07e-minimal-realtime-output.md).
4. После 6H выполнять roadmap строго по gates: **7A → 7B → 7C → 7C.1 → 7D → pre-7E backend/ownership spike → 7E → 7F → 7G → 7G.1 audit → 7G.2 → 7G.3 → 7G.4 → 7G.5 → 7G.6 → 8A → 8B → 8C.1–8C.8 → 8D → 9A → 9B → 9C → 0.1 RC**. Практический циклический bottleneck MAY разделить этап на маленькие independently verified slices, но не отменяет порядковые gates.
5. Modules предшествуют public stdlib layout; numeric ADR — oscillator/PM migration; Engine — device host; baseline optimizer — массовой source migration; offline event oracle — MIDI.
6. Каждый этап получает отдельную задачу, stage document, allowlist и только необходимые detailed ADR. Не создавать stage documents-пустышки 7–9 заранее.
7. В 7D exact Rust API и compatibility `run` зафиксированы ADR 0027: `render` canonical, `run` — полностью совместимый alias, sample rate связан compile/create match check. Reference audio backend, support matrix и callback ownership приняты после pre-7E spike через ADR 0028 и реализованы в 7E; `play` ограничен документированным reference environment.
8. 7C завершил numeric gate и добавил dual pure `gain`/`mix` без native deletion. ADR 0030 теперь разрешает source oscillator/filter algorithms через общий `Sig64` phase/math/state layer без изменения ADR 0024 numeric formulas; ADR 0031 назначает module-per-family migration и U64/random slice. Каждый algorithm проходит dual acceptance; source-first не означает big-bang cleanup, а deletion требует отдельного подтверждения.
9. До 0.1 RC подготовить FM-01/FM-02 и RT-01 с independent oracles, modules/stdlib, optimized/unoptimized, probes off/on и offline/fake-device parity, а также закрыть commit-bound 6H benchmark item.
10. После Core 0.1.0 первым product consumer становится two-operator FM Lab. Standalone, MIDI, VST3 и hardware развиваются поверх того же Engine, а не через параллельные runtime semantics.
11. PM name/signature и numeric/source contract зафиксированы §4.10/ADR 0045. Расширенный 8C зафиксирован §4.11/ADR 0046: compile-time generics, runtime structured payload, bounded values/folds, scheduler/identity/policies, frequency-based notes, trigger APIs и source reset приняты как архитектура; 8C.2–8C.7 реализованы, detailed implementation ADR созданы по подэтапам, а интегральный hardening назначен 8C.8. Voice stealing, stable serialization, FFT backend/API, UI toolkit, MIDI protocol, hot reload migration, VST SDK и hardware остаются открытыми до соответствующих этапов/ADR. Module syntax 7A зафиксирован §4.14/ADR 0022; numeric/phase representation — §5.15/ADR 0024; initial stdlib algorithms и shadowing — §5.13/ADR 0025; canonical stdlib provider и root-relative paths — ADR 0026.

## Changelog спецификации

### 0.39.0 — 2026-12-22

- Изменение: в незакрытом 8C.8 принят review hardening по ADR 0058. Source `EventError.operation` унифицирован как source instruction index на VM/safe/Cranelift; `Diagnostic` для source event-ошибок строится с exact `origin.primary`, без Debug dump `operation` в label и с `E4013` строго как source-free typed error. Verifiers связывают `EventRead` с активным enclosing event loop и его `index`, запрещают перезапись активного loop index register и проверяют `PhaseWithReset` в read-only телах и биекции metadata. `event_memory_bytes` точно пересчитывается из canonical flattened slot layouts дескрипторов и loop frames (accumulator и `next` reducer slots входят в frame bytes); verifiers требуют точного равенства поля пересчитанному итогу, runtime бюджеты используют пересчитанное checked значение, вся арифметика до allocation и `E2308` на byte-size overflow при любом `N`. Loop frame включает accumulator и `next` reducer locals по формуле ADR 0048. Host policy contract уточнён: current capacity проверяется после Late/OutOfOrder Clamp для всех current-bound входов, `current` никогда не превышает `N`, watermark обновляют только итоговые не-dropped inputs, при Clamp→CurrentOverflow Drop в `EventReport` записываются обе применённые политики (и на host, и в independent model); future non-dropped inputs расходуют mutation/report/ID при фактической current insertion. Generic `(T) => U` inference допускает отсрочку лямбды с несвязанными типами параметров после всех не-отложенных аргументов в исходном относительном порядке и вывод `U` из тела без передачи `Parameter(U)` в expected body; `ExpansionEvaluator` раскрывает привязанные inline-лямбды с привязкой parameter `values` и save/restore, поэтому comptime `Float` результат mapper вычисляется статически, а не как `EvalScalar::Runtime`; read-only fold (`ReadOnlyCheck`) проверяет подставленное тело inline-параметра. Мономорфизированный `emit` на Input stream через generic `Events<T, N>` параметр по-прежнему отклоняется в runtime как `EventError::Direction` (`E2309`) с exact `origin.primary` и `inlined_from`, а не verifier-ом. Canonical `automation.apply` и `notes.latch_mono` больше не выполняют `store_set` на неизменяющих Store кадрах (`0` мутаций budget на idle-кадрах). `RealtimeCallback` аддитивно получает read-only `event_trace()`/`event_report()`. Уточнено, что `E4013` является source-free typed error с CLI exit `2`, а не source `Diagnostic` с span/`sample_index`.
- Причина: read-only ревью ветки 8C нашло расхождение primary span/event operation между backend-ами, panic в исполнении после зелёного verifier-а и panic в compile на capacity overflow, обход `max_event_memory_bytes` через поле `event_memory_bytes`, расхождение независимой модели host policies с production, незакрытые differential host политики, противоречие реализации ADR 0054 canonical inference/read-only примерам, пропуск accumulator/locals в loop frame bytes, скрытый `2N + 1` idle mutation budget stdlib и непроверяемость fake-realtime trace/report.
- Затронутые контракты: §4.11, §6.2, §7.12, §9 (8C), §10.1; ADR 0048, 0050–0054, 0058. Compatibility: исходный audio/trace порядок committed успешных операций, scalar/empty `Event` byte values и source signatures stdlib не меняются; намеренные изменения observable ошибок — byte-size overflow сумм теперь `E2308` вместо `E4013`/panic на compile, forged/mismatched `event_memory_bytes` и malformed `EventRead` отклоняются verifiers до execution, host `Clamp`+overflow-followed rules унифицированы с bounded capacity и report counters, idle stdlib кадры не расходуют mutation budget, чистые inline-параметры в fold разрешены, а canonical ADR 0054 inference работает без явного generic list.
- Проверки: фиксируются по фактическому результату на implementation и acceptance commits в `docs/development/stages/stage-08c8-integrated-hardening.md`. Historical acceptance numbers отчётов 8C.1–8C.7 задним числом не переписываются; неверно записанные в umbrella статусе `43` adapter tests для 8C.4 исправляются на фактические `45`.
- Связанные ADR: `0047`–`0056`, `0058`; ближайший подэтап до закрытия приёмки — **8C.8**.

### 0.38.0 — 2026-12-21

- Изменение: для 8C.7 принят concrete canonical API `stdlib/sequencers.ln` по ADR 0055: absolute `schedule_score`, controlled one-shot/loop `play`, `play_notes` с Rest/duration и monotonic NoteId, typed Cancel/Reset/Restart, note/automation reset streams и transpose поверх existing map/merge/repeat. Зафиксированы dedicated scheduler ownership, source ordering reset controls, checked restart/pattern/time arithmetic и playback-clock reset boundaries.
- Причина: §4.11 и ADR 0051 определяли lifecycle, но не задавались implementable source signatures, command ordering, способ передачи musical reset controls и поведение NoteId/overflow на границах.
- Затронутые контракты: §4.11, §5.10, §7.12, §9 (8C), §10; task — `docs/development/tasks/stage-08c7-source-sequencer.md`, ADR — `docs/adr/0055-source-pattern-sequencer-and-reset-controls.md`.
- Совместимость: additive canonical source module; существующие programs, scheduler/events/notes/automation APIs, free-running DSP, execution defaults, dependencies и CLI contracts сохраняются. Новые compiler/runtime builtins и native sequencer не добавляются.
- Проверки: **15** новых root sequencer integration tests, **1** root CLI PCM regression, **1** root allocation regression, **5** adapter tests и **1** compiled allocation regression. Root debug/release по **783/783**, adapter по **63/63**, serial allocations **21/21**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Working-tree `pattern_automation` подтверждает 9600-frame bitwise parity и required supported Engine AA/absolute gates в `None`/`Baseline`; direct compiled Baseline A/A offline 5.085% и safe absolute-budget failures задокументированы как diagnostics, integrated commit-bound verdict остаётся на 8C.8. Acceptance report — `docs/development/stages/stage-08c7-source-sequencer.md`. Последующий audible-fixture corrective заменил two-impulse/simple и full-scale/repetitive outputs на bounded ADSR note sequences; повторный full corpus сохраняет те же **783/783** и **63/63**, новый graph `284bce5ddf26d7df` проходит parity, supported Engine и direct Cranelift A/A/absolute gates, safe absolute diagnostics сохраняются.
- Связанные ADR: `0046`–`0055`; следующий после 8C.7 подэтап — **8C.8** по отдельной задаче и allowlist.

### 0.37.0 — 2026-12-21

- Изменение: для production 8C.6 приняты и реализованы explicit compile-time function parameter annotations `(T) => U`/`(State, Event<T>) => State`, eager structured `select_value`, `wide_u64(U64): Sig64` и `phase_with_reset(Bool, Sig): Sig64` по ADR 0054. Inline bodies подставляются при inlining/мономорфизации; runtime closures не добавляются. Automation сохраняет U64 position/duration и exact target boundary. Materialized transforms сохраняют source occurrences и создают derived output через обычный `emit` с новыми EventId/output sequence.
- Причина: минимальные source probes подтвердили `E2310` для mapper argument пользовательской функции, отсутствие `U64 → Sig64` и невозможность точной resettable phase recurrence существующими source primitives.
- Затронутые контракты: §4.8.7, §4.11, §5.10, §7.12, §9 (8C); task — `docs/development/tasks/stage-08c6-stdlib-algorithms.md`, ADR — `docs/adr/0054-inline-parameters-wide-u64-resettable-phase.md`.
- Совместимость: существующие functions, `wide`, `narrow_u64`, `phase`, free-running DSP и execution defaults сохраняются. Runtime function values, dynamic dispatch, dependencies и CLI changes не добавляются.
- Проверки: **18** новых root integration tests, **1** root allocation regression и **6** adapter tests. Root debug/release по **766/766**, adapter debug/release по **57/57**, 0 failed/ignored; serial allocations **20/20**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Acceptance report — `docs/development/stages/stage-08c6-stdlib-algorithms.md`; повторная существующая allocation нестабильность задокументирована. Commit-bound performance acceptance остаётся на 8C.8.
- Связанные ADR: `0024`, `0030`, `0041`, `0045`–`0051`, `0054`.

### 0.36.0 — 2026-12-21

- Изменение: production 8C.5 реализует `Scheduler<T, N>` и явный constructor, `schedule`/`cancel`/`reschedule`/`find`/`clear`/`events`, pending/current lifecycle, deterministic QueueId/identity/order, slot reuse, policies, rollback/reset и checked resources по ADR 0053. Добавлены typed `MutationResult`/`MutationDisposition` и `Option<Event<T>>`.
- Причина: current events 8C.4 не обеспечивали future registration, due dispatch и отмену/перенос событий, необходимые source sequencer следующих подэтапов.
- Затронутые контракты: §0, §4.11, §5.10, §6.2, §7.12, §9 (8C), §10 и §14; task — `docs/development/tasks/stage-08c5-full-scheduler.md`, ADR — `docs/adr/0053-full-scheduler-execution-and-queue-layout.md`.
- Совместимость: прежние stream QueueId, no-event programs, DSP, CLI defaults и diagnostics сохраняются. Scheduler queues получают IDs после streams в fresh instantiation order; notes/automation, source sequencer и integrated performance acceptance остаются последующими подэтапами.
- Новые/изменённые проверки: 20 fixed/generated scheduler integration tests, 1 root allocation regression и 5 adapter tests плюс 1 compiled allocation regression. Root debug/release по **747/747**, adapter по **51/51**, 0 failed/ignored; serial allocations **19/19**, fmt/Clippy/doctest/rustdoc зелёные. Acceptance report — `docs/development/stages/stage-08c5-full-scheduler.md`.
- Working-tree evidence: Cranelift scheduler mutations block p50/p99 **42.743/52.242 µs**, offline 200 ms **3.285 ms**; direct dense EventState **768.188/821.617 µs**, offline **57.728 ms**. Commit-bound integrated performance verdict остаётся на 8C.8.
- Связанные ADR: `0046`–`0050`, `0052`, `0053`; следующий production подэтап — **8C.6** по отдельной задаче и allowlist.

### 0.35.0 — 2026-12-21

- Изменение: production 8C.4 реализует ordered current-stream descriptors, flattened typed occurrences, same-frame `emit` и compiler-recognized `ScheduleResult`/`ScheduleDisposition`/`EventReason`, event-loop snapshots, additive `EventConfig`/`OfflineEventInput`/`Engine::render_with_events_into`, общий executor event-state contract и точные current/report/trace/checkpoint resource additions по ADR 0052.
- Причина: после 8C.3 declarations и loops существовали только с пустыми batches; для host dispatch и source effects требовались единые physical execution и offline host boundaries без divergent backend semantics или steady-state allocations.
- Затронутые контракты: §0, §4.11, §5.10, §6.2, §7.12, §9 (8C), §10 и §14; task — `docs/development/tasks/stage-08c4-current-events.md`, ADR — `docs/adr/0052-current-event-execution-and-offline-host.md`.
- Совместимость: существующие constructors и `render_into` используют default mutation limit `u64::MAX`, reject policies и disabled trace. Прежние source programs, DSP, CLI и diagnostics сохраняются; scheduler, notes/automation, sequencer и integrated performance acceptance остаются последующими подэтапами.
- Новые/изменённые проверки: 15 fixed/generated current-event integration tests, 3 cursor/report/trace unit tests, 1 root allocation regression и 7 adapter tests плюс 1 compiled allocation regression. Root debug/release по **726/726**, adapter по **45/45**, 0 failed/ignored; serial allocations **18/18**, fmt/Clippy/doctest/rustdoc зелёные. Acceptance report — `docs/development/stages/stage-08c4-current-events.md`; integrated performance acceptance остаётся на 8C.8.
- Связанные ADR: `0046`–`0050`, `0052`.

### 0.34.0 — 2026-12-20

- Изменение: production 8C.3 реализует inline-only reducers, read-only `fold_seq`/`fold_events`, effectful `each_seq`/`each_events`, structured bounded CFG и selected-arm exhaustive runtime match по ADR 0046–0048. `Seq` получает preallocated indexed storage, loop-carried structured accumulators, checked loop-frame resources и recursive VM/safe/Cranelift execution без runtime closures или capacity unrolling. `Option<T>` поддерживает `None`/`Some(T)` runtime patterns.
- Причина: graph-construction-only match и динамический `seq_get` через цепочку selects не обеспечивали исполнение generic reducers и runtime payload с независимым от capacity CFG.
- Затронутые контракты: §0, §4.11, §5.13, §7.12, §9 (8C), §10 и §14; task/stage — `docs/development/tasks/stage-08c3-bounded-cfg.md` и `docs/development/stages/stage-08c3-bounded-cfg.md`.
- Совместимость: прежние source programs, DSP, CLI defaults и diagnostics сохраняются. Новые operations являются additive; host event dispatch, `emit`, scheduler, notes/automation и sequencer остаются последующими 8C.x. Оптимизатор и buffer reuse консервативно сохраняют structured CFG без CSE/folding/reordering, a `None`/`Baseline` сохраняют samples и первую ошибку.
- Новые/изменённые проверки: 22 fixed/generated bounded CFG integration tests, 1 rollback unit test, 1 allocation regression и 5 adapter tests. Root debug/release по **707/707**, adapter по **37/37**, 0 failed/ignored; serial allocations **17/17**, fmt/Clippy/doctest/rustdoc зелёные. Integrated performance acceptance остаётся на 8C.8.
- Связанные ADR: `0046`–`0048`; следующий production подэтап — **8C.4** по отдельной задаче и allowlist.

### 0.33.0 — 2026-12-19

- Изменение: production 8C.2 реализует compile-time generics, structured runtime layouts, `Seq`/`Store`/`Timed`, `Option`, event declarations, checked resources, first-touch Store rollback и exact diagnostics по ADR 0046–0047. `RenderConfig`/`EngineConfig`/`VmConfig` получают `max_event_memory_bytes` с прежним 64 MiB default.
- Причина: прежний мономорфный frontend и erased structured graph construction не поддерживали generic source algorithms и bounded runtime values, необходимые typed event stdlib.
- Затронутые контракты: §0, §4.11, §5.10, §6.2, §9 (8C), §10 и §14; task/stage — `docs/development/tasks/stage-08c2-generics-bounded-values.md` и `docs/development/stages/stage-08c2-generics-bounded-values.md`.
- Совместимость: прежние source programs, DSP, CLI defaults и diagnostics сохраняются. Новые bounded operations являются additive; runtime folds/match, host events, scheduler, notes/automation и sequencer остаются последующими 8C.x. Store checkpoint memory учитывается отдельно от initial+current storage.
- Новые/изменённые проверки: 22 fixed/generated bounded integration tests, 2 rollback unit tests, 1 allocation regression и 3 adapter tests. Root debug/release по **683/683**, adapter по **32/32**, 0 failed/ignored; serial allocations **16/16**, fmt/Clippy/doctest/rustdoc зелёные. Production performance acceptance остаётся на 8C.8.
- Связанные ADR: `0046`–`0047`; следующий production подэтап — **8C.3** по отдельной задаче и allowlist.

### 0.32.0 — 2026-12-18

- Изменение: подэтап 8C.1 детализирует расширенный 8C по ADR 0047–0051. Зафиксированы generic function syntax с contextual `const`, полная мономорфизация, runtime value/payload categories, zero capacities, fixed logical ABI и checked resource formulas, bounded CFG/runtime match, zero-based EventId/sequence, uniform mutation accounting, first-touch rollback, dispatch-staged host input, original-at watermark, typed dispositions, deterministic trace order, explicit-idle mono notes, position automation и trigger/reset boundaries.
- Причина: архитектура 0.31.0 оставляла surface syntax, начальные IDs, due sequence, mutation/error priority, host watermark, trace commit order, rollback storage и note idle/exhaustion неоднозначными; production implementation по таким правилам могла бы разойтись между backends и hosts.
- Затронутые контракты: §4.9, §4.11, §5.10, §6.2, §9 (8C), §10 и §14. Новых diagnostic codes нет; уточнены primary/structured fields будущих `E2307`–`E2311` и `E4007`–`E4013`, NoteId source exhaustion использует `E4001`.
- Совместимость: изменения относятся к будущим additive 8C contracts. `const` contextual и не запрещает прежние identifiers вне generic parameter list. Pre-8C programs, production APIs, DSP, CLI и diagnostics не меняются; production events/generics/scheduler остаются нереализованными.
- Новые/изменённые проверки: independent test-only event/control model, hand-written layout/time/order/ID/policy/rollback/trace/note/ramp/trigger/reset vectors и deterministic generated operation corpus без production calls. Добавлены 51 tests; focused debug/release по 51/51, root full debug/release по 658/658, adapter по 29/29, 0 failed/ignored. Static/doctest/rustdoc и serial allocation suite 15/15 зелёные; production performance acceptance не выполняется.
- Связанные ADR: `0046`–`0051`; task/stage — `docs/development/tasks/stage-08c1-semantics-oracle.md` и `docs/development/stages/stage-08c1-semantics-oracle.md`.

### 0.31.0 — 2026-12-18

- Изменение: исходный короткий 8C расширен до typed offline events, full bounded scheduler, policies, automation и source sequencer по ADR 0046. Зафиксированы compile-time generics и inline-only reducers, runtime nested records/variants, fixed `Seq`/mutable `Store`, `Timed`/duration lowering, bounded CFG folds/each, typed stream directions, Engine EventId/per-store sequence, scheduler `clear`, event/control rollback, bounded trace, frequency-based NoteEvent, один active NoteId, gate+trigger APIs и source reset.
- Причина: note/gate-only roadmap не определял generic payloads, simultaneous batch processing, future scheduling, bounded automation/pattern state, source reset и способ написать generic stdlib на текущем мономорфном языке. Первичное архитектурное ревью выявило противоречия generics/folds/atomicity/retrigger/reschedule-drop; они разрешены до implementation.
- Затронутые контракты: §0, §2.2, §3, §4.9, §4.11, §5.10, §5.13, §6.2, §7.12, §9 (8C), §10 и §14. Добавлены будущие diagnostic codes `E2307`–`E2311` и `E4007`–`E4013`; static `at` duration использует существующий `E2103`. Детальная архитектура — `docs/Linen 8C — события, scheduler и секвенсор — спека.md` 0.2 и `docs/development/stages/stage-08c-events-scheduler-sequencer.md`.
- Совместимость: все event APIs являются будущими additive contracts. Pre-8C programs, DSP, CLI, Engine defaults и diagnostics не меняются этой документационной редакцией. Free-running `phase`/`adsr`/`pm_sine` сохраняются; trigger variants добавляются отдельно. MIDI, realtime device input, voices, stable serialization и full DSP rollback не добавляются.
- Новые/изменённые проверки: специфицированы independent event/scheduler/Store/pattern reference, hand-written traces, generated operations, runtime match/fold/effect corpus, partition/backend/reset/rollback/resource/allocation matrix, trace-capacity invariance и canonical frequency/ramp/retrigger fixtures. Тесты и production implementation в этой редакции не добавляются; acceptance начинается отдельной задачей 8C.1.
- Связанный ADR: `0046`. Следующие detailed ADR создаются только при старте соответствующих 8C.x.

### 0.30.0 — 2026-12-17

- Изменение: детализирован этап 8B и принят ADR 0045. Добавлена будущая public source `stdlib/oscillators.ln::pm_sine(frequency: Sig, index: Sig, modulation: Sig): Sig` с `f64` phase/intermediates, checks-before-phase, полным finite `Sig` domain, exact diagnostics, deterministic reset/retrigger contract, direct-PM aliasing statement и explicit one-sample operator feedback.
- Причина: прежний roadmap оставлял имя/signature, source/fused boundary, diagnostic origins, large values и feedback composition неопределёнными; обычная композиция через `Sig` phasor могла понизить точность или обновить phase до ошибки другого input.
- Затронутые контракты: §4.10, §5.10, §9 (8B), §10.2 и §14. Существующие oscillator formulas, Kernel operations, public Rust APIs, CLI и прежние programs не меняются.
- Совместимость: additive future source API. Unqualified `pm_sine` остаётся `E2102`; qualified call до production implementation также получает `E2102 unknown module member`. Event/voice retrigger и FM-01/FM-02 не реализуются preparatory slice.
- Новые/изменённые проверки: independent `PmSine`/`PmPair` oracle, analytic stationary/envelope/feedback vectors, nonfinite priority/state protection, checks-before-`Phase`, partitions/reset/optimizer/Engine/backend/host/resource/allocation tests и real `pm_two_operator` benchmark workload. Production failures до устранения единственной заглушки являются preparatory evidence, а не accepted stage result.
- Preparatory приёмка 2026-12-17: root **595 passed + 12 expected failed = 607**, adapter **27 passed + 2 expected failed = 29**, 0 ignored. Root включает 591 current pre-8B test и 16 новых tests; все прежние root/adapter tests проходят. Все 14 failures достигают только отсутствующего qualified `pm_sine` с `E2102`; fmt/Clippy/doctest/rustdoc зелёные. Release и performance acceptance не запускались, 8B не завершена.
- Финальная приёмка 2026-12-17: source `pm_sine` реализован, все preparatory failures устранены. Root debug/release — по **607/607**, adapter — по **29/29**, 0 failed/ignored; static/doctest/rustdoc зелёные. Order-isolated benchmark имеет **32/32 parity**, **8/8 required Engine A/A**, **30/30 common code sizes**; PM absolute и same-source gates пройдены. Same-source Baseline block/p50/offline — **+2.714%/+0.975%/+2.251%**. Полный DoD 8B завершён, следующий этап — 8C.
- Связанный ADR: `0045`; сохраняет numeric formulas ADR 0024 и source composition ADR 0030.

### 0.29.0 — 2026-12-15

- Изменение: добавлен canonical `stdlib/constants.ln` с общими exported static `Float`/`U64` constants; canonical stdlib modules используют его через root-relative explicit imports.
- Причина: общие математические и algorithm-specific numeric literals дублировались между source modules.
- Затронутые контракты: §5.14. Точные значения, порядок numeric operations, samples/PCM и diagnostics сохраняются; implicit imports и global mutable state не добавляются.
- Совместимость: additive public source module; существующие algorithm APIs сохраняются.
- Новые/изменённые проверки: public constant values, explicit imports, embedded CLI provider, VM/safe/Cranelift и optimized/unoptimized bitwise parity.

### 0.28.0 — 2026-12-15

- Изменение: принят ADR 0044, заменяющий global scope ADR 0043 до acceptance: batch 16 применяется только к `gain`/`mix`; остальные workloads используют batch 1.
- Причина: global batch устранил HPET-induced A/A, но полный HEAD benchmark превысил 30-минутный timeout на длительных VM/safe offline stress series, для которых clock quantum несуществен.
- Затронутые контракты: §10.2. Warmup/series counts, workload/backend corpus, per-call stress distribution, absolute и 5% A/A/regression gates сохраняются. Batch назначается заранее по имени workload, а не по результату строки.
- Совместимость: изменяется только benchmark methodology; DSP/public API/CLI behavior не меняются. Timeout run не является verdict и не переписывается как завершённый. Baseline и HEAD обязаны использовать одинаковый scoped harness.
- Новые/изменённые проверки: `CONFIG` публикует `short_workloads=gain|mix`, `short_batch=16`, `default_batch=1`, каждая `TIMING` row содержит фактический batch. Complete A/B и итоговый verdict выполняются после этого решения.
- Финальная приёмка 2026-12-15: baseline/HEAD имеют 6/6 required Engine A/A, 28/28 и 30/30 parity соответственно; все общие graph identities и code sizes совпадают. Same-source stress p50 улучшился на 2.512%/3.980%, offline — на 2.336%/7.064% в `None`/`Baseline`; absolute budgets пройдены. Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored; полный DoD 8A завершён, следующий этап — 8B. Результат относится к задокументированному working tree без нового commit.
- Связанный ADR: `0044`; заменяет scope `0043` и дополняет `0037`/`0041`.

### 0.27.0 — 2026-12-15

- Изменение: принят ADR 0043 — performance sampling на coarse clocksource использует заранее зафиксированный `TIMING_BATCH = 16` с нормированием elapsed на число blocks/200 ms intervals.
- Причина: HPET quantization около 1.187 µs создаёт повторяющиеся >5% A/A на коротких `gain`/`mix` даже при отсутствии same-source regression и совпадающем machine code.
- Затронутые контракты: §10.2. Пороги A/A/regression, absolute budgets, graph/execution semantics и per-call stress distribution сохраняются. Reset остаётся вне timed interval; warmup/series counts не уменьшаются.
- Совместимость: изменяются benchmark methodology и обязательные metadata. DSP/source/public API/CLI behavior не меняются. Для same-source принятия baseline и HEAD обязаны использовать одинаковый batched harness; historical timings не переписываются.
- Новые/изменённые проверки: benchmark публикует clocksource, batch size, 2048 blocks и 16 offline intervals на series; требуется повторный A/B с bitwise parity и всеми required supported Engine A/A. Фактический verdict добавляется после измерения, до него performance no-go сохраняется.
- Связанный ADR: `0043`; дополняет `0037` и `0041`.

### 0.26.0 — 2026-12-15

- Изменение: принят ADR 0042 — named `U64` constants допускаются в record feedback initial, если они детерминированно разрешаются в literal или checked `u64(Float)`.
- Причина: `IDLE = u64(0)` имел корректный тип, но syntactic static-initial check отклонял identifier вместо доказанного static значения.
- Затронутые контракты: §4.8.9 и §5.10. Literal/checked initial остаются прежними; runtime expressions по-прежнему отклоняются.
- Совместимость: additive extension ранее invalid named constants. Reset использует фактическое static значение; arbitrary constant folding, runtime initial и host dependencies не добавляются.
- Новые/изменённые тесты: `IDLE` в `stdlib/envelopes.ln`, named literal/checked initial/reset, runtime U64 initial rejection с exact `SourceId`/span, полный root/adapter debug/release и ADSR corpus.
- Приёмка ADR 0042 2026-12-15: `EvalValue::U64` и identifier static evaluation реализованы; `stdlib/envelopes.ln::IDLE` снова используется в record initial. Named literal/checked initial и reset работают, runtime U64 arithmetic initial получает exact `E2100`/`SourceId`/span. Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Performance gate 8A отдельно остаётся no-go.
- Связанный ADR: `0042`; дополняет `0038` и `0041`.

### 0.25.0 — 2026-12-14

- Изменение: детализирован этап 8A и принят ADR 0041. Добавлены public source `stdlib/envelopes.ln::adsr(Bool, Sig, Sig, Sig, Sig): Sig`, общий checked predicate `ensure(Bool): Bool`, linear full-time position-based segments, per-frame validation, snapshots, deterministic retrigger/interruption, zero/equal boundaries, upper duration limit `2^53` frames и exact diagnostics/state/reset/backend contracts.
- Причина: исходная roadmap-формулировка не определяла сигнатуру, кривые, sample order, invalid domains и изменение параметров; incremental rate accumulation мог сдвигать boundary samples.
- Затронутые контракты: §4.8.7, §4.11, §5.10, §6.2, §9 (8A), §14. `E4001` дополнен false checked predicate без нового diagnostic code. Существующие numeric/PCM/optimizer/provider/host contracts сохраняются.
- Совместимость: расширение языка и canonical stdlib; прежние valid programs не меняются. Ранее unknown unqualified `ensure` получит реализацию только в production slice. Native ADSR не добавляется, events/PM/voices/probes не реализуются попутно.
- Новые/изменённые тесты: independent position-based ADSR oracle, one-note/fractional/zero/equal/interruption/retrigger/validation/snapshot vectors, reset/partitions/fresh/shared/two Engines/optimizer/debug/backend/CLI/resource/allocation matrix. Подготовительный slice оставляет ровно две documented заглушки и фиксирует expected failures отдельно; production 8A этой записью не объявляется.
- Подготовительная приёмка 2026-12-14: root debug с `--no-fail-fast` — **558 passed, 13 expected failed, 0 ignored = 571**, adapter — **23 passed, 2 expected failed, 0 ignored = 25**. Все 555 прежних root tests и три independent-oracle tests проходят; failures достигают только двух заглушек. fmt/Clippy/doctest/rustdoc зелёные; release/performance и production acceptance не выполнялись. Report — `docs/development/stages/stage-08a-gate-adsr.md`.
- Приёмка `Ensure` 2026-12-14: реализованы descriptor, IR/bytecode/verifiers/codegen/VM, `CheckFailed` в render/realtime, `FrameKernelIr`, safe interpreter и Cranelift failure mapping. Исправлены allocated `dst`, kernel destination verification и `instruction_output`. Добавлены positive/negative/malformed/lazy/optimizer/backend/realtime/zero-allocation regressions. Root debug/release — по **570 passed + 11 ADSR-only expected failed = 581**, adapter — по **25 passed + 2 ADSR-only expected failed = 27**, 0 ignored; fmt/Clippy/doctest/rustdoc зелёные. Exported `adsr` остаётся следующей работой.
- Реализация `adsr` 2026-12-15: `stdlib/envelopes.ln` использует scalar transitions и один fresh atomic record-feedback group на вызов; обе исходные заглушки устранены. Root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored. One-note/full-cycle/interruption/zero/equal/validation/snapshot/reset/partition/Engine/CLI/realtime/backend и zero-allocation checks зелёные. Scalar refactor сократил graph на 57.9%/54.8% и working bytes на 46.8%/39.4%; root debug/release — по **589 tests**, adapter — по **27 tests**, 0 failed/ignored. Performance gate не пройден: required `gain/none` A/A 8.824% и `mix/baseline` A/A 5.970% (>5%), same-source p50 regression +14.22%/+15.92% (>5%); ADR 0042 реализован: named static `U64` constants допускаются в record feedback initial, runtime initial по-прежнему отклоняется; полный DoD 8A и 8B не разблокированы.
- Связанный ADR: `0041`; дополняет `0009`, `0025`, `0030`, `0037`, `0038`, `0039` и retirement gate `0040`.

### 0.24.0 — 2026-12-13

- Изменение: реализован corrective 7G.6 по ADR 0034/0037. Algorithm-specific descriptors, IR/bytecode/lowering/VM/DSP paths и `stdlib/native/*.ln` удалены; canonical source остаётся единственным production algorithm path.
- Причина: завершить source-first Kernel перед 8A и не сохранять parallel native semantics или hidden redirects.
- Затронутые контракты: §5.13–§5.15, §5.20, §9 (7G.6), §10.2 и §14. Общие numeric/execution/state primitives, Engine/hosts, optimizer и provider conflict rules сохраняются.
- Совместимость: **intentional source break**. Старые unqualified `sine`, `phasor`, naive `saw`/`square`/`triangle`, `gain`, `mix`, `pan`, `noise`, PolyBLEP pair и оба lowpass filters получают обычный `E2102` на callee. Programs обязаны использовать явные canonical imports; source prelude и compiler redirects отсутствуют. Независимые native algorithms существуют только в `test-support/reference`.
- Новые/изменённые тесты: все valid fixtures/generated programs используют explicit imports; 13 удалённых names имеют exact code/SourceId/span assertions; independent native/generated/stress oracles, full root/adapter functional/resource/allocation/backend matrix и source-only performance harness.
- Production-приёмка 2026-12-14: root debug/release — по **555 tests**, adapter debug/release — по **24 tests**, 0 failed/ignored; static/doctest/rustdoc зелёные. Clean commit `e0db04e39a14e97180014dd1177306ac9fd69f8a`: supported Engine p99 311.075/347.881 µs и offline 17.882/18.059 ms в `None`/`Baseline`, все required Engine A/A и absolute budgets пройдены. Same-source median block/offline против `a81a1f5` улучшились на 48.486/48.705% и 49.371/47.676%; новый accepted source baseline установлен. Migration parity 13/13, но 15/26 A/A не образуют accepted VM micro baseline. Следующий этап — только 8A; report — `docs/development/stages/stage-07g6-native-deletion-explicit-import.md`.

### 0.23.0 — 2026-12-13

- Изменение: начат corrective 7G.5; ADR 0039 принят для owned `EngineExecutor`, supported Cranelift adapter, universal legacy lowering и canonical source migration всех 13 inventory algorithms.
- Причина: выбранный в 7G.4 backend должен работать через общие Engine/offline/realtime contracts без циклической зависимости и нарушения Core `forbid(unsafe_code)`, а old builtins обязаны сохранять совместимость до deletion 7G.6.
- Затронутые контракты: §5.20, §9 (7G.5), §10.2 и §14. Core/CLI сохраняют reference default; adapter `Auto` использует Cranelift default только на `x86_64-unknown-linux-gnu` и reference на остальных targets. Explicit `Reference`/`Cranelift` и typed creation errors сохраняются без error-triggered fallback. Legacy oscillators/Pan/noise/filters раскрываются в общие scalar/state operations с source instruction/error mapping и checked atomic state.
- Совместимость: существующие `.ln` programs, public builtins/native mirrors, Core Engine/CLI defaults, diagnostics и WAV не меняются. Public examples/FM building blocks переходят на explicit canonical source imports; source prelude/redirect и deletion не добавляются. Нестабильный Rust API расширяется executor/adapter constructors.
- Новые/изменённые тесты: backend/default/target selection, all-algorithm legacy/canonical VM/safe/compiled parity, exact diagnostics/state atomicity, offline/fake-callback/owned Engine, resources/allocations и commit-bound absolute/same-source benchmarks. Фактические результаты будут добавлены только после выполнения.
- Production-приёмка 2026-12-13: реализованы owned executor, supported adapter и universal legacy lowering; все 13 algorithms canonical source, public examples используют explicit imports. Исправлены source one-pole Nyquist history через record `step(output, next)` и pre-creation realtime mismatch priority. Root debug/release — по **555 tests**, adapter — по **24 tests**, 0 failed/ignored. Clean commit `a81a1f5b3b1133d684ad761988645779584f2727`: supported Engine absolute stress проходит в обоих modes, p99 559.233/560.414 µs, offline 34.861/34.514 ms, aggregate improvement 91.094/91.315%; первый accepted source baseline установлен. Native 5% diagnostic не достигнут, migration VM A/A — 6/26 valid; safe interpreter остаётся experimental. Следующий этап — 7G.6.
- Связанный ADR: `0039`; дополняет `0027`, `0028`, `0036`, `0037` и сохраняет deletion gate `0034`.

### 0.22.0 — 2026-12-13

- Изменение: начат corrective 7G.4; ADR 0036 принят для bufferless typed `FrameKernelIr`, structural/origin/resource verification, safe scalar interpreter и отдельного x86-64 Cranelift spike crate.
- Причина: текущая block VM хранит typed temporaries в per-register block buffers, а отклонённый `FusedBlock` не устранял buffer traffic/dynamic dispatch. До canonical migration требуется общий измеренный execution representation.
- Затронутые контракты: §5.10, §5.20, §9 (7G.4) и §14. Experimental lowering обслуживает общие primitives/source algorithms и явно отклоняет native-only algorithm instructions. Core `forbid(unsafe_code)`, pinned Rust 1.99.1, reference VM и source origins сохраняются; adapter unsafe/executable-memory boundary изолируется отдельным crate.
- Совместимость: `ExecutableProgram`/Engine/CLI, production default, native/source public calls, diagnostics, numeric semantics и optimization modes не меняются. Canonical migration и native deletion остаются 7G.5–7G.6; скрытый fallback запрещён.
- Новые/изменённые тесты: fixed/generated all-width/lazy/state corpus, VM/safe/compiled parity, malformed IR, exact diagnostics, reset/poison/partitions/resources/allocations, Cranelift target/FFI/drop и `source_dsp_stress_16` с absolute/p50/p95/p99/compile/create/A-A measurements. Фактические результаты и backend verdict будут добавлены только после выполнения и post-commit benchmark.
- Production-приёмка 2026-12-13: реализованы bufferless typed SSA/lazy blocks, structural/origin/resource verifier, preallocated safe interpreter и isolated Cranelift 0.138.0 adapter. Исправлены sparse `NodeId` group codegen и compiled failed-field origin. Root debug/release — по **552 tests**, Cranelift — по **14 tests**, 0 failed/ignored. Commit `6f926b0c70602342e3e613e6e1dce4e41da95bdf`: 28/28 workload/mode parity, Cranelift absolute stress pass в `None`/`Baseline`, p99 517.665/587.717 µs, offline 32.001/32.212 ms, aggregate improvement 92.391/91.959%. Safe candidate отклонён (−58.977/−79.502%); native 5% diagnostic target не достигнут, noisy A/A rows и отсутствие accepted same-source baseline зафиксированы. Cranelift выбран candidate для 7G.5; supported Engine integration/canonical migration/deletion не выполнялись.
- Связанный ADR: `0036`.

### 0.21.0 — 2026-12-13

- Изменение: начат corrective 7G.3; ADR 0038 заменяет ADR 0033. Добавлены контракты nonempty flat record State, terminal `step(output, next)` с structured output, static constructor initial, group read/materializing write/effect-only Unit commit и source RBJ candidate с exact operation order.
- Причина: четырёхполевой State-only proposal не различал materialized output и committed next, поэтому не выражал RBJ endpoints без лишнего persistent output state. Требуется общий atomic multi-state mechanism до backend и canonical migration.
- Затронутые контракты: §0, §4.8.9, §5.6–§5.7, §5.10, §5.20, §9 (7G.3), §14 и ADR index. Internal IR получает effect-only `Unit`; source generic type system, runtime ADT и stable bytecode ABI не добавляются.
- Совместимость: scalar feedback, native/source algorithms, public unqualified builtins, CLI/WAV/Engine и прежние diagnostics сохраняются. Record binder и contextual `step` расширяют syntax; `step` не резервируется. Canonical switch и native deletion не выполняются.
- Новые/изменённые тесты: static State/Step diagnostics, generated sizes 1/2/4/resource maximum, malformed group protocols, failed output/narrow/first/middle/last next field, unchanged state/poison/reset, fresh/shared/two Engines, partitions/debug/None/Baseline/resources/allocations, independent RBJ recurrence/endpoints/high-Q/nonfinite/source-native и release benchmark. Фактическая приёмка будет добавлена после выполнения.
- Production-приёмка 2026-12-13: record feedback реализован через Typed AST → IR → typed bytecode → VM; source RBJ и independent oracle проходят impulse/high-Q/endpoints/nonfinite/reset/partition/resource/allocation/CLI repeated-process corpus. Исправлены direct `narrow(feedback(...))` lowering и mixed-validity structured output validation. Debug/release all-targets — по **6 library unit + 11 allocation + 515 остальных integration = 532**, 0 failed/ignored. Benchmark имеет 13/13 parity; RBJ Baseline source/native VM — 71.730/5.649 µs, E2E — 5618.316/490.356 µs. A/A RBJ превысил 5%, accepted baseline не заявлен, native остаётся canonical.
- Связанные ADR: `0038`; заменяет `0033`, дополняет `0008`, `0017`, `0023`, `0030`, `0031` и `0037`.

### 0.20.0 — 2026-12-13

- Изменение: принят и завершён corrective 7G.2, а также roadmap 7G.3–7G.6 перед 8A. ADR 0035 заменяет ADR 0032: lazy pure regions становятся самостоятельным semantic contract, а экспериментальный `FusedBlock` отклонён и удалён из `Baseline`/artifact/verifier/VM/reuse. Typed primitives, source algorithms и typed optimizer сохранены.
- Причина: аудит 7G.1 показал, что nested fusion сохраняет arithmetic/per-node buffer traffic/dynamic dispatch и не решает execution problem; lazy, atomic record state, backend selection, canonical migration и deletion требуют отдельных gates.
- Затронутые контракты: §2.2, §4.8.8–§4.8.9, §5.10, §5.14, §5.17, §5.20, §9 (7G.2–7G.6), §10.2 и §14. ADR 0037 заменяет universal native/source 5% deletion law correctness/resource, absolute realtime/offline и same-source regression gates. 7G.3 обязан сначала исправить record feedback contract раздельными `Step.output`/`Step.next`; 7G.4 отдельно принимает bufferless `FrameKernelIr`/backend ADR.
- Совместимость: numeric widths/order/formulas, source/native algorithms, public unqualified builtins, CLI/WAV/Engine и diagnostics не меняются в 7G.2. Удаляемый fused layout является нестабильным WIP artifact; `lazy_select*` и eager fallback сохраняют samples/PCM/diagnostic contracts. Explicit-import break и native deletion разрешены только в 7G.6 после полного acceptance.
- Новые/изменённые тесты: независимая lazy selected/nested/eager/nonfinite/verifier/origin matrix, semantic replacements fusion-only tests, None/Baseline bitwise/exact parity, полный debug/release/static/allocation suite. Benchmark увеличивает повторы, добавляет absolute units, median/MAD, environment/lock/graph identity, A/A noise и Baseline-vs-None; исторические numbers не переписываются.
- Production-приёмка 2026-12-13: migration suite расширен с 17 до 27 tests; исправлены lazy destination/branch type verification, branch-local initialization и nested origin count. Debug/release all-targets — по **5 library unit + 10 allocation + 496 остальных integration = 511**, 0 failed/ignored; focused/static/doctest/rustdoc/diff checks зелёные. Benchmark выводит absolute timings и 12/12 parity; 10/24 A/A comparisons прошли все 5% diagnostic thresholds, поэтому working-tree run не принят как hard same-source baseline. Historical 7G/7G.1 reports и numbers не изменялись; следующий этап — 7G.3.
- Связанные ADR: `0035`, `0037`; заменяют части `0031`, `0032`, `0034`. ADR `0030` сохранён, `0033` требует отдельного superseding решения в 7G.3, номер `0036` зарезервирован для 7G.4.

### 0.19.0 — 2026-12-12

- Изменение: приняты corrective 7G.1 и ADR 0032–0034. Добавлены lazy pure regions, verified fused blocks, typed CSE/forwarding/reuse, flat record feedback с atomic group commit и source-only explicit-import migration.
- Причина: устранить generalized native/source overhead, безопасно выразить RBJ и удалить algorithm-specific native paths вместо закрепления их в Kernel.
- Затронутые контракты: §4.8.8–§4.8.9, §5.20, §7, §9 (corrective 7G.1), §10 и §14; optimizer/resource contracts расширяются, `None` сохраняет oracle.
- Совместимость: optimized/unoptimized output/PCM и diagnostics сохраняются. После functional/performance acceptance old unqualified DSP builtins сознательно удаляются и получают `E2102`; требуется явный stdlib import. Source prelude и hidden redirects отсутствуют. До acceptance public compatibility не меняется.
- Новые/изменённые тесты: lazy effect proofs/fused layout, typed optimizer, record initial/group/atomicity, RBJ recurrence/failed-frame, explicit imports/removed-name diagnostics, independent test-only baseline, full debug/release/static и paired performance acceptance.
- Остановка для аудита 2026-12-12: lazy pure regions и verified fused blocks реализованы как эксперимент и проходят migration tests, но 5% performance gate не достигнут. Незавершённый record feedback удалён, RBJ и native deletion не реализованы. Полный debug/release/static набор после cleanup проходит **490 integration + 11 allocation = 501**, 0 failed/ignored. Подход и проблемы: `docs/development/stages/stage-07g1-source-execution-and-native-removal.md`.
- Связанные ADR: `0032`, `0033`, `0034`; дополняются `0004`, `0005`, `0008`–`0010`, `0017`, `0023`, `0029`–`0031`.

### 0.18.0 — 2026-12-12

- Изменение: детализирован максимальный 7G и приняты ADR 0030/0031. Добавлены специфицированные `Sig64`, `U64`, `Bool`, exact hex literals, width-specific conversions/math, comparisons/eager select, `phase`/`phase_step`/`sample_rate` и typed `Sig64`/`U64` feedback. Назначены typed register banks/verifier/VM budgets, optimizer classification, module-per-family source/native layout, independent slices и measured canonical/deletion policy.
- Причина: перенести oscillators/pan/filters/SplitMix64 в читаемую `.ln` stdlib без скрытого сужения `f64` phase/filter state, потери failed-frame protection или unsigned stream identity; оставить в Kernel общие primitives вместо algorithm-specific DSP.
- Затронутые контракты: §4.8.7, §5.10, §5.13–§5.15, §5.19, §7, §9 (7G), §10 и §14; ADR 0024 заменён только в части запрета source composition через отдельный phase/state representation. Numeric formulas прежних DSP, `Sig`, output и PM gate 8B сохраняются.
- Совместимость: на dual phase прежние valid programs, builtins, samples/PCM и diagnostics сохраняются. Новые types/operations расширяют syntax/type system; `true`/`false` получают новый predicate meaning, hex literals и typed feedback binder становятся валидными. Physical typed resources native/source могут отличаться и публикуются; optimizer no-growth contract сохраняется. Native deletion, unqualified builtin removal и source prelude не разрешены этой редакцией и требуют отдельной compatibility задачи.
- Новые/изменённые тесты: typed syntax/sema/verifier/VM vectors, independent phase/oscillator/PolyBLEP/pan/filter/SplitMix64 oracles, conversions/nonfinite/multi-state safety, partitions/reset/repeated processes, source/native A-B registry, optimizer/resources/allocations и corresponding-mode release benchmarks. Подготовительный diff может иметь только четырнадцать документированных `todo!` и ожидаемые failures; production acceptance обязан удалить их и пройти полный suite без failures.
- Production-приёмка 2026-12-12: реализованы typed execution и source oscillator/pan/one-pole/SplitMix64 alternatives; добавлены 16 migration integration tests, один real CLI и один allocation test. Все preparatory stubs удалены. Debug/release — **489 integration + 11 allocation = 500**, 0 failed/ignored; focused/general/static/doctest/rustdoc/diff checks успешны. Release benchmark с 21 repetition/median принял `gain` как canonical migrated; остальные algorithms retained native по 5% budget, RBJ deferred по atomic multi-state. Native deletion не выполнялся, следующий этап — 8A.
- Связанные ADR: `0030`, `0031`; дополняются `0003`, `0005`–`0009`, `0013`, `0015`–`0017`, `0019`, `0024`–`0026`, `0029`.

### 0.17.0 — 2026-12-12

- Изменение: детализирован 7F и принят ADR 0029. Добавлены `OptimizationLevel::{None, Baseline}` с `Baseline` по умолчанию, finite scalar folding/compile-time hoisting, pure CSE/compaction, minimal constant-rate scalar forwarding/lift elimination и checked audio-register lifetime reuse. Зафиксированы effects classification, verifier boundaries, benchmark separation и regression budget.
- Причина: уменьшить стоимость композиционного source DSP до 7G без потери eager/stateful/diagnostic semantics.
- Затронутые контракты: §5.6–§5.8, §5.17, §7 и §9 (7F). Нестабильные compile config/IR/bytecode layouts расширяются; VM instruction set, source language, DSP equations и CLI arguments сохраняются.
- Совместимость: прежние valid programs обязаны сохранять sample bits, PCM/WAV bytes, diagnostic code/SourceId/spans/label order и первый runtime error frame. `None` сохраняет прежний unoptimized artifact path. Node/instruction/register/state numeric IDs остаются нестабильными; stable serialized ABI не добавляется.
- Новые/изменённые тесты: explicit transform vectors, purity/fresh-state negative controls, optimized/unoptimized generated corpus, partitions/reset/poison/debug stripping, source-aware nonfinite errors, verifier/resource/allocation checks и release benchmarks. Фактические результаты фиксируются после прогонов.
- Production-приёмка 2026-12-12: реализованы configured folding/hoisting, pure CSE/compaction, constant-rate lift elimination и verified register reuse; `Baseline` используется по умолчанию, `None` сохраняет oracle. Добавлены 14 integration tests, три fixtures и отдельный six-mode benchmark. Debug/release — **467 integration + 9 allocation = 476**, 0 failed/ignored; focused/general/static/doctest/rustdoc/diff checks успешны. На итоговом working-tree benchmark полный Baseline улучшил VM-only median на 33.2%/21.9% и end-to-end на 30.3%/12.1% для stdlib/DSP graphs при bitwise samples/WAV и нулевых новых steady-state allocations. Этап 7F завершён, следующий — 7G.
- Связанные ADR: `0029`; дополняются `0004`, `0005`, `0007`, `0009`, `0019`, `0021`, `0027`.

### 0.16.0 — 2026-12-12

- Изменение: детализирован 7E и принят ADR 0028. Выбраны pinned CPAL 0.18.2/Ctrl+C 3.5.4, Arc-backed `OwnedEngine`, общий bounded realtime callback, exact f32/rate/channel negotiation, continuous `linen play` до Ctrl+C, fail-stop diagnostics, xrun/fatal error policies, cleanup/report и external callback benchmark. Добавлен source-free `E4006`.
- Причина: устранить доказанный `E0521` borrowing ownership gap до CPAL `Send + 'static` callback и зафиксировать наблюдаемый realtime host contract до production implementation.
- Затронутые контракты: §5.3–§5.8.2, §6.1–§6.2, §7, §9 (7E), §10 и §14; нестабильные execution/host Rust APIs и CLI help расширяются. Source language, DSP equations, bytecode instructions, borrowing offline Engine, WAV/PCM и прежние CLI commands сохраняются.
- Совместимость: прежние `.ln` programs, diagnostics, samples, WAV и `check`/`render`/`run` behavior не меняются. Добавляются `play`, owned execution и новый diagnostic code; re-sampling/channel conversion и stable bytecode ABI не добавляются.
- Новые/изменённые тесты: компилирующийся CPAL ownership/drop harness, OwnedEngine independent/reset/config, fake-device/offline fixed/variable/empty/partial/oversized parity, runtime/host error/xrun/lifecycle, callback allocations, CLI options/Ctrl+C и real RT-01/benchmark. Фактические результаты фиксируются после прогонов.
- Production-приёмка 2026-12-12: spike дал go после исходного `E0521` и положительного OwnedEngine/CPAL harness. Реализованы OwnedEngine, общий callback, exact negotiation, continuous `play` до Ctrl+C, source-aware `E4001`, host `E4006`, xrun/fatal reporting и cleanup. Добавлены 9 realtime + 4 CLI integration tests и 1 allocation test. Debug/release — **453 integration + 9 allocation = 462**, 0 failed/ignored; focused/general/static/doctest/rustdoc/diff checks успешны. Пользователь подтвердил audible RT-01; external release benchmark содержит 1094 measured callbacks, median 5.935 µs, p99 20.180 µs и 0 xruns/underruns на документированном reference environment. Timing относится к uncommitted working tree и не является commit-bound release evidence. Этап 7E завершён, следующий — 7F.
- Связанные ADR: `0028`; дополняются `0020`, `0021`, `0027`.

### 0.15.1 — 2026-12-12

- Изменение: post-review pre-7E corrective уточняет evaluation частично известных nested matches и приоритет module count/depth budgets перед provider read. Добавлена отдельная backend/ownership spike-задача перед production 7E. Commit-bound 6H benchmark явно оставлен в Core 0.1 release checklist.
- Причина: устранить ложный `E2107` из доказанно недостижимой arm, не выполнять provider I/O для over-budget dependency и различить завершённую 6H implementation и открытое release evidence.
- Затронутые контракты: §4.6, §6.2, §9 (7E и Core 0.1 DoD), §14. Pattern-matrix analysis, IR/bytecode/VM instruction set, DSP и WAV numeric semantics не меняются. Backend и ownership решение заранее не принимаются.
- Совместимость: прежние valid programs и WAV сохраняются. Ложный argument-dependent `E2107` в недостижимой partially-known arm исчезает; новая over-budget dependency получает `E1105`/`E1106` до provider read вместо competing `E2201`/provider error. Reachable argument-dependent errors и ordinary missing/provider diagnostics сохраняются.
- Новые/изменённые тесты: nested partial-known PCM/state/diagnostics, deeper constructors, binding/wildcard и reachable-error controls; provider count/depth exact/over, missing/I/O priority, repeated/diamond/cycle/entry controls. Итоговые debug/release totals и allocation modes фиксируются после фактических прогонов в [`pre-7E corrective report`](docs/development/stages/stage-pre-7e-corrective.md).
- Связанные ADR: уточняются существующие `0022`, `0023`, `0027`; новый backend/ownership ADR является результатом отдельного spike, а не этого corrective.

### 0.15.0 — 2026-12-11

- Изменение: детализирован этап 7D и принят ADR 0027. Добавлены opaque `ExecutableProgram`, borrowing preallocated `Engine`, `EngineConfig`, explicit `render_offline` и executable compile facade. Sample rate фиксируется при compilation и проверяется при `create_engine`; block size и memory budgets принадлежат конкретному Engine. `linen render` становится canonical offline command, а `run` сохраняется как полностью совместимый alias без warning.
- Причина: отделить validated executable и preallocated execution от WAV/CLI hosts до realtime 7E, не смешивая sample-rate-dependent lowering с Engine creation и не ломая существующие low-level tests/CLI.
- Затронутые контракты: §5.1/§5.3/§5.4/§5.8.1, §6.1/§6.4/§6.5, §7/§9 (7D), §10.1 и §14. Source language, DSP equations, VM poison/error semantics, diagnostics codes/spans и PCM16 conversion сохраняются.
- Совместимость: прежние `.ln` programs, WAV bytes и `run` flags/stdout/stderr/exit codes сохраняются. Help/usage text расширяется командой `render`. Нестабильный Rust facade расширяется; `CompiledProgram`/direct VM остаются низкоуровневым test API. Sample-rate mismatch является новой typed config error; re-lowering/resampling и serialized stable ABI не добавляются.
- Новые/изменённые тесты: executable single/module/provider compile, config/resource rejection, independent Engines, mono/stereo partitions/reset/poison, source-aware offline diagnostics, reference/WAV parity, real CLI `render`/`run`/`check` и separate compile/create/render allocation measurements.
- Production-приёмка 2026-12-11: реализованы opaque executable, borrowing preallocated Engine, checked config/resources, single/module/provider compile, explicit offline host и CLI `render`/`run`. Independent PCM reference, exact diagnostics, generated partitions/reset, atomic output и separate compile/create/render allocation measurements прошли. Финальный corpus — **431 integration + 8 allocation tests (439 total)** в debug и release, 0 failed/ignored; fmt/clippy/doctest/rustdoc/diff checks успешны. Placeholders и ignored tests отсутствуют. Этап 7D завершён, следующий — 7E.
- Связанные ADR: `0027`; дополняются `0005`, `0014`, `0020`, `0021`.

### 0.14.0 — 2026-12-11

- Изменение: добавлен corrective 7C.1 и принят ADR 0026. Quoted `stdlib/**` становится root-relative из entry и nested modules; CLI получает embedded canonical `stdlib/mixing.ln` и reserved stdlib namespace. Differing local file/directory/symlink конфликтует с embedded namespace через source-free `E2204` и CLI exit `2`; unknown path сохраняет `E2201`.
- Причина: устранить обязательное копирование canonical stdlib в каждый entry root и зависимость доступности стандартной библиотеки от importer/physical entry directory без filesystem discovery и implicit imports.
- Затронутые контракты: §0, §4.14, §5.10/§5.13/§5.16, §6.2, §9 (7C.1) и §14; нестабильные module provider и CLI behavior расширяются. DSP, native/source algorithms, shadowing, IR/bytecode/VM и WAV numeric semantics не меняются.
- Совместимость: non-stdlib imports, in-memory supplied-source model и прежние valid programs вне CLI `stdlib/**` сохраняют behavior. CLI programs с differing local `stdlib/**` теперь получают `E2204` вместо загрузки local source; byte-identical canonical regular files остаются допустимыми, local override устранён. Entry files без local stdlib, ранее получавшие `E2201`, теперь используют canonical embedded source.
- Новые/изменённые тесты: nested root-relative resolution, arbitrary physical roots, direct fixture CLI с точным analytic PCM, repeated processes/block sizes, identical/differing local file, directory/symlink conflict и unknown stdlib diagnostics. Добавлены три module и три CLI regressions; diagnostics census содержит 44 кода.
- Production-приёмка 2026-12-11: реализованы root-relative stdlib, embedded canonical CLI provider и `E2204`. Исходный direct fixture создаёт 480 000 frames с точным independent PCM; identical canonical files допустимы, differing/local unknown conflicts и atomic output preservation проверены. Финальный corpus — **416 integration + 7 allocation tests (423 total)**, debug и release: 0 failed/ignored. Focused/general/compatibility/differential/properties/allocation, fmt/clippy/doctest/rustdoc и diff checks успешны. Corrective 7C.1 завершён, следующий — 7D.
- Связанные ADR: `0026`; дополняются `0022`, `0025` в сохранённых Kernel/numeric/shadowing решениях.

### 0.13.0 — 2026-12-11

- Изменение: завершён этап 7C; приняты ADR 0024 с `f64` phase/fused oscillator-PM и `core-portable` profile, ADR 0025 с полным DSP inventory, Kernel/stdlib/host boundaries и `stdlib/mixing.ln` с dual `gain`/`mix`. Builtin descriptors становятся shadowable prelude: пользовательская function допустима и имеет приоритет после declaration, тогда как ранние calls и собственное тело видят builtin. Определены explicit import/Core versioning/alternatives/backend-profile policy и primitive responsibilities для 8A–9A.
- Причина: зафиксировать numeric/state compatibility до oscillator/PM migration, начать реальную source stdlib без временных имён и сохранить native baseline до measured 7G acceptance.
- Затронутые контракты: §0, §4.5/§4.14, §5.10/§5.13–§5.15, §6.2, §7, §9 (7C/7G) и §14; нестабильная sema resolution расширяется. `Sig`, phase/audio numeric formats, IR/bytecode/VM/DSP formulas, WAV и CLI не меняются.
- Совместимость: все прежние valid programs сохраняют resolution, diagnostics, samples и PCM. Ранее invalid function declarations с именем любого builtin становятся валидными; последующие unqualified calls разрешаются к пользовательской function, а qualified source calls используют ordinary exports. Duplicate пользовательских declarations сохраняют `E2000`; value/type rules и recursion restrictions не меняются. Native builtins не удаляются, canonical switch отложен в 7G.
- Новые/изменённые тесты: full descriptor census/shadowing, independent `gain`/`mix` analytic и exact native/source/NodeOp/resource vectors, явные signed/zero `gain` vectors, balance boundaries, stateful argument sharing/fresh state, explicit import/prelude, source permutations, nonfinite first error для `gain` и `mix`, partitions/reset/debug stripping, allocation и real CLI/WAV/repeated processes с точным PCM по независимой phase recurrence. Добавлены 12 stdlib tests, один real CLI и один allocation test; прежние same-name negative fixtures переведены в documented positive compatibility vectors.
- Production-приёмка 2026-12-11: реализованы source-order shadowing и реальный `stdlib/mixing.ln` с сохранёнными native builtins. Финальный corpus — **410 integration + 7 allocation tests (417 total)**, debug и release: 0 failed/ignored. Focused/general/compatibility/differential/properties/allocation, fmt/clippy/doctest/rustdoc и diff checks успешны. Timing benchmarks не заявляются; graph/resource identity и measured zero-allocation stdlib scenario подтверждены. Этап 7C завершён, следующий — 7D.
- Связанные ADR: `0024`, `0025`; дополняются `0003`, `0006`–`0009`, `0013`–`0017`, `0019`, `0022`.

### 0.12.0 — 2026-12-10

- Изменение: начат этап 7B; иллюстративный §4.6 заменён точным контрактом nominal records/variants, named type annotations, exact-field constructors/patterns, PascalCase constructors, module `export type`, exhaustive graph-construction `match`, selected-only lowering и erased structured values. Добавлены TypeId/VariantId/FieldId, ordered eager leaf roots, `PatternLimits`, ADR 0023 и `E2300`–`E2306`.
- Причина: устранить открытые grammar/typing/visibility/pattern/evaluation/resource вопросы перед ручной production-реализацией и подготовить независимые contract tests без runtime ADT, generics или преждевременной PM semantics.
- Затронутые контракты: §0, §4.3/§4.6, §5.5–§5.8/§5.18, §6.2, §7, §9 (7B), §10.1 и §14; нестабильные Rust AST/Typed AST/SymbolStorage/config/lowering representations расширяются. IR NodeOp, bytecode instruction set, VM и WAV numeric semantics не меняются.
- Совместимость: прежние валидные programs, SourceIds/spans, samples, WAV и CLI flags сохраняются. Ранее зарезервированные `type`/`match` получают grammar; одиночный `|` становится token и вне новой grammar получает parser `E1100` вместо прежнего lexer `E1000`. Record-like `record.field` и новые constructor forms меняют только ранее невалидные inputs; `a.b.c` остаётся запрещённым. Старые diagnostic codes не переиспользуются. Временные заглушки и ожидаемые failures не являются работающим 7B или завершением этапа.
- Новые/изменённые тесты: structured tokens/AST/spans/depth/nodes, nominal IDs/storage/exports/private signatures, constructor/field shape, nested exhaustive/unreachable matrices, selected-only roots/state/errors, generic function concretization, source-order determinism, pattern zero/exact/over budgets, analytic Stack/Parallel audio, partitions/reset/debug stripping, real CLI и compatibility. Фактические counts и ожидаемые failures фиксируются после запусков.
- Подготовительная приёмка 2026-12-10: добавлены representations/storage/config/lexing, 29 structured integration tests, один real CLI test, шесть fixtures и independent Stack/Parallel reference. Оставлены ровно десять разрешённых заглушек; `unimplemented!()` и ignored tests отсутствуют. Aggregate — **378 integration + 5 allocation = 383: 357 passed, 26 expected failed, 0 ignored**. Все 353 прежних tests проходят. Structured failures достигают только четырёх ранних parser/sema stubs; остальные шесть пока недостижимы. Compile/static/doctest/rustdoc/diff checks успешны. Production 7B и полный DoD не выполнены.
- Production-приёмка 2026-12-11: реализованы parser, nominal sema, bounded nested pattern analysis, structured evaluator и erased `GraphValue` lowering. Все десять заглушек удалены. После review-исправлений structured suite — 44 passed, real structured CLI работает. Финальный corpus — **395 integration + 6 allocation tests (401 total)**, debug и release: 0 failed/ignored. Общий static/doctest/rustdoc/diff набор проходит. Этап 7B завершён, следующий — 7C.
- Связанные ADR: `0023`; дополняются `0004`, `0007`, `0012`, `0019`, `0021`, `0022`, остальные решения сохраняются.

### 0.11.0 — 2026-12-04

- Изменение: начат этап 7A; детализированы namespace-only `use "path.ln" as alias`, `export let`, qualified values/calls/pipeline, importer-relative canonical paths, entry/library structural rules, private-by-default visibility, builtin-only prelude и first-use module instantiation. Добавлены deterministic DFS/semantic order, supplied-source/CLI host boundary, aggregate source/token/AST/module-count/module-depth budgets и ADR 0022. Добавлены `E1003`, `E1105`, `E1106`, `E2200`–`E2203`.
- Причина: устранить открытые syntax/path/prelude/evaluation/loading вопросы перед ручной реализацией parser/loader/sema/lowering и подготовить независимые contract tests без package manager или premature stdlib layout.
- Затронутые контракты: §0, §4.3/§4.14, §5.1–§5.8/§5.16, §6.1–§6.2, §7, §9 (7A), §10.1 и §14; нестабильные Rust AST/Typed AST/config/module representations расширяются. Существующий CompiledProgram/IR/bytecode/VM/WAV numeric contract сохраняется.
- Совместимость: прежние валидные однофайловые programs, SourceIds/spans, diagnostic codes/order, samples, WAV и CLI flags не меняются. Ранее reserved `use`/`export`/`as` получают grammar только на новом module path; `.` и quoted module path tokens меняют ошибки лишь ранее невалидных inputs. Duplicate module aliases используют существующий `E2000`, unknown names/functions — `E2001`/`E2102`. Подготовительные заглушки и ожидаемые красные tests не являются работающим 7A.
- Новые/изменённые тесты: syntax/spans/malformed forms, canonical paths/source-set duplicates, missing/cycles/visibility/diamond/unused imports, first-use/sharing/fresh state, cross-file origins, supplied permutations, aggregate zero/exact/over budgets, analytic two-library audio, partitions/reset/debug stripping и compatibility. Фактические counts и ожидаемые failures фиксируются после запусков.
- Подготовительная приёмка 2026-12-04: добавлены 23 integration tests и три fixture files; ровно четыре разрешённые заглушки, `unimplemented!()` и ignored tests отсутствуют. Module suite — 6 passed, 17 expected failed только на parser/loader stubs. Aggregate — 339 integration + 5 allocation tests: 322 integration + 5 allocation passed (327 total), 17 expected failed, 0 ignored. Все 316 прежних integration + 5 allocation tests проходят. Compile/static/doctest/rustdoc/diff checks успешны. Production parser/loader/sema/lowering, real CLI и полный DoD 7A не выполнены.
- Production-приёмка 2026-12-10: реализованы module parser, deterministic provider-based loader, cross-module sema, first-use lowering и CLI filesystem provider. Все четыре заглушки удалены. Добавлены aggregate/origin/evaluation/visibility regressions и четыре real CLI tests; исправлен учёт direct-call AST nodes с regression fixture. Финальный corpus — **348 integration + 5 allocation tests (353 total)**, debug и release: 0 failed/ignored. Общий static/doctest/rustdoc набор и real CLI check/run/WAV/atomic/repeated-process scenarios проходят. Полный DoD выполнен, следующий этап — 7B.
- Связанные ADR: `0022`; дополняются `0007`, `0012`, `0019`, `0021`, остальные решения сохраняются.

### 0.10.0 — 2026-12-04

- Изменение: детализирован corrective 6H. Structural depth теперь измеряет фактическую высоту AST, включая left/right-deep binary и desugared pipeline; выбран `E1102` сверх 128 уровней. Добавлены source/token/non-delay VM budgets, poisoned VM/reset contract, thread-isolated allocation measurement и buffered PCM16/flush requirements. Принят ADR 0021.
- Причина: устранить неоднозначности stack/resource safety, post-error state и verification перед production-реализацией 6H, не перенося их в 7A.
- Затронутые контракты: §5.7–5.8, §6.2, §9 (6H), §10.1; нестабильные Rust AST/config/VM representations расширяются. `CompileConfig.max_source_bytes = 16 MiB`, `ParserConfig.max_tokens = 100_000`, `RenderConfig`/`VmConfig.max_vm_memory_bytes = 64 MiB`; добавлены `E1002`, `E1104`, `E4005`.
- Совместимость: сознательный break — expressions structural height больше 128 отклоняются `E1102`, хотя ранее left-deep chains могли проходить parser до исчерпания node budget. Programs в пределах лимита сохраняют syntax, diagnostics и audio. Runtime VM error теперь требует `reset()` перед retry; pre-dispatch validation errors не отравляют VM. WAV bytes, PCM quantization, frame indices, CLI flags и обычный fresh-VM renderer не меняются.
- Новые/изменённые тесты: debug/release subprocess chains/drop, source/token/audio zero/exact/over budgets и overflow, repeated default/serial/isolated allocations, buffered write/flush/atomic/WAV bytes, VM poison/retry/reset и config consistency.
- Production-приёмка 2026-12-04: 316 integration + 5 allocation tests (321 total) проходят в debug и release, 0 failed/ignored; doctest/rustdoc/clippy/fmt/diff checks успешны. Allocation modes прошли 35/35 запусков. WAV hash совпал с baseline, BUF-001 и VM-only медианы задокументированы в stage document. Release-only const/static descriptor identity дефект исправлен без изменения теста. Platform CI и полноценный fuzzing не добавлялись и остаются отдельными SHOULD-задачами.
- Связанные ADR: `0021`; дополняются `0005`, `0007`, `0008`, `0011`, `0012`, `0017`, направление `0018`–`0020` не меняется.

### 0.9.0 — 2026-12-04

- Изменение: зафиксирован продуктовый поворот к универсальному проверяемому и объяснимому Linen Core с Explainable FM как первым product scenario. Добавлены corrective 6H, minimal modules, Kernel/source stdlib/external boundaries, numeric phase gate, `ExecutableProgram`/`Engine`, minimal realtime RT-01, baseline optimizer, dual source DSP migration, PM/events/voices, probes/analysis/inspection и post-0.1 product tracks. Roadmap перестроен как 6H → 7A–7G → 8A–8D → 9A–9C. Приняты direction-level ADR 0018–0020.
- Причина: дать сильному compiler/DSP baseline конкретный product forcing function, проверить execution/host и source-library архитектуру на воспроизводимых FM programs и устранить противоречия прежнего roadmap, в котором modules/stdlib/optimizer/realtime были отложены без product gates.
- Затронутые контракты: §0–§5, §6.1/§6.5, §7, §9–§14 и ADR index; действующие syntax/DSP/diagnostic details этапов 0–6 сохранены. Прежний этап 7 стал 7B, прежние 8B/8C стали 8C/8D, MIDI перенесён после 0.1, прежний этап 9 разделён на 9A–9C. Minimal modules/source stdlib/Engine/minimal realtime/base optimizer включены в 0.1.
- Совместимость: документационная миграция не меняет production behavior, текущие `.ln` programs, CLI `check`/`run`, diagnostics, WAV/PCM или numeric semantics. Новый implementation break отсутствует. Будущие изменения `run`, native builtins, module/PM syntax и numeric representation требуют собственных этапов и compatibility записей.
- Новые/изменённые тесты: production tests в документационной миграции не изменяются. Для последующих этапов заданы module ordering, native/source, optimizer, offline/fake-device, FM-01/FM-02, RT-01, probes off/on и release verification matrices; существующий общий набор обязателен для проверки миграции.
- Связанные ADR: `0018`, `0019`, `0020`; сохраняются `0001`–`0009`, `0011`–`0017`.

### 0.8.0 — 2026-11-25

- Изменение: начат этап 6; добавлены `one_pole_lowpass`, RBJ `biquad_lowpass`, static-seconds `delay` и связанный `feedback` с обязательной односемпловой задержкой. Зафиксированы exact DSP equations/endpoints, checked delay conversion/budget, paired feedback read/write и fail-fast state protection. Добавлены ADR 0008/0017, stage/task documents, `E2108`, `E4004` и `RuntimeCapability::Delay`.
- Причина: устранить roadmap-неоднозначности в filter equations, parameter boundaries, delay units/memory, feedback semantics, runtime state errors и verifier invariants до ручной production-реализации.
- Затронутые контракты: §0, §4.8–§4.9, §5.5–§5.8, §5.10, §6.2–§6.5, §7.3–§7.6, §9 (этап 6), §10–§14; нестабильные Rust AST/Typed AST/IR/bytecode/VM/DSP/config representations расширяются.
- Совместимость: прежние samples, WAV/PCM, CLI, block partitions и diagnostic codes/spans сохраняются. Сознательный break: пользовательские function declarations `one_pole_lowpass`, `biquad_lowpass` и `delay` отклоняются `E2000` как builtin replacements; value bindings остаются разрешёнными. Ранее reserved `feedback` получает новую grammar. `E4001` расширяется на защищённые stage-6 transitions без изменения прежних cases. Duration literals вне render не добавляются.
- Новые/изменённые тесты: analytic impulse/step/filter boundary vectors, delay conversion/ring/budget, feedback recurrence/scopes/pairing, nonfinite unchanged-state, independent reference/differential/properties, partitions/reset/debug/allocation/compatibility.
- Подготовительная приёмка 2026-12-02: добавлены 30 integration tests, один allocation test и шесть fixtures; ровно девять разрешённых заглушек, `unimplemented!()` и ignored tests отсутствуют. Aggregate — 284 integration + 3 allocation tests: 265 integration + 2 allocation passed, 20 ожидаемых failed только на заглушках, 0 ignored. Все 254 прежних integration + 2 allocation tests проходят. Compile/static/doctest/rustdoc/diff checks успешны. Production algorithms, real CLI и полный DoD этапа 6 не выполнены; этап не завершён.
- Production-приёмка 2026-12-04: реализованы все filters/delay/feedback paths и удалены девять заглушек. После review исправлены порядок checked `f32` validation feedback initial и individual/total delay-size overflow в bytecode verifier; добавлены regression и CLI/WAV/long/debug/allocation coverage. Финальный corpus — 297 integration + 3 allocation tests, 300 passed, 0 failed, 0 ignored. Общий набор и реальные CLI check/run/WAV/atomic/repeated-process сценарии проходят. Полный DoD выполнен, этап 6 завершён.
- Связанные ADR: `0008`, `0017`; сохраняются `0001`–`0007`, `0009`, `0011`–`0016`.

### 0.7.0 — 2026-11-22

- Изменение: начат корректирующий подэтап 5D; добавлены отдельные `saw_polyblep`/`square_polyblep`, точный 2-point PolyBLEP transition, explicit zero/above-Nyquist naive branches, independent numeric/spectral acceptance и граница между низкоуровневыми builtins и будущей stdlib. Добавлены ADR 0016 и stage/task documents.
- Причина: уменьшить aliasing без скрытой замены naive waveforms, преждевременного algorithm selector или разрастания ядра композициями будущей стандартной библиотеки.
- Затронутые контракты: §0, §4.8.4, §5.5–§5.7, §5.10, §7.3–§7.5, §9 (5D), §13–§14; нестабильные Rust BuiltinId/IR/bytecode/VM/DSP representations расширяются двумя ops.
- Совместимость: все существующие naive samples, Stereo/noise/WAV/CLI, diagnostic codes и frame indices сохраняются. Сознательный break: пользовательские function declarations `saw_polyblep`/`square_polyblep` теперь отклоняются `E2000` как замена builtin; value bindings остаются разрешёнными. Новых diagnostic codes нет. Modules/imports/stdlib и другие AA algorithms не реализуются. Подготовительные заглушки и ожидаемые красные tests не являются завершением 5D.
- Новые/изменённые тесты: fixed PolyBLEP vectors, correction/frequency boundaries, nonfinite diagnostics, reference/differential/properties, partitions/reset/state/origins/verifier corruption, direct-DFT alias reduction, allocation/compatibility.
- Подготовительная приёмка 2026-11-22: добавлены 15 tests и три fixtures; ровно три разрешённые заглушки, `unimplemented!()` и ignored tests отсутствуют. Все 239 прежних integration tests и прежний allocation scenario проходят. Aggregate — 253 integration + 2 allocation tests: 244 passed, 11 ожидаемых failed только на заглушках, 0 ignored. Compile/static/doctest/rustdoc/diff checks успешны. Production lowering/DSP, real CLI и полный DoD 5D не выполнены; подэтап не завершён.
- Production-приёмка 2026-11-24: lowering и оба DSP transition реализованы по ADR 0016, все три заглушки удалены. Добавлен shifted-phase rounding regression; финальный corpus — 254 integration + 2 allocation tests, 256 passed, 0 failed, 0 ignored. Общий набор, spectral/generated/allocation checks и реальные CLI check/run/WAV/atomic/repeated-process сценарии проходят. Полный DoD выполнен, подэтап 5D завершён; этап 6 не начинался.
- Связанный ADR: `0016`; сохраняются `0001`–`0007`, `0009`, `0011`–`0015`.

### 0.6.0 — 2026-11-21

- Изменение: начат этап 5 и детализированы `phasor`, naive rising `saw`/`square`/`triangle`, `gain`/linear `mix`, явный `Stereo`, `stereo`, equal-power `pan`, interleaved mono/stereo VM/WAV output и `noise(seed)` со SplitMix64/`RandomStreamId`. Добавлены `E2107`, `Multichannel`, явный `OutputLayout`, ADR 0013/0014/0015 и stage/task documents.
- Причина: устранить roadmap-неоднозначности в сигнатурах, waveform formulas, phase/reset/errors, channel units/layout, seed validation и stable random identity до ручной production-реализации.
- Затронутые контракты: §0, §4.8.1–§4.8.3, §5.5–§5.8, §6.2–§6.5, §7, §9 (этап 5), §10–§14; нестабильные Rust type/IR/bytecode/VM/WAV representations расширяются.
- Совместимость: прежний syntax/types без `Stereo`, diagnostic codes/spans/frame indices, mono CLI, PCM16 conversion и mono WAV bytes не меняются. Сознательный break: пользовательские функции с именами новых builtins, включая stage-4 `mix`, теперь отклоняются `E2000` и требуют переименования; repository fixture переведён на `mix_signals` без изменения audio expected. `E2107` не переиспользует существующий код. Naive oscillators не заменяются anti-aliased алгоритмом. Подготовительные временные заглушки и ожидаемые красные tests не являются работающим этапом или завершением.
- Новые/изменённые тесты: analytic waveform/gain/mix vectors, Stereo typing/layout/pan, VM frame partitions/reset/channel errors, manual stereo WAV bytes, seed boundaries/per-call diagnostics, fixed SplitMix64 vectors, reference/differential/properties/verifier corruption/allocation/compatibility. Фактические counts фиксируются после запусков.
- Подготовительная приёмка 2026-11-22: добавлены 28 integration tests и девять fixtures; 16 новых tests проходят, 12 ожидаемо достигают восьми разрешённых заглушек. Все 208 прежних tests и allocation harness проходят. Aggregate 236 integration + 1 allocation test: 225 passed, 12 expected failed, 0 ignored. Compile/static checks, manual stereo VM/WAV и zero-allocation scenarios успешны; production-алгоритмы и real stage-5 CLI не проверены, этап не завершён.
- Production-приёмка 2026-11-22: все восемь заглушек удалены, реализация 5A/5B/5C и полный DoD завершены. Review-исправления согласовали вычисление compile-time noise seed между lowering/verifier и исключили повреждение каналов при stereo register aliasing. Финальный corpus — 239 integration tests + 1 allocation test, 0 failed, 0 ignored; общий набор, generated differential/properties, real CLI mono/stereo/noise, cross-process determinism и atomic runtime-error сценарии проходят. Anti-aliasing и этап 6 не начинались.
- Связанные ADR: `0013`, `0014`, `0015`; сохраняются `0001`–`0007`, `0009`, `0011`, `0012`.

### 0.5.0 — 2026-11-21

- Изменение: начат этап 4 и детализированы function/block syntax, parser desugaring pipeline, lexical `FunctionId`/`BindingId`, захват ранних top-level values, one-time eager args/locals, per-call Float checking, fresh state, extended evaluation roots, `CallOrigin`/`inlined_from`, definition-primary call-chain diagnostics и `FunctionLimits`. Добавлены `E2106`, ADR 0007 и stage/task documents.
- Причина: устранить неоднозначности перед ручной реализацией parser/type checker/lowering, сохранить sharing/eager runtime errors и не допустить экспоненциального неограниченного graph growth при inlining.
- Затронутые контракты: §0, §3–§4.5, §5.5–§5.8, §6.2, §7, §9 (этап 4), §10–§14; нестабильные Rust AST/Typed AST/SymbolStorage/NodeOrigin representations расширяются.
- Совместимость: прежний Beep syntax/types, diagnostic codes/spans/sample indices, CLI, WAV/PCM16 и graphs без функций не меняются. Новый `E2106` не переиспользует существующий код. До production-реализации временные заглушки и красные tests не являются работающим языком или завершением этапа.
- Новые/изменённые тесты: syntax/spans/limits, scope/shadowing/IDs, direct/pipeline calls, per-call typing/Float diagnostics, sharing/fresh state/eager roots, nested origins/verifier corruption, expansion boundaries, independent reference, differential/properties/reset/block partitions/compatibility. Фактические counts фиксируются после запусков.
- Production-приёмка 2026-11-21: parser/sema/lowering реализованы, все заглушки удалены. Финальный corpus — 208 integration tests, 0 failed, 0 ignored; общий набор, allocation checks на stage-3/4 graphs и реальные CLI check/run/atomic-error сценарии проходят. Исправления test expected для inserted lift и block-sized VM helper не меняют языковой контракт.
- Связанный ADR: `0007`; сохраняются `0001`–`0006`, `0009`, `0011`, `0012`.

### 0.4.0 — 2026-11-20

- Изменение: начат этап 3 и детализированы canonical typed DAG, evaluation roots для всех top-level bindings, sharing/NodeOrigin, IR verification, capability/resource models, typed register bytecode, state/output protocol, optional debug origins, block VM execution/reset/errors и migration renderer. Добавлены ADR 0004 и 0005, stage/task documents.
- Причина: устранить неоднозначности перед ручной реализацией IR/bytecode/VM и подготовить независимые contract/differential/property tests. Явно сохранено текущее вычисление unused bindings и их runtime errors.
- Затронутые контракты: §0, §5.6–§5.8, §7.4–§7.6, §9 (этап 3), §10–§14; internal Rust compile outcome различает source diagnostics и verifier invariants.
- Совместимость: синтаксис, типы, существующие diagnostic codes/spans/sample indices, CLI flags/exit codes, PCM16 WAV и вычисление всех top-level bindings не меняются. Internal Rust API расширяется IR/bytecode/VM representations без stable ABI или persistence. До ручной реализации временные заглушки и красные tests не являются завершением этапа.
- Новые/изменённые тесты: IR/bytecode verifier corruption, explicit lowering/codegen layout, VM scalar/audio/state/reset, block partitions, debug stripping, unused roots, differential fixed-seed corpus, properties и compatibility. Точные фактические counts и результаты фиксируются в stage/task documents после запуска.
- Review-исправления 2026-11-21: sample-major dispatch и structured `NonFiniteOutput` сохраняют первый diagnostic при любых block partitions; structural verifier и VM creation исключают count-driven capacity panic; `SetOutput` получает отдельный полный out value origin. Добавлены точные runtime-order/size/origin regressions. Это восстановление уже заявленной совместимости, а не syntax/diagnostic contract break.
- Связанные ADR: `0004`, `0005`; сохраняются `0001`, `0002`, `0003`, `0006`, `0009`, `0011`, `0012`.

### 0.3.0 — 2026-11-16

- Изменение: начат этап 2 и детализированы Typed AST/lift, плоские `BindingId`/`BuiltinId`, граница naive interpreter, `sine` state/reset, semantic fail-fast order и primary spans, structured `sample_index`, `run`/config/atomic output, duration/sample/RIFF overflow и protective render limit. Добавлены `E2105` для invalid compile-time/runtime-bound Float и `E4003` для превышения `max_output_seconds`. `FunctionId` и nested-scope tests перенесены в этап 4 вместе с реальным синтаксисом.
- Причина: устранить неоднозначности перед ручной реализацией resolver/type checker/interpreter/DSP/WAV и независимых contract tests.
- Затронутые контракты: §0, §3–§4.4, §4.8, §5.1, §5.5, §5.8, §6.1–§6.5, §7.3, §9 (этапы 2 и 4), §14; новые ADR 0003, 0006 и 0009.
- Совместимость: уже реализованные syntax/source/diagnostic codes и spans не меняются. После production-реализации `check` намеренно начнёт отклонять программы с отложенной семантикой этапа 2; это следующий запланированный этап, а не скрытое ослабление parser. Перенос FunctionId/nested scopes не ломает production, поскольку эти возможности ещё не реализованы. Новые diagnostic codes не переиспользуют существующие.
- Новые/изменённые тесты: добавлены Typed AST/IDs/lifts, semantic spans/order, Float/duration boundaries, analytic sine/reset/nonfinite cases, independent reference, manual WAV bytes, CLI config/atomicity/determinism. Всего 116 integration tests компилируются; 77 passed, 39 ожидаемых failed до production-реализации, 0 ignored. Это результат подготовительной задачи, а не зелёная приёмка этапа.
- Связанные ADR: `0003`, `0006`, `0009`; сохраняются ограничения `0001`, `0002`, `0011`, `0012`.

### 0.2.1 — 2026-11-16

- Изменение: этап 1A реализован и отмечен завершённым. После ревью явно зафиксирована map-local область `SourceId`: независимые `SourceMap` могут выдавать равные индексы, ID действителен только в исходной карте или её идентичной копии, а unknown ID означает отсутствующий в карте индекс. Передача foreign same-index ID находится вне контракта API; глобальный provenance и mutable ID generator не добавляются.
- Причина: синхронизировать фактический статус этапа и устранить неоднозначность требования обнаруживать чужие IDs без нарушения детерминизма и запрета глобального mutable state.
- Затронутые контракты: §0, §3, §5.2, §5.8, §6.2, §6.5, §7.3, §9 (этап 1A), §14; Rust docs `source`, `api` и `diagnostic`.
- Совместимость: поведение `.ln`-программ, diagnostic codes, byte offsets, CLI и determinism не меняются. Нестабильный Rust API получает явное ownership-ограничение: AST/diagnostics разрешаются через карту той же session/outcome или её идентичную копию. Уточнение не добавляет гарантию обнаружения cross-map misuse с совпадающим индексом.
- Новые/изменённые тесты: сохранены 69 integration tests и существующие boundary cases с отсутствующими индексами. Foreign same-index IDs не используются как negative cases; поведение production-кода и число tests не менялись.
- Связанный ADR: `0012` с уточнением области `SourceId`.

### 0.2.0 — 2026-11-16

- Изменение: добавлены Source identity (`SourceId`, `SourceFile`, `SourceMap`, `SourceSpan`), явный `CompileSession`, resolved IDs, builtin descriptors, `NodeOrigin`, deterministic compilation, capability/resource contracts и границы будущих source/package/instrument/device artifacts. Зарезервированы `export`, `package`, `from`, `as`. Добавлен обязательный корректирующий этап 1A перед этапом 2; требования для Typed AST, IR и functions распределены по этапам 2–5.
- Причина: подготовить раннюю архитектуру к многофайловым projects и экосистеме без преждевременной реализации module loader, manifest, registry, plugins или stable bytecode ABI.
- Затронутые контракты: §0, §2–§7, §8–§9, §12–§14; особенно лексический контракт §4.3, architecture §5, diagnostics §6.2, test strategy §7 и план §9.
- Совместимость: миграция внутреннего Rust API `Span` → `SourceSpan` разрешена его нестабильным статусом. После реализации 1A четыре новых reserved words нельзя использовать как identifiers — это сознательный contract break. Текущие fixtures не содержат таких declarations; остальные Beep programs, diagnostic codes, fail-fast order, byte offsets и будущий WAV contract не меняются. Текущий production-код ещё не мигрирован и не объявляется соответствующим 0.2.0.
- Новые/изменённые тесты: предусмотрены SourceMap/SourceSpan boundaries, duplicate logical names, source-aware lexer/parser/renderer, repeated-process determinism, logical path CLI, keyword/compatibility vectors, resolved IDs/descriptors, NodeOrigin и capability/resource coverage. Это требования к реализации, а не отчёт о уже добавленных tests.
- Связанный ADR: `0012`; актуализированы ссылки `0001`, `0002`, `0011`.

### 0.1.1 — 2026-11-11

- Изменение: уточнены границы `check` этапа 1, malformed numeric literals, переполнение `f64`, вычисление line/column, primary spans и fail-fast порядок diagnostics; добавлены parser limits и коды `E1102`/`E1103`.
- Причина: устранить неоднозначности перед реализацией lexer/parser и независимых тестов.
- Затронутые контракты: §4.3, §5.10, §6.1–6.2, §9 (этап 1), §10.1.
- Совместимость: реализованных языковых программ и прежнего `check` на этапе 0 не было; слома существующих контрактов нет.
- Новые/изменённые тесты: lexer token/span vectors, parser AST/diagnostics/limits/property corpus, Unicode/CRLF locations и CLI `check`.
- Связанный ADR: `0011`.

### 0.1 — 2026-11-11

- Первичная версия.
- Зафиксированы видение, Beep, целевой функциональный язык и реактивная модель.
- Выбраны Rust, наивный interpreter как старт, типизированный DAG и регистровая блочная VM.
- Определены CLI, diagnostics, WAV и числовые контракты.
- Добавлены тестовая архитектура, differential/property/fuzz-подходы и compatibility policy.
- Зафиксировано разделение: человек пишет ядро, агенты — тесты и разрешённый бойлерплейт.
- Добавлен поэтапный план от каркаса до probes и исследовательских backends.
