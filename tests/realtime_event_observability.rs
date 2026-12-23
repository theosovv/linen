use std::sync::Arc;

use linen::{
    EngineConfig, EventConfig, EventPolicy, EventPolicyEntry, EventPolicyReason, QueueId,
    RealtimeCallback, RenderConfig,
};

#[test]
fn spec_4_11_fake_realtime_exposes_matching_event_trace_and_report() {
    let source = r#"
event output bus: Events<Sig, 2>;
let values: Seq<Sig, 3> = [1.0, 2.0, 3.0];
let effects = each_seq(values, (element) => emit(bus, element));
let out: Sig = fold_events(bus, 0.0, (state, occurrence) => state + occurrence.payload);
render 1ms;
"#;
    let program = Arc::new(
        linen::compile_executable(source, RenderConfig::default())
            .unwrap()
            .result
            .expect("source must compile"),
    );
    let engine_config = EngineConfig {
        sample_rate: 48_000,
        block_size: 64,
        ..EngineConfig::default()
    };
    let event_config = EventConfig {
        max_event_mutations_per_frame: u64::MAX,
        policies: vec![EventPolicyEntry {
            queue: QueueId::new(0),
            reason: EventPolicyReason::CurrentOverflow,
            policy: EventPolicy::Drop,
        }],
        trace_capacity: Some(8),
    };

    let owned = program
        .create_owned_engine_with_event_config(engine_config, &event_config)
        .unwrap();
    let (mut callback, _monitor) = RealtimeCallback::from_engine(owned).unwrap();
    let mut offline = program
        .create_engine_with_event_config(engine_config, &event_config)
        .unwrap();

    let frame_chunks = [3_usize, 64, 17, 128, 5, 64, 64, 32, 64, 64];
    for frames in frame_chunks {
        let mut rt_output = vec![0.0_f32; frames];
        let mut offline_output = vec![0.0_f32; frames];
        callback.render_output(&mut rt_output);
        for chunk in offline_output.chunks_mut(64) {
            offline.render_into(chunk).unwrap();
        }
        assert_eq!(
            rt_output, offline_output,
            "audio parity across frame chunks"
        );
        assert_eq!(callback.event_trace(), offline.event_trace());
        assert_eq!(callback.event_report(), offline.event_report());
    }
    assert!(callback.event_trace().unwrap().overflow());
    assert!(
        callback
            .event_report()
            .unwrap()
            .get(QueueId::new(0), EventPolicyReason::CurrentOverflow)
            .unwrap()
            .counters
            .dropped_count
            > 0
    );

    // Reset on both restores empty trace/report and reproduces fresh run on replay.
    callback.reset();
    offline.reset();
    for frames in frame_chunks {
        let mut rt_output = vec![0.0_f32; frames];
        let mut offline_output = vec![0.0_f32; frames];
        callback.render_output(&mut rt_output);
        for chunk in offline_output.chunks_mut(64) {
            offline.render_into(chunk).unwrap();
        }
        assert_eq!(rt_output, offline_output);
        assert_eq!(callback.event_trace(), offline.event_trace());
        assert_eq!(callback.event_report(), offline.event_report());
    }
}
