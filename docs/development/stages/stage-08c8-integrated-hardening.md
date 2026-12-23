# Подэтап 8C.8 — Integrated hardening

- Статус: **в работе; functional и working-tree performance gates пройдены, требуется commit-bound acceptance**. 8C и 8D пока не разблокированы.
- Дата последней проверки: 2026-12-22.
- Задача и allowlist: [`stage-08c8-integrated-hardening.md`](../tasks/stage-08c8-integrated-hardening.md).
- Входной commit: `ba7396ef86a5aaff4c6f9ae60a6dd5614a3e3093`. Текущие результаты относятся к рабочему дереву; accepted commit-bound verdict отсутствует.

## Реализовано и проверено

- Canonical `fixtures/valid/stage-08c8-event-audio-stress.ln`: note/automation/repeat lanes, trigger ADSR/PM, RBJ и one-pole lowpass, delay 48 frames.
- Независимый `test-support/reference/event/audio.rs` и event workload models. Audio и PCM сравниваются без production self-oracle.
- Root `tests/integrated_hardening.rs`: 3 tests для independent audio/trace execution matrix, late source diagnostics/rollback/reset и exact/over resources.
- Adapter `tests/integrated_hardening.rs`: 2 tests для compiled audio/trace matrix и diagnostics/resources.
- Root/CLI PCM regression на 9600 frames; VM/safe/Cranelift allocation regressions пересекают несколько pattern iterations.
- Постоянный benchmark содержит все семь 8C workloads и отдельные compile/lower/JIT/create/steady-state timings. Host scripts создаются до timed regions; пустой host input использует обычный `render_into`.
- ADR 0056: bulk due-prefix dispatch и ordered append fast path в общем `EventState` с сохранением rollback/trace/order.

## Фактические functional/static результаты

- Root debug: **789/789**, root release: **789/789**, 0 failed/ignored.
- Adapter debug: **66/66**, adapter release: **66/66**, 0 failed/ignored.
- Root serial allocations: **22/22**; adapter serial allocations: **9/9**.
- Root/adapter fmt и Clippy `-D warnings`: PASS.
- Root doctest **1/1**, adapter doctest 0; root/adapter rustdoc `-D warnings`: PASS.
- `git diff --check`: PASS.

## `event_audio_stress` working-tree measurements

Environment: Linux x86-64, AMD Ryzen 9 7945HX, 32 logical CPUs, HPET, Rust 1.99.1, bench profile. Graph hash `9a8190564b95581d`; 48 kHz, block 128, 200 ms, batch 1. 9600/9600 bitwise parity в каждом mode.

| Mode | Supported Engine block p50 | Stress p50/p99 | Offline 200 ms | Engine A/A block/offline | Absolute |
|---|---:|---:|---:|---:|---|
| `None` | 217.691 µs | 212.524/293.260 µs | 16.046 ms | 4.123%/1.860% | PASS |
| `Baseline` | 219.666 µs | 213.711/307.507 µs | 15.705 ms | 3.935%/1.768% | PASS |

## Historical `scheduler_dense` blocker перед audible corrective

Workload: `Scheduler<Sig, 64>`, 64 due + 64 future schedule на frame, trace 128, 200 ms. Первый полный замер показал 9600/9600 parity, но supported Engine absolute failures:

| Corrective state | Mode | Supported Engine p50/p99 | Offline 200 ms | Absolute |
|---|---|---:|---:|---|
| Baseline before ADR 0056 | `None` | 1895.012/2139.606 µs | 146.505 ms | FAIL |
| Baseline before ADR 0056 | `Baseline` | 1912.830/2380.649 µs | 143.017 ms | FAIL |
| ADR 0056 + ordered append | `None` | 1020.018/1207.628 µs | 78.359 ms | FAIL p50 |
| ADR 0056 + ordered append | `Baseline` | 1035.483/1345.416 µs | 115.433 ms | FAIL p50/offline и noisy A/A |
| Empty-host benchmark correction | `None` | 948.677/1040.102 µs | 71.905 ms | FAIL p50 |
| Empty-host benchmark correction | `Baseline` | 954.614/1012.793 µs | 71.402 ms | FAIL p50 |

Direct Rust `EventState` diagnostic с двумя loop snapshots достигал p50 541.304 µs, тогда как compiled source остаётся выше бюджета. Это локализует остаточную стоимость в general compiled loop execution.

ADR 0057 spike проверил JIT stack snapshots, read-mask и fused single-leaf schedule. Ни один вариант не улучшил p50: до 1038.908/1008.038 µs, 968.862/979.493 µs и 1035.351/1036.539 µs соответственно. Все эти adapter changes откачены; `compiler.rs` и `helpers.rs` совпадают со входным HEAD. ADR 0057 отклонён, а не принят как implementation.

## Audible fixture corrective

