# 0027. Opaque `ExecutableProgram`, borrowing `Engine` и совместимый offline CLI

- Статус: принят.
- Дата: 2026-12-11.
- Связанные документы: `SPEC.md` 0.15.0 §5.1/§5.4/§5.8.1/§6.1/§10.1 и этап 7D; дополняет ADR 0020, 0005, 0014 и 0021.

## Контекст

До 7D `CompiledProgram` содержит публичные typed/IR/bytecode artifacts, `render` сам создаёт VM и выполняет WAV loop, а CLI вызывает монолитный `run`. Это не даёт opaque validated executable и отдельного preallocated execution boundary для последующих hosts.

Sample rate нельзя свободно менять после текущего lowering: `delay` уже переводит секунды в checked static frames, а oscillator/filter transitions используют sample rate VM. При этом block size и protective memory budgets относятся к конкретному Engine и не должны требовать повторной компиляции.

Direction ADR 0020 оставляет exact Rust API и compatibility `run` этому решению. Пользователь явно поручил полную реализацию 7D, выбрал фиксацию sample rate при компиляции с проверкой при `create_engine` и сохранение `run` как полностью совместимого alias.

## Варианты

1. **Оставить монолитный `CompiledProgram → render`.** Не разделяет executable, Engine creation и host I/O.
2. **Пересоздавать sample-rate-dependent graph в `create_engine`.** Позволяет выбрать rate поздно, но смешивает compilation/lowering с preallocation и усложняет diagnostics/resources.
3. **Переместить все старые tests/API на один новый executable тип.** Возможно, но даёт большой механический diff и удаляет полезный низкоуровневый verifier/VM test seam без необходимости.
4. **Opaque executable + borrowing Engine + отдельные host loops, с сохранением низкоуровневого compatibility API.** Даёт новый production boundary и сохраняет существующие независимые tests.

## Решение

Выбран вариант 4.

### Модуль и executable

Новый `src/engine.rs` находится между VM и hosts:

```text
source ← diagnostic ← syntax ← module ← sema ← ir ← bytecode ← vm ← engine ← render ← api ← main
dsp ← vm
```

`engine` владеет execution representation/config/lifecycle, не импортирует WAV, CLI или host I/O. `render` является offline consumer Engine; `api` только компонирует стадии и re-export facade.

`ExecutableProgram` владеет приватным `CompiledProgram` после обычных IR/bytecode/origin verifiers. Публичный `as_compiled()` предоставляет только immutable read access для metadata/tests. Mutable bytecode access и unchecked constructors отсутствуют; отдельный `strip_debug_info()` допускает только документированное удаление origins.

Существующие `compile`, `compile_with_config`, `compile_modules`, `compile_modules_with`, `CompiledProgram` и `create_vm` остаются нестабильным низкоуровневым API. Они нужны verifier/reference/VM tests и не являются serialized/stable ABI. Новый executable path использует:

```text
compile_executable(source, RenderConfig)
compile_executable_with_config(logical_name, source, CompileConfig, RenderConfig)
compile_executable_modules(ModuleSourceSet, CompileConfig, RenderConfig)
compile_executable_modules_with(provider, entry, CompileConfig, RenderConfig)
    -> owning outcome<ExecutableProgram>
```

Owning outcomes сохраняют существующие `SourceMap`, `SymbolStorage` и structured error types. Generic outcome representation не меняет прежние default-formed `CompileOutcome`/`ModuleCompileOutcome` APIs.

### EngineConfig и создание

```text
EngineConfig
  sample_rate: u32 = 48_000
  block_size: usize = 128
  max_delay_buffer_bytes: usize = 64 MiB
  max_vm_memory_bytes: usize = 64 MiB

ExecutableProgram::create_engine(EngineConfig) -> Result<Engine<'_>, EngineCreateError>
```

`ExecutableProgram` фиксирует sample rate из `RenderConfig` при compilation/lowering. `EngineConfig.sample_rate` обязан совпадать с ним; mismatch возвращает `EngineCreateError::SampleRateMismatch` до VM allocations. Нулевой block size и rate вне `8000..=384000` используют существующий `VmConfigError`/CLI `E4000`.

`EngineConfig` MAY отличаться от compile-time `RenderConfig.block_size` и memory budgets. Compile применяет свой configured delay budget как прежде; creation дополнительно применяет `EngineConfig.max_delay_buffer_bytes` через IR budget check и сохраняет source-aware `E4004`. Effective delay usage обязан проходить обе проверки. `Vm::new` повторно выполняет structural verification, checked size arithmetic и оба runtime memory checks до соответствующих allocations.

