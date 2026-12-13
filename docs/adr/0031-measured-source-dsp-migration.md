# 0031. Module-per-family source DSP migration, native mirrors и gated deletion

- Статус: принят; historical migration и canonical-switch decisions 7G сохранены. Universal native/source 5% migration/deletion gate заменён ADR 0037 для roadmap 7G.2–7G.6; остальные dual implementation/oracle/compatibility правила действуют.
- Дата: 2026-12-12.
- Связанные документы: `SPEC.md` 0.18.0 §5.13–§5.15, §5.19, §7, §9 (7G), §10.2; ADR 0019, 0024, 0025, 0026, 0029 и 0030. Актуализация 2026-12-13: `SPEC.md` 0.20.0 и ADR 0037.

## Контекст

7C создал только `stdlib/mixing.ln` с dual `gain`/`mix`, а 7F установил correctness/performance gates. Пользователь расширил 7G: перенести в source stdlib все algorithms, которые можно сохранить по numeric/resource/performance contracts, оставив минимальный общий Kernel и разрешив необходимые typed primitives из ADR 0030.

Native implementation и canonical public source являются разными решениями. Удаление native builtin также меняет source compatibility старых unqualified programs и лишает differential baseline, если заранее не сохранён independent oracle. Поэтому максимальная migration не должна превращаться в big-bang cleanup или скрытую подмену builtin.

## Варианты

1. **Только measured `gain`/`mix`.** Маленький этап, но не выполняет выбранную пользователем цель максимального source DSP.
2. **Перенести всё и сразу удалить native.** Даёт короткий список builtins, но нарушает gates, compatibility и независимость oracle. Отклонено.
3. **Независимые family slices с explicit source/native modules.** Каждый algorithm получает dual path, acceptance и решение; native deletion оформляется отдельно. Выбрано.
4. **Автоматический source prelude после migration.** Сохранил бы старые unqualified calls, но изменил builtin-only prelude и explicit import policy. Не выбирается заранее; это отдельный compatibility вопрос deletion task.
5. **Оставить builtin descriptors как скрытый redirect к stdlib.** Сохранил бы имена, но создал запрещённую hidden algorithm substitution. Отклонено.

## Решение

### Целевой layout и alternatives

Модули создаются только с реальной реализацией соответствующего slice:

```text
stdlib/
├── mixing.ln                    # gain, mix, equal-power pan
├── oscillators.ln               # sine/phasor/naive/PolyBLEP waveforms
├── filters.ln                   # one-pole и RBJ lowpass equations
├── random.ln                    # SplitMix64 noise
└── native/
    ├── mixing.ln                # временные native baseline wrappers
    ├── oscillators.ln
    ├── filters.ln
    └── random.ln
```

Source и native modules одной family имеют одинаковые public function names/signatures. A/B выбор осуществляется только imports/aliases:

```linen
use "stdlib/oscillators.ln" as source;
use "stdlib/native/oscillators.ln" as native;

let a = source.saw(110);
let b = native.saw(110);
```

`stdlib/native/mixing.ln` добавляется первым как механический wrapper над сохранёнными builtins. Остальные paths являются целевым layout, а не разрешением создать empty modules. Embedded CLI registry расширяется только фактически существующими canonical files и продолжает применять ADR 0026 byte-identical/`E2204` rules.

Prelude остаётся builtin-only, implicit stdlib imports отсутствуют. Native mirror не меняет resolution чужих modules и не является target profile selector. Новые public examples и FM building blocks переходят на canonical source imports только после acceptance соответствующего slice; historical fixtures не переписываются массово.

### Независимые slices

1. **7G.0 — SDD, mirrors и harness.** Принять ADR 0030/0031, подготовить scaffold/tests/benchmark, измерить уже готовые `gain`/`mix`, зафиксировать решение и оставить native baseline.
2. **7G.1 — Typed execution base.** Реализовать `Sig64`/`Bool`, conversions, math/compare/select, `phase`/`phase_step`/`sample_rate`, typed `Sig64` feedback, registers/verifiers/VM budgets и optimizer classification по ADR 0030.
3. **7G.2 — Oscillators и pan.** Добавить source/native modules для sine/phasor/saw/square/triangle/PolyBLEP и equal-power pan; пройти dual acceptance и принять per-algorithm decisions.
4. **7G.3 — Filters.** Добавить source one-pole/RBJ equations с checked multi-state ordering; пройти long/high-Q/nonfinite/resource/performance acceptance.
5. **7G.4 — U64 и random.** Отдельно реализовать U64 literals/operators/feedback и source SplitMix64; exact stream gate предшествует benchmark.
6. **7G.5 — Final inventory.** Для каждого primitive записать `migrated`, `retained native` с numeric/performance причиной либо `deferred`; обновить public examples только для accepted source paths и завершить 7G без обязательного native deletion.

