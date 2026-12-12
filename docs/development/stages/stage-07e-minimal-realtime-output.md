# Этап 7E — Minimal realtime output

- Статус: завершён 2026-12-12 по `SPEC.md` 0.16.0 и ADR 0028. Полный debug/release DoD, audible RT-01 и callback benchmark выполнены; следующий этап — 7F по отдельной задаче.
- Источник требований: `SPEC.md` 0.16.0 §5.1–§5.8.2, §6.1–§6.5, §7, §9 (7E), §10 и §13–14.
- Связанные ADR: `0028`; дополняются `0020`, `0021`, `0027`.
- Блокирует: 7F и последующие release stages.

## 1. Контекст

7D разделил compilation, opaque executable, preallocated borrowing Engine и offline WAV. CPAL callback требует `Send + 'static`, поэтому до production host необходимо доказать владение artifacts и mutable state без самоссылочной структуры. Pre-7E spike подтвердил CPAL 0.18.2 API, device configuration и `E0521` для borrowing Engine.

Пользователь явно назначил полную реализацию 7E и выбрал continuous playback до Ctrl+C. ADR 0028 принят до ownership/production changes.

## 2. Ожидаемый результат

- Arc-backed `OwnedEngine` переносится в CPAL callback и сохраняет весь Engine/VM contract; borrowing offline API остаётся.
- Один `RealtimeCallback` обслуживает CPAL и fake device, разбивает произвольные host buffers на bounded Engine blocks и не выделяет память в steady-state.
- `linen play` компилирует/verifies до stream start, выбирает exact f32/rate/channel config, сообщает runtime/host diagnostics и обрабатывает xruns.
- Ctrl+C и fatal errors останавливают и уничтожают stream без dangling audio thread; новый start получает fresh state.
- RT-01 реально звучит на reference environment, а callback benchmark содержит duration distribution, block/rate/graph и xrun/underrun data.

## 3. Объём и allowlist

### Production

- `src/engine.rs`, `src/vm/execute.rs`, `src/vm/mod.rs`: owned execution handle и shared immutable bytecode ownership.
- `src/realtime.rs`: общий callback, CPAL negotiation/lifecycle/report и structured host errors.
- `src/render/mod.rs`: общая retained-origin локализация Engine runtime errors.
- `src/main.rs`: `play`, Ctrl+C control loop, diagnostics и exit codes.
- `src/api.rs`, `src/lib.rs`: только необходимый facade plumbing.
- `Cargo.toml`, `Cargo.lock`: pinned CPAL/Ctrl+C host dependencies.

### Документация и tests

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `tests/**`, `fixtures/**`, `test-support/**` по необходимости;
- временный spike harness в `target/tmp/pre-7e-backend-ownership-spike/`, удаляемый после фиксации evidence.

Другие compiler/IR/bytecode/DSP modules и toolchain сохраняются.

## 4. Нецели

- Hard/production realtime, universal glitch-free support и voice-count claims.
- Resampling, sample/channel conversion, arbitrary topologies и все sample formats.
- MIDI, events, voices, PM, envelopes, probes, GUI, hot reload, live controls и plugins.
- Optimizer, 7G migration, serialization/package infrastructure и преждевременные placeholders.

## 5. Контракты реализации

1. OwnedEngine использует `Arc<ExecutableProgram>` и общий VM dispatch; никаких deep clones, leaks, globals, unsafe или mutable executable access.
2. Creation повторяет config/rate/source-aware resource checks до runtime allocations. Independent Engines не разделяют state.
3. CLI defaults — 48 000 Hz/128 frames. Device config обязан быть f32, иметь exact rate/channels и объявленный buffer range, содержащий requested block.
4. Requested fixed buffer не считается гарантией фактического callback size. Callback partitioning поддерживает empty/partial/variable/oversized host buffers без allocations и меняет только host partitioning.
5. Первый runtime error сохраняется, текущий и промежуточные callbacks получают нули, stream останавливается, CLI возвращает исходную `E4001` с exit 1.
6. `ErrorKind::Xrun` увеличивает output xrun/underrun counters и продолжает stream. Остальные stream errors terminal и получают source-free `E4006`/exit 2.
7. Callback не выполняет blocking I/O/compile/load/log/clock/UI wait и не ждёт locks. Error slots заранее созданы и используют `try_lock`.
8. Ctrl+C только ставит atomic flag. Control thread вызывает pause и drop; clean Ctrl+C даёт exit 0 и report. Declared duration не останавливает play.
9. Fake device использует тот же callback и сравнивает samples с offline Engine, а не с повторным вызовом того же callback.
10. Benchmark timing/history находятся во внешнем wrapper; обычный callback не содержит diagnostic history buffers.

