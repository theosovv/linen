mod delay;
mod phase;
mod state;

use std::{error::Error, fmt};

pub use delay::{Delay, Feedback};
pub use phase::Phase;
pub use state::{WideFeedback, WordFeedback};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NonFiniteFrequency;

impl fmt::Display for NonFiniteFrequency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("oscillator frequency must be finite")
    }
}

impl Error for NonFiniteFrequency {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NonFiniteState;

impl fmt::Display for NonFiniteState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("audio input, parameter, or state must be finite")
    }
}

impl Error for NonFiniteState {}
