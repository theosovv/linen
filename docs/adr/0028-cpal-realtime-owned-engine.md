# 0028. CPAL reference backend, owned realtime Engine и fail-stop host lifecycle

- Статус: принят; production 7E и полная приёмка завершены 2026-12-12.
- Дата: 2026-12-12.
- Связанные документы: `SPEC.md` 0.16.0 §5.8.1–5.8.2, §6.1–6.2, §9 (7E), §10; дополняет ADR 0020, 0021 и 0027.

## Контекст

`Engine<'program>` заимствует `CompiledProgram`, что корректно для offline host, но CPAL 0.18.2 требует `D: FnMut(&mut [T], &OutputCallbackInfo) + Send + 'static` и `E: FnMut(cpal::Error) + Send + 'static`. Компилирующийся внешний harness подтвердил эти bounds, а попытка переместить borrowing Engine в callback завершилась `E0521: borrowed data escapes outside of function`, поскольку program reference должен пережить `'static`.

CPAL 0.18.2 совместим с pinned Rust 1.99.1 (MSRV 1.85). `ctrlc` 3.5.4 совместим с ним (MSRV 1.71). На reference-машине доступны ALSA development files, CPAL default host и default output `F32`, 2 channels, 48 000 Hz, buffer range `16..=262144`; незапущенный stream с `BufferSize::Fixed(128)` сообщил negotiated 128 и корректно был удалён.

CPAL документирует interleaved output buffers. ALSA может округлить requested fixed period, поэтому фактический callback size нельзя считать равным requested или `StreamTrait::buffer_size()`. CPAL 0.18.2 предоставляет `ErrorKind::Xrun`; ALSA сообщает его при восстановлении после xrun.

## Варианты

1. **Direct ALSA backend.** Меньше абстракции на reference Linux, но связывает host с одной ОС/API и требует самостоятельной реализации device negotiation и потоков.
2. **CPAL 0.18.2 + owned realtime execution handle.** Один узкий desktop backend с фактическими bounds, сохраняющий общий Engine/VM semantics.
3. **`Box::leak`, `unsafe` self-reference или глобальный mutable singleton.** Даёт `'static` ценой нарушения ownership/resource contracts.
4. **Глубокое клонирование bytecode/program для каждого stream.** Обходит lifetime, но скрывает лишние artifacts и memory cost.
5. **Заменить borrowing Engine повсеместно.** Ломает доказанный offline API ради одного consumer.

## Решение

Выбран вариант 2.

### Dependencies и support matrix

Production использует точные версии `cpal = "=0.18.2"` и `ctrlc = "=3.5.4"` с default features. Toolchain не меняется. Reference support matrix ограничена default output device, `f32`, interleaved mono/stereo, точным совпадением sample rate и channel count с executable. Automatic resampling, mono duplication, downmix и sample-format conversion отсутствуют. Другие CPAL hosts/platforms считаются непроверенными до отдельной приёмки.

### OwnedEngine

Рядом с `Engine<'program>` добавляется `OwnedEngine`, реализующий тот же `reset`/`render_into`/metadata contract и допускающий `Send + 'static` movement. `ExecutableProgram` создаёт его из `Arc<ExecutableProgram>`.

Приватный VM bytecode source имеет borrowed и shared variants. Shared variant хранит `Arc` на immutable executable owner; никаких `unsafe`, leaks, globals, mutable bytecode или deep clones нет. Borrowing `Engine`, `Vm::new(&Bytecode)` и offline WAV API сохраняются. Оба Engine variants используют один dispatch и одни creation checks; несколько owned/borrowing instances не разделяют mutable state.

### Device negotiation и start

`linen play <input.ln> [--sample-rate <hz>] [--block-size <n>]` использует defaults 48 000 Hz и 128 frames. Source loading, compilation и verification завершаются до device stream construction/start. Затем default output device выбирает поддерживаемый `f32` config с точными rate/channels; requested block обязан входить в объявленный buffer range. `SupportedBufferSize::Unknown` отклоняется явно.

