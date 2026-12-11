# Задача corrective 7C.1 — Canonical embedded stdlib provider

## Контекст

- Этап: corrective 7C.1 после завершённого 7C.
- Требования: `SPEC.md` 0.14.0 §4.14, §5.13, §5.16, §6.2 и §9 (7C.1).
- Решение: ADR 0026; physical path/provider часть ADR 0025 заменена.
- Baseline: 7C с historical **410 integration + 7 allocation tests (417 total)** в debug/release.
- SourceMap/resolved IDs/origins/determinism/resources и explicit imports сохраняются.

## Задача

Сделать `use "stdlib/mixing.ln" as mixing;` доступным из entry и nested modules независимо от physical entry directory через root-relative resolution и embedded canonical CLI provider. Local reserved-namespace conflict должен завершаться явной `E2204`.

## Разрешено менять

- `src/module.rs`, `src/main.rs`, `src/diagnostic.rs`;
- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `tests/**`, `fixtures/**`, `test-support/**` по необходимости.

Другие production files, Cargo manifests, dependencies, toolchain и `stdlib/mixing.ln` запрещены. Расширение allowlist требует отдельного согласования.

## Нецели

- `std:` syntax, packages, manifests, registry и install-path lookup.
- Implicit stdlib imports/prelude, local override и automatic filesystem fallback.
- `ExecutableProgram`/`Engine`, realtime, optimizer, new DSP и canonical migration.
- Historical report rewrites, ignored tests и tolerance changes.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Root-relative `stdlib/**` | Entry/nested modules и nested entry root | Canonical ModuleId/SourceIds и analytic samples |
| Embedded CLI provider | Исходный fixture и temp project без local stdlib | Точный PCM по independent recurrence |
| Reserved namespace | Identical/differing file, directory, symlink и unknown path | Embedded identity, `E2204`/exit `2`, `E2201`/SourceId/span |
| Determinism | Repeated processes, block sizes, physical roots | Exact WAV/artifact equality |
| Existing module semantics | Non-stdlib imports, supplied in-memory sources | Прежние contract suites |

## Критерии приёмки

- [x] Реализован только согласованный provider/path контракт.
- [x] Исходный direct CLI fixture работает и даёт точный analytic PCM.
- [x] Nested module resolution и local conflict/unknown diagnostics покрыты.
- [x] Старые valid non-stdlib programs не меняют behavior.
- [x] Полный debug/release/static/doctest/rustdoc DoD прошёл и записан отдельно.

## Обязательные команды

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

## Отчёт об исполнении

Завершено 2026-12-11. Изменены только `src/module.rs`, `src/main.rs`, `src/diagnostic.rs`, разрешённые docs/tests/fixtures. Root-relative stdlib и embedded canonical CLI provider работают; identical regular files допустимы, differing/local unknown conflicts получают `E2204`, missing paths — `E2201`. Добавлены три module и три CLI regressions, diagnostics census расширен до 44 кодов. Исходный direct fixture создаёт 480 000 frames с точным independent PCM. Финальный debug/release aggregate — **416 integration + 7 allocation tests (423 total)**, 0 failed/ignored. Focused/static/doctest/rustdoc/diff checks прошли. Подробности и ограничения записаны в `docs/development/stages/stage-07c1-canonical-stdlib-provider.md`.
