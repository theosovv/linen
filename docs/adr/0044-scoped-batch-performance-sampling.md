# 0044. Scoped batch performance sampling

- Статус: принят и реализован; scoped A/B подтвердил performance gate 8A. Заменяет scope ADR 0043.
- Дата: 2026-12-15.
- Связанные документы: `SPEC.md` 0.28.0 §10.2; ADR 0037, 0041 и 0043.

## Контекст

ADR 0043 назначил 16 repetitions на timed series для всех workloads и backends. Это устранило HPET-induced A/A на коротких `gain`/`mix`, но полный HEAD benchmark превысил 30 минут и был остановлен по timeout. Для `source_dsp_stress_16` один старый offline interval занимает сотни milliseconds на reference VM/safe, поэтому увеличение в 16 раз не требуется для timer resolution и занимает большую часть прогона.

Timeout не является performance verdict: завершённого required corpus и A/B с новым harness нет. Нужно ограничить batch случаями, для которых он устраняет доказанную measurement problem, сохранив все проверки и время исполнения benchmark разумным.

## Варианты

1. **Повторять global batch 16 с большим timeout.** Сохраняет методику, но требует десятков минут на каждый A/B и расходует время на operations, где clock quantum уже несуществен. Отклонено.
2. **Уменьшить outer series или исключить VM/safe/stress coverage.** Сокращает заранее принятый corpus. Отклонено.
3. **Использовать batch 16 только для доказанно коротких `gain`/`mix`, batch 1 для остальных.** Сохраняет series, parity, absolute/stress и required Engine gates, устраняя как coarse-timer noise, так и timeout. Выбрано.
4. **Подбирать batch по полученному A/A каждой строки.** Делает acceptance зависимым от желаемого результата. Отклонено.

## Решение

До нового complete A/B фиксируется workload-scoped batch:

| Workload | Block/offline timing batch | Причина |
|---|---:|---|
| `gain` | 16 | Старые timed intervals около 60 µs; HPET quantum исчерпывал 5% A/A |
| `mix` | 16 | Тот же подтверждённый short-timer случай |
| Все остальные, включая `adsr` и `source_dsp_stress_16` | 1 | Timed intervals достаточно велики; historical per-200 ms сравнение сохраняется |

- Batch определяется только именем заранее перечисленного workload и не зависит от измеренного A/A. Дополнительные repetitions не выбираются для исправления отдельной строки задним числом.
- Для `gain`/`mix` одна block series содержит `16 × 128 = 2048` последовательных blocks, offline series — 16 последовательных 200 ms intervals; elapsed делится на batch size. Reset выполняется между series вне timer.
- Для остальных workloads сохраняется исходный ADR 0037 interval: 128 blocks либо один 200 ms render, reset после series вне timer.
- Сохраняются 5 warmup/31 measured series, median/MAD, полный VM/safe/compiled/Engine corpus и 256 warmup/4096 отдельных stress blocks. Ни один backend или workload не исключается.
- Required supported Engine A/A остаются `gain`, `mix`, `source_dsp_stress_16` в `None`/`Baseline`, block и offline ≤ 5%. Same-source regression и absolute thresholds не меняются.
- `CONFIG` публикует scoped policy и clocksource; каждая `TIMING` строка содержит фактический batch. Baseline и HEAD обязаны использовать идентичный harness.

ADR 0043 сохраняет обоснование coarse-clock correction, но его global batch scope заменяется этим решением. Незавершённый timeout run не считается accepted или rejected performance evidence.

## Последствия

- Короткие required micro workloads получают достаточный timed interval, а long reference/stress workloads не умножаются без необходимости.
- Для всех workloads, кроме `gain`/`mix`, новые measurements сохраняют исходную 200 ms independent-render методику и непосредственно сопоставимы с accepted baseline после повторного измерения.
- `gain`/`mix` offline означает average continuous-stream 200 ms interval внутри batch; reset находится между series, как принято в ADR 0043.
- Production code, DSP semantics и machine code не затрагиваются.

## Проверка

- `CONFIG` содержит `short_workloads=gain|mix`, `short_batch=16`, `default_batch=1`; `TIMING` содержит соответствующий batch.
- Полный benchmark завершается без timeout и выводит все parity/timing/A/A/stress rows для обоих optimizer modes.
- Baseline `e0db04e` и HEAD измеряются последовательно на одном host с идентичными функциями замера.
- Acceptance требует всех required Engine A/A ≤ 5%, absolute budgets и same-source regression ≤ 5%; timeout или diagnostic non-Engine A/A не скрываются в report.
- Full root/adapter debug/release/static/doctest/rustdoc corpus остаётся обязательным.
