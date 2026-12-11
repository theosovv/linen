pub fn stack_parallel(frames: usize, sample_rate: u32) -> Vec<f32> {
    let rate = f64::from(sample_rate);
    let mut serial_carrier_phase = 0.0_f64;
    let mut serial_modulator_phase = 0.0_f64;
    let mut parallel_left_phase = 0.0_f64;
    let mut parallel_right_phase = 0.0_f64;
    let mut output = Vec::with_capacity(frames);

    for _ in 0..frames {
        let modulation = (std::f64::consts::TAU * serial_modulator_phase).sin() as f32 * 2.0;
        let serial = (std::f64::consts::TAU * serial_carrier_phase).sin() as f32 * 0.25;
        let parallel = (std::f64::consts::TAU * parallel_left_phase).sin() as f32 * 0.25
            + (std::f64::consts::TAU * parallel_right_phase).sin() as f32 * 0.1;
        output.push(serial + parallel);

        serial_carrier_phase =
            (serial_carrier_phase + f64::from(480.0_f32 + modulation) / rate).rem_euclid(1.0);
        serial_modulator_phase = (serial_modulator_phase + 240.0 / rate).rem_euclid(1.0);
        parallel_left_phase = (parallel_left_phase + 480.0 / rate).rem_euclid(1.0);
        parallel_right_phase = (parallel_right_phase + 240.0 / rate).rem_euclid(1.0);
    }

    output
}
