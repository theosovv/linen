# 0036. Bufferless `FrameKernelIr`, safe scalar execution и Cranelift decision spike

- Статус: принят и реализован в corrective 7G.4; Cranelift выбран как production candidate для 7G.5, safe interpreter отклонён как production candidate по performance gates. Commit-bound verdict и measurements зафиксированы в stage report 7G.4.
- Дата: 2026-12-13.
- Связанные документы: `SPEC.md` 0.22.0 §5.10, §5.20, §9 (7G.4), §10.2; source-first спека §3–§5, §7–§9; ADR 0004, 0005, 0009, 0021, 0027, 0029, 0030, 0035, 0037 и 0038.

## Контекст

Текущая VM сохраняет sample-major порядок, но выделяет отдельный block buffer для каждого typed register и записывает каждый temporary по `sample_offset`. `FusedBlock` не устранял эти обращения и был отклонён ADR 0035. Source RBJ показывает, что общие typed primitives уже выражают весь inventory, а узким местом остаётся execution representation.

7G.4 должен проверить общий bufferless frame kernel, а не добавить algorithm-specific native functions. Safe interpreter нужен как dependency-light candidate и как исполнитель того же IR, который проверяет Cranelift adapter. Оба сравниваются с существующей verified block VM. Production Engine/CLI и canonical source выбора в этом этапе не меняются.

## Варианты

1. Продолжить nested fusion поверх block bytecode. Не устраняет buffers/dispatch и уже отклонено ADR 0035.
2. Перейти сразу к LLVM/AOT/SIMD. Расширяет dependency/security/target scope до измеренной необходимости. Отклонено для первого spike.
3. Сделать только Cranelift lowering. Не даёт dependency-light candidate и затрудняет отделение ошибок IR от ошибок codegen. Отклонено.
4. Построить один typed bufferless IR с safe scalar и отдельным Cranelift consumers. Сохраняет общую семантику и позволяет измерить оба пути. Выбрано.
5. Скрыто выбирать native algorithm по имени/графу. Нарушает explicit source semantics и ADR 0031/0034. Отклонено.

## Решение

### Экспериментальная граница и lowering

Core получает нестабильный `kernel` module со следующим направлением:

```text
verified Bytecode
      ├── existing block VM — production path, oracle и fallback
      └── FrameKernelIr::lower
              ├── safe FrameKernel — scalar preallocated execution
              └── separate Cranelift spike crate — x86-64 executable frame kernel
```

`FrameKernelIr::lower` сначала вызывает structural bytecode verifier. Он обслуживает общие arithmetic/conversions/math/compare/eager и lazy select, `sample_rate`, `phase`/`phase_step`, scalar/record feedback, bounded delay, Stereo и output. Source `gain`/`mix`/`pan`, oscillators, PolyBLEP pair, one-pole/RBJ и SplitMix64 выражаются этим набором.

Algorithm-specific bytecode instructions `Sine`, `Phasor`, naive/PolyBLEP oscillators, native `Noise`, native filters и native `Pan` получают явный `UnsupportedInstruction` до создания kernel state. Это ограничение experimental candidate, а не runtime fallback: вызов не исполняется частично и не перенаправляется автоматически в VM. Production `ExecutableProgram`/`Engine`/CLI не вызывают kernel в 7G.4.

Lowered graph содержит:

```text
FrameKernelIr
  value_counts: f32/f64/u64/bool scalar SSA counts
  entry + blocks: ordered operations, explicit acyclic lazy branches
  states: ordered phase/feedback/delay descriptors
  source_instructions: operation → original bytecode instruction
  origins: optional operation → NodeOrigin side table
  output: mono/stereo channel layout
  resources: checked scalar/state/delay requirements
```

`ValueId` несёт scalar type и typed-bank index. Каждый destination определяется один раз. Stereo остаётся двумя `f32` values. `Float` scalar bytecode использует `f64`; scalar-to-audio operands получают явные conversion operations, поэтому mixed-width arithmetic не допускается. Константы и arithmetic не получают block-length dimension.

