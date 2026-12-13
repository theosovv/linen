# Corrective 7G.4 — `FrameKernelIr` и backend decision spike

- Статус: завершён 2026-12-13 по `SPEC.md` 0.22.0 и ADR 0036; Cranelift выбран candidate для 7G.5, commit-bound DoD принят.
- Источник требований: `SPEC.md` 0.22.0 §5.20, §9 (7G.4), §10.2; source-first спека §5/§7.5/§8.4.
- Связанные ADR: 0005, 0009, 0021, 0029, 0030, 0035, 0037, 0038.
- Точный task/allowlist: `docs/development/tasks/stage-07g4-frame-kernel-backend-spike.md`.
- Блокирует: 7G.5–7G.6 и 8A.

## Контекст и входная точка

Входной HEAD — `0a5f947ce600c7b6f97a88f67400e8c728977096` на `stage-7G`, чистое рабочее дерево. 7G.3 реализовал atomic record feedback и source RBJ. Текущая sample-major block VM хранит каждый typed temporary в отдельном block buffer; отклонённый `FusedBlock` эту стоимость не устранял.

Пользователь поручил агенту полный 7G.4, выбрал отдельный Cranelift spike crate и разрешил один финальный локальный commit без push для обязательных commit-bound measurements.

## Принятый объём

- Typed scalar `f32`/`f64`/`u64`/`bool` SSA, explicit acyclic lazy blocks, ordered effects и Stereo как два channels.
- Lowering из verified bytecode с явным отклонением native-only algorithm instructions.
- State layout для phase/scalar/record feedback/delay, checked scalar/non-delay/delay resources и origin/source-instruction side tables.
- Safe preallocated scalar interpreter с eager/lazy order, checked failures, atomic group commit, poison/reset и structured errors.
- Отдельный `spikes/frame-kernel-cranelift/` crate, один x86-64 target profile и изолированная executable/FFI unsafe boundary.
- Fixed/generated VM/safe/compiled corpus, malicious verifier tests, allocation/resource coverage и deterministic stress benchmark.
- ADR backend verdict, фактический report и post-commit release measurements.

## Нецели

Engine/API/CLI backend selection, production default, canonical migration, native deletion, hidden fallback, algorithm-specific source codegen, SIMD/fast-math, AOT packaging/hot reload/stable ABI, новые target profiles и 8A+ не входят в этап.

## Порядок реализации

1. [x] Изучены SPEC/ADR/source-first contracts, текущий bytecode/VM/tests и чистое дерево; согласованы full-stage allowlist, adapter и commit policy.
2. [x] Приняты архитектурные contracts ADR 0036 и точный task.
3. [x] Реализованы IR/lowering/verifier и safe scalar execution.
4. [x] Добавлены fixed/generated/diagnostic/state/resource/allocation suites.
5. [x] Реализован Cranelift adapter и общий compiled corpus.
6. [x] Добавлены stress/backend benchmarks; focused debug suites выполнены, полный debug/release/static набор выполняется после measurements.
7. [x] Зафиксирован Cranelift verdict, создан commit `6f926b0c70602342e3e613e6e1dce4e41da95bdf`, повторены benchmarks и обновлены current-state documents.

## Проверочная матрица

| Область | Обязательные случаи | Oracle |
|---|---|---|
| IR/verifier | SSA/types/init/scopes/branches/states/groups/output/origins/resources | Explicit malformed artifacts/errors |
| Pure/generated | Все widths, wrapping/NaN/Inf boundaries, nested lazy, conversions | Existing VM и independent pure evaluator |
| Stateful | Phase/delay/scalar/group feedback, endpoints/reset/failure atomicity | VM и independent state machines |
| Compatibility | `None`/`Baseline`, partitions, debug stripping, fresh/shared/two instances | Bitwise samples/PCM и exact diagnostics |
| Cranelift | Same IR/corpus, helpers/errors/reset/drop/target/executable boundary | Safe/VM parity и фактический pinned API |
| Resources/performance | Exact/over/zero allocations, absolute stress/simple paths, compile/create/A-A | Checked counts и release timings |

## Фактическая реализация

