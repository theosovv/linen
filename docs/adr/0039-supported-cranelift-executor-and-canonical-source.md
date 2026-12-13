# 0039. Supported Cranelift executor, adapter defaults и canonical source

- Статус: принят и реализован в corrective 7G.5; commit-bound supported execution и первый accepted source baseline подтверждены.
- Дата: 2026-12-13.
- Связанные документы: `SPEC.md` 0.23.0 §5.20, §9 (7G.5), §10.2; ADR 0027, 0028, 0030, 0034, 0036, 0037 и 0038.

## Контекст

7G.4 выбрал Cranelift candidate по общему `FrameKernelIr`, bitwise corpus и absolute budgets. Spike crate зависит от корневого `linen`, поэтому корневой crate не может зависеть от adapter без цикла. Core также сохраняет `#![forbid(unsafe_code)]`, а executable-memory/FFI boundary должен остаться в отдельном crate.

Пользователь выбрал supported executor contract в Core и отдельный production adapter. Существующие Core `ExecutableProgram::create_engine`, `create_owned_engine`, offline CLI и realtime CLI сохраняют reference VM default. Adapter constructors используют Cranelift по умолчанию на `x86_64-unknown-linux-gnu` и reference VM на других targets. Explicit backend selection и reference constructors остаются доступными. Ошибка lowering/codegen/create не вызывает скрытый fallback.

До 7G.6 old unqualified builtins должны работать и через adapter default. Поэтому native-only bytecode instructions нельзя просто отклонять, как в experimental 7G.4. Они расширяются в общие scalar/state operations без вызова production native DSP и без per-algorithm compiled functions.

## Варианты

1. Перенести Cranelift/`unsafe` в Core. Нарушает принятую security boundary и `forbid(unsafe_code)`. Отклонено.
2. Сделать корневой crate зависимым от spike. Образует циклическую зависимость. Отклонено.
3. Выделить общие compiler/kernel representations в workspace crates и менять Core/CLI default. Требует широкого dependency-рефакторинга и меняет существующий host contract. Отклонено для этого этапа.
4. Добавить узкий owned executor contract в Core, а supported constructors разместить в отдельном adapter crate. Сохраняет dependency direction, unsafe boundary и общие Engine/host APIs. Выбрано.
5. Сохранить native-only instructions как compiled algorithm helpers. Дублирует algorithm catalogue и нарушает source-first boundary. Отклонено.
6. Скрыто возвращаться к VM для old builtins или ошибок backend. Нарушает explicit execution contract. Отклонено.

## Решение

### Core executor contract

Core получает нестабильный `EngineExecutor` contract с owned preallocated state и операциями `sample_index`, `reset` и `render_into`. Executor возвращает существующий `VmRuntimeError`; реализация обязана быть `Debug + Send + 'static`, чтобы тот же contract работал в borrowing `Engine` и Arc-owned realtime `OwnedEngine`.

`Engine` и `OwnedEngine` хранят либо reference `Vm`, либо boxed executor. Существующие constructors создают VM и сохраняют API/default/output. Дополнительные `create_*_with_executor` constructors проверяют sample rate/configuration и принимают уже созданный executor. Dynamic dispatch происходит на block render/reset/metadata boundary, а не на каждый scalar operation.

`render_offline` продолжает принимать общий `Engine`. Realtime получает constructors от готового `OwnedEngine`, поэтому adapter-created Engine использует тот же bounded callback, fake-device checks, CPAL negotiation и lifecycle. Core CLI не подключает adapter и остаётся reference path.

### Supported adapter API

Spike продвигается в отдельный `backends/frame-kernel-cranelift/` crate с pinned Cranelift 0.138.0 и собственным lockfile. Он предоставляет:

- borrowing и Arc-owned Engine constructors;
- `ExecutionBackend::{Auto, Reference, Cranelift}` для explicit selection;
- default `Auto`: Cranelift только на supported x86-64 Linux target, reference VM на остальных targets;
- явный `Cranelift`: `UnsupportedTarget` вне supported target;
- прежние low-level `CompiledProgram`/`CompiledKernel` APIs для verifier/differential/benchmark tests.

`Auto` выбирает target до lowering. Он не реагирует на ошибки program, codegen или resource creation и не подменяет исполнение после создания Engine. `Reference` всегда использует Core VM. Canonical source и old builtin programs проходят один и тот же universal compiled lowering на supported target.

### Legacy instruction expansion

`FrameKernelIr::lower` перестаёт отклонять algorithm-specific legacy bytecode instructions и раскрывает их в существующие общие operations:

- oscillator state становится общей `Phase`; waveform использует `f64` arithmetic/math/compare/select и один final `f32` conversion;
- PolyBLEP correction сохраняет exact branch formulas, signed operation order и `phase_step` semantics;
- Pan использует checked `f32` position, clamp arithmetic и те же `sin`/`cos` helpers;
- noise использует общий `U64` feedback, wrapping arithmetic и upper-24-bit conversion;
- one-pole использует общий `f64` feedback и checked input/cutoff/output/next/sample values;
- RBJ использует четыре общих `f64` feedback slots. Первый slot сохраняет исходный native `StateId`, три дополнительных получают fresh kernel-local IDs. Все output/next/sample checks завершаются до первого write, поэтому последующие checked writes не могут частично commit invalid state.

