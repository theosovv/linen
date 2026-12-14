# 0034. Source-only DSP и explicit-import breaking change

- Статус: принят и реализован в 7G.6 по `SPEC.md` 0.24.0; clean pre-8A acceptance завершён 2026-12-14 на `e0db04e39a14e97180014dd1177306ac9fd69f8a`. Performance-часть и universal 5% gate заменены ADR 0037, последовательность pre-8A gates — `SPEC.md` 0.20.0. Остальные source-only/explicit-import/oracle решения сохранены.
- Дата: 2026-12-12.
- Связанные документы: исходные `SPEC.md` 0.19.0, ADR 0019, 0024–0026, 0031–0033; актуализация — `SPEC.md` 0.20.0, ADR 0035 и 0037.

## Контекст

Пользователь выбрал source-only DSP и сознательный breaking change вместо source prelude. Цель — вынести algorithms в stdlib и независимые libraries, оставив Kernel только общими execution/numeric/state primitives. Удаление должно произойти после исправления production overhead ADR 0032 и RBJ state support ADR 0033.

## Варианты

1. Фиксированный source prelude. Сохраняет старые unqualified calls, но меняет explicit import policy. Пользователь отклонил.
2. Оставить native aliases как compiler redirects. Скрывает algorithm substitution. Отклонено.
3. Удалить algorithm-specific builtins и перейти на явные stdlib imports с documented breaking change. Выбрано.

## Решение

### Удаляемые algorithm paths

После acceptance удаляются native `sine`, `phasor`, naive `saw`/`square`/`triangle`, `gain`, `mix`, `pan`, `noise`, `saw_polyblep`, `square_polyblep`, `one_pole_lowpass` и `biquad_lowpass`: descriptors, lowering ops, bytecode instructions, VM states и production DSP implementations. Public native mirrors также удаляются.

В Kernel остаются arithmetic/conversions/math, compare/select/lazy select, `phase`/`phase_step`/`sample_rate`, bounded `delay`, scalar/record `feedback`, `stereo`/output, verifiers и execution/resource mechanics. По возможности phase recurrence переносится через общие primitives, но общая phase primitive допустима как necessary Kernel state и не является algorithm-specific waveform.

Новые unqualified calls удалённых names возвращают обычный `E2102` на callee. Прежние `E2000` builtin-shadowing расширения для удалённых names больше не имеют специального смысла; пользовательские functions с этими именами разрешаются по обычным правилам и не заменяют stdlib definitions в других modules.

### Compatibility и oracles

- Breaking change записан в `SPEC.md` и `CHANGELOG.md`: старые unqualified DSP programs больше не компилируются; требуется явный import canonical source modules.
- Compatibility fixtures переводятся на canonical imports с пересчётом expected `SourceId`/primary byte spans. Отдельные negative fixtures фиксируют `E2102` для удалённых unqualified names.
- Independent native algorithms сохраняются/расширяются только в `test-support/reference` без вызова production code. Они используются для analytic/native differential и не остаются public fallback.
- `ExecutableProgram`, Engine, CLI arguments, WAV/PCM, offline/realtime execution и ADR 0026 provider конфликт rules сохраняются.
- Полная migration debug/release/general/static/doctest/rustdoc и release benchmark выполняется до deletion. После deletion повторяется вся приёмка.

### Historical performance gate до ADR 0037

Следующие два абзаца фиксируют исходную формулировку, заменённую ADR 0037; актуальные absolute/same-source gates и фактический результат находятся в 7G.6 report.

ADR 0031 5% median VM-only/end-to-end budget сохраняется для canonical source против сохранённого independent baseline в corresponding optimizer modes. `None` используется как execution oracle, `Baseline` — canonical optimized execution. Structural identity для `gain`/`mix` учитывается отдельно от timing noise.

Если gate не достигнут после ADR 0032, deletion останавливается перед изменением public source compatibility и сообщается пользователю. Разрешения на преждевременное deletion это решение не даёт.

## Последствия

- Oscillator/routing/filter/random algorithms развиваются в stdlib и сторонних source libraries без расширения compiler Kernel.
- Старый unqualified source код требует миграции; implicit source prelude не создаётся.
- Kernel остаётся общим и подходящим для будущих source algorithms, включая record state и lazy pure regions.
- Удаление native не отменяет необходимость независимого numeric/performance oracle и воспроизводимых reports.

## Проверка

- Все canonical examples компилируются через explicit imports; удалённые unqualified names получают exact `E2102`.
- Все algorithms проходят analytic/differential/reset/partition/nonfinite/resource/optimizer/performance acceptance против independent test-only baseline.
- Production `todo!`, algorithm-specific native paths и public native mirrors отсутствуют.
- Debug/release aggregate, static/doctest/rustdoc/diff checks и clean commit-bound benchmarks зафиксированы в [corrective 7G.6 report](../development/stages/stage-07g6-native-deletion-explicit-import.md).
