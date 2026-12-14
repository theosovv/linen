# Corrective 7G.1 — Source execution, record state и native removal

- Статус: остановлено для аудита; lazy/fused реализован как эксперимент, record feedback/RBJ не реализован, native deletion не выполнялся.
- Источник требований: `SPEC.md` 0.19.0 и ADR 0032–0034.
- Блокирует: 8A и последующие этапы; historical 7G report не переписывается.

## Контекст

7G доказал source correctness, но generalized execution оказался существенно медленнее fused native. RBJ дополнительно требовал атомарного multi-state. Пользователь выбрал source-only DSP и explicit-import breaking change.

## Ожидаемый результат

- Typed optimizer, lazy pure regions и fused blocks устраняют generalized overhead без изменения observable semantics.
- Flat record feedback обеспечивает атомарный multi-state; RBJ реализован в stdlib.
- Canonical source проходит numeric/resource/performance acceptance; algorithm-specific builtins удалены.
- Все programs используют явные imports, independent test-only baseline сохранён.

## Объём и allowlist

`SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`, `src/**`, `stdlib/**`, `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`, `Cargo.toml` только для bench targets. Новых dependencies/toolchain/CI/JIT/AOT/target backends нет.

## Нецели

Source prelude, hidden redirects, JIT/AOT, dynamic delay-line, events/PM/voices/probes, deletion до acceptance.

## Порядок реализации

1. [x] Согласованы corrective scope, allowlist и breaking change.
2. [ ] SPEC 0.19.0 и ADR 0032–0034.
3. [ ] Typed optimizer/lazy pure regions/fused blocks и differential checks.
4. [ ] Flat record feedback и source RBJ с group verifier/two-phase commit.
5. [ ] Paired release performance acceptance и per-algorithm decisions.
6. [ ] Native deletion и explicit-import migration только после gates.
7. [ ] Полный DoD и фактические reports.

## Матрица проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Lazy/fused execution | Pure/nested/fallback, verifier, bitwise output | Explicit execution counts и `None` artifacts |
| Record state | Initial/types/fields, group corruption, failed commit | Explicit state history и unchanged failed slots |
| RBJ | Recurrence/endpoints/high-Q/nonfinite/reset | Independent `f64` RBJ formula |
| Migration | Explicit imports, removed names, all families | Independent test-only baseline |
| Performance | Native/source в `None`/`Baseline` | Paired release medians и 5% budget |
| Compatibility | CLI/WAV/Engine/realtime/resources/allocations | Сохранённые contracts вне DSP names |

## Definition of Done

- [ ] Все optimizer/lazy/fused/record contracts подтверждены differential/verifier/resource tests.
- [ ] RBJ source полностью перенесён и проходит failed-frame atomicity.
- [ ] 5% performance gate пройден; native algorithm paths удалены без early deletion.
- [ ] Старые unqualified names получают `E2102`; fixtures используют явные imports.
- [ ] Полный debug/release/general/static/doctest/rustdoc/diff набор прошёл без placeholders/ignored tests.

## Обязательные команды

Команды и точный task contract находятся в `docs/development/tasks/stage-07g1-source-execution-and-native-removal.md`.

## Фактические результаты

### 1. Исходная точка 7G

7G реализовал typed `Sig64`/`U64`/`Bool`, phase/conversions/math/select, typed feedback, source oscillators/pan/one-pole/SplitMix64 и native mirrors. Код и независимые differential tests подтвердили numeric parity, но только `gain` прошёл 5% performance gate. Остальные algorithms получили `retained native`, RBJ — `deferred` из-за отсутствия атомарного multi-state. Подробности: `stage-07g-dual-source-dsp-migration.md` и `dsp-inventory.md`.

### 2. Задачи corrective 7G.1

- Исправить source performance без algorithm-specific builtins.
- Перенести RBJ через общий atomic multi-state.
- После functional/performance acceptance удалить native algorithms и перевести programs на явные imports с breaking change.

Решения оформлены в ADR 0032–0034. Они являются материалами для аудита, а не подтверждением готовности production.

### 3. Что реализовано и оставлено

**Lazy pure regions.** `lazy_select32/64/u64` вычисляет только выбранную pure branch. Compiler строит отдельные region graphs, проверяет effects и автоматически использует eager fallback для checked/stateful operations. Nested regions, external bindings и `None` artifacts поддерживаются. Реализация потребовала отдельного `next_id` и `BTreeMap<NodeId, ValueRegisters>`, поскольку вложенные IDs не являются индексами основного graph.

**FusedBlock.** `Baseline` группирует последовательные pure instructions в typed `FusedBlock` с отдельными origins и scalar/audio/wide/word/predicate outputs. Это общий execution transform, а не список DSP-specific optimizations. `None` сохраняет старый artifact. Structural verifier проверяет nested blocks, initializers и origins; runtime выполняет только preallocated instructions без новых allocations.

