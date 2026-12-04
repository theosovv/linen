# 0021. Structural depth, resource budgets и poisoned VM

- Статус: принят.
- Дата: 2026-12-04.
- Дополняет: ADR 0005, 0007, 0008, 0011, 0012 и 0017.

## Контекст

Аудит после этапа 6 подтвердил, что left-deep binary/pipeline chains не увеличивают старую parser depth metric и достигают рекурсивных sema/lowering/drop paths. Lexer сначала строит полный token vector, host читает весь source, а VM проверяет отдельные overflow paths без общего non-delay memory budget. После runtime error часть состояния может измениться при неподвижном absolute sample index.

Дополнительно renderer вызывает `write_all` для каждого PCM16 sample, а process-wide allocation counter измеряет не только исследуемый VM path. Corrective 6H должен устранить эти пробелы без изменений языка этапов 7–9.

## Варианты

1. Увеличить stack size. Отклонено: это скрывает неограниченную рекурсию и не задаёт resource contract.
2. Сделать AST и все traversals итеративными. Это сохраняет приём максимально глубоких chains, но требует большой переработки AST/Typed AST и пользовательского drop.
3. Ограничить фактическую structural height существующим `E1102`. При выбранном лимите все последующие recursive traversals и drop получают доказуемую границу.
4. Применять source/token limits после полного чтения и lexing. Отклонено: так limits не предотвращают соответствующие allocations.
5. Ввести независимые лимиты на каждый VM allocation. Отклонено: сумма многих отдельно допустимых buffers всё равно не ограничена.
6. Откатывать VM block после runtime error. Это требует резервного состояния registers, oscillators, filters, delays, feedback и noise и усложняет steady-state.
7. Помечать VM poisoned после начатого failing dispatch и требовать `reset()`. Это делает partial state явно недоступным без transactional rollback.
8. Буферизовать только CLI `File`. Отклонено: library `Write` boundary сохраняет BUF-001 для остальных hosts.
9. Оставить process-wide allocation counter без синхронизации. Отклонено: параллельный test harness может относить чужие allocations к measured region.

## Решение

Принимаются варианты 3, 7 и buffering на library boundary вместе с ранними aggregate budgets и изолированным allocation harness.

### Structural height

`ParserConfig.max_depth = 128` ограничивает высоту каждого expression tree, а не только количество вложенных вызовов parser. Leaf имеет height `0`; unary, group, block, feedback, lift и call добавляют один уровень к соответствующему максимальному child height; binary добавляет один уровень к `max(left, right)`. Declarations и parameters не добавляют expression depth. Desugared pipeline учитывается как получившийся call с LHS в первом аргументе.

Лимит `N` допускает height `0..=N`; expression, которому требуется `N + 1`, получает `E1102`. Для nested forms primary остаётся opening/minus token по прежним правилам. Для binary и pipeline primary — operator, который создаёт превышение. Проверка выполняется до дальнейшего расширения chain, где это возможно. AST хранит checked height, чтобы parser не вычислял её рекурсивно.

Так как checked source не может создать более глубокий AST/Typed AST, существующие recursive sema/lowering/evaluation и recursive drop ограничены тем же structural contract. Увеличение thread stack не используется. Изменение приёма chains глубже 128 является сознательным compatibility break; programs в пределах лимита сохраняют structure, diagnostics и samples.

### Source и tokens

`CompileConfig` получает `max_source_bytes = 16 * 1024 * 1024`; `ParserConfig` получает `max_tokens = 100_000`.

Library facade проверяет `source.len()` до добавления полного source в `SourceMap` и до lexing. Лимит `N` допускает ровно `N` bytes. Для over-limit API outcome сохраняет только prefix до последней UTF-8 boundary `<= N`, а diagnostic `E1002` имеет пустой primary span на конце этого prefix. Нулевой лимит принимает только empty source, который затем проходит обычные syntax checks.

CLI читает не более `N + 1` bytes через bounded `Read::take`, не полагаясь на metadata или размер файла. Обнаружение byte `N + 1` возвращает source-free `E1002` с logical file name, лимитом и минимально обнаруженным размером; полный source не читается. Невалидный UTF-8 в пределах лимита остаётся `E5000`; over-limit имеет приоритет над содержимым после boundary. Новых CLI flags нет.

Lexer считает каждый emitted token, включая EOF. До `Vec::push` проверяется `max_tokens`: ровно `N` tokens допустимо, token `N + 1` возвращает `E1104` с полным primary span этого token. Нулевой budget отклоняет даже EOF. Старые `lex` entry points используют default; parser передаёт явный config во время lexing. Arbitrary-token parser API сохраняет прежние проверки и не выполняет скрытый source I/O.

### VM working memory

`RenderConfig` и `VmConfig` получают `max_vm_memory_bytes = 64 * 1024 * 1024`. Budget ограничивает сумму logical bytes для:

- `scalar_register_count × size_of::<f64>()`;
- `audio_register_count × size_of::<Vec<f32>>()`;
- `audio_register_count × block_size × size_of::<f32>()`;
- `state_count × size_of::<Option<NodeState>>()`.

