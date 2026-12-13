# Corrective 7G.3 — Atomic record feedback и source RBJ candidate

- Статус: завершён 2026-12-13 по `SPEC.md` 0.21.0 и ADR 0038; полный production DoD принят.
- Источник требований: `SPEC.md` 0.21.0 §4.8.9, §5.20, §9 (7G.3), source-first спека §6/§8.3.
- Связанные ADR: 0008, 0017, 0023, 0030, 0031, 0033, 0037, 0038.
- Точный task/allowlist: `docs/development/tasks/stage-07g3-atomic-record-feedback-source-rbj.md`.
- Блокирует: 7G.4–7G.6 и 8A.

## Контекст и входная точка

Входной HEAD — `d301ccb` на `stage-7G`, чистое рабочее дерево. 7G.2 завершил lazy stabilization и удалил `FusedBlock`; его historical results не переписываются. Source `stdlib/filters.ln` содержит только one-pole, native RBJ/mirror уже доступны. Текущий scalar feedback не выражает атомарные четыре RBJ histories.

ADR 0033 смешивал materialized output и committed next state. Пользователь согласовал superseding ADR 0038: контекстный terminal `step(output, next)`, structured output, conversions до `step`, effect-only group commit и полная production-реализация 7G.3.

## Принятый объём

- Nonempty flat nominal State с ordered `Sig`/`Sig64`/`U64` fields и direct-constructor static initial.
- Record feedback binder и terminal `step(output, next)` без нового reserved keyword, generics или runtime ADT.
- Output из runtime primitive leaves, Stereo и recursively nested records; output не сохраняется как persistent field.
- Group read/materializing write/effect-only Unit commit, typed bytecode operands и двухпроходная runtime transaction.
- Exact verifiers, resource budgets, reset/partition/fresh/shared/two-Engine/optimizer/debug/allocation coverage.
- Source RBJ candidate по exact operation order, сохранённый native baseline и independent oracle.
- Performance measurements и фактический stage report.

## Нецели

Canonical switch, native deletion, arbitrary record initial expressions, empty State, runtime record mutation, `FrameKernelIr`, backend work, stress corpus, 7G.4–8A+, dependencies/toolchain/CI и hidden fallbacks не входят в этап.

## Порядок реализации

1. [x] Изучены SPEC/ADR/source-first contracts, текущий compiler/VM/tests и чистое дерево.
2. [x] Согласованы source contract, output/conversion placement, full-stage allowlist и ADR 0038.
3. [x] Записаны SPEC 0.21.0/changelog/current roadmap.
4. [x] Добавлены independent tests/oracles и реализован record feedback.
5. [x] Реализован source RBJ и полный multi-state/differential corpus.
6. [x] Добавлен RBJ benchmark и выполнены focused/full debug/release/static проверки.
7. [x] Записаны фактические результаты, limitations и следующий gate.

## Проверочная матрица

| Область | Обязательные случаи | Oracle |
|---|---|---|
| Source/types | State shape/initial/step/output/next diagnostics и exact spans | Явные source offsets/types |
| Group execution | Ordered reads/writes/commit, output отделён от next | Independent naive state machine |
| Failure atomicity | Output/narrow и first/middle/last next nonfinite | Unchanged current vectors, poison/reset |
| Generated states | 1/2/4/resource maximum, mixed primitive fields | Explicit recurrence per field |
| Malformed artifacts | Group/field/state/type/order/commit/origin corruption | Explicit verifier variants |
| Compatibility | Fresh/shared/two Engines/reset/partitions/debug/None/Baseline | Bitwise samples/PCM и exact diagnostics |
| RBJ | Impulse/step/high-Q/endpoints/long/nonfinite/source-native | Independent `f64` RBJ recurrence |
| Resources/performance | Exact/over/zero allocations; source/native × None/Baseline | Checked counts, median/MAD timings |

## Фактическая реализация

- `src/sema/types.rs` получил отдельные `RecordFeedback` и `Step`; declaration-ordered field metadata сохраняется при imported nominal types. Scalar `Feedback` не изменился.
- `src/sema/check.rs` разрешает nominal record binder, nonempty primitive State, direct-constructor static initial и terminal `step(output, next)`. Output рекурсивно проверяется как runtime structured value; `Float`, variants и empty output получают source `E2100` до lowering. Existing constructor/checked conversion diagnostics сохранены.
- `src/ir/graph.rs`/`lower.rs` добавляют contiguous `StateGroupId`, per-field read/write и effect-only `Unit` commit root. Initial values вычисляются в source order, writes создаются в declaration order; output/final conversions являются dependencies commit. `src/ir/optimize.rs` сохраняет stateful/mutating effects при compaction/remap и не включает их в CSE/folding/lazy regions.
- `src/bytecode/instruction.rs`/`codegen.rs` материализуют next fields в typed registers. Commit хранит ordered write destinations и output operands; Stereo раскладывается в два audio channels. `src/bytecode/reuse.rs` учитывает commit reads при audio-register reuse.
- `src/ir/verify.rs` и `src/bytecode/verify.rs` отклоняют noncontiguous/malformed groups, missing/duplicate/out-of-order reads/writes/commits, raw/mismatched operands, invalid initial/types и операции группы после commit.
- `src/vm/execute.rs` использует существующие preallocated scalar/wide/word feedback slots. Commit сначала проверяет все outputs/next values, затем отдельным проходом обновляет slots. Unit не получает register, output не получает persistent slot.
- `stdlib/filters.ln` содержит source RBJ с exact native operation order, checked `Sig` output внутри `step` и cleared endpoint histories. `stdlib/native/filters.ln` и public builtin не изменены.
- `test-support/reference/record.rs` содержит independent naive group и `f64` RBJ recurrence без вызова production DSP/VM. `benches/migration.rs` добавил тринадцатый workload `biquad_lowpass`.

