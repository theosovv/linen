# 0025. Kernel inventory, initial source stdlib и builtin shadowing

- Статус: принят для 7C; physical stdlib location и path/provider правила заменены ADR 0026.
- Дата: 2026-12-11.
- Связанные документы: `SPEC.md` 0.13.0 §4.5, §4.14, §5.13–§5.16 и §9 (7C/7G); ADR 0007, 0009, 0013, 0019 и 0024.

## Контекст

После 7A/7B язык способен компилировать независимые source libraries и structured static graphs, но граница Kernel/stdlib ещё не классифицирована по primitive. Для первого source slice нужны реальные функции, явный import и независимый native baseline.

Текущая sema запрещает любую пользовательскую function с именем builtin через `E2000`, а unqualified call сначала разрешает builtin. Это мешает stdlib экспортировать естественные `gain`/`mix`, даже когда обращение идёт через обязательный namespace alias. При этом 7C не разрешает удаление native paths: migration и возможное deletion относятся к 7G после dual acceptance.

## Варианты

1. **Monolithic builtins без stdlib.** Не проверяет source-library path и противоречит Core 0.1 direction.
2. **Минимальный Kernel любой ценой.** Требует преждевременного oscillator/noise/filter migration и рискует numeric/state compatibility.
3. **Kernel + source stdlib + measured native/target alternatives.** Сохраняет независимые baselines и разрешает migration по observable contracts.
4. **Временные stdlib names вроде `scale`/`mix_linear`.** Не требуют sema-изменения, но закрепляют второй vocabulary и поздний rename публичного source API.
5. **Builtin-shadowing после declaration.** Позволяет `mixing.gain`/`mixing.mix`, сохраняет builtins как prelude и делает resolution зависимым только от исходного порядка текущего module.
6. **Удалить `gain`/`mix` builtins в 7C.** Лишает ранний slice native baseline и нарушает последовательность dual migration 7G.

## Решение

Выбраны варианты 3 и 5. Вариант 6 отклонён. Полный per-primitive inventory и acceptance fields находятся в `docs/development/dsp-inventory.md` и являются частью решения 7C.

### Границы слоёв

- **Kernel/intrinsics:** numeric conversions и arithmetic, signal/static topology, phase/state ownership, explicit feedback, bounded delay, stereo/output layout, а также primitives events/voices/probes, когда их контракты реализованы.
- **Source stdlib:** чистые routing/mixing algorithms и последующие algorithms, полностью выраженные через public language semantics и прошедшие acceptance.
- **Native optimized/target:** fused либо vectorized implementation доказанного bottleneck с canonical reference и явным profile.
- **Host/external:** WAV, devices, MIDI, VST3, FFT/windowing/analysis, GUI, storage и GPIO. Они не становятся `.ln` DSP ради dogfooding.

`gain` и `mix` получают source implementations уже в 7C, а их builtins остаются доступными native baseline/graph-construction sugar. Это dual implementation, не canonical switch или deletion.

### Initial stdlib layout

```text
stdlib/
└── mixing.ln
```

```linen
export let gain = (input: Sig, amount: Sig): Sig => input * amount;

export let mix = (a: Sig, b: Sig, balance: Sig): Sig =>
  a * (1 - balance) + b * balance;
```

Public import использует обычный module mechanism:

```linen
use "stdlib/mixing.ln" as mixing;

let out = mixing.gain(sine(440), 0.1);
render 1ms;
```

- `stdlib/` находится в logical source-set root; in-memory provider и CLI filesystem provider загружают его так же, как пользовательские modules.
- Compiler не получает special stdlib resolver, automatic filesystem fallback или implicit import. Текущий CLI должен видеть `stdlib/mixing.ln` внутри parent root entry file.
- Prelude остаётся builtin-only. Ни `gain`, ни другой stdlib symbol не добавляется в него автоматически.
- Stdlib версионируется вместе с Core в одном repository/release. Отдельной package version, manifest, lockfile, stable binary ABI и registry нет. Public source names/signatures и render changes проходят SPEC/changelog и compatibility review.

### Builtin shadowing и resolution

Builtin descriptors образуют prelude, а не запрещённые пользовательские identifiers.

