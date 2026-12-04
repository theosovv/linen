use super::NonFiniteState;

#[derive(Clone, Debug, PartialEq)]
pub struct Delay {
    buffer: Vec<f32>,
    cursor: usize,
}

impl Delay {
    pub fn new(frames: usize) -> Self {
        assert!(frames > 0, "verified delay length must be positive");
        Self {
            buffer: vec![0.0; frames],
            cursor: 0,
        }
    }

    pub fn frames(&self) -> usize {
        self.buffer.len()
    }

    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.cursor = 0;
    }

    pub fn next_sample(&mut self, input: f32) -> Result<f32, NonFiniteState> {
        if !input.is_finite() {
            return Err(NonFiniteState);
        }

        let output = self.buffer[self.cursor];

        self.buffer[self.cursor] = input;
        self.cursor = (self.cursor + 1) % self.buffer.len();

        Ok(output)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    initial: f32,
    current: f32,
}

impl Feedback {
    pub const fn new(initial: f32) -> Self {
        Self {
            initial,
            current: initial,
        }
    }

    pub const fn current(&self) -> f32 {
        self.current
    }

    pub fn reset(&mut self) {
        self.current = self.initial;
    }

    pub const fn read(&self) -> f32 {
        self.current
    }

    pub fn write(&mut self, value: f32) -> Result<(), NonFiniteState> {
        if !value.is_finite() {
            return Err(NonFiniteState);
        }

        self.current = value;
        Ok(())
    }
}
