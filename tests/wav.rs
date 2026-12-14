mod common;

use std::io;

use linen::render::{WavError, quantize_pcm16, write_wav_header};
use linen::{ModuleCompileOutcome, RenderConfig, RenderConfigError, RenderError, render};

fn compile(source: &str, config: RenderConfig) -> Result<ModuleCompileOutcome, RenderConfigError> {
    Ok(common::compile_with_stdlib(source, config))
}

#[test]
fn spec_6_3_wav_header_matches_independently_calculated_bytes() {
    let expected = [
        0x52, 0x49, 0x46, 0x46, 0x28, 0x00, 0x00, 0x00, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74,
        0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x80, 0xbb, 0x00, 0x00, 0x00, 0x77,
        0x01, 0x00, 0x02, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61, 0x04, 0x00, 0x00, 0x00,
    ];
    let mut actual = Vec::new();
    write_wav_header(&mut actual, 48_000, 2).expect("the small WAV header is valid");

    assert_eq!(actual, expected);
    assert_eq!(actual.len(), 44);
}

#[test]
fn spec_6_3_pcm16_quantization_and_clipping_match_explicit_vectors() {
    let cases = [
        (-1.0, -32_767),
        (-0.5, -16_384),
        (0.0, 0),
        (0.5, 16_384),
        (1.0, 32_767),
        (-2.0, -32_767),
        (2.0, 32_767),
    ];

    for (input, expected) in cases {
        assert_eq!(
            quantize_pcm16(input).expect("finite input should quantize"),
            expected,
            "input {input}"
        );
    }

    for input in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        quantize_pcm16(input).expect_err("nonfinite input must be rejected");
    }
}

#[test]
fn spec_6_3_wav_size_overflow_is_rejected_before_writing() {
    let mut output = Vec::new();
    let error = write_wav_header(&mut output, 48_000, 2_147_483_630)
        .expect_err("the RIFF chunk size must overflow");

    assert!(matches!(error, WavError::SizeOverflow));
    assert!(output.is_empty());
}

#[test]
fn spec_9_beep_produces_exact_sample_count_and_wav_length() {
    let source = include_str!("../fixtures/valid/stage-01-beep.ln");
    let program = compile(source, RenderConfig::default())
        .expect("the default config is valid")
        .result
        .expect("Beep should compile");
    let mut wav = Vec::new();
    let report = render(&program, &mut wav).expect("Beep should render");

    assert_eq!(report.samples, 96_000);
    assert_eq!(report.sample_rate, 48_000);
    assert_eq!(report.duration_seconds, 2.0);
    assert_eq!(wav.len(), 44 + 96_000 * 2);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 192_036);
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 192_000);
}

struct FailingWriter;

impl io::Write for FailingWriter {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("intentional failure"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn spec_5_8_wav_writer_propagates_io_errors() {
    let program = compile("let out = 0; render 1ms;", RenderConfig::default())
        .expect("the default config is valid")
        .result
        .expect("the constant program should compile");
    let error = render(&program, &mut FailingWriter).expect_err("the writer must fail");

    assert!(matches!(error, RenderError::Io(_)));
}

#[test]
fn spec_6_3_rendered_pcm_samples_are_little_endian() {
    let program = compile("let out = 0.5; render 0.00004s;", RenderConfig::default())
        .expect("the default config is valid")
        .result
        .expect("the constant program should compile");
    let mut wav = Vec::new();
    let report = render(&program, &mut wav).expect("two constant samples should render");

    assert_eq!(report.samples, 2);
    assert_eq!(&wav[44..], [0x00, 0x40, 0x00, 0x40]);
}

#[derive(Default)]
struct ObservedWriter {
    bytes: Vec<u8>,
    writes: usize,
    flushes: usize,
    fail_flush: bool,
}

impl io::Write for ObservedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.writes += 1;
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.fail_flush {
            return Err(io::Error::other("intentional flush failure"));
        }
        Ok(())
    }
}

#[test]
fn spec_6h_3_library_renderer_buffers_pcm_and_flushes_once() {
    let program = compile("let out = 0; render 1ms;", RenderConfig::default())
        .unwrap()
        .result
        .expect("the constant program compiles");
    let mut writer = ObservedWriter::default();
    let report = render(&program, &mut writer).expect("buffered rendering succeeds");

    assert_eq!(report.samples, 48);
    assert_eq!(writer.bytes.len(), 44 + 48 * 2);
    assert_eq!(writer.writes, 1, "the small WAV uses one underlying write");
    assert_eq!(writer.flushes, 1, "successful rendering explicitly flushes");
}

