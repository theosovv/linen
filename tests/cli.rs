#[path = "../test-support/reference/mod.rs"]
mod reference;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_TEMP_ID: AtomicUsize = AtomicUsize::new(0);

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linen"))
        .args(arguments)
        .output()
        .expect("the linen binary should run")
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).expect("stdout should be UTF-8")
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).expect("stderr should be UTF-8")
}

struct TempSource {
    directory: PathBuf,
    path: PathBuf,
}

impl TempSource {
    fn new(name: &str, contents: &str) -> Self {
        let unique = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "linen-stage-1a-{}-{unique}-{name}",
            std::process::id()
        ));
        let path = directory.join(format!("{name}.ln"));
        fs::create_dir_all(&directory).expect("the temporary directory should be created");
        fs::write(&path, contents).expect("the temporary source should be written");
        Self { directory, path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempSource {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn no_arguments_prints_help() {
    let output = run(&[]);

    assert!(output.status.success());
    assert!(stdout(&output).contains("Usage:\n  linen --help"));
    assert!(stderr(&output).is_empty());
}

#[test]
fn help_flags_print_help() {
    for flag in ["-h", "--help"] {
        let output = run(&[flag]);

        assert!(output.status.success(), "{flag} should succeed");
        assert!(stdout(&output).contains("linen "));
        assert!(stdout(&output).contains("  linen --version"));
        assert!(stdout(&output).contains("  linen check <input.ln>"));
        assert!(stdout(&output).contains("  linen render <input.ln> --output <output.wav>"));
        assert!(stdout(&output).contains("  linen run <input.ln> --output <output.wav>"));
        assert!(stdout(&output).contains("  linen play <input.ln>"));
        assert!(stderr(&output).is_empty());
    }
}

#[test]
fn version_flags_print_the_package_version() {
    for flag in ["-V", "--version"] {
        let output = run(&[flag]);

        assert!(output.status.success(), "{flag} should succeed");
        assert_eq!(
            stdout(&output),
            format!("linen {}\n", env!("CARGO_PKG_VERSION"))
        );
        assert!(stderr(&output).is_empty());
    }
}

#[test]
fn unsupported_arguments_are_a_usage_error() {
    let output = run(&["check"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).starts_with(
            "error: expected --help, --version, check <input.ln>, render/run <input.ln> --output <output.wav>, or play <input.ln>\n"
        )
    );
}

#[test]
fn spec_6_1_check_accepts_valid_stage_1_syntax_without_output() {
    let source = TempSource::new("valid", include_str!("../fixtures/valid/stage-01-beep.ln"));
    let output = run(&["check", source.path().to_str().expect("UTF-8 path")]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).is_empty());
}

#[test]
fn spec_9_stage_2_check_runs_name_and_type_semantics() {
    let source = TempSource::new(
        "semantics-deferred",
        include_str!("../fixtures/valid/stage-01-semantics-deferred.ln"),
    );
    let output = run(&["check", source.path().to_str().expect("UTF-8 path")]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E2001]"));
    assert!(stderr(&output).contains("semantics-deferred.ln:1:13"));
}

#[test]
fn spec_6_1_syntax_errors_use_stderr_exit_1_and_a_source_location() {
    let source = TempSource::new(
        "unknown-character",
        include_str!("../fixtures/invalid/stage-01-unknown-character.ln"),
    );
    let output = run(&["check", source.path().to_str().expect("UTF-8 path")]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E1000]"));
    assert!(stderr(&output).contains("unknown-character.ln:1:11"));
}

#[test]
fn spec_6_1_source_file_errors_use_exit_2_and_e5000() {
    let path =
        std::env::temp_dir().join(format!("linen-stage-1a-{}-missing.ln", std::process::id()));
    let _ = fs::remove_file(&path);
    let output = run(&["check", path.to_str().expect("UTF-8 path")]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E5000]"));
}

#[test]
fn spec_6_1_invalid_utf8_is_a_file_error_not_a_panic() {
    let source = TempSource::new("invalid-utf8", "placeholder");
    fs::write(source.path(), [0xff, 0xfe]).expect("invalid UTF-8 should be written");
    let output = run(&["check", source.path().to_str().expect("UTF-8 path")]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E5000]"));
}

#[test]
fn spec_6_1_check_rejects_missing_and_extra_arguments() {
    for arguments in [vec!["check"], vec!["check", "input.ln", "extra"]] {
        let output = run(&arguments);

        assert_eq!(output.status.code(), Some(2));
        assert!(stdout(&output).is_empty());
        assert!(stderr(&output).contains("check <input.ln>"));
    }
}

#[test]
fn spec_6_1_source_diagnostics_use_only_file_name_across_parent_directories() {
    let invalid = include_str!("../fixtures/invalid/stage-01-unknown-character.ln");
    let first = TempSource::new("shared", invalid);
    let second = TempSource::new("shared", invalid);

    assert_ne!(first.path().parent(), second.path().parent());

    let first_output = run(&["check", first.path().to_str().expect("UTF-8 path")]);
    let second_output = run(&["check", second.path().to_str().expect("UTF-8 path")]);

    assert_eq!(first_output.status.code(), Some(1));
    assert_eq!(second_output.status.code(), Some(1));
    assert!(stdout(&first_output).is_empty());
    assert!(stdout(&second_output).is_empty());
    assert_eq!(stderr(&first_output), stderr(&second_output));
    assert!(stderr(&first_output).contains("shared.ln:1:11"));

    for source in [&first, &second] {
        let parent = source
            .path()
            .parent()
            .expect("the source has a parent directory")
            .to_str()
            .expect("the temporary parent is UTF-8");
        assert!(!stderr(&first_output).contains(parent));
    }
}

#[test]
fn spec_5_11_independent_cli_processes_have_identical_results() {
    let sources = [
        TempSource::new(
            "repeat-valid",
            include_str!("../fixtures/valid/stage-01-beep.ln"),
        ),
        TempSource::new(
            "repeat-invalid",
            include_str!("../fixtures/invalid/stage-01-unknown-character.ln"),
        ),
    ];

    for source in sources {
        let arguments = ["check", source.path().to_str().expect("UTF-8 path")];
        let first = run(&arguments);
        let second = run(&arguments);

        assert_eq!(first.status.code(), second.status.code());
        assert_eq!(stdout(&first), stdout(&second));
        assert_eq!(stderr(&first), stderr(&second));
    }
}

fn output_path(source: &TempSource, name: &str) -> PathBuf {
    source.directory.join(name)
}

fn run_output(source: &TempSource, name: &str, extra: &[&str]) -> (Output, PathBuf) {
    let output_path = output_path(source, name);
    let mut arguments = vec![
        "run",
        source.path().to_str().expect("UTF-8 source path"),
        "--output",
        output_path.to_str().expect("UTF-8 output path"),
    ];
    arguments.extend_from_slice(extra);
    (run(&arguments), output_path)
}

fn assert_no_temporary_files(source: &TempSource) {
    let temporary_files: Vec<_> = fs::read_dir(&source.directory)
        .expect("the temporary directory should be readable")
        .map(|entry| {
            entry
                .expect("directory entry should be readable")
                .file_name()
        })
        .filter(|name| name.to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(temporary_files.is_empty(), "leftovers: {temporary_files:?}");
}

#[test]
fn spec_6_1_render_and_run_validate_required_and_duplicate_arguments_before_io() {
    for command in ["render", "run"] {
        for arguments in [
            vec![command],
            vec![command, "input.ln"],
            vec![command, "--output", "out.wav"],
            vec![command, "input.ln", "--output", "out.wav", "--unknown"],
            vec![
                command,
                "input.ln",
                "--output",
                "out.wav",
                "--sample-rate",
                "48000",
                "--sample-rate",
                "48000",
            ],
        ] {
            let output = run(&arguments);
            assert_eq!(output.status.code(), Some(2), "arguments: {arguments:?}");
            assert!(stdout(&output).is_empty());
        }
    }
}

#[test]
fn spec_6_4_invalid_numeric_render_options_are_e4000_exit_2() {
    for (option, value) in [
        ("--sample-rate", "7999"),
        ("--sample-rate", "384001"),
        ("--sample-rate", "abc"),
        ("--block-size", "0"),
        ("--block-size", "abc"),
        ("--max-seconds", "-1"),
        ("--max-seconds", "abc"),
    ] {
        for command in ["render", "run"] {
            let output = run(&[
                command,
                "missing.ln",
                "--output",
                "unused.wav",
                option,
                value,
            ]);
            assert_eq!(output.status.code(), Some(2), "{command} {option} {value}");
            assert!(stdout(&output).is_empty());
            assert!(
                stderr(&output).contains("error[E4000]"),
                "{command} {option} {value}"
            );
            assert!(
                stderr(&output).contains(value),
                "{command} {option} {value}"
            );
        }
    }
}

#[test]
fn spec_6_1_run_creates_beep_wav_and_prints_a_short_report() {
    let source = TempSource::new("beep", include_str!("../fixtures/valid/stage-01-beep.ln"));
    let (output, wav_path) = run_output(&source, "beep.wav", &[]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stderr(&output).is_empty());
    assert!(stdout(&output).contains(&format!("output: {}", wav_path.display())));
    assert!(stdout(&output).contains("samples: 96000"));
    assert!(stdout(&output).contains("sample rate: 48000 Hz"));
    assert!(stdout(&output).contains("duration: 2 s"));
    assert_eq!(
        fs::metadata(&wav_path).expect("the WAV should exist").len(),
        44 + 96_000 * 2
    );
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6_1_run_honors_sample_rate_and_block_size_without_changing_samples() {
    let source = TempSource::new(
        "short",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480); render 1ms;",
    );
    let (first, first_path) = run_output(
        &source,
        "first.wav",
        &["--sample-rate", "8000", "--block-size", "1"],
    );
    let (second, second_path) = run_output(
        &source,
        "second.wav",
        &["--sample-rate", "8000", "--block-size", "256"],
    );

    assert!(first.status.success(), "stderr: {}", stderr(&first));
    assert!(second.status.success(), "stderr: {}", stderr(&second));
    assert!(stdout(&first).contains("samples: 8"));
    assert!(stdout(&second).contains("samples: 8"));
    assert_eq!(
        fs::read(&first_path).unwrap(),
        fs::read(&second_path).unwrap()
    );
}

#[test]
fn spec_6_1_existing_output_requires_force_and_is_not_modified_on_usage_error() {
    let source = TempSource::new("beep", include_str!("../fixtures/valid/stage-01-beep.ln"));
    let wav_path = output_path(&source, "beep.wav");
    fs::write(&wav_path, b"original").expect("the existing output should be written");
    let (output, _) = run_output(&source, "beep.wav", &[]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("error[E5000]"));
    assert!(stderr(&output).contains("--force"));
    assert_eq!(fs::read(&wav_path).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn regression_stage_02_broken_symlink_output_requires_force() {
    use std::os::unix::fs::symlink;

    let source = TempSource::new(
        "atomic-output",
        include_str!("../fixtures/regression/stage-02-atomic-output.ln"),
    );
    let wav_path = output_path(&source, "linked.wav");
    symlink("missing-target.wav", &wav_path).expect("the broken symlink should be created");
    let (output, _) = run_output(&source, "linked.wav", &[]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("error[E5000]"));
    assert!(stderr(&output).contains("--force"));
    assert!(
        fs::symlink_metadata(&wav_path)
            .expect("the original symlink should remain")
            .file_type()
            .is_symlink()
    );
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6_1_force_replaces_existing_output_only_after_success() {
    let source = TempSource::new("beep", include_str!("../fixtures/valid/stage-01-beep.ln"));
    let wav_path = output_path(&source, "beep.wav");
    fs::write(&wav_path, b"original").expect("the existing output should be written");
    let (output, _) = run_output(&source, "beep.wav", &["--force"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let wav = fs::read(&wav_path).expect("the replaced WAV should be readable");
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(wav.len(), 44 + 96_000 * 2);
}

#[test]
fn spec_9_invalid_source_does_not_create_output() {
    let source = TempSource::new(
        "unknown-name",
        include_str!("../fixtures/invalid/stage-02-unknown-name.ln"),
    );
    let (output, wav_path) = run_output(&source, "invalid.wav", &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E2001]"));
    assert!(!wav_path.exists());
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6_3_runtime_error_does_not_publish_partial_wav() {
    let source = TempSource::new(
        "runtime-nonfinite",
        include_str!("../fixtures/invalid/stage-02-runtime-nonfinite.ln"),
    );
    let (output, wav_path) = run_output(&source, "runtime.wav", &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E4001]"));
    assert!(stderr(&output).contains("sample index: 0"));
    assert!(!wav_path.exists());
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6_3_runtime_error_with_force_preserves_previous_output() {
    let source = TempSource::new(
        "runtime-nonfinite",
        include_str!("../fixtures/invalid/stage-02-runtime-nonfinite.ln"),
    );
    let wav_path = output_path(&source, "runtime.wav");
    fs::write(&wav_path, b"original").expect("the existing output should be written");
    let (output, _) = run_output(&source, "runtime.wav", &["--force"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("error[E4001]"));
    assert_eq!(fs::read(&wav_path).unwrap(), b"original");
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6_4_max_seconds_rejects_render_before_creating_output() {
    let source = TempSource::new("too-long", "let out = 0; render 601s;");
    let (output, wav_path) = run_output(&source, "too-long.wav", &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E4003]"));
    assert!(!wav_path.exists());
    assert_no_temporary_files(&source);
}

#[test]
fn spec_5_11_independent_run_processes_have_identical_wav_bytes() {
    let first = TempSource::new("shared", include_str!("../fixtures/valid/stage-01-beep.ln"));
    let second = TempSource::new("shared", include_str!("../fixtures/valid/stage-01-beep.ln"));
    assert_ne!(first.path().parent(), second.path().parent());

    let (first_output, first_wav) = run_output(&first, "first.wav", &[]);
    let (second_output, second_wav) = run_output(&second, "second.wav", &[]);
    assert!(
        first_output.status.success(),
        "stderr: {}",
        stderr(&first_output)
    );
    assert!(
        second_output.status.success(),
        "stderr: {}",
        stderr(&second_output)
    );
    assert_eq!(fs::read(first_wav).unwrap(), fs::read(second_wav).unwrap());
}

#[test]
fn spec_9_stage6_cli_check_run_and_wav_contracts() {
    for (name, source_text, frames, block_size) in [
        (
            "stage6-filters",
            include_str!("../fixtures/valid/stage-06-filters.ln"),
            48_usize,
            "1",
        ),
        (
            "stage6-delay",
            include_str!("../fixtures/valid/stage-06-delay.ln"),
            48_usize,
            "3",
        ),
        (
            "stage6-feedback",
            include_str!("../fixtures/valid/stage-06-feedback.ln"),
            480_000_usize,
            "128",
        ),
    ] {
        let source = TempSource::new(name, source_text);
        let check = run(&["check", source.path().to_str().unwrap()]);
        assert!(check.status.success(), "stderr: {}", stderr(&check));
        assert!(stdout(&check).is_empty());
        assert!(stderr(&check).is_empty());

        let (output, wav_path) = run_output(&source, "stage6.wav", &["--block-size", block_size]);
        assert!(output.status.success(), "stderr: {}", stderr(&output));
        assert!(stdout(&output).contains(&format!("samples: {frames}")));
        let wav = fs::read(&wav_path).expect("the stage 6 WAV should exist");
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + frames * 2);
        assert_eq!(
            u32::from_le_bytes(wav[40..44].try_into().unwrap()),
            (frames * 2) as u32
        );
        assert_no_temporary_files(&source);
    }
}

#[test]
fn spec_9_stage6_independent_run_processes_have_identical_wav_bytes() {
    let fixture = include_str!("../fixtures/valid/stage-06-delay.ln");
    let first = TempSource::new("stage6-repeat", fixture);
    let second = TempSource::new("stage6-repeat", fixture);
    let (first_output, first_wav) = run_output(&first, "first.wav", &["--block-size", "1"]);
    let (second_output, second_wav) = run_output(&second, "second.wav", &["--block-size", "256"]);

    assert!(
        first_output.status.success(),
        "stderr: {}",
        stderr(&first_output)
    );
    assert!(
        second_output.status.success(),
        "stderr: {}",
        stderr(&second_output)
    );
    assert_eq!(fs::read(first_wav).unwrap(), fs::read(second_wav).unwrap());
}

#[test]
fn spec_6_3_stage6_runtime_error_preserves_previous_output() {
    let source = TempSource::new(
        "stage6-runtime",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = feedback(previous, 0) { 1 / (oscillators.sine(480) + 1) + previous }; render 2ms;",
    );
    let wav_path = output_path(&source, "runtime.wav");
    fs::write(&wav_path, b"original").expect("the existing output should be written");
    let (output, _) = run_output(&source, "runtime.wav", &["--force", "--block-size", "3"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E4001]"));
    assert!(stderr(&output).contains("sample index: 75"));
    assert_eq!(fs::read(&wav_path).unwrap(), b"original");
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6h_4_cli_rejects_source_above_the_byte_limit_with_e1002() {
    let limit = 16 * 1024 * 1024;
    let mut source = String::with_capacity(limit + 1);
    source.push_str("//");
    source.push_str(&"a".repeat(limit - 1));
    let input = TempSource::new("source-limit", &source);

    let output = run(&["check", input.path().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let error = stderr(&output);
    assert!(error.starts_with("error[E1002]:"), "stderr: {error}");
    assert!(error.contains("source-limit.ln"), "stderr: {error}");
    assert!(error.contains(&(limit + 1).to_string()), "stderr: {error}");
    assert!(error.contains(&limit.to_string()), "stderr: {error}");
    assert!(!error.contains("stack overflow"), "stderr: {error}");
}

#[test]
fn spec_6h_4_oversized_source_preserves_utf8_error_priority_at_the_boundary() {
    let limit = 16 * 1024 * 1024;
    let mut invalid_within_limit = vec![b'a'; limit + 1];
    invalid_within_limit[0] = 0xff;
    let mut invalid_beyond_limit = vec![b'a'; limit + 1];
    invalid_beyond_limit[limit] = 0xff;
    let mut valid_codepoint_across_limit = vec![b'a'; limit + 1];
    valid_codepoint_across_limit[limit - 1] = 0xc3;
    valid_codepoint_across_limit[limit] = 0xa9;

    for (name, bytes, expected_code) in [
        ("invalid-within-limit", invalid_within_limit, "E5000"),
        ("invalid-beyond-limit", invalid_beyond_limit, "E1002"),
        (
            "codepoint-across-limit",
            valid_codepoint_across_limit,
            "E1002",
        ),
    ] {
        let input = TempSource::new(name, "placeholder");
        fs::write(input.path(), bytes).expect("the UTF-8 boundary vector should be written");
        let output = run(&["check", input.path().to_str().unwrap()]);

        assert_eq!(output.status.code(), Some(2), "{name}");
        assert!(stdout(&output).is_empty(), "{name}");
        let error = stderr(&output);
        let prefix = format!("error[{expected_code}]:");
        assert!(error.starts_with(&prefix), "{name}: stderr: {error}");
    }
}

#[test]
fn spec_6h_4_vm_memory_limit_is_e4005_exit_2_without_publishing_output() {
    let input = TempSource::new("vm-memory-limit", "let out = 0; render 1ms;");
    let output_path = input.directory.join("limited.wav");
    let output = run(&[
        "run",
        input.path().to_str().unwrap(),
        "--output",
        output_path.to_str().unwrap(),
        "--block-size",
        "20000000",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).starts_with("error[E4005]:"));
    assert!(stderr(&output).contains("exceeding the configured limit 67108864"));
    assert!(!output_path.exists());
    let temporary_files = fs::read_dir(&input.directory).unwrap().count();
    assert_eq!(temporary_files, 1, "only the input source remains");
}

#[test]
fn spec_6h_4_vm_size_overflow_is_e4002_exit_2_without_publishing_output() {
    let input = TempSource::new("vm-size-overflow", "let out = 0; render 1ms;");
    let block_size = usize::MAX.to_string();
    let (output, output_path) = run_output(
        &input,
        "overflow.wav",
        &["--block-size", block_size.as_str()],
    );

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let error = stderr(&output);
    assert!(error.starts_with("error[E4002]:"), "stderr: {error}");
    assert!(error.contains("overflow"), "stderr: {error}");
    assert!(!error.contains("internal error"), "stderr: {error}");
    assert!(!output_path.exists());
    assert_no_temporary_files(&input);
}

#[test]
fn spec_9_stage7a_cli_modules_render_identical_wav_across_processes_and_blocks() {
    let project = TempSource::new(
        "modules",
        include_str!("../fixtures/valid/stage-07a/main.ln"),
    );
    let lib = project.directory.join("lib");
    fs::create_dir_all(&lib).expect("the module directory should be created");
    fs::write(
        lib.join("math.ln"),
        include_str!("../fixtures/valid/stage-07a/lib/math.ln"),
    )
    .expect("the math module should be written");
    fs::write(
        lib.join("osc.ln"),
        include_str!("../fixtures/valid/stage-07a/lib/osc.ln"),
    )
    .expect("the oscillator module should be written");

    let check = run(&["check", project.path().to_str().unwrap()]);
    assert!(check.status.success(), "stderr: {}", stderr(&check));
    assert!(stdout(&check).is_empty());
    assert!(stderr(&check).is_empty());

    let first = project.directory.join("first.wav");
    let second = project.directory.join("second.wav");
    let first_output = run(&[
        "run",
        project.path().to_str().unwrap(),
        "--output",
        first.to_str().unwrap(),
        "--block-size",
        "128",
    ]);
    assert!(
        first_output.status.success(),
        "stderr: {}",
        stderr(&first_output)
    );
    assert!(stdout(&first_output).contains("samples: 48"));

    let second_output = run(&[
        "run",
        project.path().to_str().unwrap(),
        "--output",
        second.to_str().unwrap(),
        "--block-size",
        "1",
    ]);
    assert!(
        second_output.status.success(),
        "stderr: {}",
        stderr(&second_output)
    );
    let first_bytes = fs::read(first).expect("the first WAV should exist");
    let second_bytes = fs::read(second).expect("the second WAV should exist");
    assert_eq!(first_bytes.len(), 44 + 48 * 2);
    assert_eq!(first_bytes, second_bytes);
}

#[test]
fn spec_9_stage7b_cli_structured_modules_render_identical_wav_across_blocks() {
    let project = TempSource::new(
        "structured-modules",
        include_str!("../fixtures/valid/stage-07b/main.ln"),
    );
    let lib = project.directory.join("lib");
    fs::create_dir_all(&lib).expect("the structured module directory should be created");
    fs::write(
        lib.join("model.ln"),
        include_str!("../fixtures/valid/stage-07b/lib/model.ln"),
    )
    .expect("the structured model module should be written");
    fs::write(
        lib.join("levels.ln"),
        include_str!("../fixtures/valid/stage-07b/lib/levels.ln"),
    )
    .expect("the structured levels module should be written");

    let check = run(&["check", project.path().to_str().unwrap()]);
    assert!(check.status.success(), "stderr: {}", stderr(&check));
    assert!(stdout(&check).is_empty());
    assert!(stderr(&check).is_empty());

    let first = project.directory.join("structured-first.wav");
    let second = project.directory.join("structured-second.wav");
    for (path, block_size) in [(&first, "128"), (&second, "1")] {
        let output = run(&[
            "run",
            project.path().to_str().unwrap(),
            "--output",
            path.to_str().unwrap(),
            "--block-size",
            block_size,
        ]);
        assert!(output.status.success(), "stderr: {}", stderr(&output));
        assert!(stdout(&output).contains("samples: 48"));
    }
    let first_bytes = fs::read(first).expect("the first structured WAV should exist");
    let second_bytes = fs::read(second).expect("the second structured WAV should exist");
    assert_eq!(first_bytes.len(), 44 + 48 * 2);
    assert_eq!(first_bytes, second_bytes);
}

#[test]
fn spec_6_1_stage7a_missing_dependency_is_a_source_diagnostic() {
    let project = TempSource::new(
        "missing-module",
        "use \"missing.ln\" as missing; let out = 1; render 1ms;",
    );
    let output = run(&["check", project.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E2201]"));
    assert!(stderr(&output).contains("missing-module.ln:1:5"));
    assert!(!stderr(&output).contains(project.directory.to_str().unwrap()));
}

#[test]
fn spec_6_1_stage7a_dependency_io_error_is_not_missing_module() {
    let project = TempSource::new(
        "invalid-dependency",
        "use \"lib.ln\" as lib; let out = 1; render 1ms;",
    );
    fs::write(project.directory.join("lib.ln"), [0xff]).expect("invalid UTF-8 fixture");
    let output = run(&["check", project.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E5000]"));
    assert!(!stderr(&output).contains("error[E2201]"));
}

#[test]
fn spec_6_1_stage7a_module_runtime_error_preserves_existing_output() {
    let project = TempSource::new(
        "module-atomic",
        concat!(
            "use \"lib.ln\" as lib; use \"stdlib/oscillators.ln\" as oscillators; let zero = oscillators.sine(0); ",
            "let out = lib.run(1 / zero); render 1ms;"
        ),
    );
    fs::write(
        project.directory.join("lib.ln"),
        "use \"stdlib/oscillators.ln\" as oscillators; export let run = (frequency: Sig): Sig => oscillators.sine(frequency);",
    )
    .expect("the runtime module should be written");
    let output_path = project.directory.join("output.wav");
    fs::write(&output_path, b"previous output").expect("existing output should be written");

    let output = run(&[
        "run",
        project.path().to_str().unwrap(),
        "--output",
        output_path.to_str().unwrap(),
        "--force",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("error[E4001]"));
    assert!(stderr(&output).contains("lib.ln:1:"));
    assert_eq!(
        fs::read(&output_path).expect("existing output should remain"),
        b"previous output"
    );
    let temporary_left = fs::read_dir(&project.directory)
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"));
    assert!(!temporary_left);
}

#[test]
fn spec_9_stage7c1_cli_embedded_stdlib_matches_analytic_pcm_across_roots_and_blocks() {
    let project = TempSource::new(
        "stdlib-mixing",
        include_str!("../fixtures/valid/stage-07c/main.ln"),
    );

    let check = run(&["check", project.path().to_str().unwrap()]);
    assert!(check.status.success(), "stderr: {}", stderr(&check));
    assert!(stdout(&check).is_empty());
    assert!(stderr(&check).is_empty());

    let first = project.directory.join("first.wav");
    let second = project.directory.join("second.wav");
    for (path, block_size) in [(&first, "128"), (&second, "1")] {
        let output = run(&[
            "run",
            project.path().to_str().unwrap(),
            "--output",
            path.to_str().unwrap(),
            "--block-size",
            block_size,
        ]);
        assert!(output.status.success(), "stderr: {}", stderr(&output));
        assert!(stdout(&output).contains("samples: 480000"));
        assert!(stderr(&output).is_empty());
    }

    let first_bytes = fs::read(first).expect("the first stdlib WAV should exist");
    let second_bytes = fs::read(second).expect("the second stdlib WAV should exist");
    assert_eq!(first_bytes.len(), 44 + 480_000 * 2);
    assert_eq!(&first_bytes[..4], b"RIFF");
    assert_eq!(first_bytes, second_bytes);

    let other = TempSource::new(
        "stdlib-mixing-other-root",
        include_str!("../fixtures/valid/stage-07c/main.ln"),
    );
    let third = other.directory.join("third.wav");
    let output = run(&[
        "run",
        other.path().to_str().unwrap(),
        "--output",
        third.to_str().unwrap(),
        "--block-size",
        "3",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let third_bytes = fs::read(third).expect("the other-root stdlib WAV should exist");
    assert_eq!(first_bytes, third_bytes);

    let mut left_phase = 0.0_f64;
    let mut right_phase = 0.0_f64;
    let left_step = 480.0 / 48_000.0;
    let right_step = 240.0 / 48_000.0;
    for frame in 0..480_000 {
        let left = ((2.0 * std::f64::consts::PI) * left_phase).sin() as f32 * 0.25;
        let right = ((2.0 * std::f64::consts::PI) * right_phase).sin() as f32;
        let expected = left * (1.0 - 0.5) + right * 0.5;
        let expected_pcm = (expected.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let offset = 44 + frame * 2;
        let actual_pcm = i16::from_le_bytes([first_bytes[offset], first_bytes[offset + 1]]);
        assert_eq!(
            actual_pcm, expected_pcm,
            "frame {frame}: actual {actual_pcm}, expected {expected_pcm}"
        );
        left_phase = (left_phase + left_step).rem_euclid(1.0);
        right_phase = (right_phase + right_step).rem_euclid(1.0);
    }
}

#[test]
fn spec_9_stage7c1_repository_fixture_runs_directly_with_embedded_stdlib() {
    let project = TempSource::new("direct-stdlib-output", "");
    let output_path = project.directory.join("output.wav");
    let check = run(&["check", "fixtures/valid/stage-07c/main.ln"]);
    assert!(check.status.success(), "stderr: {}", stderr(&check));
    assert!(stdout(&check).is_empty());
    assert!(stderr(&check).is_empty());

    let output = run(&[
        "run",
        "fixtures/valid/stage-07c/main.ln",
        "--output",
        output_path.to_str().unwrap(),
        "--force",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("samples: 480000"));
    assert!(stderr(&output).is_empty());
    let bytes = fs::read(output_path).expect("the direct fixture WAV should exist");
    assert_eq!(bytes.len(), 44 + 480_000 * 2);
    assert_eq!(&bytes[..4], b"RIFF");
}

#[test]
fn spec_6_2_stage7c1_identical_stdlib_is_allowed_and_conflicts_preserve_output() {
    let project = TempSource::new(
        "stdlib-conflict",
        include_str!("../fixtures/valid/stage-07c/main.ln"),
    );
    let first = project.directory.join("first.wav");
    let second = project.directory.join("second.wav");
    let first_output = run(&[
        "run",
        project.path().to_str().unwrap(),
        "--output",
        first.to_str().unwrap(),
    ]);
    assert!(
        first_output.status.success(),
        "stderr: {}",
        stderr(&first_output)
    );
    let first_bytes = fs::read(&first).expect("the no-local WAV should exist");

    let stdlib = project.directory.join("stdlib");
    let local_mixing = stdlib.join("mixing.ln");
    fs::create_dir_all(&stdlib).expect("the local stdlib directory should be created");
    fs::write(&local_mixing, include_str!("../stdlib/mixing.ln"))
        .expect("the identical stdlib source should be written");
    let identical = run(&[
        "run",
        project.path().to_str().unwrap(),
        "--output",
        second.to_str().unwrap(),
        "--force",
    ]);
    assert!(identical.status.success(), "stderr: {}", stderr(&identical));
    assert_eq!(
        first_bytes,
        fs::read(&second).expect("the identical-local WAV should exist")
    );

    let protected = project.directory.join("protected.wav");
    fs::write(&protected, b"previous output").expect("the previous output should exist");
    fs::write(&local_mixing, "// conflicting local source\n")
        .expect("the differing stdlib source should be written");
    let conflict = run(&[
        "run",
        project.path().to_str().unwrap(),
        "--output",
        protected.to_str().unwrap(),
        "--force",
    ]);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(stdout(&conflict).is_empty());
    assert!(stderr(&conflict).contains("error[E2204]"));
    assert_eq!(
        fs::read(&protected).expect("the previous output should remain"),
        b"previous output"
    );

    fs::remove_file(&local_mixing).expect("the differing file should be removed");
    fs::create_dir(&local_mixing).expect("the conflicting directory should be created");
    let directory_conflict = run(&["check", project.path().to_str().unwrap()]);
    assert_eq!(directory_conflict.status.code(), Some(2));
    assert!(stderr(&directory_conflict).contains("error[E2204]"));

    #[cfg(unix)]
    {
        fs::remove_dir(&local_mixing).expect("the conflicting directory should be removed");
        std::os::unix::fs::symlink("missing-target.ln", &local_mixing)
            .expect("the conflicting symlink should be created");
        let symlink_conflict = run(&["check", project.path().to_str().unwrap()]);
        assert_eq!(symlink_conflict.status.code(), Some(2));
        assert!(stderr(&symlink_conflict).contains("error[E2204]"));
    }
}

#[test]
fn spec_6_2_stage7c1_unknown_stdlib_distinguishes_missing_and_local_conflict() {
    let project = TempSource::new(
        "stdlib-missing",
        "use \"stdlib/missing.ln\" as missing; let out = 1; render 1ms;",
    );
    let missing = run(&["check", project.path().to_str().unwrap()]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stdout(&missing).is_empty());
    assert!(stderr(&missing).contains("error[E2201]"));
    assert!(stderr(&missing).contains("stdlib-missing.ln:1:5"));

    let stdlib = project.directory.join("stdlib");
    fs::create_dir_all(&stdlib).expect("the local stdlib directory should be created");
    fs::write(stdlib.join("missing.ln"), "export let value = 1;")
        .expect("the unknown local stdlib source should be written");
    let conflict = run(&["check", project.path().to_str().unwrap()]);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(stdout(&conflict).is_empty());
    assert!(stderr(&conflict).contains("error[E2204]"));
}

#[test]
fn spec_9_stage7d_render_and_run_alias_have_identical_cli_contract() {
    let source = TempSource::new(
        "engine-alias",
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(480); render 1ms;",
    );
    let wav_path = output_path(&source, "alias.wav");
    let input = source.path().to_str().unwrap();
    let output = wav_path.to_str().unwrap();

    let render = run(&["render", input, "--output", output, "--block-size", "3"]);
    assert!(render.status.success(), "stderr: {}", stderr(&render));
    let render_wav = fs::read(&wav_path).expect("render must create the WAV");

    let legacy = run(&[
        "run",
        input,
        "--output",
        output,
        "--block-size",
        "3",
        "--force",
    ]);
    assert!(legacy.status.success(), "stderr: {}", stderr(&legacy));
    let legacy_wav = fs::read(&wav_path).expect("run must replace the WAV through the same host");

    assert_eq!(render_wav, legacy_wav);
    assert_eq!(render_wav.len(), 44 + 48 * 2);
    assert_eq!(&render_wav[..4], b"RIFF");
    assert_eq!(legacy.status.code(), render.status.code());
    assert_eq!(stdout(&legacy), stdout(&render));
    assert_eq!(stderr(&legacy), "");
    assert_eq!(stderr(&render), "");
    assert!(stdout(&legacy).contains("samples: 48"));
    assert!(stdout(&legacy).contains("sample rate: 48000 Hz"));
    assert!(stdout(&legacy).contains("duration: 0.001 s"));
    assert!(!stdout(&legacy).contains("warning"));
    assert_no_temporary_files(&source);
}

#[test]
fn spec_9_stage7d_check_and_render_use_different_pipeline_stages() {
    let source = TempSource::new("engine-check", "let out = 0; render 601s;");
    let input = source.path().to_str().unwrap();
    let check = run(&["check", input]);
    assert!(check.status.success(), "stderr: {}", stderr(&check));
    assert!(stdout(&check).is_empty());
    assert!(stderr(&check).is_empty());

    let wav_path = output_path(&source, "limited.wav");
    let render = run(&["render", input, "--output", wav_path.to_str().unwrap()]);
    assert_eq!(render.status.code(), Some(1));
    assert!(stdout(&render).is_empty());
    assert!(stderr(&render).contains("error[E4003]"));
    assert!(!wav_path.exists());
    assert_no_temporary_files(&source);
}

#[test]
fn spec_9_stage7d_render_runtime_failure_preserves_existing_output() {
    let source = TempSource::new(
        "engine-atomic",
        include_str!("../fixtures/invalid/stage-02-runtime-nonfinite.ln"),
    );
    let wav_path = output_path(&source, "existing.wav");
    fs::write(&wav_path, b"original").expect("the existing output should be written");
    let render = run(&[
        "render",
        source.path().to_str().unwrap(),
        "--output",
        wav_path.to_str().unwrap(),
        "--force",
    ]);

    assert_eq!(render.status.code(), Some(1));
    assert!(stdout(&render).is_empty());
    assert!(stderr(&render).contains("error[E4001]"));
    assert!(stderr(&render).contains("sample index: 0"));
    assert_eq!(fs::read(&wav_path).unwrap(), b"original");
    assert_no_temporary_files(&source);
}

#[test]
fn spec_6_2_stage7d_render_limit_precedes_engine_memory_errors() {
    let source = TempSource::new("duration-priority", "let out = 0; render 2s;");
    let wav_path = output_path(&source, "limited.wav");
    let input = source.path().to_str().unwrap();
    let output_path = wav_path.to_str().unwrap();

    for command in ["render", "run"] {
        let output = run(&[
            command,
            input,
            "--output",
            output_path,
            "--max-seconds",
            "1",
            "--block-size",
            "20000000",
        ]);

        assert_eq!(output.status.code(), Some(1), "{command}");
        assert!(stdout(&output).is_empty(), "{command}");
        let error = stderr(&output);
        assert!(error.starts_with("error[E4003]:"), "{command}: {error}");
        assert!(
            error.contains("duration-priority.ln:1:21"),
            "{command}: {error}"
        );
        assert!(!error.contains("E4005"), "{command}: {error}");
        assert!(!wav_path.exists(), "{command}");
        assert_no_temporary_files(&source);
    }
}

#[test]
fn spec_6_1_stage7e_play_validates_arguments_before_io() {
    let cases: &[&[&str]] = &[
        &["play"],
        &["play", "first.ln", "second.ln"],
        &["play", "input.ln", "--sample-rate"],
        &["play", "input.ln", "--block-size"],
        &[
            "play",
            "input.ln",
            "--sample-rate",
            "48000",
            "--sample-rate",
            "44100",
        ],
        &[
            "play",
            "input.ln",
            "--block-size",
            "128",
            "--block-size",
            "256",
        ],
        &["play", "input.ln", "--force"],
    ];
    for arguments in cases {
        let output = run(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(stdout(&output).is_empty(), "{arguments:?}");
        assert!(stderr(&output).starts_with("error:"), "{arguments:?}");
        assert!(!stderr(&output).contains("E5000"), "{arguments:?}");
    }
}

#[test]
fn spec_6_1_stage7e_play_numeric_options_use_e4000() {
    for (option, value) in [
        ("--sample-rate", "invalid"),
        ("--sample-rate", "7999"),
        ("--sample-rate", "384001"),
        ("--block-size", "invalid"),
        ("--block-size", "0"),
    ] {
        let output = run(&["play", "missing.ln", option, value]);
        assert_eq!(output.status.code(), Some(2), "{option} {value}");
        assert!(stdout(&output).is_empty());
        assert!(stderr(&output).contains("error[E4000]"), "{option} {value}");
        assert!(!stderr(&output).contains("E5000"), "{option} {value}");
    }
}

#[test]
fn spec_5_8_2_stage7e_play_compiles_before_device_access() {
    let source = TempSource::new("play-invalid", "let out = missing(1); render 1ms;");
    let output = run(&["play", source.path().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E2102]"));
    assert!(stderr(&output).contains("play-invalid.ln:1:11"));
    assert!(!stderr(&output).contains("E4006"));
}

#[test]
fn spec_5_8_2_stage7e_play_rejects_unrepresentable_device_block_before_stream() {
    let source = TempSource::new("play-block", "let out = 0; render 1ms;");
    let output = run(&[
        "play",
        source.path().to_str().unwrap(),
        "--block-size",
        "4294967296",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("error[E4006]"));
    assert!(stderr(&output).contains("unsupported realtime output configuration"));
}

#[test]
fn spec_9_stage7g6_embedded_source_matches_independent_native_pcm() {
    use reference::native::{Noise, OnePoleLowpass, SawPolyblep, Sine, pan};

    let source = TempSource::new(
        "stage-07g-source",
        include_str!("../fixtures/valid/stage-07g-source-migration.ln"),
    );
    let source_check = run(&["check", source.path().to_str().unwrap()]);
    assert!(
        source_check.status.success(),
        "stderr: {}",
        stderr(&source_check)
    );

    for block_size in ["1", "128"] {
        let output = source.directory.join(format!("source-{block_size}.wav"));
        let rendered = run(&[
            "render",
            source.path().to_str().unwrap(),
            "--output",
            output.to_str().unwrap(),
            "--block-size",
            block_size,
        ]);
        assert!(rendered.status.success(), "stderr: {}", stderr(&rendered));
        assert!(stdout(&rendered).contains("samples: 960"));
        let bytes = fs::read(output).unwrap();
        assert_eq!(bytes.len(), 44 + 960 * 2 * 2);

        let mut carrier = Sine::new();
        let mut secondary = SawPolyblep::new();
        let mut filter = OnePoleLowpass::new();
        let mut noise = Noise::new(42);
        for frame in 0..960 {
            let carrier = carrier.next_sample(480.0, 48_000).unwrap();
            let secondary = secondary.next_sample(240.0, 48_000).unwrap();
            let mixed = carrier * 0.5 + secondary * 0.5;
            let filtered = filter.next_sample(mixed, 480.0, 48_000).unwrap();
            let textured = filtered + noise.next_sample() * 0.01;
            let channels = pan(textured, 0.0).unwrap();
            for (channel, expected) in channels.into_iter().enumerate() {
                let offset = 44 + (frame * 2 + channel) * 2;
                let actual = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                let expected = linen::render::quantize_pcm16(expected).unwrap();
                assert_eq!(
                    actual, expected,
                    "block {block_size}, frame {frame}, channel {channel}"
                );
            }
        }
    }

    let provider = TempSource::new(
        "stage-07g6-removed-provider",
        "use \"stdlib/native/oscillators.ln\" as removed; let out = 0; render 1ms;",
    );
    let missing = run(&["check", provider.path().to_str().unwrap()]);
    assert_eq!(
        missing.status.code(),
        Some(1),
        "stderr: {}",
        stderr(&missing)
    );
    assert!(stderr(&missing).contains("error[E2201]"));

    let native_stdlib = provider.directory.join("stdlib").join("native");
    fs::create_dir_all(&native_stdlib).unwrap();
    fs::write(
        native_stdlib.join("oscillators.ln"),
        "// removed local mirror\n",
    )
    .unwrap();
    let conflict = run(&["check", provider.path().to_str().unwrap()]);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(stderr(&conflict).contains("error[E2204]"));
}

#[test]
fn spec_9_stage7g6_source_rbj_repeated_processes_match_independent_wav() {
    let source = TempSource::new(
        "stage-07g6-source-rbj",
        concat!(
            "use \"stdlib/filters.ln\" as filters; use \"stdlib/oscillators.ln\" as oscillators; ",
            "let out = filters.biquad_lowpass(oscillators.sine(480), 1000, 0.75); render 20ms;"
        ),
    );
    let mut expected = Vec::new();
    linen::render::write_wav_header_with_channels(&mut expected, 48_000, 960, 1).unwrap();
    let mut oscillator = reference::native::Sine::new();
    let mut filter = reference::native::BiquadLowpass::new();
    for _ in 0..960 {
        let input = oscillator.next_sample(480.0, 48_000).unwrap();
        let sample = filter.next_sample(input, 1_000.0, 0.75, 48_000).unwrap();
        expected.extend_from_slice(&linen::render::quantize_pcm16(sample).unwrap().to_le_bytes());
    }

    for block_size in ["1", "128", "256"] {
        let output_path = source.directory.join(format!("source-{block_size}.wav"));
        let output = run(&[
            "render",
            source.path().to_str().unwrap(),
            "--output",
            output_path.to_str().unwrap(),
            "--block-size",
            block_size,
        ]);
        assert!(output.status.success(), "stderr: {}", stderr(&output));
        assert!(stdout(&output).contains("samples: 960"));
        assert_eq!(
            fs::read(output_path).unwrap(),
            expected,
            "block {block_size}"
        );
    }
}

#[test]
fn spec_9_stage7g6_canonical_beep_and_unqualified_break_are_explicit() {
    let canonical = TempSource::new(
        "stage-07g6-canonical-beep",
        include_str!("../fixtures/valid/stage-07g5/beep.ln"),
    );
    let legacy = TempSource::new(
        "stage-07g6-unqualified-beep",
        "let out = sine(440) * 0.1; render 2s;",
    );
    let check = run(&["check", canonical.path().to_str().unwrap()]);
    assert!(check.status.success(), "stderr: {}", stderr(&check));
    let fm_check = run(&["check", "fixtures/valid/stage-07g5/fm-building-blocks.ln"]);
    assert!(fm_check.status.success(), "stderr: {}", stderr(&fm_check));
    let legacy_check = run(&["check", legacy.path().to_str().unwrap()]);
    assert_eq!(
        legacy_check.status.code(),
        Some(1),
        "stderr: {}",
        stderr(&legacy_check)
    );
    assert!(stderr(&legacy_check).contains("error[E2102]"));
    assert!(stderr(&legacy_check).contains("sine"));

    let (canonical_output, canonical_wav) = run_output(&canonical, "canonical.wav", &[]);
    assert!(
        canonical_output.status.success(),
        "stderr: {}",
        stderr(&canonical_output)
    );
    let canonical_bytes = fs::read(canonical_wav).expect("canonical Beep WAV must exist");
    assert_eq!(canonical_bytes.len(), 44 + 96_000 * 2);
    let mut sine = reference::native::Sine::new();
    for frame in 0..96_000 {
        let sample = sine.next_sample(440.0, 48_000).unwrap() * 0.1;
        let offset = 44 + frame * 2;
        let actual = i16::from_le_bytes([canonical_bytes[offset], canonical_bytes[offset + 1]]);
        assert_eq!(actual, linen::render::quantize_pcm16(sample).unwrap());
    }
}

#[test]
fn spec_9_stage8a_cli_embedded_envelope_matches_independent_pcm_and_repeats() {
    let project = TempSource::new(
        "stage8a-adsr",
        include_str!("../fixtures/valid/stage-08a/one-note.ln"),
    );
    let (first_output, first_path) = run_output(
        &project,
        "first.wav",
        &["--sample-rate", "8192", "--block-size", "128"],
    );
    assert!(
        first_output.status.success(),
        "stderr: {}",
        stderr(&first_output)
    );
    let (second_output, second_path) = run_output(
        &project,
        "second.wav",
        &["--sample-rate", "8192", "--block-size", "3"],
    );
    assert!(
        second_output.status.success(),
        "stderr: {}",
        stderr(&second_output)
    );

    let first = fs::read(&first_path).expect("the first ADSR WAV must exist");
    let second = fs::read(&second_path).expect("the second ADSR WAV must exist");
    assert_eq!(first, second);
    assert_eq!(first.len(), 44 + 8192 * 2);
    assert_eq!(u32::from_le_bytes(first[24..28].try_into().unwrap()), 8192);

    let mut adsr = reference::envelope::Adsr::new();
    let mut carrier = reference::native::SawPolyblep::new();
    let expected: Vec<f32> = (0..8192)
        .map(|frame| {
            let envelope = adsr
                .next_sample(
                    frame % 4096 < 1024,
                    reference::envelope::Parameters {
                        attack: 0.03125,
                        decay: 0.0625,
                        sustain: 0.5,
                        release: 0.03125,
                    },
                    8192,
                )
                .unwrap();
            carrier.next_sample(440.0, 8192).unwrap() * envelope * 0.2
        })
        .collect();
    for frame in [0, 1, 256, 512, 768, 1024, 1280, 4096, 4352] {
        let expected = linen::render::quantize_pcm16(expected[frame]).unwrap();
        let offset = 44 + frame * 2;
        let actual = i16::from_le_bytes([first[offset], first[offset + 1]]);
        assert_eq!(actual, expected, "frame {frame}");
    }
    assert_no_temporary_files(&project);
}

#[test]
fn spec_9_stage8b_cli_embedded_stationary_pm_matches_independent_pcm_and_repeats() {
    let project = TempSource::new(
        "stage8b-stationary-pm",
        include_str!("../fixtures/valid/stage-08b/stationary-pair.ln"),
    );
    let (first_output, first_path) = run_output(
        &project,
        "first.wav",
        &["--sample-rate", "8192", "--block-size", "128"],
    );
    assert!(
        first_output.status.success(),
        "stderr: {}",
        stderr(&first_output)
    );
    let (second_output, second_path) = run_output(
        &project,
        "second.wav",
        &["--sample-rate", "8192", "--block-size", "3"],
    );
    assert!(
        second_output.status.success(),
        "stderr: {}",
        stderr(&second_output)
    );

    let first = fs::read(&first_path).expect("the first PM WAV must exist");
    let second = fs::read(&second_path).expect("the second PM WAV must exist");
    assert_eq!(first, second);
    assert_eq!(first.len(), 44 + 1024 * 2);
    assert_eq!(u32::from_le_bytes(first[24..28].try_into().unwrap()), 8192);

    let mut pair = reference::pm::PmPair::new();
    for frame in 0..1024 {
        let expected = pair.next_sample(512.0, 1024.0, 1.5, 8192);
        let expected = linen::render::quantize_pcm16(expected).unwrap();
        let offset = 44 + frame * 2;
        let actual = i16::from_le_bytes([first[offset], first[offset + 1]]);
        assert_eq!(actual, expected, "frame {frame}");
    }
    assert_no_temporary_files(&project);
}

#[test]
fn spec_4_11_stage8c7_embedded_sequencer_produces_bounded_audible_notes() {
    let project = TempSource::new(
        "stage8c7-sequencer",
        include_str!("../fixtures/valid/stage-08c7-sequencer.ln"),
    );
    let (output, wav_path) = run_output(
        &project,
        "sequencer.wav",
        &["--sample-rate", "48000", "--block-size", "3"],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let bytes = fs::read(wav_path).expect("sequencer WAV must exist");
    assert_eq!(bytes.len(), 44 + 19_200 * 2);
    assert_eq!(&bytes[..4], b"RIFF");
    let actual: Vec<i16> = bytes[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| i16::from_le_bytes(*chunk))
        .collect();
    assert!(actual.iter().filter(|sample| **sample != 0).count() > 12_000);
    assert!(
        actual
            .iter()
            .all(|sample| *sample != i16::MAX && *sample != i16::MIN)
    );
    for window in actual.as_chunks::<4_800>().0.iter() {
        let rms = (window
            .iter()
            .map(|sample| f64::from(*sample) * f64::from(*sample))
            .sum::<f64>()
            / window.len() as f64)
            .sqrt();
        assert!(rms > 100.0, "note window RMS is only {rms}");
    }
}

#[test]
fn spec_4_11_stage8c8_event_audio_stress_cli_matches_independent_pcm() {
    let project = TempSource::new(
        "stage8c8-event-audio-stress",
        include_str!("../fixtures/valid/stage-08c8-event-audio-stress.ln"),
    );
    let (output, wav_path) = run_output(
        &project,
        "event-audio-stress.wav",
        &["--sample-rate", "48000", "--block-size", "3"],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let bytes = fs::read(wav_path).expect("integrated WAV must exist");
    assert_eq!(bytes.len(), 44 + 9_600 * 2);
    assert_eq!(&bytes[..4], b"RIFF");
    let expected = reference::event::audio::event_audio_stress_samples(9_600, 48_000);
    let mut nonzero = 0;
    for (frame, expected) in expected.into_iter().enumerate() {
        let offset = 44 + frame * 2;
        let actual = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        assert_eq!(
            actual,
            linen::render::quantize_pcm16(expected).unwrap(),
            "frame {frame}"
        );
        nonzero += usize::from(actual != 0);
        assert_ne!(actual, i16::MAX);
        assert_ne!(actual, i16::MIN);
    }
    assert!(
        nonzero > 9_000,
        "integrated output is mostly silent: {nonzero}"
    );
    assert_no_temporary_files(&project);
}

#[test]
fn spec_4_11_stage8c8_event_workloads_produce_bounded_nonzero_audio() {
    for (name, workload) in [
        ("event-idle", "event_idle"),
        ("event-burst", "event_burst"),
        ("event-policies", "event_policies"),
        ("scheduler-dense", "scheduler_dense"),
        ("scheduler-mutations", "scheduler_mutations"),
    ] {
        let source = match workload {
            "event_idle" => include_str!("../fixtures/valid/stage-08c8-event-idle.ln"),
            "event_burst" => include_str!("../fixtures/valid/stage-08c8-event-burst.ln"),
            "event_policies" => include_str!("../fixtures/valid/stage-08c8-event-policies.ln"),
            "scheduler_dense" => include_str!("../fixtures/valid/stage-08c8-scheduler-dense.ln"),
            "scheduler_mutations" => {
                include_str!("../fixtures/valid/stage-08c8-scheduler-mutations.ln")
            }
            _ => unreachable!(),
        };
        let project = TempSource::new(&format!("stage8c8-{name}"), source);
        let (output, wav_path) = run_output(
            &project,
            "event-workload.wav",
            &["--sample-rate", "48000", "--block-size", "3"],
        );
        assert!(output.status.success(), "{workload}: {}", stderr(&output));

        let bytes = fs::read(wav_path).expect("event workload WAV must exist");
        assert_eq!(bytes.len(), 44 + 9_600 * 2);
        let expected =
            reference::event::workloads::workload_values_without_host(workload, 9_600, 48_000);
        let mut nonzero = 0;
        for (frame, expected) in expected.into_iter().enumerate() {
            let offset = 44 + frame * 2;
            let actual = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
            assert_eq!(
                actual,
                linen::render::quantize_pcm16(expected).unwrap(),
                "{workload} frame {frame}"
            );
            nonzero += usize::from(actual != 0);
            assert_ne!(actual, i16::MAX, "{workload} frame {frame}");
            assert_ne!(actual, i16::MIN, "{workload} frame {frame}");
        }
        assert!(nonzero > 9_000, "{workload} is mostly silent: {nonzero}");
        assert_no_temporary_files(&project);
    }
}
