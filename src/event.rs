use std::{error::Error, fmt};

use crate::diagnostic::ErrorCode;
use crate::sema::{
    BATCH_HEADER_BYTES, CURSOR_BYTES, EMIT_RESULT_BYTES, REPORT_COUNTER_BYTES,
    REPORT_FIRST_AFFECTED_BYTES, SCHEDULER_HEADER_BYTES, TRACE_METADATA_BYTES, align_up,
};

pub const EVENT_RESULT_LEAVES: usize = 5;
pub const EVENT_METADATA_LEAVES: usize = 3;
pub const DISPOSITION_PENDING: u64 = 0;
pub const DISPOSITION_CURRENT: u64 = 1;
pub const DISPOSITION_CLAMPED: u64 = 2;
pub const DISPOSITION_DROPPED: u64 = 3;
pub const DISPOSITION_MISSING: u64 = 4;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct QueueId(u32);

impl QueueId {
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventDirection {
    Input,
    Output,
    Internal,
    Scheduler,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventScalarType {
    Sig,
    Sig64,
    U64,
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventScalar {
    Sig(u32),
    Sig64(u64),
    U64(u64),
    Bool(bool),
}

impl EventScalar {
    pub const fn ty(self) -> EventScalarType {
        match self {
            Self::Sig(_) => EventScalarType::Sig,
            Self::Sig64(_) => EventScalarType::Sig64,
            Self::U64(_) => EventScalarType::U64,
            Self::Bool(_) => EventScalarType::Bool,
        }
    }

    pub const fn sig(value: f32) -> Self {
        Self::Sig(value.to_bits())
    }

    pub const fn sig64(value: f64) -> Self {
        Self::Sig64(value.to_bits())
    }

    pub const fn zero(ty: EventScalarType) -> Self {
        match ty {
            EventScalarType::Sig => Self::Sig(0),
            EventScalarType::Sig64 => Self::Sig64(0),
            EventScalarType::U64 => Self::U64(0),
            EventScalarType::Bool => Self::Bool(false),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventStreamDescriptor {
    pub id: QueueId,
    pub name: String,
    pub direction: EventDirection,
    pub capacity: u64,
    pub payload_layout_bytes: usize,
    pub payload_leaves: Vec<EventScalarType>,
}

impl EventStreamDescriptor {
    pub fn leaves_per_event(&self) -> usize {
        EVENT_METADATA_LEAVES + self.payload_leaves.len()
    }

    pub fn leaf_types(&self) -> impl Iterator<Item = EventScalarType> + '_ {
        [EventScalarType::U64; EVENT_METADATA_LEAVES]
            .into_iter()
            .chain(self.payload_leaves.iter().copied())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventLoopDescriptor {
    pub control: usize,
    pub stream: usize,
    pub capacity: u64,
    pub leaves_per_event: usize,
    pub leaf_types: Vec<EventScalarType>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventPolicyReason {
    Late,
    OutOfOrder,
    CurrentOverflow,
    PendingOverflow,
}

impl EventPolicyReason {
    pub const ALL: [Self; 4] = [
        Self::Late,
        Self::OutOfOrder,
        Self::CurrentOverflow,
        Self::PendingOverflow,
    ];

    pub const fn tag(self) -> u64 {
        match self {
            Self::Late => 0,
            Self::OutOfOrder => 1,
            Self::CurrentOverflow => 2,
            Self::PendingOverflow => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventPolicy {
    Reject,
    Clamp,
    Drop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventPolicyEntry {
    pub queue: QueueId,
    pub reason: EventPolicyReason,
    pub policy: EventPolicy,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventConfig {
    pub max_event_mutations_per_frame: u64,
    pub policies: Vec<EventPolicyEntry>,
    pub trace_capacity: Option<usize>,
}

impl Default for EventConfig {
    fn default() -> Self {
        Self {
            max_event_mutations_per_frame: u64::MAX,
            policies: Vec::new(),
            trace_capacity: None,
        }
    }
}

pub fn validate_event_config(
    descriptors: &[EventStreamDescriptor],
    config: &EventConfig,
) -> Result<(), EventConfigError> {
    for (index, entry) in config.policies.iter().enumerate() {
        if config.policies[..index]
            .iter()
            .any(|prior| prior.queue == entry.queue && prior.reason == entry.reason)
        {
            return Err(EventConfigError::DuplicatePolicy {
                queue: entry.queue,
                reason: entry.reason,
            });
        }
        if entry.policy == EventPolicy::Clamp
            && !matches!(
                entry.reason,
                EventPolicyReason::Late | EventPolicyReason::OutOfOrder
            )
        {
            return Err(EventConfigError::InvalidPolicy {
                queue: entry.queue,
                reason: entry.reason,
                policy: entry.policy,
            });
        }
        if !descriptors
            .iter()
            .any(|descriptor| descriptor.id == entry.queue)
        {
            return Err(EventConfigError::UnknownQueue(entry.queue));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventConfigError {
    UnknownQueue(QueueId),
    DuplicatePolicy {
        queue: QueueId,
        reason: EventPolicyReason,
    },
    InvalidPolicy {
        queue: QueueId,
        reason: EventPolicyReason,
        policy: EventPolicy,
    },
    SizeOverflow,
    InvalidQueue(QueueId),
    InvalidLoop(usize),
    UnsupportedExecutor,
}

impl fmt::Display for EventConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid event configuration: {self:?}")
    }
}

impl Error for EventConfigError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventError {
    Direction {
        operation: Option<usize>,
        queue: QueueId,
        sample_index: u64,
    },
    Payload {
        queue: QueueId,
        sample_index: u64,
    },
    Rejected {
        operation: Option<usize>,
        queue: QueueId,
        reason: EventPolicyReason,
        policy: EventPolicy,
        at: u64,
        id: Option<u64>,
        capacity: Option<u64>,
        sample_index: u64,
    },
    MutationLimit {
        operation: Option<usize>,
        queue: Option<QueueId>,
        at: u64,
        sample_index: u64,
    },
    IdentityExhausted {
        operation: Option<usize>,
        queue: QueueId,
        at: u64,
        id: Option<u64>,
        sequence: bool,
        sample_index: u64,
    },
    UnsupportedExecutor {
        sample_index: u64,
    },
}

impl EventError {
    pub const fn code(self) -> ErrorCode {
        match self {
            Self::Direction { .. } | Self::Payload { .. } => ErrorCode::EventDirectionMismatch,
            Self::Rejected { reason, .. } => match reason {
                EventPolicyReason::Late => ErrorCode::LateEvent,
                EventPolicyReason::OutOfOrder => ErrorCode::OutOfOrderEvent,
                EventPolicyReason::CurrentOverflow | EventPolicyReason::PendingOverflow => {
                    ErrorCode::EventCapacity
                }
            },
            Self::MutationLimit { .. } => ErrorCode::MutationLimit,
            Self::IdentityExhausted { .. } => ErrorCode::EventIdentityExhausted,
            Self::UnsupportedExecutor { .. } => ErrorCode::EventConfiguration,
        }
    }

    pub const fn operation(self) -> Option<usize> {
        match self {
            Self::Direction { operation, .. }
            | Self::Rejected { operation, .. }
            | Self::MutationLimit { operation, .. }
            | Self::IdentityExhausted { operation, .. } => operation,
            Self::Payload { .. } | Self::UnsupportedExecutor { .. } => None,
        }
    }

    pub const fn sample_index(self) -> u64 {
        match self {
            Self::Direction { sample_index, .. }
            | Self::Payload { sample_index, .. }
            | Self::Rejected { sample_index, .. }
            | Self::MutationLimit { sample_index, .. }
            | Self::IdentityExhausted { sample_index, .. }
            | Self::UnsupportedExecutor { sample_index } => sample_index,
        }
    }
}

impl fmt::Display for EventError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Direction { queue, .. } => write!(
                formatter,
                "event direction mismatch on queue {}",
                queue.index()
            ),
            Self::Payload { queue, .. } => write!(
                formatter,
                "event payload mismatch on queue {}",
                queue.index()
            ),
            Self::Rejected {
                queue,
                reason,
                at,
                capacity,
                ..
            } => {
                let reason_label = match reason {
                    EventPolicyReason::Late => "late",
                    EventPolicyReason::OutOfOrder => "out-of-order",
                    EventPolicyReason::CurrentOverflow => "current capacity",
                    EventPolicyReason::PendingOverflow => "pending capacity",
                };
                write!(
                    formatter,
                    "event on queue {} rejected by {reason_label} policy at {at}",
                    queue.index()
                )?;
                if let Some(capacity) = capacity {
                    write!(formatter, " (capacity {capacity})")?;
                }
                Ok(())
            }
            Self::MutationLimit { queue, at, .. } => {
                write!(formatter, "event mutation budget exceeded at {at}")?;
                if let Some(queue) = queue {
                    write!(formatter, " on queue {}", queue.index())?;
                }
                Ok(())
            }
            Self::IdentityExhausted {
                queue, sequence, ..
            } => write!(
                formatter,
                "event {} exhausted on queue {}",
                if *sequence { "sequence" } else { "identity" },
                queue.index()
            ),
            Self::UnsupportedExecutor { .. } => {
                write!(formatter, "event operation is unsupported by this executor")
            }
        }
    }
}

impl Error for EventError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventFrameError {
    pub error: EventError,
    pub pre_dispatch: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EventCursor {
    pub next: u64,
    pub exhausted: bool,
}

impl EventCursor {
    fn allocate(&mut self) -> Option<u64> {
        if self.exhausted {
            return None;
        }
        let value = self.next;
        if self.next == u64::MAX {
            self.exhausted = true;
        } else {
            self.next += 1;
        }
        Some(value)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EventPolicyCounters {
    pub clamped_count: u64,
    pub dropped_count: u64,
    pub counter_overflow: bool,
}

impl EventPolicyCounters {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn increment(&mut self, policy: EventPolicy) {
        let counter = match policy {
            EventPolicy::Clamp => &mut self.clamped_count,
            EventPolicy::Drop => &mut self.dropped_count,
            EventPolicy::Reject => return,
        };
        if *counter == u64::MAX {
            self.counter_overflow = true;
        } else {
            *counter += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventAffected {
    pub sample_index: u64,
    pub queue: QueueId,
    pub reason: EventPolicyReason,
    pub policy: EventPolicy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventReportEntry {
    pub queue: QueueId,
    pub reason: EventPolicyReason,
    pub policy: EventPolicy,
    pub counters: EventPolicyCounters,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EventReport {
    entries: Vec<EventReportEntry>,
    first_affected: Option<EventAffected>,
}

impl EventReport {
    pub fn entries(&self) -> &[EventReportEntry] {
        &self.entries
    }

    pub const fn first_affected(&self) -> Option<EventAffected> {
        self.first_affected
    }

    pub fn get(&self, queue: QueueId, reason: EventPolicyReason) -> Option<&EventReportEntry> {
        self.entries
            .iter()
            .find(|entry| entry.queue == queue && entry.reason == reason)
    }

    fn record(
        &mut self,
        queue: QueueId,
        reason: EventPolicyReason,
        policy: EventPolicy,
        sample_index: u64,
    ) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.queue == queue && entry.reason == reason)
        {
            entry.counters.increment(policy);
        }
        if self.first_affected.is_none() {
            self.first_affected = Some(EventAffected {
                sample_index,
                queue,
                reason,
                policy,
            });
        }
    }

    fn reset(&mut self) {
        for entry in &mut self.entries {
            entry.counters.clear();
        }
        self.first_affected = None;
    }

    fn assign(&mut self, other: &Self) {
        self.entries.clone_from_slice(&other.entries);
        self.first_affected = other.first_affected;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventTraceRecord {
    pub queue: QueueId,
    pub id: u64,
    pub at: u64,
    pub sequence: u64,
    payload: Vec<EventScalar>,
    payload_len: usize,
}

impl EventTraceRecord {
    pub fn payload(&self) -> &[EventScalar] {
        &self.payload[..self.payload_len]
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct TraceCursor {
    omitted_count: u64,
    first_omitted_sample: Option<u64>,
    overflow: bool,
    counter_overflow: bool,
}

fn fallible_vec_with_capacity<T>(len: usize) -> Result<Vec<T>, EventConfigError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(len)
        .map_err(|_| EventConfigError::SizeOverflow)?;
    Ok(values)
}

fn fallible_filled_vec<T: Copy>(len: usize, value: T) -> Result<Vec<T>, EventConfigError> {
    let mut values = fallible_vec_with_capacity(len)?;
    values.resize(len, value);
    Ok(values)
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventTrace {
    records: Vec<EventTraceRecord>,
    records_len: usize,
    enabled: bool,
    capacity: usize,
    maximum_payload_leaves: usize,
    cursor: TraceCursor,
}

impl EventTrace {
    fn new(
        config: &EventConfig,
        descriptors: &[EventStreamDescriptor],
    ) -> Result<Self, EventConfigError> {
        let enabled = config.trace_capacity.is_some();
        let capacity = config.trace_capacity.unwrap_or(0);
        let maximum_payload_leaves = descriptors
            .iter()
            .map(|descriptor| descriptor.payload_leaves.len())
            .max()
            .unwrap_or(0);
        let mut records = fallible_vec_with_capacity(capacity)?;
        for _ in 0..capacity {
            records.push(EventTraceRecord {
                queue: QueueId::new(0),
                id: 0,
                at: 0,
                sequence: 0,
                payload: fallible_filled_vec(maximum_payload_leaves, EventScalar::U64(0))?,
                payload_len: 0,
            });
        }
        Ok(Self {
            records,
            records_len: 0,
            enabled,
            capacity,
            maximum_payload_leaves,
            cursor: TraceCursor::default(),
        })
    }

    pub fn records(&self) -> &[EventTraceRecord] {
        &self.records[..self.records_len]
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub const fn overflow(&self) -> bool {
        self.cursor.overflow
    }

    pub const fn omitted_count(&self) -> u64 {
        self.cursor.omitted_count
    }

    pub const fn first_omitted_sample(&self) -> Option<u64> {
        self.cursor.first_omitted_sample
    }

    pub const fn counter_overflow(&self) -> bool {
        self.cursor.counter_overflow
    }

    fn push(&mut self, queue: QueueId, id: u64, at: u64, sequence: u64, payload: &[EventScalar]) {
        if !self.enabled {
            return;
        }
        if self.records_len < self.capacity {
            let record = &mut self.records[self.records_len];
            record.queue = queue;
            record.id = id;
            record.at = at;
            record.sequence = sequence;
            debug_assert!(payload.len() <= self.maximum_payload_leaves);
            record.payload[..payload.len()].copy_from_slice(payload);
            record.payload_len = payload.len();
            self.records_len += 1;
            return;
        }
        self.cursor.overflow = true;
        if self.cursor.omitted_count == u64::MAX {
            self.cursor.counter_overflow = true;
        } else {
            self.cursor.omitted_count += 1;
        }
        if self.cursor.first_omitted_sample.is_none() {
            self.cursor.first_omitted_sample = Some(at);
        }
    }

    fn checkpoint(&self) -> (usize, TraceCursor) {
        (self.records_len, self.cursor)
    }

    fn rollback(&mut self, checkpoint: (usize, TraceCursor)) {
        self.records_len = checkpoint.0;
        self.cursor = checkpoint.1;
    }

    fn reset(&mut self) {
        self.records_len = 0;
        self.cursor = TraceCursor::default();
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostDisposition {
    Accepted,
    Clamped {
        reason: EventPolicyReason,
        original_at: u64,
    },
    Dropped {
        reason: EventPolicyReason,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct HostClassification {
    at: u64,
    disposition: HostDisposition,
    prior_clamp: Option<EventPolicyReason>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostEvent {
    pub queue: QueueId,
    pub at: u64,
    pub payload: Vec<EventScalar>,
    ordinal: u64,
    classification: Option<HostClassification>,
    staged_previous: Option<HostClassification>,
    staged: bool,
    dispatched: bool,
}

impl HostEvent {
    pub const fn ordinal(&self) -> u64 {
        self.ordinal
    }

    pub const fn dispatched(&self) -> bool {
        self.dispatched
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfflineEventInput {
    events: Vec<HostEvent>,
    next_ordinal: u64,
}

impl OfflineEventInput {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            events: Vec::with_capacity(capacity),
            next_ordinal: 0,
        }
    }

    pub fn push(&mut self, queue: QueueId, at: u64, payload: Vec<EventScalar>) -> Option<u64> {
        let ordinal = self.next_ordinal;
        self.next_ordinal = self.next_ordinal.checked_add(1)?;
        self.events.push(HostEvent {
            queue,
            at,
            payload,
            ordinal,
            classification: None,
            staged_previous: None,
            staged: false,
            dispatched: false,
        });
        Some(ordinal)
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn has_undispatched(&self) -> bool {
        self.events.iter().any(|event| !event.dispatched)
    }

    pub fn events(&self) -> &[HostEvent] {
        &self.events
    }

    pub fn reset(&mut self) {
        for event in &mut self.events {
            event.classification = None;
            event.staged_previous = None;
            event.staged = false;
            event.dispatched = false;
        }
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.next_ordinal = 0;
    }

    fn rollback_staging(&mut self) {
        for event in &mut self.events {
            if event.staged {
                event.classification = event.staged_previous;
                event.staged_previous = None;
                event.staged = false;
            }
        }
    }

    fn commit_staging(&mut self) {
        for event in &mut self.events {
            event.staged_previous = None;
            event.staged = false;
        }
    }
}

#[derive(Clone, Debug)]
struct EventBatch {
    len: usize,
    sequence: EventCursor,
    values: Vec<EventScalar>,
    pending_len: usize,
    pending_values: Vec<EventScalar>,
}

#[derive(Clone, Debug)]
struct EventBatchCheckpoint {
    len: usize,
    sequence: EventCursor,
    values: Vec<EventScalar>,
    pending_len: usize,
    pending_values: Vec<EventScalar>,
}

#[derive(Clone, Debug)]
struct EventLoop {
    stream: usize,
    len: usize,
    values: Vec<EventScalar>,
}

#[derive(Clone, Debug)]
pub struct EventState {
    descriptors: Vec<EventStreamDescriptor>,
    streams: Vec<EventBatch>,
    checkpoints: Vec<EventBatchCheckpoint>,
    stream_touched: Vec<bool>,
    queue_map: Vec<(QueueId, usize)>,
    event_cursor: EventCursor,
    event_cursor_checkpoint: EventCursor,
    watermarks: Vec<Option<u64>>,
    watermarks_checkpoint: Vec<Option<u64>>,
    staging_watermarks: Vec<Option<u64>>,
    staging_counts: Vec<usize>,
    report: EventReport,
    report_checkpoint: EventReport,
    trace: EventTrace,
    trace_checkpoint: (usize, TraceCursor),
    emit_payloads: Vec<Vec<EventScalar>>,
    emit_results: Vec<[u64; EVENT_RESULT_LEAVES]>,
    dispatch_payload: Vec<EventScalar>,
    loops: Vec<(usize, EventLoop)>,
    mutation_limit: u64,
    mutation_used: u64,
}

impl EventState {
    pub fn new(
        descriptors: &[EventStreamDescriptor],
        emit_payloads: &[Vec<EventScalarType>],
        loops: &[EventLoopDescriptor],
        config: &EventConfig,
    ) -> Result<Self, EventConfigError> {
        validate_event_config(descriptors, config)?;
        let mut queue_map = descriptors
            .iter()
            .enumerate()
            .map(|(index, descriptor)| (descriptor.id, index))
            .collect::<Vec<_>>();
        queue_map.sort_by_key(|entry| entry.0);
        if queue_map
            .windows(2)
            .any(|window| window[0].0 == window[1].0)
        {
            let duplicate = queue_map
                .windows(2)
                .find(|window| window[0].0 == window[1].0)
                .map_or(QueueId::new(0), |window| window[0].0);
            return Err(EventConfigError::InvalidQueue(duplicate));
        }

        let mut report = EventReport {
            entries: descriptors
                .iter()
                .flat_map(|descriptor| {
                    EventPolicyReason::ALL
                        .into_iter()
                        .map(|reason| EventReportEntry {
                            queue: descriptor.id,
                            reason,
                            policy: EventPolicy::Reject,
                            counters: EventPolicyCounters::default(),
                        })
                })
                .collect(),
            first_affected: None,
        };
        for entry in &config.policies {
            let Some(report_entry) = report.entries.iter_mut().find(|candidate| {
                candidate.queue == entry.queue && candidate.reason == entry.reason
            }) else {
                return Err(EventConfigError::UnknownQueue(entry.queue));
            };
            report_entry.policy = entry.policy;
        }

        let mut streams = Vec::new();
        streams
            .try_reserve_exact(descriptors.len())
            .map_err(|_| EventConfigError::SizeOverflow)?;
        for descriptor in descriptors {
            let capacity =
                usize::try_from(descriptor.capacity).map_err(|_| EventConfigError::SizeOverflow)?;
            let leaves = capacity
                .checked_mul(descriptor.leaves_per_event())
                .ok_or(EventConfigError::SizeOverflow)?;
            let mut values = fallible_vec_with_capacity(leaves)?;
            for _ in 0..capacity {
                values.extend(descriptor.leaf_types().map(EventScalar::zero));
            }
            let pending_values = if descriptor.direction == EventDirection::Scheduler {
                let mut pending = fallible_vec_with_capacity(leaves)?;
                pending.extend_from_slice(&values);
                pending
            } else {
                Vec::new()
            };
            streams.push(EventBatch {
                len: 0,
                sequence: EventCursor::default(),
                values,
                pending_len: 0,
                pending_values,
            });
        }

        let mut checkpoints = Vec::new();
        checkpoints
            .try_reserve_exact(streams.len())
            .map_err(|_| EventConfigError::SizeOverflow)?;
        for stream in &streams {
            let mut values = fallible_vec_with_capacity(stream.values.len())?;
            values.extend_from_slice(&stream.values);
            let mut pending_values = fallible_vec_with_capacity(stream.pending_values.len())?;
            pending_values.extend_from_slice(&stream.pending_values);
            checkpoints.push(EventBatchCheckpoint {
                len: 0,
                sequence: EventCursor::default(),
                values,
                pending_len: 0,
                pending_values,
            });
        }

        let mut emit_payload_values = Vec::new();
        emit_payload_values
            .try_reserve_exact(emit_payloads.len())
            .map_err(|_| EventConfigError::SizeOverflow)?;
        for payload in emit_payloads {
            let mut values = fallible_vec_with_capacity(payload.len())?;
            values.extend(payload.iter().copied().map(EventScalar::zero));
            emit_payload_values.push(values);
        }

        let mut loop_entries = Vec::new();
        loop_entries
            .try_reserve_exact(loops.len())
            .map_err(|_| EventConfigError::SizeOverflow)?;
        for descriptor in loops {
            let stream_descriptor = descriptors
                .get(descriptor.stream)
                .ok_or(EventConfigError::InvalidLoop(descriptor.control))?;
            if descriptor.leaves_per_event != descriptor.leaf_types.len()
                || descriptor.leaves_per_event != stream_descriptor.leaves_per_event()
                || descriptor.capacity != stream_descriptor.capacity
                || descriptor.leaf_types != stream_descriptor.leaf_types().collect::<Vec<_>>()
            {
                return Err(EventConfigError::InvalidLoop(descriptor.control));
            }
            let capacity =
                usize::try_from(descriptor.capacity).map_err(|_| EventConfigError::SizeOverflow)?;
            let length = capacity
                .checked_mul(descriptor.leaves_per_event)
                .ok_or(EventConfigError::SizeOverflow)?;
            let mut values = fallible_vec_with_capacity(length)?;
            for _ in 0..capacity {
                values.extend(descriptor.leaf_types.iter().copied().map(EventScalar::zero));
            }
            loop_entries.push((
                descriptor.control,
                EventLoop {
                    stream: descriptor.stream,
                    len: 0,
                    values,
                },
            ));
        }
        loop_entries.sort_by_key(|entry| entry.0);
        if loop_entries
            .windows(2)
            .any(|window| window[0].0 == window[1].0)
        {
            let duplicate = loop_entries
                .windows(2)
                .find(|window| window[0].0 == window[1].0)
                .map_or(0, |window| window[0].0);
            return Err(EventConfigError::InvalidLoop(duplicate));
        }

        let input_count = descriptors
            .iter()
            .filter(|descriptor| descriptor.direction == EventDirection::Input)
            .count();
        let trace = EventTrace::new(config, descriptors)?;
        Ok(Self {
            descriptors: descriptors.to_vec(),
            streams,
            checkpoints,
            stream_touched: vec![false; descriptors.len()],
            queue_map,
            event_cursor: EventCursor::default(),
            event_cursor_checkpoint: EventCursor::default(),
            watermarks: vec![None; input_count],
            watermarks_checkpoint: vec![None; input_count],
            staging_watermarks: vec![None; input_count],
            staging_counts: vec![0; descriptors.len()],
            report_checkpoint: report.clone(),
            report,
            trace,
            trace_checkpoint: (0, TraceCursor::default()),
            emit_payloads: emit_payload_values,
            emit_results: vec![[0; EVENT_RESULT_LEAVES]; emit_payloads.len()],
            dispatch_payload: descriptors
                .iter()
                .max_by_key(|descriptor| descriptor.payload_leaves.len())
                .map(|descriptor| {
                    descriptor
                        .payload_leaves
                        .iter()
                        .copied()
                        .map(EventScalar::zero)
                        .collect()
                })
                .unwrap_or_default(),
            loops: loop_entries,
            mutation_limit: config.max_event_mutations_per_frame,
            mutation_used: 0,
        })
    }

    pub fn descriptors(&self) -> &[EventStreamDescriptor] {
        &self.descriptors
    }

    pub fn manifest(&self) -> impl Iterator<Item = &EventStreamDescriptor> {
        self.descriptors.iter().filter(|descriptor| {
            matches!(
                descriptor.direction,
                EventDirection::Input | EventDirection::Output
            )
        })
    }

    pub const fn mutation_used(&self) -> u64 {
        self.mutation_used
    }

    pub const fn report(&self) -> &EventReport {
        &self.report
    }

    pub const fn trace(&self) -> &EventTrace {
        &self.trace
    }

    pub fn current_values(&self, stream: usize) -> &[EventScalar] {
        let batch = &self.streams[stream];
        let leaves = self.descriptors[stream].leaves_per_event();
        &batch.values[..batch.len * leaves]
    }

    pub fn current_len(&self, stream: usize) -> usize {
        self.streams[stream].len
    }

    pub fn scheduler_pending_values(&self, scheduler: usize) -> &[EventScalar] {
        let batch = &self.streams[scheduler];
        let leaves = self.descriptors[scheduler].leaves_per_event();
        &batch.pending_values[..batch.pending_len * leaves]
    }

    pub fn scheduler_pending_len(&self, scheduler: usize) -> usize {
        self.streams[scheduler].pending_len
    }

    fn queue_slot(&self, queue: QueueId) -> Option<usize> {
        self.queue_map
            .binary_search_by_key(&queue, |entry| entry.0)
            .ok()
            .map(|position| self.queue_map[position].1)
    }

    fn watermark_slot(&self, stream: usize) -> Option<usize> {
        if self.descriptors[stream].direction != EventDirection::Input {
            return None;
        }
        Some(
            self.descriptors[..stream]
                .iter()
                .filter(|descriptor| descriptor.direction == EventDirection::Input)
                .count(),
        )
    }

    fn policy(&self, queue: QueueId, reason: EventPolicyReason) -> EventPolicy {
        self.report
            .get(queue, reason)
            .map_or(EventPolicy::Reject, |entry| entry.policy)
    }

    #[allow(clippy::too_many_arguments)]
    fn reject(
        operation: Option<usize>,
        queue: QueueId,
        reason: EventPolicyReason,
        policy: EventPolicy,
        at: u64,
        id: Option<u64>,
        capacity: Option<u64>,
        sample_index: u64,
    ) -> EventError {
        EventError::Rejected {
            operation,
            queue,
            reason,
            policy,
            at,
            id,
            capacity,
            sample_index,
        }
    }

    fn consume_mutation(
        &mut self,
        operation: Option<usize>,
        queue: Option<QueueId>,
        at: u64,
        sample_index: u64,
    ) -> Result<(), EventError> {
        if self.mutation_used >= self.mutation_limit {
            return Err(EventError::MutationLimit {
                operation,
                queue,
                at,
                sample_index,
            });
        }
        self.mutation_used += 1;
        Ok(())
    }

    pub fn consume_store_mutation(
        &mut self,
        operation: usize,
        at: u64,
        sample_index: u64,
    ) -> Result<(), EventError> {
        self.consume_mutation(Some(operation), None, at, sample_index)
    }

    fn checkpoint_stream(&mut self, stream: usize) {
        if self.stream_touched[stream] {
            return;
        }
        let checkpoint = &mut self.checkpoints[stream];
        checkpoint.len = self.streams[stream].len;
        checkpoint.sequence = self.streams[stream].sequence;
        checkpoint
            .values
            .clone_from_slice(&self.streams[stream].values);
        checkpoint.pending_len = self.streams[stream].pending_len;
        checkpoint
            .pending_values
            .clone_from_slice(&self.streams[stream].pending_values);
        self.stream_touched[stream] = true;
    }

    fn checkpoint_global(&mut self) {
        self.event_cursor_checkpoint = self.event_cursor;
        self.watermarks_checkpoint
            .clone_from_slice(&self.watermarks);
        self.report_checkpoint.assign(&self.report);
        self.trace_checkpoint = self.trace.checkpoint();
    }

    pub fn rollback(&mut self) {
        for stream in 0..self.streams.len() {
            if self.stream_touched[stream] {
                self.streams[stream].len = self.checkpoints[stream].len;
                self.streams[stream].sequence = self.checkpoints[stream].sequence;
                self.streams[stream]
                    .values
                    .clone_from_slice(&self.checkpoints[stream].values);
                self.streams[stream].pending_len = self.checkpoints[stream].pending_len;
                self.streams[stream]
                    .pending_values
                    .clone_from_slice(&self.checkpoints[stream].pending_values);
            }
        }
        self.stream_touched.fill(false);
        self.event_cursor = self.event_cursor_checkpoint;
        self.watermarks
            .clone_from_slice(&self.watermarks_checkpoint);
        self.report.assign(&self.report_checkpoint);
        self.trace.rollback(self.trace_checkpoint);
    }

    pub fn commit_frame(&mut self) {
        self.stream_touched.fill(false);
    }

    pub fn reset(&mut self) {
        for stream in &mut self.streams {
            stream.len = 0;
            stream.sequence = EventCursor::default();
            stream.pending_len = 0;
        }
        for checkpoint in &mut self.checkpoints {
            checkpoint.len = 0;
            checkpoint.sequence = EventCursor::default();
            checkpoint.pending_len = 0;
        }
        self.stream_touched.fill(false);
        self.event_cursor = EventCursor::default();
        self.event_cursor_checkpoint = EventCursor::default();
        self.watermarks.fill(None);
        self.watermarks_checkpoint.fill(None);
        self.staging_watermarks.fill(None);
        self.report.reset();
        self.report_checkpoint.assign(&self.report);
        self.trace.reset();
        self.trace_checkpoint = self.trace.checkpoint();
        self.emit_results.fill([0; EVENT_RESULT_LEAVES]);
        for (_, event_loop) in &mut self.loops {
            event_loop.len = 0;
        }
        self.mutation_used = 0;
    }

    pub fn begin_frame(
        &mut self,
        input: Option<&mut OfflineEventInput>,
        sample_index: u64,
    ) -> Result<(), EventFrameError> {
        if let Some(input) = input {
            self.stage_inputs(input, sample_index)?;
            self.checkpoint_global();
            self.apply_staged_inputs(input, sample_index)?;
        } else {
            self.begin_empty_frame();
        }
        self.dispatch_due(sample_index)
            .map_err(|error| EventFrameError {
                error,
                pre_dispatch: false,
            })
    }

    fn begin_empty_frame(&mut self) {
        self.checkpoint_global();
        for stream in &mut self.streams {
            stream.len = 0;
        }
        self.stream_touched.fill(false);
        self.mutation_used = 0;
    }

    fn stage_inputs(
        &mut self,
        input: &mut OfflineEventInput,
        sample_index: u64,
    ) -> Result<(), EventFrameError> {
        self.staging_watermarks.clone_from_slice(&self.watermarks);
        self.staging_counts.fill(0);
        for index in 0..input.events.len() {
            if let Err(error) = self.stage_input(&mut input.events[index], sample_index) {
                input.rollback_staging();
                return Err(EventFrameError {
                    error,
                    pre_dispatch: true,
                });
            }
        }
        Ok(())
    }

    fn stage_input(&mut self, input: &mut HostEvent, sample_index: u64) -> Result<(), EventError> {
        if input.dispatched {
            return Ok(());
        }
        let stream = self.queue_slot(input.queue).ok_or(EventError::Direction {
            operation: None,
            queue: input.queue,
            sample_index,
        })?;
        let watermark_slot = self.watermark_slot(stream).ok_or(EventError::Direction {
            operation: None,
            queue: input.queue,
            sample_index,
        })?;

        let (mut classification, mut fresh_watermark) = match input.classification {
            Some(existing) if existing.at >= sample_index => (existing, None),
            _ => self.classify_fresh_host_input(input, sample_index, stream, watermark_slot)?,
        };

        if !matches!(classification.disposition, HostDisposition::Dropped { .. })
            && classification.at == sample_index
        {
            let capacity = self.descriptors[stream].capacity;
            if self.staging_counts[stream] as u64 >= capacity {
                let reason = EventPolicyReason::CurrentOverflow;
                let policy = self.policy(input.queue, reason);
                if policy == EventPolicy::Drop {
                    let prior_clamp = match classification.disposition {
                        HostDisposition::Clamped { reason, .. } => Some(reason),
                        _ => classification.prior_clamp,
                    };
                    classification = HostClassification {
                        at: input.at,
                        disposition: HostDisposition::Dropped { reason },
                        prior_clamp,
                    };
                    fresh_watermark = None;
                } else {
                    return Err(Self::reject(
                        None,
                        input.queue,
                        reason,
                        policy,
                        input.at,
                        None,
                        Some(capacity),
                        sample_index,
                    ));
                }
            } else {
                self.staging_counts[stream] += 1;
            }
        }

        if !matches!(classification.disposition, HostDisposition::Dropped { .. })
            && let Some(watermark) = fresh_watermark
        {
            self.staging_watermarks[watermark_slot] = Some(watermark);
        }
        if input.classification != Some(classification) {
            input.staged_previous = input.classification;
            input.staged = true;
            input.classification = Some(classification);
        }
        Ok(())
    }

    fn classify_fresh_host_input(
        &self,
        input: &HostEvent,
        sample_index: u64,
        stream: usize,
        watermark_slot: usize,
    ) -> Result<(HostClassification, Option<u64>), EventError> {
        let descriptor = &self.descriptors[stream];
        if descriptor.direction != EventDirection::Input {
            return Err(EventError::Direction {
                operation: None,
                queue: input.queue,
                sample_index,
            });
        }
        if input.payload.len() != descriptor.payload_leaves.len()
            || input
                .payload
                .iter()
                .zip(&descriptor.payload_leaves)
                .any(|(value, ty)| value.ty() != *ty)
        {
            return Err(EventError::Payload {
                queue: input.queue,
                sample_index,
            });
        }

        let watermark = self.staging_watermarks[watermark_slot];
        if input.at < sample_index {
            let reason = EventPolicyReason::Late;
            return match self.policy(input.queue, reason) {
                EventPolicy::Reject => Err(Self::reject(
                    None,
                    input.queue,
                    reason,
                    EventPolicy::Reject,
                    input.at,
                    None,
                    None,
                    sample_index,
                )),
                EventPolicy::Clamp => Ok((
                    HostClassification {
                        at: sample_index,
                        disposition: HostDisposition::Clamped {
                            reason,
                            original_at: input.at,
                        },
                        prior_clamp: None,
                    },
                    Some(watermark.map_or(input.at, |previous| previous.max(input.at))),
                )),
                EventPolicy::Drop => Ok((
                    HostClassification {
                        at: input.at,
                        disposition: HostDisposition::Dropped { reason },
                        prior_clamp: None,
                    },
                    None,
                )),
            };
        }
        if watermark.is_some_and(|previous| input.at < previous) {
            let reason = EventPolicyReason::OutOfOrder;
            return match self.policy(input.queue, reason) {
                EventPolicy::Reject => Err(Self::reject(
                    None,
                    input.queue,
                    reason,
                    EventPolicy::Reject,
                    input.at,
                    None,
                    None,
                    sample_index,
                )),
                EventPolicy::Clamp => Ok((
                    HostClassification {
                        at: input.at,
                        disposition: HostDisposition::Clamped {
                            reason,
                            original_at: input.at,
                        },
                        prior_clamp: None,
                    },
                    Some(watermark.map_or(input.at, |previous| previous.max(input.at))),
                )),
                EventPolicy::Drop => Ok((
                    HostClassification {
                        at: input.at,
                        disposition: HostDisposition::Dropped { reason },
                        prior_clamp: None,
                    },
                    None,
                )),
            };
        }
        Ok((
            HostClassification {
                at: input.at,
                disposition: HostDisposition::Accepted,
                prior_clamp: None,
            },
            Some(watermark.map_or(input.at, |previous| previous.max(input.at))),
        ))
    }

    fn apply_staged_inputs(
        &mut self,
        input: &mut OfflineEventInput,
        sample_index: u64,
    ) -> Result<(), EventFrameError> {
        for stream in &mut self.streams {
            stream.len = 0;
        }
        self.stream_touched.fill(false);
        self.mutation_used = 0;
        self.watermarks.clone_from_slice(&self.staging_watermarks);
        for stream in 0..self.descriptors.len() {
            if self.descriptors[stream].direction != EventDirection::Input {
                continue;
            }
            for event_index in 0..input.events.len() {
                if input.events[event_index].dispatched {
                    continue;
                }
                let Some(classification) = input.events[event_index].classification else {
                    continue;
                };
                let dropped = matches!(classification.disposition, HostDisposition::Dropped { .. });
                if (classification.at != sample_index && !dropped)
                    || self.queue_slot(input.events[event_index].queue) != Some(stream)
                {
                    continue;
                }
                if let Err(error) = self.dispatch_input(
                    stream,
                    &input.events[event_index],
                    classification,
                    sample_index,
                ) {
                    return Err(EventFrameError {
                        error,
                        pre_dispatch: false,
                    });
                }
                input.events[event_index].dispatched = true;
            }
        }
        input.commit_staging();
        Ok(())
    }

    fn dispatch_input(
        &mut self,
        stream: usize,
        input: &HostEvent,
        classification: HostClassification,
        sample_index: u64,
    ) -> Result<(), EventError> {
        let queue = self.descriptors[stream].id;
        self.consume_mutation(None, Some(queue), input.at, sample_index)?;
        match classification.disposition {
            HostDisposition::Dropped { reason } => {
                if let Some(prior_clamp) = classification.prior_clamp {
                    self.report
                        .record(queue, prior_clamp, EventPolicy::Clamp, sample_index);
                }
                self.report
                    .record(queue, reason, EventPolicy::Drop, sample_index);
                return Ok(());
            }
            HostDisposition::Clamped { reason, .. } => {
                self.report
                    .record(queue, reason, EventPolicy::Clamp, sample_index);
            }
            HostDisposition::Accepted => {}
        }
        self.checkpoint_stream(stream);
        let id = self.allocate_event_id(None, queue, input.at, sample_index)?;
        let sequence = self.allocate_sequence(stream, None, queue, input.at, id, sample_index)?;
        Self::insert_current(
            &mut self.streams[stream],
            &mut self.trace,
            queue,
            self.descriptors[stream].leaves_per_event(),
            id,
            classification.at,
            sequence,
            &input.payload,
        );
        Ok(())
    }

    fn dispatch_due(&mut self, sample_index: u64) -> Result<(), EventError> {
        for stream in 0..self.descriptors.len() {
            if self.descriptors[stream].direction != EventDirection::Scheduler {
                continue;
            }
            let mut due_len = 0;
            while let Some((_, at, _)) = self.pending_metadata(stream, due_len) {
                if at > sample_index {
                    break;
                }
                due_len += 1;
            }
            if due_len == 0 {
                continue;
            }

            let queue = self.descriptors[stream].id;
            let payload_len = self.descriptors[stream].payload_leaves.len();
            let leaves = self.descriptors[stream].leaves_per_event();
            self.checkpoint_stream(stream);
            for index in 0..due_len {
                let (id, at, sequence) = self
                    .pending_metadata(stream, index)
                    .expect("checked due prefix must contain the event");
                self.consume_mutation(None, Some(queue), at, sample_index)?;
                let base = index * leaves;
                self.dispatch_payload[..payload_len].copy_from_slice(
                    &self.streams[stream].pending_values
                        [base + EVENT_METADATA_LEAVES..base + EVENT_METADATA_LEAVES + payload_len],
                );
                let Self {
                    streams,
                    trace,
                    dispatch_payload,
                    ..
                } = self;
                Self::insert_current(
                    &mut streams[stream],
                    trace,
                    queue,
                    leaves,
                    id,
                    at,
                    sequence,
                    &dispatch_payload[..payload_len],
                );
            }

            let batch = &mut self.streams[stream];
            let from = due_len * leaves;
            let to = batch.pending_len * leaves;
            batch.pending_values.copy_within(from..to, 0);
            batch.pending_len -= due_len;
        }
        Ok(())
    }

    fn pending_metadata(&self, stream: usize, index: usize) -> Option<(u64, u64, u64)> {
        let batch = &self.streams[stream];
        if index >= batch.pending_len {
            return None;
        }
        let leaves = self.descriptors[stream].leaves_per_event();
        let base = index * leaves;
        let EventScalar::U64(id) = batch.pending_values[base] else {
            panic!("event id must be U64")
        };
        let EventScalar::U64(at) = batch.pending_values[base + 1] else {
            panic!("event at must be U64")
        };
        let EventScalar::U64(sequence) = batch.pending_values[base + 2] else {
            panic!("event sequence must be U64")
        };
        Some((id, at, sequence))
    }

    fn pending_position(&self, stream: usize, id: u64) -> Option<usize> {
        (0..self.streams[stream].pending_len).find(|index| {
            self.pending_metadata(stream, *index)
                .is_some_and(|event| event.0 == id)
        })
    }

    fn remove_pending(batch: &mut EventBatch, index: usize, leaves: usize) {
        let from = (index + 1) * leaves;
        let to = index * leaves;
        let count = (batch.pending_len - index - 1) * leaves;
        batch.pending_values.copy_within(from..from + count, to);
        batch.pending_len -= 1;
    }

    fn insertion_position(
        values: &[EventScalar],
        len: usize,
        leaves: usize,
        at: u64,
        sequence: u64,
    ) -> usize {
        if len == 0 {
            return 0;
        }
        let last = (len - 1) * leaves;
        let EventScalar::U64(last_at) = values[last + 1] else {
            panic!("event at must be U64")
        };
        let EventScalar::U64(last_sequence) = values[last + 2] else {
            panic!("event sequence must be U64")
        };
        if (last_at, last_sequence) <= (at, sequence) {
            return len;
        }

        let mut position = 0;
        while position < len {
            let base = position * leaves;
            let EventScalar::U64(other_at) = values[base + 1] else {
                panic!("event at must be U64")
            };
            let EventScalar::U64(other_sequence) = values[base + 2] else {
                panic!("event sequence must be U64")
            };
            if (other_at, other_sequence) > (at, sequence) {
                break;
            }
            position += 1;
        }
        position
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_pending(
        batch: &mut EventBatch,
        leaves: usize,
        id: u64,
        at: u64,
        sequence: u64,
        payload: &[EventScalar],
    ) {
        let len = batch.pending_len;
        let position = Self::insertion_position(&batch.pending_values, len, leaves, at, sequence);
        if position < len {
            let from = position * leaves;
            let to = from + leaves;
            let count = (len - position) * leaves;
            batch.pending_values.copy_within(from..from + count, to);
        }
        let base = position * leaves;
        batch.pending_values[base] = EventScalar::U64(id);
        batch.pending_values[base + 1] = EventScalar::U64(at);
        batch.pending_values[base + 2] = EventScalar::U64(sequence);
        batch.pending_values[base + EVENT_METADATA_LEAVES..base + leaves].copy_from_slice(payload);
        batch.pending_len += 1;
    }

    fn scheduler_queue(
        &self,
        scheduler: usize,
        operation: usize,
        sample_index: u64,
    ) -> Result<QueueId, EventError> {
        let descriptor = &self.descriptors[scheduler];
        if descriptor.direction != EventDirection::Scheduler {
            return Err(EventError::Direction {
                operation: Some(operation),
                queue: descriptor.id,
                sample_index,
            });
        }
        Ok(descriptor.id)
    }

    fn allocate_event_id(
        &mut self,
        operation: Option<usize>,
        queue: QueueId,
        at: u64,
        sample_index: u64,
    ) -> Result<u64, EventError> {
        self.event_cursor
            .allocate()
            .ok_or(EventError::IdentityExhausted {
                operation,
                queue,
                at,
                id: None,
                sequence: false,
                sample_index,
            })
    }

    fn allocate_sequence(
        &mut self,
        stream: usize,
        operation: Option<usize>,
        queue: QueueId,
        at: u64,
        id: u64,
        sample_index: u64,
    ) -> Result<u64, EventError> {
        self.streams[stream]
            .sequence
            .allocate()
            .ok_or(EventError::IdentityExhausted {
                operation,
                queue,
                at,
                id: Some(id),
                sequence: true,
                sample_index,
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_current(
        batch: &mut EventBatch,
        trace: &mut EventTrace,
        queue: QueueId,
        leaves: usize,
        id: u64,
        at: u64,
        sequence: u64,
        payload: &[EventScalar],
    ) {
        let len = batch.len;
        let position = Self::insertion_position(&batch.values, len, leaves, at, sequence);
        if position < len {
            let from = position * leaves;
            let to = from + leaves;
            let count = (len - position) * leaves;
            batch.values.copy_within(from..from + count, to);
        }
        let base = position * leaves;
        batch.values[base] = EventScalar::U64(id);
        batch.values[base + 1] = EventScalar::U64(at);
        batch.values[base + 2] = EventScalar::U64(sequence);
        batch.values[base + EVENT_METADATA_LEAVES..base + leaves].copy_from_slice(payload);
        batch.len += 1;
        trace.push(queue, id, at, sequence, payload);
    }

    pub fn emit(
        &mut self,
        call: usize,
        stream: usize,
        operation: usize,
        sample_index: u64,
    ) -> Result<(), EventError> {
        let queue = self.descriptors[stream].id;
        if !matches!(
            self.descriptors[stream].direction,
            EventDirection::Output | EventDirection::Internal
        ) {
            return Err(EventError::Direction {
                operation: Some(operation),
                queue,
                sample_index,
            });
        }
        self.consume_mutation(Some(operation), Some(queue), sample_index, sample_index)?;
        self.checkpoint_stream(stream);
        let id = self.allocate_event_id(Some(operation), queue, sample_index, sample_index)?;
        let capacity = self.descriptors[stream].capacity;
        if self.streams[stream].len as u64 >= capacity {
            let reason = EventPolicyReason::CurrentOverflow;
            let policy = self.policy(queue, reason);
            if policy == EventPolicy::Drop {
                self.report
                    .record(queue, reason, EventPolicy::Drop, sample_index);
                self.emit_results[call] = [
                    id,
                    DISPOSITION_DROPPED,
                    reason.tag(),
                    sample_index,
                    reason.tag(),
                ];
                return Ok(());
            }
            return Err(Self::reject(
                Some(operation),
                queue,
                reason,
                policy,
                sample_index,
                Some(id),
                Some(capacity),
                sample_index,
            ));
        }
        let sequence = self.allocate_sequence(
            stream,
            Some(operation),
            queue,
            sample_index,
            id,
            sample_index,
        )?;
        let payload = &self.emit_payloads[call];
        let disposition = DISPOSITION_CURRENT;
        Self::insert_current(
            &mut self.streams[stream],
            &mut self.trace,
            queue,
            self.descriptors[stream].leaves_per_event(),
            id,
            sample_index,
            sequence,
            payload,
        );
        self.emit_results[call] = [id, disposition, 0, sample_index, 0];
        Ok(())
    }

    pub fn schedule(
        &mut self,
        call: usize,
        scheduler: usize,
        at: u64,
        operation: usize,
        sample_index: u64,
    ) -> Result<(), EventError> {
        let queue = self.scheduler_queue(scheduler, operation, sample_index)?;
        self.consume_mutation(Some(operation), Some(queue), at, sample_index)?;
        self.checkpoint_stream(scheduler);
        let id = self.allocate_event_id(Some(operation), queue, at, sample_index)?;
        let mut actual_at = at;
        let mut clamped = None;
        if at < sample_index {
            let reason = EventPolicyReason::Late;
            match self.policy(queue, reason) {
                EventPolicy::Reject => {
                    return Err(Self::reject(
                        Some(operation),
                        queue,
                        reason,
                        EventPolicy::Reject,
                        at,
                        Some(id),
                        None,
                        sample_index,
                    ));
                }
                EventPolicy::Clamp => {
                    actual_at = sample_index;
                    clamped = Some((reason, at));
                    self.report
                        .record(queue, reason, EventPolicy::Clamp, sample_index);
                }
                EventPolicy::Drop => {
                    self.report
                        .record(queue, reason, EventPolicy::Drop, sample_index);
                    self.emit_results[call] = [id, DISPOSITION_DROPPED, 0, at, reason.tag()];
                    return Ok(());
                }
            }
        }
        let capacity = self.descriptors[scheduler].capacity;
        if actual_at == sample_index && self.streams[scheduler].len as u64 >= capacity {
            let reason = EventPolicyReason::CurrentOverflow;
            let policy = self.policy(queue, reason);
            if policy == EventPolicy::Drop {
                self.report
                    .record(queue, reason, EventPolicy::Drop, sample_index);
                self.emit_results[call] = [id, DISPOSITION_DROPPED, 0, at, reason.tag()];
                return Ok(());
            }
            return Err(Self::reject(
                Some(operation),
                queue,
                reason,
                policy,
                at,
                Some(id),
                Some(capacity),
                sample_index,
            ));
        }
        if actual_at > sample_index && self.streams[scheduler].pending_len as u64 >= capacity {
            let reason = EventPolicyReason::PendingOverflow;
            let policy = self.policy(queue, reason);
            if policy == EventPolicy::Drop {
                self.report
                    .record(queue, reason, EventPolicy::Drop, sample_index);
                self.emit_results[call] = [id, DISPOSITION_DROPPED, 0, at, reason.tag()];
                return Ok(());
            }
            return Err(Self::reject(
                Some(operation),
                queue,
                reason,
                policy,
                at,
                Some(id),
                Some(capacity),
                sample_index,
            ));
        }
        let sequence =
            self.allocate_sequence(scheduler, Some(operation), queue, at, id, sample_index)?;
        let payload = &self.emit_payloads[call];
        if actual_at == sample_index {
            let leaves = self.descriptors[scheduler].leaves_per_event();
            Self::insert_current(
                &mut self.streams[scheduler],
                &mut self.trace,
                queue,
                leaves,
                id,
                actual_at,
                sequence,
                payload,
            );
        } else {
            Self::insert_pending(
                &mut self.streams[scheduler],
                self.descriptors[scheduler].leaves_per_event(),
                id,
                actual_at,
                sequence,
                payload,
            );
        }
        self.emit_results[call] = if let Some((reason, original_at)) = clamped {
            [id, DISPOSITION_CLAMPED, reason.tag(), original_at, 0]
        } else if actual_at == sample_index {
            [id, DISPOSITION_CURRENT, 0, at, 0]
        } else {
            [id, DISPOSITION_PENDING, 0, at, 0]
        };
        Ok(())
    }

    pub fn cancel(
        &mut self,
        scheduler: usize,
        id: u64,
        operation: usize,
        sample_index: u64,
    ) -> Result<bool, EventError> {
        let queue = self.scheduler_queue(scheduler, operation, sample_index)?;
        self.consume_mutation(Some(operation), Some(queue), sample_index, sample_index)?;
        self.checkpoint_stream(scheduler);
        let Some(index) = self.pending_position(scheduler, id) else {
            return Ok(false);
        };
        let leaves = self.descriptors[scheduler].leaves_per_event();
        Self::remove_pending(&mut self.streams[scheduler], index, leaves);
        Ok(true)
    }

    pub fn reschedule(
        &mut self,
        call: usize,
        scheduler: usize,
        id: u64,
        new_at: u64,
        operation: usize,
        sample_index: u64,
    ) -> Result<(), EventError> {
        let queue = self.scheduler_queue(scheduler, operation, sample_index)?;
        self.consume_mutation(Some(operation), Some(queue), new_at, sample_index)?;
        self.checkpoint_stream(scheduler);
        let Some(index) = self.pending_position(scheduler, id) else {
            self.emit_results[call] = [id, DISPOSITION_MISSING, 0, new_at, 0];
            return Ok(());
        };
        let mut actual_at = new_at;
        let mut clamped = None;
        if new_at < sample_index {
            let reason = EventPolicyReason::Late;
            match self.policy(queue, reason) {
                EventPolicy::Reject => {
                    return Err(Self::reject(
                        Some(operation),
                        queue,
                        reason,
                        EventPolicy::Reject,
                        new_at,
                        Some(id),
                        None,
                        sample_index,
                    ));
                }
                EventPolicy::Clamp => {
                    actual_at = sample_index;
                    clamped = Some((reason, new_at));
                    self.report
                        .record(queue, reason, EventPolicy::Clamp, sample_index);
                }
                EventPolicy::Drop => {
                    self.report
                        .record(queue, reason, EventPolicy::Drop, sample_index);
                    self.emit_results[call] = [id, DISPOSITION_DROPPED, 0, new_at, reason.tag()];
                    return Ok(());
                }
            }
        }
        let capacity = self.descriptors[scheduler].capacity;
        if actual_at == sample_index && self.streams[scheduler].len as u64 >= capacity {
            let reason = EventPolicyReason::CurrentOverflow;
            let policy = self.policy(queue, reason);
            if policy == EventPolicy::Drop {
                self.report
                    .record(queue, reason, EventPolicy::Drop, sample_index);
                self.emit_results[call] = [id, DISPOSITION_DROPPED, 0, new_at, reason.tag()];
                return Ok(());
            }
            return Err(Self::reject(
                Some(operation),
                queue,
                reason,
                policy,
                new_at,
                Some(id),
                Some(capacity),
                sample_index,
            ));
        }
        let sequence =
            self.allocate_sequence(scheduler, Some(operation), queue, new_at, id, sample_index)?;
        let payload_len = self.descriptors[scheduler].payload_leaves.len();
        let leaves = self.descriptors[scheduler].leaves_per_event();
        let base = index * leaves + EVENT_METADATA_LEAVES;
        self.dispatch_payload[..payload_len]
            .copy_from_slice(&self.streams[scheduler].pending_values[base..base + payload_len]);
        Self::remove_pending(&mut self.streams[scheduler], index, leaves);
        if actual_at == sample_index {
            let Self {
                streams,
                trace,
                dispatch_payload,
                ..
            } = self;
            Self::insert_current(
                &mut streams[scheduler],
                trace,
                queue,
                leaves,
                id,
                actual_at,
                sequence,
                &dispatch_payload[..payload_len],
            );
        } else {
            let Self {
                streams,
                dispatch_payload,
                ..
            } = self;
            Self::insert_pending(
                &mut streams[scheduler],
                leaves,
                id,
                actual_at,
                sequence,
                &dispatch_payload[..payload_len],
            );
        }
        self.emit_results[call] = if let Some((reason, original_at)) = clamped {
            [id, DISPOSITION_CLAMPED, reason.tag(), original_at, 0]
        } else if actual_at == sample_index {
            [id, DISPOSITION_CURRENT, 0, new_at, 0]
        } else {
            [id, DISPOSITION_PENDING, 0, new_at, 0]
        };
        Ok(())
    }

    pub fn find(
        &mut self,
        call: usize,
        scheduler: usize,
        id: u64,
        operation: usize,
        sample_index: u64,
    ) -> Result<(), EventError> {
        self.scheduler_queue(scheduler, operation, sample_index)?;
        let payload = &mut self.emit_payloads[call];
        for value in payload.iter_mut() {
            *value = EventScalar::zero(value.ty());
        }
        let Some(index) = self.pending_position(scheduler, id) else {
            self.emit_results[call] = [0, id, 0, 0, 0];
            return Ok(());
        };
        let (_, at, sequence) = self
            .pending_metadata(scheduler, index)
            .expect("pending index was found");
        let leaves = self.descriptors[scheduler].leaves_per_event();
        let payload_len = self.descriptors[scheduler].payload_leaves.len();
        let base = index * leaves + EVENT_METADATA_LEAVES;
        self.emit_payloads[call]
            .copy_from_slice(&self.streams[scheduler].pending_values[base..base + payload_len]);
        self.emit_results[call] = [1, id, at, sequence, 0];
        Ok(())
    }

    pub fn clear(
        &mut self,
        scheduler: usize,
        operation: usize,
        sample_index: u64,
    ) -> Result<u64, EventError> {
        let queue = self.scheduler_queue(scheduler, operation, sample_index)?;
        self.consume_mutation(Some(operation), Some(queue), sample_index, sample_index)?;
        self.checkpoint_stream(scheduler);
        let count = self.streams[scheduler].pending_len as u64;
        self.streams[scheduler].pending_len = 0;
        Ok(count)
    }

    pub fn emit_result(&self, call: usize, leaf: usize) -> u64 {
        self.emit_results[call][leaf]
    }

    pub fn result_payload(&self, call: usize, leaf: usize) -> EventScalar {
        self.emit_payloads[call][leaf]
    }

    pub fn stage_emit_payload(&mut self, call: usize, leaf: usize, value: EventScalar) {
        self.emit_payloads[call][leaf] = value;
    }

    pub fn begin_loop(&mut self, control: usize) {
        let position = self
            .loops
            .binary_search_by_key(&control, |entry| entry.0)
            .expect("verified event loop");
        let stream = self.loops[position].1.stream;
        let len = self.streams[stream].len;
        let values = len * self.descriptors[stream].leaves_per_event();
        let event_loop = &mut self.loops[position].1;
        event_loop.len = len;
        event_loop.values[..values].copy_from_slice(&self.streams[stream].values[..values]);
    }

    pub fn loop_len(&self, control: usize) -> usize {
        let position = self
            .loops
            .binary_search_by_key(&control, |entry| entry.0)
            .expect("verified event loop");
        self.loops[position].1.len
    }

    pub fn loop_read(&self, control: usize, index: u64, leaf: usize) -> EventScalar {
        let position = self
            .loops
            .binary_search_by_key(&control, |entry| entry.0)
            .expect("verified event loop");
        let event_loop = &self.loops[position].1;
        let leaves = self.descriptors[event_loop.stream].leaves_per_event();
        event_loop.values[index as usize * leaves + leaf]
    }
}

impl EventError {
    pub(crate) fn with_operation(self, operation: Option<usize>) -> Self {
        match self {
            Self::Direction {
                queue,
                sample_index,
                ..
            } => Self::Direction {
                operation,
                queue,
                sample_index,
            },
            Self::Rejected {
                queue,
                reason,
                policy,
                at,
                id,
                capacity,
                sample_index,
                ..
            } => Self::Rejected {
                operation,
                queue,
                reason,
                policy,
                at,
                id,
                capacity,
                sample_index,
            },
            Self::MutationLimit {
                queue,
                at,
                sample_index,
                ..
            } => Self::MutationLimit {
                operation,
                queue,
                at,
                sample_index,
            },
            Self::IdentityExhausted {
                queue,
                at,
                id,
                sequence,
                sample_index,
                ..
            } => Self::IdentityExhausted {
                operation,
                queue,
                at,
                id,
                sequence,
                sample_index,
            },
            other => other,
        }
    }
}

pub(crate) fn scalar_budget_layout(ty: EventScalarType) -> (usize, usize) {
    match ty {
        EventScalarType::Bool => (1, 1),
        EventScalarType::Sig => (4, 4),
        EventScalarType::Sig64 | EventScalarType::U64 => (8, 8),
    }
}

pub(crate) fn record_budget_layout(pairs: &[(usize, usize)]) -> Option<(usize, usize)> {
    record_budget_layout_from(pairs.iter().copied())
}

fn record_budget_layout_from(
    pairs: impl Iterator<Item = (usize, usize)>,
) -> Option<(usize, usize)> {
    let mut offset = 0_usize;
    let mut alignment = 1_usize;
    for (size, align) in pairs {
        if align == 0 || !align.is_power_of_two() {
            return None;
        }
        alignment = alignment.max(align);
        offset = align_up(offset, align).ok()?.checked_add(size)?;
    }
    Some((align_up(offset, alignment).ok()?, alignment))
}

pub(crate) fn event_slot_budget_size(payload_leaves: &[EventScalarType]) -> Option<usize> {
    let metadata = [(8_usize, 8_usize); 3].into_iter();
    let leaves = payload_leaves.iter().map(|ty| scalar_budget_layout(*ty));
    record_budget_layout_from(metadata.chain(leaves)).map(|pair| pair.0)
}

pub(crate) fn queue_descriptor_budget(descriptor: &EventStreamDescriptor) -> Option<usize> {
    let capacity = usize::try_from(descriptor.capacity).ok()?;
    let size_event = event_slot_budget_size(&descriptor.payload_leaves)?;
    match descriptor.direction {
        EventDirection::Scheduler => {
            let current = capacity.checked_mul(size_event)?;
            let pending_and_current = current.checked_mul(2)?;
            let live = SCHEDULER_HEADER_BYTES.checked_add(pending_and_current)?;
            live.checked_mul(2)
        }
        _ => {
            let current = capacity.checked_mul(size_event)?;
            let live = BATCH_HEADER_BYTES.checked_add(current)?;
            let pair = live.checked_mul(2)?;
            if descriptor.direction == EventDirection::Input {
                pair.checked_add(2 * CURSOR_BYTES)
            } else {
                Some(pair)
            }
        }
    }
}

pub(crate) fn store_budget_bytes(element_size: usize, capacity: u64) -> Option<usize> {
    let capacity = usize::try_from(capacity).ok()?;
    capacity.checked_mul(element_size)?.checked_mul(3)
}

pub(crate) fn seq_budget_bytes(element_size: usize, capacity: u64) -> Option<usize> {
    let capacity = usize::try_from(capacity).ok()?;
    capacity.checked_mul(element_size)
}

pub(crate) fn loop_snapshot_budget_bytes(stream: &EventStreamDescriptor) -> Option<usize> {
    let capacity = usize::try_from(stream.capacity).ok()?;
    capacity.checked_mul(event_slot_budget_size(&stream.payload_leaves)?)
}

pub(crate) fn loop_frame_budget_bytes(
    snapshot_bytes: usize,
    acc_pairs: &[(usize, usize)],
    next_sizes_sum: usize,
) -> Option<usize> {
    let (acc_size, acc_align) = record_budget_layout(acc_pairs)?;
    let with_snapshot = 16_usize.checked_add(snapshot_bytes)?;
    let with_accumulator = align_up(with_snapshot, acc_align)
        .ok()?
        .checked_add(acc_size)?;
    align_up(with_accumulator, 8)
        .ok()?
        .checked_add(next_sizes_sum)
}

pub(crate) fn fixed_current_budget_bytes(event_descriptor_count: usize) -> Option<usize> {
    if event_descriptor_count == 0 {
        return Some(0);
    }
    let entries = event_descriptor_count.checked_mul(4)?;
    let report = entries
        .checked_mul(REPORT_COUNTER_BYTES)?
        .checked_add(REPORT_FIRST_AFFECTED_BYTES)?;
    let cursor_pair = CURSOR_BYTES.checked_mul(2)?;
    let report_pair = report.checked_mul(2)?;
    let trace_pair = TRACE_METADATA_BYTES.checked_mul(2)?;
    cursor_pair
        .checked_add(report_pair)?
        .checked_add(trace_pair)
}

pub(crate) fn event_budget_sum(
    descriptors: &[EventStreamDescriptor],
    store_terms: impl Iterator<Item = Option<usize>>,
    sequence_terms: impl Iterator<Item = Option<usize>>,
    result_call_count: usize,
    control_bytes: usize,
) -> Option<usize> {
    let mut total = control_bytes;
    for descriptor in descriptors {
        total = total.checked_add(queue_descriptor_budget(descriptor)?)?;
    }
    for term in store_terms {
        total = total.checked_add(term?)?;
    }
    for term in sequence_terms {
        total = total.checked_add(term?)?;
    }
    total = total.checked_add(result_call_count.checked_mul(EMIT_RESULT_BYTES)?)?;
    total.checked_add(fixed_current_budget_bytes(descriptors.len())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_4_11_cursor_allows_max_once_and_rejects_next_without_reuse() {
        let mut cursor = EventCursor {
            next: u64::MAX,
            exhausted: false,
        };
        assert_eq!(cursor.allocate(), Some(u64::MAX));
        assert!(cursor.exhausted);
        assert_eq!(cursor.allocate(), None);
        assert_eq!(cursor.allocate(), None);
    }

    #[test]
    fn spec_4_11_policy_counter_saturation_sets_sticky_overflow() {
        let mut counters = EventPolicyCounters {
            clamped_count: u64::MAX,
            dropped_count: u64::MAX - 1,
            counter_overflow: false,
        };
        counters.increment(EventPolicy::Clamp);
        assert_eq!(counters.clamped_count, u64::MAX);
        assert!(counters.counter_overflow);
        counters.increment(EventPolicy::Drop);
        assert_eq!(counters.dropped_count, u64::MAX);
    }

    #[test]
    fn spec_4_11_trace_omitted_counter_saturates_without_changing_prefix() {
        let descriptor = EventStreamDescriptor {
            id: QueueId::new(0),
            name: "control".to_string(),
            direction: EventDirection::Output,
            capacity: 1,
            payload_layout_bytes: 4,
            payload_leaves: vec![EventScalarType::Sig],
        };
        let mut trace = EventTrace::new(
            &EventConfig {
                trace_capacity: Some(0),
                ..EventConfig::default()
            },
            &[descriptor],
        )
        .unwrap();
        trace.cursor.omitted_count = u64::MAX;
        trace.push(QueueId::new(0), 7, 3, 2, &[EventScalar::sig(1.0)]);
        assert!(trace.records().is_empty());
        assert_eq!(trace.omitted_count(), u64::MAX);
        assert!(trace.counter_overflow());
        assert_eq!(trace.first_omitted_sample(), Some(3));
    }
}
