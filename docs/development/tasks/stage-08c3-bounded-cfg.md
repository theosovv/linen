# Подэтап 8C.3 — Bounded CFG folds/each и runtime match

- Статус: **завершён 2026-12-20**; следующий production подэтап — **8C.4** по отдельной задаче и allowlist.
- Источники: `SPEC.md` 0.34.0 §4.11, §5.13, §7.12, §9 (8C), §10; ADR 0046–0048; `docs/Linen 8C — события, scheduler и секвенсор — спека.md` §8C.3.
- Основной будущий acceptance report: `docs/development/stages/stage-08c3-bounded-cfg.md`.
- Входное состояние: production 8C.2 завершён; runtime `Seq`/`Store`/structured layouts работают, bounded loops, inline reducers и selected-arm runtime match отсутствуют.

## Задача

1. Добавить inline-only reducer/body syntax и checked parameter inference для `fold_seq`/`fold_events` и `each_seq`/`each_events` без runtime function values.
2. Реализовать structured bounded CFG в typed lowering, IR, bytecode и `FrameKernelIr`, включая loop-carried structured accumulators, exact resource accounting и verifier rejection of invalid regions/effects.
3. Реализовать read-only folds, effectful ascending iteration и selected-arm exhaustive runtime match с однократным scrutinee evaluation и исходными origins/error priority.
4. Сохранить samples, diagnostics, reset, rollback и отсутствие steady-state allocations в reference VM, safe interpreter и Cranelift при `None`/`Baseline`, partitions и debug stripping.
5. Покрыть empty/single/multiple, structured values, wrong-arm errors/effects, reducer errors, malformed CFG, generated reducers и resource/allocation cases независимыми expected.

## Разрешено менять

Allowlist подтверждён пользователем при старте задачи:

- `src/**`;
- `backends/frame-kernel-cranelift/**`;
- `tests/**`, `fixtures/**`, `test-support/**`;
- `docs/**`;
- `SPEC.md`, `CHANGELOG.md`, `README.md`, `AGENTS.md`.

Изменения ограничены контрактом 8C.3. Dependencies, Cargo manifests/lockfiles, toolchain, CI и публичные CLI-контракты не меняются. Расширение allowlist требует отдельного согласования.

## Нецели

- Host event input/output dispatch, `emit`, current-event identity/policies, EventReport/Trace и nonempty host batches — 8C.4.
- `Scheduler` и его operations — 8C.5; notes/automation/trigger APIs — 8C.6; source sequencer/reset — 8C.7; integrated performance gate — 8C.8.
- Runtime closures/generic values, dynamic dispatch, escaping reducers, unbounded loops/collections, recursive layouts и public source `Unit`.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization, tempo maps, GUI и full DSP-frame rollback.
- Новые dependencies, toolchain/CLI changes и переход к последующим подэтапам внутри этой задачи.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Inline reducers | Inferred parameters/captures, escaping/arity/shape errors, read-only effect rejection | Hand-written expanded bodies и exact SourceId/spans |
| Seq folds/each | Empty/single/multiple, structured accumulators, ascending effects, captures/initial once | Naive ascending loops и explicit state transitions |
| Event folds/each | Current-batch abstraction и bounded loop parity без host dispatch | Independent batch model из 8C.1; host population назначена 8C.4 |
| Runtime match | Constructors/nested patterns/Option, scrutinee once, wrong-arm error/effect absence | Explicit selected values and exact first-error spans |
| CFG verification | Invalid blocks/results/tags, read-only violations, malformed regions и origins | Hand-built invalid IR/bytecode/kernel cases |
| Execution/resources | VM/safe/Cranelift, `None`/`Baseline`, partitions, reset, rollback, exact/over memory, zero allocations | Cross-backend samples/state/diagnostics и checked arithmetic |

Expected не вычисляется проверяемой production-функцией. Для малых cases используются hand-written expected; generated tests имеют fixed seeds и naive ascending reference.

## Критерии приёмки

- [x] Реализован только контракт 8C.3; placeholders, runtime closures и capacity-based unrolling отсутствуют.
- [x] Read-only folds и effectful iteration сохраняют ascending order, первую ошибку и rollback.
- [x] Runtime match исполняет только selected arm и сохраняет structured results/origins.
- [x] Structured bounded CFG проходит IR/bytecode/kernel verifiers и VM/safe/Cranelift parity.
- [x] `None`/`Baseline`, partitions, reset, debug stripping, resources и allocation checks зелёные.
- [x] Существующие tests не удалены, не ослаблены и не пропущены; failed/ignored tests отсутствуют.
- [x] Документация и current state соответствуют фактически проверенному поведению.

## Обязательные команды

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
cargo test --test allocations --locked -- --test-threads=1
git diff --check
```

## Отчёт об исполнении

Фактические результаты, независимые oracles, исправленные дефекты и оставшиеся ограничения задокументированы в [`stage-08c3-bounded-cfg.md`](../stages/stage-08c3-bounded-cfg.md): root debug/release по **707/707**, adapter debug/release по **37/37**, 0 failed/ignored; serial allocations **17/17**, fmt/Clippy/doctest/rustdoc и `git diff --check` зелёные. Следующая работа — **8C.4** по отдельной задаче и allowlist.
