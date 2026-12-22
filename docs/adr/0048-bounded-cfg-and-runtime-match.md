# 0048. Bounded CFG folds/each и selected-arm runtime match

- Статус: принят и реализован для production 8C.3; следующий production подэтап — 8C.4.
- Дата: 2026-12-18.
- Связанные документы: `SPEC.md` 0.32.0 §4.11, §5.13, §7.12, §9 (8C); ADR 0023, 0030, 0035, 0038, 0046, 0047, 0049.

## Контекст

Generic reducers и runtime variant payload невозможно исполнить прежними graph-construction-only match и DAG без loops. Полное compile-time unrolling линейно увеличивает graph от capacity, а runtime closures усложняют ABI и allocation contract.

## Варианты

1. Полное unrolling всех loops. Простое lowering, но code/resource size растёт от `N`. Отклонено.
2. Runtime function values/closures. Требуют escaping captures, dispatch и allocation model. Отклонено.
3. Erased runtime match всех arms. Может выполнить wrong-arm effects/errors и не сохраняет payload. Отклонено.
4. Inline-only bodies и bounded CFG с selected-arm runtime match. Сохраняет мономорфный executable и явный effect order. Выбрано.

## Решение

### Inline bodies и evaluation

```text
fold_seq(sequence, initial, (state, element) => expression): R
fold_events(events, initial, (state, event) => expression): R
each_seq(sequence, (element) => expression): Unit-like effect result
each_events(events, (event) => expression): Unit-like effect result
```

`Unit-like effect result` является внутренним execution result и не добавляет public source `Unit` value. Inline parameters выводятся из collection/initial; reducer нельзя сохранить, вернуть или передать как runtime value. Lexical immutable captures вычисляются один раз до loop вместе с initial. Runtime closure allocation и dynamic dispatch отсутствуют.

Loop имеет actual length `0..N`, ascending index для Seq и ascending `(at, sequence)` для Events. Empty loop возвращает initial либо не выполняет body. Initial/captures не вычисляются, если сам loop expression находится в невыбранной branch.

Каждый syntactic stateful DSP call site внутри inline body получает один fresh state instance на enclosing monomorphized call/Engine. Он обновляется один раз на фактически выполненную iteration, а не создаёт `N` states и не существует отдельно для skipped iterations. Ошибка останавливает loop с исходным origin и общим poison/rollback contract.

`fold_seq`/`fold_events` read-only: emit/schedule/cancel/reschedule/clear/store_set, stateful DSP и другие mutations запрещены sema и verifier-ом как `E2310`. Nonmutating checked validation разрешена и сохраняет первый error. `each_seq`/`each_events` допускают effects в source order.

### Event batch snapshot

На входе event loop фиксируются length и ordered entries. `each_events` исполняет snapshot даже если body вызывает emit/reschedule/clear:

- новые events не добавляются к iterations;
- clear/cancel не удаляет snapshot entries;
- reschedule не меняет их order/payload;
- mutations видны последующим operations/consumers в verified dependency order.

`fold_events` read-only и наблюдает тот же logical snapshot. Для каждого active event-loop frame ресурсы включают index/length header (16 bytes), `N × size(Event<T>)` snapshot storage, accumulator и reducer locals. Seq loop использует header, accumulator/locals и уже материализованную immutable Seq storage; скрытого growing iteration stack нет. Static loop nesting определяет максимальное число одновременно active frames.

### Уточнение loop resources и verifiers в ADR 0058 (`SPEC.md` 0.39.0)

Точная формула `frame_bytes` для проверяемого `event_memory_bytes` зафиксирована в ADR 0058: `snapshot` (только event loop; materialized Seq учтён отдельно), accumulator как `record_layout` его leaf layouts и `reducer_locals` как сумма logical размеров `next` slots итерации по шагам независимого `layout::event_loop_bytes`. `EventRead` в bytecode/kernel verifiers принимается только внутри lexical enclosing event loop с тем же `control` и `index` этого цикла; перезапись активного loop `index` register в `Bytecode` теле запрещена. IR `read_only_region` также отвергает `PhaseWithReset`.

### Runtime match

Runtime match использует существующий surface syntax и checked nominal `TypeId`/`VariantId`/`FieldId`:

1. Scrutinee вычисляется ровно один раз.
2. Exhaustiveness и valid constructors проверяются до execution.
3. Ровно одна selected arm материализует bindings из checked payload.
4. Только selected arm исполняет instructions, checks, DSP и event/store effects в source order.
5. Невыбранные arms не создают errors, state updates или mutations.

Malformed tag/layout отклоняется verifier-ом до execution; source не может сконструировать invalid tag. `Option<T>` использует обычные `None`/`Some(T)` patterns. Recursive layout получает `E2310`, unsupported payload — `E2307`, wrong operation/direction — `E2309`.

### Effect ordering и optimizer

Operations одного resolved stream/scheduler/Store образуют verified effect chain в source evaluation order после inline expansion. Stream argument consumer является explicit dependency: consumer видит только предшествующие successful operations и не наблюдает последующий emit в том же frame. Cross-stream data dependencies добавляют обычные edges; глобального mutable event bus нет. Zero-delay cycles отклоняются, feedback/delay разрывают циклы по существующим правилам.

Event/store mutations, mutation-dependent reads, checked operations и effectful loops не участвуют в CSE/folding/removal/reordering/lazy pure regions. Read-only fold оптимизируется только при сохранении evaluation и first-error order. `None`/`Baseline` и debug stripping не меняют iterations, traces или diagnostics.

## Последствия

- Executable остаётся мономорфным, а loop code size не зависит линейно от capacity.
- Event snapshots требуют явной checked memory, но исключают неявную semantics растущего во время iteration batch.
- Wrong-arm effects и runtime closure ABI исключены по контракту.
- Event/control errors откатываются по ADR 0049; DSP сохраняет существующие guards без общего frame journal.

## Проверка

- Empty/single/multiple Seq и event batches, ascending effects, captured initial/captures один раз.
- Emit/clear/reschedule внутри `each_events` с неизменным входным snapshot.
- Wrong-arm nonfinite/error/mutation и scrutinee evaluated once.
- Stateful call site при zero/multiple iterations, late error origin и rollback.
- Generated reducers против naive ascending loops; production VM/safe/Cranelift, verifier и allocation parity в 8C.3+.

Production 8C.3 подтверждает эти проверки: root debug/release по **707 tests**, adapter по **37 tests**, serial allocations **17/17**, 0 failed/ignored. Inline reducers, indexed `Seq`, structured accumulators, Option/nested patterns, selected-arm errors, rollback, exact/over resources и capacity-independent loop body sizes проходят на всех execution paths. Host event population и nonempty host snapshots назначены 8C.4.
