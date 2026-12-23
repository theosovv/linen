# 0058. 8C review hardening: verifier invariants, ресурсная целостность и policy budget contracts

- Статус: принят для corrective hardening внутри незакрытого 8C.8; implementation и acceptance выполняются на фиксированном implementation commit.
- Дата: 2026-12-22.
- Связанные документы: `SPEC.md` 0.39.0 §4.11, §5.8, §6.2, §9 (8C.8), §10; ADR 0047–0056; task `docs/development/tasks/stage-08c8-integrated-hardening.md`.

## Контекст

Read-only ревью ветки 8C после коммитов 8C.1–8C.7 и первых коммитов 8C.8 подтвердило функциональную зелень существующего корпуса, но нашло дефекты, не покрытые тестами:

1. `EventError.operation` получал bytecode instruction index на VM, но kernel `OperationId.index()` на safe interpreter и Cranelift; `map_runtime_error` не переводил его через `source_instructions`. В результате `runtime_error_diagnostic`/`render_offline` подставляли чужой `origin.primary` (например, `0.0` initial или соседний лямбда-блок вместо упавшего `emit`/`schedule`), а `format!("{error:?}")` в label делал `Diagnostic` разным между backend-ами.
2. `bytecode::verify` и `kernel::verify` принимали `EventRead` вне цикла, с `control` чужого цикла или с произвольным `index` регистром/значением; `EventState::loop_read` индексировал snapshot без bounds check и паниковал при `index` за пределами буфера либо молча читал слот вне длины snapshot.
3. Sema проверяла `batch_live_bytes`/`scheduler_live_bytes` (1×), а `ir/lower.rs` умножал их на 2 и суммировал через `.expect(...)`. Легальные hex `U64` capacities в узком окне переполнения вызывали panic внутри `compile` вместо `E2308`.
4. `event_memory_bytes` являлось публичным непроверяемым полем `Graph`/`Bytecode`/`FrameKernelIr`; `Vm` и `KernelState` проверяли бюджет по этому полю и не пересчитывали его из дескрипторов. Запись `0` обходила `max_event_memory_bytes = 0`.
5. Вывод `(T) => U` передавал неразрешённый `Parameter(U)` как expected result лямбды до `unify_types` и падал с `E2100` на каноническом примере ADR 0054 `apply(0.4, (input) => input * 2)`. `inline_body_is_read_only` возвращал `false` для любого `InlineFunctionCall`, отклоняя чистые подставленные лямбды с `E2310`.
6. Loop-frame bytes включали только header 16 (+ snapshot), пропуская accumulator и reducer locals из `SPEC.md`/ADR 0048 и независимого `layout.rs`.
7. Независимый `model.rs` не применял CurrentOverflow к Late/OutOfOrder Clamp и мог получить `queue.current.len() > capacity`; production `EventState` применял capacity после clamp. Differential-тесты host path этот случай не сравнивали (единственный differential host тест генерировал только `at == current_sample` и `CurrentOverflow Drop`, scheduler differential использовал пустой host input). Для `Late Clamp → CurrentOverflow Drop` host записывал только итоговый Drop counter, а source `schedule` — оба counter.
8. `automation.apply` тратила `2N + 1` `store_set` мутаций бюджета на каждом idle-кадре (Store-курсор индекса + безусловный writeback всех N entries), а `latch_mono` — одну `store_set` на каждом кадре, включая пустой batch.
9. На прямых путях `Vm`/`FrameKernel` невалидный `EventConfig` валидировался после рабочих allocations; `EventState` использовал разреженные `resize` по недоверенным `QueueId`/`control` и infallible allocations для больших capacities/trace. IR `read_only_region` не включал `PhaseWithReset`; bytecode verifier не проверял точное биективное покрытие `event_loops`/`emit_payloads`/`result call` инструкций. `RealtimeCallback` не экспонировал `event_trace`/`event_report`.

## Решения пользователя (2026-12-22)

Пользователь подтвердил:

