# 0037. Source DSP performance acceptance: absolute budgets и same-source regression

- Статус: принят для roadmap 7G.2–7G.6. Заменяет universal native/source 5% migration/deletion gate в ADR 0031 и performance-часть ADR 0034; исторические решения и measurements 7G/7G.1 не переписываются.
- Дата: 2026-12-13.
- Связанные документы: `SPEC.md` 0.20.0 §5.14, §5.20, §7, §9 (7G.2–7G.6), §10.2; ADR 0009, 0021, 0028, 0029, 0030, 0031, 0034 и 0035.

## Контекст

Universal требование «каждый source algorithm не медленнее specialized native более чем на 5% в `None` и `Baseline`» смешивало correctness, относительное сравнение реализаций, пригодность практического workload и защиту от последующих regressions. На audited interpreter оно требовало результата, который не обеспечен execution architecture, и блокировало source-only roadmap независимо от фактического realtime headroom.

Audited worst-case source algorithm одновременно показывает большое относительное замедление и небольшую долю одного 128-frame block interval. Оба факта нужны: relative ratio является диагностической метрикой, а product acceptance требует absolute workload budget. Synthetic single-algorithm timing не доказывает FM/polyphony/device readiness.

## Варианты

1. Сохранить universal 5% native/source deletion gate. Смешивает несовместимые решения и поощряет numeric/semantic компромиссы ради timing. Отклонено.
2. Отменить performance acceptance полностью. Допускает неограниченную деградацию source execution. Отклонено.
3. Принимать deletion только по одному offline benchmark. Не доказывает realtime block headroom и не защищает accepted source baseline. Отклонено.
4. Разделить correctness, absolute realtime/offline stress, same-source regression и informational native/source comparison. Выбрано.

## Решение

### Обязательная матрица gates

| Gate | Статус | Назначение |
|---|---|---|
| Numeric/diagnostic/state correctness | Обязателен всегда | Сохранить algorithm, operation order, failure semantics, origins и первый error frame |
| Allocation/resource/reset/partition | Обязателен всегда | Доказать preallocated execution и checked resource limits |
| Absolute realtime stress budget | Обязателен для canonical source/deletion | Доказать headroom на зафиксированном практическом DSP proxy |
| Offline stress budget | Обязателен | Сохранить offline render throughput |
| Same-source regression | Обязателен на reference host | Запретить регрессию последующих изменений против accepted source baseline |
| Native/source 5% | Цель compiled spike и публикуемая метрика | Сравнить с specialized Rust ceiling; не universal deletion law |
| Compile/create timings | Обязательные отдельные публикуемые measurements | Не скрывать module/JIT/creation cost в callback или VM-only timing |

Никакой timing gate не разрешает изменить numeric widths/order, diagnostics, state atomicity, poison/reset, source origins или public compatibility.

### Reference host и методика

Hard performance acceptance выполняется на заранее названном стабильном reference host. Shared CI timing не является hard failure. Каждый accepted report содержит:

- commit и diff status, OS, CPU, core count, toolchain, profile и lockfile identity;
- sample rate 48 000 Hz, block 128 frames, graph text/hash, nodes/instructions/kernel values/state/resources;
- warmup/measurement counts, median/MAD, а для block stress — p50/p95/p99;
- compile/create/VM-only/offline end-to-end раздельно;
- native/source, VM/safe-kernel/compiled и optimizer modes раздельно, когда соответствующие paths существуют;
- A/A repeated identical measurement, allocations и output parity на том же прогоне.

Micro/E2E использует минимум 5 warmup series и 31 measured series с median/MAD. Block stress после стабилизации использует 256 warmup blocks и 4096 measured blocks. A/A noise должен быть не более 5%; иначе прогон непригоден для hard acceptance и повторяется на стабильном окружении без заднего увеличения threshold. Functional tests не зависят от wall-clock.

### Pre-8A stress corpus

