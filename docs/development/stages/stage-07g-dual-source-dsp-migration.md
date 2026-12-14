# Этап 7G — Dual source DSP migration

- Статус: завершён 2026-12-12 по `SPEC.md` 0.18.0 и ADR 0030/0031. Полный debug/release DoD выполнен; следующий этап — 8A. Native deletion остаётся отдельной задачей после подтверждения пользователя.
- Источник требований: `SPEC.md` 0.18.0 §4.8.7, §5.13–§5.15, §5.19, §7, §9 (7G), §10 и §13–14.
- Связанные ADR: `0030`, `0031`; сохраняются числовые/execution инварианты ADR 0003–0009, 0013–0017, 0019, 0024–0026 и 0029.
- Блокирует: 8A–8D и последующие этапы; native deletion требует отдельной задачи.

## 1. Контекст

7C создал реальные dual `gain`/`mix` и сохранил native baselines. 7F сделал source composition практичной через correctness-first optimizer и установил bitwise/diagnostic oracle. Для остальных algorithms недостаточно текущего `Sig = f32`: требуются явные wide/unsigned runtime representations, comparisons/select и typed state.

Пользователь выбрал максимальную source stdlib migration, `Sig64 + общие primitives`, отдельный U64/SplitMix64 slice и удаление native только после сравнения и отдельного подтверждения. Первоначальный SDD/scaffold был начат агентом; затем пользователь явно поручил агенту полную реализацию всех primitives, source algorithms, tests и benchmarks.

Pre-change HEAD — `169c7ca99c0c383b97cdfd14f942cb0989756d56`. Полный debug suite до изменений прошёл, 0 failed/ignored. Historical 7F acceptance — **467 integration + 9 allocation tests (476 total)**; текущий итоговый count фиксируется после фактического aggregate run.

## 2. Ожидаемый результат после завершения 7G

- Общий Kernel содержит typed arithmetic/conversions/math/compare/select, phase recurrence, bounded state/delay/feedback, stereo/output и checked resources; source stdlib владеет подходящими oscillator/routing/filter/random algorithms.
- Native/source family modules имеют одинаковые functions и выбираются explicit aliases без monkey-patching или implicit prelude.
- Каждый algorithm прошёл independent analytic/differential/reset/partition/nonfinite/resource/optimizer/allocation/performance acceptance.
- Новые public examples используют только accepted canonical source imports; старые fixtures сохраняют behavior на dual phase.
- Для каждого primitive зафиксировано `migrated`, `retained native` с причиной либо `deferred`.
- Native deletion отсутствует до отдельного пользовательского решения и compatibility task.

Подготовительный diff обязан дать компилирующийся scaffold, точный список заглушек и работающий initial benchmark; он сам не является завершением 7G.

## 3. Объём и allowlist