Порядок creation: config validation → sample-rate match → source-aware delay budget → VM structural/resource checks → allocations. Новых diagnostic codes, voice/probe limits, event input или target selectors нет. Все существующие bytecode capabilities поддерживаются текущей VM; limited target profile не создаётся.

### Engine execution

`Engine<'program>` хранит `&'program CompiledProgram`, `Vm<'program>` и копию `EngineConfig`. Borrowing устраняет self-referential ownership, `unsafe` и скрытое клонирование bytecode. Несколько Engines одного executable имеют независимое состояние.

```text
Engine::reset()
Engine::render_into(&mut [f32]) -> Result<(), EngineRuntimeError>
Engine::sample_index() -> u64
Engine::program() -> &CompiledProgram
```

`EngineRuntimeError` является alias существующего `VmRuntimeError`, поэтому structured instruction/state/frame details не теряются. Engine остаётся непрерывным stream без automatic `Finished`: `render.render_samples` ограничивает только offline host, а повтор с начального состояния требует `reset()` или нового Engine. Engine не добавляет второго runtime semantics:

- mono samples и interleaved stereo сохраняют ADR 0014;
- block size измеряется frames; empty block — no-op, odd stereo/oversized block отклоняются до dispatch;
- dispatch error poison Engine до `reset`, включая ответ `Poisoned` на empty retry;
- pre-dispatch validation не poison и не продвигает state/index;
- failed block не копируется в caller output; transactional rollback не заявляется;
- `reset` восстанавливает registers, oscillator/noise/filter/delay/feedback state и absolute frame index;
- steady-state render/reset/poison response не выделяют память и не выполняют I/O.

### Offline host и diagnostics

```text
render_offline(&mut Engine, writer, max_output_seconds) -> Result<RenderReport, RenderError>
```

`render_offline` не компилирует и не создаёт Engine. Он проверяет protective duration limit до записи, выделяет один interleaved scratch block и `BufWriter`, записывает прежний PCM16 WAV и локализует structured Engine errors через retained origins. Host I/O errors остаются `RenderError::Io`; missing origins и внутренние verifier/runtime invariants не подменяются source diagnostics.

Прежний `render(&CompiledProgram, writer)` остаётся compatibility wrapper: он создаёт Engine из сохранённого `RenderConfig` и вызывает тот же offline loop. Production CLI использует явные compile → create_engine → render_offline стадии, а не wrapper.

### CLI compatibility

`linen render` становится канонической offline command и принимает прежние `--output`, `--sample-rate`, `--block-size`, `--max-seconds`, `--force`.

`linen run` сохраняется как alias с тем же parser, WAV, stdout report, diagnostics и exit codes. Deprecation warning не добавляется, поскольку он изменил бы существующий stderr contract. `check` по-прежнему выполняет только source/semantic stages с 48 000 Hz и не создаёт Engine или применяет protective output/VM budgets.

## Последствия

- Production offline path имеет отдельные compile/create/render границы без serialized bytecode или stable ABI.
- Низкоуровневые tests могут вручную повреждать `CompiledProgram`, но непроверенный artifact нельзя представить как `ExecutableProgram` через public API.
- Sample-rate mismatch является явной config error; re-lowering/resampling отсутствуют.
- Borrowed Engine нельзя пережить его executable; независимые Engines не разделяют mutable state.
- Старые source programs, diagnostics, WAV bytes и `run` behavior сохраняются. Изменяются help/usage text для добавления `render` и нестабильный Rust facade расширяется новыми APIs.
- Events, voices, probes, realtime backend, optimizer и stable persistence остаются своими этапами.

## Проверка

- Executable single/module/provider compile, immutable metadata access и independent Engines.
- Sample-rate match/mismatch, invalid/zero config, block-size override, delay `E4004` и non-delay `E4005`/overflow до allocations.
- Mono/stereo analytic samples, fixed/variable partitions, empty/odd/oversized blocks, absolute frame index, poison/reset и first diagnostic code/SourceId/span/frame.
- Offline Engine против independent reference и existing WAV vectors; debug stripping, duration limit, write/flush errors и atomic output.
- Real CLI `render`/`run` equivalence, repeated processes/block sizes, `check` без Engine/protective limits.
- Thread-isolated allocation measurements отдельно для compile, Engine creation и steady-state Engine render/reset.
- Полный debug/release/general/compatibility/differential/properties/static/doctest/rustdoc набор без заглушек и ignored tests.
