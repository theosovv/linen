# Backlog linen

Здесь фиксируются обоснованные будущие улучшения, которые не входят в уже назначенный production-этап. Запись не является разрешением на реализацию: для работы нужна отдельная задача с allowlist, а изменение контрактов сначала получает `SPEC.md`/ADR по обычному процессу.

Обязательные технические результаты аудита baseline были назначены corrective stage 6H и реализованы. Фактические проверки, исторические working-tree benchmark numbers и оставшиеся SHOULD-задачи находятся в [`stages/stage-06h-reliability-and-release-foundations.md`](stages/stage-06h-reliability-and-release-foundations.md). Commit-bound after-benchmark остаётся открытым release-blocking пунктом Core 0.1 RC и не считается current-HEAD performance evidence.

## Завершено в 6H

| Элемент | Статус | Назначение |
| --- | --- | --- |
| Stack safety для left-deep binary/pipeline chains | Исправлено structural depth/`E1102`, debug/release regressions | 6H.1 |
| Нестабильный process-wide allocation harness | Исправлено thread-local isolation/warmup/controls, 35/35 repeats | 6H.2 |
| BUF-001 — buffered PCM16 writer | Реализовано; WAV hash и before/after measurements подтверждены | 6H.3 |
| Source/token/structural/audio resource budgets | Реализованы checked limits и `E1002`/`E1104`/`E4005` | 6H.4 |
| VM post-error contract | Реализован poison до `reset()` с regressions | 6H.5 |
| Release/platform/fuzz/docs/benchmark verification | Release/docs и working-tree measurements выполнены; commit-bound after-benchmark остаётся release item Core 0.1 RC; platform CI и полноценный fuzzing остаются отдельными SHOULD | 6H.6 |

Подробные contracts, test matrix, DoD и фактические результаты находятся в stage 6H и `SPEC.md`.

## BUF-001. Буферизация PCM16-записи при рендере

- Статус: завершён в 6H.3; buffered library renderer и явный flush реализованы, совместимость WAV и working-tree measurements записаны в stage report. Commit-bound after-benchmark остаётся открытым release item Core 0.1 RC.
- Источник: benchmark baseline этапа 3 от 2026-11-21 в [`stages/stage-03-ir-bytecode-vm.md`](stages/stage-03-ir-bytecode-vm.md).
- Программа для повторного измерения: `fixtures/valid/stage-03-benchmark.ln`.

### Историческое наблюдение

Renderer записывал каждый PCM16 sample отдельным `write_all`. На локальном sample-major baseline после review-исправлений для 60 секунд звука при block size 128 медианное wall time составило 5.381 с, включая примерно 4.664 с system time и 0.705 с user time. Block sizes `1`, `3`, `64`, `128`, `256` не меняли порядок результата; исторический instruction-major baseline сохранён в stage document.

Эти числа относятся только к задокументированному старому окружению и не являются характеристиками текущего HEAD. Они обосновывают измерение buffering, но не доказывают его эффект заранее.

### Обязательный объём 6H.3

- Буферизация на library renderer boundary, чтобы улучшение работало для любого `Write`, а не только для CLI `File`.
- Сохранение streaming: память ограничена выбранным output buffer и не растёт от длительности WAV.
- Сохранение PCM16 bytes, sample indices, diagnostics, `Write` error propagation и atomic CLI publish.
- Явный flush и обработка flush/I/O errors.
- Без изменений VM/DSP, block semantics, WAV format или numeric tolerances попутно.

### Критерии приёмки

1. Все существующие audio/WAV/CLI/differential/compatibility tests проходят без изменения expected.
2. Runtime/I/O failure по-прежнему не публикует частичный итоговый WAV; buffered data корректно flushed только в рамках успешного render.
3. Повторный benchmark использует тот же fixture, release profile, sample rate и block sizes; документируются before/after median wall, user/system time и realtime factor при том же окружении.
4. Совместимый deterministic output сравнивается по bytes/hash.
5. Отсутствие ускорения — допустимый результат измерения, а не повод скрыть данные или добавить неоправданную сложность.
6. Новые numeric tolerances и performance gates на нестабильном CI не входят в эту задачу.

## Отложенные направления

Product-driven post-0.1 направления и их gates находятся в `SPEC.md` и [`../explainable-fm.md`](../explainable-fm.md). Ecosystem sequence находится в [`../linen — подготовка к экосистеме.md`](../linen%20%E2%80%94%20%D0%BF%D0%BE%D0%B4%D0%B3%D0%BE%D1%82%D0%BE%D0%B2%D0%BA%D0%B0%20%D0%BA%20%D1%8D%D0%BA%D0%BE%D1%81%D0%B8%D1%81%D1%82%D0%B5%D0%BC%D0%B5.md). Они не дублируются здесь как параллельный roadmap и не разрешают преждевременную реализацию.