## 6. Порядок реализации

1. [x] Изучены SPEC/ADR, Engine/VM/render/CLI, allocation harness и CPAL API.
2. [x] Компилирующийся CPAL harness подтвердил bounds/device/drop; borrowing failure воспроизведён.
3. [x] Принят ADR 0028 и созданы task/stage documents до ownership changes.
4. [x] Завершены owned ownership harness, fake parity/allocation checks и spike go/no-go.
5. [x] Реализованы realtime callback, CPAL host и CLI `play`; focused tests проходят.
6. [x] Выполнены real RT-01, benchmark, compatibility и полный debug/release DoD.
7. [x] Current-state docs и фактические результаты обновлены; временные artifacts удалены.

## 7. Матрица проверки

| Требование | Positive/negative/boundary cases | Независимый oracle |
|---|---|---|
| Owned execution | Send/'static, borrowed compatibility, independent instances, reset | Type system, analytic samples и exact config errors |
| Callback blocks | Mono/stereo, `1/3/64/128/256`, variable/empty/partial/oversized | Offline Engine и independent reference |
| Runtime failure | First error, poison, zeroed failed/subsequent buffer, reset | Structured VM error и exact SourceId/span/frame |
| Host errors | Odd layout, xrun continue, fatal stop, pause failure | Explicit variants/counters/`E4006` |
| Device config | Exact f32/rate/channels, range boundaries, unknown range | Supported config metadata |
| Lifecycle | Start/Ctrl+C/stop/drop/restart, no stale state | Fresh offline Engine output и process status |
| Allocations | Create vs callback success/error/reset after warmup | Thread-isolated counter |
| CLI | Help/options/source failure/report/exit codes | Process streams/status |
| RT-01 | Audible signal, Ctrl+C, timing distribution/xruns | Прослушивание и external Instant measurements |
| Compatibility | Все прежние suites debug/release | Старые expected/PCM/diagnostics |

Audio tolerance остаётся `2e-5 + 2e-5 × abs(expected)` для transcendental reference comparisons. Same-target offline/fake callback с одинаковым VM operation order сравнивается bitwise; arithmetic, counters, diagnostics и PCM bytes — точно.

## 8. Definition of Done

- [x] Все требования SPEC §5.8.2 и §9 (7E) реализованы через один Engine path.
- [x] CPAL/OwnedEngine spike даёт go, borrowing offline compatibility сохранена.
- [x] Fake-device/offline parity, partitions/reset/errors/instances и allocation checks проходят.
- [x] Negotiation/start/Ctrl+C/fatal errors/xruns/cleanup соответствуют ADR 0028.
- [x] `play` работает через real CLI; RT-01 audible smoke и benchmark документированы с environment/config.
- [x] Нет placeholders, ignored/flaky/network tests, deep clones или future-stage APIs.
- [x] Focused и полный debug/release/general/static/doctest/rustdoc наборы прошли.
- [x] Старые WAV/diagnostics/CLI contracts сохранены; временные spike/benchmark artifacts удалены.

## 9. Обязательные команды

```bash
cargo test --test engine --locked
cargo test --test realtime --locked
cargo test --test cli --locked
cargo test --test reference --locked
cargo test --test compatibility --locked
cargo test --test differential --locked
cargo test --test properties --locked
cargo test --test allocations --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --release --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

## 10. Фактические результаты — 2026-12-12

### Spike и production

- CPAL 0.18.2 и Ctrl+C 3.5.4 подтверждены с pinned Rust 1.99.1. CPAL data/error callbacks требуют `Send + 'static`; исходный borrowing harness получил `E0521`, а Arc-backed `OwnedEngine` успешно переместился в настоящую CPAL callback-сигнатуру и был уничтожен вместе со stream.
- Borrowing `Engine`/`Vm::new` сохранены. Приватный VM bytecode source поддерживает borrowed/shared ownership без unsafe, leaks, globals или deep clone. Creation переиспользует config/rate/delay/resource checks и общий dispatch.
- `RealtimeCallback` нарезает fixed/variable/empty/partial/oversized host buffers, сохраняет первый structured runtime error lock-free, обнуляет failed/subsequent buffers и поддерживает reset/independent instances. CPAL xruns считаются отдельно и продолжают output; остальные stream errors запрашивают stop.
- `RealtimeDevice` выбирает exact f32/rate/channels/buffer-range config, отклоняет unsupported/mismatched configs, создаёт OwnedEngine до stream construction и выполняет pause/drop cleanup. `linen play` работает до Ctrl+C с `E4001`/exit 1 для DSP и `E4006`/exit 2 для host errors.
- Добавлены `fixtures/valid/stage-07e-rt-01.ln`, `fixtures/invalid/stage-07e-runtime-nonfinite.ln`, 9 realtime integration tests, 4 CLI tests и 1 allocation test. `E4006` зарегистрирован как `ErrorCode::RealtimeHost`; diagnostics census обновлён. Ubuntu CI устанавливает ALSA development files.