1. Function declaration с именем builtin больше не получает `E2000` только из-за этого имени.
2. Declaration проверяется до добавления function в scope. Поэтому ранние calls и тело самой function видят прежний builtin; self-recursion этим не разрешается.
3. После успешного declaration unqualified name разрешается к пользовательской function, затем ко builtin как fallback. Пользовательские duplicate value/function/type/constructor/alias names по-прежнему получают `E2000`.
4. Qualified `alias.member` разрешается только через exports импортированного module и не ищет builtin. Import order не меняет resolution других modules.
5. Value binding с именем builtin сохраняет прежние правила. Builtin type `Stereo` и остальные type/visibility rules не меняются.

Это расширяет ранее invalid programs и не меняет resolution программ, не объявляющих function с builtin name. Старые native calls остаются в compatibility corpus.

### Alternatives и backend profiles

- Algorithm alternatives выбираются разными explicit paths/aliases, например `naive.saw` против `polyblep.saw`, когда такие реальные modules существуют. Одинаковый local alias не меняет чужой graph.
- Global monkey-patching, implicit replacement builtin по import order и скрытая смена algorithm через environment запрещены.
- Текущий numeric/backend profile — `core-portable` из ADR 0024, без публичного selector. Future optimized implementation выбирается явной compile-time configuration и обязана попасть в `ExecutableProgram`/verification metadata, когда соответствующий API реализован.
- Canonical source/native reference и target optimized path сравниваются на одних inputs/config/partitions. Profile не отменяет errors/reset/resource contract.

### Migration acceptance

Каждый candidate в inventory получает native baseline, independent oracle, exactness/tolerance, state/reset/error и performance method. Общий порядок:

```text
native baseline → explicit .ln implementation
→ analytic + native/source differential + reset/partition/nonfinite/resource checks
→ measured VM-only/render-only acceptance
→ separate canonical-switch decision in 7G
→ optional native deletion by a separate task
```

Для initial `gain`/`mix` source lowering обязан давать ту же последовательность primitive `NodeOp` и тот же register/state resource footprint, что native sugar. Samples, PCM и первый runtime diagnostic сохраняются; source origins указывают на фактические stdlib declarations/calls. Дополнительные roots от обычных user-call argument boundaries допустимы и не добавляют nodes/state.

Performance claims требуют fixed commit/toolchain/profile/OS/CPU, graph/sample rate/block sizes/duration, repetitions/median и раздельных compile/create/VM/render measurements. Structural identity initial slice не используется как универсальный benchmark результат для будущих implementations.

### Primitives для последующих этапов

- **8A gate/ADSR:** sample-accurate gate/event input, explicit envelope segment/time state, finite parameter validation, deterministic interruption/retrigger и per-voice reset. Source ADSR допустим только поверх public primitives с runtime comparisons/select и state semantics; hidden host callbacks или посемпловые graph rebuilds запрещены.
- **8C events:** typed offline event sequence, checked sample positions, explicit simultaneous-event order и bounded/preallocated input buffers. MIDI не определяет модель.
- **8D voices:** initialization-time capacity, fresh independent state, deterministic allocate/release/steal, stable execution-local voice identity и whole-pool reset. Voice storage не растёт от played-note count.
- **9A probes:** pass-through identity, explicit stable name, typed/channel/voice metadata и diagnostic-only preallocated capture. Probe order/count/off/on не меняют main output или первый runtime error.

Это layer/responsibility decisions, не новые names/signatures или placeholder APIs. Точные контракты принимаются соответствующими этапами.

## Последствия

- Появляется реальный importable stdlib с двумя чистыми algorithms и сохранёнными native baselines.
- Ранее запрещённые same-name function declarations становятся валидными; все прежние валидные programs сохраняют behavior.
- Oscillators, PolyBLEP, filters, noise, delay и feedback не удаляются и не переносятся в 7C.
- Public stdlib начинается с одного файла; новые modules появляются только с реальной functionality.
- 7F предшествует массовой migration; 7G отдельно решает canonical switch и сохранение native paths.

## Проверка

- Inventory review сопоставляет каждый `BuiltinDescriptor`, `NodeOp` и feedback/core representation с записью и текущим usage.
- `mixing.gain`/`mixing.mix` проходят independent analytic samples, native/source exact comparison, NodeOp/resource equivalence, partitions, variable blocks, reset, nonfinite first-error, supplied-source permutations и real CLI check/run.
- Shadowing tests проверяют builtin use до/внутри declaration, user resolution после declaration, qualified source calls, сохранение duplicate diagnostics и все существующие builtins.
- Stdlib render/reset проходят thread-isolated zero-allocation scenario; compatibility, differential, properties, debug/release, static/doctest/rustdoc наборы остаются зелёными.
