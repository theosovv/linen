# Corrective 7G.4 — `FrameKernelIr` и backend decision spike

- Статус: завершено 2026-12-13; полный DoD и commit-bound Cranelift verdict приняты, следующий этап только 7G.5.
- Основной stage document: `docs/development/stages/stage-07g4-frame-kernel-backend-spike.md`.
- Источники: `SPEC.md` 0.22.0 §5.20, §9 (7G.4), §10.2; source-first спека §5, §7.5, §8.4, §9; ADR 0036.

## Контекст

7G.3 завершён на `0a5f947ce600c7b6f97a88f67400e8c728977096`; рабочее дерево на начало задачи чистое. Block VM сохраняет отдельные buffers для typed temporaries. Source RBJ и остальные source algorithms уже покрывают inventory общими primitives, но safe/compiled bufferless execution ещё не существует.

Пользователь подтвердил полную реализацию агентом, отдельный experimental Cranelift crate и один финальный локальный commit без push с последующими commit-bound measurements.

## Задача

1. Зафиксировать SPEC 0.22.0 и ADR 0036 с typed bufferless IR, verifier, origins/resources и target/security profile.
2. Реализовать lowering из verified bytecode, malformed IR rejection и safe scalar interpreter с poison/reset/error mapping.
3. Покрыть все общие operations текущих source algorithms, включая nested lazy, delay и atomic RBJ group commit; native-only instructions отклонять явно.
4. Добавить independent/generated VM/safe/compiled differential corpus, resources и allocation acceptance.
5. Реализовать один x86-64 Cranelift target в `spikes/frame-kernel-cranelift/`, не меняя Core unsafe/toolchain policy.
6. Добавить deterministic `source_dsp_stress_16`, absolute/p50/p95/p99/compile/create/A-A/backend measurements.
7. Выполнить полный DoD, зафиксировать backend verdict, создать локальный commit, повторить benchmarks и завершить commit-bound report.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`;
- `docs/**`;
- новый `src/kernel/**`, `src/lib.rs`;
- при непосредственной необходимости `src/bytecode/**`, `src/vm/**`, `src/dsp/**` для общих helper/runtime contracts;
- `tests/**`, `fixtures/**`, `test-support/**`, `benches/**`, `Cargo.toml` только для bench targets;
- `spikes/frame-kernel-cranelift/**`, включая отдельные `Cargo.toml`/`Cargo.lock`.

Root dependencies/`Cargo.lock`, toolchain, CI, `src/main.rs`, `src/engine.rs`, `src/api.rs`, `src/render/**`, `src/syntax/**`, `src/sema/**`, `src/ir/**`, `stdlib/**` и historical reports не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Supported Engine/backend configuration, production default, hidden fallback, CLI changes и realtime host integration (7G.5).
- Canonical source switches, public examples migration, native deletion и explicit-import break (7G.5–7G.6).
- Algorithm-specific compiled source functions, hidden native substitution или обязательный JIT для reference path.
- SIMD, fast-math, reassociation, FMA contraction, numeric tolerance changes, AOT packaging, caching, serialization, stable ABI и hot reload.
- Events/ADSR/PM/voices/probes, 8A+, package/workspace infrastructure и другие target backends.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Typed bufferless IR | All-width constants/arithmetic/conversion/math/select, scalar slots и resource counts | Явные SSA shapes и independently вычисленные values/bytes |
| Verifier | Unknown/uninitialized/mistyped/duplicate values, malformed blocks/groups/output/origins/resources | Explicit `KernelVerifyError` variants |
| Safe execution | VM/safe bitwise corpus, partitions/reset/poison/state isolation/debug stripping | Existing VM плюс independent reference, не safe interpreter как собственный expected |
| Diagnostics | Structured error → source instruction → existing renderer | Exact code/kind/SourceId/spans/labels/frame |
| Record feedback | RBJ endpoints, failed output/first/middle/last next, unchanged state | Independent naive group/f64 RBJ recurrence |
| Generated corpus | Fixed-seed pure/lazy/state graphs на VM/safe/compiled | VM и independent eager pure evaluator |
| Cranelift | Same IR/corpus, math/helper/error/reset/drop и target rejection | Safe/VM parity; фактический pinned API |
| Resources/allocations | Exact/over limits, creation отдельно, steady-state/reset | Independently вычисленные sizes и allocation counter |
| Performance | Source `None`/Baseline × VM/safe/compiled, native diagnostic, stress и simple paths | Timed release median/MAD/p50/p95/p99/A-A на одном host |

Expected не вызывает проверяемую implementation. Audio parity побитовая там, где VM/source path сейчас bitwise; independent transcendental tolerance не увеличивается. Diagnostics проверяют code/kind, `SourceId`, primary/secondary spans, label order и absolute frame.

## Критерии приёмки

- [x] Один `FrameKernelIr` обслуживает safe и Cranelift candidates без per-node block buffers.
- [x] Все source algorithm operations, nested lazy, delay и atomic group commit работают; malformed IR отклоняется до execution.
- [x] Samples/PCM/diagnostics/state/reset/partitions/resources/allocations проходят общий corpus.
- [x] Cranelift target/security/dependency/drop costs доказаны; Core `forbid(unsafe_code)` и pinned toolchain сохранены.
- [x] `source_dsp_stress_16` и hard/simple benchmarks публикуют absolute timings, p50/p95/p99, compile/create, A/A, parity и resource deltas.
- [x] ADR 0036 содержит evidence-based Cranelift candidate для 7G.5; safe candidate отклонён, ни один spike не является production default.
- [x] Полный debug/release/general/compatibility/differential/properties/allocation/static/doctest/rustdoc набор зелёный.
- [x] Финальный локальный commit `6f926b0c70602342e3e613e6e1dce4e41da95bdf` создан без push; backend benchmark повторён с clean start, migration limitations и фактические результаты записаны.

## Обязательные команды

Focused test targets:

```bash
cargo test --test frame_kernel --test kernel_verify --test kernel_properties --test kernel_state --test kernel_stress --locked
cargo test --test allocations spec_10_1_stage7g4_safe_kernel_render_error_and_reset_have_zero_allocations --locked
cargo test --manifest-path spikes/frame-kernel-cranelift/Cargo.toml --all-targets --locked
cargo clippy --manifest-path spikes/frame-kernel-cranelift/Cargo.toml --all-targets --locked -- -D warnings
```

Общий набор:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
LINEN_MIGRATION_BENCH=1 cargo bench --bench migration --locked
LINEN_BACKEND_BENCH=1 cargo bench --manifest-path spikes/frame-kernel-cranelift/Cargo.toml --bench backend --locked
# После финального commit: повторить оба release benchmark и проверить clean tree.
git diff --check
```

## Отчёт об исполнении

Завершено. `FrameKernelIr`, safe interpreter и отдельный Cranelift candidate проходят общий fixed/generated/state/PCM/resource/allocation corpus. Root debug/release — по **552 tests**, Cranelift — по **14 tests**, 0 failed/ignored. Commit-bound Cranelift stress проходит absolute budgets в `None`/`Baseline`; safe production candidate отклонён. Полный diff, defects, timings, A/A limitations и post-commit reporting delta находятся в основном stage document 7G.4. Следующий этап — только 7G.5.
