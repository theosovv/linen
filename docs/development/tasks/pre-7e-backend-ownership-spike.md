# Pre-7E — backend/ownership spike

- Статус: завершена 2026-12-12; **go** для production 7E по ADR 0028. Фактическая приёмка 7E записана отдельно.
- Исполнитель: агент по отдельному явному поручению после pre-7E corrective.
- Основные контракты: `SPEC.md` §5.8.1–5.8.2, §9 (7E), §10.1–10.2; ADR 0020 и 0027.

## Контекст

Offline host использует `ExecutableProgram` и preallocated borrowing `Engine<'program>`. Desktop audio callback может требовать `Send + 'static`, поэтому до production host нужно доказать реальными компилируемыми сигнатурами выбранного backend, как immutable executable и mutable Engine state принадлежат callback без `unsafe`, `Box::leak`, глобального singleton или скрытого deep clone.

CPAL является основным кандидатом. Точную версию выбирают по фактическому API и совместимости с pinned Rust 1.99.1, а не по памяти. Backend, support matrix и возможное ownership-изменение получают новый detailed ADR; ADR 0027 сохраняет исторический смысл borrowing offline API.

## Задача

1. Создать временный внешний harness через public Linen API с точно зафиксированной backend version. Проверить фактические callback bounds и перемещение созданного Engine в callback. Не добавлять backend в production `Cargo.toml` до принятия решения.
2. Зафиксировать sample formats, sample-rate negotiation, channels/interleaved layout, fixed/variable callback frames, `Send`/`Sync`, stream/callback drop order и возможность получить device config до compilation. Unsupported configurations должны иметь явную стратегию отклонения; Core не выполняет скрытый resampling/channel conversion.
3. Сравнить минимальные ownership variants: owned Engine, явный shared immutable program owner, отдельный owned host handle рядом с borrowing API и безопасное владение executable artifacts внутри Engine/VM. Проверить независимые instances и отсутствие per-callback cloning. `Arc` снаружи borrowing Engine сам по себе не является доказательством `'static` ownership.
4. Если borrowing API недостаточен, сначала записать доказанную причину и обновить SPEC/ADR. Реализовать только минимальный ownership slice, сохранив существующий offline API и WAV compatibility, если нет доказанной необходимости их менять.
5. Через fake callback/fake device сравнить output с offline Engine на одинаковой program/config, включая fixed/variable partitions, empty и неполный block, reset, ошибки и две независимые instances. Измерить Linen/host-owned callback path после warmup; errors передаются значениями без panic внутри harness.
6. Записать backend/version, доказанные bounds, ownership/lifetime/drop-order схему, ограничения, необходимость Core API change и оставшийся production 7E scope. Дать go/no-go для начала 7E. Future hot reload получает только краткую оценку совместимости ownership-схемы, без реализации или нового runtime contract.

## Разрешено менять

- `SPEC.md`, `CHANGELOG.md`, `docs/**`;
- при доказанной необходимости minimal ownership slice: `src/engine.rs`, `src/api.rs`, `src/lib.rs`, `src/vm/execute.rs`, `src/vm/mod.rs`;
- `tests/engine.rs`, `tests/allocations.rs` и непосредственно необходимый `test-support/**` для выбранной ownership/fake-callback схемы;
- временный harness только в ignored `target/tmp/pre-7e-backend-ownership-spike/`. Его manifest/source и точная backend lock information фиксируются в report, а временные binaries/output удаляются до завершения.

Production-код вне перечисленных файлов, `src/main.rs`, production Cargo manifests/lockfile и toolchain не меняются. Любое расширение allowlist требует отдельного согласования.

## Нецели

- `linen play`, production realtime host, открытие реального stream как обязательный automated test и audible RT-01 acceptance.
- Events, PM, ADSR, voices, probes, optimizer, hot reload и plugin/VST integration.
- Универсальная backend support matrix, все sample formats/topologies, production-grade или hard-realtime claims.
- Redesign compiler/VM, stable bytecode ABI, новые placeholders или мёртвые public APIs.

## Контракт и независимые проверки

