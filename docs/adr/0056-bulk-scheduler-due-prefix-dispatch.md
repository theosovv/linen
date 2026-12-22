# 0056. Bulk scheduler due-prefix dispatch

- Статус: принят для 8C.8 corrective; реализация и acceptance выполняются в рамках integrated hardening.
- Дата: 2026-12-21.
- Связанные документы: `SPEC.md` §4.11, §9 (8C.8), §10.2; ADR 0037, 0046, 0049, 0052, 0053; task `docs/development/tasks/stage-08c8-integrated-hardening.md`.

## Контекст

Постоянный `scheduler_dense` workload 8C.8 использует `Scheduler<Sig, 64>` с 64 due и 64 future schedule на active frame. Первый воспроизводимый замер подтвердил bitwise parity, но supported Cranelift Engine не прошёл absolute budgets: в `None` p50 1895.012 µs, p99 2139.606 µs и offline 200 ms 146.505 ms; в `Baseline` p50 1912.830 µs, p99 2380.649 µs и offline 143.017 ms при бюджетах 666.667/1333.333 µs и 100 ms.

`EventState::dispatch_due` удаляет каждый due event из начала отсортированного pending buffer через `copy_within` всего оставшегося suffix. Для 64 events это квадратичное копирование payload на каждом frame. ADR 0046 §18 заранее требует сначала измерить linear-scan problem и выполнять optimization только с differential parity, без unbounded hash map или изменения semantics.

## Варианты

1. **Оставить per-event remove-front.** Сохраняет код, но не проходит зафиксированный absolute gate. Отклонено.
2. **Уменьшить density или применить absolute gate только к простым workloads.** Меняет заранее зафиксированный acceptance и скрывает измеренную проблему. Отклонено.
3. **Hash map/unbounded index.** Усложняет deterministic ordering, checked resources и reset/rollback. Отклонено для этого corrective.
4. **Bulk due-prefix dispatch с одним suffix compaction.** Сохраняет sorted bounded storage и устраняет квадратичное перемещение pending payload. Выбрано как первая часть corrective.
5. **Ordered append fast path в существующих current/pending insertions.** Первый повторный замер показал, что одного suffix compaction недостаточно: обе insertions повторно сканируют уже упорядоченный prefix. Проверка последнего `(at, sequence)` перед общим ordered-insert path устраняет это повторное сканирование для монотонного append и выбрана вместе с пунктом 4.

## Решение

Для каждого scheduler stream `dispatch_due` определяет prefix с `at <= sample_index` в существующем `(at, sequence)` порядке. Пустой prefix сохраняет текущий fast path.

Для nonempty prefix:

- один раз выполняется first-touch checkpoint stream до mutations;
- каждое occurrence в prefix получает прежний `consume_mutation`, payload copy, current insertion и trace commit в исходном порядке;
- после успешной обработки всего prefix pending suffix перемещается один раз, а `pending_len` уменьшается на длину prefix;
- mutation failure в любом occurrence останавливает dispatch на том же event; общий checkpoint восстанавливает current/pending/trace/counters/cursors до frame, как и раньше. Отложенный suffix compaction не фиксируется при ошибке.

Current и pending insertion дополнительно получает общий ordered-append fast path: если последний `(at, sequence)` не больше вставляемого, запись добавляется в конец без повторного сканирования prefix. Для фактического out-of-order сохраняется прежний ordered insert и сдвиг suffix.

Logical IDs, original `at`, per-store sequence, due/current capacity, policy counters, EventId allocation, trace order и scheduler lookup semantics не меняются. Новых allocations, resource categories, public APIs и backend-specific paths нет: общий `EventState` используется reference VM, safe interpreter и Cranelift.

## Последствия

- Устраняются квадратичный pending suffix move и повторное сканирование при монотонном append; ordered insertion для out-of-order и scheduler lookup сохраняются.
- Existing exact/over resources и zero-allocation contract остаются прежними.
- Functional corpus должен доказать identical samples, traces, diagnostics и rollback. Performance принимается только после повторного `scheduler_dense` на implementation commit с required A/A и absolute budgets.
- Дальнейшие оптимизации scheduler indices не разрешаются этим ADR и требуют отдельных measurements/решения.

## Проверка

- Existing fixed/generated scheduler corpus, особенно due ordering, slot reuse и due-mutation rollback.
- `scheduler_dense`: 9600/9600 bitwise VM/safe/Cranelift/supported Engine/independent expected parity в `None`/`Baseline`.
- Root/adapter integrated execution, serial allocation и full debug/release/static corpus.
- Supported Engine A/A ≤5%, p50 ≤666.667 µs, p99 ≤1333.333 µs, offline 200 ms ≤100 ms; прежний failing working-tree результат сохраняется как baseline evidence.