До deletion создаётся deterministic `source_dsp_stress_16`: 16 развёрнутых mono DSP chains, не voice engine и не событийная полифония. Для `i = 0..15`:

```text
f_i = 240 + 17*i
seed_i = 42 + 7919*i
raw_i = 0.20 * saw_polyblep(f_i)
      + 0.10 * square_polyblep(2*f_i)
      + 0.02 * noise(seed_i)
filtered_i = one_pole_lowpass(
    biquad_lowpass(raw_i, 1200 + 31*i, 0.707),
    4000
)
out = (filtered_0 + ... + filtered_15) / 16
```

Chains имеют independent state. Generator/source text фиксируются в benchmark support; production compiler graph не генерирует. Hard corpus дополнительно содержит `pan`, `sine`, PolyBLEP pair, one-pole/RBJ, noise, nested lazy PolyBLEP и record-state error/reset cases. После 8B/8D real FM/voice corpus обязан повторно подтвердить product budget.

### Absolute budgets до deletion

Для canonical source `source_dsp_stress_16`, steady-state VM/kernel-only на reference host:

```text
B = 128 / 48_000 s = 2666.667 µs
median block time ≤ 0.25 * B = 666.667 µs
p99 block time    ≤ 0.50 * B = 1333.333 µs
```

Для offline 200 ms render того же graph, compile excluded и измерен отдельно:

```text
median end-to-end render ≤ 100 ms
```

Также обязательны zero new steady-state allocations, checked resources, parity corpus и median same-source VM-only/offline E2E regression не более 5% против предыдущего accepted source baseline на том же reference host. Ни один existing accepted workload не должен получить новый >5% same-source regression. Первый accepted source result становится baseline, если предыдущего ещё нет.

Compile/create публикуются отдельно. Compiled code/helper resolution не выполняется из audio callback. Native/source ratios продолжают публиковаться, но deletion опирается на correctness и absolute budgets выше.

### Применение по этапам

- **7G.2:** существующий migration benchmark расширяется absolute units, environment/lock identity, A/A и `Baseline`-versus-`None`. Это diagnostic evidence, а не принятие будущего stress/backend/deletion gate.
- **7G.3:** record/RBJ performance измеряется и публикуется; native RBJ может остаться canonical.
- **7G.4:** backend candidates сравниваются на одном IR/corpus. Safe candidate цель — не менее 25% median improvement против source `None` на hard corpus без >5% regression accepted simple paths. Cranelift/native 5% остаётся целью, а не единственным критерием выбора.
- **7G.5:** canonical source migration обязана пройти absolute stress и same-source gates на выбранном supported execution path.
- **7G.6:** deletion и explicit-import break выполняются только после полного correctness/performance DoD и переноса native algorithms в independent test-only oracles.

Если correctness или absolute budgets не пройдены, native deletion и 8A остаются заблокированными. Следующий backend требует отдельного решения; threshold нельзя растягивать под текущий результат.

## Последствия

- Source-first migration не требует interpreter parity с каждым specialized native algorithm, но обязана доказать practical headroom и отсутствие same-source регрессий.
- Исторические `migrated`/`retained native` решения 7G остаются историческими фактами; новые canonical switches выполняются в 7G.5 по новой матрице.
- Absolute stress является synthetic proxy и не гарантирует будущие FM, voices, VST3 или device profiles.
- Timing noise явно публикуется; benchmark не становится flaky functional CI assertion.
- 8A остаётся заблокированной до полного 7G.6 DoD.

## Проверка

- Benchmark выводит absolute µs, block/audio-duration percentages, environment/commit/tree/toolchain/lock metadata, graph identity и все corresponding modes.
- A/A повторяет идентичный workload и сообщает noise/validity без изменения functional expectations.
- Reports отделяют compile/create, VM-only, offline E2E и host I/O; historical numbers не выдаются за current HEAD.
- Перед 7G.6 независимый prover воспроизводит stress corpus, median/p99/offline budgets, allocations/parity и same-source baseline на названном reference host.
