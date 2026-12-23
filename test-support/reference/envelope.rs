pub const MAX_EXACT_POSITION: f64 = 9_007_199_254_740_992.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Parameter {
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvelopeErrorKind {
    NonFinite,
    NegativeDuration,
    DurationTooLong,
    SustainOutOfRange,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EnvelopeError {
    pub parameter: Parameter,
    pub kind: EnvelopeErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parameters {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

#[derive(Clone, Copy, Debug)]
struct ValidatedParameters {
    attack: f64,
    decay: f64,
    sustain: f64,
    release: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Segment {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Debug)]
pub struct Adsr {
    segment: Segment,
    previous_gate: bool,
    level: f64,
    start: f64,
    target: f64,
    position: f64,
    duration: f64,
}

impl Default for Adsr {
    fn default() -> Self {
        Self {
            segment: Segment::Idle,
            previous_gate: false,
            level: 0.0,
            start: 0.0,
            target: 0.0,
            position: 0.0,
            duration: 0.0,
        }
    }
}

impl Adsr {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub const fn segment(&self) -> Segment {
        self.segment
    }

    pub const fn level(&self) -> f64 {
        self.level
    }

    pub fn next_sample(
        &mut self,
        gate: bool,
        parameters: Parameters,
        sample_rate: u32,
    ) -> Result<f32, EnvelopeError> {
        self.next_sample_with_trigger(gate, false, parameters, sample_rate)
    }

    pub fn next_sample_with_trigger(
        &mut self,
        gate: bool,
        trigger: bool,
        parameters: Parameters,
        sample_rate: u32,
    ) -> Result<f32, EnvelopeError> {
        assert!(sample_rate > 0, "the execution sample rate is validated");
        let parameters = validate(parameters, sample_rate)?;
        let rising = gate && (trigger || !self.previous_gate);
        let falling = !gate && self.previous_gate;

        if rising {
            self.segment = Segment::Attack;
            self.duration = 0.0;
        } else if falling && self.segment != Segment::Idle {
            self.segment = Segment::Release;
            self.duration = 0.0;
        }

        self.resolve_instantaneous(parameters, sample_rate);
        let output = self.level;
        self.advance(sample_rate);
        self.previous_gate = gate;

        debug_assert!(output.is_finite());
        Ok(output as f32)
    }

    fn resolve_instantaneous(&mut self, parameters: ValidatedParameters, sample_rate: u32) {
        loop {
            match self.segment {
                Segment::Attack if self.duration == 0.0 => {
                    self.start = self.level;
                    self.target = 1.0;
                    self.position = 0.0;
                    self.duration = parameters.attack * f64::from(sample_rate);
                    if self.duration == 0.0 || self.start == self.target {
                        self.level = self.target;
                        self.segment = Segment::Decay;
                        self.duration = 0.0;
                    }
                }
                Segment::Decay if self.duration == 0.0 => {
                    self.start = self.level;
                    self.target = parameters.sustain;
                    self.position = 0.0;
                    self.duration = parameters.decay * f64::from(sample_rate);
                    if self.duration == 0.0 || self.start == self.target {
                        self.level = self.target;
                        self.segment = Segment::Sustain;
                        self.duration = 0.0;
                    }
                }
                Segment::Release if self.duration == 0.0 => {
                    self.start = self.level;
                    self.target = 0.0;
                    self.position = 0.0;
                    self.duration = parameters.release * f64::from(sample_rate);
                    if self.duration == 0.0 || self.start == self.target {
                        self.level = self.target;
                        self.segment = Segment::Idle;
                        self.duration = 0.0;
                    }
                }
                _ => break,
            }
        }
    }

    fn advance(&mut self, _sample_rate: u32) {
        if self.duration == 0.0 {
            return;
        }

        let next_position = self.position + 1.0;
        if next_position >= self.duration {
            self.level = self.target;
            self.position = 0.0;
            self.duration = 0.0;
            self.segment = match self.segment {
                Segment::Attack => Segment::Decay,
                Segment::Decay => Segment::Sustain,
                Segment::Release => Segment::Idle,
                Segment::Idle | Segment::Sustain => {
                    panic!("idle and sustain have no timed duration")
                }
            };
        } else {
            self.position = next_position;
            self.level = self.start + (self.target - self.start) * (self.position / self.duration);
        }
    }
}

fn validate(
    parameters: Parameters,
    sample_rate: u32,
) -> Result<ValidatedParameters, EnvelopeError> {
    Ok(ValidatedParameters {
        attack: duration(parameters.attack, Parameter::Attack, sample_rate)?,
        decay: duration(parameters.decay, Parameter::Decay, sample_rate)?,
        sustain: sustain(parameters.sustain)?,
        release: duration(parameters.release, Parameter::Release, sample_rate)?,
    })
}

fn duration(value: f32, parameter: Parameter, sample_rate: u32) -> Result<f64, EnvelopeError> {
    if !value.is_finite() {
        return Err(EnvelopeError {
            parameter,
            kind: EnvelopeErrorKind::NonFinite,
        });
    }
    let value = f64::from(value);
    if value < 0.0 {
        return Err(EnvelopeError {
            parameter,
            kind: EnvelopeErrorKind::NegativeDuration,
        });
    }
    if value * f64::from(sample_rate) > MAX_EXACT_POSITION {
        return Err(EnvelopeError {
            parameter,
            kind: EnvelopeErrorKind::DurationTooLong,
        });
    }
    Ok(normalize_zero(value))
}

fn sustain(value: f32) -> Result<f64, EnvelopeError> {
    if !value.is_finite() {
        return Err(EnvelopeError {
            parameter: Parameter::Sustain,
            kind: EnvelopeErrorKind::NonFinite,
        });
    }
    let value = f64::from(value);
    if !(0.0..=1.0).contains(&value) {
        return Err(EnvelopeError {
            parameter: Parameter::Sustain,
            kind: EnvelopeErrorKind::SustainOutOfRange,
        });
    }
    Ok(normalize_zero(value))
}

fn normalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}
