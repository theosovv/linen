use super::NonFiniteState;

#[derive(Clone, Debug, PartialEq)]
pub struct WideFeedback {
    initial: f64,
    current: f64,
}

impl WideFeedback {
    pub const fn new(initial: f64) -> Self {
        Self {
            initial,
            current: initial,
        }
    }

    pub const fn current(&self) -> f64 {
        self.current
    }

    pub fn reset(&mut self) {
        self.current = self.initial;
    }

    pub fn write(&mut self, value: f64) -> Result<(), NonFiniteState> {
        if !value.is_finite() {
            return Err(NonFiniteState);
        }
        self.current = value;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WordFeedback {
    initial: u64,
    current: u64,
}

impl WordFeedback {
    pub const fn new(initial: u64) -> Self {
        Self {
            initial,
            current: initial,
        }
    }

    pub const fn current(&self) -> u64 {
        self.current
    }

    pub fn reset(&mut self) {
        self.current = self.initial;
    }

    pub fn write(&mut self, value: u64) {
        self.current = value;
    }
}