Lazy select становится operation с `condition`, destination и двумя `BlockId`. Каждый блок содержит только pure operations и один typed result. Внешние initialized values доступны как immutable inputs; branch-local values не инициализированы вне блока. Ветки не содержат checked/stateful/mutation operations. Циклы и повторное владение блоком запрещены.

Operation IDs образуют contiguous deterministic traversal всех блоков. `source_instructions` сохраняется при debug stripping и позволяет отобразить structured kernel error в исходный `VmRuntimeError` для существующего source-aware renderer. Optional origins сохраняют `NodeOrigin`, включая nested lazy blocks и inner-to-outer calls. Каждая вставленная conversion ссылается на тот же bytecode instruction/origin, что и исходная operation.

### Verifier и resources

IR verifier выполняется после lowering и перед созданием любого execution state. Он отклоняет:

- unknown/uninitialized/mistyped values, duplicate definitions и несовпадение counts;
- nonfinite float constants/initial values, invalid word conversion и invalid arithmetic по typed contract;
- unknown/duplicate/missing state descriptors и malformed feedback/group protocol;
- partial/out-of-order group reads/writes/commits и operations группы после commit;
- malformed/cyclic/multiply-owned lazy blocks, non-pure branch operations, branch-local escape и result/destination mismatch;
- invalid output layout, отсутствие/нефинальность output и source/origin count/index errors;
- resource arithmetic overflow и объявленные sizes, превышающие checked allocation limits.

Отдельная origin verifier принимает `SourceMap` и рекурсивно проверяет `SourceId`, byte spans, UTF-8 boundaries и call spans. Debug stripping удаляет только origins и не меняет operations, state или resources.

Safe execution config повторяет validated sample rate, maximum block frames, separate delay limit и non-delay memory limit. Runtime memory включает typed scalar banks/headers, state slots, group commit scratch и служебные fixed-size vectors; delay payloads учитываются отдельно. Все allocations завершаются при создании. Compiled code/executable-memory cost измеряется и публикуется отдельно от safe working memory.

### Safe scalar interpreter

Safe kernel хранит по одному scalar slot на typed SSA value, а не `Vec` длины block на каждый register. Вызов `render_into` выполняет внешний block loop и внутренний ordered operation traversal. Он сохраняет:

- eager roots и left-to-right effects;
- condition-first и selected-only lazy branches;
- IEEE `f32`/`f64`, wrapping `u64`, checked conversions и те же Rust math helpers;
- checked failure до запрещённой mutation;
- atomic record output/next validation и второй проход commit;
- absolute error frame, source operation/instruction mapping и poison-until-reset;
- deterministic reset, variable/empty/partial blocks, state isolation и interleaved Stereo output.

Ошибка возвращается значением без formatting/allocation. Внутренние индексы после verifier не требуют пользовательского panic path.

### Cranelift spike и security boundary

Experimental adapter размещается в отдельном crate `spikes/frame-kernel-cranelift/` с собственными pinned manifest/lockfile. Root package dependencies, Core `#![forbid(unsafe_code)]` и Rust 1.99.1 не меняются. Это отдельный crate только для spike, не workspace и не stable public backend package.

Первый и единственный target profile — host `x86_64-unknown-linux-gnu`, System V ABI, scalar operations без явного SIMD/fast-math/reassociation/FMA contraction. Другие architectures, AOT artifact, caching, serialization, hot reload и JIT requirement для Core не добавляются.

Cranelift translation является universal по `Operation`: каждый supported op получает общий lowering. Запрещены функции вида compiled sine/RBJ/noise для source algorithms. Transcendental math вызывает те же Rust `f32`/`f64` helpers через явно зарегистрированные symbols. Stateful/checked helpers работают с общим preallocated kernel state. Compilation, symbol resolution и executable allocation завершаются до первого render.

`unsafe` разрешён только в adapter на границе executable memory, function pointer и FFI context. Public adapter API остаётся safe и владеет generated module/state так, что code не может быть вызван после drop. Invalid IR не достигает codegen. Executable-memory permissions, helper signatures, target checks, dependency/MSRV и drop/lifetime costs документируются по фактическому API выбранной Cranelift version. При несовместимости toolchain spike получает no-go без upgrade.