Все multiplication/addition и `isize::MAX` capacity checks выполняются до verifier metadata и runtime allocations. Delay contents не входят в эту сумму и сохраняют отдельный `max_delay_buffer_bytes`; Vec headers и state slots уже учтены в общей сумме. Budget описывает requested Rust layout bytes, а не allocator rounding или peak RSS.

Ноль запрещает создание любой действующей VM. Exact fit допустим; превышение возвращает typed `VmCreateError::VmMemoryLimit { requested, limit }` и source-free `E4005` на render/CLI boundary с exit `2`. Arithmetic overflow остаётся `SizeOverflow`/`E4002` и не превращается в budget diagnostic. `check` не создаёт VM и не применяет protective VM/delay/render-duration budgets.

`CompileSession::check` сохраняет явно documented default sample rate 48 000 Hz. `compile`, `create_vm` и `render` используют один сохранённый `RenderConfig`. Следовательно sample-rate-dependent delay/duration semantics не различаются внутри одного compile/render artifact; новых CLI flags не добавляется.

### VM poison/reset

VM получает boolean poison state. Ошибки block size, interleaved layout и checked index arithmetic, обнаруженные до dispatch, не меняют состояние и не отравляют VM. Любая ошибка после начала dispatch, включая nonfinite parameter/state/output, отравляет VM. Caller output не копируется из failed block, а absolute sample index не продвигается; уже изменённые registers/node states не рассматриваются как rollback.

Любой последующий `render_into`, включая empty block, до `reset()` возвращает `VmRuntimeError::Poisoned` без dispatch и allocations. `reset()` очищает poison, registers, all node/delay/random state и absolute index; последующий render повторяет documented initial-state sequence. Обычный renderer владеет свежей VM и сразу возвращает первый runtime diagnostic, поэтому его WAV/error compatibility сохраняется.

### Buffered PCM16

Renderer владеет `io::BufWriter` поверх переданного `Write` на всё время WAV render. Header и little-endian PCM16 samples идут через тот же buffered boundary. Успешный path явно вызывает `flush` и возвращает flush error как `RenderError::Io`. На runtime/quantization error раннего flush не выполняется; dropped `BufWriter` не заменяет первый diagnostic. CLI сохраняет свой file flush, temporary-file cleanup и atomic publish.

Buffer capacity ограничен конфигурацией implementation и не зависит от длительности. PCM bytes, quantization, sample/frame indices и runtime diagnostic ordering не меняются. Before/after benchmark использует один fixture, release profile, block sizes, repetitions/median и фиксирует commit/toolchain/OS/CPU, wall/user/system time и realtime factor. WAV compatibility дополнительно проверяется по полным bytes/hash.

### Allocation measurements

Allocation integration test использует единый lock для всех тестов с global counter, thread-local measured-region guard и Relaxed atomic delta. Каждый сценарий заранее выполняет весь required warmup. Guard включается только вокруг VM calls; assertions, formatting и diagnostics находятся вне measured region. Параллельный harness allocation control доказывает, что чужая allocation не попадает в delta.

Failure сообщает fixture, operation, before/after и delta. Default, serial и isolated repeats обязаны давать одинаковый нулевой VM delta. Assertions не удаляются и не ослабляются; найденная production allocation требует отдельного воспроизведения и не маскируется как harness noise.

## Последствия

- Source chains глубже 128 теперь отклоняются `E1102`; это единственный сознательный source compatibility break данного решения. Existing fixtures остаются в пределах лимита.
- Oversized source/token/VM configurations отклоняются детерминированно до соответствующих allocations. Resource budgets не являются гарантией защиты от уже выделенного arbitrary caller-owned bytecode/source вне facade.
- Runtime retry требует явного `reset`; implicit partial-state continuation и transactional semantics отсутствуют.
- Streaming и atomic output сохраняются. Ускорение writer доказывается только новым измерением, а не самим фактом добавления `BufWriter`.
- Platform CI и долгий fuzzing остаются отдельными infrastructure tasks; release/debug regressions и deterministic generated corpus обязательны уже для 6H.

## Проверка

- Explicit height/node/token/source vectors на `0`, exact limit и limit + 1; left/right-deep binary, pipeline, mixed nested forms и malformed chains.
- Debug/release subprocess: structured `E1102` или success вместо abort, включая destruction полного AST/Typed AST и error paths.
- Default/serial/isolated allocation repeats, intentional same-thread и parallel harness controls, full warmup и exact failure delta.
- Mono/stereo, variable blocks, independently calculated PCM/WAV bytes, forced write/flush failures, runtime cleanup и atomic destination compatibility.
- Checked non-delay arithmetic, scalar/audio/state combinations, zero/exact/over budget, delay separation и `check`/compile/create/render config consistency.
- Runtime error после ранних stateful instructions; retry с empty/nonempty block возвращает `Poisoned`; reset повторяет independent initial-state reference.
- Полный debug/release suite, doctests, rustdoc, formatting, clippy, diff checks, CLI repeated-process/atomic scenarios и documented BUF-001 benchmark.
