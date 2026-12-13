# Corrective 7G.5 — Production execution и canonical source migration

- Статус: завершён 2026-12-13 по `SPEC.md` 0.23.0 и ADR 0039; commit-bound DoD принят, следующий этап только 7G.6.
- Источник требований: `SPEC.md` §5.20, §9 (7G.5), §10.2; source-first спека §4–§8.
- Связанные ADR: 0027, 0028, 0030, 0034, 0036, 0037, 0038, 0039.
- Точный task/allowlist: `docs/development/tasks/stage-07g5-production-execution-canonical-source.md`.
- Implementation commit: `a81a1f5b3b1133d684ad761988645779584f2727`, без push.
- Блокирует: 7G.6 и 8A.

## Контекст и входная точка

Входной HEAD — `d2a3ace` на `stage-7G`, чистое рабочее дерево. 7G.4 выбрал Cranelift candidate по общему `FrameKernelIr` и commit-bound absolute budgets. Safe interpreter отклонён как production candidate. Spike зависел от Core, native-only instructions отклонялись kernel lowering, а все source algorithms кроме `gain` ещё не были canonical.

Пользователь поручил агенту полный этап, выбрал Core executor contract + отдельный adapter, adapter compiled default на x86-64, generic lowering legacy builtins и один финальный локальный commit без push.

## Фактическая реализация

- `src/engine.rs` содержит owned `EngineExecutor` (`Debug + Send`) с block-level `sample_index`/`reset`/`render_into`. `Engine` и `OwnedEngine` хранят reference `Vm` либо boxed executor; существующие Core constructors сохраняют VM default. Additional constructors принимают preallocated executor после config/sample-rate/delay validation.
- `src/realtime.rs` принимает готовый `OwnedEngine` через `RealtimeCallback::from_engine` и `RealtimeDevice::start_with_engine`. Существующие constructors продолжают создавать reference Engine. Общий callback сохраняет fail-stop/xrun/reset/lifecycle behavior.
- `backends/frame-kernel-cranelift/` — отдельный supported crate с pinned Cranelift 0.138.0 и собственным lockfile. `ExecutionBackend::{Auto, Reference, Cranelift}` управляет selection. `Auto` использует Cranelift на x86-64 Linux и reference на остальных targets; explicit Cranelift возвращает `UnsupportedTarget` вне target. Ошибки lowering/codegen/create не вызывают fallback.
- `src/kernel/lower.rs` раскрывает legacy oscillator/Pan/noise/filter instructions в общие `Phase`, typed arithmetic/conversions/math/select и checked feedback. `EnsureFinitePosition`/`EnsureFiniteState` сохраняют исходные error classes и source instruction mapping. Legacy RBJ получает четыре feedback slots; все output/next/sample checks предшествуют writes.
- Canonical source всех 13 algorithms находится в `stdlib/mixing.ln`, `oscillators.ln`, `filters.ln` и `random.ln`. Native builtins/mirrors сохранены для pre-7G.6 compatibility. `fixtures/valid/stage-07g5/beep.ln` и `fm-building-blocks.ln` используют explicit imports; старые fixtures не массово переписывались.
- `docs/execution.md` различает Core/adapter defaults, target/fallback/limits и offline/realtime composition. `docs/development/dsp-inventory.md` содержит новую canonical таблицу без переписывания historical decisions.
- Backend benchmark выводит отдельную `engine` row для полного adapter path наряду с прежними VM/safe/low-level compiled rows. Root dependencies/toolchain/CLI и historical reports не менялись.

## Найденные и исправленные defects

1. **Source one-pole Nyquist transition:** scalar feedback сохранял pass-through input как next history, тогда как native contract требует history clear. Source переведён на одно record-feedback field и `step(output, next)`. `spec_7g5_source_one_pole_nyquist_clears_history_before_next_interior_frame` проверяет Nyquist → interior transition против native и independent coefficient; VM/safe/compiled transitions также проверены.
2. **Realtime error priority:** первая интеграция `start_with_engine` создавала Engine до negotiated-config mismatch, меняя существующий error и allocation ordering. Общая проверка восстановлена до Engine creation/stream build; focused regression и полный root suite прошли.
3. **Dependency direction:** прямое подключение spike к Core образовало бы цикл. Вместо workspace/unsafe-in-core реализован узкий executor contract и adapter-owned compiled construction; Core сохраняет `#![forbid(unsafe_code)]`.
4. **Legacy error mapping:** обычный `EnsureFinite` не различал Pan position и node state. Добавлены общие checked classes, compiled failure code и VM mapping; legacy frequency/Pan/filter diagnostics совпадают с reference по kind, code, SourceId/spans и frame.

## Проверки и totals

| Команда | Результат |
|---|---|
| `cargo test --test frame_kernel --test kernel_verify --test kernel_properties --test kernel_state --test kernel_stress --locked` | 4 + 7 + 2 + 3 + 2 = 18 passed |
| `cargo test --test migration --locked` | 30 passed |
| Canonical CLI regression | 1 passed; canonical/legacy Beep WAV совпадают, FM fixture компилируется |
| `cargo fmt --check` / adapter `cargo fmt --check` | PASS |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| Adapter `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| `cargo test --all-targets --locked` | **555 total**, 0 failed/ignored |
| `cargo test --all-targets --release --locked` | **555 total**, 0 failed/ignored |
| Adapter `cargo test --all-targets --locked` | **24 total**, 0 failed/ignored |
| Adapter `cargo test --all-targets --release --locked` | **24 total**, 0 failed/ignored |
| `cargo test --doc --locked` | 1 passed |
| Adapter `cargo test --doc --locked` | 0 tests, PASS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| Adapter `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| Root/adapter `cargo test --all-targets --locked -- --list` | Audited 555 / 24 entries |
| `git diff --check` | PASS |

