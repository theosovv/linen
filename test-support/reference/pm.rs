use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PmParameter {
    Frequency,
    Index,
    Modulation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PmError {
    pub parameter: PmParameter,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PmSine {
    phase: f64,
}

impl PmSine {
    pub const fn new() -> Self {
        Self { phase: 0.0 }
    }

    pub const fn phase(&self) -> f64 {
        self.phase
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    pub fn next_sample(
        &mut self,
        frequency: f32,
        index: f32,
        modulation: f32,
        sample_rate: u32,
    ) -> Result<f32, PmError> {
        self.next_sample_with_trigger(false, frequency, index, modulation, sample_rate)
    }

    pub fn next_sample_with_trigger(
        &mut self,
        trigger: bool,
        frequency: f32,
        index: f32,
        modulation: f32,
        sample_rate: u32,
    ) -> Result<f32, PmError> {
        assert!(sample_rate > 0, "the execution sample rate is validated");
        for (value, parameter) in [
            (frequency, PmParameter::Frequency),
            (index, PmParameter::Index),
            (modulation, PmParameter::Modulation),
        ] {
            if !value.is_finite() {
                return Err(PmError { parameter });
            }
        }

        let current_phase = if trigger { 0.0 } else { self.phase };
        let phase_deviation = f64::from(index) * f64::from(modulation);
        let output = ((2.0 * PI) * current_phase + phase_deviation).sin() as f32;
        self.phase =
            (current_phase + f64::from(frequency) / f64::from(sample_rate)).rem_euclid(1.0);
        debug_assert!(output.is_finite());
        Ok(output)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PmPair {
    modulator_phase: f64,
    carrier: PmSine,
}

impl PmPair {
    pub const fn new() -> Self {
        Self {
            modulator_phase: 0.0,
            carrier: PmSine::new(),
        }
    }

    pub const fn modulator_phase(&self) -> f64 {
        self.modulator_phase
    }

    pub const fn carrier_phase(&self) -> f64 {
        self.carrier.phase()
    }

    pub fn reset(&mut self) {
        self.modulator_phase = 0.0;
        self.carrier.reset();
    }

    pub fn next_sample(
        &mut self,
        carrier_frequency: f32,
        modulator_frequency: f32,
        index: f32,
        sample_rate: u32,
    ) -> f32 {
        self.next_sample_with_trigger(
            false,
            carrier_frequency,
            modulator_frequency,
            index,
            sample_rate,
        )
    }

    pub fn next_sample_with_trigger(
        &mut self,
        trigger: bool,
        carrier_frequency: f32,
        modulator_frequency: f32,
        index: f32,
        sample_rate: u32,
    ) -> f32 {
        assert!(sample_rate > 0, "the execution sample rate is validated");
        assert!(
            carrier_frequency.is_finite() && modulator_frequency.is_finite() && index.is_finite(),
            "the independent pair vector must use finite inputs"
        );
        let modulator_phase = if trigger { 0.0 } else { self.modulator_phase };
        let modulation = ((2.0 * PI) * modulator_phase).sin() as f32;
        let output = self
            .carrier
            .next_sample_with_trigger(trigger, carrier_frequency, index, modulation, sample_rate)
            .expect("validated pair inputs must produce a carrier sample");
        self.modulator_phase = (modulator_phase
            + f64::from(modulator_frequency) / f64::from(sample_rate))
        .rem_euclid(1.0);
        output
    }
}

pub fn stationary_sample(
    frame: usize,
    carrier_frequency: f32,
    modulator_frequency: f32,
    index: f32,
    sample_rate: u32,
) -> f32 {
    let sample_rate = f64::from(sample_rate);
    let carrier_phase = (frame as f64 * f64::from(carrier_frequency) / sample_rate).rem_euclid(1.0);
    let modulator_phase =
        (frame as f64 * f64::from(modulator_frequency) / sample_rate).rem_euclid(1.0);
    let modulation = ((2.0 * PI) * modulator_phase).sin() as f32;
    ((2.0 * PI) * carrier_phase + f64::from(index) * f64::from(modulation)).sin() as f32
}
