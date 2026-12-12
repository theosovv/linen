# linen — подготовка к модульной и пакетной экосистеме

> Дополнение к `SPEC.md`. Документ описывает source libraries, instruments, presets, packages, capabilities/resources и device artifacts, а также архитектурные свойства, которые нужно сохранить при их появлении.
> Minimal modules и начальная source stdlib входят в Core 0.1.0 после 6H/7A; package manager, registry и device distribution остаются post-0.1. Это **не задание реализовывать их без отдельного этапа и allowlist**.
> Продуктовая концепция Explainable FM находится в `docs/explainable-fm.md` и не заменяется этим документом.

- Версия: 0.9
- Дата: 2026-12-12
- Статус: архитектурные ограничения и дорожная карта; решения интегрированы в `SPEC.md` 0.18.0, direction ADR 0018–0020, detailed module ADR 0022 и numeric/stdlib/execution/realtime/optimizer/typed-migration ADR 0024–0031
- Основной документ: `SPEC.md`
- Текущая реализация: этапы 0–6, corrective 6H, 7A, 7B, 7C, corrective 7C.1, 7D, post-review pre-7E corrective, 7E, 7F и 7G завершены; root-relative `stdlib/**`, embedded canonical CLI provider, opaque `ExecutableProgram`, borrowing/Arc-owned preallocated Engines, offline `render`, reference CPAL `play`, default baseline optimizer и typed source alternatives реализованы. `gain` принят canonical, остальные candidates retained native по measured budget, RBJ deferred по atomic multi-state. Следующий production-этап — 8A по собственной задаче и allowlist
- Основной принцип разработки: человек пишет ядро; агенты — тесты, fixtures, генераторы и явно разрешённый бойлерплейт

## 0. Главный вывод

Для экосистемы нужно закладывать не registry, CLI пакетного менеджера или сложные абстракции, а проверяемые границы и дешёвые инварианты:

1. Компилятор различает источники через `SourceId`, включая будущий module graph.
2. Parser, resolver, type checker, lowering и VM не обращаются к файловой системе самостоятельно.
3. Имена и символы не сводятся к строкам и глобальному namespace.
4. Узлы IR сохраняют происхождение: исходный файл, функцию и source span.
5. Builtins имеют структурированные метаданные, а Kernel/source stdlib/native/host classifications принимаются по observable contracts.
6. Компиляция детерминирована и не зависит от сети, системного времени, случайного состояния, directory order и абсолютных путей.
7. Возможности программы и её ресурсные требования можно определить статически или ограничить доказуемым верхним пределом.
8. Source libraries, instruments, presets, in-memory executable programs и versioned device artifacts являются разными сущностями.
9. Байткод не считается стабильным ABI раньше времени, но любой сохраняемый формат имеет явную версию.
10. `ExecutableProgram` и preallocated `Engine` отделяют compilation/execution от offline, realtime, VST3 и embedded hosts.
11. Explanation metadata связывает source/graph/probes/parameters, но UI и explanation engine не определяют DSP semantics.
12. Source-first migration выполняется через inventory, numeric gate, dual implementation и measured acceptance, а не big-bang deletion.

Если эти свойства сохранятся, source stdlib и последующую экосистему можно будет добавить постепенно без полного переписывания языка и без параллельной DSP semantics для разных продуктов.

## 1. Видение экосистемы

Вокруг linen могут появиться разные виды переиспользуемых результатов:

```text
Linen Core + ExecutableProgram/Engine
            │
            ├── Source stdlib и independent source libraries
            │     envelopes, filters, oscillators, FM operators/algorithms,
            │     sequencing helpers, musical patterns, mixing utilities
            │
            ├── Instruments
            │     synths, drum machines, effects, generative machines
            │
            ├── Presets
            │     parameter values without new DSP code
            │
            ├── Desktop products
            │     Explainable FM Lab, standalone, VST3/CLAP plugins
            │
            └── Embedded products
                  verified device artifacts и target runtime
```

Экосистема должна позволять:

- публиковать функцию или набор функций как библиотеку;
- использовать библиотеку без копирования исходника;
- собрать законченный инструмент с параметрами и пресетами;
- воспроизвести старую сборку через lockfile;
- проверить, какие возможности языка нужны пакету;
- отклонить пакет, не поддерживаемый конкретным устройством;
- исполнять один и тот же инструмент на desktop и embedded target с эквивалентной семантикой;
- диагностировать ошибку внутри зависимости с нормальным исходным span;
- обновлять компилятор без незаметного изменения старых патчей.

### 1.1. Что является ценностью экосистемы

Не количество пакетов само по себе, а:

- качественные небольшие DSP-компоненты;
- понятные музыкальные абстракции;
- работающие инструменты;
- переносимость;
- воспроизводимость;
- доверие к пакетам;
- отсутствие скрытых зависимостей от конкретной ОС;
- source-to-sample объяснимость и одинаковая patch semantics между hosts.

### 1.2. Главное ограничение

**Пакетный менеджер не должен становиться вторым языком или второй операционной системой.**

Не нужны:

- install scripts;
- arbitrary shell commands;
- native dynamic libraries в обычных пакетах;
- сетевые запросы во время DSP graph construction;
- скрытая кодогенерация со side effects;
- автоматический запуск кода при установке;
- неограниченный доступ библиотеки к host API.

Основной формат экосистемы — **декларативные данные и исходный код linen**.

## 2. Разделение артефактов

Следующие понятия нельзя смешивать.

| Артефакт | Содержимое | Где исполняется/используется |
|---|---|---|
| Source library | Функции, типы, константы, документация | Компилируется вместе с программой |
| `ExecutableProgram` | Opaque validated code, resources, capabilities и inspection metadata | Создаёт preallocated `Engine`; не требует persistence |
| Project | Локальные модули, зависимости, main/instrument | Desktop compiler |
| Instrument | Entry point, параметры, presets, resource/capability metadata | Desktop instrument или plugin |
| Preset | Значения параметров и ссылка на совместимый instrument | Без изменения графа |
| Device package | Проверенный bytecode, VM version, capabilities, resource usage | Embedded VM |
| Native host extension | OS-specific машинный код | Только отдельный privileged формат, не обычный пакет |

