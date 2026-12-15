# 0043. Batched performance sampling на coarse clocksource

- Статус: заменён ADR 0044 в части global batch scope до завершения acceptance; coarse-clock rationale сохраняется.
- Дата: 2026-12-15.
- Связанные документы: `SPEC.md` 0.27.0 §10.2; ADR 0037 и 0041.

## Контекст

A/B-сравнение 8A с accepted baseline `e0db04e39a14e97180014dd1177306ac9fd69f8a` не выявило regression: stress graph hash и machine-code size совпадают, HEAD быстрее baseline примерно на 2%. Оба absolute budget проходят. Однако required Engine A/A периодически превышает 5% только на коротких `gain`/`mix` workloads, включая повторы на неизменённом baseline.

Reference host использует `hpet` (`tsc` отсутствует в `available_clocksource`). Наблюдаемые elapsed values квантуются примерно по 1.187 µs. Для `gain` offline около 64 µs несколько таких единиц дают повторяющиеся расхождения 5.714%, а для 128-block timing около 60 µs — 5.824/5.825%. Это сопоставимо с полным 5% budget и делает существующий короткий timed interval непригодным для устойчивого A/A, даже при 31 series и CPU affinity.

## Варианты

1. **Оптимизировать ADSR/backend до случайного прохождения A/A.** Не устраняет квантование короткого таймера и не обосновано A/B, где regression отсутствует. Отклонено.
2. **Увеличить 5% threshold или принять отдельный удачный прогон.** Ослабляет заранее принятый gate и скрывает measurement limitation. Отклонено.
3. **Сменить clocksource или добавить architecture-specific cycle counter.** Требует системных привилегий либо нового unsafe/target-specific measurement boundary. Не требуется для текущего исправления. Отклонено.
4. **Измерять заранее фиксированный batch существующих operations и нормировать elapsed на batch size.** Сохраняет graph, execution path и thresholds, уменьшая относительную стоимость clock quantization. Выбрано.

## Решение

До запуска новых A/B measurements для 8A фиксируется `TIMING_BATCH = 16`:

- Сохраняются 5 warmup series и 31 measured series, median/MAD, 128-frame timing block и 200 ms offline interval.
- Одна block timing series измеряет `16 × 128 = 2048` последовательных blocks и делит total elapsed на 2048. Reset выполняется между series вне timed interval.
- Одна offline timing series измеряет 16 последовательных 200 ms renders того же graph, делит total elapsed на 16 и выполняет reset между series вне timed interval. Каждый interval содержит ровно 9600 frames при 48 kHz и полный WAV rendering path; это continuous-stream timing за 16 intervals, а не 16 независимо recreated Engines.
- Warmup использует тот же batch size. Compile, lowering, JIT и Engine creation по-прежнему измеряются отдельно и не включаются в steady-state timing.
- Per-block stress distribution по-прежнему измеряет 256 warmup и 4096 отдельных blocks с p50/p95/p99. Absolute limits остаются p50 ≤ 666.667 µs, p99 ≤ 1333.333 µs и offline ≤ 100 ms.
- Required supported Engine A/A для `gain`, `mix`, `source_dsp_stress_16` по-прежнему требует block и offline noise ≤ 5% в обоих optimizer modes. Same-source regression по-прежнему ограничен 5% против последнего accepted source baseline, измеренного тем же batched harness на том же host.
- Benchmark output публикует batch size, repetitions и текущий clocksource. Historical single-interval numbers остаются historical evidence и не переписываются.

Batch size выбран по наблюдаемому clock quantum до нового acceptance run и не подбирается по его результату. Повышение threshold, исключение invalid required rows и замена Engine другим backend запрещены.

## Последствия

- Short-workload timing получает достаточный timed interval, чтобы один clock quantum не исчерпывал 5% A/A budget.
- Offline reported value означает среднее время 200 ms interval внутри continuous batch, с reset между series, но без reset между внутренними intervals. Это явно отличается от прежнего independent 200 ms sample и поэтому фиксируется в report.
- A/B требует повторного baseline measurement с тем же batch size. Нельзя сравнивать новый HEAD с historical timing как будто методика совпадает.
- Изменяется только benchmark harness и его документация. DSP semantics, generated machine code, public APIs и production defaults не затрагиваются.
- Batched timing не заменяет per-call stress tail measurements и не доказывает realtime/device/FM readiness сверх ADR 0037.

## Проверка

- `CONFIG` содержит `timing_batch=16`, 2048 blocks и 16 offline intervals на series; `ENV` содержит clocksource.
- Все workloads сохраняют bitwise VM/safe/compiled/Engine/native parity.
- Baseline `e0db04e` и HEAD проходят одинаковый benchmark с одинаковыми graph/config/repetitions.
- Принимаются только прогоны с валидными required Engine A/A, absolute budgets и same-source regression ≤ 5%.
- Full root/adapter debug/release/static/doctest/rustdoc corpus остаётся зелёным; benchmark не становится wall-clock functional assertion.
