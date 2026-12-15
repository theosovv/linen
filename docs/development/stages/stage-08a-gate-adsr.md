# Этап 8A — Gate и ADSR

- Статус: **завершён 2026-12-15** по `SPEC.md` 0.28.0; functional, resource, backend и performance acceptance зелёные. Следующий этап — 8B по отдельной задаче и allowlist.
- Источник требований: `SPEC.md` 0.25.0 §4.8.7, §4.11, §5.13, §6.2, §7.11–§7.12, §9 (8A), §10; актуальные уточнения 0.26.0–0.28.0.
- Связанные ADR: 0009, 0025, 0030, 0037, 0038, 0039, 0040, 0041, 0042, 0043 и 0044.
- Точный task/allowlist: `docs/development/tasks/stage-08a-gate-adsr.md`.
- Блокирует: 8B и все последующие этапы.

## Контекст

7G.6 завершил source-only Kernel и оставил общие typed execution, atomic record feedback и supported Cranelift adapter. До 8A точные gate/envelope semantics отсутствовали. Пользователь выбрал `Bool + runtime Sig`, linear full-time transitions, invalid-parameter errors и segment snapshots, а также делегировал только документы, тесты/oracle и scaffold.

## Ожидаемый результат после полного 8A

`stdlib/envelopes.ln::adsr(Bool, Sig, Sig, Sig, Sig): Sig` вычисляет линейную огибающую с sample-accurate rising/falling gate, Attack/Decay/Sustain/Release, полным временем нового segment после прерывания, checked snapshots, zero/equal segment handling, deterministic reset и independent envelope state на каждый вызов/Engine. Общий `ensure(Bool): Bool` поддерживает source-domain diagnostics на reference VM и compiled adapter. Одна нота и повторный trigger проходят analytic vectors, partitions и полный root/adapter DoD.

## Объём текущего slice

- Детализированные SPEC/ADR/task/stage/changelog documents.
- Независимая `test-support/reference/envelope.rs` state machine и analytic vectors.
- Source-level `tests/envelopes.rs`, allocation/backend/CLI coverage и `fixtures/valid/stage-08a/one-note.ln`.
- Mechanical `AdsrState` в `stdlib/envelopes.ln`, регистрация module в `tests/common/mod.rs` и embedded CLI registry `src/main.rs`.

Разрешены ровно две заглушки: отсутствующий production `ensure` и отсутствующий exported `adsr`. Подробный allowlist и запреты находятся в task document.

## Нецели текущего slice

- Заявка production Gate/ADSR или завершение 8A.
- Реализация compiler/VM/backend алгоритмов агентом, fake DSP output и скрытие expected failures.
- PM/events/voices/probes, exponential curves, MIDI и 8B+.

## Контракты реализации

1. Все numeric parameters проверяются каждый frame в порядке signature; durations ограничены `2^53 / sample_rate`, sustain — `[0,1]`.
2. Snapshot фиксируется на входе в соответствующий segment; invalid новое значение всё равно ошибка.
3. Rising/falling начинают Attack/Release с current level; новый moving segment длится полное заданное время.
4. Position-based formula `start + (target-start)*(position/duration)` исключает cumulative-rate boundary drift. Target наступает через `ceil(duration)` frames; instantaneous transitions разрешаются до output.
5. `ensure(false)` получает `E4001` с exact origin/frame; poison/reset и atomic record state protection сохраняются.
6. Source algorithm не получает native ADSR path, host callbacks или runtime graph reconstruction.

## Порядок полной реализации после scaffold

1. [x] Реализовать общий `Ensure` и его verifiers/error mapping во всех execution paths.
2. [x] Реализовать source ADSR и устранить последнюю документированную заглушку.
3. [x] Завершить ADSR-specific CLI/backend/resource/performance matrix и необходимые malformed cases.
4. [x] Выполнить полный DoD, записать фактические результаты и только затем изменить статус этапа.