`Engine` не является распространяемым package: это preallocated execution instance конкретного `ExecutableProgram` и config. Offline, realtime, VST3 и embedded hosts владеют своим I/O/lifecycle, но не меняют DSP semantics. `ExecutableProgram` 7D не требует stable serialized bytecode; versioned device artifact появляется только при реальном device consumer и отдельном format contract.

### 2.1. Source library

Основной способ повторного использования кода. Библиотека не поставляет отдельный `.so`/`.dll`, а компилируется в граф текущей программы.

Последствия:

- нет стабильного binary ABI для каждой библиотеки;
- функции могут inline’иться и специализироваться;
- stateful-узлы создаются по обычным правилам вызова;
- публичная совместимость определяется исходным API;
- lockfile должен фиксировать точное содержимое библиотеки.

### 2.2. Instrument

Законченный инструмент — не просто библиотека функций. У него есть:

- один явный entry point;
- входы/выходы;
- список внешних параметров;
- presets;
- требуемые capabilities;
- resource limits;
- версия языка;
- тестовый рендер;
- документация по управлению.

### 2.3. Device package

Устройству не нужно получать весь исходный проект и компилятор. Предпочтительный путь:

```text
source project + lockfile
          ↓ desktop compiler
verified instrument artifact
          ↓ target-specific codegen/packaging
device package
          ↓ verifier on device
linen embedded VM
```

Device package отдельно версионируется и проверяется. Исходная библиотека не должна автоматически считаться пригодной для устройства.

## 3. Целевая модульная система

Точный syntax `use`, `export` и module paths зафиксирован ADR 0022 и `SPEC.md` 0.11.0 §4.14. Используются только namespace imports `use "path.ln" as alias;`, explicit `export let`, importer-relative canonical paths и builtin-only prelude. Production-реализация и приёмка завершены в stage report 7A. Package syntax этим решением не разрешается.

### 3.1. Семантические требования

- Модуль имеет стабильный логический идентификатор, не зависящий от абсолютного пути на машине.
- Каждый модуль имеет собственный namespace.
- Символы по умолчанию приватны; публичность явная.
- Локальные имена не попадают автоматически в importer.
- Импорт создаёт однозначную ссылку на модуль/символ, а не текстовое включение файла.
- Циклы модулей запрещены до отдельного решения; отсутствие циклов упрощает resolution и graph construction.
- Порядок файлов на файловой системе не влияет на результат.
- Один модуль не должен компилироваться дважды из-за двух импортов.
- Diamond dependency не создаёт неявное дублирование глобального состояния.
- Состояние возникает только при конкретном вызове функции/создании узла, а не от самого факта импорта.
- Модули не имеют скрытых top-level side effects.
- Публичные сигнатуры функций остаются явными.
- Diagnostics показывают логическое имя модуля и исходный span внутри зависимости.

### 3.2. Локальные модули до пакетов

Правильная последовательность:

```text
single file — реализовано
   ↓ 6H → 7A, Core 0.1
multi-file source set с explicit imports/exports
   ↓ 7C/7G, Core 0.1
versioned-with-Core source stdlib и independent libraries
   ↓ после 0.1
локальные path packages
   ↓
lockfile и content hashes
   ↓
remote registry
```

Minimal modules и source stdlib не ждут package manager. Нельзя начинать с registry и затем пытаться выяснить, что означает имя модуля; package versions, lockfile и remote resolution не входят в 7A.

### 3.3. Зарезервированный синтаксический простор

В `SPEC.md` 0.2.0 наряду с `mod` и `use` дополнительно зарезервированы:

```text
export
package
from
as
```

Решение принято 2026-11-15 и реализовано на этапе 1A. На том этапе это было только лексическим резервированием без module/package grammar. Начиная с 7A, `use`, `export` и `as` получают минимальную module grammar по `SPEC.md` §4.14 и ADR 0022; `package`, `from` и остальные слова остаются зарезервированными. Нельзя резервировать новые слова в коде без отражения в спеке или добавлять package grammar попутно.

## 4. Что заложить в архитектуру сейчас

### 4.1. `SourceId`, `SourceMap` и многофайловые spans

Наиболее дешёвое и полезное раннее решение.

Концептуальная модель:

```text
SourceId
  компактный ID, уникальный внутри CompileSession

SourceFile
  id: SourceId
  logical_name: String        # например "main.ln" или "library/osc.ln"
  text: String
  line_index: LineIndex

SourceSpan
  source: SourceId
  start: usize                # byte offset
  end: usize                  # exclusive

SourceMap
  sources: Vec<SourceFile>
```

Требования:

- На этапе 1A простой `check` создаёт один `SourceFile`; synthetic tests используют несколько, а Beep сохраняет ту же модель. Никакой видимой модульной функциональности из этого не следует.
- На 1A offsets остаются `usize`, чтобы не менять существующий source-size contract. Для будущих serialized spans ширина и overflow rules фиксируются отдельным форматом/ADR.
- `SourceId` стабилен только внутри создавшей его `SourceMap` и не является публичным глобальным идентификатором пакета. Независимые карты могут выдавать равные индексы; ID используется только с исходной картой или её идентичной копией. Unknown source означает отсутствующий в карте индекс, а не обнаруженный foreign ID с совпадающим индексом.
- Diagnostics принимает `SourceSpan`, а не просто offsets, которые потом невозможно связать с файлом.
- Все этапы AST → Typed AST → IR сохраняют `SourceSpan`.
- `logical_name` используется в diagnostics; абсолютный путь не зашивается в результаты компиляции.
- `line_index` корректно обрабатывает LF и CRLF.
- Parser получает уже загруженный текст и `SourceId`; он не открывает файлы.
- Не нужно заранее создавать network loader, virtual filesystem или plugin-based source providers.

**Почему сейчас:** менять одну файловую модель на многофайловую после появления AST, Typed AST, IR, bytecode debug info и сотен snapshots будет значительно дороже.

### 4.2. Явный `CompileSession`

Компиляция должна иметь владельца контекста:

```text
CompileSession
  sources: SourceMap
  config: CompileConfig
  diagnostics: DiagnosticSink
  symbols: SymbolStorage
```

Допустимы отдельные структуры вместо одной большой, если владение явное.

Запрещено:

- глобальные mutable interner;
- глобальный текущий файл;
- глобальный random;
- чтение env в середине type checking;
- обращение к current working directory из parser/lowering;
- скрытое кэширование скомпилированных модулей между sessions без явного ключа.