### Документация и stdlib

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`, `stdlib/**`.

### Production scaffold

- `src/**`: typed representations, mechanical exhaustiveness/plumbing, temporary entry points и embedded canonical registry.
- Основные parser/sema/IR/bytecode/VM/DSP algorithms реализует человек; production deletion запрещён.

### Tests, fixtures и benchmarks

- `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`.
- `Cargo.toml` только для `migration` bench target; dependencies, lockfile, toolchain и CI не меняются.

Точный task contract и список четырнадцати временных заглушек находятся в `docs/development/tasks/stage-07g-dual-source-dsp-migration.md`.

## 4. Нецели

- Big-bang native cleanup, builtin removal, hidden source redirects и изменение builtin-only prelude.
- Generic `Signal<T>`, runtime branch/dynamic topology, loops, JIT/SIMD/AOT.
- PM/ADSR/events/voices/probes/inspection, package/registry infrastructure и stable bytecode ABI.
- Empty stdlib modules, placeholder success, ignored tests, повышение tolerances или скрытие resource growth.

## 5. Контракты реализации

1. `Sig`, `Float`, `Stereo` и все прежние formulas сохраняются. `Sig64` содержит per-frame `f64`, `U64` — wrapping unsigned word, `Bool` — predicate; `out` по-прежнему mono/stereo `Sig`.
2. Width-specific conversions/math являются явными. Смешанные numeric types без conversion отклоняются; `Float → Sig64` exact, `Float → U64` только checked static `u64`.
3. `phase` возвращает текущую `f64` phase до Euclidean update и проверяет frequency до update. `phase_step` и `sample_rate` позволяют сохранить exact coefficient operation order.
4. Comparisons возвращают `Bool`; select вычисляет condition и обе branches eager. Stateful nodes/errors не становятся conditional.
5. Typed feedback использует `feedback(previous: Sig64, ...)` или `feedback(previous: U64, ...)`; без аннотации остаётся прежний `Sig`. Failed finite write не меняет соответствующий state.
6. Multi-state filters проверяют output и все next histories до любого write. Это сохраняет native failed-frame atomicity на acceptance corpus.
7. Typed register banks/verifiers/VM budgets учитывают `f64`, `u64`, `bool` buffers и state. Optimizer сохраняет bitwise output/diagnostics и не объединяет fresh/checked/stateful operations.
8. Миграция разделена на 7G.0–7G.5 по ADR 0031. Source/native и optimizer modes не смешиваются в одно число без расшифровки.
9. Canonical switch требует нулевых новых steady-state allocations, отсутствия delay/logical-state changes и не более 5% median VM-only/end-to-end regression. Typed resource deltas публикуются явно.
10. Native deletion и compatibility unqualified programs решаются только отдельной задачей с independent test oracle и пользовательским подтверждением.

Полные names/signatures/numeric rules находятся в `SPEC.md` §4.8.7 и ADR 0030; layout/gates — ADR 0031.

## 6. Порядок реализации

1. [x] Изучены SPEC/current docs/ADR 0018–0029, фактические types/IR/bytecode/VM/DSP, stdlib/tests и optimizer harness.
2. [x] Согласованы максимальная migration, `Sig64`, отдельный U64 slice, SDD/scaffold/tests и отложенное deletion.
3. [x] Приняты ADR 0030/0031 и task contract.
4. [ ] Обновить SPEC 0.18.0, inventory/status/changelog и создать mechanical scaffold.
5. [ ] Добавить native mixing mirror и embedded provider coverage.
6. [ ] Добавить independent primitive/migration tests, fixtures и release benchmark.
7. [ ] Запустить initial `gain`/`mix` acceptance и записать canonical decision.
8. [ ] Выполнить focused/static/full checks; перечислить только ожидаемые scaffold failures.
9. [ ] После ручных slices повторить per-family acceptance, удалить все заглушки и завершить final inventory.
10. [x] Native deletion оставлено отдельной задачей после подтверждения; в текущем diff оно не выполняется.

## 7. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| Typed syntax/sema | Hex max/malformed, bool/comparison precedence, widths, feedback annotations, spans | Explicit AST/types/IDs/diagnostics |
| Conversions/math | Signed zero, NaN/Inf/overflow, f32/f64 functions, U64 casts | Fixed IEEE values и direct formulas |
| Phase/oscillators | Initial/update/wrap, negative/zero/high rate, long/partition/reset | Independent `f64` recurrence и waveform formulas |
| PolyBLEP | `dt=0/0.5/>0.5`, strict zones, shifted `1.0` rounding | Independent correction и spectral baseline |
| Pan | Clamp boundaries, center/channels, nonfinite position | Independent equal-power `f32` formula |
| Filters | Endpoint clear, impulse/step/high-Q, nonfinite state/output | Independent `f64` recurrence и analytic impulse |
| U64/noise | Hex/max/wrap/shift/XOR, seeds/reset/processes | Independent SplitMix64 `u64` states |
| Feedback | Fresh/sharing, failed single/multi-state writes, reset | Explicit previous/current sequences |
| Registry/A-B | Source/native aliases, identical/conflict/unknown embedded paths | Exact bytes/diagnostics/SourceIds |
| Optimizer/resources | Typed verifier corruption, parity, register/state/memory counts | Manual layouts и unoptimized artifacts |
| Allocations | Compile/create/render/reset measured separately | Thread-isolated allocation counter |
| Benchmark | Corresponding native/source and optimizer modes | External release timing/median |

Analytic transcendental comparisons сохраняют `2e-5 + 2e-5 * abs(expected)`. Pure arithmetic/conversions, U64 streams, PCM, state/frame indices, native/source same-target operations и optimizer pairs сравниваются точно по назначенному contract.

## 8. Definition of Done всего этапа

- [x] ADR 0030 execution primitives реализованы и проходят typed/verifier/resource/nonfinite/optimizer checks.
- [x] Source/native oscillators/pan, filters и SplitMix64 прошли independent dual acceptance либо имеют явное retained/deferred решение.
- [x] Каждый accepted source algorithm прошёл release performance gate; initial и per-family tables опубликованы.
- [x] Public examples и FM building blocks используют accepted explicit stdlib imports; alternatives поддерживают A/B.
- [x] Все temporary заглушки удалены; placeholders, ignored tests и empty stdlib modules отсутствуют.
- [x] Полный debug/release/general/compatibility/differential/properties/allocation/static/doctest/rustdoc набор прошёл.
- [x] Final inventory честно классифицирует Kernel и native paths; native deletion не выполнен без отдельной задачи.

## 9. Обязательные команды

Подготовительный набор с `--no-fail-fast` и точный production acceptance набор находятся в task document. После ручной реализации обязательны как минимум:

```bash
cargo test --test migration --locked
cargo test --test stdlib --locked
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
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
git diff --check
```

## 10. Фактические результаты

### 10.1. Baseline и реализация — 2026-12-12

- HEAD до изменений: `169c7ca99c0c383b97cdfd14f942cb0989756d56`. Pre-change `cargo test --all-targets --locked` прошёл: прямой подсчёт suite summaries — **471 integration + 11 allocation = 482**, 0 failed/ignored. Historical 7F записывает **467 + 9 = 476**; разница в шесть tests сохранена как baseline discrepancy и не переписывает историю.
- Приняты ADR 0030/0031 и SPEC 0.18.0. Реализованы `Sig64`, `U64`, `Bool`, exact hex literals, width-specific conversions/math, comparisons/eager select, `phase`/`phase_step`/`sample_rate`, typed `Sig64`/`U64` feedback и source-aware `NonFiniteValue` для stateless checks.
- Typed AST/IR/bytecode получили wide/word/predicate register banks, counts/resources, structural verifiers, preallocated VM buffers и memory-budget accounting. Baseline optimizer сохраняет bitwise output и audio reuse; новые banks не переназначаются. Все временные `todo!` удалены, `unimplemented!()` отсутствует.
- Добавлены реальные `stdlib/oscillators.ln`, `stdlib/filters.ln` с one-pole и `stdlib/random.ln`; `stdlib/mixing.ln` расширен equal-power pan. Native mirrors существуют для всех четырёх families и встроены в canonical CLI registry с ADR 0026 conflict behavior.
- Добавлены 16 migration integration tests, один real CLI test и один thread-isolated allocation test. Проверены analytic/native differential, frequency/correction boundaries, U64 wrapping, partitions `1/3/64/128/256`, variable blocks, reset, debug stripping, `None`/`Baseline`, nonfinite code/SourceId/spans/frame, verifier corruption и real source/native WAV.

### 10.2. Общая приёмка

- `cargo test --all-targets --locked`: **489 integration + 11 allocation = 500**, 0 failed/ignored.
- `cargo test --all-targets --release --locked`: **489 integration + 11 allocation = 500**, 0 failed/ignored.
- `cargo test --test migration --locked`: 16 passed.
- `cargo test --test cli --locked`: 49 passed.
- `cargo test --test allocations --locked`: 11 passed, включая measured zero-allocation stage-7G render/reset scenario.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked` (1 passed), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` и `git diff --check` успешны.
- `cargo test --all-targets --locked --no-run` также прошёл перед production acceptance.

### 10.3. Migration benchmark

Финальный working tree, rustc 1.99.1, release profile, Linux 7.3.5-2-cachyos x86_64, AMD Ryzen 9 7945HX. `48_000 Hz`, timing block `128`, end-to-end `200 ms`, `VM_BLOCKS=128`, 3 warmup и **21 repetition/median**. Native/source сравниваются в одинаковых optimizer modes после обязательного bitwise WAV parity. Compile, Engine creation, VM-only и `CompiledProgram → Engine → WAV` разделены; исходный mixed compile+render measurement был удалён из методики до decisions.

| Algorithm | `None` VM Δ | `None` end-to-end Δ | `Baseline` VM Δ | `Baseline` end-to-end Δ | Decision |
|---|---:|---:|---:|---:|---|
| `gain` | −7.718% | −9.292% | +0.507% | −0.610% | **migrated** |
| `mix` | 0.000% | +6.747% | −14.836% | −12.209% | **retained native** (`None` > 5%) |
| `pan` | +292.250% | +207.361% | +202.273% | +146.064% | **retained native** |
| `sine` | +52.941% | +47.635% | +33.843% | +50.184% | **retained native** |
| `phasor` | +6.338% | +7.247% | +17.535% | +11.905% | **retained native** |
| `saw` | +142.412% | +111.856% | +188.995% | +125.444% | **retained native** |
| `square` | +175.472% | +138.070% | +221.494% | +143.024% | **retained native** |
| `triangle` | +342.806% | +244.286% | +335.745% | +278.489% | **retained native** |
| `saw_polyblep` | +1096.763% | +814.814% | +1109.883% | +910.381% | **retained native** |
| `square_polyblep` | +2009.788% | +1708.402% | +2332.184% | +1688.600% | **retained native** |
| `one_pole_lowpass` | +494.786% | +414.432% | +575.000% | +470.483% | **retained native** |
| `noise` | +1061.909% | +643.939% | +918.122% | +641.983% | **retained native** |

Positive values — source regression. `gain` — единственный canonical switch, прошедший оба 5% gates. Все остальные source algorithms остаются доступными explicit alternatives с доказанной numeric parity, но не становятся canonical по timing причине. RBJ имеет **deferred** решение: текущий single-slot typed feedback не выражает атомарный commit четырёх `f64` histories, поэтому native RBJ сохранён без ослабления failed-frame semantics.

Compile median: source 54.616–251.709 µs, native 7.123–11.874 µs. Engine creation median: source 2.374–10.686 µs, native 1.188–2.375 µs. Полный per-algorithm CSV с nodes/instructions/register/state counts и compile/create timings воспроизводится `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked`. Numbers относятся к этому working tree и не являются commit-bound release evidence.

### 10.4. Найденные проблемы и исправления

- Старые descriptor assertions обновлены с 15 до 37 без изменения прежних IDs. Parser compatibility для `true`/`false` обновлён по новой спецификации; reserved `event` сохраняет negative parser case.
- Во время review тестов исправлены ожидания U64 malformed suffix, signed shift и NaN fixture (`1/0` — Inf, `0/0` — NaN), а provider conflict test переведён на действительно загружаемый native mirror. Production fixes для этих тестовых ошибок не потребовались.
- Pre-change historical/current test-count discrepancy задокументировано отдельно от новых 18 tests.

### 10.5. Оставшиеся ограничения

- Native builtins/descriptors и old unqualified programs сохранены. Удаление, source prelude и compatibility migration не входили в задачу и требуют отдельного подтверждения.
- Source alternatives не обещают native-class throughput. `Baseline` снижает часть graph overhead, но большинство paths остаётся retained native по измерениям.
- RBJ требует отдельного atomic multi-state contract; dynamic/f64 delay-line также не добавлялся. Существующие `delay` и typed feedback остаются Kernel primitives для source compositions.
- Benchmark выполнен на одном Linux/AMD working tree и не является кросс-платформенной или hard-realtime гарантией.

Все пункты §8 выполнены. Этап 7G завершён; следующий и только текущий production-этап — 8A по отдельной задаче и allowlist.
