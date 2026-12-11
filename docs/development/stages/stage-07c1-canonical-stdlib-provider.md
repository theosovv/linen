# Corrective 7C.1 — Canonical embedded stdlib provider

- Статус: завершён 2026-12-11 по `SPEC.md` 0.14.0 и ADR 0026. Полный debug/release DoD выполнен; следующий этап — 7D.
- Источник требований: `SPEC.md` §4.14, §5.13, §5.16, §6.2, §9 (7C.1), §13–14.
- Связанные ADR: `0026`; дополняет `0022`, заменяет physical path/provider часть `0025`.
- Блокирует: 7D и последующие этапы. Исторические результаты 7C сохраняются и не переписываются.

## 1. Контекст

7C завершён с explicit stdlib sources внутри parent root entry file. Реальный запуск `fixtures/valid/stage-07c/main.ln` выявил, что repository fixture не является самодостаточным CLI project: `stdlib/mixing.ln` приходится копировать в каждый root, а nested modules разрешают одинаковый spelling относительно разных directories. Пользователь выбрал embedded canonical stdlib, root-relative `stdlib/**` и явную ошибку при local duplicate.

## 2. Ожидаемый результат

- `use "stdlib/mixing.ln" as mixing;` работает из entry и nested modules от logical source-set root.
- CLI запускает stdlib consumer из любого physical entry directory без local stdlib copy и filesystem discovery.
- Embedded canonical source детерминирован, версионируется с binary и проходит обычный compiler pipeline.
- Differing local source в reserved `stdlib/**` получает source-free `E2204` и exit `2`; byte-identical canonical regular file допустим, unknown path получает `E2201`.
- In-memory hosts сохраняют explicit supplied-source model; implicit stdlib import/prelude не появляется.

## 3. Объём и allowlist

### Production

- `src/module.rs`: root-relative resolution для quoted paths с префиксом `stdlib/`.
- `src/main.rs`: embedded canonical registry, CLI provider и local conflict detection.
- `src/diagnostic.rs`: стабильный `E2204`.

### Документация и tests

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `tests/**`, `fixtures/**`, `test-support/**` по необходимости.

Другие production files, `src/api.rs`, `src/lib.rs`, Cargo manifests/dependencies/toolchain и содержимое `stdlib/mixing.ln` не меняются.

## 4. Нецели

- `std:` syntax, package manager, manifest, registry и install-path resolution.
- Implicit stdlib imports/prelude, local override и automatic filesystem fallback.
- `ExecutableProgram`/`Engine`, realtime backend, optimizer и canonical DSP migration.
- Переписывание historical 7C verification results или новые DSP/numeric semantics.

## 5. Контракты реализации

1. Только quoted path, начинающийся с `stdlib/`, является root-relative. `./stdlib/...` остаётся importer-relative.
2. CLI registry содержит только `stdlib/mixing.ln` через `include_str!`; embedded source не зависит от cwd/environment/install layout.
3. Весь CLI `stdlib/**` namespace зарезервирован. Byte-identical regular canonical file допустим; differing file, directory, symlink либо local path без embedded counterpart даёт `E2204`; unknown path без conflict — `E2201`.
4. Duplicate detection использует `symlink_metadata` и bounded comparison regular files не более чем на один byte сверх embedded length; host open/read/inspection errors остаются `E5000`.
5. Root-relative modules сохраняют canonical identity, deterministic DFS/SourceIds, cycles, aggregate budgets и cross-source origins.
6. In-memory host явно добавляет stdlib source в logical root; embedded registry принадлежит только CLI host.

## 6. Порядок реализации

1. [x] Согласованы embedded/root-relative/duplicate decisions и production allowlist.
2. [x] Записаны ADR 0026, SPEC 0.14.0, corrective stage/task и compatibility rules.
3. [x] Изменены только три разрешённые production files.
4. [x] Добавлены nested in-memory, direct CLI, physical-root determinism и conflict regressions.
5. [x] Выполнены focused и полный debug/release/static/doctest/rustdoc checks.
6. [x] Фактические результаты и limitations записаны; current status переведён на 7D.