`compile_source(...)` остаётся простым facade: внутри создаётся session с одним источником. Его outcome должен сохранять `SourceMap` вместе с AST/diagnostics, чтобы returned `SourceId` всегда можно было разрешить; при session-based API caller удерживает сам session. В будущем `compile_project(...)` использует ту же модель с несколькими источниками.

На этапе 1A fail-fast diagnostics возвращаются через `Result`, поэтому пустой `DiagnosticSink` и `SymbolStorage` заранее не создаются. Они появляются вместе с реальными recovery и resolver. Подробный контракт находится в ADR 0012 и stage 1A.

### 4.3. Resolver отделён от загрузки

Name resolution отвечает на вопрос «на какое определение ссылается это имя?». Он не отвечает на вопрос «откуда скачать файл?».

Границы:

```text
Source loading / future module loading
              ↓ готовые SourceFile + logical module IDs
        Name resolver
              ↓ resolved definitions
         Type checker
```

До модульной системы не нужен общий `ModuleLoader` trait с десятью реализациями. Достаточно не делать файловый I/O в resolver и не использовать path как ключевая семантика имени.

### 4.4. Символы и идентичность определений

Различать:

- `BindingId` — конкретная локальная/глобальная привязка;
- `FunctionId` — определение пользовательской функции;
- `BuiltinId` — встроенный узел;
- будущий `ModuleId` — модуль;
- будущий `PackageId` — пакет;
- строковое имя — только часть diagnostics и lookup.

Требования:

- Resolved AST ссылается на ID, а не ищет имя повторно по строке.
- ID уникален в рамках явно определённой области.
- Нельзя использовать адрес Rust-структуры как стабильную идентичность.
- Нельзя использовать случайный UUID, влияющий на выход компиляции.
- Будущий fully-qualified symbol строится из логического module/package ID и локального имени, а не из абсолютного пути.
- Два одинаковых имени в разных модулях не должны конфликтовать сами по себе.

### 4.5. Происхождение узлов в IR и bytecode debug info

Узел IR должен сохранять не только span, но и контекст происхождения:

```text
NodeOrigin
  primary: SourceSpan
  inlined_from: optional chain of call spans   # когда появятся функции/inlining
```

После появления пакетов через `SourceId` можно будет показать:

```text
error in generated low-frequency oscillator
  → node originated in package curves, module envelopes
  → inlined from instrument main.ln
```

Требования:

- origin не влияет на звук;
- origin можно опускать в compact production bytecode;
- debug artifact должен позволять связать runtime error/probe с исходником;
- после optimization нельзя оставлять заведомо ложный span;
- при объединении узлов сохраняется либо точный origin, либо явный merged/unknown origin по правилам ADR.

### 4.6. Builtins как метаданные, а не разрозненная магия

Для каждого builtin постепенно должны быть доступны:

```text
BuiltinDescriptor
  id
  name
  signature
  purity/determinism class
  statefulness
  required capabilities
  resource model
  documentation name
```

На раннем этапе это может быть обычная статическая таблица и связанные проверки, а не универсальная plugin system.

Зачем:

- одинаковая сигнатура используется type checker и документацией;
- capability analysis не требует повторного ручного перечисления всех узлов в пяти местах;
- device compiler может отклонить неподдерживаемый узел;
- будущий workbench может показать параметры builtin;
- тесты могут проверить полноту descriptor для каждого IR op.

Не нужно делать builtins динамически загружаемыми Rust-библиотеками.

### 4.7. Детерминированная компиляция

Одинаковые логические входы должны давать одинаковый компиляторный результат:

```text
source files
+ dependency contents
+ language/config version
+ explicit render seed
= deterministic result
```

Не должны влиять:

- абсолютный путь проекта;
- порядок directory listing;
- hash randomization;
- системное время;
- hostname;
- network availability;
- locale;
- текущий пользователь;
- недетерминированный порядок обхода `HashMap`.

Правила:

- перед сериализацией или diagnostics сортировать по явному стабильному ключу;
- seed передавать через config;
- не включать timestamp в patch artifact по умолчанию;
- error ordering должен быть детерминирован;
- tests сравнивают повторные компиляции в одном process и в разных processes.

### 4.8. Случайность и стабильная идентичность

Random/noise не должен зависеть от случайного `NodeId`, который изменился после inlining или optimization.

Возможные будущие решения:

- явный seed у каждого noise-узла;
- стабильный `RandomStreamId`, выведенный из логического определения и экземпляра вызова;
- явный seed в `RenderConfig` плюс стабильное stream identity.

Выбор фиксируется ADR до реализации noise. Запрещено делать звук зависимым от порядка обхода графа, memory address или номера инструкции.

### 4.9. Параметры как отдельная модель

Для будущих UI, плагинов и hardware-ручек внешний параметр должен иметь метаданные:

```text
ParameterDescriptor
  stable parameter ID
  display name
  type
  default
  min/max или domain
  unit
  smoothing policy
  group
  documentation
  source origin
```

Сейчас не добавлять annotation syntax, placeholder executable fields или UI. При проектировании будущих `control`, instrument entry point и IR следует оставить место для такого descriptor. В inspection manifest 9C descriptors включаются только при фактически реализованной parameter model; иначе параметры явно остаются post-0.1. Explanation metadata связывает parameter/node/probe/source, но названия Guided macros и UI semantics не принадлежат Kernel.

Требования будущей модели:

- parameter ID стабилен при переименовании display name;
- preset ссылается на parameter ID, а не на позицию ручки;
- изменение smoothing не перестраивает весь граф;
- параметры имеют явную частоту обновления и правила квантования;
- host automation и hardware controls используют одну модель;
- параметры не вызывают allocations в audio steady-state.

### 4.10. Compiler, instrument и runtime остаются отдельными

```text
Frontend/compiler         получает sources через явный source-provider boundary
        ↓
ExecutableProgram         opaque validated code/resources/metadata, не зависит от CLI
        ↓ create/preallocate
Engine                    deterministic state, не знает о WAV, VST, display, GPIO
        ↓
Host adapters             offline WAV/analysis / audio device / VST3 / embedded
        ↓
Host explanation/UI       использует inspection metadata, не меняет DSP semantics
```

Запрещено:

