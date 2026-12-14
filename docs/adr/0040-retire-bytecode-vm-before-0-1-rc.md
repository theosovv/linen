# 0040. Retire the bytecode VM before 0.1 RC

- Статус: принят как обязательная pre-0.1 RC стратегия; реализация запланирована после 8A–9C и не начата.
- Дата: 2026-12-14.
- Связанные документы: `SPEC.md` 0.24.0, `README.md` (roadmap), `docs/execution.md`; ADR 0005, 0009, 0020, 0021, 0027, 0028, 0034, 0036, 0037, 0038 и 0039.

## Контекст

Corrective 7G.6 завершил удаление algorithm-specific native/VM DSP paths и перевёл все algorithms inventory на explicit canonical source. Это не удалило generic bytecode VM: Core и CLI по-прежнему создают reference VM, а отдельный Cranelift adapter остаётся production execution candidate с ограниченной target support.

До 0.1 RC этапы 8A–9C добавят semantics, для которых compiled parity ещё предстоит доказать. Одновременно постоянное сохранение двух production execution engines требует независимой поддержки одинаковых diagnostics, state, resource и realtime contracts. Нужна однозначная точка retirement, которая не жертвует будущими language features ради преждевременного сокращения кода и не оставляет reference VM скрытым fallback после объявления compiled-only production.

## Current state после 7G.6

- Algorithm-specific native builtins/mirrors и dedicated IR/bytecode/VM/DSP algorithm paths удалены; independent native algorithms сохранены как test-only oracles.
- Generic bytecode VM существует и остаётся production execution path.
- Core `ExecutableProgram::create_engine`, `create_owned_engine` и CLI `linen render`, `linen run`, `linen play` используют reference VM.
- Adapter `ExecutionBackend::Auto` использует Cranelift только на `x86_64-unknown-linux-gnu`; на остальных targets `Auto` использует reference VM. Explicit `Cranelift` вне supported target возвращает `UnsupportedTarget`.
- Safe scalar `FrameKernel` interpreter существует как простой experimental executor/test oracle, но окончательно ещё не перемещён в `test-support` и не является supported production default.
- Cranelift является production execution candidate, а не единственным текущим production execution path.
- 8A–9C ещё добавят gate/ADSR, PM, events, voices, probes, analysis и inspection semantics; общий `FrameKernelIr` и compiled execution должны будут доказать их parity.

## Варианты

1. Сохранить reference VM как второй поддерживаемый production engine после 0.1 RC. Оставляет постоянную двойную execution/maintenance границу и не достигает compiled-only цели. Отклонено.
2. Удалить generic VM в 7G.6 или скрыто внутри 8A. Не позволяет сначала реализовать и проверить semantics 8A–9C на общем compiled path. Отклонено.
3. Удалить production VM, но молча сохранить reference fallback для unsupported targets или backend errors. Скрывает фактический target contract. Отклонено.
4. Выполнить отдельный обязательный retirement stage после успешного 8A–9C и перед 0.1 RC с блокирующими correctness/realtime/resource/target gates. Выбрано.

## Решение

### Target state перед 0.1 RC

До объявления 0.1 RC обязательны следующие условия:

- Production execution использует только явно поддерживаемые compiled backends.
- Core и CLI не зависят от bytecode VM и не создают `Vm` прямо или косвенно.
- Generic bytecode VM и действительно мёртвые bytecode-only execution paths удалены.
- Safe scalar reference interpreter находится в `test-support` и используется как простой проверяемый oracle, а не как второй production execution engine.
- Hidden reference fallback отсутствует, включая target selection и ошибки lowering/codegen/create/render.
- Supported target matrix описан явно. Отсутствие compiled backend на target даёт предсказуемый `UnsupportedTarget` либо использует другой явно поддерживаемый compiled/AOT path.
- JIT compilation, helper resolution и выделение executable memory завершаются до обработки notes/automation и до входа в audio callback; notes, automation и callback не инициируют codegen или executable allocation.

Verified bytecode MAY остаться compiler intermediate и источником compiled lowering/verification/inspection. Решение удаляет generic VM и execution-only paths, которые после миграции доказанно мертвы, а не автоматически весь bytecode artifact model.

### Timing

Roadmap получает отдельный пункт **Pre-0.1 RC — production VM retirement and execution cleanup** со статусом **planned / blocked by 8A–9C and retirement gates**. Он располагается:

```text
8A–8D → 9A–9C → production VM retirement and execution cleanup → 0.1 RC
```

Это самостоятельный будущий этап с собственной задачей, allowlist, implementation и acceptance report. Он не является частью текущего CI/docs corrective, corrective 7G.7 или скрытой частью 8A.

До завершения 8A–9C generic VM сохраняется как Core/CLI default и reference path для существующей семантики и compiled parity. Преждевременно удалять её только ради сокращения количества кода запрещено. Следующий implementation stage остаётся 8A.

### Release gates

Все перечисленные ниже gates являются обязательными release conditions, а не рекомендациями.

#### A. Functional parity

