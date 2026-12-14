# Corrective 7G.6 — Native deletion, explicit-import break и pre-8A acceptance

- Статус: завершён 2026-12-14 по `SPEC.md` 0.24.0 и ADR 0034/0037; полный DoD и clean commit-bound performance acceptance пройдены.
- Источник требований: `SPEC.md` §5.20, §8, §9 (7G.6), §10.2.
- Связанные ADR: 0009, 0024–0026, 0029–0031, 0034–0039.
- Точный task/allowlist: `docs/development/tasks/stage-07g6-native-deletion-explicit-import.md`.
- Implementation commit: `e0db04e39a14e97180014dd1177306ac9fd69f8a`, без push. Финальная документация записана отдельным следующим локальным commit.
- Следующий production-этап: только 8A по отдельной задаче и allowlist; её реализация в этот diff не входит.

## Контекст и входная точка

Входной HEAD — `1cf205b` на `stage-7G`, чистое рабочее дерево. Corrective 7G.5 уже перевёл все 13 inventory algorithms на canonical source и установил первый accepted source baseline на `a81a1f5b3b1133d684ad761988645779584f2727`. До 7G.6 сохранялись algorithm-specific builtins, native mirrors и legacy `FrameKernelIr` expansion для old unqualified programs.

Пользователь разрешил полный production diff и два локальных commit без push: implementation, затем acceptance/documentation. Pre-deletion benchmark на чистом `1cf205b` подтвердил оба supported Engine absolute budget и A/A до удаления.

## Фактическая реализация

- Удалены 13 algorithm-specific builtin descriptors/`BuiltinId`: `gain`, `mix`, `pan`, `sine`, `phasor`, naive `saw`/`square`/`triangle`, `saw_polyblep`, `square_polyblep`, `one_pole_lowpass`, `biquad_lowpass`, `noise`. Остались 27 общих Kernel descriptors.
- Удалены соответствующие Typed/IR/bytecode operations, lowering/codegen/verifier/reuse paths, VM states/dispatch, production oscillator/filter/noise DSP и legacy `FrameKernelIr` expansion. Legacy-only `EnsureFinitePosition`/`EnsureFiniteState` также удалены из Kernel IR, safe interpreter и Cranelift compiler.
- `src/dsp/` сохраняет только общие delay, scalar/wide/word feedback, phase и ошибки. `stdlib/native/` удалён; CLI embeds только canonical `mixing.ln`, `oscillators.ln`, `filters.ln`, `random.ln`.
- Все valid fixtures и generated programs переведены на явные canonical imports с per-fixture SourceId/span updates. Orphan native-only fixtures удалены.
- Каждый из 13 old unqualified names получает обычный `E2102` с entry `SourceId(0)` и exact callee byte span. Source prelude, compiler redirects и algorithm fallback отсутствуют.
- Независимые native algorithms находятся в `test-support/reference/native.rs`; generated/stress oracles и benchmark expectations не вызывают production algorithm code.
- Сохранены arithmetic/conversions/math, compare/select/lazy select, `phase`/`phase_step`/`sample_rate`, bounded delay, scalar/record feedback, stereo/output, optimizer, Engine/hosts и provider conflict rules.
- Core/CLI сохраняют reference VM default. Adapter `Auto` по-прежнему выбирает Cranelift только на x86-64 Linux и reference VM на остальных targets без error-triggered fallback.

## Проверки и totals

