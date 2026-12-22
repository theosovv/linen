# Architecture Decision Records

ADR фиксирует нетривиальное архитектурное решение текущего этапа. Он не вводит новый языковой контракт и не заменяет `SPEC.md`.

## Порядок

1. Создавайте ADR только когда решение действительно требуется реализации.
2. Используйте следующий четырёхзначный номер и короткое имя из `SPEC.md` §5.10 либо согласуйте новое имя.
3. Укажите статус `предложен`, `принят`, `отклонён` или `заменён` и дату.
4. Опишите контекст, рассмотренные варианты, решение, последствия и способ проверки.
5. Не меняйте задним числом смысл принятого решения: для нового решения создайте ADR, который заменяет прежний.

Минимальная структура файла:

```text
# NNNN. Название
- Статус
- Дата
## Контекст
## Варианты
## Решение
## Последствия
## Проверка
```

## Индекс

- [0001 — один crate и границы модулей](0001-single-crate-module-boundaries.md).
- [0002 — source spans и структура diagnostics](0002-source-spans-and-diagnostics.md); представление offsets дополнено и заменено в части `SourceSpan` решением 0012.
- [0003 — Float, явный lift и граница наивного интерпретатора](0003-float-lift-and-signal-semantics.md).
- [0004 — типизированный сигнальный IR](0004-typed-graph-ir.md).
- [0005 — регистровый bytecode и блочная VM](0005-register-block-vm.md).
- [0006 — детерминированное состояние sine](0006-deterministic-oscillator-state.md).
- [0007 — инстанцирование функций, sharing и call origins](0007-function-instantiation-and-sharing.md).
- [0008 — feedback с обязательной задержкой и статический delay](0008-feedback-requires-delay.md).
- [0009 — независимые test oracles и числовые допуски](0009-test-oracles-and-numeric-tolerances.md).
- [0011 — лимиты parser и fail-fast diagnostics этапа 1](0011-stage-1-parser-limits-and-diagnostics.md).
- [0012 — SourceMap, SourceSpan и явный CompileSession](0012-source-map-and-compile-session.md).
- [0013 — наивные фазовые осцилляторы и arithmetic builtins](0013-naive-phase-oscillators.md).
- [0014 — явный Stereo и interleaved двухканальный output](0014-stereo-output-and-interleaving.md).
- [0015 — deterministic noise с explicit seed и SplitMix64](0015-deterministic-noise-splitmix64.md).
- [0016 — явные PolyBLEP-осцилляторы и граница будущей stdlib](0016-explicit-polyblep-oscillators.md).
- [0017 — one-pole и RBJ lowpass с защищённым состоянием](0017-one-pole-and-rbj-lowpass.md).
- [0021 — structural depth, resource budgets и poisoned VM](0021-reliability-budgets-and-vm-poison.md).
- [0022 — deterministic minimal modules, namespace imports и first-use instantiation](0022-deterministic-minimal-modules.md).
- [0023 — nominal structured values, erased graph construction и bounded pattern analysis](0023-structured-graph-construction.md).
- [0024 — `f64` phase в периодах и fused oscillator/PM intrinsics](0024-f64-phase-and-fused-oscillators.md).
- [0025 — Kernel inventory, initial source stdlib и builtin shadowing](0025-kernel-stdlib-layout-and-shadowing.md); physical stdlib path/provider часть заменена решением 0026.
- [0026 — canonical embedded stdlib и root-relative imports](0026-canonical-embedded-stdlib.md).
- [0027 — opaque ExecutableProgram, borrowing Engine и совместимый offline CLI](0027-executable-engine-offline-host.md).
- [0028 — CPAL reference backend, owned realtime Engine и fail-stop lifecycle](0028-cpal-realtime-owned-engine.md).
- [0029 — correctness-first baseline optimizer и bitwise observability](0029-correctness-first-baseline-optimizer.md).
- [0030 — `Sig64`/`U64`, typed math/select и generalized feedback для source DSP](0030-typed-wide-and-word-dsp-execution.md).
- [0031 — module-per-family source migration, native mirrors и gated deletion](0031-measured-source-dsp-migration.md); universal 5% migration/deletion gate заменён решением 0037 для roadmap 7G.2–7G.6.
- [0032 — typed lazy pure regions и generalized fused blocks](0032-typed-lazy-pure-regions-and-fused-blocks.md); заменён решением 0035, fusion отклонён.
- [0033 — flat record feedback с атомарным group commit](0033-flat-record-feedback-atomic-state.md); заменён решением 0038.
- [0034 — source-only DSP и explicit-import breaking change](0034-source-only-dsp-explicit-import-breaking-change.md); реализован и принят в 7G.6 с clean pre-8A acceptance, performance-часть заменена решением 0037.
- [0035 — lazy pure regions как самостоятельный semantic contract и отказ от `FusedBlock`](0035-lazy-pure-regions.md).
- [0036 — bufferless `FrameKernelIr`, safe scalar execution и Cranelift decision spike](0036-frame-kernel-ir-backend-spike.md); реализован в 7G.4, Cranelift выбран candidate для 7G.5, safe production candidate отклонён.
- [0037 — source DSP performance acceptance: absolute budgets и same-source regression](0037-source-dsp-performance-acceptance.md).
- [0038 — atomic record feedback с раздельными `step(output, next)` values](0038-atomic-record-feedback-step-output-next.md); заменяет 0033 для 7G.3.
- [0039 — supported Cranelift executor, adapter defaults и canonical source](0039-supported-cranelift-executor-and-canonical-source.md); реализован в 7G.5 с первым accepted source baseline.
- [0040 — retire the bytecode VM before 0.1 RC](0040-retire-bytecode-vm-before-0-1-rc.md); обязательный compiled-only retirement после 8A–9C и до 0.1 RC с блокирующими correctness/realtime/resource/target gates.
- [0041 — source linear ADSR с position-based segments и checked predicate](0041-source-linear-adsr-position-segments.md); принят и реализован, 8A завершена с полным acceptance.
- [0042 — static named U64 constants in record feedback initial](0042-static-u64-named-constants-record-feedback-initial.md); принят и реализован для 8A, additive contract подтверждён root/adapter debug/release.
- [0043 — batched performance sampling на coarse clocksource](0043-hpet-batched-performance-sampling.md); global scope заменён решением 0044.
- [0044 — scoped batch performance sampling](0044-scoped-batch-performance-sampling.md); реализован и принят: batch 16 только для `gain`/`mix`, batch 1 для остальных; complete A/B подтвердил performance gate 8A.
- [0045 — source `pm_sine` с `f64` phase и явной PM-семантикой](0045-source-phase-modulation-pm-sine.md); реализован и принят в 8B с полным functional/backend/resource/performance acceptance.
- [0046 — расширенный 8C: typed events, bounded data, scheduler и source sequencer](0046-expanded-offline-events-scheduler-sequencer.md); архитектура принята, production 8C.2–8C.7 завершены, 8C.8 hardening в работе.
- [0047 — compile-time generics, bounded values и fixed logical layout](0047-compile-time-generics-and-bounded-values.md); реализован и принят для production 8C.2.
- [0048 — bounded CFG folds/each и selected-arm runtime match](0048-bounded-cfg-and-runtime-match.md); реализован и принят для production 8C.3.
- [0049 — bounded scheduler, zero-based identity и first-touch rollback](0049-scheduler-identity-and-rollback.md); Store/current-event rollback реализован в 8C.2/8C.4, full scheduler — в 8C.5.
- [0050 — host input policies, bounded report и deterministic EventTrace](0050-event-policies-and-observability.md); реализован в production 8C.4.
- [0051 — source notes, position automation, trigger APIs и reset](0051-source-notes-automation-and-reset.md); notes/automation/trigger APIs реализованы в 8C.6, source sequencer/reset — в 8C.7.
- [0052 — current-event execution, emit results и offline host boundary](0052-current-event-execution-and-offline-host.md); реализован в production 8C.4.
- [0053 — full scheduler execution, queue descriptors и shared result scratch](0053-full-scheduler-execution-and-queue-layout.md); реализован и принят в production 8C.5.
- [0054 — inline-only source parameters, `wide_u64` и resettable phase](0054-inline-parameters-wide-u64-resettable-phase.md); реализован и принят в production 8C.6.
- [0055 — source pattern sequencer, typed playback controls и reset streams](0055-source-pattern-sequencer-and-reset-controls.md); реализован и принят в production 8C.7.
- [0056 — bulk scheduler due-prefix dispatch](0056-bulk-scheduler-due-prefix-dispatch.md); принят для 8C.8 corrective с differential/resource/performance acceptance.
- [0057 — JIT event-loop stack snapshots](0057-jit-event-loop-stack-snapshots.md); **отклонён по measurements**, implementation spike откачен без performance improvement.
- [0058 — 8C review hardening contracts](0058-8c-review-hardening-contracts.md); принят для corrective hardening внутри 8C.8 (origin parity, verifier/budget integrity, policy counters, `(T) => U`, idle Store writes).

### Решения о направлении Core 0.1 и продукта

Следующие ADR приняты как границы и roadmap, а не как отчёты о реализации:

- [0018 — универсальный Linen Core и Explainable FM как первый product scenario](0018-explainable-fm-direction.md).
- [0019 — minimal modules, Kernel и source-first stdlib с acceptance gates](0019-modules-kernel-and-source-stdlib.md).
- [0020 — ExecutableProgram, preallocated Engine и host adapters](0020-executable-engine-and-host-adapters.md).

Detailed module, numeric/PM, CLI/backend, event/voice, probe и serialization ADR создаются соответствующими этапами со следующими свободными номерами. Optimizer decision для 7F находится в ADR 0029. ADR 0036 реализован в 7G.4 и выбирает Cranelift candidate для 7G.5 по commit-bound evidence; safe candidate отклонён по performance gates. ADR 0039 реализован в 7G.5 и фиксирует supported executor/adapter, universal legacy lowering и первый accepted source baseline.
