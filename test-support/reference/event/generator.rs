#![allow(dead_code)]

use super::model::{EventId, HostInput, Operation, QueueId, SchedulerId, StoreId, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedFrame {
    pub inputs: Vec<HostInput>,
    pub operations: Vec<Operation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedScript {
    pub frames: Vec<GeneratedFrame>,
}

pub fn script(seed: u64, frame_count: usize, operations_per_frame: usize) -> GeneratedScript {
    let mut rng = FixedRng::new(seed);
    let frames = (0..frame_count)
        .map(|frame| {
            let current = frame as u64;
            let inputs = if rng.below(3) == 0 {
                vec![HostInput {
                    queue: QueueId(0),
                    at: current,
                    payload: Value::U64(rng.below(8)),
                }]
            } else {
                Vec::new()
            };
            let operations = (0..operations_per_frame)
                .map(|_| operation(&mut rng, current))
                .collect();
            GeneratedFrame { inputs, operations }
        })
        .collect();
    GeneratedScript { frames }
}

fn operation(rng: &mut FixedRng, current: u64) -> Operation {
    let scheduler = SchedulerId(0);
    let id = EventId(rng.below(24));
    match rng.below(10) {
        0 => Operation::Emit {
            queue: QueueId(2),
            payload: Value::U64(rng.below(8)),
        },
        1 | 2 => Operation::Schedule {
            scheduler,
            at: current + rng.below(4),
            payload: Value::U64(rng.below(8)),
        },
        3 => Operation::Schedule {
            scheduler,
            at: current.saturating_sub(rng.below(2)),
            payload: Value::U64(rng.below(8)),
        },
        4 => Operation::Cancel { scheduler, id },
        5 | 6 => Operation::Reschedule {
            scheduler,
            id,
            new_at: current + rng.below(4),
        },
        7 => Operation::Find { scheduler, id },
        8 if rng.below(4) == 0 => Operation::Clear { scheduler },
        8 => Operation::StoreGet {
            store: StoreId(0),
            index: rng.below(2),
        },
        _ => Operation::StoreSet {
            store: StoreId(0),
            index: rng.below(2),
            value: Value::U64(rng.below(16)),
        },
    }
}

#[derive(Clone)]
struct FixedRng(u64);

impl FixedRng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, upper: u64) -> u64 {
        self.next() % upper
    }
}