| Команда | Фактический результат |
|---|---|
| `cargo test --all-targets --locked` | **555 total**, 0 failed/ignored |
| `cargo test --all-targets --release --locked` | **555 total**, 0 failed/ignored |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked` | **24 total**, 0 failed/ignored |
| `cargo test --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --release --locked` | **24 total**, 0 failed/ignored |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |
| `cargo clippy --manifest-path backends/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings` | PASS |
| `cargo fmt --check` / adapter `cargo fmt --check` | PASS |
| `cargo test --doc --locked` | 1 passed |
| `cargo test --doc --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked` | 0 tests, PASS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` | PASS |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --manifest-path backends/frame-kernel-cranelift/Cargo.toml --locked` | PASS |
| `LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked` на clean implementation commit | 13/13 independent native parity; 15/26 A/A valid |
| `taskset -c 8 ... LINEN_BACKEND_BENCH=1 cargo bench --manifest-path backends/frame-kernel-cranelift/Cargo.toml --bench backend --locked` | 28/28 bitwise parity; required Engine gates PASS |
| `cargo run --locked -- check fixtures/valid/stage-07g5/beep.ln` | PASS; обновлённый §4.2 SPEC example также прошёл real CLI check из temporary source |
| `git diff --check` | PASS |

Root per-profile aggregate: **6 library unit + 12 allocation + 537 other integration = 555 tests**; integration включая allocation — 549. Adapter per-profile aggregate: **1 unit + 2 allocation + 3 Engine + 1 host + 11 parity + 1 smoke + 4 state + 1 stress = 24**.

Общий corpus покрывает canonical algorithms в `None`/`Baseline`, reference VM/safe/Cranelift samples и PCM, analytic/native vectors, diagnostics и origins, late errors, reset/poison, partitions, fresh/shared/two Engines, debug stripping, exact/over resources, canonical CLI/WAV, offline/realtime Engine paths и separate creation/steady-state allocations. Render/reset/callback measured steady-state allocations равны нулю; compile/create измеряются отдельно.

Production census не находит удалённые algorithm-specific `BuiltinId`/`NodeOp`/`Instruction`, production `stdlib/native` references или обращения independent native oracle к production DSP. Placeholders и новые ignored tests отсутствуют.

## Pre-deletion evidence

Clean `1cf205b`, Linux x86-64, AMD Ryzen 9 7945HX, Rust 1.99.1, 48 kHz/128 frames:

| Mode | Supported Engine p50/p95/p99 µs | Offline 200 ms | A/A block/offline | Absolute gate |
|---|---|---:|---:|---|
| `None` | 468.986 / 515.291 / 586.529 | 35.996 ms | 1.653% / 1.154% | pass |
| `Baseline` | 468.987 / 491.545 / 607.902 | 34.686 ms | 1.126% / 1.788% | pass |

Accepted same-source reference point для deletion — `a81a1f5b3b1133d684ad761988645779584f2727`, а эти более поздние pre-deletion measurements дополнительно подтверждают отсутствие входного performance no-go.

## Clean commit-bound performance acceptance

### Методика и окружение

Принятый прогон выполнен после implementation commit на `e0db04e39a14e97180014dd1177306ac9fd69f8a`, `ENV,tree=` пуст. Reference host: Linux x86-64, AMD Ryzen 9 7945HX, 32 logical CPUs на host; benchmark закреплён через `taskset -c 8`, поэтому измеренный affinity count — 1. Toolchain Rust 1.99.1 (`x86_64-unknown-linux-gnu`), bench profile. Root lock FNV-1a `3f85e87369eba79f`, adapter lock `c553d5f30658f6f5`.

Sample rate 48 kHz, block 128 frames, block interval 2666.667 µs, offline duration 200 ms. Micro/E2E: 5 warmup и 31 measured series, median/MAD. Stress: 256 warmup и 4096 measured blocks, p50/p95/p99. Строки `PARITY` — 28/28 workload/mode; все VM/safe/compiled/Engine values и independent native expectations совпали bitwise.

Stress graph hash `f2e952defd013452`: 4210 nodes, 4211 bytecode instructions, 128 states, 449 blocks. `None`/`Baseline`: 6178/6371 scalar values, 6211/6404 operations, 53 940/54 712 working bytes, 0 delay bytes, 68 064 machine-code bytes.

### Supported Engine absolute stress

| Mode | p50 µs | p95 µs | p99 µs | MAD µs | Offline 200 ms | Absolute budget |
|---|---:|---:|---:|---:|---:|---|
| `None` | 242.211 | 295.640 | 311.075 | 4.749 | 17.882 ms | pass |
| `Baseline` | 238.649 | 293.265 | 347.881 | 3.562 | 18.059 ms | pass |

Заранее зафиксированные budgets: p50 ≤ 666.667 µs, p99 ≤ 1333.333 µs, offline ≤ 100 ms. Оба режима проходят с запасом.

Все required supported Engine A/A comparisons валидны:

| Workload | Mode | Block A/A | Offline A/A | Verdict |
|---|---|---:|---:|---|
| `gain` | `None` | 1.769% | 1.771% | valid |
| `mix` | `None` | 3.637% | 1.769% | valid |
| `source_dsp_stress_16` | `None` | 0.421% | 1.201% | valid |
| `gain` | `Baseline` | 3.509% | 1.769% | valid |
| `mix` | `Baseline` | 3.508% | 3.508% | valid |
| `source_dsp_stress_16` | `Baseline` | 0.266% | 0.845% | valid |

### Same-source regression против accepted 7G.5 baseline

Сравнивается тот же `source_dsp_stress_16` на том же reference host с `a81a1f5b3b1133d684ad761988645779584f2727`.

| Mode | p50 before → after | Median block change | p99 before → after | Offline before → after | Offline change |
|---|---|---:|---|---|---:|
| `None` | 470.183 → 242.211 µs | −48.486% | 559.233 → 311.075 µs | 34.861 → 17.882 ms | −48.705% |
| `Baseline` | 471.365 → 238.649 µs | −49.371% | 560.414 → 347.881 µs | 34.514 → 18.059 ms | −47.676% |

Новых regressions нет; порог +5% соблюдён. Этот clean supported Engine result становится новым accepted source baseline. Aggregate Engine improvement против source reference VM на том же прогоне — **90.948%** в `None` и **91.232%** в `Baseline`.

### Compile/create и другие execution rows

| Mode | Source compile | IR lowering | JIT | Adapter Engine creation | Machine code |
|---|---:|---:|---:|---:|---:|
| `None` | 70.407 ms | 25.803 ms | 31.574 ms | 69.398 ms | 68 064 bytes |
| `Baseline` | 81.506 ms | 27.175 ms | 32.010 ms | 71.222 ms | 68 064 bytes |

Engine creation исключает source compile и включает lowering/JIT/state creation. Эти costs не входят в steady-state block/offline timings.

Для прозрачности остальные stress rows того же прогона:

| Mode | Executor | p50 µs | p99 µs | Offline 200 ms | Absolute budget |
|---|---|---:|---:|---:|---|
| `None` | Reference VM | 2874.477 | 3960.866 | 211.065 ms | false |
| `None` | Safe interpreter | 5289.464 | 5832.065 | 410.275 ms | false |
| `None` | Low-level compiled | 238.650 | 307.513 | 17.870 ms | pass |
| `Baseline` | Reference VM | 2876.851 | 3295.971 | 219.824 ms | false |
| `Baseline` | Safe interpreter | 5530.486 | 6108.706 | 440.901 ms | false |
| `Baseline` | Low-level compiled | 237.462 | 321.761 | 18.917 ms | pass |

Accepted production performance verdict относится к supported Cranelift Engine по ADR 0037. Reference VM остаётся Core default/portability oracle, safe interpreter — experimental oracle. Эти rows публикуются без выдачи reference/safe за realtime-ready stress execution.

### Timing noise и повторы

Первоначальный working-tree benchmark и два первых clean unpinned повтора не принимались для hard acceptance из-за required Engine A/A выше 5% на отдельных микроworkloads. Thresholds, series counts и код не менялись. Принятый третий clean прогон использовал CPU affinity и прошёл все required Engine A/A.

В принятом прогоне остаются diagnostic A/A выше 5% вне supported Engine: safe `gain`/`mix` `None`, low-level compiled `gain`/`mix` `None`, compiled `gain` `Baseline`, reference VM stress `None` block 7.272%, compiled stress `Baseline` offline 6.453%. Эти результаты ограничивают corresponding micro claims и не используются как accepted baseline. Clean migration benchmark подтвердил 13/13 parity, но только 15/26 A/A valid; его VM micro timings отдельным accepted baseline не являются.

## Definition of Done

- [x] 13 algorithm builtins/native mirrors и production implementation paths удалены.
- [x] Old unqualified calls получают exact ordinary `E2102`; source prelude/redirect отсутствуют.
- [x] Fixtures/examples/generated programs используют explicit canonical imports; diagnostics пересчитаны per fixture.
- [x] Independent test-only algorithms не вызывают production algorithm code.
- [x] Полный root/adapter functional/backend/resource/allocation/static/doctest/rustdoc corpus зелёный в debug/release без ignored tests.
- [x] Absolute realtime/offline stress и same-source regression gates пройдены на reference host.
- [x] Implementation commit и clean measurements выполнены; report содержит commands/totals/timings/environment/limitations.
- [x] SPEC/ADR/AGENTS/README/roadmap отмечают 7G.6 завершённым и следующим только 8A; финальная документация оформлена отдельным локальным commit без push.

## Оставшиеся ограничения

Compiled target — только `x86_64-unknown-linux-gnu`; другие targets используют reference через adapter `Auto`, explicit Cranelift возвращает `UnsupportedTarget`. Каждый adapter constructor создаёт отдельный compiled kernel; JIT/executable creation оплачивается отдельно.

Synthetic stress не доказывает FM/polyphony/VST3/device readiness, cross-platform bitwise output или production-grade realtime. Events, ADSR, PM, voices, probes/analysis/inspection остаются последующими этапами. Исторические commit-bound 6H after-benchmark и 7E timing evidence остаются release-blocking пунктами Core 0.1 RC и не закрываются этим этапом.

8A разблокирована как следующий этап только после этого acceptance; её контракт и реализация требуют отдельной задачи и allowlist.
