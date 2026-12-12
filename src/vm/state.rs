use crate::dsp::{
    BiquadLowpass, Delay, Feedback, Noise, OnePoleLowpass, Phase, Phasor, Saw, SawPolyblep, Sine,
    Square, SquarePolyblep, Triangle, WideFeedback, WordFeedback,
};

#[derive(Debug)]
pub(crate) enum NodeState {
    Sine(Sine),
    Phasor(Phasor),
    Saw(Saw),
    Square(Square),
    SawPolyblep(SawPolyblep),
    SquarePolyblep(SquarePolyblep),
    Triangle(Triangle),
    Noise(Noise),
    OnePoleLowpass(OnePoleLowpass),
    BiquadLowpass(BiquadLowpass),
    Delay(Delay),
    Feedback(Feedback),
    Phase(Phase),
    WideFeedback(WideFeedback),
    WordFeedback(WordFeedback),
}

impl NodeState {
    pub(crate) fn reset(&mut self) {
        match self {
            Self::Sine(state) => state.reset(),
            Self::Phasor(state) => state.reset(),
            Self::Saw(state) => state.reset(),
            Self::Square(state) => state.reset(),
            Self::SawPolyblep(state) => state.reset(),
            Self::SquarePolyblep(state) => state.reset(),
            Self::Triangle(state) => state.reset(),
            Self::Noise(state) => state.reset(),
            Self::OnePoleLowpass(state) => state.reset(),
            Self::BiquadLowpass(state) => state.reset(),
            Self::Delay(state) => state.reset(),
            Self::Feedback(state) => state.reset(),
            Self::Phase(state) => state.reset(),
            Self::WideFeedback(state) => state.reset(),
            Self::WordFeedback(state) => state.reset(),
        }
    }
}