### Focused и общий набор

- Прошли `cargo test --test realtime` (9), `cli` (48), `diagnostics` (8), `engine` (10), `reference` (4), `compatibility` (12), `differential` (10), `properties` (10) и `allocations` (9), все с `--locked`.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --doc --locked` (1 passed), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked` и `git diff --check` успешны.
- Полные `cargo test --all-targets --locked` и `cargo test --all-targets --release --locked`: **453 integration + 9 allocation tests = 462**, 0 failed/ignored в каждом profile.
- Allocation suite дополнительно прошёл **5 default + 5 serial + 9 isolated запусков**. Owned callback creation имеет положительный allocation delta; measured callback render/reset, xrun/fatal reporting и runtime error/retry/reset после warmup имеют delta 0.

### Audible RT-01 и lifecycle

Reference environment: CachyOS Linux 7.3.5-2-cachyos x86_64, AMD Ryzen 9 7945HX, Rust 1.99.1, CPAL ALSA, `Default Audio Device`, PipeWire/PulseAudio default sink, f32 interleaved stereo, 48 000 Hz, requested/negotiated 128 frames.

- Команда `timeout --preserve-status --signal=INT --kill-after=5s 3s target/debug/linen play fixtures/valid/stage-07e-rt-01.ln --sample-rate 48000 --block-size 128` завершилась с exit 0: 1122 callbacks, 143616 frames, 0 stream errors/xruns/underruns. Пользователь подтвердил слышимый непрерывный stereo-тон.
- Финальный односекундный smoke на свежесобранном итоговом binary также завершился с exit 0: 375 callbacks, 48000 frames, 0 errors/xruns/underruns.
- Real fail-stop с `fixtures/invalid/stage-07e-runtime-nonfinite.ln` завершился с exit 1 и исходной `E4001` на `stereo(tone, tone)`, sample index 0, после stream cleanup.
- Fresh-instance/reset/restart и drop-order проверены fake/CPAL harness; dangling audio thread не наблюдался.

### Callback timing benchmark

Release external harness вызывал production `RealtimeCallback` через CPAL и использовал `Instant` только в wrapper. Duration history была preallocated; после 32 warmup callbacks выполнен один 3-second run, 1126 callbacks всего и 1094 measured durations.

- База: commit `47abf469cb78704aa09877eb21b3253ac5d7bf49` плюс uncommitted 7E implementation на момент измерения; это не current-HEAD или commit-bound release evidence. Последующий review изменил negotiation guard и чтение ошибки после stop, но не measured callback render path.
- RT-01 graph: 7 IR nodes, 8 bytecode instructions, shared sine/amplitude/stereo; events/voices/probes/optimizer отсутствуют.
- Requested/negotiated/actual maximum: 128 frames; deadline при 48 kHz: 2666.666667 µs.
- Min 3.561 µs; median 5.935 µs; mean 6.124 µs; p95 8.309 µs; p99 20.180 µs; max 46.294 µs.
- 144128 frames, 0 stream errors, 0 xruns, 0 underruns. Временный harness и его build artifacts удалены после измерения.

### Найденные дефекты

Исходный borrowing ownership gap воспроизведён как `E0521` и устранён через OwnedEngine до production host. Дефектов прежних DSP/WAV/diagnostics algorithms не обнаружено. Во время работы исправлены неверный expected frame count в новом тесте и ownership временного benchmark Vec; production expected/tolerances не ослаблялись.

### Оставшиеся ограничения

- Reference acceptance ограничен перечисленным Linux/ALSA/device/f32/stereo/48 kHz setup. Другие CPAL platforms/hosts, mono real-device output и arbitrary topologies не проверены.
- Нет production-grade/hard-realtime или universal glitch-free гарантии. Короткий run и нулевые counters не доказывают отсутствие будущих xruns; CPAL/backend internals вне Linen/host-owned measured path не входят в allocation claim.
- Timing numbers относятся к указанному uncommitted working tree и внешнему wrapper. Commit-bound release benchmark остаётся обязательным на RC вместе с прежним 6H item.
- MIDI, events, voices, PM, probes, optimizer, hot reload, live controls, plugins и stable persistence не реализованы. Следующий production-этап — 7F по отдельной задаче и allowlist.

Все пункты §8 выполнены. Этап 7E завершён.