- импортировать CLI в VM;
- передавать `stdout` в DSP;
- вызывать host plugin API из языкового выражения;
- читать WAV или MIDI файлы из фильтра;
- связывать `RenderConfig` с конкретным windowing toolkit;
- требовать ОС для базовой верификации bytecode.

Это уже соответствует основной спеке и должно сохраняться при добавлении каждого backend.

## 5. Capabilities и ресурсные требования

Для desktop plugin, offline renderer и маленького устройства одна и та же программа может иметь разную допустимость. Это должно определяться явно, а не обнаруживаться через исчерпание памяти или щелчки.

### 5.1. Не смешивать версии

1. **Specification version** — редакционная версия `SPEC.md`, не версия готового release.
2. **Language version** — синтаксис и семантика исходника.
3. **Linen Core version** — завершённый release compiler/VM/stdlib/execution/diagnostics/reference hosts; Core 0.1.0 ещё не выпущен.
4. **Bytecode/VM version** — набор инструкций и правил исполнения, если persistence появится.
5. **Package/instrument/preset format version** — независимые artifact contracts после 0.1.
6. **FM Lab/synthesizer version** — версия продукта поверх Core.

Дополнительно существует **compiler version**, которая сама по себе не должна входить в языковую семантику. Наличие `0.1.0` в `Cargo.toml` не доказывает выпуск Core 0.1.0.

Нельзя считать, например, `package 2.0` автоматически совместимым с `VM 2.0` только из-за совпадения чисел.

### 5.2. Language features

Описывают необходимые возможности frontend:

```text
functions
records
variants
events
feedback
...
```

Они нужны для проверки исходной совместимости и сообщений вида «этот пакет требует variants, которые текущий compiler не поддерживает».

### 5.3. Runtime capabilities

Описывают то, что требуется исполнителю:

```text
core-audio
control-input
event-input
seeded-random
delay
sample-playback
fft
multichannel
...
```

Точный список появляется вместе с узлами. Не создавать сейчас пустой универсальный enum со всеми будущими возможностями.

Каждый новый IR op обязан получить capability classification до добавления device/limited targets.

### 5.4. Target descriptor

Будущая концептуальная модель:

```text
TargetDescriptor
  target name
  supported VM/bytecode versions
  supported runtime capabilities
  allowed sample rates
  maximum nodes
  maximum state bytes
  maximum voices
  maximum delay memory
  maximum input/output channels
  realtime constraints
```

До появления второго target не нужен сложный target plugin API. Но ограничения не следует зашивать в отдельные условия `if is_embedded` по всему компилятору.

### 5.5. Resource analysis

Для device package желательно статически вычислять или ограничивать:

- число узлов;
- число state slots;
- объём state;
- audio register buffers;
- delay memory;
- максимальное число voices;
- размер event queues;
- число входов/выходов;
- необходимость dynamic graph changes;
- наличие недетерминированных или неподдерживаемых операций.

Если точное значение неизвестно, должен быть доказуемый верхний предел. Для restricted target программа без доказуемого лимита отклоняется с diagnostic, а не исполняется до OOM.

Resource analysis не обязан появиться в Beep. Сейчас нужно только не делать ресурсы скрытыми в глобальных runtime-сервисах.

## 6. Будущая пакетная система

### 6.1. Последовательность появления

1. Многофайловый project.
2. Модули и явные exports.
3. Локальные path packages.
4. Manifest и API visibility.
5. Lockfile с точными versions/content hashes.
6. Воспроизводимые offline builds.
7. Локальный package cache.
8. Read-only remote registry/install.
9. Publishing, namespaces и ownership.
10. Device artifacts и target-specific distribution.

Publishing без lockfile и воспроизводимых builds создаст экосистему, в которой старые инструменты невозможно надёжно восстановить.

### 6.2. Manifest — будущий контракт

Иллюстративный, **не разрешённый к текущей реализации** пример:

```toml
format = 1
name = "examples/curves"
version = "0.1.0"
kind = "library"
entry = "src/lib.ln"
language = ">=0.4, <0.5"
capabilities = ["core-audio"]

[dependencies]
# Точный dependency syntax фиксируется отдельным ADR.
```

В окончательном manifest должны быть однозначно определены:

- package kind;
- логическое имя;
- версия;
- entry point;
- language compatibility;
- dependencies;
- capabilities;
- license;
- exported API;
- assets и их пределы, если assets поддерживаются;
- инструментальные параметры для instrument package;
- digest/format rules для распространения.

Не нужно выбирать TOML и реализовывать parser сейчас. Сейчас важно, чтобы эти данные не становились неявными соглашениями в исходниках.

### 6.3. Lockfile

Lockfile должен фиксировать:

- точные resolved package versions;
- content hash каждого пакета;
- транзитивные зависимости;
- resolution order или достаточные данные для её воспроизведения;
- language/toolchain compatibility constraints;
- asset hashes;
- device artifact inputs, если собирается device package.

Правила:

- lockfile не редактируется вручную как обычный config;
- повторный install с тем же lockfile не обращается к mutable «latest»;
- offline build возможен при заполненном cache;
- отсутствие содержимого с нужным hash — явная ошибка;
- registry metadata не изменяет уже зафиксированный resolution;
- два проекта с одинаковым lockfile и source inputs получают одинаковый dependency graph.

### 6.4. Content addressing

Версия вида `1.2.0` удобна людям, но не доказывает содержимое. Для хранения и проверки нужен cryptographic content hash.

Разделяются:

```text
package identity: namespace/name
release identity: namespace/name@version
artifact identity: content hash
```

Registry не должен молча заменять содержимое уже выпущенной release identity. Yanking может запрещать новое разрешение, но не должен незаметно менять старый lockfile build.

### 6.5. Безопасность пакетов

Обычный source package:

- не имеет install script;
- не исполняет shell;
- не получает сетевой доступ;
- не читает произвольные файлы;
- не загружает native library;
- не меняет compiler options проекта;
- не может отключить verifier или resource limits;
- не выполняет top-level host side effects;
- компилируется с теми же limits, что и локальный код.

При распаковке будущего package archive проверяются:

- отсутствие absolute paths и `..`;
- отсутствие symlink/hardlink escapes;
- лимит compressed/uncompressed size;
- лимит числа файлов;
- duplicate names и case collisions;
- допустимость UTF-8/имён;
- digest содержимого;
- отсутствие неожиданных executable/native payloads.

