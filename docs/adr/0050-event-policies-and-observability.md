# 0050. Host input policies, bounded report и deterministic EventTrace

- Статус: принят и реализован в production 8C.4; host policies, EventReport и EventTrace работают.
- Дата: 2026-12-18.
- Связанные документы: `SPEC.md` 0.32.0 §4.11, §6.2, §7.12, §9 (8C); ADR 0020, 0046–0049.

## Контекст

Offline input должен иметь deterministic late/out-of-order/capacity behavior без зависимости от host block и без частичных Engine mutations при reject. Trace обязан воспроизводить committed occurrences, но его capacity не может влиять на audio/event semantics.

## Варианты

1. Immediate submission-time Engine mutations. Future inputs заранее занимают IDs/report state и усложняют frame rollback. Отклонено.
2. Silent drop либо implicit sorting/clamping. Скрывает host contract violations. Отклонено.
3. Global EventId-sorted trace. Нарушает chronological commit order и делает future scheduling порядком наблюдения. Отклонено.
4. Dispatch-time staged policies, original-at watermark и bounded committed-prefix trace. Выбрано.

## Решение

### Host input classification

Host владеет future `Timed` values и input-order metadata до их dispatch. Для каждого external input queue watermark содержит максимум original `at` среди accepted/clamped inputs; dropped/rejected input его не изменяет. Одинаковый `at` сохраняет input order.

Перед graph каждого frame host input проверяется в исходном input order и получает первую применимую причину в порядке:

1. `Late`: original `at < current_sample`; `at == current_sample` не late.
2. `OutOfOrder`: original `at < watermark`; late clamp не изменяет original-at comparison для других inputs.
3. Current capacity после accepted/clamped inputs того же dispatch.

Late clamp устанавливает фактический `at = current_sample`. Out-of-order clamp сохраняет original/factual `at` и канонически вставляет host value по `(at, input ordinal)` до Engine dispatch. Accepted watermark обновляется как `max(previous, original_at)`; drop не обновляет watermark. Capacity clamp запрещён.

Policy reject возвращает typed host error до Engine mutation: current sample, queues, IDs, report/trace и poison state остаются неизменными. Accepted/clamp/drop outcomes входят в текущую frame transaction и откатываются при последующей frame error. Dropped host input не получает EventId/sequence и не попадает в trace; accepted/clamped current inputs получают IDs в deterministic input order. Future accepted host occurrence остаётся host-owned до due dispatch и получает Engine identity при фактической вставке в current batch.

### Уточнение ADR 0058 (`SPEC.md` 0.39.0)

Формулировка «первую применимую причину» относится к выбору первичной причины `Late` → `OutOfOrder` → `Accepted`, после которой policy применяется до capacity. Для каждого итогового не-dropped input с factual `classification.at == current_sample` затем обязательно проверяется `CurrentOverflow` policy по уже занятым current slots этого dispatch, поэтому итоговый `current` не превышает `N`. Watermark обновляют только итоговые не-dropped inputs. При цепочке `Clamp` → `CurrentOverflow Drop` в report записываются обе применённые политики (применённый Clamp counter и итоговый Drop counter), одинаково для host и source `schedule`. Non-dropped future input расходует mutation/report/ID при фактической current insertion. Независимая модель `test-support/reference/event/model.rs` приведена к этому правилу.

### Policy matrix и config

| Reason | Reject | Clamp | Drop |
|---|---|---|---|
| Late input/schedule/reschedule | `E4007` | Move new event to current | Drop new event/mutation |
| Out-of-order host input | `E4008` | Canonical `(at, input ordinal)` insertion | Drop offending input |
| Current overflow | `E4009` | Invalid config | Drop new event/mutation |
| Pending overflow | `E4009` | Invalid config | Drop new event |
| Mutation budget | `E4011` | Invalid config | Invalid config |

Policies задаются per resolved queue × reason; queue определяет input/output/scheduler direction, направление не дублируется в глобальном namespace. Default для всех применимых reasons — reject. Config immutable после Engine creation. Clamp overflow и любая policy для mutation overflow, кроме reject, возвращают source-free `E4013` до allocations/render.

Source schedule/reschedule используют ту же reason/disposition model, но source reject получает primary operation span, absolute sample index и poison/rollback по ADR 0049. Host errors сохраняют queue identity, original offending `at`, capacity/reason/policy и не получают выдуманный Linen span.

### EventReport

Для каждого `(queue, reason)` хранятся fixed saturating `clamped_count` и `dropped_count` с sticky counter-overflow flags. Report дополнительно содержит первый affected `(sample, queue, reason, policy)` в deterministic input/source order. Counter saturation не вызывает wraparound, diagnostic или poison.

Logical counter entry имеет 24 bytes/alignment 8: два U64 counters, sticky Bool и checked padding. First-affected slot занимает 16 bytes: sample U64, queue U32, reason/policy/presence bytes и padding. Полный report size — checked `24 × configured_queue_reason_entries + 16`; duplicate config entries не создаются.

Clamp/drop не создают DSP diagnostic. Reject не увеличивает clamp/drop counters. Failed frame восстанавливает counters и first affected к pre-frame checkpoint; reset очищает report.

### EventTrace

Trace включается явно и имеет host-owned declared storage capacity. Disabled trace не записывает occurrences и не сообщает overflow. Enabled zero-capacity trace опускает каждое occurrence и выставляет overflow.

Каждая record содержит `(queue, at, sequence, EventId, payload bits)` и commit order определяется так:

1. External current inputs — entry manifest declaration order и canonical order внутри queue.
2. Due scheduler occurrences — ascending fresh `SchedulerId`, `(at, sequence)` внутри scheduler.
3. Current source effects — verified effect order, включая emit/schedule-current и dispatch через future/current reschedule.

Future schedule не записывается при insertion и записывается только при фактическом due dispatch на фактическом `at`. Reschedule future/future не создаёт record; future/current создаёт один dispatch record без дополнительного reschedule record. Cancelled/cleared/dropped occurrences отсутствуют. Due dispatch сохраняет sequence по ADR 0049.

Trace хранит первые `capacity` records. Дальнейшие occurrences увеличивают saturating omitted count; sticky `trace_overflow`, counter-overflow и первый omitted sample сохраняются отдельно. Trace metadata/cursor входят в frame rollback, host record storage не входит в Engine working memory. Overflow не меняет scheduler, Stores, audio, policies или diagnostics. Reset очищает records/cursor/overflow; host повторно подаёт external inputs явно.

## Последствия

- Host reject можно обработать и повторить без reset Engine; source reject сохраняет fail-stop contract.
- Original-at watermark отделяет ordering violation от late clamp и делает drop non-semantic для accepted order.
- Trace имеет воспроизводимый prefix между queues без создания глобального cross-stream event merge.
- Report и trace ограничены независимо от числа завершённых events.

## Проверка

- Late/out-of-order/capacity под каждой допустимой policy, reason priority и watermark после accept/drop.
- Host reject без state/poison против source reject с rollback/poison.
- Exact report counters, saturation flags и failed-frame restoration.
- Trace sample 0, multiple queues/schedulers, future dispatch, reschedule-current, drop/cancel/clear exclusion.
- Disabled/zero/prefix/unbounded capacities и reset/fresh equivalence; production offline/fake-realtime/backend parity в 8C.4+.
