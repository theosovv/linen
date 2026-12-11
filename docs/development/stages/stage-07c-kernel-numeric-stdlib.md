# Этап 7C — Kernel/numeric/stdlib decision gate

- Статус: завершён 2026-12-11 по `SPEC.md` 0.13.0 и ADR 0024/0025. Полный debug/release DoD выполнен; следующий этап — 7D.
- Источник требований: `SPEC.md` §4.5, §4.14, §5.13–§5.16, §7, §9 (7C), §10.2 и §13–14.
- Связанные ADR: `0024`, `0025`; дополняются `0003`, `0006`–`0009`, `0013`–`0017`, `0019`, `0022`.
- Базовый этап 7B завершён; его historical report фиксирует 395 integration + 6 allocation tests (401 total). Непосредственный pre-change run на HEAD фактически суммируется как 397 + 6 = 403, 0 failed/ignored; расхождение отмечено ниже без переписывания истории.
- Блокирует: 7D и последующие этапы; canonical migration/deletion относятся к 7G.

## 1. Контекст

Minimal modules и structured graph construction уже работают, но source stdlib требует явных решений о numeric representation, primitive ownership, naming и acceptance. Этап 7C является design/verification gate с небольшим реальным source slice. Он не разрешает big-bang migration или удаление native builtins.

Пользователь утвердил `f64` phase/fused oscillator-PM Kernel, `stdlib/mixing.ln` с `gain`/`mix`, source-order user-function shadowing builtins и узкий production allowlist `src/sema/check.rs`.

## 2. Ожидаемый результат

- ADR 0024 выбирает phase/numeric/conversion/reset/error/deterministic-profile semantics без `f64 → f32` phase narrowing.
- ADR 0025 и `docs/development/dsp-inventory.md` классифицируют каждый существующий builtin/core primitive и задают migration acceptance.
- `stdlib/mixing.ln` экспортирует работающие `gain`/`mix` и загружается обычным explicit `use` без implicit prelude/resolver.
- Пользовательская function может следовать за builtin prelude name и shadow его после declaration; native builtins остаются baseline.
- Independent analytic/native/source/graph/partition/reset/nonfinite/allocation/CLI checks подтверждают initial slice.
- Status documentation и фактические результаты обновлены только после полного DoD.

## 3. Объём и allowlist

