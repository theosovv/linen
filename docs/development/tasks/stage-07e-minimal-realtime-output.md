# Этап 7E — полная реализация minimal realtime output

- Статус: полная реализация и приёмка завершены 2026-12-12; следующий этап — 7F по отдельной задаче.
- Исполнитель: агент по явному пользовательскому поручению полной реализации 7E.
- Основной stage document: `docs/development/stages/stage-07e-minimal-realtime-output.md`.
- Связанные ADR: `0028`, `0027`, `0020`, `0021`.

## Контекст

- 7D и post-review corrective завершены; borrowing Engine и offline WAV работают.
- Обязательный backend/ownership spike выявил CPAL `Send + 'static` bounds и `E0521` при перемещении borrowing Engine.
- Пользователь выбрал полную реализацию, CPAL reference backend и continuous `play` до Ctrl+C.

## Задача

1. Завершить компилирующийся spike, зафиксировать SPEC 0.16.0, ADR 0028 и go/no-go.
2. Добавить минимальный Arc-backed OwnedEngine рядом с borrowing Engine без изменения VM semantics.
3. Реализовать общий allocation-free realtime callback, fake-device parity и CPAL default-output host.
4. Добавить continuous `linen play` с exact f32/rate/channel negotiation, Ctrl+C, source diagnostics, xrun/fatal error policies и cleanup.
5. Проверить allocations, lifecycle/errors/CLI/compatibility, провести audible RT-01 и callback benchmark.
6. Обновить текущую документацию только по фактически работающему результату.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`, `docs/**`;
- `Cargo.toml`, `Cargo.lock`;
- `src/engine.rs`, `src/api.rs`, `src/lib.rs`, `src/vm/execute.rs`, `src/vm/mod.rs`, `src/render/mod.rs`, `src/realtime.rs`, `src/main.rs`;
- `tests/**`, `fixtures/**`, `test-support/**` по необходимости;
- временный harness только в ignored `target/tmp/pre-7e-backend-ownership-spike/`.

Другие production files и toolchain не меняются. Временные заглушки не создаются.

## Нецели

- Production-grade/hard realtime, универсальная backend support matrix и гарантия отсутствия xruns.
- Resampling, channel conversion, non-f32 formats, arbitrary device topologies и device-selection UI.
- MIDI, events, voices, ADSR, PM, probes, analysis, inspection, hot reload и live controls.
- Optimizer, source DSP migration, stable bytecode/persistence, plugin/package infrastructure.
- Изменение прежнего language/DSP/WAV/offline CLI поведения или weakening tests/tolerances.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Spike/ownership | CPAL bounds, `OwnedEngine: Send + 'static`, independent instances, drop | Rust type system и исходный `E0521` |
| SPEC §5.8.2 callback | Fixed/variable/empty/partial/oversized/odd buffers | Offline Engine samples и analytic/reference PCM |
| Lifecycle/errors | Ctrl+C, fatal stream error, xrun, runtime poison/reset, fresh restart | Explicit variants/counters и exact `E4001` labels |
| Negotiation | f32 mono/stereo, exact rate/channels, buffer bounds | CPAL supported configs и typed `E4006` |
| Allocations §10.1 | Creation отдельно; callback success/error после warmup | Thread-isolated counter |
| CLI §6.1 | Help/options/source errors/Ctrl+C/report/exit codes | Process streams/status; real-device smoke отдельно |
| RT-01/benchmark | Audible playback, cleanup, timing distribution/xruns | Прослушивание и внешний timing wrapper |
| Compatibility | Весь прежний corpus debug/release | Старые expected samples/diagnostics/WAV |

Expected не вычисляется проверяемым realtime callback. Fake device получает expected через отдельный offline Engine; analytic/reference cases остаются дополнительным контролем.

## Критерии приёмки

- [x] Spike даёт go; OwnedEngine компилируется в реальном CPAL callback без leaks/unsafe/deep clone.
- [x] Fake-device/offline parity, partitions/reset/errors/instances проходят.
- [x] Callback allocation checks и bounded work проходят.
- [x] `play`, negotiation, Ctrl+C, xrun/fatal errors и cleanup работают по ADR 0028.
- [x] Audible RT-01 и callback benchmark задокументированы с environment/config.
- [x] Старые tests/API/WAV совместимы; placeholders/ignored tests отсутствуют.
- [x] Полный debug/release/static/doctest/rustdoc набор прошёл; фактические результаты записаны.

## Обязательные команды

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

## Отчёт об исполнении

- Allowlist расширен пользователем для `src/diagnostic.rs` и `.github/workflows/ci.yml`; другие production modules и toolchain не менялись. Полный diff ограничен согласованными execution/realtime/CLI/dependency/docs/test files.
- Spike дал go: исходный borrowing `E0521` доказан, OwnedEngine/CPAL ownership, parity/reset/errors/drop и zero-allocation fake callback прошли. Временные harness/build artifacts удалены.
- Реализованы OwnedEngine, общий callback, CPAL negotiation/lifecycle, `play` до Ctrl+C, source-aware `E4001`, host `E4006`, xrun/fatal reporting и cleanup. Audible RT-01 подтверждён пользователем; real nonfinite fail-stop вернул exit 1.
- Добавлены 9 realtime + 4 CLI integration tests и 1 allocation test. Debug/release — **453 integration + 9 allocation = 462**, 0 failed/ignored. Focused/general/static/doctest/rustdoc/diff checks прошли; allocations — 5 default + 5 serial + 9 isolated запусков.
- Release callback benchmark на документированном reference environment: 1094 measured durations после warmup, median 5.935 µs, p99 20.180 µs, max 46.294 µs, 0 xruns/underruns. Полная конфигурация и uncommitted-working-tree limitation записаны в основном stage document.
- Placeholders, ignored tests и прежние production defects не оставлены. Поддержка ограничена проверенным reference environment; следующий этап — 7F.