### Фактический Cranelift profile

Для spike выбраны stable `cranelift-codegen`/`entity`/`frontend`/`jit`/`module = 0.138.0`; declared MSRV 1.97 совместим с pinned Rust 1.99.1. Отдельный lockfile фиксирует весь transitive graph. Root manifest/lock и toolchain не меняются.

`JITBuilder` получает явные symbols всех Rust math/state/error helpers до compilation/finalize. `CompiledProgram::compile` выполняет IR verification, CLIF define/verifier, machine-code generation, symbol resolution и finalize; `create(config)` отдельно выделяет `FrameKernel` state. Public render API safe и не компилирует код.

Фактический `SystemMemoryProvider` переводит executable allocations в `READ_EXECUTE`, а readonly allocations — в `READ` при finalize. Он не освобождает mappings автоматически в обычном Drop: adapter владеет модулем через `ModuleSlot`, вызывает `free_memory` при drop и сохраняет эту гарантию на compilation/create error paths. Generated function pointer не переживает владельца. Machine-code bytes доступны отдельным `code_size`; working/delay budgets используют общий Core resource model.

Unsafe ограничен adapter crate: opaque context/state pointers, stack-slot output pointers, generated function transmute/call и explicit free. Core crate сохраняет `#![forbid(unsafe_code)]`. Scalar CLIF не получает fast-math flags; Rust transcendental/min/max helpers вызываются напрямую, sample rate передаётся в compiled frame как argument, а не зашивается константой.

### Decision gates

Оба candidates исполняют один lowered IR на одном source corpus. Reference VM остаётся oracle. Обязательны generated pure expressions всех widths, nested lazy, phase, delay, scalar/record state, nonfinite/error origins, reset/poison, partitions, fresh/shared/two instances, `None`/`Baseline`, debug stripping, resources и allocations.

Performance methodology соответствует ADR 0037:

- safe candidate цель — не менее 25% median improvement против source `None` на совокупном hard corpus и не более 5% regression на accepted `gain`/`mix`/simple paths;
- оба candidates публикуют absolute median/MAD, block p50/p95/p99, compile/create, VM/kernel-only, offline E2E и A/A;
- native/source 5% для compiled candidate — diagnostic target, не самостоятельный deletion law;
- `source_dsp_stress_16` использует 48 kHz/128 frames, 256 warmup и 4096 measured blocks; budgets — median 666.667 µs, p99 1333.333 µs и offline 200 ms не более 100 ms;
- A/A выше 5% делает timing run непригодным для hard acceptance без повышения threshold.

По результатам этот ADR получает один verdict: safe candidate, Cranelift candidate либо no-go/следующий отдельный spike. Production supported execution, explicit Engine configuration и canonical source migration выполняются только в 7G.5; deletion и 8A остаются заблокированными до 7G.6.

## Backend verdict

Commit-bound spike выполнен на `6f926b0c70602342e3e613e6e1dce4e41da95bdf`; backend benchmark начался с clean tree. Reference host — AMD Ryzen 9 7945HX, Linux x86-64, Rust 1.99.1, 48 kHz/128 frames. Все 28 workload/mode groups прошли native/VM/safe/compiled bitwise parity; generated/state/error/PCM/resource/allocation suites прошли в debug/release.

**Safe interpreter отклонён как production candidate.** Aggregate block time против source VM изменился на −58.977% improvement в `None` и −79.502% в `Baseline`, то есть interpreter стал медленнее вместо требуемых не менее 25% улучшения. Он также не проходит absolute stress и существенно медленнее на `gain`/`mix`/simple paths. Safe executor остаётся experimental IR consumer и test oracle, но не выбран для supported production execution.

**Cranelift выбран как candidate для 7G.5.** Aggregate block improvement против source VM — 92.391% в `None` и 91.959% в `Baseline`. На `source_dsp_stress_16`:

