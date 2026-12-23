use std::collections::BTreeSet;

use super::{SymbolStorage, Type, TypeId};

pub const MAX_EXACT_FRAME: u64 = (1_u64 << 53) - 1;
pub const CURSOR_BYTES: usize = 16;
pub const BATCH_HEADER_BYTES: usize = 24;
pub const SCHEDULER_HEADER_BYTES: usize = 32;
pub const REPORT_COUNTER_BYTES: usize = 24;
pub const REPORT_FIRST_AFFECTED_BYTES: usize = 16;
pub const TRACE_METADATA_BYTES: usize = 40;
pub const EMIT_RESULT_BYTES: usize = 40;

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
    Unsupported,
    Recursive,
    Unresolved,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutContext {
    RuntimeValue,
    SequenceElement,
    EventPayload,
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

pub fn record_layout(fields: &[Layout]) -> Result<Layout, LayoutError> {
    let mut offset = 0_usize;
    let mut alignment = 1_usize;
    for field in fields {
        alignment = alignment.max(field.align);
        offset = align_up(offset, field.align)?;
        offset = offset
            .checked_add(field.size)
            .ok_or(LayoutError::Overflow)?;
    }
    Ok(Layout::new(align_up(offset, alignment)?, alignment))
}

pub fn variant_layout(constructors: &[Layout]) -> Result<Layout, LayoutError> {
    let mut payload = Layout::new(0, 1);
    for constructor in constructors {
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

pub fn timed_layout(payload: Layout) -> Result<Layout, LayoutError> {
    let alignment = 8_usize.max(payload.align);
    let payload_offset = align_up(8, payload.align)?;
    let size = payload_offset
        .checked_add(payload.size)
        .ok_or(LayoutError::Overflow)?;
    Ok(Layout::new(align_up(size, alignment)?, alignment))
}

pub fn event_layout(payload: Layout) -> Result<Layout, LayoutError> {
    let alignment = 8_usize.max(payload.align);
    let payload_offset = align_up(24, payload.align)?;
    let size = payload_offset
        .checked_add(payload.size)
        .ok_or(LayoutError::Overflow)?;
    Ok(Layout::new(align_up(size, alignment)?, alignment))
}

pub fn layout_of(
    ty: Type,
    context: LayoutContext,
    symbols: &SymbolStorage,
) -> Result<Layout, LayoutError> {
    let mut visiting = BTreeSet::new();
    layout_inner(ty, context, symbols, &mut visiting)
}

fn layout_inner(
    ty: Type,
    context: LayoutContext,
    symbols: &SymbolStorage,
    visiting: &mut BTreeSet<TypeId>,
) -> Result<Layout, LayoutError> {
    match ty {
        Type::Bool => Ok(Layout::new(1, 1)),
        Type::Sig => Ok(Layout::new(4, 4)),
        Type::U64 | Type::Sig64 => Ok(Layout::new(8, 8)),
        Type::EventId if context != LayoutContext::EventPayload => Ok(Layout::new(8, 8)),
        Type::Record(id) => {
            if !visiting.insert(id) {
                return Err(LayoutError::Recursive);
            }
            let declaration = symbols.get_type(id).ok_or(LayoutError::Unsupported)?;
            let super::TypedTypeDeclKind::Record(fields) = &declaration.kind else {
                return Err(LayoutError::Unsupported);
            };
            let fields = fields
                .iter()
                .map(|field| layout_inner(field.ty, context, symbols, visiting))
                .collect::<Result<Vec<_>, _>>()?;
            visiting.remove(&id);
            record_layout(&fields)
        }
        Type::Variant(id) => {
            if !visiting.insert(id) {
                return Err(LayoutError::Recursive);
            }
            let declaration = symbols.get_type(id).ok_or(LayoutError::Unsupported)?;
            let super::TypedTypeDeclKind::Variant(variants) = &declaration.kind else {
                return Err(LayoutError::Unsupported);
            };
            let mut constructors = Vec::with_capacity(variants.len());
            for variant in variants {
                let fields = variant
                    .fields
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .map(|field| layout_inner(field.ty, context, symbols, visiting))
                    .collect::<Result<Vec<_>, _>>()?;
                constructors.push(record_layout(&fields)?);
            }
            visiting.remove(&id);
            variant_layout(&constructors)
        }
        Type::Option(id) => {
            let payload = symbols.option(id).ok_or(LayoutError::Unsupported)?.payload;
            let payload = layout_inner(payload, context, symbols, visiting)?;
            variant_layout(&[Layout::new(0, 1), payload])
        }
        Type::Timed(id) if context == LayoutContext::SequenceElement => {
            let payload = symbols.timed(id).ok_or(LayoutError::Unsupported)?.payload;
            let payload = layout_inner(payload, LayoutContext::EventPayload, symbols, visiting)?;
            timed_layout(payload)
        }
        Type::Event(id) if context == LayoutContext::RuntimeValue => {
            let payload = symbols.event(id).ok_or(LayoutError::Unsupported)?.payload;
            let payload = layout_inner(payload, LayoutContext::EventPayload, symbols, visiting)?;
            event_layout(payload)
        }
        Type::Parameter(_) => Err(LayoutError::Unresolved),
        Type::Seq(_)
        | Type::InlineFunction(_)
        | Type::Store(_)
        | Type::Events(_)
        | Type::Scheduler(_)
        | Type::Float
        | Type::Stereo
        | Type::EventId
        | Type::Event(_)
        | Type::Timed(_)
        | Type::Unit => Err(LayoutError::Unsupported),
    }
}

pub fn seq_live_bytes(element: Layout, capacity: u64) -> Result<usize, LayoutError> {
    let capacity = usize::try_from(capacity).map_err(|_| LayoutError::Overflow)?;
    capacity
        .checked_mul(element.size)
        .ok_or(LayoutError::Overflow)
}

pub fn store_live_bytes(element: Layout, capacity: u64) -> Result<usize, LayoutError> {
    seq_live_bytes(element, capacity)?
        .checked_mul(2)
        .ok_or(LayoutError::Overflow)
}

pub fn batch_live_bytes(payload: Layout, capacity: u64) -> Result<usize, LayoutError> {
    let event_size = event_layout(payload)?.size;
    let capacity = usize::try_from(capacity).map_err(|_| LayoutError::Overflow)?;
    capacity
        .checked_mul(event_size)
        .and_then(|bytes| BATCH_HEADER_BYTES.checked_add(bytes))
        .ok_or(LayoutError::Overflow)
}

pub fn scheduler_live_bytes(payload: Layout, capacity: u64) -> Result<usize, LayoutError> {
    let event_size = event_layout(payload)?.size;
    let capacity = usize::try_from(capacity).map_err(|_| LayoutError::Overflow)?;
    capacity
        .checked_mul(event_size)
        .and_then(|bytes| bytes.checked_mul(2))
        .and_then(|bytes| SCHEDULER_HEADER_BYTES.checked_add(bytes))
        .ok_or(LayoutError::Overflow)
}

pub fn report_bytes(queue_reason_entries: usize) -> Result<usize, LayoutError> {
    queue_reason_entries
        .checked_mul(REPORT_COUNTER_BYTES)
        .and_then(|bytes| REPORT_FIRST_AFFECTED_BYTES.checked_add(bytes))
        .ok_or(LayoutError::Overflow)
}
