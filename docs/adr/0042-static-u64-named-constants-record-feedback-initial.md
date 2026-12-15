# 0042. Static named U64 constants in record feedback initial

- Статус: принят и реализован для 8A; additive contract и полный functional/performance acceptance подтверждены.
- Дата: 2026-12-15.
- Связанные документы: `SPEC.md` 0.26.0 §4.8.9; ADR 0030, 0038 и 0041.

## Контекст

`U64` record feedback initial до сих пор принимает только literal либо непосредственный `u64(Float)` call. Поэтому `IDLE = u64(0)` имеет правильный тип, но `stage: IDLE` отклоняется как `TypedExprKind::Identifier`, даже когда binding доказуемо содержит разрешённое static value.

Это не проблема type inference: проверка initial отдельно гарантирует preallocated deterministic state и reset. Нужно разрешить именованные константы, не превращая initial в arbitrary runtime expression и не меняя существующий contract.

## Варианты

1. **Сохранить только literal/`u64(Float)`.** Простая проверка, но заставляет дублировать initial values и мешает именованным stage tags.
2. **Разрешить произвольные constant expressions.** Требует общего compile-time evaluator для arithmetic/select/record constructors и расширяет semantic surface сверх текущей задачи. Отклонено.
3. **Разрешить named constants только при доказанном static U64 значении.** Literal и checked `u64(Float)` производят `EvalValue::U64(value)`, identifier принимается только если evaluator разрешает его в такое значение. Остальные expressions остаются runtime и отклоняются. Выбрано.

## Решение

`U64` record feedback initial допускает:

- непосредственный `U64` literal;
- непосредственный checked `u64(Float)`;
- identifier, который детерминированно разрешается в одно из этих значений через уже объявленный binding.

Evaluator получает отдельное `EvalValue::U64(u64)`:

- literal создаёт это значение непосредственно;
- `u64(Float)` создаёт его после существующей проверки finite integer `0..=2^53−1`;
- runtime expressions продолжают создавать `EvalValue::runtime()` и не проходят initial validation.

`EvalValue::runtime()` не преобразуется в число и не становится static через `as_float`. Constant folding или arbitrary evaluation других expressions не добавляются. Binding сохраняет обычные source-order/visibility rules; forward/self references остаются запрещёнными.

Reset и создание state используют фактическое static значение identifier. Свежие calls и Engines не разделяют mutable state, resource layout и atomic commit не меняются. Diagnostics `E2100` сохраняет primary invalid initial expression. Старые valid initial forms и runtime rejection сохраняют behavior; это additive extension ранее invalid named constants.

## Последствия

- `stage: IDLE` работает, если `IDLE = u64(0)` либо `IDLE = 0x0`.
- Named `ONE = u64(1)` корректно используется для initial и reset.
- U64 arithmetic/select/phase-produced initial остаётся runtime и отклоняется.
- `EvalValue` расширяется одним variant; остальные numeric/structured evaluators не меняют типовую модель или public API.

## Проверка

- `stdlib/envelopes.ln::IDLE` используется в record initial и весь существующий ADSR corpus проходит.
- Named literal и named checked `u64(Float)` initial/reset совпадают с direct initial.
- Runtime U64 arithmetic/select initial получает `E2100` с exact `SourceId` и primary span.
- Полный root/adapter debug/release, static/doctest/rustdoc и ADSR/record feedback suites зелёные.
- Финальный ADSR graph содержит 328/248 nodes и 3499/2867 working bytes в `None`/`Baseline`; named initial устраняет по два nodes относительно непосредственного `u64(0)`.
