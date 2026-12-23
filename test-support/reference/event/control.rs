#![allow(dead_code)]

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlErrorKind {
    NonFiniteFrequency,
    NonPositiveFrequency,
    VelocityOutOfRange,
    NonFiniteValue,
    UnknownParameter,
    NoteIdExhausted,
    InvalidPattern,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlError {
    pub kind: ControlErrorKind,
    pub sample_index: u64,
    pub parameter: Option<ParameterId>,
}

impl ControlError {
    fn new(kind: ControlErrorKind, sample_index: u64) -> Self {
        Self {
            kind,
            sample_index,
            parameter: None,
        }
    }

    fn parameter(mut self, parameter: ParameterId) -> Self {
        self.parameter = Some(parameter);
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NoteId(pub u64);

#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteEvent {
    NoteOn {
        note_id: NoteId,
        frequency_hz: f32,
        velocity: f32,
    },
    NoteOff {
        note_id: NoteId,
    },
    NoteReset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonoState {
    pub active_note: Option<NoteId>,
    pub frequency_hz: f32,
    pub velocity: f32,
    pub gate: bool,
    pub trigger: bool,
}

pub fn mono_idle(frequency_hz: f32) -> MonoState {
    MonoState {
        active_note: None,
        frequency_hz,
        velocity: 0.0,
        gate: false,
        trigger: false,
    }
}

#[derive(Clone, Debug)]
pub struct MonoLatch {
    initial_frequency_hz: f32,
    active_note: Option<NoteId>,
    frequency_hz: f32,
    velocity: f32,
}

impl MonoLatch {
    pub fn new(frequency_hz: f32) -> Self {
        Self {
            initial_frequency_hz: frequency_hz,
            active_note: None,
            frequency_hz,
            velocity: 0.0,
        }
    }

    pub fn state(&self) -> MonoState {
        MonoState {
            active_note: self.active_note,
            frequency_hz: self.frequency_hz,
            velocity: self.velocity,
            gate: self.active_note.is_some(),
            trigger: false,
        }
    }

    pub fn next_batch(
        &mut self,
        sample_index: u64,
        events: &[NoteEvent],
    ) -> Result<MonoState, ControlError> {
        let checkpoint = self.clone();
        let result = self.reduce_batch(sample_index, events);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn reduce_batch(
        &mut self,
        sample_index: u64,
        events: &[NoteEvent],
    ) -> Result<MonoState, ControlError> {
        validate_frequency(self.frequency_hz, sample_index)?;
        validate_velocity(self.velocity, sample_index)?;
        let mut started = false;
        for event in events {
            match *event {
                NoteEvent::NoteOn {
                    note_id,
                    frequency_hz,
                    velocity,
                } => {
                    validate_frequency(frequency_hz, sample_index)?;
                    validate_velocity(velocity, sample_index)?;
                    self.active_note = Some(note_id);
                    self.frequency_hz = frequency_hz;
                    self.velocity = velocity;
                    started = true;
                }
                NoteEvent::NoteOff { note_id } => {
                    if self.active_note == Some(note_id) {
                        self.active_note = None;
                        started = false;
                    }
                }
                NoteEvent::NoteReset => {
                    self.active_note = None;
                    started = false;
                }
            }
        }
        let gate = self.active_note.is_some();
        Ok(MonoState {
            active_note: self.active_note,
            frequency_hz: self.frequency_hz,
            velocity: self.velocity,
            gate,
            trigger: gate && started,
        })
    }

    pub fn reset(&mut self) {
        self.active_note = None;
        self.frequency_hz = self.initial_frequency_hz;
        self.velocity = 0.0;
    }
}

fn validate_frequency(value: f32, sample_index: u64) -> Result<(), ControlError> {
    if !value.is_finite() {
        return Err(ControlError::new(
            ControlErrorKind::NonFiniteFrequency,
            sample_index,
        ));
    }
    if value <= 0.0 {
        return Err(ControlError::new(
            ControlErrorKind::NonPositiveFrequency,
            sample_index,
        ));
    }
    Ok(())
}

fn validate_velocity(value: f32, sample_index: u64) -> Result<(), ControlError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(ControlError::new(
            ControlErrorKind::VelocityOutOfRange,
            sample_index,
        ));
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct NoteIdCursor {
    next: u64,
    exhausted: bool,
}

impl Default for NoteIdCursor {
    fn default() -> Self {
        Self {
            next: 1,
            exhausted: false,
        }
    }
}

impl NoteIdCursor {
    pub fn new(next: u64, exhausted: bool) -> Self {
        Self { next, exhausted }
    }

    pub fn allocate(&mut self, sample_index: u64) -> Result<NoteId, ControlError> {
        if self.exhausted {
            return Err(ControlError::new(
                ControlErrorKind::NoteIdExhausted,
                sample_index,
            ));
        }
        let id = NoteId(self.next);
        if self.next == u64::MAX {
            self.exhausted = true;
        } else {
            self.next += 1;
        }
        Ok(id)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParameterId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterEvent {
    Set {
        parameter: ParameterId,
        value: f64,
    },
    LinearTo {
        parameter: ParameterId,
        target: f64,
        duration: u64,
    },
    ParameterReset {
        parameter: ParameterId,
    },
}

#[derive(Clone, Debug)]
struct ParameterState {
    id: ParameterId,
    initial: f64,
    current: f64,
    start: f64,
    target: f64,
    position: u64,
    duration: u64,
    active: bool,
}

impl ParameterState {
    fn new(id: ParameterId, initial: f64) -> Self {
        Self {
            id,
            initial,
            current: initial,
            start: initial,
            target: initial,
            position: 0,
            duration: 0,
            active: false,
        }
    }

    fn set(&mut self, value: f64) {
        self.current = value;
        self.start = value;
        self.target = value;
        self.position = 0;
        self.duration = 0;
        self.active = false;
    }

    fn advance(&mut self) {
        if !self.active {
            return;
        }
        self.position += 1;
        if self.position >= self.duration {
            self.set(self.target);
            return;
        }
        self.current =
            self.start + (self.target - self.start) * (self.position as f64 / self.duration as f64);
    }
}

#[derive(Clone, Debug)]
pub struct ParameterBank {
    parameters: Vec<ParameterState>,
}

impl ParameterBank {
    pub fn new(initial: &[(ParameterId, f64)]) -> Self {
        Self {
            parameters: initial
                .iter()
                .map(|(id, value)| ParameterState::new(*id, *value))
                .collect(),
        }
    }

    pub fn ids(&self) -> Vec<ParameterId> {
        self.parameters
            .iter()
            .map(|parameter| parameter.id)
            .collect()
    }

    pub fn value(&self, id: ParameterId) -> Option<f64> {
        self.parameters
            .iter()
            .find(|parameter| parameter.id == id)
            .map(|parameter| parameter.current)
    }

    pub fn next_frame(
        &mut self,
        sample_index: u64,
        events: &[ParameterEvent],
    ) -> Result<Vec<(ParameterId, f64)>, ControlError> {
        let checkpoint = self.clone();
        let result = self.reduce_frame(sample_index, events);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn reduce_frame(
        &mut self,
        sample_index: u64,
        events: &[ParameterEvent],
    ) -> Result<Vec<(ParameterId, f64)>, ControlError> {
        for event in events {
            let parameter = match *event {
                ParameterEvent::Set { parameter, .. }
                | ParameterEvent::LinearTo { parameter, .. }
                | ParameterEvent::ParameterReset { parameter } => parameter,
            };
            let Some(index) = self
                .parameters
                .iter()
                .position(|candidate| candidate.id == parameter)
            else {
                return Err(
                    ControlError::new(ControlErrorKind::UnknownParameter, sample_index)
                        .parameter(parameter),
                );
            };
            match *event {
                ParameterEvent::Set { value, .. } => {
                    if !value.is_finite() {
                        return Err(ControlError::new(
                            ControlErrorKind::NonFiniteValue,
                            sample_index,
                        )
                        .parameter(parameter));
                    }
                    self.parameters[index].set(value);
                }
                ParameterEvent::LinearTo {
                    target, duration, ..
                } => {
                    let current = self.parameters[index].current;
                    if !current.is_finite() || !target.is_finite() {
                        return Err(ControlError::new(
                            ControlErrorKind::NonFiniteValue,
                            sample_index,
                        )
                        .parameter(parameter));
                    }
                    if duration == 0 {
                        self.parameters[index].set(target);
                    } else {
                        let state = &mut self.parameters[index];
                        state.start = current;
                        state.target = target;
                        state.position = 0;
                        state.duration = duration;
                        state.active = true;
                    }
                }
                ParameterEvent::ParameterReset { .. } => {
                    let initial = self.parameters[index].initial;
                    if !initial.is_finite() {
                        return Err(ControlError::new(
                            ControlErrorKind::NonFiniteValue,
                            sample_index,
                        )
                        .parameter(parameter));
                    }
                    self.parameters[index].set(initial);
                }
            }
        }
        let output = self
            .parameters
            .iter()
            .map(|parameter| {
                if !parameter.current.is_finite() {
                    Err(
                        ControlError::new(ControlErrorKind::NonFiniteValue, sample_index)
                            .parameter(parameter.id),
                    )
                } else {
                    Ok((parameter.id, parameter.current))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        for parameter in &mut self.parameters {
            parameter.advance();
        }
        Ok(output)
    }

    pub fn reset(&mut self) {
        for parameter in &mut self.parameters {
            let initial = parameter.initial;
            parameter.set(initial);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ResetPhase {
    phase: f64,
}

impl ResetPhase {
    pub const fn new() -> Self {
        Self { phase: 0.0 }
    }

    pub const fn phase(&self) -> f64 {
        self.phase
    }

    pub fn next_sample(
        &mut self,
        sample_index: u64,
        reset: bool,
        frequency: f32,
        sample_rate: u32,
    ) -> Result<f64, ControlError> {
        if !frequency.is_finite() {
            return Err(ControlError::new(
                ControlErrorKind::NonFiniteFrequency,
                sample_index,
            ));
        }
        assert!(sample_rate > 0, "the execution sample rate is validated");
        let current = if reset { 0.0 } else { self.phase };
        let next = (current + f64::from(frequency) / f64::from(sample_rate)).rem_euclid(1.0);
        self.phase = next;
        Ok(current)
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }
}