## Матрица проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| One-note lifecycle | Explicit frames 0/1/256/512/768/1024/1280/4096 при 8192 Hz | Дроби и independent `Adsr` |
| Interruption | Attack/Decay falling, Release rising, full-time restart | Fixed gate sequences/state machine |
| Boundaries | Fractional duration, zero A/D/R, equal endpoints, signed zero | Direct position formula/sample map |
| Validation | Каждый parameter/domain/over-limit, late unused invalid, error priority | Independent validation errors и literal spans |
| Snapshots | Mid-segment control change не меняет recurrence | Phase-driven values и independent snapshots |
| Compatibility | Reset/partitions/shared/fresh/two Engines/optimizer/debug | Bitwise output/PCM и exact diagnostics |
| Kernel/backend | Ensure positive/negative/malformed/VM/safe/Cranelift | Explicit condition/errors и common runtime contract |
| Resources/hosts | Exact/over budgets, zero allocations, embedded CLI/WAV | Independent sizes/PCM/allocation counter |

## Definition of Done полного 8A

- [x] Обе заглушки удалены; source `adsr` и общий `ensure` работают end-to-end без native ADSR.
- [x] One-note, retrigger/interruption, zero/fractional/equal boundary vectors проходят.
- [x] Validation/snapshot/error origins/state protection проверены для всех параметров.
- [x] Reset, partitions, fresh/shared/two Engines, None/Baseline, debug stripping и poison/reset проходят.
- [x] Reference VM/safe/Cranelift, offline/fake-device и embedded CLI сохраняют samples/PCM/diagnostics.
- [x] Checked resources и zero steady-state allocations подтверждены.
- [x] Performance evidence проходит required A/A и same-source gates.
- [x] Полный root/adapter debug/release/static/doctest/rustdoc corpus зелёный без ignored tests.
- [x] Performance gate и полный DoD завершены; следующий этап — 8B.

## Обязательные команды

