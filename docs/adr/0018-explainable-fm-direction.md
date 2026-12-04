# 0018. Explainable FM как первый продуктовый сценарий универсального Linen Core

- Статус: принят как решение о направлении, не как отчёт о реализации.
- Дата: 2026-12-04.
- Связанные документы: `SPEC.md` 0.9.0, `docs/explainable-fm.md`, ADR 0019 и 0020.

## Контекст

Этапы 0–6 дали Linen source-aware compiler, typed IR/bytecode, block VM, deterministic DSP и offline WAV. При этом roadmap развивал язык преимущественно ради полноты его возможностей и не содержал конкретного product forcing function, который проверял бы архитектуру на законченном пользовательском сценарии.

FM является подходящим первым сценарием: operator topology, ratio, modulation index и envelopes образуют понятную причинную модель, но классические интерфейсы часто показывают только параметры и уже получившийся spectrum. Проверяемый graph, origins, deterministic state и будущие probes позволяют объяснять не только результат, но и его происхождение.

## Варианты

1. **Универсальный DSP-язык без конкретного продукта.** Сохраняет широкую свободу, но не даёт критерия полезности следующих language features и откладывает сквозную проверку архитектуры.
2. **FM-specific язык.** Может упростить первый синтезатор, но связывает Core с FM concepts, ограничивает последующие instruments и стимулирует специальные keywords/runtime paths.
3. **Универсальный Core + Explainable FM.** Сохраняет общий DSP-язык и использует FM как воспроизводимый product scenario, требующий modules, events, voices, PM, probes и explanation metadata.

## Решение

Выбран вариант 3.

Linen остаётся статически типизированным функциональным DSP-языком со статическим графом и проверяемым runtime. Explainable FM становится первым законченным продуктовым сценарием, а не отдельным языком и не причиной встроить FM-specific concepts в compiler kernel.

Первый FM reference path использует явную phase modulation. Core 0.1.0 обязан предоставить языковую, execution, diagnostic и inspection основу для FM-01/FM-02 и RT-01. Графические FM Lab, standalone, MIDI, VST3 и hardware развиваются после Core 0.1.0 поверх общего Core и Engine.

Продуктовая последовательность:

```text
Linen Core 0.1.0 → two-operator Explainable FM Lab → standalone → VST3 → device
```

Продуктовый принцип — **Observe → Explain → Explore**. Аналитические факты, измеренные данные и приближённые модели должны различаться. Macros обязаны раскрываться в исходные parameter mappings.

## Последствия

- PM, events, envelopes, deterministic voices, probes и inspection получают продуктовое обоснование и обязательные acceptance fixtures.
- FM operators/algorithms SHOULD выражаться обычными declarations и `.ln` stdlib, а не новыми FM keywords.
- Core 0.1.0 не содержит GUI; FM Lab становится первым post-0.1 consumer machine-readable inspection contract.
- Offline event и voice semantics проверяются без MIDI. MIDI является более поздним host adapter.
- Explainability не разрешает ослаблять numeric precision, state isolation, block invariance, resource limits или compatibility.
- Spectrum сам по себе не считается объяснением: необходимы graph/routes/origins и различение prediction/measurement/approximation.

### Что это решение не определяет

- Точный PM primitive name/signature и numeric representation.
- Event tie-order, retrigger details и voice-stealing algorithm.
- Serialization formats для inspection, presets, bytecode и device artifacts.
- UI toolkit, macro set/mappings, VST SDK и hardware platform.

Эти решения принимаются соответствующими этапами и detailed ADR.

## Проверка

- Core 0.1 RC содержит FM-01 и FM-02 с independent analytic/reference output, partition/reset/probe/module/optimizer и offline/fake-device checks.
- RT-01 подтверждает minimal execution/host slice без universal realtime claims.
- После Core 0.1.0 two-operator FM Lab позволяет пользователю наблюдать сигнал, объяснять operator routes и исследовать ratio/index/envelopes через A/B.
- Последующие usability checks измеряют, помогает ли интерфейс предсказывать изменения тембра и переходить от Guided controls к исходным parameters.