- capacity проверяется после Late/OutOfOrder clamp для всех current-bound host inputs (`classification.at == current_sample`, не dropped); итоговый `current` никогда не превышает capacity `N`;
- при `Clamp` затем `CurrentOverflow Drop` в `EventReport` записываются обе применённые политики (Clamp counter применённого clamp и Drop counter итогового drop); Reject counters не меняет; откат кадра восстанавливает report checkpoint;
- полный corrective allowlist на перечисленные `src/**`, `stdlib/{automation,notes}.ln`, adapter source/tests/bench, `tests/**`, `fixtures/**`, `test-support/**`, `benches/**` и normative/current-state документы, с явным перекрытием дефолта `SPEC.md` §8.1 для ядра/type checker/IR;
- локальные коммиты в `stage-8C` (implementation commit для commit-bound benchmark, затем doc-only acceptance commit), без push/PR; SPEC 0.39.0 и ADR 0058; закрытие 8C только после фактического прохождения всех DoD.

## Решение

### Event origin и `EventError.operation`

`EventError.operation` для source operation всегда содержит source instruction index, принимаемый `Bytecode::origin` (`0..instructions.len()` для top-level и `instructions.len() + control_origin_index` для вложенных control instructions), одинаковый на всех backends. VM уже передаёт этот индекс; `kernel::execute::map_runtime_error` переводит `Some(op)` из kernel `OperationId` через `ir.source_instructions` для `KernelRuntimeError::Event` (включая `E4011` от `store_set`), сохраняя `None` для внешних/due операций.

`map_vm_runtime_error` строит source `Diagnostic` только для source operations (`operation = Some`, не `E4013`) с primary `origin.primary`, secondary `inlined_from`, `sample_index` и детерминированным человекочитаемым label без `Debug` dump и без числового instruction/operation index. `EventError` получает `pub(crate)` helper для пересборки с пересчитанным `operation` без смены публичной структуры.

### `EventRead` и loop index верификация

Verifiers `Bytecode` и `FrameKernelIr` ведут стек активных event loops `(control, index, stream)` и стек word registers активных loop indices (`Bytecode`). `EventRead` принимается только если существует активный enclosing event loop с тем же `control`, регистр/`ValueId` `index` в точности равен `index` этого цикла, а `leaf` существует в `leaf_types` дескриптора и совпадает по типу с `dst`. Это разрешает capture внешнего loop snapshot во вложенном цикле, но запрещает произвольный индекс и чужой loop.

В `Bytecode` ни одна инструкция внутри тела `BoundedLoop` (включая вложенные регионы, кроме вложенного цикла со своим отдельным `index` регистром, который сам не может совпадать с внешним активным `index`) не может перезаписывать `index` WordRegister активного цикла. В `FrameKernelIr` `ValueId` SSA и не перезаписывается. `verify_events` дополнительно проверяет, что каждый `EventLoopDescriptor` соответствует своему `BoundedLoop { event: Some }` (bijection по `control`, совпадение `stream`/`capacity`/`leaves_per_event`/`leaf_types`) и что `event_loops.len()` равно числу таких `BoundedLoop`. `bytecode::verify` и `kernel::verify` проверяют равенство `emit_payloads.len()` числу result-call инструкций (`Emit`/`Schedule`/`Reschedule`/`Find`), что вместе с unique `call` делает `call` точной перестановкой `0..emit_payloads.len()`.

`EventState::loop_read` остаётся с прежней публичной сигнатурой; на верифицированной программе `index < loop_len` и `leaf < leaves_per_event` доказаны инвариантами выше, а произведение индекса bounded размером preallocated буфера.

`Emit` direction намеренно остаётся runtime-проверкой `EventState`/`EventError::Direction` (`E2309`): мономорфизированный generic `emit(stream: Events<T, N>, ...)` с `Input` потоком обязан компилироваться и давать source runtime diagnostic с exact `origin.primary` и `inlined_from` (существующий контракт 8C.4 и `tests/current_events.rs`). Verifiers дополнительно сверяют `EventLoopDescriptor` с `stream.capacity`/`leaves_per_event`/`leaf_types` в `verify_events` (безопасно и для synthetic control subtrees).

IR `read_only_region` дополнительно отвергает `NodeOp::PhaseWithReset`, как уже делают bytecode и kernel verifiers.

### Проверяемый `event_memory_bytes` и loop frame formula