Подготовительные команды и будущая production-матрица перечислены в task document. Минимальный финальный набор:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
cargo fmt --check --manifest-path backends/frame-kernel-cranelift/Cargo.toml
cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked
cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked
```

## Фактические результаты preparatory slice

### Изменённые файлы

- Нормативные и current-state documents: `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`, `docs/adr/README.md`, `docs/development/README.md`, `docs/development/dsp-inventory.md`.
- Новые решения и задачи: `docs/adr/0041-source-linear-adsr-position-segments.md`, этот stage document и `docs/development/tasks/stage-08a-gate-adsr.md`.
- Source scaffold/provider: `stdlib/envelopes.ln`, `src/main.rs`, `tests/common/mod.rs`.
- Independent oracle/tests: `test-support/reference/envelope.rs`, `test-support/reference/mod.rs`, `tests/envelopes.rs`, `tests/allocations.rs`, `tests/cli.rs`, `fixtures/valid/stage-08a/one-note.ln`.
- Adapter coverage: `backends/frame-kernel-cranelift/tests/parity.rs`, `backends/frame-kernel-cranelift/tests/allocations.rs`.

Diff остался внутри согласованного allowlist. Dependencies, toolchain, CI, public compiler/IR/VM implementation и historical reports не изменялись.

### Проверки и totals

| Команда | Фактический результат |
|---|---|
| `cargo test --test envelopes --locked` | **3 passed, 11 expected failed, 0 ignored** из 14 |
| `cargo test --test allocations --locked` | **12 passed, 1 expected failed, 0 ignored** из 13 |
| `cargo test --test cli --locked` | **51 passed, 1 expected failed, 0 ignored** из 52 |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test parity --locked` | **10 passed, 1 expected failed, 0 ignored** из 11 |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --test allocations --locked` | **2 passed, 1 expected failed, 0 ignored** из 3 |
| `cargo test --all-targets --no-fail-fast --locked` | **558 passed, 13 expected failed, 0 ignored = 571 total** |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --no-fail-fast --locked` | **23 passed, 2 expected failed, 0 ignored = 25 total** |
| `cargo fmt --all -- --check` / adapter `cargo fmt --all --manifest-path ... -- --check` | PASS |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| `cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings` | PASS |
| `cargo test --doc --locked` | 1 passed, 0 failed/ignored |
| `cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked` | 0 tests, PASS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked` | PASS |
| `git diff --check` | PASS |

Обычные `cargo test --all-targets` останавливаются на первой ожидаемой заглушке. `--no-fail-fast` использован только для полного preparatory census; ни один test не пропущен и не ослаблен. Release и performance runs не выполнялись, поскольку production implementation отсутствует.

### Independent oracle и ожидаемые failures

Три passing tests в `tests/envelopes.rs` проверяют independent state machine: явную one-note последовательность и повторный trigger, integer/fractional boundaries без rate drift, validation до state update и нормализацию `-0`. Все **555 прежних root tests** продолжают проходить; `558 = 555 + 3` подтверждает отсутствие прежних root regressions.

Root содержит 13 ожидаемых failures:

- девять ADSR tests в `tests/envelopes.rs` получают `E2102 unknown module member adsr` на `envelopes.adsr`;
- два `ensure` tests получают `E2102 unknown function ensure` либо ожидают последующий type/runtime contract после устранения этой заглушки;
- один root allocation test и один embedded CLI test получают тот же отсутствующий `envelopes.adsr`.

Adapter содержит два ожидаемых ADSR failures: общий parity workload и новый compiled allocation test. Остальные 23 adapter tests проходят. Эти результаты достигают ровно двух документированных заглушек и не являются accepted production failures.

Во время подготовки был исправлен дефект самих tests: исходный тестовый sample rate 1024 Hz отклонялся существующим `RenderConfig` диапазоном `8000..=384000`. Векторы перенесены на 8192 Hz с двоично точными длительностями `0.03125/0.0625/0.03125`; sample boundaries и analytic levels сохранены. Production defects вне отсутствующей 8A функциональности не обнаружены.

### Оставшиеся ограничения и следующая работа

`stdlib/envelopes.ln` содержит только private `AdsrState`; exported `adsr` отсутствует. Поэтому ADSR numeric production vectors, backend parity, allocations, CLI WAV и performance фактически ещё не проверены — соответствующие tests ожидают реализации. Общий `Ensure` реализован и его проверки зелёные.

Следующая работа перечислена в task document: написать source `adsr`, завершить ADSR-specific acceptance и затем выполнить полный debug/release/performance DoD. **8A не завершена и 8B не разблокирована**.



## Приёмка implementation slice `Ensure`

### Реализация и найденные дефекты

`Ensure` реализован через builtin descriptor, Typed lowering, IR, bytecode, verifiers, reference VM, `FrameKernelIr`, safe interpreter и Cranelift. `CheckFailed` содержит bytecode instruction либо kernel operation и absolute frame; render преобразует его в `E4001` с полным `ensure` primary и inner-to-outer origins. Realtime monitor сохраняет и восстанавливает тот же structured error.

Проверка начальной реализации выявила и исправила:

- `src/bytecode/codegen.rs` возвращал `condition` в `ValueRegisters` вместо allocated `dst`;
- `src/kernel/verify.rs` ошибочно проверял destination как уже инициализированный input;
- Cranelift не имел `KernelOp::Ensure` и failure-code mapping;
- `instruction_output` не возвращал predicate result `Ensure`;
- существующие inventory tests требовали обновления с 27 до 28 descriptors.

Форматирование начального diff приведено к общему стилю без изменения семантики.

### Проверки и totals

| Профиль | Root | Adapter |
|---|---:|---:|
| Debug | **570 passed + 11 ADSR-only expected failed = 581**, 0 ignored | **25 passed + 2 ADSR-only expected failed = 27**, 0 ignored |
| Release | **570 passed + 11 ADSR-only expected failed = 581**, 0 ignored | **25 passed + 2 ADSR-only expected failed = 27**, 0 ignored |

Отдельные `Ensure` suites подтверждают:

- source true/false и Bool output type diagnostic, exact `E4001` code/SourceId/primary span/frame;
- allocated `dst`, unknown/uninitialized predicate registers, IR/kernel Bool type и initialization checks;
- eager lazy fallback, отсутствие CSE/removal checked operations и сохранение первого diagnostic;
- VM/safe/Cranelift samples, partial output, structured errors и diagnostic equality в `None`/`Baseline`, включая `CheckFailed` на frame 50;
- realtime error round-trip, zeroed output, stop/reset и исходный span;
- zero steady-state allocations для successful/error/reset paths в reference VM и compiled kernel.

`cargo fmt --check`, Clippy с `-D warnings`, doctests, rustdoc и `git diff --check` проходят для root и adapter. Полный corpus запускался с `--no-fail-fast` для census; ни один test не пропущен и не ослаблен. Performance benchmarks не запускались в этом slice.

**Implementation slice `Ensure` завершён.** Оставшиеся failures относятся только к отсутствующему exported `adsr`; 8A и 8B статусы не меняются.



## Реализация source `adsr`

`stdlib/envelopes.ln` реализует публичную сигнатуру `adsr(Bool, Sig, Sig, Sig, Sig): Sig` без новых Kernel operations. Каждый вызов создаёт один fresh record-feedback group с полями `stage`, `previous_gate`, `level`, `start`, `target`, `position`, `duration`.

- `seconds_to_samples` выполняет finite/domain/exact-position checks и переводит seconds в samples один раз для Attack/Decay/Release. Parameters проверяются каждый frame, values нормализуют `-0` в `+0` и фиксируются на входе в соответствующий segment.
- Стадии имеют именованные constants `IDLE`, `ATTACK`, `DECAY`, `SUSTAIN`, `RELEASE`. Для каждого segment `fresh` и `skip` вычисляются один раз и используются всеми его полями. Record-значения не связываются локальными `let`, поэтому graph-construction evaluator не пытается вычислить runtime `previous`.
- `active`, `next_frame` и `reached` вычисляются один раз для advance. Level использует `start + (target-start)*(position/duration)` без cumulative rate accumulation. Target наступает через `ceil(duration)` frames; следующий segment входит на boundary frame.
- `step(checked_sample, next)` выполняет checked final `narrow` и атомарно коммитит state. Previous gate обновляется только после успешного frame.
- VM, safe interpreter, Cranelift, offline/fake realtime и embedded CLI сравниваются с independent `test-support/reference/envelope.rs`.

Во время реализации исправлены: numeric literals в `U64` comparisons, повторное связывание `next_position`, запись `previous.previous_gate`, record-local значения в graph-construction evaluator, слишком большой test block и тестовый gate с недетерминированным относительно его частоты wrap boundary. Последний заменён на `phase(46.875)` с точным периодом 1024 при 48 kHz.

Последующий refactor убрал повторные `enter_*`/`advance_*`: validation вынесена в `seconds_to_samples`, стадии получили именованные constants, `fresh`/`skip` и `active`/`next_frame`/`reached` вычисляются один раз для соответствующего перехода. Перед refactor добавлены semantic tables для sub-sample/integer/fractional durations, отсутствия peak-sample, latched sustain и Decay/Release snapshots. Diagnostic origins перенесены в `seconds_to_samples`; tests отдельно проверяют `ensure_finite32(input)`, `ensure(value >= 0)` и `ensure(samples <= 9007199254740992)`.

### Functional acceptance

| Проверка | Результат |
|---|---|
| `tests/envelopes.rs` | **19/19** one-note/full-cycle/interruption/zero/equal/validation/snapshot/reset/partition/Engine checks |
| `tests/cli.rs` | **52/52**, включая embedded ADSR WAV и repeated process |
| `tests/allocations.rs` | **14/14**, включая ADSR zero-allocation render/reset |
| Adapter parity | **12/12**, включая ADSR и `Ensure` |
| Adapter allocations | **4/4** |
| Offline/fake realtime | 8192 samples совпадают с independent ADSR oracle |
| Root debug/release | **589/589**, 0 failed/ignored |
| Adapter debug/release | **27/27**, 0 failed/ignored |

`cargo fmt --check`, Clippy с `-D warnings`, doctests и rustdoc проходят для root и adapter. Performance acceptance фиксируется отдельным следующим разделом после завершения benchmark.



## Performance acceptance после scalar refactor

### Graph/resource deltas

| Метрика | До refactor | После refactor | Сокращение |
|---|---:|---:|---:|
| `None` nodes | 784 | 330 | 57.9% |
| `None` instructions | 785 | 331 | 57.8% |
| `None` working bytes | 6601 | 3515 | 46.8% |
| `Baseline` nodes | 551 | 249 | 54.8% |
| `Baseline` instructions | 548 | 246 | 55.1% |
| `Baseline` working bytes | 4745 | 2875 | 39.4% |

Общие `seconds_to_samples`, `fresh`/`skip` и `active`/`next_frame`/`reached` устранили повторные вычисления. Source сократился с 365 до 235 строк. VM/safe/Cranelift/independent oracle parity сохраняется для 30/30 workload/mode rows.

### Измеренные timings

Полный benchmark выполнен на рабочем дереве после refactor с CPU affinity `taskset -c 8`, Rust 1.99.1, Linux x86-64, AMD Ryzen 9 7945HX, 48 kHz/128 frames, 5 warmup/31 measured series и 256 warmup/4096 stress blocks. Commit/tree, lockfiles и graph hashes зафиксированы в benchmark output; accepted historical baselines не используются как current-HEAD numbers.

| Workload/mode | Engine block | Offline 200 ms |
|---|---:|---:|
| ADSR `None` | 19.563 µs | 1516.194 µs |
| ADSR `Baseline` | 25.360 µs | 1778.589 µs |
| Stress `None` p50/p99 | 471.362/563.972 µs | 35.465 ms |
| Stress `Baseline` p50/p99 | 470.177/587.721 µs | 39.856 ms |

Оба absolute stress budgets пройдены. Эти timings отражают текущее окружение и не используются для заявления улучшения относительно прежних runs.

### No-go: required A/A и same-source regression

Required `Baseline` Engine A/A — **8.226% block / 9.587% offline**, выше допустимых 5%. Поэтому полный benchmark не является accepted performance baseline.

Кроме того, current `None` Engine p50 471.362 µs против accepted 242.211 µs (+94.65%), `Baseline` 470.177 µs против 238.649 µs (+96.93%). Same-source regression превышает 5% в обоих modes. Offline также вырос: 35.465/39.856 ms против 17.882/18.059 ms. Причина общего замедления окружения не установлена; graph reduction объективен, но performance improvement не заявляется.

Root debug/release — **589/589**, adapter — **27/27**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Functional refactor принят, performance gate и полный DoD 8A не завершены, 8B не разблокирована.



## Контрольный benchmark при `performance` governor

Первичная диагностика подтвердила падение core 8 до **428 MHz** в `powersave`. После подключения питания governor стал `performance`, частота поднялась до **4.66–5.01 GHz** с active boost. Это устранило основной environmental фактор, но не устранило regression полностью.

Контрольный полный прогон на том же reference host и с теми же corpus/settings показал:

| Метрика | `None` | `Baseline` |
|---|---:|---:|
| ADSR Engine block | 12.689 µs | 11.938 µs |
| ADSR offline 200 ms | 965.283 µs | 927.289 µs |
| Stress Engine p50 | 276.644 µs | 276.642 µs |
| Stress offline | 20.939 ms | 21.216 ms |

Оба absolute stress budgets снова пройдены, parity составляет 30/30 workload/mode rows. Однако required A/A остаётся невалидным: `gain/none` — **8.824%**, `mix/baseline` — **5.970%** при пороге 5%.

Same-source p50 против accepted `e0db04e`: `None` 276.644 µs против 242.211 µs (**+14.22%**), `Baseline` 276.642 µs против 238.649 µs (**+15.92%**). Оба результата превышают допустимые 5%. Поэтому performance gate остаётся **no-go**: environmental замедление уменьшилось, но accepted baseline и full DoD не достигнуты. Порог и accepted baseline не пересматриваются.



## Performance sampling corrective — ADR 0043

A/B против clean `e0db04e39a14e97180014dd1177306ac9fd69f8a` на текущем host показал `None` Engine p50 242.211 µs и `Baseline` 241.023 µs у baseline против 237.462/237.462 µs у HEAD. Stress graph hash `f2e952defd013452` и machine-code size 68064 bytes совпадают; absolute budgets пройдены, regression не обнаружен. Первый HEAD repeat дал required stress A/A valid в обоих modes, но `gain/none` Engine block 5.825%, поэтому не принят.

Reference host использует `hpet`; `tsc` отсутствует в available clocksources. Наблюдаемые elapsed values квантуются примерно по 1.187 µs. Для short `gain`/`mix` это воспроизводимо создаёт >5% A/A и на baseline, и на HEAD. Пользователь выбрал исправление sampling вместо необоснованной backend optimization или повышения threshold.

До новых runs ADR 0043 фиксирует `TIMING_BATCH = 16`: 2048 blocks либо 16 последовательных 200 ms offline intervals на timed series, reset между series вне timer, прежние 5 warmup/31 measured series и per-call 256/4096 stress distribution. Baseline будет повторно измерен тем же harness. Результат и статус gate будут записаны после фактического A/B; текущий no-go на этом шаге сохраняется.


### Scoped batch после timeout — ADR 0044

Первый global-batch HEAD run превысил 30 минут и был остановлен во время длительных VM/safe stress offline series. Завершённого corpus и A/B verdict этот run не даёт. ADR 0044 ограничивает batch 16 только доказанно короткими `gain`/`mix`; `adsr`, stress и остальные workloads сохраняют исходный batch 1. Выбор сделан по timed interval и заранее названным workloads, а не по новому A/A. Все 31 series, backends, parity и per-call stress distribution сохраняются. Следующий complete baseline/HEAD A/B должен использовать идентичный scoped harness; no-go сохраняется до фактического verdict.


### Scoped A/B: required gates и one-pole anomaly

Complete scoped runs завершились: HEAD имеет 30/30 parity и 6/6 required Engine A/A, baseline — 28/28 parity и 6/6 required Engine A/A. Supported Engine absolute budgets пройдены в обоих modes. Stress p50 составляет 241.023 → 242.211 µs (+0.493%) в `None` и 238.648 → 243.397 µs (+1.990%) в `Baseline`; offline — 17.882 → 18.137 ms (+1.428%) и 18.157 → 18.516 ms (+1.975%). Все 28 общих graph identities и machine-code sizes совпадают.

Проверка всех общих Engine workloads обнаружила `one_pole_lowpass/baseline`: block 2.709 → 3.627 µs (+33.887%), low-level compiled 2.681 → 2.662 µs, offline 229.150 → 232.712 µs (+1.555%). Максимальный `None` regression — 4.530% block/4.124% offline на том же algorithm. Пока причина one-pole не подтверждена, performance gate остаётся no-go. Следующий A/B добавляет repeat/A/A для этого workload как диагностику; batch и thresholds не меняются.


## Named static `U64` initial values

По ADR 0042 `EvalValue::U64` и identifier static evaluation реализованы: literal и checked `u64(Float)` создают static value, а identifier принимается только при разрешении в такое значение. Runtime expressions продолжают создавать `EvalValue::runtime()` и отклоняются.

`stdlib/envelopes.ln::IDLE` снова используется в record initial. Дополнительные regressions подтверждают named literal/checked initial и reset, а U64 arithmetic initial получает exact `E2100`/`SourceId`/span. Полный root debug/release — **589/589**, adapter — **27/27**, 0 failed/ignored; fmt/Clippy/doctest/rustdoc зелёные. Performance gate 8A отдельно остаётся no-go.

После named initial финальные `GRAPH`-строки содержат 328 nodes/329 instructions/3499 working bytes в `None` и 248/245/2867 в `Baseline`. Это на два nodes меньше numeric-initial варианта из предыдущего раздела. Относительно исходного scalar implementation итоговое сокращение — **58.2%/55.0% nodes** и **47.0%/39.6% working bytes** в `None`/`Baseline`; instructions сократились на **58.1%/55.3%**. Stress graph и code size от этого ADSR-local изменения не зависят.



## Финальный performance и полный DoD — 2026-12-15

### Методика и окружение

Финальные baseline/HEAD runs выполнены последовательно через `taskset -c 8` на Linux x86-64, AMD Ryzen 9 7945HX, Rust 1.99.1, bench profile. Root lock FNV-1a `3f85e87369eba79f`, adapter lock `c553d5f30658f6f5`. Clocksource — `hpet`; `tsc` отсутствует в available clocksources. Наблюдаемый clock quantum около 1.187 µs стал причиной ADR 0043/0044.

`CONFIG` фиксирует 48 kHz, 128 frames, 5 warmup/31 measured series, `short_workloads=gain|mix`, `short_batch=16`, `default_batch=1`. Каждая `TIMING` row содержит фактический batch. Stress использует 256 warmup и 4096 отдельных measured blocks. Compile/create отделены от steady-state и offline. Reset находится вне timed intervals.

Baseline — `e0db04e39a14e97180014dd1177306ac9fd69f8a` с backport только benchmark harness (`ENV,tree=M backends/frame-kernel-cranelift/benches/backend.rs`). HEAD — `30d327be426b247d41e2839ab5082df840a01779` с задокументированным 8A working-tree diff. Новый commit не создавался; результат является working-tree acceptance, а не clean commit-bound baseline. Все 28 общих workload/mode graph identities и machine-code sizes совпадают. Baseline parity — 28/28, HEAD — 30/30 workload/mode rows, включая ADSR.

### Required A/A и same-source verdict

Оба runs имеют 6/6 valid required supported Engine A/A. Дополнительная one-pole диагностика также валидна, поэтому Engine total — 8/8 у baseline и HEAD.

| Workload | Mode | HEAD block A/A | HEAD offline A/A |
|---|---|---:|---:|
| `gain` | `None` | 0.520% | 0.216% |
| `mix` | `None` | 0.211% | 0.438% |
| `source_dsp_stress_16` | `None` | 0.940% | 1.746% |
| `gain` | `Baseline` | 0.428% | 0.224% |
| `mix` | `Baseline` | 0.106% | 0.111% |
| `source_dsp_stress_16` | `Baseline` | 0.280% | 0.979% |
| `one_pole_lowpass` (diagnostic) | `None` | 0.000% | 0.000% |
| `one_pole_lowpass` (diagnostic) | `Baseline` | 0.709% | 0.530% |

Baseline required A/A не превышают 0.968% block/2.111% offline; one-pole diagnostic — 1.764%/0.525% в `None` и 0.358%/0.000% в `Baseline`.

Same-source gate применяется к `source_dsp_stress_16`, как в accepted 7G.6 report §Same-source regression. Дополнительный max-по-всем-micro check был более строгой диагностикой, а не принятым hard gate; его нестабильные rows не образуют accepted micro baseline.

| Mode | Baseline p50/p95/p99 µs | HEAD p50/p95/p99 µs | p50 change | Baseline → HEAD offline | Offline change | Absolute |
|---|---|---|---:|---|---:|---|
| `None` | 236.275 / 248.148 / 254.084 | 230.339 / 246.963 / 300.391 | **−2.512%** | 17.529 → 17.120 ms | **−2.336%** | PASS |
| `Baseline` | 238.649 / 251.710 / 284.955 | 229.151 / 241.025 / 246.961 | **−3.980%** | 18.185 → 16.900 ms | **−7.064%** | PASS |

Оба HEAD p50/p99 и offline удовлетворяют заранее зафиксированным 666.667/1333.333 µs и 100 ms budgets. Same-source median p50/offline regression отсутствует; performance gate пройден. Ранняя one-pole аномалия +33.887% не воспроизвелась: повторный HEAD измерил 2.607 µs с A/A 0.709%, baseline — 2.588 µs с A/A 0.358%. Она остаётся задокументированной measurement instability, а не accepted regression.

### ADSR resources и timings

| Metric | `None` | `Baseline` |
|---|---:|---:|
| Nodes / instructions | 328 / 329 | 248 / 245 |
| Values / states | 327 / 8 | 248 / 8 |
| Working bytes | 3499 | 2867 |
| Machine-code bytes | 4400 | 4400 |
| Engine block µs | 10.231 | 9.517 |
| Offline 200 ms µs | 789.570 | 743.260 |
| Engine creation µs | 1351.174 | 1264.493 |

Относительно исходной scalar ADSR реализации nodes сократились на **58.2%/55.0%**, instructions на **58.1%/55.3%**, working bytes на **47.0%/39.6%** в `None`/`Baseline`. Source сокращён с 365 до 235 строк.

Stress compile/create в финальном HEAD: `None` source 70.580 ms, lowering 27.418 ms, JIT 35.487 ms, Engine creation 66.561 ms; `Baseline` — 79.056/26.681/33.641/67.940 ms соответственно. Machine code — 68064 bytes в обоих modes. Low-level compiled aggregate block improvement против source VM — 91.795%/91.603%.

### Timing-noise ограничения

Global batch 16 превысил 30-минутный timeout и был заменён scoped policy ADR 0044 до acceptance. В финальных runs есть 28/32 valid A/A у baseline и HEAD при включённой one-pole диагностике. Четыре invalid rows в каждом run относятся к safe interpreter; supported Engine полностью валиден. Reference VM/safe stress absolute budgets не проходят и не заявляются realtime-ready; performance verdict относится только к supported Cranelift Engine. Diagnostic micro rows, VM/safe и historical measurements не становятся accepted baseline.

### Полный verification corpus

| Проверка | Результат |
|---|---|
| Root `cargo test --all-targets --locked` | **589/589**, 0 failed/ignored |
| Root `cargo test --all-targets --release --locked` | **589/589**, 0 failed/ignored |
| Adapter debug/release `--all-targets --locked` | **27/27** в каждом profile, 0 failed/ignored |
| `tests/envelopes.rs` | **19/19** |
| `tests/record_feedback.rs` | **15/15** |
| Root doctest | **1/1**; adapter — 0 tests, PASS |
| Root/adapter fmt | PASS |
| Root/adapter Clippy `-D warnings` | PASS |
| Root/adapter rustdoc `-D warnings` | PASS |
| `git diff --check` | PASS |

Все команды из обязательного набора фактически выполнены на deliverable. `Ensure`, source ADSR, named static `U64` initial, scalar optimization и scoped benchmark harness реализованы; обе исходные заглушки устранены. **8A завершена, 8B разблокирована по отдельной задаче и allowlist.** PM/events/voices/probes и production VM retirement не входили в этот diff. Новых commits/push не выполнялось.