- Все возможности финального 0.1 scope, добавленные в 8A–9C, поддержаны общим `FrameKernelIr` и compiled execution, включая events, PM, voices и probes, если они входят в финальный scope.
- Полный fixed/generated/differential corpus зелёный.
- Проверены state isolation, atomic record feedback, reset/poison, resources, diagnostics, error origins, late runtime errors и boundary cases.
- Independent native/source oracles не удалены и не заменены самосравнением production implementation.
- Тесты, которые ссылались на VM, переведены на safe scalar interpreter, independent native oracle, analytic/fixed vectors или другие проверяемые expectations.
- Тест нельзя удалить только потому, что он ссылался на VM; сохраняемое semantic coverage должно быть явно воспроизведено.

#### B. Realtime и resources

- Пройдены действующие absolute realtime stress budgets, offline stress budget и same-source regression gate по методике ADR 0037.
- Steady-state compiled render, reset, error path и realtime callback имеют нулевые allocations в измеряемом Linen/host-owned path.
- Проверены reset, partition limits, exact/over resource limits и checked resource arithmetic.
- Пройден реалистичный FM/polyphony stress на итоговом 0.1 workload; существующего synthetic `source_dsp_stress_16` недостаточно для этого gate.
- Compilation, JIT, helper resolution и executable-memory allocation не происходят в audio callback.
- Performance numbers для retirement принимаются только из будущего commit-bound acceptance; текущий CI/docs corrective не создаёт новый baseline.

#### C. Entry points

Все production entry points переведены на owned compiled executor:

- `ExecutableProgram::create_engine`;
- `ExecutableProgram::create_owned_engine`;
- `linen render`;
- `linen run`;
- `linen play`;
- любые другие production constructors, обнаруженные аудитом будущего retirement stage.

После retirement ни один из них не создаёт `Vm` явно или косвенно. Offline и realtime hosts продолжают использовать общий preallocated Engine contract.

#### D. Targets

- Supported target matrix и поведение каждого production constructor определены явно.
- `Auto` после удаления VM не содержит reference fallback.
- Unsupported target даёт предсказуемую ошибку либо использует явно поддерживаемый compiled/AOT backend.
- Non-x86 target contract нельзя сохранить молчаливым оставлением старой VM.
- Target selection не меняется после ошибки программы, lowering, code generation или Engine creation.

#### E. Test-support boundary

- Safe scalar interpreter перенесён в `test-support` и остаётся доступен differential/property/regression tests как oracle.
- Production API не экспортирует его как второй поддерживаемый execution engine.
- Его производительность не входит в production realtime gates.
- Interpreter остаётся простым и проверяемым; превращение его в ещё один оптимизированный production interpreter не входит в retirement.

#### F. Release verification

- Root CI и все backend CI jobs, включая обязательный `frame-kernel-cranelift`, зелёные на release commit.
- Полный clean debug/release/doctest/rustdoc corpus root crate и всех supported backend crates зелёный, без failed/ignored tests.
- Unsafe/FFI/JIT ownership, helper ABI, drop order и executable-memory lifetime получают release-hardening review.
- Commit-bound 6H/7E performance items и все другие действующие 0.1 RC blockers закрыты.
- `SPEC.md`, roadmap, execution docs, public compatibility documentation и фактический код синхронизированы задачей retirement; исторические reports и measurements не переписываются задним числом.

### Failure rule

Если хотя бы один обязательный gate не выполнен:

- VM не удалять;
- budgets, tests и diagnostics не ослаблять;
- fallback не скрывать;
- 0.1 RC задержать до исправления причин.

Compiled-only 0.1 является обязательной целью, но не достигается ценой потери correctness, resource safety или поддерживаемых entry points.

## Последствия

- Во время 8A–9C reference VM сохраняется, а каждая новая semantics получает compiled parity и независимые oracles по мере реализации.
- Retirement требует отдельного аудита dependency direction и executor ownership: текущий adapter зависит от root crate, поэтому простое удаление `src/vm` не переводит Core/CLI на compiled execution автоматически.
- После успешного retirement production имеет только compiled execution; safe scalar interpreter и independent native/source references остаются test assets.
- Target support становится явной частью release readiness. Отсутствие compiled backend сообщается честно и не компенсируется скрытым interpreter fallback.
- Root CI продолжает проверять Core, а отдельный обязательный `frame-kernel-cranelift` job независимо проверяет compiled candidate до и во время подготовки retirement.
- Исторические ADR 0036/0039 и stage reports 7G.4–7G.6 сохраняют описание своих тогдашних defaults и measurements; настоящий ADR задаёт последующую цель.

## Non-goals

- Реализация VM retirement, изменение current Core/CLI defaults или начало 8A в этом решении не выполняются.
- Device AOT, новый compiled backend, расширение target matrix, SIMD, fast-math, executable cache и stable backend ABI не реализуются этим ADR.
- FM Lab, standalone, MIDI, VST3 и hardware не входят в retirement stage.
- Stable serialized bytecode ABI и удаление bytecode как compiler intermediate не задаются этим решением.
- Safe scalar interpreter не оптимизируется до ещё одного production engine.

## Проверка

Будущий retirement stage считается завершённым только после выполнения всех gates A–F и failure rule выше. Acceptance report обязан перечислить мигрированные VM tests и их независимые replacements, все production constructors, supported/unsupported targets, clean root/backend checks, allocation/resource results и commit-bound realtime/offline/same-source evidence. До такого отчёта VM считается существующим Core/CLI default, а retirement — запланированным blocked этапом.
