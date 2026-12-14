# Corrective 7G.2 — Cleanup и semantic stabilization

- Статус: завершён 2026-12-13 по `SPEC.md` 0.20.0; следующий и только следующий production-этап — 7G.3.
- Источник требований: приложенная «Linen — source-first DSP перед 8A» 1.0 §2, §7–§9 (7G.2), `SPEC.md` 0.20.0.
- Связанные ADR: 0030, 0031, 0032, 0034, 0035, 0037.
- Блокирует: 7G.3–7G.6 и 8A; historical 7G/7G.1 reports не переписывались.

## Контекст и audit verdict

Входная точка — ветка `stage-7g2-source-first`, commit `3ef1ac8890011fd45225779ed492681c255c68d7`. Приложенный audit зафиксировал зелёный debug/release/static suite с **501 test result per profile** (5 library unit + 10 allocation + 486 остальных integration), один doctest и отдельный migration benchmark. Эти numbers относятся к входному audit; фактическая приёмка 7G.2 после добавления tests приведена ниже.

| Область | Verdict | Результат 7G.2 |
|---|---|---|
| Typed `Sig64`/`U64`/`Bool`, math/conversions/select | Полезная semantic база | ADR 0030, implementations и coverage сохранены |
| Dual source/native modules и independent oracles | Правильная migration база | Сохранены; canonical switches/deletion не выполнялись |
| `lazy_select*` | Семантически полезен отдельно от fusion | Принят ADR 0035 после расширенной semantic/verifier матрицы |
| `FusedBlock` | Не устранял buffers, arithmetic и dynamic dispatch | Полностью удалён из artifact/Baseline/verifier/VM/reuse |
| Record feedback/RBJ | Отдельная language/IR/VM задача; ADR 0033 недостаточен для output/next endpoints | Только специфицирован gate 7G.3; implementation не начинался |
| Universal native/source 5% deletion gate | Смешивал correctness, product headroom и regression policy | ADR 0037 заменил его для последующих этапов; historical decisions сохранены |
| Backend/source-only deletion | Самостоятельные измеряемые этапы | Оставлены 7G.4–7G.6; 8A заблокирована |

Структурная причина отказа от fusion подтверждена непосредственным чтением входного кода: `src/bytecode/fuse.rs` только группировал pure instructions, а `src/vm/execute.rs` снова вызывал `execute_pure_instruction` для каждой nested instruction. Промежуточные register writes и per-operation dispatch сохранялись, а nested execution layer добавлялся.

## Объём и нецели

Точный allowlist находится в `docs/development/tasks/stage-07g2-cleanup-semantic-stabilization.md`. Diff ограничен нормативными/current-state docs 7G.2, перечисленными bytecode/VM files, тремя test suites и `benches/migration.rs`. Dependencies/toolchain/stdlib/fixtures/public algorithm compatibility и historical reports не изменялись. Приложенная исходная спека осталась untracked пользовательским файлом без изменений.

Record feedback, source RBJ, `FrameKernelIr`, safe/compiled backend, Cranelift, canonical source switches, native deletion, explicit-import break и 8A+ не реализовывались. Numeric widths/order/formulas, diagnostic tolerances, CLI/WAV/Engine и public native/source calls сохранены.

## Порядок реализации

1. [x] Проверены входной branch/commit, SPEC/ADR/7G.1/source-first audit и фактические files/tests.
2. [x] До production-изменений приняты SPEC 0.20.0, ADR 0035/0037, отдельный task и roadmap 7G.2–7G.6.
3. [x] Удалён `FusedBlock`; fusion-only tests заменены semantic equivalents.
4. [x] Расширена и принята самостоятельная lazy-матрица, включая generated nested/eager-error corpus.
5. [x] Расширен benchmark и выполнен isolated release/bench timing run.
6. [x] Пройден focused и полный debug/release/static/doctest/rustdoc/allocation DoD; результаты записаны ниже.

## Удалённые WIP APIs и execution paths

