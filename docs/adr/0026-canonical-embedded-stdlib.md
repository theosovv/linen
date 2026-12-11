# 0026. Canonical embedded stdlib и root-relative imports

- Статус: принят для corrective 7C.1.
- Дата: 2026-12-11.
- Связанные документы: `SPEC.md` 0.14.0 §4.14, §5.13, §5.16, §6.2 и §9 (7C.1); ADR 0022 и 0025.

## Контекст

ADR 0025 требовало физическое присутствие `stdlib/mixing.ln` в parent root entry file и importer-relative resolution. Поэтому существующий `fixtures/valid/stage-07c/main.ln` нельзя запустить напрямую: CLI ищет `fixtures/valid/stage-07c/stdlib/mixing.ln`, хотя canonical source находится в repository root. Nested modules дополнительно разрешали тот же import относительно своего каталога, а не logical source-set root.

Это удобно для явного minimal source set, но не для стандартной библиотеки. Требуется сохранить explicit import и детерминированный provider boundary, убрав копирование canonical stdlib в каждый project root. ADR 0025 остаётся действующим для Kernel/numeric decisions, source algorithms, shadowing и migration gates; заменяются только physical stdlib location и path/provider rules.

## Варианты

1. **Сохранить per-project copies.** Не решает пользовательский сценарий и закрепляет зависимость canonical stdlib от entry directory.
2. **Automatic filesystem search.** Поиск в parent directories, current working directory, environment или install paths создаёт скрытые inputs и зависимость semantics от host layout.
3. **Local override поверх embedded fallback.** Сохраняет запуск без copies, но одинаковый `stdlib/**` путь молча получает разные algorithms в зависимости от наличия локального файла.
4. **Отдельный `std:` namespace.** Устраняет collisions, но требует новой path syntax и миграции только что принятого public layout.
5. **Embedded canonical sources и root-relative `stdlib/**`.** Сохраняет существующий explicit syntax, убирает filesystem discovery и делает canonical source identity независимой от entry location.

## Решение

Выбран вариант 5. Варианты 1–4 отклонены для текущего corrective stage.

### Root-relative module identity

- Import, чей quoted path начинается с `stdlib/`, разрешается от logical source-set root из entry и из любого nested module. Остальные imports остаются importer-relative по ADR 0022.
- `stdlib/mixing.ln` обозначает один canonical `ModuleId` независимо от importer. Root normalization, module-count/depth/source/token/AST budgets, cycle checks, deterministic DFS и SourceIds применяются без исключений.
- Путь `./stdlib/mixing.ln` не получает специального статуса: префикс `stdlib/` проверяется в исходном quoted path до normalization. Явный root-relative spelling остаётся видимым в source.
- In-memory `ModuleSourceSet` по-прежнему получает stdlib sources явно от host. Компилятор не добавляет sources сам и не выполняет filesystem/environment/current-directory I/O.

### Canonical embedded CLI provider

- CLI содержит canonical stdlib sources через compile-time `include_str!`; начальный registry содержит только `stdlib/mixing.ln`.
- При import `stdlib/**` CLI не ищет source в parent directories, current working directory, environment или install paths. Известный canonical path получает embedded content независимо от physical entry location.
- Весь `stdlib/**` namespace зарезервирован CLI для canonical stdlib. Byte-identical regular file canonical module допустим и игнорируется в пользу embedded source. Differing regular file, directory, symlink либо любой local path без embedded counterpart конфликтует с embedded namespace и даёт source-free `E2204` с exit code `2`. Local override и silent precedence отсутствуют.
- Unknown `stdlib/**` path без local conflict получает обычный source-aware `E2201`. Embedded sources проходят те же aggregate resource limits и parser/sema/lower/verify stages, что supplied sources.
- CLI duplicate detection использует `symlink_metadata`, поэтому directories, symlinks и broken symlinks получают conflict без следования по ссылке. Regular canonical file читается не более чем на один byte сверх embedded length и сравнивается с canonical bytes; differing/invalid content получает `E2204`, host open/read/inspection failures — `E5000`.

### Imports и alternatives

- Explicit `use "stdlib/mixing.ln" as mixing;` обязателен. Prelude остаётся builtin-only; stdlib functions не добавляются в него.
- Local stdlib override запрещён. Альтернативные algorithms выбираются другими explicit module paths вне reserved `stdlib/**` namespace либо будущими явными profiles.
- Stdlib продолжает версионироваться с Core. Package manager, registry, manifest и stable binary ABI не добавляются.

## Последствия

- Существующий `fixtures/valid/stage-07c/main.ln` и entry files в произвольных directories работают через CLI без копирования stdlib.
- Прежние projects с differing local `stdlib/**` получают явный `E2204` вместо загрузки local source. Byte-identical canonical regular files остаются допустимыми и используют embedded content. Это intentional compatibility break, требующий SPEC/changelog и regression tests.
- Source text, logical ModuleId/SourceId assignment, origins, samples и PCM не зависят от physical entry directory при отсутствии conflict.
- In-memory hosts сохраняют прежний explicit supplied-source contract; embedded registry принадлежит CLI host, а не compiler global state.
- ADR 0025 заменяется только в части physical stdlib location/provider. Native/source baselines, numeric profile и shadowing сохраняются.

## Проверка

- Исходный CLI `run fixtures/valid/stage-07c/main.ln` успешно создаёт WAV без local stdlib; independent `f64` recurrence даёт точный PCM.
- Entry files в разных physical directories и nested in-memory modules используют один root-relative canonical module с deterministic SourceIds/artifacts.
- Byte-identical canonical file успешно использует embedded source; differing file/directory/symlink в reserved `stdlib/**` получает `E2204` и не публикует output; unknown path получает `E2201` с точным quoted span.
- Repeated CLI processes, block sizes, compatibility, differential, properties, allocation и полный debug/release/static/doctest/rustdoc набор проходят.
