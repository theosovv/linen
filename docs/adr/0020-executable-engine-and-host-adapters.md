# 0020. `ExecutableProgram`, preallocated `Engine` и host adapters

- Статус: принят как решение о направлении, не как отчёт о реализации.
- Дата: 2026-12-04.
- Связанные документы: `SPEC.md` 0.9.0 §5.1/§5.8 и этапы 7D–7E, ADR 0018 и 0019.

## Контекст

Текущий offline renderer непосредственно связывает compiled program, VM creation, render loop и WAV writer. Это достаточно для этапов 0–6, но осложняет использование одной execution semantics в offline, audio device, будущем VST3 и embedded hosts.

Realtime output нужно проверить до того, как instrument и UI закрепят неподходящий execution API. При этом ранний audible smoke не должен превращаться в обещание production-grade realtime или требовать stable serialized bytecode.

## Варианты

1. **Монолитный `run`.** Минимален для WAV, но смешивает compilation, execution и host I/O и стимулирует отдельные runtime paths для других продуктов.
2. **Универсальный `Backend::run()` с device-specific semantics.** Скрывает различия hosts за общим названием, но позволяет backend менять DSP behavior, buffering и error semantics незаметно.
3. **Общий Engine + отдельные host loops.** Compilation возвращает validated executable, Engine владеет preallocated state, а hosts владеют только своим I/O/lifecycle.

## Решение

Выбран вариант 3:

```text
compile → ExecutableProgram → create/preallocate Engine
                                  ├── offline host / WAV / analysis
                                  ├── reference realtime device host
                                  └── future VST3 / embedded hosts
```

`ExecutableProgram` является opaque validated in-memory artifact, а не обязательным stable serialized bytecode. `Engine` проверяет execution config/resources до allocations/start, владеет state и предоставляет ограниченный reset/render API без filesystem/device/GUI.

Offline WAV и audio device являются разными hosts над одним execution path. Minimal realtime vertical slice входит в Core 0.1.0: один reference desktop backend, bounded callback, fake-device/offline parity и audible RT-01 на документированном окружении.

VST3 и embedded используют тот же execution boundary после 0.1. VST3 MUST NOT открывать или использовать audio device backend внутри plugin callback.

## Последствия

- 7D разделяет compile/create/render и переводит WAV на consumer Engine без изменения PCM semantics.
- 7E проверяет callback architecture до FM instrument и UI, но ограничивает claims фактически проверенным backend/config.
- Audio callback не компилирует source, не загружает modules, не выполняет blocking I/O и не ждёт UI; Linen Engine и host-owned callback path не выделяют память в steady-state.
- Host errors, xruns и file errors остаются host diagnostics и не подменяют DSP/runtime diagnostics.
- Stable bytecode persistence не создаётся ради host separation.
- Будущие events, voices и probes расширяют API только при фактической реализации, без placeholders.

### Что это решение не определяет

- Exact Rust API и compatibility существующего `run`.
- Reference audio backend library и production support matrix.
- Control/event exchange protocol и live parameter updates.
- Production backend matrix, plugin SDK integration и device artifact format.

Эти решения принимаются detailed ADR соответствующих этапов.

## Проверка

- 7D воспроизводит существующие WAV/PCM через offline Engine host и измеряет compile/create/render allocations отдельно.
- 7E fake device сравнивает samples с offline Engine на одинаковых input/config/partitions.
- RT-01 реально воспроизводится на документированном OS/device/backend/config с явными start/stop/error/xrun/cleanup results.
- Последующие standalone/VST3/device adapters переиспользуют Engine без собственной DSP semantics; VST3 не вызывает audio device host.
