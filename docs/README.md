# Документация Linen

## Основные документы

- [Спецификация](../SPEC.md) — единственный источник правды для языка, внешних контрактов, текущего implementation status и roadmap до Core 0.1.0.
- [Фирменный стиль и brand assets](branding.md) — логотипы, цвета, tokens, полный каталог файлов и настройка GitHub.
- [Explainable FM](explainable-fm.md) — продуктовая концепция, Observe/Explain/Explore, FM Lab и post-0.1 product tracks.
- [Правила работы ИИ-агентов](../AGENTS.md) — полномочия, ограничения и проверки.
- [Процесс разработки и текущее состояние](development/README.md).
- [Execution backends](execution.md) — reference VM, supported Cranelift adapter, defaults и target limitations.
- [Завершённый corrective 7G.6](development/stages/stage-07g6-native-deletion-explicit-import.md) — source-only Kernel, explicit-import break, independent native oracles и clean pre-8A acceptance.

## Решения и планирование

- [Архитектурные решения](adr/README.md), включая direction ADR 0018–0020 и detailed ADR 0021–0040.
- [ADR 0040 — Retire the bytecode VM before 0.1 RC](adr/0040-retire-bytecode-vm-before-0-1-rc.md) — обязательный compiled-only pre-RC cleanup после 8A–9C и его release gates.
- [Подготовка к экосистеме](<linen — подготовка к экосистеме.md>) — source libraries, instruments, presets, packages, capabilities/resources и device artifacts; не заменяет спецификацию или FM product document.
- [Завершённый corrective stage 6H](development/stages/stage-06h-reliability-and-release-foundations.md) — reliability/release foundations с фактической приёмкой и измерениями.
- [Завершённый этап 7B](development/stages/stage-07b-structured-graph-construction.md) — nominal records/variants и graph-construction `match`.
- [Завершённый этап 7C](development/stages/stage-07c-kernel-numeric-stdlib.md) и [DSP inventory](development/dsp-inventory.md) — numeric/Kernel/stdlib decisions и реальный `mixing` slice.
- [Завершённый corrective 7C.1](development/stages/stage-07c1-canonical-stdlib-provider.md) — root-relative stdlib и embedded canonical CLI provider.
- [Завершённый этап 7D](development/stages/stage-07d-executable-engine-offline-host.md) — opaque executable, preallocated Engine и offline `render`, включая post-review count erratum.
- [Post-review pre-7E corrective](development/stages/stage-pre-7e-corrective.md) — partially-known nested match, provider/budget ordering и фактическая текущая приёмка.
- [Pre-7E backend/ownership spike](development/tasks/pre-7e-backend-ownership-spike.md) — отдельная подготовительная задача и go/no-go перед production 7E.
- [Backlog](development/backlog.md) — отложенные улучшения вне уже назначенных этапов.

Завершённые stage documents и принятые ADR являются историческими записями. Они не переписываются под новое видение задним числом; актуальный статус находится в `SPEC.md` и development README.
