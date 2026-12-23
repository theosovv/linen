#![allow(dead_code)]

use super::{
    control::{ControlError, ControlErrorKind, NoteId, NoteIdCursor},
    model::{EventError, Frame, ScheduleResult, SchedulerId, Timed},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatternMode {
    OneShot,
    Loop { period: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub start: u64,
    pub mode: PatternMode,
    pub events: Vec<Timed>,
}

#[derive(Clone, Debug)]
pub struct PatternPlayer {
    scheduler: SchedulerId,
    pattern: Pattern,
    initial_start: u64,
    started: bool,
    stopped: bool,
    next_iteration: u64,
    note_ids: NoteIdCursor,
}

impl PatternPlayer {
    pub fn new(
        scheduler: SchedulerId,
        pattern: Pattern,
        sample_index: u64,
    ) -> Result<Self, ControlError> {
        match pattern.mode {
            PatternMode::OneShot => {}
            PatternMode::Loop { period } => {
                if period == 0 || pattern.events.iter().any(|event| event.at >= period) {
                    return Err(ControlError {
                        kind: ControlErrorKind::InvalidPattern,
                        sample_index,
                        parameter: None,
                    });
                }
            }
        }
        Ok(Self {
            scheduler,
            initial_start: pattern.start,
            next_iteration: pattern.start,
            pattern,
            started: false,
            stopped: false,
            note_ids: NoteIdCursor::default(),
        })
    }

    pub fn sync(&mut self, frame: &mut Frame<'_>) -> Result<Vec<ScheduleResult>, EventError> {
        if self.stopped || frame.current_sample() < self.pattern.start {
            return Ok(Vec::new());
        }
        match self.pattern.mode {
            PatternMode::OneShot => {
                if self.started {
                    return Ok(Vec::new());
                }
                let events = self.pattern.events.clone();
                let mut results = Vec::with_capacity(events.len());
                for event in events {
                    results.push(frame.schedule(self.scheduler, event.at, event.payload)?);
                }
                self.started = true;
                Ok(results)
            }
            PatternMode::Loop { period } => {
                if !self.started {
                    self.started = true;
                    self.next_iteration = self.pattern.start;
                }
                if self.next_iteration != frame.current_sample() {
                    return Ok(Vec::new());
                }
                let iteration = self.next_iteration;
                let events = self.pattern.events.clone();
                let mut results = Vec::with_capacity(events.len());
                for event in events {
                    let at = iteration.checked_add(event.at).ok_or_else(|| {
                        EventError::new(model_error_code(), frame.current_sample())
                    })?;
                    results.push(frame.schedule(self.scheduler, at, event.payload)?);
                }
                self.next_iteration = iteration
                    .checked_add(period)
                    .ok_or_else(|| EventError::new(model_error_code(), frame.current_sample()))?;
                Ok(results)
            }
        }
    }

    pub fn source_reset(&mut self, frame: &mut Frame<'_>) -> Result<u64, EventError> {
        let cleared = frame.clear(self.scheduler)?;
        self.started = false;
        self.stopped = true;
        self.next_iteration = self.pattern.start;
        self.note_ids.reset();
        Ok(cleared)
    }

    pub fn restart(&mut self, start: u64) {
        self.pattern.start = start;
        self.started = false;
        self.stopped = false;
        self.next_iteration = start;
        self.note_ids.reset();
    }

    pub fn reset(&mut self) {
        self.pattern.start = self.initial_start;
        self.started = false;
        self.stopped = false;
        self.next_iteration = self.initial_start;
        self.note_ids.reset();
    }

    pub fn allocate_note_id(&mut self, sample_index: u64) -> Result<NoteId, ControlError> {
        self.note_ids.allocate(sample_index)
    }

    pub const fn started(&self) -> bool {
        self.started
    }

    pub const fn stopped(&self) -> bool {
        self.stopped
    }
}

fn model_error_code() -> super::model::ErrorCode {
    super::model::ErrorCode::E4001
}