Каждый slice небольшой и independently verified. Следующий algorithm не используется, чтобы скрыть незавершённый предыдущий primitive. U64 не блокирует float migration. Этапы 8A–9C не реализуются попутно.

### Acceptance и canonical decision

Для каждого algorithm сначала фиксируются native observable baseline и independent analytic/fixed oracle, затем source implementation и явный import. Обязательны:

- samples/PCM, state transitions/reset, errors и resource counts;
- analytic vectors плюс fixed-seed native/source differential, где expected не вызывает проверяемую implementation;
- partitions `1/3/64/128/256`, variable blocks, repeated processes, debug stripping и fresh/shared state;
- nonfinite inputs/output/next state, unchanged failed state, первый diagnostic frame/code/SourceId/spans;
- optimized/unoptimized bitwise parity и zero new steady-state allocations;
- release benchmark native/source с `OptimizationLevel::None` и `Baseline` раздельно.

Canonical comparison выполняется между одинаковыми optimization modes: native `None` ↔ source `None`, native `Baseline` ↔ source `Baseline`. Optimizer effect внутри каждой implementation выводится отдельно и не маскирует source/native delta.

Timing harness фиксирует commit/tree, toolchain/profile, OS/CPU, logical graph и nodes/instructions/register/state counts, sample rate `48_000`, timing block `128`, duration/repetitions, allocations и warmup. Используются не менее 3 warmup iterations, 9 measurements и median; VM-only steady-state, compile, Engine creation и offline end-to-end WAV render измеряются раздельно. Benchmark не является flaky CI assertion.

До запуска migration установлены gates:

- exact numeric/state/diagnostic contract по ADR 0030 и существующим formulas; portable tolerance не увеличивается;
- zero new steady-state allocations и отсутствие delay-memory growth;
- checked typed resources остаются в configured VM budget; logical state equations/widths сохраняются;
- не более **5% median regression** для VM-only и offline end-to-end в каждом corresponding optimization mode на representative corpus;
- отсутствие undocumented first-error, reset или repeated-process difference.

Требование 7F «no state/delay/audio-register growth» сохраняется для optimizer on/off одной implementation. Для native/source migration оно уточняется: typed wide/word/predicate registers и число physical feedback slots могут отличаться, но должны быть заранее представлены resource model, проверены budget и опубликованы с deltas. Запрещено скрывать рост за generic «same resources».

Решение после проверок:

- **migrated** — source path принят canonical для новых public examples;
- **retained native** — native остаётся canonical по конкретной numeric/performance причине, source MAY остаться explicit alternative;
- **deferred** — primitives или evidence недостаточны; switch не выполняется.

### Native deletion

ADR 0031 не удаляет ни один production builtin, descriptor, IR/bytecode op или DSP state. После acceptance пользователь может отдельной задачей разрешить deletion конкретного native family. Такая задача обязана:

1. сослаться на accepted measurements и явное пользовательское подтверждение;
2. сохранить independent test-only oracle без вызова удаляемого production algorithm;
3. отдельно решить compatibility unqualified old programs: documented explicit-import breaking change либо новая принятая source-prelude policy;
4. обновить SPEC/changelog/compat fixtures и удалить native mirror либо перевести его на сохранённый test baseline без hidden fallback;
5. повторить полный debug/release/general/static/allocation/benchmark DoD.

Наличие source implementation само по себе не является разрешением на deletion.

## Последствия

- Source stdlib развивается по реальным algorithm families с симметричными A/B imports и воспроизводимыми reports.
- Kernel минимизируется по observable responsibilities, а не по количеству Rust files или строк.
- Native paths сосуществуют до принятия source и могут остаться как target/fallback/oracle по задокументированной причине.
- Resource model становится typed и более подробной; performance gate не используется для оправдания numeric differences.
- Pre-0.1 compatibility не решается неявно. Любое удаление unqualified builtins является отдельным сознательным contract decision.

## Проверка

- Module registry/provider принимает identical native mirror и отклоняет local override/unknown conflict по ADR 0026.
- A/B program вызывает обе implementations с одинаковыми args и не меняет resolution других modules.
- Harness различает implementation и optimizer mode, выводит resource deltas и соблюдает repetitions/median methodology.
- Stage report содержит по каждому algorithm все gates, фактические measurements, decision и remaining limitations.
- До отдельного deletion task отсутствуют diffs удаления native paths, implicit prelude, placeholder success и ignored tests.