- Удалён файл `src/bytecode/fuse.rs` вместе с `fuse_pure_blocks`, group flushing и fused-layout construction.
- `src/bytecode/codegen.rs` больше не вызывает fusion после scalar forwarding/buffer reuse.
- `Instruction::FusedBlock` удалён из `src/bytecode/instruction.rs`; `mod fuse` удалён из bytecode module.
- Fused-specific structural/origin verifier arms удалены из `src/bytecode/verify.rs`.
- Nested fused executor удалён из `Vm::render_into` в `src/vm/execute.rs`.
- Fused-only reuse exclusions удалены из `src/bytecode/reuse.rs`; lazy exclusion сохранена.
- `LazyBlock`, `GroupOperand`, `Instruction::LazySelect` и general `execute_pure_instruction` для conditional pure regions сохранены. Typed `instruction_output` перенесён в verifier и используется только для initialization semantics, а не для создания nested fused artifact.

Search по `src/` и `tests/` после изменения не находит `FusedBlock`, `fuse_pure_blocks`, `mod fuse` или `fused_block`.

## Исправленные lazy verifier defects

Новые regression tests выявили и зафиксировали три проблемы входного experiment:

1. `LazySelect` проверял register ranges, но не совпадение destination/branch output types. Malformed wide select с audio destination мог пройти structural verification и достичь runtime type mismatch. Добавлен `BytecodeVerifyError::InvalidLazySelect`; допускаются только `Sig`/`Sig64`/`U64` destinations с одинаковым typed output обеих branches.
2. Verifier отмечал outputs всех instructions обеих branches инициализированными после `LazySelect`. Это позволяло последующей instruction читать temporary невыбранной branch. Теперь каждая branch проверяется из одинакового входного initialization snapshot, а после select в основном потоке инициализируется только typed destination.
3. `verify_origins` не проверял nested origin count перед индексацией instructions. Добавлен явный `DebugOriginCount` вместо возможного out-of-bounds при malformed metadata.

Минимальные inline regression cases находятся в `tests/migration.rs::spec_4_8_8_lazy_verifier_rejects_non_pure_mismatched_and_leaked_regions` и `spec_4_8_8_lazy_origin_verifier_rejects_invalid_nested_metadata`. Recursive non-pure injection, wrong destination, unknown condition, leaked branch output и unknown nested `SourceId` получают explicit verifier errors.

## Сохранённое и расширенное semantic coverage

### Fusion-specific replacements

- `tests/optimizer.rs`: recursive `FusedBlock` lift counting заменён обычным top-level counting. Exact layout assertions теперь независимо фиксируют 5 instructions для scalar-forwarded `sine * constant`, 7 для reuse-only и 5 для combined mode; origin count равен 5, constant output содержит 3 instructions. Прежние partition/reset/stripping/sample/PCM/verifier/resource assertions и generated corpus сохранены.
- `tests/compatibility.rs`: malformed nested fused instruction заменён malformed top-level `Lift` с unknown scalar register. Тот же `UnknownScalarRegister { instruction: 1 }` проверяется до записи output; WAV creation/error ordering coverage сохранён.
- `tests/migration.rs`: исходный lazy test сохранён и расширен до None/Baseline, blocks `1/3/64/128/256`, variable partitions, exact primary span, полного `Diagnostic` equality и poison/reset. Ни один pre-existing non-fusion test не удалён.

### Независимая lazy-матрица

Migration suite вырос с 17 до 27 tests. Добавлены:

- `Sig`/`Sig64`/`U64` selected-only vectors и dynamic condition ordering;
- nested true/false regions, один shared phase condition и structural Phase → Compare → LazySelect order;
- external input immutability, variable partitions, reset, debug stripping и independent VM instances;
- eager fallback для `ensure_finite*`, `phase_step`, `phase`, delay, feedback mutation и function-local `Pan` eager root;
- pure NaN/Inf/overflow conversion в невыбранной branch без runtime error;
- exact condition/check diagnostics с code, `SourceId`, primary span, secondary-label order и absolute frame;
- fresh per-call/shared binding state при eager fallback и poisoned-until-reset behavior;
- recursive malicious verifier/origin cases;
- deterministic generated nested corpus: depths `1..=5`, seeds `0..5`, 25 expressions, оба optimization modes, blocks `1/3/128` и variable partitions; expected selected values задаются независимой рекурсивной конструкцией;
- generated eager-error corpus для checked expression в true/false branch при true/false condition; все четыре positions сохраняют точный diagnostic в обоих modes.