### 6.6. Подписи и владение именами

Это registry-этап, не ранняя архитектура языка.

Понадобятся:

- namespace ownership;
- механизм подписи или подтверждения publisher;
- audit metadata;
- политика yank;
- защита от dependency confusion;
- понятная обработка удалённых/скомпрометированных пакетов.

До registry не нужно реализовывать собственную криптографию. Для локальных пакетов достаточно path identity и позднее content hashes.

## 7. Стандартная библиотека и dogfooding

Source-first не означает «весь DSP должен быть builtin» или «весь Rust DSP должен быть удалён». Цель — минимальный semantic kernel и читаемые, заменяемые, проверяемые algorithms там, где они естественно выражаются на Linen.

### Kernel / Core intrinsics

Подходят для:

- базовых операций VM и numeric conversions;
- signal representation, static topology и explicit feedback;
- bounded delay/state access и stereo/output layout;
- primitives events/voices/probes с самостоятельным contract;
- fused/target operations, необходимых доказанному numeric/performance contract.

### Source stdlib и independent source libraries

Подходят для:

- routing/gain/mix/pan и других чистых композиций;
- naive/PolyBLEP oscillators и filters после numeric/language readiness;
- envelopes и FM operators/algorithms после соответствующих event/state/numeric gates;
- supersaw, mixing utilities, musical patterns и instrument abstractions;
- явных alternatives вроде `osc.naive`/`osc.polyblep` без global monkey-patching.

Minimal modules 7A и начальная source stdlib 7C/7G входят в Core 0.1.0. Начальный layout — `stdlib/mixing.ln` с `gain`/`mix`; импорт явный `use "stdlib/mixing.ln" as mixing;` от logical source-set root из entry и nested modules. In-memory hosts предоставляют sources явно; CLI использует embedded canonical provider без filesystem discovery. CLI `stdlib/**` зарезервирован: identical canonical regular files допустимы, differing/local unknown sources получают `E2204`. Implicit prelude import и package registry отсутствуют. Одноимённые пользовательские functions допустимы и shadow builtins после declaration по `SPEC.md` §4.5/ADR 0025; native baseline сохраняется до 7G acceptance.

Этап 7C обязан классифицировать каждый существующий builtin по observable contract, state, numeric representation, usage, candidate layer, migration oracle и performance risk. Oscillators/PM нельзя переносить до numeric ADR; `noise` требует достаточных deterministic unsigned/bitwise/state primitives; ADSR не должен создавать скрытые runtime-костыли.

Каждый migration slice проходит:

```text
native baseline → .ln implementation + explicit import
→ analytic/differential/reset/partition/nonfinite/resource checks
→ benchmark → canonical switch
→ optional native deletion отдельной задачей
```

Baseline optimizer 7F реализован по ADR 0029 и предшествует массовой migration: default `Baseline`, явный `None` oracle, bitwise optimized/unoptimized parity и measured regression budget сохраняются. Native optimized/target implementations допускаются для доказанных bottlenecks и проверяются против canonical reference. FFT, WAV, MIDI, audio devices, VST и GUI принадлежат analysis/host слою, а не становятся `.ln` stdlib ради dogfooding.

Не следует разделять compiler и stdlib на множество репозиториев на старте. Stdlib MAY жить в том же репозитории, но concrete layout и naming определяются 7C, без empty placeholder modules в документационной миграции.

## 8. Совместимость API и совместимость звука

Это разные свойства.

### API compatibility

Означает, что пакет можно скомпилировать без изменения вызовов:

- имена;
- типы;
- arity;
- exports;
- semantics аргументов.

### Render compatibility

Означает, что патч сохраняет ожидаемый звук:

- начальное состояние;
- точность;
- random streams;
- DSP equations;
- event ordering;
- parameter smoothing;
- optimizer behavior.

Изменение библиотеки с `0.1` до `0.2` может сохранить API, но заметно изменить инструмент. Поэтому:

- инструмент фиксирует dependencies через lockfile;
- presets дополнительно сохраняют ожидаемый engine/package compatibility;
- тестовый reference render входит в пакет;
- изменение DSP algorithm не маскируется под «internal refactor»;
- migration presets описывается отдельно;
- побайтовая идентичность на всех платформах не обещается без специального deterministic profile;
- числовые tolerances и критерии музыкальной эквивалентности задаются явно.

## 9. Дорожная карта экосистемы

E0 реализован в объёме этапов 0–6, но reliability gaps закрываются 6H. E1 соответствует minimal modules 7A и входит в Core 0.1.0; начальная stdlib 7C/7G не ждёт E2. E2–E6 являются post-0.1 ecosystem tracks, если отдельная ревизия `SPEC.md` не изменит порядок. Instrument/FM reference programs 0.1 не требуют package manifests, presets или registry.

### E0. Реализованная подготовка и corrective 6H

**Цель:** не создать препятствия для модулей и пакетов; до 7A устранить reliability gaps 6H.

**Человек в production-коде:**

- вводит `SourceId`, `SourceFile`, `SourceMap`, `SourceSpan`;
- обеспечивает явное владение sources/config/diagnostics;
- убирает файловый I/O из внутренних compiler stages;
- сохраняет source origin в Typed AST и IR;
- использует resolved IDs вместо повторного строкового resolution;
- поддерживает детерминированный порядок diagnostics;
- по мере появления builtins добавляет descriptor metadata;
- не стабилизирует bytecode преждевременно.

**Агенту можно:**

- написать tests для `SourceMap`, line index и multi-source diagnostics;
- проверить отсутствие absolute paths в diagnostic artifacts;
- добавить deterministic compilation tests;
- подготовить tests на порядок diagnostics;
- проверить сохранение spans через compiler stages;
- сделать read-only review зависимостей модулей.

**DoD:**

- один файл работает через ту же SourceMap-модель, которая позднее поддержит несколько;
- test can создать два независимых SourceFile и однозначно отличить их diagnostics;
- compiler stages не открывают файлы;
- повторная компиляция не зависит от hash randomization;
- нет module/package CLI и пустых abstraction layers;
- Beep остаётся настолько же простым с точки зрения пользователя.

### E1. Многофайловый project — 7A, Core 0.1

Появляется после полного DoD 6H и отдельной module ADR/задачи. Существующие функции и diagnostics уже дают baseline, но не означают, что module system реализована.