## Найденные и исправленные defects

1. **Direct nested lowering:** `narrow(feedback(...))` обходил general `lower_expr` и требовал primitive result. `lower_primitive_expr` теперь вызывает record lowering и извлекает materialized primitive output. Generated direct-call resource/sample test является regression.
2. **Mixed-validity output:** первая recursive проверка принимала record, если хотя бы одно field было допустимым. Replacement различает forbidden type и наличие runtime leaves: все fields обязаны быть допустимыми, хотя бы один leaf обязан существовать. Добавлен exact-span source regression для `Float + Sig64` output.

Остальные промежуточные failures были ошибками ожиданий тестов (span substrings, block sizes, U64 literal types, reset повторяет ту же ошибку), а не отдельными production defects.

## Фактические проверки

| Команда | Результат |
|---|---|
| `cargo test --test ir_verify --test bytecode_verify --locked` | 13 + 10 passed |
| `cargo test --test optimizer --test migration --test filters --test feedback --locked` | 14 + 29 + 10 + 13 passed |
| `cargo test --lib --test record_feedback --test source_rbj --test allocations --locked` | 6 unit + 11 record + 5 RBJ + 11 allocation passed |
| `cargo test --test record_feedback --test source_rbj --test cli --locked` | 11 + 5 + 50 passed |
| `cargo fmt --check` | PASS после rustfmt |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| `cargo test --all-targets --locked` | **532 total**, 0 failed/ignored |
| `cargo test --all-targets --release --locked` | **532 total**, 0 failed/ignored |
| `cargo test --all-targets --locked -- --list` | Подтверждено **532** test entries |
| `cargo test --doc --locked` | 1 passed |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked` | PASS; 13/13 WAV parity и полный timing output |

В каждом all-targets профиле aggregate: **6 library unit + 11 allocation + 515 остальных integration = 532 test result**. Integration включая allocation — 526; нулевой main-binary suite добавляет 0. Сумма debug/release не используется как per-profile total. Ignored tests отсутствуют.

Record corpus покрывает sizes 1/2/4/32 с checked exact/over VM budget, mixed `Sig`/`Sig64`/`U64`, nested/Bool/Stereo outputs, fresh/shared/two Engines, reset/partitions/debug stripping и None/Baseline. Malformed IR/bytecode получает explicit verifier errors. Unit-level VM check читает private slots и доказывает, что failed последний field не оставляет committed prefix.

RBJ corpus покрывает impulse, high-Q 200 ms, dynamic zero/Nyquist/above-Nyquist с повторным входом в working range, negative cutoff, input/cutoff/q source origins и reset. Structurally valid artifact injections доказывают checked nonfinite output, final narrow и каждый из четырёх histories. Реальные CLI processes с embedded stdlib повторяют native WAV на blocks 1/128/256.

## Benchmark 7G.3

Команда: `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked`.

- Base commit: `d301ccbf8bed937b6e076efeda2512830b28242d`; tree во время прогона: dirty, 30 status entries. Это working-tree diagnostic evidence.
- Linux x86_64, AMD Ryzen 9 7945HX with Radeon Graphics, 32 logical CPUs; Rust 1.99.1, release/bench, locked dependencies. `Cargo.lock` FNV-1a 64 `3f85e87369eba79f`.
- 48 000 Hz, 128 frames, block interval 2666.666667 µs, offline audio 200 ms; 5 warmup и 31 measured series, VM series — 128 blocks. Compile/create/VM-only/offline E2E разделены; graph/resource identity выводится в CSV.
- Все 13 workloads прошли native/source × None/Baseline WAV parity.

| RBJ mode | Source VM µs/block | Native VM µs/block | Source E2E µs/200 ms | Native E2E µs/200 ms | Source/native VM / E2E |
|---|---:|---:|---:|---:|---:|
| `None` | 77.768 (MAD 0.260) | 7.189 (MAD 0.037) | 6359.193 (MAD 83.110) | 594.839 (MAD 5.937) | +981.806% / +969.061% |
| `Baseline` | 71.730 (MAD 1.373) | 5.649 (MAD 0.195) | 5618.316 (MAD 47.492) | 490.356 (MAD 20.185) | +1169.787% / +1045.763% |

Source Baseline compile median/MAD — 472.546/11.874 µs, create — 10.686/0.000 µs; native — 13.060/0.001 и 2.374/0.001 µs. Source Baseline VM занимает 2.689867% block interval, E2E — 2.809158% audio duration. Baseline против source None: VM −7.765%, E2E −11.650%.

A/A RBJ `None`: VM 12.617%, E2E 7.113%, compile 3.155%, create 16.670%; `Baseline`: 3.519%, 7.192%, 0%, 0%. Обе comparisons не проходят одновременный 5% diagnostic threshold. Всего 11/26 A/A source comparisons прошли все четыре threshold. Benchmark не принимается как hard same-source baseline; thresholds не увеличивались.

## Оставшиеся ограничения

- Initial ограничен direct State constructor со static fields; State обязан быть nonempty. Arbitrary record-producing initial, runtime mutation, empty State и generic `Step` не добавлялись.
- Native RBJ остаётся canonical; source candidate доступен только explicit import. Absolute stress/backend decisions относятся к 7G.4+, deletion — к 7G.6.
- Timing относится к dirty working tree и не является accepted commit-bound/reference-host baseline. Functional correctness и measured zero-allocation scenarios не затронуты этим ограничением.

## Следующий gate

Полный 7G.3 DoD выполнен. Следующий production-этап — только **7G.4**; 8A остаётся заблокированной до полного 7G.6.