Чтобы логический бюджет вычислялся одинаково из любого `Bytecode`/`FrameKernelIr` без доверия отдельным `usize` полям и без потери nominal scalar ABI, бюджетные слоты определяются canonical flattened layout-ом:

- `leaf_layout` по `EventScalarType`/`StoreValueType`/`ValueType`/`ScalarType` использует `Bool = (1,1)`, `Sig` = `(4,4)`, `U64`/`Sig64` = `(8,8)`; `GroupOperand::Scalar` = `(8,8)`;
- `size_Event` потока — `record_layout([U64; 3] ++ payload_leaves).size` (включает `id`, `at`, `sequence` и aligned flattened payload slots; размер кратен 8). Для scalar payload (`Sig`, `Bool`, `U64`, `Sig64`, пустой payload) он равен прежнему `size(Event<T>)` (`32` для `Sig`/`Bool`/`Sig64`/`U64` и `24` для пустого payload);
- `element_budget_size` Store/Seq — `record_layout` logical layouts `leaf_types`. Для одного scalar элемента равен `size(T)`;
- `batch_budget = 24 + N * size_Event`, `scheduler_budget = 32 + 2 * N * size_Event`; Store вклад `3 * N * element_budget_size` (2 live + 1 journal), Seq вклад `N * element_budget_size`;
- loop `frame_bytes`:
  ```text
  snapshot_bytes    = N_stream * size_Event_stream   для event loop, 0 для Seq loop
  acc_layout        = record_layout(accumulator leaf layouts), либо Layout(0, 1) при пустом accumulator
  with_snapshot     = 16 + snapshot_bytes
  with_accumulator  = align_up(with_snapshot, acc_layout.align) + acc_layout.size
  frame_bytes       = align_up(with_accumulator, 8) + sum(logical size(next slot))
  ```
  Здесь `sum(logical size(next slot))` — логический byte total loop `next` result slots (reducer locals терминала итерации), совпадающий с параметром `reducer_locals` независимой формулы `layout.rs::event_loop_bytes` при `accumulator = acc_layout`. Materialized Seq storage уже учтён глобально в `sequences` вкладе. `control_bytes` — максимум по путям вложенности суммы `frame_bytes` активных frames (`max` между sibling loops и match arms);
- полный `event_memory_bytes` = сумма по `events` (`2 * batch_budget` + `2 * 16` watermark для Input; для Scheduler `2 * scheduler_budget`), сумма Store/Seq вкладов, `40 * emit_payloads.len()`, `control_bytes` и, при непустом `events`, `2 * 16 + 2 * report_bytes(4 * events.len()) + 2 * 40` (иначе 0).

`ir/lower` вычисляет этот итог checked и сохраняет первый `SourceSpan` переполнения (`Option<SourceSpan>` в private `Lowering`); публичные `lower`/`lower_modules` не паникуют (saturating итог при переполнении), а compile pipeline вызывает `pub(crate)` checked lowering и возвращает `E2308` с primary span соответствующего capacity/loop call до allocations. `bytecode::verify` и `kernel::verify` пересчитывают итог из своих descriptors/blocks и требуют точного равенства с `event_memory_bytes`. `Vm` и `KernelMemoryRequirements` проверяют бюджеты по пересчитанному checked значению (не по переданному полю). Нулевое `max_event_memory_bytes` на event-программе отклоняется `E4013` независимо от содержимого поля.

`validate_event_config` делается без heap allocations (проверка duplicate policies через префиксные срезы). `Vm` и `KernelState` вызывают её до рабочих allocations. В `EventState` удалены разреженные `queue_slots`/`loop_slots` по произвольным числовым ID в пользу отсортированных по ключу компактных `Vec` с binary search (память `O(descriptors.len())`, поддерживаются любые уникальные `QueueId`/`control`); буферы потоков/петель/trace выделяются через `try_reserve_exact` с checked размерами и отклоняют невозможные capacities как `EventConfigError::SizeOverflow` вместо panic/OOM abort.

### `(T) => U` inference и read-only substitution

