# Руководство для ИИ-агентов

Этот файл задаёт рабочие правила репозитория. Он не расширяет полномочия агента сверх явной задачи пользователя.

## Перед началом

1. Прочитайте [`SPEC.md`](SPEC.md) — единственный источник правды для синтаксиса, семантики и внешних контрактов.
2. Изучите [`docs/development/README.md`](docs/development/README.md), документ текущего этапа и относящиеся к задаче ADR.
3. Для изменений compiler architecture изучите [`docs/linen — подготовка к экосистеме.md`](docs/linen%20%E2%80%94%20%D0%BF%D0%BE%D0%B4%D0%B3%D0%BE%D1%82%D0%BE%D0%B2%D0%BA%D0%B0%20%D0%BA%20%D1%8D%D0%BA%D0%BE%D1%81%D0%B8%D1%81%D1%82%D0%B5%D0%BC%D0%B5.md); его будущие возможности не являются текущим заданием.
4. Повторите требования задачи: объём, allowlist файлов, нецели, критерии приёмки и команды проверки.
5. Проверьте фактическое состояние файлов и тестов, не полагаясь только на документы или предыдущий отчёт.

Документация и идентификаторы в коде пишутся на русском и английском соответственно. Сообщения пользователю — на языке пользователя.

## Текущее состояние

- Этапы 0 и 1 завершены по `SPEC.md` 0.1.1. Реализованы diagnostics, tokens/AST, lexer, parser, parser limits, Unicode/CRLF locations, source renderer и команда `check`.
- Корректирующий этап 1A по `SPEC.md` 0.2.1 завершён: `SourceId`/`SourceFile`/`SourceMap`/`SourceSpan`, line index, явный `CompileSession` и `CheckOutcome`, source-aware diagnostics, детерминированные проверки и reserved words `export`, `package`, `from`, `as`. `SourceId` действителен только в создавшей его `SourceMap`; независимые карты могут выдавать равные ID. Отчёт находится в `docs/development/stages/stage-01a-ecosystem-foundation.md`.
- Этап 2 завершён по `SPEC.md` 0.3.0. Реализованы resolver/type checker, Typed AST с resolved IDs/lifts, `sine`, наивный interpreter, streaming PCM16 WAV, semantic `check` и `run` с atomic publish. Отчёт и DoD находятся в `docs/development/stages/stage-02-types-interpreter-wav.md`.
- Этап 3 завершён по `SPEC.md` 0.4.0. Приняты ADR 0004/0005; lowering, verifiers, codegen, block VM и VM renderer реализованы, naive production interpreter удалён после parity. Все 180 integration tests, allocation-counting harness, общий набор и documented benchmark baseline проходят/зафиксированы. Отчёт находится в `docs/development/stages/stage-03-ir-bytecode-vm.md`.
- Этап 4 завершён по `SPEC.md` 0.5.0. Принят ADR 0007; реализованы lexical scopes, функции, блоки, pipeline, one-time eager args/locals, sharing/fresh state, call origins, per-call Float checks и `FunctionLimits`/`E2106`. Все 208 integration tests, allocation harness для stage-3/4 graphs, общий набор и реальные CLI check/run/atomic-error сценарии проходят. Отчёт и DoD находятся в `docs/development/stages/stage-04-functions-blocks-pipeline.md`.
- Этап 5 завершён по `SPEC.md` 0.6.0. Приняты ADR 0013/0014/0015; реализованы naive phase waveforms, `gain`/`mix`, явный `Stereo`, interleaved frames, equal-power `pan` и explicit-seed SplitMix64 `noise`. Все 239 integration tests и allocation harness проходят, временные заглушки удалены, полный набор и реальные CLI mono/stereo/noise/atomic-error сценарии проверены. Отчёт: `docs/development/stages/stage-05-basic-oscillators-stereo.md`.
- Корректирующий подэтап 5D по `SPEC.md` 0.7.0 и ADR 0016 завершён: добавлены отдельные `saw_polyblep`/`square_polyblep` без изменения naive-осцилляторов; реализованы lowering, точные 2-point PolyBLEP transitions, origins/state/reset, verifiers, independent reference и spectral acceptance. Все 254 integration + 2 allocation tests, общий набор и реальные CLI check/run/WAV/atomic/repeated-process сценарии проходят. Исторический отчёт подготовки и финальная приёмка: `docs/development/stages/stage-05d-polyblep-anti-aliasing.md`.
- Этап 6 завершён по `SPEC.md` 0.8.0 и ADR 0008/0017: реализованы one-pole/RBJ lowpass, static-seconds `delay` с checked memory budget и `feedback` с односемпловой задержкой. Все девять подготовительных заглушек удалены; review-исправления покрыты regression-тестами. Все 297 integration + 3 allocation tests (300 total), общий набор и реальные CLI check/run/WAV/atomic/repeated-process сценарии проходят. Историческая подготовка и финальная приёмка: `docs/development/stages/stage-06-filters-delay-feedback.md`.
- `inspect`, persisted/stable bytecode ABI и module/package infrastructure не реализованы и не входят в этап 3. Не создавайте их без отдельной явной задачи.
- Не начинайте следующий этап без явной задачи и выполненного DoD предыдущего.

## Полномочия и границы изменений

Если задача не содержит allowlist, действует режим **read-only + тесты**: разрешено менять только `tests/`, `fixtures/` и непосредственно необходимый test-support. Для read-only ревью не меняйте ничего.

