#![allow(dead_code)]

pub const MAX_EXACT_FRAME: u64 = (1_u64 << 53) - 1;
pub const CURSOR_BYTES: usize = 16;
pub const BATCH_HEADER_BYTES: usize = 24;
pub const SCHEDULER_HEADER_BYTES: usize = 32;
pub const LOOP_HEADER_BYTES: usize = 16;
pub const REPORT_COUNTER_BYTES: usize = 24;
pub const REPORT_FIRST_AFFECTED_BYTES: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub size: usize,
    pub align: usize,
}

impl Layout {
    pub const fn new(size: usize, align: usize) -> Self {
        Self { size, align }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutError {
    InvalidAlignment,
    Overflow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LayoutType {
    Bool,
    U64,
    Sig,
    Sig64,
    EventId,
    Record(Vec<LayoutType>),
    Variant(Vec<Vec<LayoutType>>),
    Timed(Box<LayoutType>),
    Event(Box<LayoutType>),
}

impl LayoutType {
    pub fn layout(&self) -> Result<Layout, LayoutError> {
        match self {
            Self::Bool => Ok(Layout::new(1, 1)),
            Self::Sig => Ok(Layout::new(4, 4)),
            Self::U64 | Self::Sig64 | Self::EventId => Ok(Layout::new(8, 8)),
            Self::Record(fields) => record_layout(fields),
            Self::Variant(constructors) => variant_layout(constructors),
            Self::Timed(payload) => timed_layout(payload),
            Self::Event(payload) => event_layout(payload),
        }
    }
}

pub const fn align_up(value: usize, alignment: usize) -> Result<usize, LayoutError> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return Err(LayoutError::InvalidAlignment);
    }
    let mask = alignment - 1;
    let with_padding = match value.checked_add(mask) {
        Some(value) => value,
        None => return Err(LayoutError::Overflow),
    };
    Ok(with_padding & !mask)
}

fn record_layout(fields: &[LayoutType]) -> Result<Layout, LayoutError> {
    let mut offset = 0_usize;
    let mut alignment = 1_usize;
    for field in fields {
        let field = field.layout()?;
        alignment = alignment.max(field.align);
        offset = align_up(offset, field.align)?;
        offset = offset
            .checked_add(field.size)
            .ok_or(LayoutError::Overflow)?;
    }
    Ok(Layout::new(align_up(offset, alignment)?, alignment))
}

fn variant_layout(constructors: &[Vec<LayoutType>]) -> Result<Layout, LayoutError> {
    let mut payload = Layout::new(0, 1);
    for constructor in constructors {
        let constructor = record_layout(constructor)?;
        payload.size = payload.size.max(constructor.size);
        payload.align = payload.align.max(constructor.align);
    }
    let payload_offset = align_up(4, payload.align)?;
    let alignment = 4_usize.max(payload.align);
    let size = payload_offset
        .checked_add(payload.size)
        .ok_or(LayoutError::Overflow)?;
    Ok(Layout::new(align_up(size, alignment)?, alignment))
}

fn timed_layout(payload: &LayoutType) -> Result<Layout, LayoutError> {
    let payload = payload.layout()?;
    let alignment = 8_usize.max(payload.align);
    let payload_offset = align_up(8, payload.align)?;
    let size = payload_offset
        .checked_add(payload.size)
        .ok_or(LayoutError::Overflow)?;
    Ok(Layout::new(align_up(size, alignment)?, alignment))
}

fn event_layout(payload: &LayoutType) -> Result<Layout, LayoutError> {
    let payload = payload.layout()?;
    let alignment = 8_usize.max(payload.align);
    let payload_offset = align_up(24, payload.align)?;
    let size = payload_offset
        .checked_add(payload.size)
        .ok_or(LayoutError::Overflow)?;
    Ok(Layout::new(align_up(size, alignment)?, alignment))
}

fn checked_mul(left: usize, right: usize) -> Result<usize, LayoutError> {
    left.checked_mul(right).ok_or(LayoutError::Overflow)
}

fn checked_add(left: usize, right: usize) -> Result<usize, LayoutError> {
    left.checked_add(right).ok_or(LayoutError::Overflow)
}

pub fn seq_live_bytes(element: &LayoutType, capacity: usize) -> Result<usize, LayoutError> {
    checked_mul(capacity, element.layout()?.size)
}

pub fn store_current_bytes(element: &LayoutType, capacity: usize) -> Result<usize, LayoutError> {
    seq_live_bytes(element, capacity)
}

pub fn store_live_bytes(element: &LayoutType, capacity: usize) -> Result<usize, LayoutError> {
    checked_mul(2, store_current_bytes(element, capacity)?)
}

pub fn batch_current_bytes(payload: &LayoutType, capacity: usize) -> Result<usize, LayoutError> {
    checked_mul(
        capacity,
        LayoutType::Event(Box::new(payload.clone())).layout()?.size,
    )
}

pub fn batch_live_bytes(payload: &LayoutType, capacity: usize) -> Result<usize, LayoutError> {
    checked_add(BATCH_HEADER_BYTES, batch_current_bytes(payload, capacity)?)
}

pub fn scheduler_live_bytes(payload: &LayoutType, capacity: usize) -> Result<usize, LayoutError> {
    checked_add(
        SCHEDULER_HEADER_BYTES,
        checked_mul(2, batch_current_bytes(payload, capacity)?)?,
    )
}

pub fn event_loop_bytes(
    payload: &LayoutType,
    capacity: usize,
    accumulator: Layout,
    reducer_locals: usize,
) -> Result<usize, LayoutError> {
    let with_snapshot = checked_add(LOOP_HEADER_BYTES, batch_current_bytes(payload, capacity)?)?;
    let with_accumulator = align_up(with_snapshot, accumulator.align)?;
    let with_accumulator = checked_add(with_accumulator, accumulator.size)?;
    align_up(with_accumulator, 8).and_then(|bytes| checked_add(bytes, reducer_locals))
}

pub fn report_bytes(queue_reason_entries: usize) -> Result<usize, LayoutError> {
    checked_add(
        REPORT_FIRST_AFFECTED_BYTES,
        checked_mul(REPORT_COUNTER_BYTES, queue_reason_entries)?,
    )
}

pub fn first_touch_journal_bytes(
    collection_checkpoints: &[usize],
    fixed_metadata: usize,
) -> Result<usize, LayoutError> {
    collection_checkpoints
        .iter()
        .try_fold(fixed_metadata, |total, bytes| checked_add(total, *bytes))
}

pub fn duration_to_frame(seconds: f64, sample_rate: u32) -> Result<u64, ()> {
    if sample_rate == 0 || !seconds.is_finite() || seconds < 0.0 {
        return Err(());
    }
    let frames = (seconds * f64::from(sample_rate)).round();
    if !frames.is_finite() || frames < 0.0 || frames > MAX_EXACT_FRAME as f64 {
        return Err(());
    }
    Ok(if frames == 0.0 { 0 } else { frames as u64 })
}