### Документация и source stdlib

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`, `stdlib/**`.

### Production

- `src/sema/check.rs`: удалить только builtin-name rejection и разрешить unqualified user function перед builtin fallback после declaration.

Основные compiler/VM/DSP algorithms не меняются. Другие `src/**`, Cargo manifests/dependencies/toolchain запрещены.

### Tests и fixtures

- `tests/**`, `fixtures/**`, `test-support/**` по необходимости.

## 4. Нецели

- Удаление builtins, canonical switch, mass source DSP migration и optimizer.
- `Phase`, generic numeric types, `f64` signals и source ownership oscillator/filter/noise state.
- PM/ADSR/event/voice/probe implementations или placeholders их API.
- `ExecutableProgram`/`Engine`, device backend, `render`/`play`/`inspect`.
- Package/registry/manifest infrastructure, automatic stdlib resolver и implicit stdlib prelude.
- Новые dependencies/toolchain, ignored tests, tolerance increases и historical report rewrites.

## 5. Контракты реализации

1. Канонический profile `core-portable`: frontend `Float = f64`, audio `Sig = f32`, oscillator phase/intermediates `f64`, существующие filter/delay/feedback representations сохраняются.
2. Phase — периоды `[0,1)`, output-before-update, `f64(freq) / f64(sample_rate)`, Euclidean wrap. Fused PM в 8B использует `f64` angle/modulation и один final `f32` conversion по ADR 0024.
3. `stdlib/mixing.ln` содержит только реальные `gain(input, amount) = input * amount` и `mix(a,b,balance) = a * (1-balance) + b * balance`.
4. Imports используют `use "stdlib/mixing.ln" as mixing;` от logical source root. Prelude остаётся builtin-only, stdlib версионируется с Core.
5. Function declaration с builtin name допустим. Own body/earlier declarations видят builtin, последующие unqualified calls — пользовательскую function; qualified calls используют exports. Duplicate пользовательских declarations сохраняют `E2000`.
6. Source/native `gain`/`mix` дают одинаковые primitive NodeOps/resources и exact same-target samples/errors. Дополнительные user-call argument roots сохраняют обычную eager semantics.
7. Alternatives выбираются explicit imports/profiles без monkey-patching. Native deletion требует отдельной 7G задачи после numeric/performance acceptance.
8. ADSR/events/voices/probes получают только layer/primitive responsibility contract, без future-stage implementation.

## 6. Порядок реализации

1. [x] Прочитаны SPEC/current stage/direction ADR и фактические descriptors/DSP/lowering/module/tests.
2. [x] Согласованы numeric/stdlib/shadowing решения и allowlist.
3. [x] Записать SPEC 0.13.0, ADR 0024/0025, inventory, stage/task и compatibility expansion.
4. [x] Изменить только `src/sema/check.rs`; добавить `stdlib/mixing.ln` и fixture.
5. [x] Добавить shadowing/source/native/analytic/module/error/partition/reset/allocation/real-CLI tests.
6. [x] Выполнить focused и полный debug/release/static/allocation/compatibility набор.
7. [x] Записать фактические counts/results/limitations и перевести current status на 7D только при полном DoD.

## 7. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| ADR 0024 numeric | Current oscillators сохраняют vectors; future PM gate полностью определён | Существующие analytic formulas и review запрещённого narrowing |
| Inventory §5.13 | Все 15 builtins + arithmetic/lift/stereo/output/feedback | Descriptor/NodeOp census и usage paths |
| Shadowing §4.5 | Builtin до/внутри declaration, user после, qualified import, duplicate users | Typed call variants, exact spans и явные samples |
| `gain`/`mix` | Ordinary values, balance `-1/0/0.5/1/2`, sharing/fresh state | Explicit arithmetic и independent sine formula |
| Native/source | Same NodeOps/resources/samples/PCM/first error | Existing native sugar как baseline плюс analytic oracle |
| Modules/determinism | Explicit import, no implicit stdlib, supplied permutations/repeated process | Structural equality и exact SourceIds/diagnostics |
| Runtime | Blocks `1/3/64/128/256`, variable partitions, reset/debug stripping | Repeated exact samples и unchanged diagnostic |
| Allocation/resource | Steady-state render/reset, register/state equality | Thread-isolated allocation counter и descriptor counts |
| CLI | Real check/run/WAV/repeated process на temporary source root | Independently decoded PCM и analytic values |
| Compatibility | Весь прежний corpus; only former builtin-name errors расширены | Старые valid expected без изменений |

Analytic transcendental audio использует `2e-5 + 2e-5 * abs(expected)`. Native/source arithmetic, graph/resource counts, state/frame indices, partitions/reset и PCM сравниваются точно. Performance acceptance определяется inventory; никакие незапущенные benchmarks не заявляются.

## 8. Definition of Done

- [x] Каждый существующий DSP primitive занесён в inventory и классифицирован по §5.13.
- [x] Для каждого source candidate заданы native baseline, independent oracle, numeric exactness/tolerance, state/reset/error contract и performance method.
- [x] Принят ADR 0024; неявный `f64 → f32` phase narrowing запрещён.
- [x] Определены `stdlib/mixing.ln`, naming/import/prelude/Core versioning, explicit alternatives и backend profile policy.
- [x] Определены primitive responsibilities ADSR/events/voices/probes без hidden runtime hacks.
- [x] Реальный importable `gain`/`mix` slice и fixtures существуют; native paths не удалены.
- [x] Shadowing expansion и вся observable contract history записаны в SPEC/CHANGELOG.
- [x] Нет deletion diffs, placeholders, ignored tests или empty stdlib modules.
- [x] Focused/general/compatibility/differential/properties/allocation и debug/release/static/doctest/rustdoc checks фактически прошли.

## 9. Обязательные команды

```bash
cargo test --test stdlib --locked
cargo test --test oscillators --locked
cargo test --test modules --locked
cargo test --test cli --locked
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

- До изменений `cargo test --all-targets --locked` завершился успешно. Прямой подсчёт suite summaries даёт **397 integration + 6 allocation tests (403 total)**, 0 failed/ignored. Это на два integration tests больше historical 7B записи **395 + 6 = 401**; причина исторического расхождения не устанавливалась и старый report не изменялся.
- Приняты ADR 0024/0025 и SPEC 0.13.0. Добавлены `docs/development/dsp-inventory.md`, текущие stage/task documents и ADR index links. Inventory покрывает все 15 builtins, arithmetic/lift/static topology, erased structured construction, feedback, output и host boundary.
- В `src/sema/check.rs` удалён builtin-name rejection; unqualified resolution сначала использует уже объявленную пользовательскую function, затем builtin. Qualified source exports и duplicate пользовательских declarations сохраняют прежние rules. Другие production files не изменены.
- Добавлены реальные `stdlib/mixing.ln::{gain,mix}` и source/native fixtures. Прежние invalid same-name fixtures перемещены в `fixtures/valid/` без изменения их source и включены в compatibility suite.
- `tests/stdlib.rs` содержит 12 tests: independent analytic audio, exact native/source NodeOp/register/state/sample/WAV equality, явные signed/zero `gain` vectors, balance `-1/0/0.5/1/2`, sharing/fresh state на четырёх независимых oscillator states, source-order/body shadowing, duplicate/value rules, explicit import/prelude, nonfinite code/SourceId/span/frame для `gain` и `mix`, repeated/supplied-source behavior, partitions `1/3/64/128/256`, variable blocks, reset и debug stripping.
- Добавлены один real CLI test и один thread-isolated allocation test. CLI выполняет check/run на временном source root с настоящим stdlib, сравнивает независимые processes/block sizes и требует точного PCM от независимой `f64` phase recurrence и `f32` mixing formula. Allocation scenario подтверждает 0 allocations для measured stdlib render/reset path.
- Focused aggregate включал stdlib (12), oscillators (11), filters (10), PolyBLEP (12), functions (26), CLI (37), compatibility (12), allocations (7), modules (28), differential (10) и properties (9); все прошли.
- Финальный `cargo test --all-targets --locked` и `cargo test --all-targets --release --locked`: **410 integration + 7 allocation tests (417 total)**, 0 failed/ignored в каждом profile.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked` (1 passed), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` и `git diff --check` успешны.

### Найденные дефекты

Production-дефектов в существующем коде не обнаружено. При подготовке tests исправлены две ошибки самих tests: missing reference после move результата компиляции и неверный initial expected `E2001` вместо contract-correct `E2102` для unknown alias в callee position. Variable partitions дополнительно ограничены configured maximum block size до запуска.

После code review закрыты три acceptance/documentation пробела: добавлены явные signed/zero `gain` vectors, source/native nonfinite errors для input и amount на всех required block sizes и stateful sharing/fresh-state scenario; analytic CLI PCM переведён на точное сравнение с независимой `f64` phase recurrence; устаревшее `builtin function collision` удалено из §4.14. Дополнительные тесты и повторный полный debug/release DoD прошли.

### Оставшиеся ограничения

- Timing benchmarks не запускались и не заявляются. Initial performance evidence ограничено identical primitive graph/register/state footprint и measured zero-allocation scenario; M-perf обязателен для будущего отличающегося implementation и 7G switch.
- `core-portable` — accepted numeric/profile policy без нового CLI selector или placeholder metadata. PM, ADSR, events, voices и probes не реализованы.
- `Phase`, generic numeric types, source oscillator/filter/noise ownership и native deletion не выполнялись. Native `gain`/`mix` остаются compatibility baseline.
- Stdlib не имеет special resolver или implicit prelude: host/source set обязан предоставить `stdlib/mixing.ln` от logical root.

Все пункты §8 выполнены. Этап 7C завершён; следующий и только текущий production-этап — 7D по отдельной задаче и allowlist.
