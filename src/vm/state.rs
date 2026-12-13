use crate::dsp::{Delay, Feedback, Phase, WideFeedback, WordFeedback};

#[derive(Debug)]
pub(crate) enum NodeState {
    Delay(Delay),
    Feedback(Feedback),
    Phase(Phase),
    WideFeedback(WideFeedback),
    WordFeedback(WordFeedback),
}

impl NodeState {
    pub(crate) fn reset(&mut self) {
        match self {
            Self::Delay(state) => state.reset(),
            Self::Feedback(state) => state.reset(),
            Self::Phase(state) => state.reset(),
            Self::WideFeedback(state) => state.reset(),
            Self::WordFeedback(state) => state.reset(),
        }
    }
}