Root per-profile aggregate: **6 library unit + 12 allocation + 537 other integration = 555**; integration включая allocation — 549. Adapter per-profile aggregate: **1 unit + 2 allocation + 3 Engine + 1 host + 11 parity + 1 smoke + 4 state + 1 stress = 24**.

Общий corpus покрывает 13 canonical и 13 legacy algorithms × `None`/`Baseline`, VM/safe/compiled bitwise samples/PCM, frequency/PolyBLEP boundaries, Pan/filter error kinds, late failure after successful frames, reset/poison, partitions, fresh/shared/two Engines, debug stripping, exact/over resources, canonical CLI/WAV, borrowing/Arc-owned Engine, offline WAV и realtime callback. Render/reset/callback steady-state allocation measurements равны нулю; creation измеряется отдельно.

## Commit-bound performance acceptance

Implementation commit — `a81a1f5b3b1133d684ad761988645779584f2727`. Backend и migration benchmarks запускались после commit с `ENV,tree=` / `tree=clean`. Reference host: Linux x86-64, AMD Ryzen 9 7945HX, 32 logical CPUs, Rust 1.99.1, bench profile. Root lock FNV-1a `3f85e87369eba79f`, adapter lock `c553d5f30658f6f5`. Sample rate 48 kHz, block 128, 5 warmup/31 measured series; stress — 256 warmup/4096 measured blocks.

Stress graph hash `f2e952defd013452`: 4210 nodes, 4211 instructions, 128 states, 449 blocks. `None`/`Baseline`: 6178/6371 scalar values, 6211/6404 operations, 53 940/54 712 working bytes, 68 064 machine-code bytes. Delay bytes — 0.

### Supported Engine absolute stress

| Mode | p50 µs | p95 µs | p99 µs | Offline 200 ms | A/A block/offline | Absolute budget |
|---|---:|---:|---:|---:|---:|---|
| `None` | 470.183 | 522.425 | 559.233 | 34.861 ms | 0.751% / 0.310% | pass |
| `Baseline` | 471.365 | 497.486 | 560.414 | 34.514 ms | 1.858% / 4.700% | pass |

Budgets — p50 ≤ 666.667 µs, p99 ≤ 1333.333 µs, offline ≤ 100 ms. Gain/mix/simple Engine A/A также прошли 5% в обоих modes. Некоторые safe simple comparisons превысили 5% (`None` offline 7.967/9.024%, Baseline gain offline 5.937%); safe interpreter не принимался как supported baseline и остаётся experimental oracle.

| Mode | Reference VM aggregate block µs | Engine aggregate block µs | Engine improvement |
|---|---:|---:|---:|
| `None` | 5711.372 | 508.652 | 91.094% |
| `Baseline` | 5818.518 | 505.316 | 91.315% |

Native stress block ratios для Engine — +28.880% `None` и +78.078% `Baseline`; diagnostic 5% native target не достигнут. ADR 0037 acceptance опирается на correctness, absolute headroom и valid same-source A/A, а не на этот diagnostic ratio.

Compile/create разделены: source compile `None`/`Baseline` — 133.499/153.993 ms, IR lowering — 50.605/50.048 ms, JIT — 61.052/58.240 ms. Полный adapter Engine creation без source compile — 128.463/130.775 ms и включает lowering/JIT/state creation. Steady-state timings не содержат compilation/JIT.

Post-commit migration benchmark подтвердил **13/13 parity**, но только **6/26 A/A comparisons** прошли все 5% thresholds. Поэтому его reference-VM timings не объявляются accepted same-source baseline. Предыдущего accepted source baseline не существовало; текущий clean Cranelift Engine result со всеми required A/A становится первым accepted source baseline по ADR 0037.

Working-tree pre-commit run также прошёл supported Engine absolute budgets: `None` p99 584.066 µs/offline 35.582 ms, `Baseline` p99 553.278 µs/offline 36.408 ms. Эти числа являются decision evidence, а accepted baseline находится в commit-bound таблице выше.

## Definition of Done

- [x] Core/CLI сохраняют reference default; adapter supported path имеет documented target-based Auto и explicit Reference/Cranelift.
- [x] Все legacy и canonical source algorithms работают через общий IR без native/VM fallback.
- [x] Samples/PCM/diagnostics/state/reset/partitions/resources/allocations проходят общий corpus.
- [x] Offline и realtime host используют adapter-created Engine через общий bounded path; negotiated error priority сохранён.
- [x] Все 13 algorithms canonical source; public examples используют explicit imports.
- [x] Absolute stress и valid same-source gates приняты; первый accepted source baseline зафиксирован.
- [x] Полный root/adapter debug/release/general/static/doctest/rustdoc набор зелёный.
- [x] Один локальный commit без push создан; clean commit-bound benchmarks повторены и записаны.

## Оставшиеся ограничения

Compiled target — только `x86_64-unknown-linux-gnu`; другие targets используют reference через adapter Auto, explicit Cranelift возвращает ошибку. Каждый adapter constructor создаёт отдельный compiled kernel; JIT/executable creation оплачивается отдельно. Cross-platform bitwise output, другие architectures, real FM/voice workloads и production-grade realtime не проверялись. Synthetic stress не доказывает FM/polyphony/VST3/device readiness.

Native deletion, `stdlib/native` removal и explicit-import break остаются 7G.6. 8A по-прежнему заблокирована до полного 7G.6 DoD. Исторические 6H/7E commit-bound release items этот этап не закрывает.

Финальные documentation updates являются post-commit reporting delta: пользователь разрешил один implementation commit, а production source/tests/benchmark support в `a81a1f5` после clean measurements не менялись.