В generic call inference для аргумента `InlineFunction` с не до конца связанными типами параметров лямбда откладывается после остальных не-отложенных аргументов в исходном относительном порядке, чтобы конкретные аргументы сначала связали `T`. Порядок runtime вычисления аргументов остаётся строго left-to-right (типы и lowering сохраняют исходный порядок `typed_arguments` по индексам). Лямбда с несвязанными типами параметров (`apply(0.4, ...)` или `apply2((input) => ..., 0.4)`) проверяется во втором проходе после всех не-отложенных аргументов, когда `T` уже связан.

Для проверки лямбды `expected_body` передаётся как `Some(result)` только если result type полностью инстанцирован; при неразрешённом `Parameter(U)` передаётся `None`, чтобы тело само вывело тип результата, после чего `unify_types` связывает `U` из фактического `InlineFunction` типа лямбды. Тип `TypedExpr` лямбды интернируется с её фактическими parameter types и выведенным result type. Окончательная проверка всех generic parameters по `type_arguments` сохраняется (`E2100` при недоопределении).

Для проверки лямбды `expected_body` передаётся как `Some(result)` только если result type полностью инстанцирован; при неразрешённом `Parameter(U)` передаётся `None`, чтобы тело само вывело тип результата, после чего `unify_types` связывает `U` из фактического `InlineFunction` типа лямбды. Тип `TypedExpr` лямбды интернируется с её фактическими parameter types и выведенным result type. Окончательная проверка всех generic parameters по `type_arguments` сохраняется (`E2100` при недоопределении).

`ExpansionEvaluator` получает private окружение `inline_lambdas: HashMap<BindingId, TypedInlineReducer>` для параметров функций, которым передан аргумент `TypedExprKind::InlineFunction` (с save/restore вместе с `values`). `InlineFunctionCall` при известной лямбде в этом окружении вычисляет фактические аргументы, временно привязывает `values` к `BindingId` параметров лямбды, вычисляет `lambda.body` и восстанавливает `values` (арность несовпадения невозможна после type checking и дополнительно защищена `E2100` diagnostic без panic). Поэтому comptime `Float` вызов `apply(0.4, (input) => input * 2)` раскрывается в `Scalar(Float(Some(0.8)))` и проходит обязательную comptime-проверку `Float` binding, а не записывает `Scalar(Runtime)` в `constants`.

Прежний `inline_body_is_read_only` заменён структурой `ReadOnlyCheck` с полями `functions`, `lambdas: BTreeMap<BindingId, TypedInlineReducer>`, `visiting_functions: BTreeSet<FunctionId>` и `visiting_lambdas: BTreeSet<BindingId>` (`BindingId` уникальны на каждый `define`, поэтому коллизий shadowing нет). `FunctionCall`/`GenericFunctionCall` сначала проверяют `arguments`, затем проверяют тело функции с подстановкой прямых `InlineFunction` аргументов в `lambdas` по позиционным `param.id` и `visiting_functions` cycle guard. `InlineFunctionCall` проверяет свои call arguments и тело найденной в `lambdas` лямбды с `visiting_lambdas` guard; `InlineFunctionCall` с неизвестным телом (например, лямбда передана через идентификатор) остаётся консервативно `false` (`E2310`). Остальные варианты зеркалят прежний набор read-only правил; caller передаёт primary span всего `fold` и прежний `E2310` код/сообщение.

### Host policies, watermarks и report

Host input в исходном input order:

1. Queue direction и payload scalar types/length проверяются до мутаций (`Direction`/`Payload` typed error).
2. Определяется первичная причина: `Late` (`input.at < current_sample`) иначе `OutOfOrder` (`input.at < watermark`), иначе `Accepted`. Применяется соответствующая policy (`Reject` — host pre-dispatch typed error без Engine mutation/report counters/poison; `Clamp` — новый factual `at` (`current_sample` для Late, `input.at` для OutOfOrder); `Drop` — итоговый `Dropped`).
3. Для каждого не-dropped input с factual `classification.at == current_sample` в исходном input order проверяется current capacity по числу уже принятых current-bound inputs этого dispatch. При достижении `capacity` применяется `CurrentOverflow` policy: `Reject` — host pre-dispatch `E4009` typed error с `input.at` и `capacity`, полный staging rollback, без Engine mutation/report/poison; `Drop` — итоговый disposition меняется на `Dropped { CurrentOverflow }`, сохраняя запись о выполненном ранее `Clamp` в private `HostClassification.prior_clamp`.
4. Watermark (`staging`) обновляется в `max(previous, original input.at)` только для итогового не-dropped input (Accepted или Clamped), включая Late/OutOfOrder Clamp; dropped/rejected input watermark не меняет. Уже staged future input из предыдущего кадра сохраняет свою staged classification/`prior_clamp`, если его factual `at` ещё не позади current sample; если он стал late из-за host-пропуска кадров, он переклассифицируется по Late policy заново.
5. При фактической current insertion (`dispatch_input`) и при drop в arrival кадре расходуется ровно одна host mutation (`consume_mutation`) и обновляется report: обычный `Clamped` даёт один Clamp counter своей reason; `Dropped` с сохранённым `prior_clamp` даёт Clamp counter `prior_clamp` и Drop counter своей reason; простой `Dropped` без предшествующего clamp даёт только Drop counter; `Accepted` не даёт policy counters. ID и sequence выделяются только не-dropped current occurrence в порядке вставки. Future non-dropped input до своего insertion кадра не расходует mutation и не создаёт report/ID/trace; при insertion в свой factual `at` он получает ID/sequence/одну mutation и trace record, а его clamp (OutOfOrder future clamp) записывается на кадре insertion. `model.rs` и `EventState` реализуют одинаковые правила; differential тесты сравнивают их на Late/OutOfOrder/Clamp/Drop/overflow и future input последовательностях.

### Stdlib Store writes и mutation budget

Правило `SPEC.md` «каждый вызов `store_set` расходует одну mutation» не меняется. Canonical source stdlib перестаёт вызывать `store_set` там, где значение Store не меняется:

- `automation.apply` сохраняет прежние public source сигнатуры и `ParameterState` fields. Input events обрабатываются прежним `each_events` (lookup `ensure` + один `store_set` на принятое событие). Ramp advance идёт `each_seq(initial, ...)` без Store-курсора: `let found = lookup(initial, candidate_param.value); let index = found.index;` (lookup — чистый `fold_seq`, 0 Store-мутаций; для `candidate` из `initial` индекс всегда в `0..N`, а при контрактно уникальных `parameter.value` совпадает с позицией entry). Все nonmutating finite checks выполняются каждый кадр безусловно до выбора записи. Далее `unchanged = both(found.matches == u64(1), state_unchanged(state, next_state))`, где чистый helper `state_unchanged` сравнивает `==` все 9 scalar полей (`parameter.value`, `initial`, `output`, `current`, `start`, `target`, `position`, `duration`, `active` — без тройных dotted chains, через `let left_param = left.parameter`), и `gate = select_value(unchanged, KeepStored, StoreUpdated)` выбирается selected-arm `match`: `KeepStored => next_state` (без `store_set`), `StoreUpdated => store_set(bank, index, next_state)`. Защита `found.matches == u64(1)` дополнительно исключает запись в чужой слот даже при duplicate `parameter.value` без событий. Для валидных конечных значений условие записи эквивалентно прежнему «`active != 0` или `output != current`», а содержимое `bank` и возвращаемый `bank`/`value` output побитово прежние. Итого idle-кадр делает 0 `store_set` (0 mutation budget), активный ramp — ровно по одному реальному изменению записи на активную entry.
- `notes.latch_mono` вычисляет `folded` прежним способом после прежних per-frame `saved` domain checks. Запись `persistent` выполняется только когда `folded` отличается от `saved` по `active_note`, `frequency_hz`, `velocity`, `gate` или `trigger`; возвращается `folded` (равен сохраняемому значению). Пустой/не меняющий состояние batch делает 0 `store_set`; samples/gate/trigger/frequency/velocity и rollback semantics не меняются.

Это меняет observable границу `E4011` (больше не возникает на чисто idle кадрах automation/latch при любом `max_event_mutations_per_frame`, включая 0), что фиксируется в SPEC 0.39.0 и CHANGELOG как намеренное исправление budget-учёта.

### Ошибки `E4013` и `RealtimeCallback`

