use super::{BuiltinId, Type};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuiltinSignature {
    pub parameters: &'static [Type],
    pub result: Type,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purity {
    NoSideEffects,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Determinism {
    Deterministic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Statefulness {
    Stateless,
    Stateful,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeCapability {
    CoreAudio,
    Multichannel,
    Delay,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceModel {
    pub scalar_registers: usize,
    pub audio_registers: usize,
    pub wide_registers: usize,
    pub word_registers: usize,
    pub predicate_registers: usize,
    pub state_slots: usize,
    pub state_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuiltinDescriptor {
    pub id: BuiltinId,
    pub name: &'static str,
    pub generic: bool,
    pub signature: BuiltinSignature,
    pub purity: Purity,
    pub determinism: Determinism,
    pub statefulness: Statefulness,
    pub capability: RuntimeCapability,
    pub resources: ResourceModel,
    pub documentation_name: &'static str,
}

const NO_RESOURCES: ResourceModel = ResourceModel {
    scalar_registers: 0,
    audio_registers: 0,
    wide_registers: 0,
    word_registers: 0,
    predicate_registers: 0,
    state_slots: 0,
    state_bytes: 0,
};

const STEREO_RESOURCES: ResourceModel = ResourceModel {
    scalar_registers: 0,
    audio_registers: 2,
    wide_registers: 0,
    word_registers: 0,
    predicate_registers: 0,
    state_slots: 0,
    state_bytes: 0,
};

const DELAY_RESOURCES: ResourceModel = ResourceModel {
    scalar_registers: 0,
    audio_registers: 1,
    wide_registers: 0,
    word_registers: 0,
    predicate_registers: 0,
    state_slots: 1,
    state_bytes: size_of::<usize>(),
};

const WIDE_RESOURCE: ResourceModel = ResourceModel {
    wide_registers: 1,
    ..NO_RESOURCES
};
const WORD_RESOURCE: ResourceModel = ResourceModel {
    word_registers: 1,
    ..NO_RESOURCES
};
const AUDIO_RESOURCE: ResourceModel = ResourceModel {
    audio_registers: 1,
    ..NO_RESOURCES
};
const PHASE_STATE_RESOURCE: ResourceModel = ResourceModel {
    wide_registers: 1,
    state_slots: 1,
    state_bytes: size_of::<f64>(),
    ..NO_RESOURCES
};
const PREDICATE_RESOURCE: ResourceModel = ResourceModel {
    predicate_registers: 1,
    ..NO_RESOURCES
};

const fn bounded_builtin(id: BuiltinId, name: &'static str) -> BuiltinDescriptor {
    BuiltinDescriptor {
        id,
        name,
        generic: true,
        signature: BuiltinSignature {
            parameters: &[],
            result: Type::Bool,
        },
        purity: Purity::NoSideEffects,
        determinism: Determinism::Deterministic,
        statefulness: Statefulness::Stateless,
        capability: RuntimeCapability::CoreAudio,
        resources: NO_RESOURCES,
        documentation_name: name,
    }
}

const fn stage7g_builtin(
    id: BuiltinId,
    name: &'static str,
    parameters: &'static [Type],
    result: Type,
    statefulness: Statefulness,
    resources: ResourceModel,
) -> BuiltinDescriptor {
    BuiltinDescriptor {
        id,
        name,
        generic: false,
        signature: BuiltinSignature { parameters, result },
        purity: Purity::NoSideEffects,
        determinism: Determinism::Deterministic,
        statefulness,
        capability: RuntimeCapability::CoreAudio,
        resources,
        documentation_name: name,
    }
}

pub static BUILTINS: [BuiltinDescriptor; 48] = [
    BuiltinDescriptor {
        id: BuiltinId::STEREO,
        name: "stereo",
        generic: false,
        signature: BuiltinSignature {
            parameters: &[Type::Sig, Type::Sig],
            result: Type::Stereo,
        },
        purity: Purity::NoSideEffects,
        determinism: Determinism::Deterministic,
        statefulness: Statefulness::Stateless,
        capability: RuntimeCapability::Multichannel,
        resources: STEREO_RESOURCES,
        documentation_name: "stereo",
    },
    BuiltinDescriptor {
        id: BuiltinId::DELAY,
        name: "delay",
        generic: false,
        signature: BuiltinSignature {
            parameters: &[Type::Sig, Type::Float],
            result: Type::Sig,
        },
        purity: Purity::NoSideEffects,
        determinism: Determinism::Deterministic,
        statefulness: Statefulness::Stateful,
        capability: RuntimeCapability::Delay,
        resources: DELAY_RESOURCES,
        documentation_name: "delay",
    },
    stage7g_builtin(
        BuiltinId::WIDE,
        "wide",
        &[Type::Sig],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::NARROW,
        "narrow",
        &[Type::Sig64],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::NARROW_U64,
        "narrow_u64",
        &[Type::U64],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::U64,
        "u64",
        &[Type::Float],
        Type::U64,
        Statefulness::Stateless,
        WORD_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::SAMPLE_RATE,
        "sample_rate",
        &[],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::ENSURE_FINITE32,
        "ensure_finite32",
        &[Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::ENSURE_FINITE64,
        "ensure_finite64",
        &[Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::SIN32,
        "sin32",
        &[Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::COS32,
        "cos32",
        &[Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::MIN32,
        "min32",
        &[Type::Sig, Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::MAX32,
        "max32",
        &[Type::Sig, Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::SIN64,
        "sin64",
        &[Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::COS64,
        "cos64",
        &[Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::EXP64,
        "exp64",
        &[Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::ABS64,
        "abs64",
        &[Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::MIN64,
        "min64",
        &[Type::Sig64, Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::MAX64,
        "max64",
        &[Type::Sig64, Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::PHASE,
        "phase",
        &[Type::Sig],
        Type::Sig64,
        Statefulness::Stateful,
        PHASE_STATE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::PHASE_STEP,
        "phase_step",
        &[Type::Sig],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::SELECT32,
        "select32",
        &[Type::Bool, Type::Sig, Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::SELECT64,
        "select64",
        &[Type::Bool, Type::Sig64, Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::SELECT_U64,
        "select_u64",
        &[Type::Bool, Type::U64, Type::U64],
        Type::U64,
        Statefulness::Stateless,
        WORD_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::LAZY_SELECT32,
        "lazy_select32",
        &[Type::Bool, Type::Sig, Type::Sig],
        Type::Sig,
        Statefulness::Stateless,
        AUDIO_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::LAZY_SELECT64,
        "lazy_select64",
        &[Type::Bool, Type::Sig64, Type::Sig64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::LAZY_SELECT_U64,
        "lazy_select_u64",
        &[Type::Bool, Type::U64, Type::U64],
        Type::U64,
        Statefulness::Stateless,
        WORD_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::ENSURE,
        "ensure",
        &[Type::Bool],
        Type::Bool,
        Statefulness::Stateless,
        PREDICATE_RESOURCE,
    ),
    bounded_builtin(BuiltinId::SEQ_GET, "seq_get"),
    bounded_builtin(BuiltinId::STORE_FROM_SEQ, "store_from_seq"),
    bounded_builtin(BuiltinId::STORE_GET, "store_get"),
    bounded_builtin(BuiltinId::STORE_SET, "store_set"),
    bounded_builtin(BuiltinId::AT, "at"),
    bounded_builtin(BuiltinId::FOLD_SEQ, "fold_seq"),
    bounded_builtin(BuiltinId::FOLD_EVENTS, "fold_events"),
    bounded_builtin(BuiltinId::EACH_SEQ, "each_seq"),
    bounded_builtin(BuiltinId::EACH_EVENTS, "each_events"),
    bounded_builtin(BuiltinId::EMIT, "emit"),
    bounded_builtin(BuiltinId::SCHEDULER, "scheduler"),
    bounded_builtin(BuiltinId::SCHEDULE, "schedule"),
    bounded_builtin(BuiltinId::CANCEL, "cancel"),
    bounded_builtin(BuiltinId::RESCHEDULE, "reschedule"),
    bounded_builtin(BuiltinId::FIND, "find"),
    bounded_builtin(BuiltinId::CLEAR, "clear"),
    bounded_builtin(BuiltinId::EVENTS, "events"),
    stage7g_builtin(
        BuiltinId::WIDE_U64,
        "wide_u64",
        &[Type::U64],
        Type::Sig64,
        Statefulness::Stateless,
        WIDE_RESOURCE,
    ),
    stage7g_builtin(
        BuiltinId::PHASE_WITH_RESET,
        "phase_with_reset",
        &[Type::Bool, Type::Sig],
        Type::Sig64,
        Statefulness::Stateful,
        PHASE_STATE_RESOURCE,
    ),
    bounded_builtin(BuiltinId::SELECT_VALUE, "select_value"),
];

pub fn builtin_descriptor(id: BuiltinId) -> Option<&'static BuiltinDescriptor> {
    BUILTINS.get(id.index())
}

pub fn builtin_by_name(name: &str) -> Option<&'static BuiltinDescriptor> {
    BUILTINS.iter().find(|descriptor| descriptor.name == name)
}