Если для выполнения задачи нужны другие файлы, остановитесь и запросите расширение allowlist. Явная задача на production-изменение должна перечислять разрешённые файлы или каталоги.

По умолчанию запрещено:

- менять `SPEC.md`, ADR, публичный API или CLI без явного поручения;
- реализовывать production-функциональность, чтобы тест прошёл, если задача была только на тесты;
- добавлять зависимости или повышать toolchain;
- рефакторить соседние модули или форматировать весь репозиторий ради локального изменения;
- удалять, ослаблять, пропускать тесты или добавлять `#[ignore]`;
- увеличивать числовые допуски или массово обновлять snapshots без отдельного обоснования;
- создавать placeholders для будущих этапов, `todo!()`, `unimplemented!()` и достижимые пользователем `unreachable!()`;
- добавлять module/package syntax, manifest parser, registry, network, native plugins или пакетный CLI под видом ранней подготовки;
- делать commit, branch, push или публиковать пакет без явной пользовательской задачи.

Человек пишет основной lexer/parser, type checker, IR, VM, DSP и оптимизации. Агенты преимущественно готовят тесты, fixtures, генераторы, ревью и разрешённый спецификацией бойлерплейт. Полное разделение работ описано в `SPEC.md` §8.

## Spec-driven процесс

1. Сначала сверьте задачу с текущим этапом и пунктами спецификации.
2. При неоднозначной или противоречивой семантике остановитесь и задайте вопрос. Не выбирайте поведение самостоятельно.
3. Наблюдаемое изменение сначала согласуется и попадает в `SPEC.md`; сознательный контрактный break также получает changelog entry.
4. Нетривиальное архитектурное решение фиксируется в отдельном ADR до реализации.
5. Новое требование к завершённому этапу получает отдельный корректирующий stage document; исторические отчёты и результаты проверок не переписываются задним числом.
6. Используйте [`docs/development/task-template.md`](docs/development/task-template.md) для новых агентских задач.
7. Не реализуйте будущие возможности попутно; вынесите их в отдельную задачу.

`docs/SPEC.md` не создавайте: копии спецификации расходятся. Актуальный файл находится только в корне.

## Архитектура и стиль Rust

- Один package с library и binary; новый workspace или crate требует обоснования и ADR.
- `src/lib.rs` — небольшой facade только для реально существующего API.
- `src/main.rs` — аргументы, streams, exit codes и файлы; логика компилятора там не размещается.
- `src/diagnostic.rs` не зависит от parser, VM или CLI.
- Источники имеют явные `SourceId` и логические имена; `SourceSpan` сохраняется через compiler stages. `SourceId` не является глобальным package/module ID и используется только с создавшей его `SourceMap` или её идентичной копией. Независимые карты могут выдавать равные ID; unknown source означает отсутствующий в карте индекс, а не доказанное чужое происхождение.
- Parser, resolver, type checker, lowering и VM не открывают файлы и не читают environment, сеть, системные часы или current working directory.
- Конфигурация, sources, diagnostics и будущие symbol storages принадлежат явной компиляции; глобальные mutable interner/current file/random запрещены.
- Детерминированный output не зависит от абсолютного пути, directory listing, locale или порядка обхода `HashMap`.
- Новые модули появляются вместе с реальной функциональностью и соблюдают направление зависимостей `SPEC.md` §5.4.
- Не используйте глобальные mutable singletons, скрытые fallback и неявный I/O в библиотеке.
- Сохраняйте существующий стиль, не добавляйте шумные комментарии и не оставляйте dead code.
- `unsafe` запрещён настройкой crate. Toolchain зафиксирован в `rust-toolchain.toml`; `Cargo.lock` коммитится.

## Требования к тестам

- Каждый тест ссылается на конкретное требование спецификации в задаче или названии проверки.
- Expected задаётся явно, аналитической формулой или независимым reference, но не проверяемой production-функцией.
- Проверяйте positive, negative и boundary cases.
- Для diagnostics проверяйте код, `SourceId` и primary byte span, а не только наличие ошибки.
- Multi-source tests используют synthetic in-memory sources; одинаковое logical name и одинаковые offsets в разных источниках не должны смешиваться.
- Повторная компиляция проверяется в одном process и в отдельных processes; физический путь не должен попадать в semantic artifacts.
- Для DSP используйте посемпловые сравнения и формулу `abs(actual - expected) <= abs_tol + rel_tol * abs(expected)` из спецификации.
- Не используйте сеть, текущее время, нефиксированный random или внешние аудиофайлы в обычных тестах.
- Каждый исправленный bug получает минимальный regression fixture и тест, который падает на старой версии.
- Если тест выявил production-дефект при задаче «только тесты», оставьте минимальный падающий regression test и сообщите о дефекте, не исправляя ядро.

## Проверки

После узких релевантных тестов запустите общий набор:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

CI должен воспроизводить эти проверки. По мере появления соответствующих suites добавляются `compatibility`, `differential` и `properties`; несуществующие targets не вызываются заранее.

## Definition of Done и отчёт

- Diff ограничен разрешёнными файлами и текущим этапом.
- Нет placeholders, новых ignored/flaky/network-dependent тестов и скрытых fallback.
- Нет преждевременной модульной, пакетной, registry или plugin инфраструктуры.
- Релевантные и общие проверки действительно запущены и прошли.
- README и документация описывают только фактически работающие возможности.
- Новые созданные проверками артефакты удалены, если они не нужны репозиторию.
- В финальном отчёте перечислены изменения, команды с результатами, найденные дефекты и оставшиеся ограничения. Непроверенное явно названо непроверенным.