Source-free конфигурационные ошибки (`EventConfigError`, `VmCreateError::EventMemoryLimit`, `EngineCreateError::EventConfiguration`) возвращаются как typed errors и в CLI печатаются как `error[E4013]: ...` с exit code `2` (не как `internal error` exit `3`). В `render`/`main` mapping `VmCreateError::EventConfiguration` и `EngineCreateError::EventConfiguration` включены явно. `E4013` не получает Linen `SourceSpan` или `Diagnostic.sample_index`. `EventError::UnsupportedExecutor` остаётся typed runtime executor error и не преобразуется в source `Diagnostic` (у него `operation = None`).

`RealtimeCallback` получает только два аддитивных read-only метода:
`pub fn event_trace(&self) -> Option<&EventTrace>` и `pub fn event_report(&self) -> Option<&EventReport>`, делегирующие `self.engine.event_trace()` / `self.engine.event_report()`. Это позволяет fake-realtime тестам проверять trace/report parity с offline `Engine` без изменения callback ABI, `render_output` или `EventConfig` defaults.

## Последствия

- Существующие pre-8C DSP programs и их `event_memory_bytes = 0` не меняются; scalar/пустые event payload exact resource vectors сохраняют значения; loop frame exact vectors корректируются на accumulator/locals часть по независимой формуле.
- Public сигнатуры, существующие поля публичных структур, enum варианты verifier errors и CLI flags/defaults не удаляются и не меняют тип. Добавляются только два read-only метода `RealtimeCallback` и `pub(crate)` внутренние helpers.
- Исторические отчёты 8C.1–8C.7 не переписываются: найденные в них дефекты исправляются и документируются как hardening внутри ещё не закрытого 8C.8. Отдельные исторические test-count упоминания в текущем umbrella статусе, неверно записанные как 43 вместо 45 для adapter 8C.4, исправляются на 45 по фактической приёмке 8C.4.
- Регрессионные тесты сначала падают на pre-fix коде, затем проходят. Resource budget, bytecode/kernel verifier, cross-backend `Diagnostic` parity, host policy oracle parity, `(T) => U` inference/read-only, idle mutation budget и fake-realtime trace/report parity получают независимые проверки.

## Проверка

- Minimal regression cases для каждого пункта: компиляция на pre-fix HEAD падает ожидаемым образом (тест падает на assertion, а не на ошибке сборки теста).
- Mutated public `Bytecode`/`FrameKernelIr` с `EventRead` вне цикла / чужим `index`/`control` / перезаписью loop index register отклоняются verifiers до исполнения (`Vm`, safe, Cranelift без panic).
- Полный `Diagnostic` (code, `SourceId`, primary byte span, secondary chain, `sample_index`) равен на VM, safe `FrameKernel` mapped и Cranelift `Engine` для `E4007`/`E4009`/`E4011`/`E4010`/`E4012` и `store_set`/`emit`/`schedule` внутри loops и match arms.
- Large hex `U64` capacities возвращают `E2308` на capacity span без panic; forged `event_memory_bytes` отклоняется verifier-ом и не обходит `max_event_memory_bytes = 0` в `Vm`/`FrameKernel`.
- ADR 0054 canonical `apply(0.4, (input) => input * 2)` компилируется; mapper-first inference с конкретным вторым аргументом компилируется; чистый inline parameter в `fold` работает на VM/safe/Cranelift с bitwise parity, мутация в inline parameter даёт `E2310`.
- Host `Late`/`OutOfOrder` Clamp/Drop/Reject × `CurrentOverflow` Reject/Drop × current occupancy и future inputs сравниваются с независимой моделью; `current_len <= capacity`, exact IDs/sequences/watermarks/report/trace и rollback/reset проверены.
- `automation.apply` и `latch_mono` при `max_event_mutations_per_frame = 0` проходят полностью idle-кадры и сохраняют прежние audio/ramp/note outputs; реальные активные мутации при бюджете 0 по-прежнему дают `E4011`.
- `RealtimeCallback` с custom `EventConfig` через `from_engine` совпадает по samples/trace/report с `Engine` offline.
- Полный root/adapter debug/release/static/doc/serial-allocation корпус, commit-bound полный backend benchmark на всех 7 event workloads и required accepted pre-8C workloads, same-source A/B на том же harness без нового regression `>5%`.
