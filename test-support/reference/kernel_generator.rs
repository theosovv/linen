struct FixedRng(u64);

impl FixedRng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0xD1B5_4A32_D192_ED03)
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

pub fn program(seed: u64) -> String {
    let mut rng = FixedRng::new(seed);
    let wide = wide_expr(&mut rng, 3);
    let audio = audio_expr(&mut rng, 3);
    let word = word_expr(&mut rng, 3);
    format!(
        "let wide_value = {wide}; let audio_value = {audio}; let word_value = {word}; let out = narrow(ensure_finite64(wide_value)) + ensure_finite32(audio_value) + narrow_u64(word_value) * 0; render 4ms;"
    )
}

fn wide_expr(rng: &mut FixedRng, depth: usize) -> String {
    if depth == 0 {
        return match rng.below(4) {
            0 => "phase(240)".into(),
            1 => "wide(0.25)".into(),
            2 => "wide(narrow(0.5))".into(),
            _ => format!("wide({})", 1 + rng.below(4)),
        };
    }
    let next = depth - 1;
    match rng.below(12) {
        0 => format!("({} + {})", wide_expr(rng, next), wide_expr(rng, next)),
        1 => format!("({} - {})", wide_expr(rng, next), wide_expr(rng, next)),
        2 => format!("({} * 0.5)", wide_expr(rng, next)),
        3 => format!("({} / 2)", wide_expr(rng, next)),
        4 => format!("(-{})", wide_expr(rng, next)),
        5 => format!("sin64({})", wide_expr(rng, next)),
        6 => format!("cos64({})", wide_expr(rng, next)),
        7 => format!("abs64({})", wide_expr(rng, next)),
        8 => format!("min64({}, 0.75)", wide_expr(rng, next)),
        9 => format!("max64({}, -0.75)", wide_expr(rng, next)),
        10 => format!(
            "lazy_select64({} < 0.5, {} + 0.25, {} - 0.25)",
            wide_expr(rng, next),
            wide_expr(rng, next),
            wide_expr(rng, next)
        ),
        _ => format!(
            "select64({} >= 0, {}, exp64(0.1))",
            wide_expr(rng, next),
            wide_expr(rng, next)
        ),
    }
}

fn audio_expr(rng: &mut FixedRng, depth: usize) -> String {
    if depth == 0 {
        return match rng.below(3) {
            0 => "narrow(phase(480))".into(),
            1 => "narrow(0.125)".into(),
            _ => "narrow(wide(narrow(0.75)))".into(),
        };
    }
    let next = depth - 1;
    match rng.below(11) {
        0 => format!("({} + {})", audio_expr(rng, next), audio_expr(rng, next)),
        1 => format!("({} - {})", audio_expr(rng, next), audio_expr(rng, next)),
        2 => format!("({} * 0.5)", audio_expr(rng, next)),
        3 => format!("({} / 2)", audio_expr(rng, next)),
        4 => format!("(-{})", audio_expr(rng, next)),
        5 => format!("sin32({})", audio_expr(rng, next)),
        6 => format!("cos32({})", audio_expr(rng, next)),
        7 => format!("min32({}, 0.75)", audio_expr(rng, next)),
        8 => format!("max32({}, -0.75)", audio_expr(rng, next)),
        9 => format!(
            "lazy_select32({} < 0.5, {} + 0.125, {} - 0.125)",
            audio_expr(rng, next),
            audio_expr(rng, next),
            audio_expr(rng, next)
        ),
        _ => format!(
            "select32({} >= 0, {}, 0.25)",
            audio_expr(rng, next),
            audio_expr(rng, next)
        ),
    }
}

fn word_expr(rng: &mut FixedRng, depth: usize) -> String {
    if depth == 0 {
        return match rng.below(4) {
            0 => "0xFFFFFFFFFFFFFFFF".into(),
            1 => "0x0000000000000000".into(),
            2 => format!("0x{:016X}", rng.next()),
            _ => "0x000000000000002A".into(),
        };
    }
    let next = depth - 1;
    match rng.below(10) {
        0 => format!("({} + {})", word_expr(rng, next), word_expr(rng, next)),
        1 => format!("({} - {})", word_expr(rng, next), word_expr(rng, next)),
        2 => format!("({} * 0x0000000000000003)", word_expr(rng, next)),
        3 => format!("(-{})", word_expr(rng, next)),
        4 => format!("({} ^ 0x9E3779B97F4A7C15)", word_expr(rng, next)),
        5 => format!("({} << {})", word_expr(rng, next), word_expr(rng, next)),
        6 => format!("({} >> {})", word_expr(rng, next), word_expr(rng, next)),
        7 => format!(
            "lazy_select_u64({} < {}, {}, {})",
            word_expr(rng, next),
            word_expr(rng, next),
            word_expr(rng, next),
            word_expr(rng, next)
        ),
        8 => format!(
            "select_u64({} == {}, {}, 0xFFFFFFFFFFFFFFFF)",
            word_expr(rng, next),
            word_expr(rng, next),
            word_expr(rng, next)
        ),
        _ => format!(
            "select_u64({} != {}, {}, 0x0000000000000000)",
            word_expr(rng, next),
            word_expr(rng, next),
            word_expr(rng, next)
        ),
    }
}