**Возможности:**

- несколько SourceFile;
- логические module IDs;
- явные imports/exports по утверждённому синтаксису;
- cycle detection;
- module visibility;
- единая SourceMap;
- diagnostics через границы файлов.

**DoD:**

- diamond imports не дублируют неявное состояние;
- cycle даёт diagnostic с полной цепочкой;
- одинаковые имена в разных модулях не конфликтуют;
- private symbol недоступен importer;
- ошибка в imported file показывает правильный source;
- результат не зависит от directory listing;
- single-file programs прошлых этапов не меняются.

### E2. Локальные пакеты

**Возможности:**

- package manifest по ADR;
- library/instrument package kinds;
- path dependencies;
- публичный API;
- dependency graph;
- локальный test runner пакета;
- package reference renders.

**DoD:**

- один package используется двумя проектами без copy-paste;
- package tests запускаются изолированно;
- package не выполняет install/host side effects;
- duplicate dependency versions обрабатываются по явному правилу;
- dependency errors содержат package/module spans;
- отсутствует network requirement.

### E3. Lockfile и воспроизводимые сборки

**Возможности:**

- deterministic resolution;
- exact versions и content hashes;
- offline cache;
- immutable resolution;
- reproducible instrument artifact inputs;
- diff dependency graph.

**DoD:**

- одинаковый lockfile даёт одинаковый graph на повторной сборке;
- очистка registry не меняет уже разрешённый build при наличии cache;
- изменение содержимого без изменения version обнаруживается hash mismatch;
- offline success/failure явно диагностируется;
- dependency update является отдельной операцией, а не скрытым следствием build.

### E4. Инструменты и пресеты как пакеты

**Возможности:**

- instrument entry point;
- parameter descriptors;
- presets по stable parameter IDs;
- capability declaration/check;
- resource summary;
- reference audio tests;
- companion desktop editor;
- экспорт device candidate artifact.

**DoD:**

- пресет не зависит от порядка параметров;
- неподдерживаемая capability обнаруживается до audio execution;
- resource limit нарушение даёт понятный diagnostic;
- instrument можно восстановить из lockfile;
- reference render выявляет изменение DSP;
- один instrument работает в headless test и desktop backend.

### E5. Registry и публикация

**Возможности:**

- read-only install из registry;
- namespaces;
- publishing;
- ownership;
- immutable releases;
- yank policy;
- package archive security;
- подпись/audit metadata.

**DoD:**

- dependency confusion сценарии покрыты тестами;
- malicious archives безопасно отклоняются;
- registry не исполняет package code;
- release content нельзя незаметно заменить;
- cached offline install воспроизводим;
- публикация не требуется для локальной разработки.

### E6. Embedded distribution

**Возможности:**

- target descriptors;
- versioned device packages;
- target bytecode verification;
- static resource limits;
- capability checks;
- compact debug info;
- host-to-device transfer;
- device compatibility tests.

**DoD:**

- устройство не требует compiler frontend;
- повреждённый/неподдерживаемый package отклоняется;
- превышение памяти обнаруживается до загрузки;
- audio state остаётся в заданных пределах;
- host/device differential suite проходит;
- обновление VM имеет явную migration/compatibility policy.

## 10. Тестовая стратегия экосистемы

### 10.1. Что тестировать уже на E0

- `SourceMap` с одним и несколькими synthetic sources;
- byte spans, line/column, LF и CRLF;
- diagnostics всегда указывают на правильный `SourceId`;
- одинаковый `logical_name` в разных synthetic sources не смешивает spans;
- parser/type checker работают с in-memory source без filesystem;
- повторная компиляция даёт одинаковый порядок diagnostics;
- абсолютный путь не попадает в semantic artifact;
- `SourceId` не влияет на звук;
- origin каждого IR node ведёт к валидному span;
- `HashMap` iteration не меняет codegen/output ordering.

### 10.2. Модульные тесты на E1

- import public symbol;
- reject private symbol;
- namespace collision;
- explicit alias;
- unused/duplicate imports по контракту;
- cycle of length 1, 2 и больше;
- diamond dependencies;
- repeated import;
- same filename in different directories;
- ошибка внутри зависимости;
- вызов stateful function из двух модулей;
- отсутствие side effects от неиспользуемого import;
- deterministic resolution при разном порядке перечисления файлов.

### 10.3. Пакетные тесты

- minimal valid package;
- missing/invalid manifest fields;
- unsupported language version;
- dependency cycle между packages;
- diamond version resolution;
- two versions одной библиотеки;
- lockfile immutability;
- content hash mismatch;
- corrupted cache;
- offline install;
- package with unexpected native executable;
- archive traversal, symlink, duplicate/case-colliding paths;
- decompression/resource bomb limits;
- reproducible reference render;
- diagnostics внутри transitively imported package.

### 10.4. Capability и device tests

- каждый IR op имеет capability classification;
- каждый supported target имеет явный feature matrix;
- unsupported feature отклоняется до codegen/loading;
- resource estimate не ниже фактически выделенного state;
- delay memory учитывает sample rate;
- voice limit не может быть превышен;
- malformed device package не вызывает panic;
- VM version mismatch даёт отдельный diagnostic;
- debug info stripping не меняет звук;
- host/device block partitions сохраняют семантику;
- reset устройства соответствует desktop reset.

### 10.5. Package render tests

Каждый опубликованный DSP package должен иметь:

- минимальный compile test;
- type/API test;
- reference program;
- numerical audio checks;
- reset test;
- block-invariance test;
- deterministic seed test, если есть random;
- documented tolerance;
- resource/capability expectations;
- regression fixtures прошлых releases.

Нельзя считать пакет совместимым только потому, что он компилируется.

## 11. Правила для код-агента

### 11.1. Этот документ не расширяет полномочия

Действуют правила `SPEC.md`: по умолчанию агент пишет тесты и разрешённый бойлерплейт. Наличие здесь будущего manifest, CLI, module syntax или registry model **не является разрешением реализовать их**.

### 11.2. Разрешённые ранние задачи

По отдельному запросу агент может:

- добавить tests для SourceMap/SourceSpan;
- добавить deterministic diagnostics/codegen tests;
- написать fixtures с несколькими synthetic sources;
- проверить, что compiler stages не вызывают filesystem;
- подготовить будущий module/package test matrix в виде документации;
- реализовать test helpers и generators;
- провести read-only review на глобальное состояние и скрытый I/O;
- добавить regression tests для найденных нарушений.

