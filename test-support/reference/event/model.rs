#![allow(dead_code)]

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct QueueId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct SchedulerId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct StoreId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct EventId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    U64(u64),
    Sig(u32),
    Sig64(u64),
    EventId(EventId),
    Record {
        type_id: u32,
        fields: Vec<Value>,
    },
    Variant {
        type_id: u32,
        variant_id: u32,
        fields: Vec<Value>,
    },
}

impl Value {
    pub fn sig(value: f32) -> Self {
        Self::Sig(value.to_bits())
    }

    pub fn sig64(value: f64) -> Self {
        Self::Sig64(value.to_bits())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub id: EventId,
    pub at: u64,
    pub sequence: u64,
}

impl Event {
    pub fn with_payload(self, payload: Value) -> Occurrence {
        Occurrence {
            id: self.id,
            at: self.at,
            sequence: self.sequence,
            payload,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    pub id: EventId,
    pub at: u64,
    pub sequence: u64,
    pub payload: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timed {
    pub at: u64,
    pub payload: Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PolicyReason {
    Late,
    OutOfOrder,
    CurrentOverflow,
    PendingOverflow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Policy {
    Reject,
    Clamp,
    Drop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Input,
    Output,
    Internal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorCode {
    E4001,
    E4002,
    E4007,
    E4008,
    E4009,
    E4010,
    E4011,
    E4012,
    E4013,
    E2309,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventError {
    pub code: ErrorCode,
    pub sample_index: u64,
    pub queue: Option<QueueId>,
    pub at: Option<u64>,
    pub id: Option<EventId>,
    pub capacity: Option<usize>,
}

impl EventError {
    pub fn new(code: ErrorCode, sample_index: u64) -> Self {
        Self {
            code,
            sample_index,
            queue: None,
            at: None,
            id: None,
            capacity: None,
        }
    }

    pub fn queue(mut self, queue: QueueId) -> Self {
        self.queue = Some(queue);
        self
    }

    pub fn at(mut self, at: u64) -> Self {
        self.at = Some(at);
        self
    }

    pub fn id(mut self, id: EventId) -> Self {
        self.id = Some(id);
        self
    }

    pub fn capacity(mut self, capacity: usize) -> Self {
        self.capacity = Some(capacity);
        self
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Cursor {
    pub next: u64,
    pub exhausted: bool,
}

impl Cursor {
    pub fn new(next: u64, exhausted: bool) -> Self {
        Self { next, exhausted }
    }

    fn allocate(&mut self) -> Result<u64, ErrorCode> {
        if self.exhausted {
            return Err(ErrorCode::E4012);
        }
        let value = self.next;
        if self.next == u64::MAX {
            self.exhausted = true;
        } else {
            self.next += 1;
        }
        Ok(value)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Disposition {
    Pending,
    Current,
    Clamped {
        reason: PolicyReason,
        original_at: u64,
    },
    Dropped {
        reason: PolicyReason,
    },
    Missing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleResult {
    pub id: EventId,
    pub disposition: Disposition,
}

pub type MutationResult = ScheduleResult;

#[derive(Clone, Debug, PartialEq)]
pub struct HostInput {
    pub queue: QueueId,
    pub at: u64,
    pub payload: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HostDisposition {
    Accepted,
    Clamped {
        reason: PolicyReason,
        original_at: u64,
    },
    Dropped {
        reason: PolicyReason,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostClassification {
    pub at: u64,
    pub disposition: HostDisposition,
    pub watermark: Option<u64>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PolicyCounters {
    pub clamped_count: u64,
    pub dropped_count: u64,
    pub overflow: bool,
}

impl PolicyCounters {
    fn increment(&mut self, policy: Policy) {
        let counter = match policy {
            Policy::Clamp => &mut self.clamped_count,
            Policy::Drop => &mut self.dropped_count,
            Policy::Reject => return,
        };
        if *counter == u64::MAX {
            self.overflow = true;
        } else {
            *counter += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Affected {
    pub sample_index: u64,
    pub queue: QueueId,
    pub reason: PolicyReason,
    pub policy: Policy,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EventReport {
    pub counters: BTreeMap<(QueueId, PolicyReason), PolicyCounters>,
    pub first_affected: Option<Affected>,
}

impl EventReport {
    fn record(&mut self, queue: QueueId, reason: PolicyReason, policy: Policy, sample_index: u64) {
        self.counters
            .entry((queue, reason))
            .or_default()
            .increment(policy);
        if self.first_affected.is_none() {
            self.first_affected = Some(Affected {
                sample_index,
                queue,
                reason,
                policy,
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceRecord {
    pub queue: QueueId,
    pub occurrence: Occurrence,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventTrace {
    pub enabled: bool,
    pub capacity: usize,
    pub overflow: bool,
    pub omitted_count: u64,
    pub first_omitted_sample: Option<u64>,
    pub counter_overflow: bool,
}

impl EventTrace {
    pub fn new(enabled: bool, capacity: usize) -> Self {
        Self {
            enabled,
            capacity,
            overflow: false,
            omitted_count: 0,
            first_omitted_sample: None,
            counter_overflow: false,
        }
    }

    fn reset(&mut self) {
        self.overflow = false;
        self.omitted_count = 0;
        self.first_omitted_sample = None;
        self.counter_overflow = false;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceState {
    pub metadata: EventTrace,
    pub records: Vec<TraceRecord>,
}

impl TraceState {
    pub fn new(enabled: bool, capacity: usize) -> Self {
        Self {
            metadata: EventTrace::new(enabled, capacity),
            records: Vec::new(),
        }
    }

    fn reset(&mut self) {
        self.metadata.reset();
        self.records.clear();
    }

    fn push(&mut self, queue: QueueId, occurrence: Occurrence) {
        if !self.metadata.enabled {
            return;
        }
        if self.records.len() < self.metadata.capacity {
            self.records.push(TraceRecord { queue, occurrence });
            return;
        }
        self.metadata.overflow = true;
        if self.metadata.omitted_count == u64::MAX {
            self.metadata.counter_overflow = true;
        } else {
            self.metadata.omitted_count += 1;
        }
        if self.metadata.first_omitted_sample.is_none() {
            self.metadata.first_omitted_sample = Some(occurrence.at);
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Policies {
    entries: BTreeMap<(QueueId, PolicyReason), Policy>,
}

impl Policies {
    pub fn set(
        &mut self,
        queue: QueueId,
        reason: PolicyReason,
        policy: Policy,
    ) -> Result<(), ErrorCode> {
        let valid = match policy {
            Policy::Reject => true,
            Policy::Clamp => matches!(reason, PolicyReason::Late | PolicyReason::OutOfOrder),
            Policy::Drop => true,
        };
        if !valid {
            return Err(ErrorCode::E4013);
        }
        self.entries.insert((queue, reason), policy);
        Ok(())
    }

    pub fn get(&self, queue: QueueId, reason: PolicyReason) -> Policy {
        self.entries
            .get(&(queue, reason))
            .copied()
            .unwrap_or(Policy::Reject)
    }
}

pub fn classify_host_input(
    current_sample: u64,
    watermark: Option<u64>,
    current_len: usize,
    capacity: usize,
    input: &HostInput,
    policies: &Policies,
) -> Result<HostClassification, EventError> {
    if input.at < current_sample {
        return classify_host_reason(
            input,
            PolicyReason::Late,
            current_sample,
            current_sample,
            watermark,
            policies,
        );
    }
    if watermark.is_some_and(|previous| input.at < previous) {
        return classify_host_reason(
            input,
            PolicyReason::OutOfOrder,
            current_sample,
            input.at,
            watermark,
            policies,
        );
    }
    if input.at == current_sample && current_len >= capacity {
        let policy = policies.get(input.queue, PolicyReason::CurrentOverflow);
        let error = EventError::new(ErrorCode::E4009, current_sample)
            .queue(input.queue)
            .at(input.at)
            .capacity(capacity);
        return match policy {
            Policy::Reject | Policy::Clamp => Err(error),
            Policy::Drop => Ok(HostClassification {
                at: input.at,
                disposition: HostDisposition::Dropped {
                    reason: PolicyReason::CurrentOverflow,
                },
                watermark,
            }),
        };
    }
    Ok(HostClassification {
        at: input.at,
        disposition: HostDisposition::Accepted,
        watermark: Some(watermark.map_or(input.at, |previous| previous.max(input.at))),
    })
}

fn classify_host_reason(
    input: &HostInput,
    reason: PolicyReason,
    current_sample: u64,
    actual_at: u64,
    watermark: Option<u64>,
    policies: &Policies,
) -> Result<HostClassification, EventError> {
    let code = match reason {
        PolicyReason::Late => ErrorCode::E4007,
        PolicyReason::OutOfOrder => ErrorCode::E4008,
        PolicyReason::CurrentOverflow | PolicyReason::PendingOverflow => ErrorCode::E4009,
    };
    let error = EventError::new(code, current_sample)
        .queue(input.queue)
        .at(input.at);
    match policies.get(input.queue, reason) {
        Policy::Reject => Err(error),
        Policy::Clamp => Ok(HostClassification {
            at: actual_at,
            disposition: HostDisposition::Clamped {
                reason,
                original_at: input.at,
            },
            watermark: Some(watermark.map_or(input.at, |previous| previous.max(input.at))),
        }),
        Policy::Drop => Ok(HostClassification {
            at: input.at,
            disposition: HostDisposition::Dropped { reason },
            watermark,
        }),
    }
}

#[derive(Clone, Debug)]
struct EventQueue {
    direction: Direction,
    capacity: usize,
    sequence: Cursor,
    current: Vec<Occurrence>,
}

#[derive(Clone, Debug)]
struct Scheduler {
    queue: QueueId,
    capacity: usize,
    sequence: Cursor,
    pending: Vec<Occurrence>,
    current: Vec<Occurrence>,
}

#[derive(Clone, Debug)]
struct Store {
    initial: Vec<Value>,
    current: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventCheckpoint {
    pub current_sample: u64,
    pub event_cursor: Cursor,
    pub queue_cursors: BTreeMap<QueueId, Cursor>,
    pub scheduler_cursors: BTreeMap<SchedulerId, Cursor>,
    pub pending: BTreeMap<SchedulerId, Vec<Occurrence>>,
    pub stores: BTreeMap<StoreId, Vec<Value>>,
    pub report: EventReport,
    pub trace: TraceState,
}

#[derive(Clone, Debug)]
pub struct EventEngine {
    current_sample: u64,
    event_cursor: Cursor,
    queues: BTreeMap<QueueId, EventQueue>,
    schedulers: BTreeMap<SchedulerId, Scheduler>,
    stores: BTreeMap<StoreId, Store>,
    policies: Policies,
    report: EventReport,
    trace: TraceState,
    mutation_limit: u64,
    mutation_used: u64,
    poisoned: bool,
    host_watermarks: BTreeMap<QueueId, u64>,
}

impl EventEngine {
    pub fn new(mutation_limit: u64, trace_capacity: usize) -> Self {
        Self {
            current_sample: 0,
            event_cursor: Cursor::default(),
            queues: BTreeMap::new(),
            schedulers: BTreeMap::new(),
            stores: BTreeMap::new(),
            policies: Policies::default(),
            report: EventReport::default(),
            trace: TraceState::new(true, trace_capacity),
            mutation_limit,
            mutation_used: 0,
            poisoned: false,
            host_watermarks: BTreeMap::new(),
        }
    }

    pub fn set_trace_enabled(&mut self, enabled: bool) {
        self.trace.metadata.enabled = enabled;
    }

    pub fn add_queue(
        &mut self,
        queue: QueueId,
        direction: Direction,
        capacity: usize,
    ) -> Result<(), EventError> {
        if self.queues.contains_key(&queue)
            || self
                .schedulers
                .values()
                .any(|scheduler| scheduler.queue == queue)
        {
            return Err(EventError::new(ErrorCode::E4013, self.current_sample).queue(queue));
        }
        self.queues.insert(
            queue,
            EventQueue {
                direction,
                capacity,
                sequence: Cursor::default(),
                current: Vec::new(),
            },
        );
        Ok(())
    }

    pub fn add_scheduler(
        &mut self,
        scheduler: SchedulerId,
        queue: QueueId,
        capacity: usize,
    ) -> Result<(), EventError> {
        if self.schedulers.contains_key(&scheduler)
            || self.queues.contains_key(&queue)
            || self
                .schedulers
                .values()
                .any(|existing| existing.queue == queue)
        {
            return Err(EventError::new(ErrorCode::E4013, self.current_sample).queue(queue));
        }
        self.schedulers.insert(
            scheduler,
            Scheduler {
                queue,
                capacity,
                sequence: Cursor::default(),
                pending: Vec::new(),
                current: Vec::new(),
            },
        );
        Ok(())
    }

    pub fn add_store(&mut self, store: StoreId, initial: Vec<Value>) -> Result<(), EventError> {
        if self.stores.contains_key(&store) {
            return Err(EventError::new(ErrorCode::E4013, self.current_sample));
        }
        self.stores.insert(
            store,
            Store {
                current: initial.clone(),
                initial,
            },
        );
        Ok(())
    }

    pub fn set_policy(
        &mut self,
        queue: QueueId,
        reason: PolicyReason,
        policy: Policy,
    ) -> Result<(), EventError> {
        self.policies
            .set(queue, reason, policy)
            .map_err(|code| EventError::new(code, self.current_sample).queue(queue))
    }

    pub fn set_event_cursor(&mut self, cursor: Cursor) {
        self.event_cursor = cursor;
    }

    pub fn set_scheduler_cursor(&mut self, scheduler: SchedulerId, cursor: Cursor) {
        if let Some(scheduler) = self.schedulers.get_mut(&scheduler) {
            scheduler.sequence = cursor;
        }
    }

    pub const fn current_sample(&self) -> u64 {
        self.current_sample
    }

    pub const fn poisoned(&self) -> bool {
        self.poisoned
    }

    pub const fn mutation_used(&self) -> u64 {
        self.mutation_used
    }

    pub fn report(&self) -> &EventReport {
        &self.report
    }

    pub fn report_mut(&mut self) -> &mut EventReport {
        &mut self.report
    }

    pub fn trace(&self) -> &TraceState {
        &self.trace
    }

    pub fn policies(&self) -> &Policies {
        &self.policies
    }

    pub fn queue_current(&self, queue: QueueId) -> &[Occurrence] {
        &self.queues.get(&queue).expect("registered queue").current
    }

    pub fn scheduler_current(&self, scheduler: SchedulerId) -> &[Occurrence] {
        &self
            .schedulers
            .get(&scheduler)
            .expect("registered scheduler")
            .current
    }

    pub fn scheduler_pending(&self, scheduler: SchedulerId) -> &[Occurrence] {
        &self
            .schedulers
            .get(&scheduler)
            .expect("registered scheduler")
            .pending
    }

    pub fn store_values(&self, store: StoreId) -> &[Value] {
        &self.stores.get(&store).expect("registered store").current
    }

    pub fn checkpoint(&self) -> EventCheckpoint {
        EventCheckpoint {
            current_sample: self.current_sample,
            event_cursor: self.event_cursor.clone(),
            queue_cursors: self
                .queues
                .iter()
                .map(|(id, queue)| (*id, queue.sequence.clone()))
                .collect(),
            scheduler_cursors: self
                .schedulers
                .iter()
                .map(|(id, scheduler)| (*id, scheduler.sequence.clone()))
                .collect(),
            pending: self
                .schedulers
                .iter()
                .map(|(id, scheduler)| (*id, scheduler.pending.clone()))
                .collect(),
            stores: self
                .stores
                .iter()
                .map(|(id, store)| (*id, store.current.clone()))
                .collect(),
            report: self.report.clone(),
            trace: self.trace.clone(),
        }
    }

    pub fn reset(&mut self) {
        self.current_sample = 0;
        self.event_cursor = Cursor::default();
        for queue in self.queues.values_mut() {
            queue.sequence = Cursor::default();
            queue.current.clear();
        }
        for scheduler in self.schedulers.values_mut() {
            scheduler.sequence = Cursor::default();
            scheduler.pending.clear();
            scheduler.current.clear();
        }
        for store in self.stores.values_mut() {
            store.current.clone_from(&store.initial);
        }
        self.report = EventReport::default();
        self.trace.reset();
        self.mutation_used = 0;
        self.poisoned = false;
        self.host_watermarks.clear();
    }

    pub fn begin_frame(&mut self, inputs: &[HostInput]) -> Result<Frame<'_>, EventError> {
        if self.poisoned {
            return Err(EventError::new(ErrorCode::E4001, self.current_sample));
        }
        let mut plans = Vec::new();
        let mut watermarks = self.host_watermarks.clone();
        let mut current_counts: BTreeMap<QueueId, usize> = BTreeMap::new();
        for input in inputs {
            let queue = self.queues.get(&input.queue).ok_or_else(|| {
                EventError::new(ErrorCode::E2309, self.current_sample).queue(input.queue)
            })?;
            if queue.direction != Direction::Input {
                return Err(EventError::new(ErrorCode::E2309, self.current_sample)
                    .queue(input.queue)
                    .at(input.at));
            }
            let current_len = current_counts.get(&input.queue).copied().unwrap_or(0);
            let classification = classify_host_input(
                self.current_sample,
                watermarks.get(&input.queue).copied(),
                current_len,
                queue.capacity,
                input,
                &self.policies,
            )?;
            watermarks.insert(
                input.queue,
                classification
                    .watermark
                    .unwrap_or_else(|| watermarks.get(&input.queue).copied().unwrap_or(input.at)),
            );
            if matches!(classification.disposition, HostDisposition::Dropped { .. }) {
                if let Some(previous) = self.host_watermarks.get(&input.queue).copied() {
                    watermarks.insert(input.queue, previous);
                } else {
                    watermarks.remove(&input.queue);
                }
            } else if classification.at == self.current_sample {
                *current_counts.entry(input.queue).or_default() += 1;
            }
            plans.push((input, classification));
        }

        for queue in self.queues.values_mut() {
            queue.current.clear();
        }
        for scheduler in self.schedulers.values_mut() {
            scheduler.current.clear();
        }
        self.mutation_used = 0;
        let checkpoint = self.clone();
        self.host_watermarks = watermarks;

        for (input, classification) in plans {
            let queue_id = input.queue;
            let reason = match &classification.disposition {
                HostDisposition::Dropped { reason } | HostDisposition::Clamped { reason, .. } => {
                    Some(*reason)
                }
                HostDisposition::Accepted => None,
            };
            if let Err(error) = self.consume_mutation(queue_id, input.at) {
                return Err(self.fail_begin(checkpoint, error));
            }
            if let Some(reason) = reason {
                let policy =
                    if matches!(classification.disposition, HostDisposition::Dropped { .. }) {
                        Policy::Drop
                    } else {
                        Policy::Clamp
                    };
                self.report
                    .record(queue_id, reason, policy, self.current_sample);
            }
            if matches!(classification.disposition, HostDisposition::Dropped { .. })
                || classification.at != self.current_sample
            {
                continue;
            }
            let id = match self.allocate_event_id(queue_id, input.at) {
                Ok(id) => id,
                Err(error) => return Err(self.fail_begin(checkpoint, error)),
            };
            let mut queue = self.queues.remove(&queue_id).expect("validated queue");
            let sequence = match queue.sequence.allocate() {
                Ok(sequence) => sequence,
                Err(code) => {
                    self.queues.insert(queue_id, queue);
                    let error = EventError::new(code, self.current_sample)
                        .queue(queue_id)
                        .at(input.at)
                        .id(id);
                    return Err(self.fail_begin(checkpoint, error));
                }
            };
            let occurrence = Occurrence {
                id,
                at: classification.at,
                sequence,
                payload: input.payload.clone(),
            };
            insert_ordered(&mut queue.current, occurrence.clone());
            self.queues.insert(queue_id, queue);
            self.trace.push(queue_id, occurrence);
        }

        let scheduler_ids: Vec<_> = self.schedulers.keys().copied().collect();
        for scheduler_id in scheduler_ids {
            let mut scheduler = self
                .schedulers
                .remove(&scheduler_id)
                .expect("known scheduler");
            let due: Vec<_> = scheduler
                .pending
                .iter()
                .filter(|event| event.at <= self.current_sample)
                .cloned()
                .collect();
            for occurrence in due {
                if let Err(error) = self.consume_mutation(scheduler.queue, occurrence.at) {
                    self.schedulers.insert(scheduler_id, scheduler);
                    return Err(self.fail_begin(checkpoint, error));
                }
                scheduler.pending.retain(|event| event.id != occurrence.id);
                insert_ordered(&mut scheduler.current, occurrence.clone());
                self.trace.push(scheduler.queue, occurrence);
            }
            self.schedulers.insert(scheduler_id, scheduler);
        }
        Ok(Frame {
            engine: self,
            checkpoint: Some(checkpoint),
        })
    }

    fn fail_begin(&mut self, checkpoint: EventEngine, error: EventError) -> EventError {
        *self = checkpoint;
        self.poisoned = true;
        error
    }

    fn consume_mutation(&mut self, queue: QueueId, at: u64) -> Result<(), EventError> {
        if self.mutation_used >= self.mutation_limit {
            return Err(EventError::new(ErrorCode::E4011, self.current_sample)
                .queue(queue)
                .at(at));
        }
        self.mutation_used += 1;
        Ok(())
    }

    fn allocate_event_id(&mut self, queue: QueueId, at: u64) -> Result<EventId, EventError> {
        self.event_cursor.allocate().map(EventId).map_err(|code| {
            EventError::new(code, self.current_sample)
                .queue(queue)
                .at(at)
        })
    }

    pub fn transact<R>(
        &mut self,
        inputs: &[HostInput],
        body: impl FnOnce(&mut Frame<'_>) -> Result<R, EventError>,
    ) -> Result<R, EventError> {
        let mut frame = self.begin_frame(inputs)?;
        match body(&mut frame) {
            Ok(value) => {
                frame.commit()?;
                Ok(value)
            }
            Err(error) => {
                frame.fail(error.clone());
                Err(error)
            }
        }
    }
}

#[derive(Debug)]
pub struct Frame<'a> {
    engine: &'a mut EventEngine,
    checkpoint: Option<EventEngine>,
}

impl Frame<'_> {
    pub const fn current_sample(&self) -> u64 {
        self.engine.current_sample
    }

    pub fn checkpoint(&self) -> EventCheckpoint {
        self.engine.checkpoint()
    }

    pub fn queue_current(&self, queue: QueueId) -> &[Occurrence] {
        self.engine.queue_current(queue)
    }

    pub fn scheduler_current(&self, scheduler: SchedulerId) -> &[Occurrence] {
        self.engine.scheduler_current(scheduler)
    }

    pub fn scheduler_pending(&self, scheduler: SchedulerId) -> &[Occurrence] {
        self.engine.scheduler_pending(scheduler)
    }

    pub fn store_values(&self, store: StoreId) -> &[Value] {
        self.engine.store_values(store)
    }

    pub fn emit(
        &mut self,
        queue_id: QueueId,
        payload: Value,
    ) -> Result<ScheduleResult, EventError> {
        let direction = self
            .engine
            .queues
            .get(&queue_id)
            .map(|queue| queue.direction)
            .ok_or_else(|| {
                EventError::new(ErrorCode::E2309, self.current_sample()).queue(queue_id)
            })?;
        if direction == Direction::Input {
            return Err(EventError::new(ErrorCode::E2309, self.current_sample()).queue(queue_id));
        }
        self.engine
            .consume_mutation(queue_id, self.current_sample())?;
        let id = self
            .engine
            .allocate_event_id(queue_id, self.current_sample())?;
        let mut queue = self.engine.queues.remove(&queue_id).expect("known queue");
        let current_len = queue.current.len();
        let result = accept_current(
            self.engine,
            queue_id,
            &mut queue.sequence,
            queue.capacity,
            current_len,
            id,
            payload,
        );
        if let Ok((Some(occurrence), _)) = &result {
            insert_ordered(&mut queue.current, occurrence.clone());
            self.engine.trace.push(queue_id, occurrence.clone());
        }
        self.engine.queues.insert(queue_id, queue);
        result.map(|(_, disposition)| ScheduleResult { id, disposition })
    }

    pub fn schedule(
        &mut self,
        scheduler_id: SchedulerId,
        at: u64,
        payload: Value,
    ) -> Result<ScheduleResult, EventError> {
        self.engine
            .consume_mutation(self.scheduler_queue(scheduler_id)?, at)?;
        let id = self
            .engine
            .allocate_event_id(self.scheduler_queue(scheduler_id)?, at)?;
        let mut scheduler = self
            .engine
            .schedulers
            .remove(&scheduler_id)
            .expect("known scheduler");
        let result = schedule_on_scheduler(self.engine, &mut scheduler, id, at, payload);
        self.engine.schedulers.insert(scheduler_id, scheduler);
        result.map(|disposition| ScheduleResult { id, disposition })
    }

    pub fn cancel(&mut self, scheduler_id: SchedulerId, id: EventId) -> Result<bool, EventError> {
        self.engine
            .consume_mutation(self.scheduler_queue(scheduler_id)?, self.current_sample())?;
        let scheduler = self
            .engine
            .schedulers
            .get_mut(&scheduler_id)
            .expect("known scheduler");
        if let Some(index) = scheduler.pending.iter().position(|event| event.id == id) {
            scheduler.pending.remove(index);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn reschedule(
        &mut self,
        scheduler_id: SchedulerId,
        id: EventId,
        new_at: u64,
    ) -> Result<MutationResult, EventError> {
        self.engine
            .consume_mutation(self.scheduler_queue(scheduler_id)?, new_at)?;
        let mut scheduler = self
            .engine
            .schedulers
            .remove(&scheduler_id)
            .expect("known scheduler");
        let result = reschedule_on_scheduler(self.engine, &mut scheduler, id, new_at);
        self.engine.schedulers.insert(scheduler_id, scheduler);
        result.map(|disposition| MutationResult { id, disposition })
    }

    pub fn find(&self, scheduler_id: SchedulerId, id: EventId) -> Option<Occurrence> {
        self.engine
            .schedulers
            .get(&scheduler_id)
            .and_then(|scheduler| scheduler.pending.iter().find(|event| event.id == id))
            .cloned()
    }

    pub fn clear(&mut self, scheduler_id: SchedulerId) -> Result<u64, EventError> {
        self.engine
            .consume_mutation(self.scheduler_queue(scheduler_id)?, self.current_sample())?;
        let scheduler = self
            .engine
            .schedulers
            .get_mut(&scheduler_id)
            .expect("known scheduler");
        let count = scheduler.pending.len() as u64;
        scheduler.pending.clear();
        Ok(count)
    }

    pub fn store_get(&self, store: StoreId, index: u64) -> Result<Value, EventError> {
        self.engine
            .stores
            .get(&store)
            .and_then(|store| store.current.get(index as usize))
            .cloned()
            .ok_or_else(|| EventError::new(ErrorCode::E4010, self.current_sample()).at(index))
    }

    pub fn store_set(
        &mut self,
        store: StoreId,
        index: u64,
        value: Value,
    ) -> Result<Value, EventError> {
        if self
            .engine
            .stores
            .get(&store)
            .is_none_or(|store| index as usize >= store.current.len())
        {
            return Err(EventError::new(ErrorCode::E4010, self.current_sample()).at(index));
        }
        if self.engine.mutation_used >= self.engine.mutation_limit {
            return Err(EventError::new(ErrorCode::E4011, self.current_sample()).at(index));
        }
        self.engine.mutation_used += 1;
        let store = self.engine.stores.get_mut(&store).expect("validated store");
        store.current[index as usize] = value.clone();
        Ok(value)
    }

    pub fn apply(&mut self, operation: &Operation) -> Result<OperationResult, EventError> {
        match operation {
            Operation::Emit { queue, payload } => self
                .emit(*queue, payload.clone())
                .map(OperationResult::Schedule),
            Operation::Schedule {
                scheduler,
                at,
                payload,
            } => self
                .schedule(*scheduler, *at, payload.clone())
                .map(OperationResult::Schedule),
            Operation::Cancel { scheduler, id } => {
                self.cancel(*scheduler, *id).map(OperationResult::Bool)
            }
            Operation::Reschedule {
                scheduler,
                id,
                new_at,
            } => self
                .reschedule(*scheduler, *id, *new_at)
                .map(OperationResult::Mutation),
            Operation::Find { scheduler, id } => {
                Ok(OperationResult::Event(self.find(*scheduler, *id)))
            }
            Operation::Clear { scheduler } => self.clear(*scheduler).map(OperationResult::Count),
            Operation::StoreGet { store, index } => {
                self.store_get(*store, *index).map(OperationResult::Value)
            }
            Operation::StoreSet {
                store,
                index,
                value,
            } => self
                .store_set(*store, *index, value.clone())
                .map(OperationResult::Value),
            Operation::Fail => Err(EventError::new(ErrorCode::E4001, self.current_sample())),
        }
    }

    fn scheduler_queue(&self, scheduler: SchedulerId) -> Result<QueueId, EventError> {
        self.engine
            .schedulers
            .get(&scheduler)
            .map(|scheduler| scheduler.queue)
            .ok_or_else(|| EventError::new(ErrorCode::E2309, self.current_sample()))
    }

    fn commit(mut self) -> Result<(), EventError> {
        match self.engine.current_sample.checked_add(1) {
            Some(next) => {
                self.engine.current_sample = next;
                self.checkpoint = None;
                Ok(())
            }
            None => {
                let error = EventError::new(ErrorCode::E4002, self.current_sample());
                self.fail(error.clone());
                Err(error)
            }
        }
    }

    fn fail(&mut self, _error: EventError) {
        if let Some(checkpoint) = self.checkpoint.take() {
            *self.engine = checkpoint;
            self.engine.poisoned = true;
        }
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if let Some(checkpoint) = self.checkpoint.take() {
            *self.engine = checkpoint;
            self.engine.poisoned = true;
        }
    }
}

fn insert_ordered(events: &mut Vec<Occurrence>, occurrence: Occurrence) {
    let key = (occurrence.at, occurrence.sequence);
    let index = events.partition_point(|event| (event.at, event.sequence) <= key);
    events.insert(index, occurrence);
}

fn accept_current(
    engine: &mut EventEngine,
    queue: QueueId,
    sequence: &mut Cursor,
    capacity: usize,
    current_len: usize,
    id: EventId,
    payload: Value,
) -> Result<(Option<Occurrence>, Disposition), EventError> {
    if current_len >= capacity {
        let reason = PolicyReason::CurrentOverflow;
        let error = EventError::new(ErrorCode::E4009, engine.current_sample)
            .queue(queue)
            .at(engine.current_sample)
            .id(id)
            .capacity(capacity);
        return match engine.policies.get(queue, reason) {
            Policy::Reject | Policy::Clamp => Err(error),
            Policy::Drop => {
                engine
                    .report
                    .record(queue, reason, Policy::Drop, engine.current_sample);
                Ok((None, Disposition::Dropped { reason }))
            }
        };
    }
    let sequence_value = sequence.allocate().map_err(|code| {
        EventError::new(code, engine.current_sample)
            .queue(queue)
            .at(engine.current_sample)
            .id(id)
    })?;
    let occurrence = Occurrence {
        id,
        at: engine.current_sample,
        sequence: sequence_value,
        payload,
    };
    Ok((Some(occurrence), Disposition::Current))
}

fn schedule_on_scheduler(
    engine: &mut EventEngine,
    scheduler: &mut Scheduler,
    id: EventId,
    at: u64,
    payload: Value,
) -> Result<Disposition, EventError> {
    let mut actual_at = at;
    let mut clamped = None;
    if at < engine.current_sample {
        let reason = PolicyReason::Late;
        match engine.policies.get(scheduler.queue, reason) {
            Policy::Reject => {
                return Err(EventError::new(ErrorCode::E4007, engine.current_sample)
                    .queue(scheduler.queue)
                    .at(at)
                    .id(id));
            }
            Policy::Clamp => {
                actual_at = engine.current_sample;
                clamped = Some((reason, at));
                engine.report.record(
                    scheduler.queue,
                    reason,
                    Policy::Clamp,
                    engine.current_sample,
                );
            }
            Policy::Drop => {
                engine
                    .report
                    .record(scheduler.queue, reason, Policy::Drop, engine.current_sample);
                return Ok(Disposition::Dropped { reason });
            }
        }
    }
    if actual_at == engine.current_sample {
        let current_len = scheduler.current.len();
        if current_len >= scheduler.capacity {
            let reason = PolicyReason::CurrentOverflow;
            match engine.policies.get(scheduler.queue, reason) {
                Policy::Reject | Policy::Clamp => {
                    return Err(EventError::new(ErrorCode::E4009, engine.current_sample)
                        .queue(scheduler.queue)
                        .at(at)
                        .id(id)
                        .capacity(scheduler.capacity));
                }
                Policy::Drop => {
                    engine.report.record(
                        scheduler.queue,
                        reason,
                        Policy::Drop,
                        engine.current_sample,
                    );
                    return Ok(Disposition::Dropped { reason });
                }
            }
        }
        let sequence = scheduler.sequence.allocate().map_err(|code| {
            EventError::new(code, engine.current_sample)
                .queue(scheduler.queue)
                .at(at)
                .id(id)
        })?;
        let occurrence = Occurrence {
            id,
            at: actual_at,
            sequence,
            payload,
        };
        insert_ordered(&mut scheduler.current, occurrence.clone());
        engine.trace.push(scheduler.queue, occurrence);
        return Ok(
            clamped.map_or(Disposition::Current, |(reason, original_at)| {
                Disposition::Clamped {
                    reason,
                    original_at,
                }
            }),
        );
    }
    if scheduler.pending.len() >= scheduler.capacity {
        let reason = PolicyReason::PendingOverflow;
        match engine.policies.get(scheduler.queue, reason) {
            Policy::Reject | Policy::Clamp => {
                return Err(EventError::new(ErrorCode::E4009, engine.current_sample)
                    .queue(scheduler.queue)
                    .at(at)
                    .id(id)
                    .capacity(scheduler.capacity));
            }
            Policy::Drop => {
                engine
                    .report
                    .record(scheduler.queue, reason, Policy::Drop, engine.current_sample);
                return Ok(Disposition::Dropped { reason });
            }
        }
    }
    let sequence = scheduler.sequence.allocate().map_err(|code| {
        EventError::new(code, engine.current_sample)
            .queue(scheduler.queue)
            .at(at)
            .id(id)
    })?;
    insert_ordered(
        &mut scheduler.pending,
        Occurrence {
            id,
            at: actual_at,
            sequence,
            payload,
        },
    );
    Ok(Disposition::Pending)
}

fn reschedule_on_scheduler(
    engine: &mut EventEngine,
    scheduler: &mut Scheduler,
    id: EventId,
    new_at: u64,
) -> Result<Disposition, EventError> {
    let Some(index) = scheduler.pending.iter().position(|event| event.id == id) else {
        return Ok(Disposition::Missing);
    };
    let original = scheduler.pending[index].clone();
    let mut actual_at = new_at;
    let mut clamped = None;
    if new_at < engine.current_sample {
        let reason = PolicyReason::Late;
        match engine.policies.get(scheduler.queue, reason) {
            Policy::Reject => {
                return Err(EventError::new(ErrorCode::E4007, engine.current_sample)
                    .queue(scheduler.queue)
                    .at(new_at)
                    .id(id));
            }
            Policy::Clamp => {
                actual_at = engine.current_sample;
                clamped = Some((reason, new_at));
                engine.report.record(
                    scheduler.queue,
                    reason,
                    Policy::Clamp,
                    engine.current_sample,
                );
            }
            Policy::Drop => {
                engine
                    .report
                    .record(scheduler.queue, reason, Policy::Drop, engine.current_sample);
                return Ok(Disposition::Dropped { reason });
            }
        }
    }
    if actual_at == engine.current_sample && scheduler.current.len() >= scheduler.capacity {
        let reason = PolicyReason::CurrentOverflow;
        match engine.policies.get(scheduler.queue, reason) {
            Policy::Reject | Policy::Clamp => {
                return Err(EventError::new(ErrorCode::E4009, engine.current_sample)
                    .queue(scheduler.queue)
                    .at(new_at)
                    .id(id)
                    .capacity(scheduler.capacity));
            }
            Policy::Drop => {
                engine
                    .report
                    .record(scheduler.queue, reason, Policy::Drop, engine.current_sample);
                return Ok(Disposition::Dropped { reason });
            }
        }
    }
    let sequence = scheduler.sequence.allocate().map_err(|code| {
        EventError::new(code, engine.current_sample)
            .queue(scheduler.queue)
            .at(new_at)
            .id(id)
    })?;
    scheduler.pending.remove(index);
    let occurrence = Occurrence {
        id,
        at: actual_at,
        sequence,
        payload: original.payload,
    };
    if actual_at == engine.current_sample {
        insert_ordered(&mut scheduler.current, occurrence.clone());
        engine.trace.push(scheduler.queue, occurrence);
    } else {
        insert_ordered(&mut scheduler.pending, occurrence);
    }
    Ok(clamped.map_or(
        if actual_at == engine.current_sample {
            Disposition::Current
        } else {
            Disposition::Pending
        },
        |(reason, original_at)| Disposition::Clamped {
            reason,
            original_at,
        },
    ))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    Emit {
        queue: QueueId,
        payload: Value,
    },
    Schedule {
        scheduler: SchedulerId,
        at: u64,
        payload: Value,
    },
    Cancel {
        scheduler: SchedulerId,
        id: EventId,
    },
    Reschedule {
        scheduler: SchedulerId,
        id: EventId,
        new_at: u64,
    },
    Find {
        scheduler: SchedulerId,
        id: EventId,
    },
    Clear {
        scheduler: SchedulerId,
    },
    StoreGet {
        store: StoreId,
        index: u64,
    },
    StoreSet {
        store: StoreId,
        index: u64,
        value: Value,
    },
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OperationResult {
    Schedule(ScheduleResult),
    Mutation(MutationResult),
    Bool(bool),
    Event(Option<Occurrence>),
    Count(u64),
    Value(Value),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeMatchError {
    TypeMismatch,
    NonExhaustive,
}

pub fn select_variant<'a>(
    value: &'a Value,
    type_id: u32,
    constructors: &[u32],
) -> Result<(u32, &'a [Value]), RuntimeMatchError> {
    let Value::Variant {
        type_id: actual_type,
        variant_id,
        fields,
    } = value
    else {
        return Err(RuntimeMatchError::TypeMismatch);
    };
    if *actual_type != type_id {
        return Err(RuntimeMatchError::TypeMismatch);
    }
    if !constructors.contains(variant_id) {
        return Err(RuntimeMatchError::NonExhaustive);
    }
    Ok((*variant_id, fields))
}

pub fn fold_seq<A>(values: &[Value], initial: A, reducer: impl FnMut(A, &Value) -> A) -> A {
    let snapshot = values.to_vec();
    snapshot.iter().fold(initial, reducer)
}

pub fn fold_events<A>(
    events: &[Occurrence],
    initial: A,
    reducer: impl FnMut(A, &Occurrence) -> A,
) -> A {
    let snapshot = events.to_vec();
    snapshot.iter().fold(initial, reducer)
}

pub fn each_seq(values: &[Value], mut body: impl FnMut(&Value)) {
    let snapshot = values.to_vec();
    for value in &snapshot {
        body(value);
    }
}

pub fn each_events(events: &[Occurrence], mut body: impl FnMut(&Occurrence)) {
    let snapshot = events.to_vec();
    for event in &snapshot {
        body(event);
    }
}
