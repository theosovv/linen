# 0019. Minimal modules, Kernel и source-first stdlib с acceptance gates

- Статус: принят как решение о направлении, не как отчёт о реализации.
- Дата: 2026-12-04.
- Связанные документы: `SPEC.md` 0.9.0 §5.13–§5.17 и этапы 7A/7C/7F/7G, ADR 0018 и 0020.

## Контекст

Текущие DSP builtins реализованы в Rust и имеют descriptors, origins, verifier rules и resource metadata. Для независимых source libraries и альтернативных algorithms нужна реальная модульная граница. Однако перенос всего DSP в `.ln` ради идеологического минимализма может незаметно понизить `f64` phase до `f32`, изменить reset/error semantics или сделать VM composition слишком дорогой.

Поэтому modules, numeric decisions, optimizer и source migration должны проектироваться как связанная, но поэтапно проверяемая система.

## Варианты

1. **Monolithic builtins.** Сохраняет текущую простоту, но не даёт независимых source libraries, явных alternatives и практической границы stdlib.
2. **Минимальный kernel любой ценой.** Предполагает массовый перенос DSP в `.ln` до numeric/performance analysis и рискует совместимостью и независимым baseline.
3. **Modules + Kernel + source stdlib + явные native/target implementations.** Классифицирует каждый primitive по observable contract и допускает source, native или fused implementation при доказанной эквивалентности.

## Решение

Выбран вариант 3.

Minimal modules входят в Core 0.1.0 до public source stdlib layout. Они обеспечивают multi-file source set, explicit imports/exports, namespaces/aliases, deterministic source-provider boundary, cross-file origins и aggregate budgets. Package manager и registry в 0.1 не входят.

DSP разделяется на:

- Kernel/Core intrinsics с самостоятельным numeric/state/resource contract;
- source stdlib `.ln` для естественно выразимых algorithms;
- native optimized/target implementations для доказанных bottlenecks;
- host/external libraries для WAV, audio, MIDI, FFT/analysis, GUI и других host concerns.

До oscillator/PM migration принимается numeric ADR. Baseline optimizer появляется до массовой source DSP migration. Каждый source migration slice проходит dual native/source implementation, analytic/differential/reset/partition/nonfinite/resource checks и benchmark до canonical switch или native deletion.

Альтернативные algorithms выбираются explicit imports/aliases/profiles. Global monkey-patching и скрытая подмена одинаково названного builtin запрещены.

## Последствия

- Этап 7A создаёт module system без package manager; 7C принимает DSP inventory, stdlib policy и numeric ADR; 7F доказывает полезные optimizer slices; 7G выполняет measured source migration.
- Source-first означает предпочтение читаемой и проверяемой `.ln` реализации там, где она подходит, а не обязательное удаление native DSP.
- Существующие native implementations сохраняются как baseline/oracle/target path, пока отдельное решение не докажет, что они больше не нужны.
- Imports не меняют semantics других modules и не создают состояние сами по себе.
- Numeric representation, resource bounds и performance являются compatibility concerns, а не внутренними деталями реализации.

### Что это решение не определяет

- Concrete module syntax/path rules, prelude и окончательный stdlib layout.
- Phase representation и окончательный список migrated/retained builtins.
- Numeric tolerances и performance thresholds каждого migration/optimizer slice.
- Backend profile syntax и serialization.

Эти решения принимаются detailed ADR соответствующих этапов.

## Проверка

- 7A собирает один source set разными порядками supplied files и получает equivalent artifacts/diagnostics с корректными cross-file origins.
- 7C содержит полный DSP inventory и принятый numeric phase ADR, а также минимальный importable stdlib slice без empty placeholders.
- 7F сравнивает optimized/unoptimized graphs и измеряет пользу каждого transform.
- 7G доказывает native/source parity и performance на каждом migrated algorithm.
- Core reference programs используют реальные explicit stdlib imports; alternatives можно сравнить без изменения вызывающего graph неявно.