### 11.3. Запрещено без отдельного явного этапа

- добавлять `use`/`import`/`export` в parser;
- создавать `linen.toml` и manifest parser;
- добавлять `linen add/install/publish`;
- реализовывать registry, HTTP client или global cache;
- добавлять native dynamic loading;
- вводить stable public bytecode ABI;
- делать общий plugin framework;
- разделять проект на workspace ради будущих пакетов;
- переписывать runtime на `no_std`;
- добавлять semver resolver;
- вводить network/crypto dependencies;
- создавать traits `Ecosystem`, `Plugin`, `ModuleLoader`, `Target` без текущего потребителя.

### 11.4. Если ранняя подготовка мешает Beep

Приоритет:

1. корректная текущая семантика;
2. простой код;
3. тестируемость;
4. минимальные multi-source/determinism seams;
5. будущая экосистема.

Нельзя задерживать Beep из-за проектирования registry. Если подготовительная абстракция требует больше кода, чем текущая функциональность, это признак преждевременного решения.

### 11.5. Prompt для текущей подготовительной задачи

```text
Прочитай SPEC.md и документ о подготовке к экосистеме.
Текущий этап: [ЭТАП]. Модульную систему и пакеты реализовывать запрещено.

Задача: добавить тесты для [SourceMap / SourceSpan / deterministic diagnostics /
origin preservation / другой текущий инвариант].

Разрешено менять только: [TESTS/FIXTURES].
Production-код не менять. Не добавлять зависимости и будущие abstractions.
Используй synthetic in-memory sources, а не реальные пути.
Проверь, что старые single-file programs сохраняют поведение.
Если production-код не позволяет проверить инвариант, оставь minimal failing
regression test по согласованию и опиши необходимое ручное изменение.
```

## 12. Чек-лист для каждого нового языкового/DSP-изменения

Перед merge ответить на вопросы:

### Source и diagnostics

- [ ] Есть ли `SourceSpan`?
- [ ] Сохранится ли он после lowering?
- [ ] Можно ли показать ошибку внутри будущей зависимости?
- [ ] Не зависит ли diagnostics от absolute path?

### Names и packages

- [ ] Не используется ли строка как глобальная уникальная идентичность?
- [ ] Не появился ли скрытый глобальный namespace?
- [ ] Можно ли будет сделать определение приватным?
- [ ] Не зависит ли resolution от filesystem order?

### Determinism

- [ ] Нет ли системного времени, random state или network?
- [ ] Не влияет ли `HashMap` iteration на output?
- [ ] Повторяется ли результат в новом process?
- [ ] Random stream не зависит от NodeId/address?

### Capabilities и resources

- [ ] Известна ли runtime capability нового узла?
- [ ] Известны ли state и memory requirements?
- [ ] Можно ли статически ограничить ресурсы?
- [ ] Что произойдёт на restricted target?

### Runtime и продукты

- [ ] VM остаётся независимой от CLI/WAV/host?
- [ ] Audio steady-state остаётся без allocations/I/O?
- [ ] Можно ли отделить debug info без изменения звука?
- [ ] Можно ли проверить поведение headless?

### Compatibility

- [ ] Добавлены ли regression и compatibility tests?
- [ ] Отдельно ли рассмотрены API compatibility и render compatibility?
- [ ] Не изменился ли старый preset незаметно?
- [ ] Обновлены ли SPEC.md/ADR до кода при изменении контракта?

## 13. Минимальный практический объём по текущим этапам

Подготовка распределяется по реально существующим compiler stages и не превращается в отдельную инфраструктуру:

```text
Этап 1A, до type checker и Beep WAV:
1. SourceId + SourceFile + SourceMap + SourceSpan.
2. Diagnostics знают logical source name и различают synthetic sources.
3. Compiler stages получают in-memory source и не делают I/O.
4. Compile config/session принадлежат явно.
5. Повторная компиляция и порядок diagnostics детерминированы.
6. export/package/from/as зарезервированы без module/package grammar.
7. Ничего пакетного и сетевого не реализуется.

Этап 2:
8. Resolved names используют BindingId/BuiltinId в плоском top-level scope.
9. Typed AST сохраняет SourceSpan; sine получает базовый BuiltinDescriptor.

Этап 3:
10. IR сохраняет NodeOrigin; debug origin можно отделить без изменения звука.
11. IR ops получают capability/resource classification в объёме текущих узлов.

Этап 4:
12. FunctionId и nested scopes появляются вместе с пользовательскими функциями
    и блоками; одинаковые имена в разных scopes получают разные BindingId.

Этапы 4+:
13. Function/call origins и stable random stream identity появляются только
    вместе с соответствующей функциональностью и ADR.
```

Исторический объём 1A–7D находится в соответствующих `docs/development/stages/` reports. Corrective 6H, modules 7A, structured graphs 7B, numeric/stdlib gate 7C, canonical provider 7C.1, execution/offline host 7D, post-review pre-7E corrective и realtime host 7E завершены; следующий production-этап — 7F. Package/registry/device distribution остаются post-0.1 направлениями. Ни одно перечисление не является самостоятельным разрешением на работу.

## 14. ADR, которые понадобятся позднее

Решение о `SourceMap`, `SourceSpan` и `CompileSession` оформлено как ADR 0012; направление Core/product — ADR 0018–0020. Module identity/import/cycle/function instantiation зафиксированы ADR 0022, numeric/phase — ADR 0024, initial stdlib layout/versioning — ADR 0025, executable/Engine/offline/CLI compatibility — ADR 0027, random stream identity — ADR 0015 и сохраняется при modules/optimizations. Эти документы не заменяют последующие detailed implementation decisions.

Для следующих тем нужны отдельные ADR при наступлении соответствующих этапов со следующими свободными номерами:

1. Package manifest format и source dependency resolution для future packages.
2. Lockfile and content addressing.
3. Language/VM/package compatibility versions при появлении corresponding artifacts.
4. Capability/resource descriptors при новых targets/ops.
5. Parameter identity and preset migration.
6. Registry namespace и immutable releases.
7. Package archive security limits.
8. Device package format/verification и embedded VM compatibility.
9. Точный PM contract поверх ADR 0024 в 8B.
10. Inspection/explanation metadata versioning и machine-readable output в 9C.