- `src/kernel/ir.rs` содержит typed scalar SSA, explicit blocks/lazy branches, ordered operations, state descriptors и source/origin side tables. `lower.rs` принимает verified bytecode, материализует scalar-to-audio conversions и явно отклоняет native-only algorithm instructions.
- `src/kernel/verify.rs` проверяет SSA initialization/types/scopes, block ownership/purity, state/group protocols, output, origins и resources. `state.rs` содержит preallocated scalar banks, phase/delay/feedback states, group scratch и output scratch; `execute.rs` реализует safe interpreter и общий block lifecycle для compiled closure.
- `spikes/frame-kernel-cranelift/` использует pinned Cranelift 0.138.0, один x86-64 Linux target, universal operation translation, direct Rust helpers и owning `CompiledProgram`/`CompiledKernel`. JIT compile/create разделены; executable pages освобождаются в `ModuleSlot::drop`.
- Fixed/generated suites покрывают 13 source algorithms × `None`/`Baseline`, 32 all-width seeds, nested lazy, scalar/record groups 1/2/4/32, Bool/Stereo output, delay, failed last field, partitions/reset/poison/debug stripping/resources/allocations. VM/safe/compiled сравниваются побитово; diagnostics отображаются через исходный bytecode instruction в существующий renderer.
- `test-support/reference/stress.rs` детерминированно создаёт source/native `source_dsp_stress_16`. Полный 200 ms corpus совпадает native/VM/safe/compiled побитово; source graph содержит 128 state slots.
- `spikes/frame-kernel-cranelift/benches/backend.rs` публикует environment/graph/lock identity, compile/lower/JIT/create, steady-state/offline, A/A, native ratios, resources и stress p50/p95/p99. Post-commit прогон остаётся обязательным.

## Найденные и исправленные defects

1. **Lazy destination lowering:** тип destination сначала ошибочно искался как уже initialized parent register. Теперь тип определяется из typed `GroupOperand`; 13-algorithm corpus является regression.
2. **Sparse NodeId в bytecode codegen:** после CSE group write/output IDs не обязаны совпадать с `graph.nodes` positions, а число узлов не является верхней границей ID. Group commit теперь ищет узлы по фактическому ID, feedback/rate slots используют `max(NodeId)+1`. Минимальный `fixtures/regression/stage-07g4-sparse-group-commit.ln` доказывает sparse reference и VM/safe parity; полный stress проходит.
3. **Cranelift feedback-read ABI:** declared helper не содержал state argument; CLIF verifier отклонил вызов. Сигнатура исправлена, весь stateful corpus проходит.
4. **Compiled failed-field origin:** общий error block перезаписывал точный failed `StateId` первым group field. Helper-specific failure теперь сохраняется; direct compiled test доказывает unchanged slots и правильный StateId.

## Фактические проверки и measurements