## 7. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| Root-relative `stdlib/**` | Entry и nested module, repeated import, nested entry root | Structural module identity/SourceIds и analytic samples |
| Embedded CLI | Исходный fixture и arbitrary temp root без local stdlib | Точный PCM по independent `f64` recurrence |
| Determinism | Repeated processes, block sizes, разные physical roots | Exact WAV bytes и structural outcomes |
| Reserved namespace | Identical/differing file, directory, symlink, unknown stdlib path | Embedded identity, `E2204`/exit `2`, `E2201`/SourceId/quoted span |
| Compatibility | Прежние non-stdlib imports, in-memory supplied sources | Существующие suites без expected changes |
| Resource/origins | Embedded source limits, parser/sema/lowering и runtime origin | Существующие source-aware contracts |

## 8. Definition of Done

- [x] Исходный пользовательский CLI-сценарий работает без копирования stdlib.
- [x] Entry и nested modules получают один canonical root-relative module.
- [x] Local conflict получает `E2204`, unknown module — `E2201`; output не публикуется при ошибке.
- [x] Physical entry directory не влияет на SourceIds, samples или PCM при отсутствии conflict.
- [x] Explicit import/prelude, in-memory provider, resource budgets и non-stdlib resolution сохранены.
- [x] Полный debug/release/general/compatibility/allocation/static набор прошёл; результаты записаны отдельно от 7C.

## 9. Обязательные команды

```bash
cargo test --test modules --locked
cargo test --test cli --locked
cargo test --test stdlib --locked
cargo test --test diagnostics --locked
cargo test --test compatibility --locked
cargo test --test differential --locked
cargo test --test properties --locked
cargo test --test allocations --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

## 10. Фактические результаты — 2026-12-11

- Изменены только разрешённые production files: `src/module.rs`, `src/main.rs`, `src/diagnostic.rs`. Root-relative `stdlib/**`, embedded canonical CLI source и стабильный `E2204` реализованы; `src/api.rs`, `src/lib.rs` и `stdlib/mixing.ln` не изменялись.
- `tests/modules.rs` содержит 31 test: entry и nested consumer делят `project/stdlib/mixing.ln` с ModuleId/SourceId order `0/1/2`, `./stdlib/**` сохраняет importer-relative behavior, unknown root-relative path получает точный `E2201`/SourceId/quoted span.
- `tests/cli.rs` содержит 40 tests. Исходный `fixtures/valid/stage-07c/main.ln` проходит real `check`/`run` без local stdlib и создаёт 480 000 frames/960 044 bytes. Arbitrary physical roots, repeated processes и block sizes `1/3/128` дают identical WAV; все 480 000 PCM samples совпадают с independent `f64` recurrence точно.
- Byte-identical canonical regular file даёт тот же WAV. Differing regular file, directory и Unix symlink получают `E2204`/exit `2`; unknown local stdlib source также получает `E2204`, missing source без conflict — `E2201`. Failed `--force` run сохраняет прежний output.
- `ErrorCode::StdlibNamespaceConflict` добавлен как `E2204`; diagnostics census содержит 44 уникальных кода. `src/diagnostic.rs` и `tests/diagnostics.rs` синхронизированы.
- Focused modules/cli/stdlib/diagnostics/compatibility/differential/properties/allocation suites прошли. Финальные `cargo test --all-targets --locked` и `cargo test --all-targets --release --locked`: **416 integration + 7 allocation tests (423 total)**, 0 failed/ignored в каждом profile.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked` (1 passed), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked`, `git diff --check` и `git diff --cached --check` успешны.

### Найденные дефекты и решения

- Исходный direct CLI fixture действительно не находил stdlib из-за entry-root provider. Root-relative resolution и embedded provider устраняют дефект без изменения source fixture.
- Первичное strict-duplicate правило конфликтовало с canonical файлом в repository root. По согласованному уточнению byte-identical regular file допустим и использует embedded source; differing/local unknown paths получают `E2204`. Comparison ограничен embedded length + 1 byte.
- Во время работы source fixture был внешне изменён с `render 1ms` на `render 10s`. Изменение сохранено; native fixture и test expectations синхронизированы на 480 000 frames для dual parity.

### Оставшиеся ограничения

- Embedded registry содержит только `stdlib/mixing.ln`; in-memory hosts по-прежнему обязаны явно предоставлять stdlib source в logical root.
- Symlink conflict проверен на Unix через `#[cfg(unix)]`; platform-specific metadata behavior на других hosts не заявляется.
- Timing benchmarks не запускались. Provider change проверен functional/deterministic/resource suites без performance claims.

Все пункты §8 выполнены. Corrective 7C.1 завершён; следующий и только текущий production-этап — 7D по отдельной задаче и allowlist.