Пользовательская PCM-проверка выявила silence в `event_idle` и full-scale DC в `event_burst`, `event_policies`, `scheduler_dense`, `scheduler_mutations`; integrated pattern переключал ноты каждые 5 ms. Первая коррекция с steady sine была отклонена пользователем как однообразное гудение. Итоговые простые workloads используют разные четырёхнотные последовательности с ADSR и bounded gains, а independent PCM model сохраняет точную recurrence. Integrated pattern использует две ноты по 100 ms и ADSR 5/20/50 ms.

- Все шесть CLI fixtures имеют **9576–9600 nonzero samples из 9600**, peak **1638–3776** и отсутствие `i16::MIN/MAX`.
- Integrated WAV имеет **9600/9600 nonzero**, peak **3776**, RMS **2117.792**; все четыре 50 ms windows имеют положительный RMS.
- Финальная PCM-проверка частот по 50 ms windows подтверждает смену нот во всех fixtures: `event_idle` **260/330/390/330 Hz**, `event_burst` **290/370/440/590 Hz**, `event_policies` **210/270/330/440 Hz**, `scheduler_dense` **190/250/290/390 Hz**, `scheduler_mutations` **170/220/260/350 Hz** и `event_audio_stress` **430/440/660/660 Hz** (zero-crossing estimate). Peak во всех fixtures не выше **5373** без full-scale.
- Новый CLI regression проверяет independent PCM, >9000 nonzero и bounded output для пяти simple workloads. Root/adapter integrated и allocation regressions проходят; allocation scenario пересекает 9600-frame loop boundary.
- `event_audio_stress` graph hash `9a8190564b95581d` проходит parity, A/A и absolute gates в обоих modes (таблица выше).
- `scheduler_dense` graph hash `e57e3d3ea2d58681` проходит 9600/9600 parity и supported Engine absolute budgets: `None` p50/p99 **529.546/593.660 µs**, offline **39.672 ms**; `Baseline` **535.482/616.219 µs**, offline **39.996 ms**. Engine A/A block/offline — **0.424%/3.300%** и **0.371%/0.710%**.

Исторические failing measurements выше сохранены как diagnostic evidence и не являются текущим verdict.


## Review hardening (SPEC 0.39.0, ADR 0058) — implementation

Базовый commit review hardening — `67099d5b6d98f6f293c980d1e2b286b01a1e4b3a` (последний коммит ветки `stage-8C` на момент ревью; до него базовый 8C.8 входной commit — `ba7396ef86a5aaff4c6f9ae60a6dd5614a3e3093`). Фиксируемый implementation commit `C1` и doc-only acceptance commit `C2` заполняются ниже после выполнения.

Исправленные группы дефектов ревью:

1. `EventError.operation` на safe interpreter и Cranelift переводится из kernel `OperationId` в bytecode source instruction index через `ir.source_instructions` (`src/kernel/execute.rs::map_runtime_error` и `pub(crate) EventError::with_operation`); `map_vm_runtime_error` строит source `Diagnostic` только для `operation = Some` и не-`E4013` ошибок с exact `origin.primary`, `inlined_from` и `sample_index`, а label — человекочитаемый `Display` без Debug dump и без instruction/operation index. `E4013` (`EventConfigError`, `EventMemoryLimit`, `UnsupportedExecutor`) остаётся source-free typed error с CLI `error[E4013]: ...` и exit code `2`.
2. `bytecode::verify` и `kernel::verify` связывают `EventRead` с активным enclosing event loop и его точным `index` register/`ValueId`, запрещают запись в word register/`ValueId` активного loop index и дубликаты вложенных event loop `control`, требуют биекции `event_loops`/`emit_payloads` с инструкциями и совпадения descriptor полей со stream. `ir::verify` `read_only_region` включает `PhaseWithReset`. Мономорфизированный `emit` на Input остаётся runtime `E2309` с exact origin (подтверждено существующим тестом 8C.4).
3. Capacity/checkpoint и суммарные byte-size вычисления checked без `.expect` паник в lowering; sema проверяет и `2 ×` live+checkpoint на capacity literal span; оба compile pipeline (`src/api.rs`) вызывают `lower_checked`/`lower_modules_checked` и возвращают `E2308` с первым capacity/loop span переполнения.
4. `event_memory_bytes` пересчитывается детерминированно из descriptors/blocks (canonical flattened slot layouts, Store `3 × N × size` вкл. journal, Seq `N × size`, `40 ×` result calls, точный `loop_frame_bytes` с accumulator и `next` reducer locals и fixed cursor/report/trace) и проверяется на точное равенство в bytecode/kernel verifiers; `Vm::from_source` и `KernelMemoryRequirements` используют пересчитанный checked бюджет. `payload_layout_bytes` информационное и в бюджете не используется.
5. `EventState::new` и `EventTrace::new` используют `try_reserve_exact` (`E4013`/`SizeOverflow` без panic/OOM abort на huge capacities), `EventConfig` валидируется до рабочих allocations в `Vm`/`KernelState`/`EventState`, поиск queues/loops — по отсортированным индексам без sparse `resize` по `control = usize::MAX`.
6. Host policies: current capacity проверяется после Late/OutOfOrder Clamp для всех current-bound non-dropped входов; `current_len <= N`; watermark обновляют только итоговые non-dropped inputs; при Clamp→CurrentOverflow Drop записываются оба применённых policy counter (`prior_clamp` + Drop); future non-dropped inputs расходуют mutation/report/ID при фактической current insertion. Независимая `model.rs` синхронизирована; добавлен многокадровый differential на non-reject Late/OutOfOrder + Drop CurrentOverflow с `input.at` из `{s-2, s-1, s, 64}` и сравнением current/trace/report/metadata.
7. Generic `(T) => U` inference с deferral лямбд с несвязанными типами параметров после остальных аргументов, выводом `U` из тела и `ExpansionEvaluator` раскрытием привязанных inline-лямбд; `ReadOnlyCheck` с подстановкой лямбд разрешает чистые inline-параметры в `fold` и сохраняет `E2310` на мутации/`emit`.
8. Canonical `automation.apply` и `notes.latch_mono` не вызывают `store_set` на кадрах без изменения Store (0 idle Store mutation budget, отсутствие cursor Store в `automation.apply`).
9. `RealtimeCallback` аддитивно получает read-only `event_trace()`/`event_report()`; fake-realtime `tests/realtime_event_observability.rs` проверяет samples/`EventTrace`/`EventReport` parity с offline `Engine` и reset.