| Mode | Backend | p50 µs | p95 µs | p99 µs | Offline 200 ms µs | Absolute budget |
|---|---|---:|---:|---:|---:|---|
| `None` | VM | 5638.507 | 6434.000 | 7345.850 | 438424.843 | fail |
| `None` | safe | 9184.994 | 10073.099 | 10342.617 | 689441.665 | fail |
| `None` | compiled | 432.179 | 473.735 | 517.665 | 32001.446 | pass |
| `Baseline` | VM | 5560.155 | 6292.723 | 6835.321 | 414731.886 | fail |
| `Baseline` | safe | 9668.240 | 10417.431 | 10683.388 | 740251.164 | fail |
| `Baseline` | compiled | 422.682 | 474.923 | 587.717 | 32211.639 | pass |

Compiled и safe hard-stress A/A прошли 5% в обоих modes. Reference VM `None` получил 6.009% block A/A и не является accepted baseline; VM `Baseline` A/A валиден. Compiled candidate measurements и оба absolute stress results валидны без изменения thresholds.

Compiled/native stress ratio — +20.181% в `None` и +58.312% в `Baseline`: diagnostic 5% native target не достигнут, особенно после native baseline optimization. ADR 0037 допускает выбор по correctness и absolute headroom; это не разрешает deletion и не скрывает native ceiling.

Stress compile/create costs остаются явными: source compile 135.250/147.740 ms, IR lowering 47.625/49.959 ms, Cranelift compile 61.999/57.836 ms, compiled state creation 19.297/19.188 ms для `None`/`Baseline`; machine code — 64 128 bytes, safe working memory — 50 644/51 416 bytes. Executable/FFI/dependency/target costs принимаются только для изолированного candidate; supported Engine configuration и fallback оформляются в 7G.5.

Три simple A/A comparisons превысили 5%: `gain/None/safe` offline 10.193%, `gain/None/compiled` block 12.612% и `mix/None/safe` offline 5.686%. Они не используются как accepted simple-path baseline. Migration benchmark независимо прошёл 13/13 parity, но только 6/26 A/A comparisons прошли все 5% thresholds; accepted same-source baseline не установлен. Migration начался с одним untracked test-only `host_contract.rs`, созданным после clean backend start; production source и measured binary не менялись.

Reference VM сохраняется как portability fallback и execution oracle. Production default, canonical migration, native deletion и 8A этим verdict не изменяются. 7G.5 должен реализовать explicit supported configuration/fallback и заново пройти canonical-source absolute/same-source gates перед 7G.6.

## Последствия

- В 7G.4 появляется реальный bufferless scalar IR и два experimental consumers, но текущий Engine/CLI/default output не меняются.
- Неподдерживаемые native-only instructions отклоняются явно; source algorithms не получают algorithm-specific compiled replacements.
- Core сохраняет запрет `unsafe`; отдельный adapter содержит документированную executable/FFI boundary и собственные dependency costs.
- Ни working-tree, ни noisy A/A measurements не объявляются accepted baseline. Финальный report отделяет correctness facts, timing evidence и ограничения target profile.
- SIMD, stable ABI, AOT packaging, hot reload, event/voice/probe features и canonical/deletion changes этим решением не разрешаются.

## Проверка

- Structural/origin malicious IR: values/types/definitions, blocks/scope/purity, states/groups/output, origins/resources.
- VM/safe/compiled bitwise samples и PCM там, где reference path bitwise; exact code/kind/SourceId/primary/secondary spans/label order и absolute first error.
- Fixed/generated all-width expressions, nested lazy, phase/delay/scalar/record feedback, RBJ endpoints и failed last-field atomicity.
- Partitions `1/3/64/128/256`, variable/empty/oversized blocks, reset/poison, fresh/shared state и independent instances.
- `None`/`Baseline`, debug stripping, exact/over resources и zero steady-state allocations.
- Cranelift target/FFI/math/error/reset/drop checks; compile/create/helper resolution вне steady-state.
- Полный debug/release/general/static/doctest/rustdoc набор и commit-bound migration/stress benchmark с environment, graph/resource/lock identity, p50/p95/p99, A/A, parity и security/resource costs.