Reference realtime backend и callback/host lifecycle приняты и реализованы в 7E через ADR 0028: CPAL 0.18.2, Arc-backed OwnedEngine и continuous `play` до Ctrl+C.

`ExecutableProgram`/`Engine` exact API и CLI compatibility уже приняты и реализованы в 7D по ADR 0027.

## 15. Итоговое правило

**Reliability 6H implementation, gates 7A–7E и post-review pre-7E corrective завершены; executable/Engine, offline host и reference realtime host разделены по ADR 0027/0028. Commit-bound 6H after-benchmark и текущий 7E commit-bound release evidence остаются пунктами Core 0.1 RC. Каждый compiler stage обязан работать с явным источником, явным контекстом, стабильными resolved IDs и детерминированным поведением. Explainable FM проверяет Core и не создаёт параллельный runtime.**

После initial source stdlib и Engine последовательность ведёт к realtime/optimizer/migration и FM reference programs в Core 0.1.0, затем к FM Lab/standalone и лишь при реальном distribution consumer — к packages, lockfile, registry и embedded artifacts. Это не должно превратить разработку в бесконечное проектирование инфраструктуры.

## Changelog

### 0.8 — 2026-12-12

- Этап 7E завершён по `SPEC.md` 0.16.0 и ADR 0028: backend/ownership spike дал go, Arc-backed OwnedEngine, CPAL `play`, fake-device/offline parity, callback allocations, Ctrl+C/error/xrun lifecycle и audible RT-01 приняты.
- Debug/release acceptance — **453 integration + 9 allocation tests (462 total)**, 0 failed/ignored. Release callback benchmark и его uncommitted-working-tree limitation задокументированы в stage report. Следующий production-этап — 7F.

### 0.7 — 2026-12-12

- Post-review pre-7E corrective завершён по `SPEC.md` 0.15.1: partially-known nested match сохраняет known constraints, а новые over-budget dependencies отклоняются до provider read. Исходные 7A/7B/7D acceptance records сохранены с post-review addenda/erratum.
- Debug/release acceptance — **440 integration + 8 allocation tests (448 total)**, 0 failed/ignored. Production 7E предшествует отдельная [`backend/ownership spike-задача`](development/tasks/pre-7e-backend-ownership-spike.md); commit-bound 6H after-benchmark остаётся открытым Core 0.1 RC item.

### 0.6 — 2026-12-11

- Этап 7D завершён по `SPEC.md` 0.15.0 и ADR 0027: opaque `ExecutableProgram`, checked `EngineConfig`, independent preallocated Engines и explicit offline host реализованы без stable bytecode/persistence.
- `linen render` является canonical offline command; `run` сохраняет flags/stdout/diagnostics/exit codes как alias. Compile/create/steady-state allocations измеряются отдельно.
- Debug/release acceptance — **431 integration + 8 allocation tests (439 total)**, 0 failed/ignored. Следующий production-этап — 7E; realtime backend, events/voices/probes и package/device distribution остаются соответствующими отдельными этапами.

### 0.5 — 2026-12-11

- Corrective 7C.1 завершён по `SPEC.md` 0.14.0 и ADR 0026: root-relative `stdlib/**` и embedded canonical CLI provider работают из entry и nested modules в arbitrary physical roots.
- Byte-identical canonical regular files допустимы; differing/local unknown sources в reserved CLI namespace получают `E2204`. Explicit imports, in-memory supplied sources и builtin-only prelude сохранены.
- Debug/release acceptance — **416 integration + 7 allocation tests (423 total)**, 0 failed/ignored. Следующий production-этап — 7D.

### 0.4 — 2026-12-11

- Этапы 7B/7C отмечены завершёнными; добавлены numeric/phase ADR 0024 и Kernel/stdlib/shadowing ADR 0025.
- Начальный stdlib layout зафиксирован как `stdlib/mixing.ln` с явным import и dual `gain`/`mix`; prelude остаётся builtin-only, версия stdlib совпадает с Core release.
- Следующий production-этап — 7D; canonical migration/deletion остаются за 7G, package/registry/device distribution — post-0.1.

### 0.3 — 2026-12-04

- Minimal modules и начальная source stdlib включены в Core 0.1.0 после 6H/7A; local packages, registry и device distribution остаются post-0.1.
- Добавлены Kernel/source stdlib/native/external classification, numeric gate, dual migration и baseline optimizer gate.
- `Verified program → VM → backend` заменено целевой границей `ExecutableProgram → Engine → host adapters`; stable bytecode по-прежнему не требуется.
- Parameter/inspection contracts согласованы с source origins и explanation metadata; UI не определяет DSP semantics.
- Версии SPEC/language/Core/VM/package/FM product/preset разведены; текущий этап обновлён до 6H, исторические отчёты сохранены.

### 0.2.1 — 2026-11-16

- Этап 1A реализован и принят по `SPEC.md` 0.2.1.
- После ревью уточнена область `SourceId`: это map-local индекс, который используется только с исходной картой или её идентичной копией. Независимые карты могут выдавать равные ID; глобальный provenance и mutable ID generator не добавляются.
- Исторические требования версии 0.2 сохранены ниже без заднего переписывания.

### 0.2 — 2026-11-15

- Ближайшие архитектурные требования интегрированы в `SPEC.md` 0.2.0 и этапы 1A, 2 и 3.
- Добавлена спецификация корректирующего этапа 1A и ADR 0012; текущая однофайловая реализация не объявляется уже мигрированной.
- Принято решение зарезервировать `export`, `package`, `from`, `as` без добавления module/package syntax.
- Уточнены правила исправления завершённых этапов: исторические отчёты сохраняются, а миграция получает отдельный DoD и compatibility tests.

### 0.1 — 2026-11-11

- Зафиксирована будущая экосистема source libraries, instruments, presets и device packages.
- Разделены source packages и исполняемые device artifacts.
- Определены ранние seams: SourceMap, SourceSpan, CompileSession, resolved IDs, NodeOrigin и deterministic compilation.
- Добавлены capabilities, resource analysis, parameter metadata и compatibility rules.
- Описаны этапы от multi-file project до registry и embedded distribution.
- Зафиксированы тестовые требования и запрет преждевременной реализации пакетной инфраструктуры агентами.