### Red-phase evidence до production fixes

На pre-fix коде (`67099d5` + только regression-тесты/model/fixtures):
- Root целевые targets дали **19 failing tests** (2 `bounded_cfg` loop budget + 9 `event_review_hardening` + 2 `generics_review_hardening` + 6 `host_policy_review`), каждый на целевом дефекте ревью; overflow проверены отдельно через `catch_unwind` (`ir/lower.rs` `checked event checkpoint bytes` panic).
- Adapter новый target дал **3/3 failing tests** (raw error `Some(19)` vs `Some(14)` и mapped `Diagnostic` mismatch на VM reference vs Cranelift, принятие mutated `EventRead` в kernel IR/`CompiledKernel::new`).
- `realtime_event_observability` не компилировался с `E0599` (отсутствующие `RealtimeCallback::event_trace`/`event_report`) — это его pre-fix red proof.

### Уточнения к первоначальным новым тестам в ходе green-фазы

По сравнению с первой версией новых тестов (не удаляя и не ослабляя покрытие дефектов):
- Из проверки verifier-ов убрана только ветка, требовавшая отклонять `Emit` на Input verifier-ом: существующий тест `tests/current_events.rs::spec_4_11_monomorphized_emit_input_direction_preserves_operation_origin` и §4.11 фиксируют runtime `E2309` с exact origin. Остальные 8 проверок `event_review_hardening.rs` и все бюджет/verifier проверки сохранены.
- В `host_policy_review.rs` для `automation` активного ramp теста одноразовый `LinearTo` подаётся одним host input (`event input`) вместо безусловного source `emit` (который исполняется каждый сэмпл и ретриггерит ramp); payload передан полными 7 flattened leaves variant ABI. Ожидаемый ряд независимо аналитический `[0, 1]` + 30 × `2` на 32 сэмпла.
- В `realtime_event_observability.rs` offline сравнение подаётся теми же chunk-ами `min(64, remaining)` (`Engine::render_into` принимает `len <= block_size`), что делает и `RealtimeCallback::render_output` через `chunks_mut(chunk_samples)`.

### Functional/static результаты до `C1` (рабочее дерево)

- Root debug/release `--all-targets --locked`: по **810 passed, 0 failed, 0 ignored**.
- Adapter debug/release `--all-targets --locked`: по **69 passed, 0 failed, 0 ignored**.
- Serial allocations (`--test-threads=1`): root **22/22** (debug и release), adapter **9/9** (debug и release).
- `cargo fmt --check` (root и adapter), `cargo clippy --all-targets --locked -- -D warnings` (root и adapter), `cargo test --doc --locked` (root 1, adapter 0), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` (root и adapter), `git diff --check` — PASS.

### Commit-bound идентификаторы (заполняются в `C2`)

- Implementation commit `C1`: `TBD_C1`.
- Doc-only acceptance commit `C2`: `TBD_C2` (code/bench/tests tree идентичен `C1`).
- Полный commit-bound benchmark, same-source A/B и финальный вердикт по gates 8C.8: заполняются после прогонов на чистом `C1` ниже; до этого 8C остаётся в работе и 8D не разблокирована.


## Оставшиеся ограничения

- Commit-bound implementation и final performance verdict не получены; локальных commits в рабочем дереве не создано.
- Требуется повторить полный root/adapter corpus после audible corrective, полный all-backend/all-workload benchmark и same-source A/B на implementation commit.
- MIDI, realtime device event input, voices/polyphony, probes, stable serialization и полный DSP-frame rollback не добавляются.
- 8C.8 не завершён; 8D остаётся заблокированным до final acceptance.