Существующий stage-7G typed source allocation test продолжает покрывать source PolyBLEP/lazy corpus с zero new steady-state allocations. Полный differential/properties/compatibility/generated optimizer corpus зелёный.

## Фактические проверки

| Команда | Результат |
|---|---|
| `cargo test --test migration --locked` | **27 passed**, 0 failed/ignored |
| `cargo test --test optimizer --locked` | **14 passed**, 0 failed/ignored |
| `cargo test --test compatibility --locked` | **12 passed**, 0 failed/ignored |
| `cargo test --test differential --locked` | **10 passed**, 0 failed/ignored |
| `cargo test --test properties --locked` | **10 passed**, 0 failed/ignored |
| `cargo test --test allocations --locked` | **10 passed**, 0 failed/ignored |
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| `cargo test --all-targets --locked` | **511 total**, 0 failed/ignored |
| `cargo test --all-targets --release --locked` | **511 total**, 0 failed/ignored |
| `cargo test --doc --locked` | **1 passed**, 0 failed/ignored |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked` | PASS; 12/12 workload parity checks и полный timing output |
| `git diff --check` | PASS |

В каждом all-targets профиле фактический aggregate: **5 library unit + 10 allocation + 496 остальных integration = 511 test result**; integration включая allocation — 506. Нулевой main-binary unit suite входит в запуск и добавляет 0. Нет ignored tests. Сумма двух профилей не используется как per-profile total.

## Benchmark 7G.2

### Environment и методика

Команда: `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked`.

- Base commit: `3ef1ac8890011fd45225779ed492681c255c68d7`; tree во время прогона: dirty, 25 status entries. Это **working-tree**, не commit-bound accepted baseline.
- Linux x86_64, AMD Ryzen 9 7945HX with Radeon Graphics, 32 logical CPUs.
- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, release/bench profile, locked dependencies; `Cargo.lock` FNV-1a 64 `3f85e87369eba79f`.
- 48 000 Hz, 128 frames, block interval `2666.666667 µs`; offline audio duration 200 ms / `200000 µs`.
- 5 warmup series и 31 measured series; VM series содержит 128 blocks. Compile/create/VM-only/offline E2E разделены; median/MAD выводятся для каждого.
- Per-workload graph FNV-1a hash, nodes/instructions/registers/states, absolute µs и block/audio-duration percentages включены в CSV.
- Все 12 workloads прошли bitwise WAV parity для native/source и None/Baseline. Native/source 5% выводится только как diagnostic target по ADR 0037.

### Primary absolute timings

В каждой VM/E2E ячейке указано `source / native`, µs. Последняя колонка — source Baseline изменение против source None для VM/E2E. E2E исключает compile и включает offline render в WAV bytes.

| Algorithm | VM None | VM Baseline | E2E None | E2E Baseline | Source Baseline block budget | Source Baseline vs None VM / E2E |
|---|---:|---:|---:|---:|---:|---:|
| gain | 1.373 / 1.345 | 0.900 / 0.909 | 136.541 / 135.354 | 100.922 / 100.922 | 0.033741% | −34.459% / −26.087% |
| mix | 3.005 / 2.968 | 2.504 / 2.347 | 262.397 / 250.524 | 206.593 / 205.406 | 0.093919% | −16.666% / −21.267% |
| pan | 9.823 / 2.746 | 9.369 / 2.226 | 818.061 / 267.146 | 827.560 / 227.965 | 0.351325% | −4.627% / +1.161% |
| sine | 3.488 / 2.504 | 3.432 / 2.319 | 296.830 / 216.092 | 281.394 / 205.406 | 0.128703% | −1.596% / −5.200% |
| phasor | 1.670 / 1.456 | 1.410 / 1.234 | 157.913 / 138.916 | 141.291 / 123.481 | 0.052873% | −15.555% / −10.526% |
| saw | 3.293 / 1.512 | 2.922 / 1.132 | 283.769 / 143.665 | 267.147 / 119.919 | 0.109572% | −11.268% / −5.858% |
| square | 4.091 / 1.456 | 4.174 / 1.132 | 339.572 / 140.103 | 325.325 / 115.170 | 0.156531% | +2.041% / −4.196% |
| triangle | 5.250 / 1.456 | 5.102 / 1.262 | 393.002 / 144.853 | 402.501 / 125.856 | 0.191316% | −2.827% / +2.417% |
| saw_polyblep | 13.598 / 1.568 | 13.283 / 1.262 | 1028.216 / 151.976 | 1009.219 / 125.856 | 0.498116% | −2.319% / −1.848% |
| square_polyblep | 26.668 / 1.614 | 26.696 / 1.391 | 2109.862 / 151.976 | 2095.614 / 135.354 | 1.001103% | +0.104% / −0.675% |
| one_pole_lowpass | 10.806 / 2.198 | 10.009 / 1.651 | 914.234 / 195.907 | 820.436 / 156.726 | 0.375327% | −7.382% / −10.260% |
| noise | 6.846 / 0.826 | 6.493 / 0.798 | 537.855 / 96.173 | 516.483 / 92.611 | 0.243493% | −5.149% / −3.974% |

Для наиболее тяжёлого source Baseline `square_polyblep`: compile median/MAD `357.382/10.686 µs`, create `15.435/0.000 µs`, VM MAD `0.074 µs`, E2E MAD `11.873 µs`; native Baseline compile/create `4.750/1.187 µs`. Полный harness аналогично печатает compile/create/MAD для всех workloads и обоих modes, а также native Baseline-vs-None, а не только source deltas.

Относительный native/source regression остаётся существенным: например, source Baseline `square_polyblep` VM +1818.672% против native. Одновременно его absolute VM time равен около 1.001103% одного block interval, а E2E — 1.047807% audio duration. Это diagnostic single-algorithm evidence; synthetic `source_dsp_stress_16`, p99 и absolute product acceptance относятся к 7G.4+ и здесь не заявляются.

### A/A noise

A/A повторяет каждый source workload/mode с тем же полным measurement harness. Для `within_5_percent_diagnostic` требовалось одновременно ≤5% для VM, E2E, compile и create noise: **10/24** comparisons прошли все четыре порога, 14/24 превысили хотя бы один.

Максимумы прогона: VM noise 9.709% (`mix` Baseline), E2E noise 7.905% (`pan` Baseline), compile noise 7.330% (`triangle` Baseline), create noise 7.399% (`square_polyblep` None). Benchmark остаётся diagnostic и не является flaky functional assertion. Согласно ADR 0037 этот прогон не принят как hard same-source regression baseline; threshold не растягивался, а ограничение явно сохранено.

## Definition of Done

- [x] Production artifact не содержит `FusedBlock` и nested fused executor.
- [x] Pre-existing non-fusion semantics и lazy semantic coverage сохранены; fusion-specific replacements перечислены.
- [x] Lazy прошёл самостоятельную positive/negative/nested/eager/error/verifier/origin/generated матрицу.
- [x] Полный debug/release/static/doctest/rustdoc/allocation suite зелёный; фактические totals записаны.
- [x] Benchmark показывает source/native, None/Baseline, absolute units, median/MAD, environment, graph/lock identity, A/A и Baseline-vs-None.
- [x] SPEC/ADR/AGENTS/README/current roadmap согласованы; следующий этап только 7G.3.

## Оставшиеся ограничения и следующий gate

- Benchmark относится к dirty working tree на базе названного commit; accepted commit-bound/reference-host performance baseline не установлен.
- A/A превышения не позволяют использовать этот прогон как hard same-source regression acceptance. Это не влияет на функциональные результаты 7G.2.
- Record feedback с `Step.output`/`Step.next`, source RBJ, bufferless `FrameKernelIr`, backend decision, canonical source migration, stress corpus/p99 и native deletion остаются нереализованными отдельными этапами.
- Public native/source algorithms и old unqualified calls сохранены. Numeric semantics и diagnostic tolerances не менялись.
- **Следующий этап — только 7G.3. 8A остаётся заблокированной до полного 7G.6 DoD.**