| Команда | Результат |
|---|---|
| `cargo test --test frame_kernel --test kernel_verify --test kernel_properties --test kernel_state --test kernel_stress --locked` | 4 + 6 + 2 + 3 + 2 passed |
| `cargo test --test allocations spec_10_1_stage7g4_safe_kernel_render_error_and_reset_have_zero_allocations --locked` | 1 passed |
| `cargo fmt --check` / spike `cargo fmt --check` | PASS |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| Spike `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| `cargo test --all-targets --locked` | **552 total**, 0 failed/ignored |
| `cargo test --all-targets --release --locked` | **552 total**, 0 failed/ignored |
| Spike `cargo test --all-targets --locked` | **14 total**, 0 failed/ignored |
| Spike `cargo test --all-targets --release --locked` | **14 total**, 0 failed/ignored |
| `cargo test --doc --locked` | 1 passed |
| Spike `cargo test --doc --locked` | 0 tests, PASS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| Spike `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked` | 13/13 parity; 4/26 A/A comparisons прошли все 5% thresholds |
| `LINEN_BACKEND_BENCH=1 cargo bench --manifest-path spikes/frame-kernel-cranelift/Cargo.toml --bench backend --locked` | 28/28 workload/mode parity groups; полный timing/stress output |
| `cargo test --all-targets --locked -- --list` | Audited **552** entries |
| `git diff --check` | PASS |

Root per-profile aggregate: **6 library unit + 12 allocation + 534 other integration = 552**; integration включая allocation — 546. Historical 7G.3 total был 532, а добавлено 18 root tests, однако audited HEAD `0a5f947` уже содержал 13 `record_feedback` tests вместо 11 в historical report. Таким образом исходный текущий HEAD имел 534 tests, а новый total — 552. Historical verification results не переписываются; здесь зафиксирован фактический per-target list текущего HEAD.

Cranelift per-profile aggregate: **1 allocation + 1 host/PCM contract + 6 parity + 1 smoke + 4 state + 1 stress = 14**. Stress tests повторяют все 9600 frames на native/VM/safe/compiled в `None`/`Baseline`.

### Working-tree backend decision run

Базовый commit — `0a5f947ce600c7b6f97a88f67400e8c728977096`, tree во время прогона dirty; это decision-spike evidence, не commit-bound acceptance. Linux x86_64, AMD Ryzen 9 7945HX with Radeon Graphics, 32 logical CPUs; Rust 1.99.1, release/bench. Root lock FNV-1a 64 `3f85e87369eba79f`, spike lock `5d9fc22bbbdd7a6d`. 48 kHz, 128 frames, 5 warmup/31 measured series, VM series 128 blocks; stress — 256 warmup/4096 measured blocks.

| Mode | Backend | Block median µs | p50/p95/p99 µs | Offline 200 ms µs | Absolute budget |
|---|---|---:|---:|---:|---|
| `None` | VM | 2927.837 | 2900.586 / 3246.091 / 3829.058 | 210659.887 | fail |
| `None` | safe | 4658.586 | 4675.609 / 5031.801 / 5207.523 | 357435.869 | fail |
| `None` | compiled | 214.086 | 216.090 / 261.207 / 311.074 | 16228.095 | pass |
| `Baseline` | VM | 2888.799 | 2666.689 / 2920.774 / 3198.603 | 214260.061 | fail |
| `Baseline` | safe | 4941.690 | 4878.643 / 5310.824 / 5455.674 | 365463.626 | fail |
| `Baseline` | compiled | 216.090 | 214.903 / 258.833 / 270.706 | 16407.395 | pass |

Hard-stress A/A валиден для всех шести backend/mode comparisons. Aggregate block sum по 14 workloads:

| Mode | VM µs | Safe µs | Compiled µs | Safe improvement | Compiled improvement |
|---|---:|---:|---:|---:|---:|
| `None` | 3067.939 | 4973.231 | 236.561 | −62.103% | +92.289% |
| `Baseline` | 3020.868 | 5261.585 | 238.853 | −74.175% | +92.093% |

Compiled/native stress block ratio — +12.377% `None`, +53.993% `Baseline`; diagnostic 5% native target не достигнут. Native stress block/offline — 190.507 µs/14.518 ms `None`, 140.325 µs/10.846 ms `Baseline`. Compiled проходит absolute budgets во всех cases, VM/safe не проходят.

Stress source compile/lower/JIT для `None`/`Baseline`: 67.961/77.433 ms, 25.081/26.231 ms, 33.408/30.724 ms. Compiled create — 9.477/9.843 ms; code size — 64 128 bytes; working memory — 50 644/51 416 bytes. Все 28 workload/mode groups имеют native/VM/safe/compiled bitwise parity.

Четыре simple A/A comparisons не прошли 5%: `gain/None/compiled` block 5.505%, `mix/None/safe` block 6.617% и offline 5.037%, `mix/None/compiled` offline 5.503%, `mix/Baseline/safe` block 5.160%. Эти measurements не приняты как hard simple-path baseline; thresholds не менялись.

Migration benchmark 13/13 parity, но только 4/26 A/A comparisons прошли все compile/create/VM/E2E 5% thresholds. Accepted same-source baseline не заявлен. Release signed-zero oracle был исправлен через runtime `black_box` values, поскольку Rust min/max допускает любой zero при равенстве; backends сравниваются по `to_bits()` в debug/release.

### Post-commit acceptance

Финальный implementation commit — `6f926b0c70602342e3e613e6e1dce4e41da95bdf`. Backend benchmark начался с clean tree и повторил все 28/28 workload/mode parity groups. Lock hashes и graph identity совпали с pre-commit run; host/toolchain/config неизменны.

| Mode | Backend | Block median µs | p50/p95/p99 µs | Offline 200 ms µs | Absolute budget |
|---|---|---:|---:|---:|---|
| `None` | VM | 5988.943 | 5638.507 / 6434.000 / 7345.850 | 438424.843 | fail |
| `None` | safe | 9329.383 | 9184.994 / 10073.099 / 10342.617 | 689441.665 | fail |
| `None` | compiled | 433.023 | 432.179 / 473.735 / 517.665 | 32001.446 | pass |
| `Baseline` | VM | 5528.439 | 5560.155 / 6292.723 / 6835.321 | 414731.886 | fail |
| `Baseline` | safe | 9722.704 | 9668.240 / 10417.431 / 10683.388 | 740251.164 | fail |
| `Baseline` | compiled | 420.937 | 422.682 / 474.923 / 587.717 | 32211.639 | pass |

Post-commit aggregate:

| Mode | VM µs | Safe µs | Compiled µs | Safe improvement | Compiled improvement |
|---|---:|---:|---:|---:|---:|
| `None` | 6271.957 | 9970.954 | 477.260 | −58.977% | +92.391% |
| `Baseline` | 5776.029 | 10368.070 | 464.423 | −79.502% | +91.959% |

Compiled/safe hard-stress A/A валиден в обоих modes; VM `None` получил 6.009% block A/A и не принят как baseline, VM `Baseline` валиден. Compiled candidate measurements и absolute acceptance валидны без изменения thresholds.

Compiled/native stress block ratio — +20.181% `None`, +58.312% `Baseline`; native block/offline — 360.309 µs/27.336 ms и 265.892 µs/19.821 ms. Diagnostic 5% target не достигнут, absolute candidate gates пройдены.

Stress source compile/lower/JIT `None`/`Baseline`: 135.250/147.740 ms, 47.625/49.959 ms, 61.999/57.836 ms. Compiled create — 19.297/19.188 ms; code size — 64 128 bytes; working memory — 50 644/51 416 bytes.

Простые noisy A/A: `gain/None/safe` offline 10.193%, `gain/None/compiled` block 12.612%, `mix/None/safe` offline 5.686%. Остальные nine gain/mix A/A comparisons прошли 5%; noisy rows не приняты как hard baseline.

Post-commit migration benchmark повторил 13/13 parity, но только 6/26 A/A comparisons прошли все thresholds. Он начался после добавления одного untracked test-only `host_contract.rs`; поэтому его `tree=dirty (1 status entries)` явно записан, а accepted same-source baseline не заявлен. Backend clean-start measurement завершился до изменения production/test binary; последующий test-only файл и documentation updates не меняют production code.

После benchmark добавлен и прогнан `host_contract.rs`: WAV header/PCM16 bytes, empty/oversized/odd-interleaved block, pre-dispatch non-poisoning и reset совпадают для VM/safe/compiled. Финальный Cranelift suite — **14 tests в debug и release**, 0 failed/ignored. Root suite остаётся **552 tests в debug и release**, 0 failed/ignored.

### Backend verdict и оставшиеся ограничения

- **Cranelift выбран production candidate для 7G.5** по correctness, 92% aggregate improvement и absolute stress headroom. Safe interpreter отклонён как production candidate по отрицательному improvement/simple/absolute gates и остаётся experimental test executor.
- Supported Engine configuration, canonical source migration и reference fallback integration относятся к 7G.5. Текущий production Engine/CLI/default и public native/source calls не изменены.
- Candidate ограничен `x86_64-unknown-linux-gnu`; другие targets, real FM/voice workload, cross-platform bitwise output и production-grade realtime не проверялись. Synthetic stress не является FM/polyphony/device guarantee.
- Commit-bound backend acceptance завершена; следующий production-этап — только **7G.5**. Native deletion остаётся 7G.6, а 8A заблокирована до его полного DoD. Финальные documentation updates и test-only `host_contract.rs` остаются post-commit reporting delta без второго commit, поскольку пользователь разрешил один локальный commit; production-код измеренного commit не изменён.
