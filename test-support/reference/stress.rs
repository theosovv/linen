#![allow(dead_code)]

use linen::module::ModuleSourceSet;

pub const MODULES: [(&str, &str); 3] = [
    (
        "stdlib/oscillators.ln",
        include_str!("../../stdlib/oscillators.ln"),
    ),
    ("stdlib/filters.ln", include_str!("../../stdlib/filters.ln")),
    ("stdlib/random.ln", include_str!("../../stdlib/random.ln")),
];

pub fn source_entry() -> String {
    entry(true)
}

pub fn native_entry() -> String {
    entry(false)
}

fn entry(source: bool) -> String {
    let mut text = String::new();
    if source {
        text.push_str(concat!(
            "use \"stdlib/oscillators.ln\" as oscillators; ",
            "use \"stdlib/filters.ln\" as filters; ",
            "use \"stdlib/random.ln\" as random; "
        ));
    }
    let (saw, square, noise, biquad, one_pole) = if source {
        (
            "oscillators.saw_polyblep",
            "oscillators.square_polyblep",
            "random.noise",
            "filters.biquad_lowpass",
            "filters.one_pole_lowpass",
        )
    } else {
        (
            "saw_polyblep",
            "square_polyblep",
            "noise",
            "biquad_lowpass",
            "one_pole_lowpass",
        )
    };
    for index in 0..16 {
        let frequency = 240 + 17 * index;
        let seed = 42 + 7919 * index;
        let cutoff = 1200 + 31 * index;
        text.push_str(&format!(
            "let raw_{index} = 0.20 * {saw}({frequency}) + 0.10 * {square}({}) + 0.02 * {noise}({seed}); ",
            2 * frequency
        ));
        text.push_str(&format!(
            "let filtered_{index} = {one_pole}({biquad}(raw_{index}, {cutoff}, 0.707), 4000); "
        ));
    }
    text.push_str("let out = (");
    for index in 0..16 {
        if index > 0 {
            text.push_str(" + ");
        }
        text.push_str(&format!("filtered_{index}"));
    }
    text.push_str(") / 16; render 200ms;");
    text
}

pub fn sources() -> ModuleSourceSet {
    let mut sources = ModuleSourceSet::new("source_dsp_stress_16.ln", source_entry()).unwrap();
    for (path, source) in MODULES {
        sources.add_module(path, source).unwrap();
    }
    sources
}

pub fn graph_text() -> String {
    let mut text = source_entry();
    for (path, source) in MODULES {
        text.push_str(path);
        text.push_str(source);
    }
    text
}