**Проверки.** На момент остановки migration suite содержал 17 tests: lazy pure/nonfinite fallback, oscillators/PolyBLEP/pan/one-pole/SplitMix64, partitions/reset/nonfinite/verifier и source/native WAV. Полный debug/release/static набор был повторно запущен после удаления незавершённого record feedback.

**Удалено.** Незавершённый record feedback был удалён, а не оставлен как placeholder. RBJ source implementation и atomic record commit отсутствуют. Native algorithms, public mirrors и old unqualified programs не удалялись. Breaking-change migration не выполнялась.

### 4. Performance evidence

Исходная проблема подтверждена структурно: `square_polyblep` содержал 111 source instructions против 3 native, `saw_polyblep` — 55 против 3, one-pole — 41 против 5, noise — 28 против 2. Native algorithm выполняется как один fused state transition, source algorithm — как последовательность typed operations с buffer traffic.

После lazy/fused measurement на Linux/AMD Ryzen 9 7945HX, rustc 1.99.1, release, 48 kHz, 200 ms, 21 repetition/median показал, что 5% gate не достигается. Примеры regression:

| Algorithm | `None` VM regression | `Baseline` VM regression | `Baseline` end-to-end regression |
|---|---:|---:|---:|
| `saw_polyblep` | +851.112% | +1178.261% | +918.030% |
| `square_polyblep` | +1743.011% | +2061.362% | +1608.214% |
| `one_pole_lowpass` | +546.310% | +564.772% | +522.161% |
| `noise` | +857.253% | +1117.287% | +855.338% |

`gain`/`mix` показывают идентичные primitive graphs, поэтому их небольшие расхождения являются преимущественно timing noise. Для них structural identity важнее отдельных замеров, а benchmark должен использовать paired implementations и длинные медианы.

### 5. Почему текущий подход оказался недостаточным

1. **Fusion уменьшает dispatch count, но не arithmetic count.** Сотни floating-point operations остаются сотнями operations. Объединение их в один enum instruction не делает алгоритм эквивалентным native fused transition по стоимости.
2. **Lazy устраняет только pure work.** Checked/stateful branches остаются eager по контракту. PolyBLEP выигрывает отказом от невыбранных corrections, но phase, buffers и остальная graph composition не исчезают.
3. **Optimizer был спроектирован после numeric types.** `Baseline` избегает IR transforms для lazy graphs, чтобы не нарушить partitioning. Поэтому duplicate pure computations и широкие register buffers сохраняются.
4. **Reuse ограничен.** Lazy blocks требуют собственных initializers и lifetime rules. Глобальное audio reuse отключено для них; source register pressure остаётся выше native.
5. **Execution abstraction дорогой.** Nested block dispatch, register indirection и eager roots добавляют стоимость даже при меньшем числе top-level instructions. Небольшие изменения medians нельзя интерпретировать как успех при таких расхождениях.
6. **Atomic multi-state — отдельная задача.** RBJ нельзя корректно перенести через независимые feedback writes. Record feedback требует двухфазного commit и отдельного verification/runtime design; его нельзя получить случайно в процессе оптимизации.

### 6. Что следует решить на аудите

- Какой execution model допустим для canonical source: интерпретируемый VM с документированной ценой, более глубокий optimizing/AOT compiler либо явный target backend вне Kernel. Простое наращивание VM instructions этих вариантов не заменяет.
- Действителен ли 5% budget для source-only removal и как его измерять без влияния compile/module-loading noise.
- Нужен ли generalized fused execution/AOT, или source stdlib должен быть переносимым semantic oracle с target-specific optimized implementations вне Core.
- Следует ли реализовывать flat record feedback с atomic group commit. Это самостоятельный type/IR/VM design, а не побочный этап оптимизации.

### 7. Проверка текущего дерева

Незавершённый record feedback удалён. Проект компилируется и migration suite проходит. Полный debug/release/static запуск выполняется после cleanup; фактические итоги находятся ниже.

- `cargo check --all-targets --locked`: успешно.
- `cargo fmt --check`: успешно.
- `cargo clippy --all-targets --locked -- -D warnings`: успешно.
- `cargo test --doc --locked`: 1 passed.
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked`: успешно.
- `git diff --check`: успешно.
- `cargo test --all-targets --locked`: **490 integration + 11 allocation = 501**, 0 failed/ignored.
- `cargo test --all-targets --release --locked`: **490 integration + 11 allocation = 501**, 0 failed/ignored.

### 8. Итоговый статус

Corrective 7G.1 остановлен для аудита. Lazy/fused — работающий эксперимент с проверенной функциональной семантикой, но не performance solution. RBJ record feedback и native deletion не реализованы. Production source-only migration не заявляется.
