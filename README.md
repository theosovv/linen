# linen

[![CI](https://github.com/theosovv/linen/actions/workflows/ci.yml/badge.svg)](https://github.com/theosovv/linen/actions/workflows/ci.yml)

**linen** — исследовательский некоммерческий проект статически типизированного функционального языка для описания аудиосигналов. Цель разработки — собственные компилятор, блочная виртуальная машина, DSP-узлы и инструменты исследования звука на Rust.

> Этапы 0, 1, корректирующий этап 1A, 2, 3, 4, 5, подэтап 5D и этап 6 завершены. По `SPEC.md` 0.8.0 работает production path `source → Typed AST → IR → bytecode → block VM → WAV`, включая пользовательские функции, naive/PolyBLEP-осцилляторы, arithmetic builtins, `Stereo`/`pan`, deterministic `noise`, one-pole/RBJ lowpass, static `delay` и `feedback`. Все 297 integration + 3 allocation tests (300 total), differential/properties и реальные CLI-сценарии проходят.

## Что уже работает

- Rust library и binary в одном package без внешних зависимостей.
- `SourceId`, `SourceFile`, `SourceMap` и `SourceSpan` с полуинтервальными byte offsets и Source identity через tokens, AST, Typed AST и diagnostics.
- Предвычисленный line index с Unicode scalar columns, LF/CRLF, lone CR, tab и EOF boundaries.
- Lexer, AST и recursive descent parser для Beep-синтаксиса, включая лимиты глубины и числа узлов и обработку смешанных synthetic token streams.
- Name resolution с lexical scopes, детерминированные `BindingId`/`FunctionId`/`BuiltinId`, session-owned `SymbolStorage` и статические descriptors всех builtins.
- Пользовательские функции с обязательными сигнатурами, local inference, nested blocks/shadowing и parser desugaring pipeline.
- Function graph-construction inlining с eager args/locals, evaluation roots, sharing, fresh per-call state, per-call Float checks и inner-to-outer call origins.
- Типы `Float`/`Sig`/`Stereo`, checked compile-time arithmetic, явные `LiftFloatToSig`, аннотации и проверка `out`/`render`.
- Typed IR с evaluation roots/sharing/origins, graph verifier, typed register bytecode, bytecode verifier и capability/resource metadata.
- Блочная VM с preallocated scalar/audio registers, independent oscillator/filter/delay/feedback state, variable frames, reset и structured runtime errors. Steady-state `render_into` и `reset` проверены allocation counter: 0 heap allocations.
- `sine`, `phasor`, naive rising `saw`, 50% `square` и `triangle` с независимой `f64` phase, Euclidean modulo, reset и посемпловыми analytic vectors. Отдельные `saw_polyblep`/`square_polyblep` реализуют явный 2-point PolyBLEP без изменения naive samples.
- Arithmetic builtins `gain`/`mix` с one-time arguments и sharing; equal-power `pan` и явный `stereo(left, right)` без неявных channel conversions.
- Детерминированный `noise(seed)` с checked seed, stable `RandomStreamId`, SplitMix64 и независимым состоянием каждого узла.
- `one_pole_lowpass` и RBJ `biquad_lowpass` с реактивными cutoff/Q, `f64` history, endpoint rules и атомарными state updates при NaN/Inf.
- Статический `delay(input, seconds)` с checked seconds → frames conversion, zeroed ring buffer, reset и configurable total 64 MiB memory budget; `feedback(previous, initial) { body }` с explicit initial и встроенной односемпловой задержкой.
- Потоковая запись mono/stereo PCM16 RIFF/WAVE через `Write`, interleaved `L,R`, checked sizes, clipping и runtime diagnostics NaN/Inf с structured frame index.
- Структурированные diagnostics с кодами, primary/secondary labels, notes и logical source names.
- `linen check` с name/type/duration checks и `linen run` с `--output`, `--sample-rate`, `--block-size`, `--max-seconds` и `--force`.
- Atomic publish через temporary file в output directory; существующий destination не перезаписывается без `--force`.
- Integration/differential/property/compatibility tests, независимый reference interpreter, doctest, rustfmt, clippy и GitHub Actions CI.

`inspect` и пользовательские multi-file projects ещё не реализованы. Dynamic/fractional delay, другие filter modes и module/package infrastructure не входят в завершённый этап 6. Несколько источников поддерживаются на уровне synthetic in-memory compiler tests.

## Требования

- [`rustup`](https://rustup.rs/) для автоматического выбора зафиксированного toolchain.
- Внешние Rust-зависимости на данный момент отсутствуют.

Версия Rust и компоненты указаны в [`rust-toolchain.toml`](rust-toolchain.toml). Не обновляйте их независимо от задачи на изменение инфраструктуры.

## Сборка и проверка

```bash
rustup show
cargo build --locked
cargo test --all-targets --locked
cargo test --doc --locked
```

Полный проверочный набор:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

Полный набор должен проходить без ignored tests перед завершением каждого этапа.

## Текущий CLI

Проверка программы и создание Beep WAV:

```bash
cargo run -- check fixtures/valid/stage-01-beep.ln
cargo run -- run fixtures/valid/stage-01-beep.ln --output beep.wav
```

После установки binary доступны эквивалентные команды `linen check input.ln` и `linen run input.ln --output output.wav`. Успешный `check` молчит. Успешный `run` печатает output path, число samples, sample rate и duration. Beep из примера создаёт файл размером `44 + 2 × 96000 = 192044` байта.

Дополнительные опции `run`:

```bash
linen run input.ln --output output.wav --sample-rate 48000 --block-size 128
linen run input.ln --output output.wav --max-seconds 600 --force
```

`--force` обязателен для перезаписи существующего destination. При source, runtime или I/O ошибке temporary file удаляется, а прежний destination сохраняется. Source diagnostic возвращает код `1` и выводится в stderr; usage/config/I/O errors возвращают код `2`; нарушение внутреннего renderer invariant — код `3`. Source diagnostics используют logical `file_name`, а не absolute path.

## Библиотечный API sources и diagnostics

```rust
use linen::{Diagnostic, DiagnosticLabel, ErrorCode, SourceMap, SourceSpan};

fn main() {
    let mut sources = SourceMap::new();
    let source = sources.add_source("input.ln", "let out = missing; render 1s;");
    let span = SourceSpan::new(source, 10, 17).expect("this identifier span is valid");
    let diagnostic = Diagnostic::error(
        ErrorCode::UnknownName,
        "unknown name `missing`",
        DiagnosticLabel::new(span, "no previous binding defines `missing`"),
    );

    assert_eq!(diagnostic.code().as_str(), "E2001");
    assert_eq!(diagnostic.primary().span(), span);
}
```

`SourceSpan` — `SourceId` и полуинтервальный диапазон `[start, end)`. `SourceMap` выдаёт map-local IDs в порядке добавления и разрешает источники только по ID, допуская duplicate logical names внутри одной карты. Независимые карты могут выдавать равные ID: используйте ID только с создавшей его картой или её идентичной копией.

`check(source)` создаёт одноисточниковую session и возвращает `CheckOutcome` с `SourceMap` и syntax AST либо diagnostic. `compile(source, RenderConfig)` возвращает `Result<CompileOutcome, RenderConfigError>`; `outcome.result` содержит `Result<CompiledProgram, CompileError>`, а программа включает Typed AST, verified IR и bytecode. `CompileError` различает source diagnostic и internal verifier invariant. `create_vm(&program)` создаёт предвыделенную блочную VM, а `render(&program, writer)` потоково записывает WAV через VM в переданный `Write`.

При session-based API caller сохраняет `CompileSession` и не передаёт IDs между sessions. Semantic compilation начинается с пустого `SymbolStorage`; typed results следует разрешать до следующей semantic compilation в той же session. Source-level outcomes сохраняют собственные sources и symbols, поэтому их независимые результаты можно удерживать одновременно.

## Структура

```text
linen/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── SPEC.md
├── src/
│   ├── lib.rs
│   ├── main.rs
│   ├── source.rs
│   ├── api.rs
│   ├── diagnostic.rs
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
│   ├── ir/                 # typed DAG, lowering и verifier
│   ├── bytecode/           # typed instructions, codegen и verifiers
│   ├── vm/                 # preallocated block execution
│   ├── dsp/
│   │   ├── mod.rs
│   │   ├── delay.rs
│   │   ├── filter.rs
│   │   ├── noise.rs
│   │   └── oscillator.rs
│   └── render/
│       ├── mod.rs
│       └── wav.rs
├── tests/
│   ├── source.rs
│   ├── cli.rs
│   ├── diagnostics.rs
│   ├── lexer.rs
│   ├── parser.rs
│   ├── sema.rs
│   ├── ir_verify.rs
│   ├── bytecode_verify.rs
│   ├── vm.rs
│   ├── allocations.rs
│   ├── differential.rs
│   ├── properties.rs
│   ├── compatibility.rs
│   ├── audio.rs
│   ├── filters.rs
│   ├── delay.rs
│   ├── feedback.rs
│   ├── wav.rs
│   └── reference.rs
├── test-support/
│   └── reference/
├── fixtures/
│   ├── valid/
│   ├── invalid/
│   └── regression/
├── docs/
│   ├── linen — подготовка к экосистеме.md
│   ├── adr/
│   └── development/
└── .github/
    ├── ISSUE_TEMPLATE/
    └── workflows/ci.yml
```

Текущий production corpus содержит 297 integration + 3 allocation tests: все 300 проходят, 0 ignored. Этап 6 добавляет analytic filter vectors, delay rounding/budget/corruption, feedback recurrence/scopes/origins, generated differential/properties, долгий WAV render и реальные CLI/atomic/repeated-process сценарии. Независимый reference находится только в `test-support` и не использует production VM или DSP как общий oracle. Test-only allocation counter подтверждает 0 heap allocations для steady-state `render_into`/`reset` на oscillator/pan/noise/filter/delay/feedback graphs; production library/binary сохраняют `forbid(unsafe_code)`.

## Разработка по спецификации

- [`SPEC.md`](SPEC.md) — единственный источник правды и полный план этапов.
- [`docs/linen — подготовка к экосистеме.md`](docs/linen%20%E2%80%94%20%D0%BF%D0%BE%D0%B4%D0%B3%D0%BE%D1%82%D0%BE%D0%B2%D0%BA%D0%B0%20%D0%BA%20%D1%8D%D0%BA%D0%BE%D1%81%D0%B8%D1%81%D1%82%D0%B5%D0%BC%D0%B5.md) — архитектурные ограничения и будущая roadmap source libraries, instruments, packages и device artifacts; не текущий список функций.
- [`docs/development/README.md`](docs/development/README.md) — spec-driven workflow.
- [`docs/development/backlog.md`](docs/development/backlog.md) — обоснованные будущие улучшения, включая BUF-001 о PCM16 buffering.
- [`docs/development/task-template.md`](docs/development/task-template.md) — шаблон проверяемой задачи с allowlist.
- [`docs/development/stages/stage-00-foundation.md`](docs/development/stages/stage-00-foundation.md) — объём, traceability и DoD этапа 0.
- [`docs/development/stages/stage-01-syntax.md`](docs/development/stages/stage-01-syntax.md) — объём и приёмка этапа 1.
- [`docs/development/stages/stage-01a-ecosystem-foundation.md`](docs/development/stages/stage-01a-ecosystem-foundation.md) — миграция этапов 0–1 и приёмка 1A.
- [`docs/development/stages/stage-02-types-interpreter-wav.md`](docs/development/stages/stage-02-types-interpreter-wav.md) — контракт, DoD и итоговая приёмка этапа 2.
- [`docs/development/stages/stage-03-ir-bytecode-vm.md`](docs/development/stages/stage-03-ir-bytecode-vm.md) — контракт, подготовительные результаты и DoD этапа 3.
- [`docs/development/stages/stage-04-functions-blocks-pipeline.md`](docs/development/stages/stage-04-functions-blocks-pipeline.md) — контракт этапа 4, результаты подготовки и полный DoD для ручной реализации.
- [`docs/development/stages/stage-05-basic-oscillators-stereo.md`](docs/development/stages/stage-05-basic-oscillators-stereo.md) — контракт этапа 5, историческая подготовка, review-исправления и финальная production-приёмка.
- [`docs/development/stages/stage-05d-polyblep-anti-aliasing.md`](docs/development/stages/stage-05d-polyblep-anti-aliasing.md) — контракт и приёмка явных PolyBLEP-осцилляторов.
- [`docs/development/stages/stage-06-filters-delay-feedback.md`](docs/development/stages/stage-06-filters-delay-feedback.md) — контракт, историческая подготовка, review-исправления и production-приёмка этапа 6.
- [`docs/adr/`](docs/adr/) — архитектурные решения, включая ADR 0004/0005 для IR/block VM, 0007 для function instantiation, 0016 для PolyBLEP и 0008/0017 для этапа 6.
- [`AGENTS.md`](AGENTS.md) — обязательные правила для ИИ-агентов.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — участие человека и делегирование задач агентам.

Изменение языка или внешнего контракта начинается со спецификации. Основной компилятор, VM и DSP пишутся человеком; агентам по умолчанию делегируются тесты, генераторы, ревью и явно разрешённый бойлерплейт. Модульная система, manifest, registry и package CLI не реализуются как часть ранней подготовки.

## Ближайшие этапы

| Этап | Состояние | Результат |
|---|---|---|
| 0. Каркас и правила проверки | Завершён | Diagnostics, тесты, toolchain и CI |
| 1. Lexer, parser и синтаксические diagnostics | Завершён | Разбор Beep-синтаксиса без type checking и звука |
| 1A. SourceMap и явный контекст компиляции | Завершён | Source identity, session, determinism, четыре новых reserved words |
| 2. Типы, наивный интерпретатор и Beep WAV | Завершён | Semantic `check`, Typed AST, `sine`, `run` и PCM16 WAV |
| 3. IR, bytecode и блочная VM | Завершён | Production VM path, allocation harness и documented benchmark baseline |
| 4. Функции, блоки и pipeline | Завершён | Lexical scopes, Typed AST, function inlining, eager roots, origins и expansion limits; 208/208 tests |
| 5. Базовые осцилляторы и стерео | Завершён | Naive oscillators, `gain`/`mix`, `Stereo`/`pan`, interleaved VM/WAV и deterministic noise; 239/239 integration tests |
| 5D. Явный PolyBLEP | Завершён | Отдельные `saw_polyblep`/`square_polyblep`, exact transitions и spectral acceptance; 254/254 integration + 2/2 allocation tests |
| 6. Фильтры, delay и feedback | Завершён | One-pole/RBJ lowpass, static delay с memory budget и feedback; 297/297 integration + 3/3 allocation tests |

Текущий Rust API использует `SourceSpan` с `SourceId`; слова `export`, `package`, `from` и `as` зарезервированы и отклоняются на месте identifiers обычным `E1100`. Следующие этапы начинаются только после отдельной задачи и выполненного DoD предыдущего этапа.

## Лицензия

Проект распространяется по лицензии [MIT](LICENSE). Copyright (c) 2026 Theosov.