Дополнительные checked finite operations различают numeric value, Pan position и node state только для error classification. Они не содержат algorithm implementation. Source instruction mapping продолжает ссылаться на исходный legacy instruction, включая exact `Sine`/oscillator/Pan/filter diagnostics и absolute frame. Новые kernel-local StateIds являются resource detail, как и существующие source/native typed-state deltas.

Unsafe adapter, safe interpreter и reference VM исполняют одинаковые formulas без fast-math, reassociation, FMA contraction или расширения numeric tolerance. Reference VM и production native DSP остаются compatibility oracle до отдельного deletion 7G.6.

### Canonical source и compatibility

`stdlib/mixing.ln`, `oscillators.ln`, `filters.ln` и `random.ln` становятся canonical для всех 13 inventory algorithms. Public examples и FM building blocks используют explicit imports этих modules. `stdlib/native/*.ln`, public unqualified builtins, descriptors, native DSP и reference VM сохраняются до 7G.6; source prelude и compiler redirect не добавляются.

Canonical acceptance выполняется на adapter Cranelift path в `None` и `Baseline`: fixed/generated/source/native/legacy corpus, diagnostics/origins, reset/poison/partitions/state isolation, offline/realtime parity, resources и zero steady-state allocations. Absolute `source_dsp_stress_16` budgets и A/A methodology следуют ADR 0037. При отсутствии предыдущего accepted source baseline первый полностью valid commit-bound result становится baseline; noisy rows не принимаются.

## Последствия

- Один общий Engine/offline/realtime contract обслуживает reference и adapter-created compiled execution без root dependency на Cranelift.
- Default зависит от constructor: Core/CLI — reference, adapter `Auto` — compiled на supported target. Это явно документированное различие.
- Old source programs сохраняют совместимость, включая diagnostics, через expansion в общий IR. Native deletion и explicit-import break не переносятся в 7G.5.
- Compiled code/JIT creation оплачивается отдельно при adapter Engine construction; steady-state callback не компилирует и не выделяет память.
- Supported compiled target остаётся только `x86_64-unknown-linux-gnu`. Другие targets используют reference через `Auto`; explicit Cranelift возвращает ошибку.
- Safe interpreter остаётся experimental executor/test oracle, а не supported production default.
- SIMD, AOT packaging, code cache, serialization, hot reload, stable ABI, новые targets и 8A+ не входят в решение.

## Проверка

- Core default и adapter `Auto`/`Reference`/`Cranelift` selection, target rejection и отсутствие error-triggered fallback.
- Все 13 canonical source algorithms и все legacy builtins: VM/safe/compiled bitwise samples/PCM там, где reference bitwise; exact diagnostic code/kind/SourceId/spans/label order/frame.
- Phase/discontinuity/PolyBLEP, Pan position, SplitMix64 wrap/reset, filter endpoints и RBJ failed output/next atomicity.
- `None`/`Baseline`, debug stripping, partitions/empty/oversized/odd stereo, reset/poison, fresh/shared/two Engines и offline/fake-callback parity.
- Exact/over delay/non-delay resources, compiled code cost и zero steady-state render/reset/callback allocations.
- Root и adapter debug/release/static/doctest/rustdoc suites; commit-bound migration/backend stress с median/MAD/p50/p95/p99, compile/create, A/A, environment/graph/lock identity и same-source verdict.


## Фактическая приёмка 7G.5

Implementation commit `a81a1f5b3b1133d684ad761988645779584f2727` подтверждает решение на чистом дереве. Root debug/release — по 555 tests, adapter — по 24, 0 failed/ignored; static/doctest/rustdoc зелёные. Canonical и legacy corpus проходит VM/safe/compiled parity, diagnostics/state/reset/partitions/resources и zero-allocation checks.

На reference host AMD Ryzen 9 7945HX, Linux x86-64, Rust 1.99.1, 48 kHz/128 frames supported Engine проходит absolute stress:

| Mode | p50 µs | p95 µs | p99 µs | Offline 200 ms | A/A block/offline |
|---|---:|---:|---:|---:|---:|
| `None` | 470.183 | 522.425 | 559.233 | 34.861 ms | 0.751% / 0.310% |
| `Baseline` | 471.365 | 497.486 | 560.414 | 34.514 ms | 1.858% / 4.700% |

Aggregate Engine improvement против source VM — 91.094%/91.315%. Native ratios +28.880%/+78.078% остаются diagnostic и не достигают 5%. Все required Engine A/A валидны; предыдущего accepted source baseline не было, поэтому этот clean result становится первым baseline по ADR 0037. Migration VM benchmark имеет 13/13 parity и 6/26 valid A/A, поэтому отдельным accepted baseline не является.

Source one-pole получил record `step(output, next)` для Nyquist history clear; realtime start сохранил pre-creation mismatch priority. Полный report находится в `docs/development/stages/stage-07g5-production-execution-canonical-source.md`. Решение разрешает 7G.6, но само deletion не выполняет.