`OwnedEngine` и все VM buffers создаются до stream construction. Stream получает `BufferSize::Fixed(requested)`, но actual callback MAY быть меньше или больше. Один общий `RealtimeCallback` делит каждый interleaved host buffer на chunks не более `EngineConfig.block_size`; empty block — no-op, partial block сохраняется, odd stereo buffer является terminal host layout error. Этот же callback вызывает fake device.

### Callback, errors и xruns

Steady-state data callback выполняет только slice partitioning, `OwnedEngine::render_into` и non-blocking atomic accounting. Он не компилирует, не загружает modules, не читает файлы/сеть/environment/clock, не логирует и не ждёт UI/control thread. Linen/host-owned data callback не выделяет память. Error path использует `try_lock` для заранее созданного однослотового error state и никогда не ждёт lock.

Первый Engine runtime error является terminal: callback обнуляет весь текущий host buffer, сохраняет structured error, запрашивает stop и выдаёт нули в промежуточных callbacks до cleanup. CLI останавливает/drop’ает stream и возвращает исходную `E4001` с точным SourceId/span/frame и exit 1; ошибка не превращается в успешную тишину. Host layout и неструктурированные runtime errors используют `E4006`.

CPAL `ErrorKind::Xrun` является non-fatal для output: host увеличивает xrun/underrun counters и продолжает stream. Все остальные stream errors сохраняются по значению, запрашивают stop и возвращают source-free `E4006` с exit 2. Error callback не выполняет blocking I/O. Setup/build/play/pause и fatal stream errors также используют `E4006`.

### Stop и report

Ctrl+C handler только устанавливает atomic stop flag. Control thread вне callback наблюдает flag, вызывает `pause`, затем уничтожает stream; callback и OwnedEngine освобождаются до возврата host. Пользовательский Ctrl+C после нормальной работы считается clean stop с exit 0. Каждый новый start создаёт fresh OwnedEngine; state предыдущего stream не переиспользуется.

Report содержит device/backend, sample rate, channels, requested/negotiated block sizes, callback/frame counts, xruns/underruns и fatal host error при наличии. Declared `render` frames и offline `max_output_seconds` не останавливают continuous play.

Benchmark instrumentation измеряет production callback внешним timing wrapper и хранит заранее выделенные samples; обычный callback не содержит clock/history. Фиксируются environment, graph, rate, actual/requested blocks, deadline, callback duration distribution, xruns/underruns и repetitions.

## Последствия

- `Cargo.toml`/`Cargo.lock` получают только две pinned host dependencies; compiler/VM/DSP не зависят от CPAL или Ctrl+C.
- Нестабильный Rust facade расширяется OwnedEngine и reference realtime host; borrowing offline API и PCM bytes сохраняются.
- `play` получает новый help/usage contract и `E4006`; старые `check`/`render`/`run` streams/exit codes не меняются.
- Zero allocation относится к Linen/host-owned callback path, а не к внутренним allocations CPAL/ALSA до или после него.
- Короткий audible RT-01 и отсутствие xruns не являются production-grade/hard-realtime guarantee.
- MIDI, events, voices, PM, probes, hot reload, GUI, plugin hosts и live controls не добавляются.

## Проверка

- Внешний harness компилирует CPAL data/error callbacks и OwnedEngine `Send + 'static`; старый borrowing failure сохранён как spike evidence.
- Fake device сравнивает mono/stereo output с offline Engine и independent analytic/reference vectors на fixed/variable/empty/partial/oversized partitions.
- Reset/restart, independent instances, first runtime diagnostic, output zeroing, odd layout, xrun/fatal error и drop order проверяются без реального устройства.
- Thread-isolated allocation harness измеряет OwnedEngine creation отдельно и steady-state callback render/error response после warmup.
- Real CLI tests проверяют options/help/source-error priority; manual RT-01 проверяет звук, Ctrl+C, cleanup и report на документированном reference environment.
- Полный debug/release/general/compatibility/differential/properties/static/doctest/rustdoc набор проходит без ignored tests или placeholders.