#[test]
fn spec_6h_3_flush_failure_is_an_io_error() {
    let program = compile("let out = 0; render 1ms;", RenderConfig::default())
        .unwrap()
        .result
        .expect("the constant program compiles");
    let mut writer = ObservedWriter {
        fail_flush: true,
        ..ObservedWriter::default()
    };
    let error = render(&program, &mut writer).expect_err("the underlying flush must fail");

    assert!(matches!(error, RenderError::Io(_)));
    assert_eq!(writer.flushes, 1);
    assert_eq!(writer.bytes.len(), 44 + 48 * 2);
}

#[test]
fn spec_6h_3_runtime_diagnostic_is_not_replaced_by_flush_failure() {
    let program = compile(
        "use \"stdlib/oscillators.ln\" as oscillators; let out = oscillators.sine(1) / 0; render 1ms;",
        RenderConfig::default(),
    )
    .unwrap()
    .result
    .expect("the dynamic nonfinite program compiles");
    let mut writer = ObservedWriter {
        fail_flush: true,
        ..ObservedWriter::default()
    };
    let error = render(&program, &mut writer).expect_err("the first sample is nonfinite");

    let RenderError::Diagnostic(diagnostic) = error else {
        panic!("runtime failure must remain a source diagnostic");
    };
    assert_eq!(diagnostic.code(), linen::ErrorCode::NonFiniteOutput);
    assert_eq!(diagnostic.sample_index(), Some(0));
    assert_eq!(writer.flushes, 0, "a failed render has no explicit flush");
}

fn expected_wav(frames: u32, channels: u16, frame: &[u8]) -> Vec<u8> {
    assert_eq!(frame.len(), usize::from(channels) * 2);
    let data_size = frames * u32::from(channels) * 2;
    let mut expected = Vec::new();
    expected.extend_from_slice(b"RIFF");
    expected.extend_from_slice(&(36 + data_size).to_le_bytes());
    expected.extend_from_slice(b"WAVEfmt ");
    expected.extend_from_slice(&16_u32.to_le_bytes());
    expected.extend_from_slice(&1_u16.to_le_bytes());
    expected.extend_from_slice(&channels.to_le_bytes());
    expected.extend_from_slice(&48_000_u32.to_le_bytes());
    expected.extend_from_slice(&(48_000 * u32::from(channels) * 2).to_le_bytes());
    expected.extend_from_slice(&(channels * 2).to_le_bytes());
    expected.extend_from_slice(&16_u16.to_le_bytes());
    expected.extend_from_slice(b"data");
    expected.extend_from_slice(&data_size.to_le_bytes());
    for _ in 0..frames {
        expected.extend_from_slice(frame);
    }
    expected
}

#[test]
fn spec_6h_3_buffered_mono_stereo_bytes_match_independent_vectors_at_every_block_size() {
    let cases = [
        ("let out = 0.5; render 0.00004s;", 1, 2, &[0x00, 0x40][..]),
        (
            "let out = stereo(0.5, -1); render 0.00008s;",
            2,
            4,
            &[0x00, 0x40, 0x01, 0x80][..],
        ),
    ];

    for (source, channels, frames, frame) in cases {
        let expected = expected_wav(frames, channels, frame);
        for block_size in [1, 3, 64, 128, 256] {
            let program = compile(
                source,
                RenderConfig {
                    block_size,
                    ..RenderConfig::default()
                },
            )
            .unwrap()
            .result
            .expect("the WAV compatibility source compiles");
            let mut actual = Vec::new();
            render(&program, &mut actual).expect("buffered rendering succeeds");
            assert_eq!(
                actual, expected,
                "channels={channels}, block_size={block_size}"
            );
        }
    }
}

#[test]
fn spec_6h_4_render_vm_memory_limit_is_source_free_and_writes_nothing() {
    let program = compile(
        "let out = 0; render 1ms;",
        RenderConfig {
            max_vm_memory_bytes: 0,
            ..RenderConfig::default()
        },
    )
    .unwrap()
    .result
    .expect("compile does not apply the protective VM budget");
    let mut output = Vec::new();
    let error = render(&program, &mut output).expect_err("zero VM budget rejects creation");

    assert!(matches!(
        error,
        RenderError::VmMemoryLimit {
            requested,
            limit: 0
        } if requested > 0
    ));
    assert!(output.is_empty());
}