| Требование | Проверка | Независимый oracle |
|---|---|---|
| Backend API | Компилирующийся harness с exact version и фактическими generic bounds | Опубликованная документация выбранной версии и compiler diagnostics |
| Ownership | Несколько callback-owned instances, drop order, immutable executable | Rust type system; никаких leaks/globals/unsafe/deep clone per callback |
| Fake-device parity | Fixed/variable/empty/partial partitions, reset, errors | Samples того же program через offline Engine; analytic constant/sine vectors дополнительно |
| Steady state | Warmup, затем callback render/reset/error response | Существующий thread-isolated allocation counter для Linen/host-owned path |
| Compatibility | Existing offline/reference/WAV suites | Старые expected samples, diagnostics и PCM bytes |

Реальное устройство MAY быть проверено коротким manual smoke. При его отсутствии report явно различает compile-time ownership, fake callback, unverified real device и остающийся audible RT-01. Spike без компилирующегося ownership harness не даёт go для production 7E.

## Критерии приёмки

- [x] Backend/version и фактические callback/device/stream bounds задокументированы.
- [x] Ownership схема доказана компилирующимся кодом для нескольких независимых instances.
- [x] Fake-callback parity/reset/errors/partitions и allocation checks прошли.
- [x] Нужный minimal Core API change принят через SPEC/ADR до кода либо задокументировано, что он не требуется.
- [x] Existing offline API, diagnostics и WAV compatibility сохранены либо отдельно согласованы.
- [x] Временные spike-файлы удалены; production dependencies/placeholders отсутствуют.
- [x] Записаны ограничения, real-device/audible status и go/no-go для production 7E.

## Обязательные команды

После focused engine/allocation/fake-callback checks:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --all-targets --locked
cargo test --all-targets --locked --release
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
git diff --check
```

Allocation suite повторяется в default, serial и isolated modes. Реальные CLI `render`/`run` scenarios обязательны при изменении Core execution API.

## Отчёт об исполнении

- Выбраны `cpal = "=0.18.2"` и `ctrlc = "=3.5.4"`; MSRV совместимы с Rust 1.99.1. CPAL data callback имеет `FnMut(&mut [T], &OutputCallbackInfo) + Send + 'static`, error callback — `FnMut(cpal::Error) + Send + 'static`. `ErrorKind::Xrun` и negotiated buffer query подтверждены фактическим source/API.
- Внешний harness в ignored `target/tmp/pre-7e-backend-ownership-spike/` сначала собрал dummy CPAL callback и незапущенный stream. Reference device сообщил `F32`, 2 channels, 48 000 Hz, range 16..=262144; `Fixed(128)` дал negotiated 128 и корректный drop. ALSA documentation/source подтверждает, что actual callback может отличаться от requested fixed size.
- Перемещение borrowing `Engine` в callback воспроизвело `E0521: borrowed data escapes outside of function`. После фиксации ADR 0028 добавлен минимальный Arc-backed `OwnedEngine` рядом с borrowing API; положительный harness подтвердил `Send + 'static`, реальную callback-сигнатуру, independent instances, reset/errors и drop order без unsafe/leak/global/deep clone.
- Fake-callback fixed/variable/empty/partial/oversized partitions совпали bitwise с отдельным borrowing/offline Engine; constant/sine vectors и poison/reset прошли. Thread-isolated external allocation harness дал **0 allocations** для measured owned callback render/reset после warmup. Production integration позднее расширил эти проверки на общий RealtimeCallback и error paths.
- Backend ограничения и production scope записаны в ADR 0028: exact f32/rate/channels, bounded chunking, nonfatal xrun, terminal DSP/fatal host errors, pause/drop cleanup и fresh start. Hot reload получает совместимую shared immutable ownership основу, но не реализуется и не получает нового contract.
- Итоговый интегрированный набор 7E: debug/release по **453 integration + 9 allocation = 462**, 0 failed/ignored; fmt/clippy/doctest/rustdoc/diff успешны, allocations дополнительно прошли 5 default + 5 serial + 9 isolated runs. Полный отчёт, audible RT-01 и benchmark находятся в `../stages/stage-07e-minimal-realtime-output.md`.
- Временные manifests/source/lock/binaries/output удалены. Spike сам не завершал production 7E; production host и audible acceptance выполнены и задокументированы отдельной задачей.
