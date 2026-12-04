# Explainable FM — продуктовая концепция Linen

> Статус: продуктовое направление. Если явно не указано иное, описанные интерфейсы и приложения относятся к периоду **после Linen Core 0.1.0** и не являются реализованной функциональностью.
> Нормативные language, numeric, execution, diagnostics и release contracts находятся в [`SPEC.md`](../SPEC.md). Этот документ не задаёт VM instructions, diagnostic codes или FFT normalization.

- Дата: 2026-12-04.
- Direction ADR: [`0018`](adr/0018-explainable-fm-direction.md), [`0019`](adr/0019-modules-kernel-and-source-stdlib.md), [`0020`](adr/0020-executable-engine-and-host-adapters.md).

## 1. Продуктовая идея

**Linen — проверяемый и объяснимый DSP Core. Первый продуктовый сценарий — Explainable FM, в котором пользователь понимает, как operator graph, ratio, modulation index и envelopes формируют тембр.**

Это не «FM-синтезатор ради собственного языка» и не превращение Linen в FM-specific язык. Это объяснимый FM-инструмент поверх универсального проверяемого Core, где source, graph, node state и конкретный sample связаны воспроизводимой причинной цепочкой.

Целевая дифференциация — не Rust, static typing, block VM или spectrum analyzer по отдельности, а последовательность:

> **Observe → Explain → Explore:** наблюдать сигнал, понимать причинные связи и безопасно исследовать параметры с воспроизводимым source-to-sample контрактом.

### Аудитория

- автор проекта как исследователь языка, DSP и sound design;
- разработчики проверяемых DSP toolchains;
- музыканты и sound designers, которые хотят понимать FM, а не только выбирать presets;
- пользователи код-агентов, которым нужны воспроизводимые patches и machine-readable diagnostics.

Первый release не ставит целью конкурировать со зрелыми коммерческими FM-синтезаторами по числу operators, presets или effects.

## 2. Проблема пользователя

В классическом FM-интерфейсе видны числовые параметры, но не всегда видна причинная модель:

- `ratio` меняет расположение spectral partials;
- `modulation index` меняет распределение энергии между ними;
- envelope модулятора меняет тембр во времени, а не просто громкость;
- algorithm меняет topology и смысл остальных параметров;
- feedback и вложенная модуляция усложняют предсказание;
- spectrum показывает уже получившийся результат, но не объясняет следующее изменение.

Результатом часто становится случайное вращение controls вместо осмысленного sound design.

Explainable FM должен отвечать на три вопроса:

1. **Что происходит?** — waveform, spectrum, spectrogram, envelopes, levels, voice state.
2. **Почему это происходит?** — operator graph, modulation routes, sideband map, probe values, source origins, активные envelopes.
3. **Что изменится при изменении параметра?** — parameter sweep, A/B, локальное предсказание для простой operator pair и раскрываемые macro mappings.

Linen Core 0.1.0 создаёт языковую, execution и diagnostic основу для этих ответов, но не содержит сам GUI.

## 3. Три режима

### Observe

- waveform;
- spectrum и spectrogram;
- envelopes на общей time axis;
- peak/RMS;
- положение внутри ноты и voice state.

### Explain

- подсветка carrier/modulator roles по topology;
- sideband map `fc ± k × fm` для простой stationary pair;
- связь ratio с гармоничностью partials;
- связь modulation index с распределением энергии, а не определение index как простой «громкости модулятора»;
- probe values и source origin выбранного operator;
- явная маркировка приближений для feedback, сложных graphs и time-varying modulation.

### Explore

- несколько spectra для диапазона значения параметра;
- A/B render;
- freeze/scrub времени;
- изолированная operator pair без изменения сохранённого patch;
- reversible macros с раскрытием mappings.

## 4. Первый FM Lab

Первый срез намеренно мал:

- один голос;
- два operators;
- один modulator → один carrier;
- ratio, index, operator levels;
- gate и две envelopes;
- deterministic offline render;
- graph + probes + waveform + spectrum/spectrogram;
- time cursor по ноте;
- A/B изменения параметра;
- sideband map для простой stationary pair.

Не начинать с шести operators, DX7 import, полифонического UI или hardware controls. Четыре operators рассматриваются только после доказательства пользы двухоператорной модели.

### Ограничения предсказаний

Sideband prediction объясняет простую stationary пару только в рамках своей математической модели. Его нельзя выдавать за полное предсказание для:

- нескольких вложенных modulators;
- feedback;
- time-varying envelopes;
- nonlinear processing;
- aliasing и дискретизации;
- произвольного algorithm.

UI обязан различать:

- **аналитически известно** — следует из точной математической модели;
- **измерено из render** — получено из samples/analysis;
- **приближённая модель** — полезное, но ограниченное объяснение.

## 5. Guided macros

Guided controls не должны скрывать причинность. Каждый macro раскрывается в обычные parameters, например:

```text
Brightness
  ├─ operator_2.modulation_index: 2.4 → 4.1
  ├─ operator_2.envelope_peak:    0.6 → 0.8
  └─ operator_4.feedback:         0.0 → 0.1
```

Пример иллюстративен и не фиксирует macro set, наличие четырёх operators в первом Lab или конкретные mappings. Непрозрачный macro, который нельзя разложить в исходные parameters и обратимо исследовать, противоречит продуктовой цели.

## 6. Границы Core и продукта

```text
Linen Core
  source/modules/types/IR/bytecode
  Kernel + source stdlib
  ExecutableProgram + Engine
  events/voices/PM/probes/inspection
              │
              ▼
Instrument/FM layer
  operators/algorithms/parameters
  routes и explanation metadata
              │
              ▼
Host analysis и FM Lab UI
  waveform/spectrum/sideband map/A/B/macros
```

Core предоставляет факты: source origins, graph routes, probe descriptors/values, voice/sample identity, parameter links и resources/capabilities. Core не обязан знать про «Brightness», «Metalness», colors, window layout или конкретный sideband UI.

UI и explanation engine не определяют DSP semantics. Probes и visual inspection не должны менять основной звук. WAV, audio device, MIDI, VST3 и hardware I/O принадлежат host adapters; VST3 не реализуется через независимый audio device в plugin callback.

## 7. Путь после Core 0.1.0

1. **FM Lab:** одноголосный offline two-operator инструмент и Observe/Explain/Explore.
2. **Standalone:** полноценный realtime profile, live controls, MIDI adapter к уже существующей event model, presets и desktop UX поверх того же Engine.
3. **VST3:** отдельный host adapter с общими execution, events, parameters и patch semantics.
4. **Hardware prototype:** development board + codec + display + encoders + MIDI; измерения memory/CPU/voice count/numeric precision/control latency до выбора target и custom PCB.

Hot reload, LSP, SIMD, AOT и JIT не являются prerequisites этой последовательности. AOT и VM сравниваются для device profile отдельно; JIT не считается обязательным или желательным по умолчанию.

## 8. Критерии продуктовой ценности

Направление подтверждается не наличием GUI самим по себе, а тем, что пользователь может:

- предсказать направление изменения тембра при изменении ratio/index;
- объяснить роль modulator envelope;
- быстрее собрать простой bell/pluck/bass, чем случайным перебором;
- перейти от Guided control к исходным parameters без потери понимания;
- отличить аналитическое объяснение от измерения и приближения.

Это будущие usability checks, а не уже достигнутые результаты. До их проведения README и release materials не должны заявлять доказанное преимущество понимания или скорости sound design.
