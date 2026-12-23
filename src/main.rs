#![forbid(unsafe_code)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

use linen::{
    CompileConfig, Diagnostic, EngineConfig, EngineCreateError, ErrorCode, ModuleCompileError,
    ModuleError, ModulePath, ModuleProviderError, ModuleSourceProvider, RealtimeDevice,
    RealtimeError, RenderConfig, RenderConfigError, SourceMap,
};

const HELP: &str = concat!(
    "linen ",
    env!("CARGO_PKG_VERSION"),
    "\n",
    "An experimental functional language for audio signals.\n\n",
    "Usage:\n",
    "  linen --help\n",
    "  linen --version\n",
    "  linen check <input.ln>\n",
    "  linen render <input.ln> --output <output.wav> [--sample-rate <hz>] [--block-size <n>] [--max-seconds <n>] [--force]\n",
    "  linen run <input.ln> --output <output.wav> [--sample-rate <hz>] [--block-size <n>] [--max-seconds <n>] [--force]\n",
    "  linen play <input.ln> [--sample-rate <hz>] [--block-size <n>]\n"
);

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();

    match arguments.as_slice() {
        [] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        [argument] if is_help(argument) => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        [argument] if is_version(argument) => {
            println!("linen {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [command, path] if command == "check" => run_check(Path::new(path)),
        [command, arguments @ ..] if command == "render" || command == "run" => {
            render_from_args(command, arguments)
        }
        [command, arguments @ ..] if command == "play" => play_from_args(arguments),
        _ => {
            eprint!(
                "error: expected --help, --version, check <input.ln>, render/run <input.ln> --output <output.wav>, or play <input.ln>\n\n{HELP}"
            );
            ExitCode::from(2)
        }
    }
}

fn run_check(path: &Path) -> ExitCode {
    let config = CompileConfig::default();
    let (logical_name, source) = match read_input(path, config.max_source_bytes) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let mut provider = match FsModuleProvider::new(path, &logical_name, source) {
        Ok(provider) => provider,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let outcome = {
        let entry = provider.entry().clone();
        linen::check_modules_with(&mut provider, &entry, config)
    };

    match outcome.result {
        Ok(_) => ExitCode::SUCCESS,
        Err(ModuleError::Diagnostic(diagnostic)) => source_error(&outcome.sources, &diagnostic),
        Err(ModuleError::Provider(error)) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn render_from_args(command: &OsStr, arguments: &[OsString]) -> ExitCode {
    let options = match OfflineOptions::parse(command, arguments) {
        Ok(options) => options,
        Err(ArgumentError::Usage(message)) => {
            eprint!("error: {message}\n\n{HELP}");
            return ExitCode::from(2);
        }
        Err(ArgumentError::InvalidNumber { option, value }) => {
            eprintln!("error[E4000]: invalid numeric value '{value}' for {option}");
            return ExitCode::from(2);
        }
        Err(ArgumentError::Config(error)) => {
            eprintln!("error[E4000]: {error}");
            return ExitCode::from(2);
        }
    };

    render_from_options(options)
}

fn render_from_options(options: OfflineOptions) -> ExitCode {
    let compile_config = CompileConfig::default();
    let (logical_name, source) = match read_input(&options.input, compile_config.max_source_bytes) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };

    match fs::symlink_metadata(&options.output) {
        Ok(_) if !options.force => {
            eprintln!(
                "error[E5000]: output '{}' already exists; use --force to overwrite it",
                options.output.display()
            );
            return ExitCode::from(2);
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            eprintln!(
                "error[E5000]: could not inspect output '{}': {error}",
                options.output.display()
            );
            return ExitCode::from(2);
        }
    }

    let mut provider = match FsModuleProvider::new(&options.input, &logical_name, source) {
        Ok(provider) => provider,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let outcome = {
        let entry = provider.entry().clone();
        match linen::compile_executable_modules_with(
            &mut provider,
            &entry,
            compile_config,
            options.config,
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                eprintln!("error[E4000]: {error}");
                return ExitCode::from(2);
            }
        }
    };
    let program = match outcome.result {
        Ok(program) => program,
        Err(ModuleCompileError::Diagnostic(diagnostic)) => {
            return source_error(&outcome.sources, &diagnostic);
        }
        Err(ModuleCompileError::Provider(error)) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
        Err(error) => {
            eprintln!("internal error: {error}");
            return ExitCode::from(3);
        }
    };

    let (temporary_path, mut temporary_file) = match create_temporary_output(&options.output) {
        Ok(output) => output,
        Err(error) => {
            eprintln!(
                "error[E5000]: could not create temporary output for '{}': {error}",
                options.output.display()
            );
            return ExitCode::from(2);
        }
    };

    if let Err(diagnostic) =
        linen::render::check_offline_limit(program.as_compiled(), options.config.max_output_seconds)
    {
        drop(temporary_file);
        let _ = fs::remove_file(&temporary_path);
        return source_error(&outcome.sources, &diagnostic);
    }

    let mut engine = match program.create_engine(EngineConfig::from(options.config)) {
        Ok(engine) => engine,
        Err(error) => {
            drop(temporary_file);
            let _ = fs::remove_file(&temporary_path);
            return engine_create_error(&outcome.sources, error);
        }
    };

    let result = linen::render_offline(
        &mut engine,
        &mut temporary_file,
        options.config.max_output_seconds,
    );
    let flush_result = if result.is_ok() {
        temporary_file.flush()
    } else {
        Ok(())
    };
    drop(temporary_file);

    let report = match (result, flush_result) {
        (Ok(report), Ok(())) => report,
        (Ok(_), Err(error)) | (Err(linen::RenderError::Io(error)), _) => {
            let _ = fs::remove_file(&temporary_path);
            eprintln!(
                "error[E5000]: could not write output '{}': {error}",
                options.output.display()
            );
            return ExitCode::from(2);
        }
        (Err(linen::RenderError::VmCreate(linen::vm::VmCreateError::SizeOverflow)), _) => {
            let _ = fs::remove_file(&temporary_path);
            eprintln!("error[E4002]: VM buffer sizes overflow usize");
            return ExitCode::from(2);
        }
        (
            Err(linen::RenderError::VmCreate(linen::vm::VmCreateError::EventMemoryLimit {
                requested,
                limit,
            })),
            _,
        ) => {
            let _ = fs::remove_file(&temporary_path);
            eprintln!(
                "error[E4013]: event working memory requires {requested} bytes, exceeding the configured limit {limit}"
            );
            return ExitCode::from(2);
        }
        (
            Err(linen::RenderError::VmCreate(linen::vm::VmCreateError::EventConfiguration(error))),
            _,
        )
        | (
            Err(linen::RenderError::EngineCreate(linen::EngineCreateError::EventConfiguration(
                error,
            ))),
            _,
        ) => {
            let _ = fs::remove_file(&temporary_path);
            eprintln!("error[E4013]: {error}");
            return ExitCode::from(2);
        }
        (Err(linen::RenderError::VmMemoryLimit { requested, limit }), _) => {
            let _ = fs::remove_file(&temporary_path);
            eprintln!(
                "error[E4005]: VM working memory requires {requested} bytes, exceeding the configured limit {limit}"
            );
            return ExitCode::from(2);
        }
        (Err(linen::RenderError::Diagnostic(diagnostic)), _) => {
            let _ = fs::remove_file(&temporary_path);
            return source_error(&outcome.sources, &diagnostic);
        }
        (Err(error), _) => {
            let _ = fs::remove_file(&temporary_path);
            eprintln!("internal error: {error}");
            return ExitCode::from(3);
        }
    };

    if let Err(error) = publish_output(&temporary_path, &options.output, options.force) {
        let _ = fs::remove_file(&temporary_path);
        if error.kind() == io::ErrorKind::AlreadyExists && !options.force {
            eprintln!(
                "error[E5000]: output '{}' already exists; use --force to overwrite it",
                options.output.display()
            );
        } else {
            eprintln!(
                "error[E5000]: could not publish output '{}': {error}",
                options.output.display()
            );
        }
        return ExitCode::from(2);
    }

    println!("output: {}", options.output.display());
    println!("samples: {}", report.samples);
    println!("sample rate: {} Hz", report.sample_rate);
    println!("duration: {} s", report.duration_seconds);
    ExitCode::SUCCESS
}

fn play_from_args(arguments: &[OsString]) -> ExitCode {
    let options = match PlayOptions::parse(arguments) {
        Ok(options) => options,
        Err(ArgumentError::Usage(message)) => {
            eprint!("error: {message}\n\n{HELP}");
            return ExitCode::from(2);
        }
        Err(ArgumentError::InvalidNumber { option, value }) => {
            eprintln!("error[E4000]: invalid numeric value '{value}' for {option}");
            return ExitCode::from(2);
        }
        Err(ArgumentError::Config(error)) => {
            eprintln!("error[E4000]: {error}");
            return ExitCode::from(2);
        }
    };
    play_from_options(options)
}

fn play_from_options(options: PlayOptions) -> ExitCode {
    let compile_config = CompileConfig::default();
    let (logical_name, source) = match read_input(&options.input, compile_config.max_source_bytes) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let mut provider = match FsModuleProvider::new(&options.input, &logical_name, source) {
        Ok(provider) => provider,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let outcome = {
        let entry = provider.entry().clone();
        match linen::compile_executable_modules_with(
            &mut provider,
            &entry,
            compile_config,
            options.config,
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                eprintln!("error[E4000]: {error}");
                return ExitCode::from(2);
            }
        }
    };
    let program = match outcome.result {
        Ok(program) => program,
        Err(ModuleCompileError::Diagnostic(diagnostic)) => {
            return source_error(&outcome.sources, &diagnostic);
        }
        Err(ModuleCompileError::Provider(error)) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
        Err(error) => {
            eprintln!("internal error: {error}");
            return ExitCode::from(3);
        }
    };
    let engine_config = EngineConfig::from(options.config);
    let device = match RealtimeDevice::default_output(&program, engine_config) {
        Ok(device) => device,
        Err(RealtimeError::EngineCreate(error)) => {
            return engine_create_error(&outcome.sources, error);
        }
        Err(error) => return realtime_error(error),
    };
    let program = Arc::new(program);
    let stop = Arc::new(AtomicBool::new(false));
    let handler_stop = Arc::clone(&stop);
    if let Err(error) = ctrlc::set_handler(move || {
        handler_stop.store(true, Ordering::Release);
    }) {
        return realtime_message(format!("could not install Ctrl+C handler: {error}"));
    }
    let stream = match device.start(&program, engine_config, Arc::clone(&stop)) {
        Ok(stream) => stream,
        Err(RealtimeError::EngineCreate(error)) => {
            return engine_create_error(&outcome.sources, error);
        }
        Err(error) => return realtime_error(error),
    };

    println!("device: {}", stream.device());
    println!("backend: {}", stream.backend());
    println!("sample rate: {} Hz", stream.config().sample_rate);
    println!("channels: {}", stream.config().channels);
    println!("requested block size: {} frames", options.config.block_size);
    println!("playing; press Ctrl+C to stop");

    while !stream.is_stop_requested() {
        thread::sleep(Duration::from_millis(10));
    }
    let report = stream.stop();

    if let Some(error) = report.callback_error {
        match error {
            linen::CallbackError::Engine(error) => {
                match linen::render::runtime_error_diagnostic(program.as_compiled(), error) {
                    Ok(diagnostic) => return source_error(&outcome.sources, &diagnostic),
                    Err(linen::RenderError::MissingDebugOrigin { instruction }) => {
                        eprintln!(
                            "internal error: missing debug origin for VM instruction {instruction}"
                        );
                        return ExitCode::from(3);
                    }
                    Err(error) => return realtime_message(error),
                }
            }
            error @ linen::CallbackError::InvalidInterleavedBlock { .. } => {
                return realtime_message(error);
            }
        }
    }
    if report.fatal_stream_error {
        return if let Some(error) = report.stream_error {
            realtime_message(error)
        } else {
            realtime_message("fatal output stream error")
        };
    }
    if let Some(error) = report.pause_error {
        return realtime_message(format!("could not stop output stream: {error}"));
    }

    if let Some(frames) = report.negotiated_block_size {
        println!("negotiated block size: {frames} frames");
    }
    println!("callbacks: {}", report.stats.callbacks);
    println!("frames: {}", report.stats.frames);
    println!("stream errors: {}", report.stats.stream_errors);
    println!("xruns: {}", report.stats.xruns);
    println!("underruns: {}", report.stats.underruns);
    ExitCode::SUCCESS
}

fn realtime_error(error: RealtimeError) -> ExitCode {
    eprintln!("error[{}]: {error}", error.code());
    ExitCode::from(2)
}

fn realtime_message(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("error[{}]: {message}", ErrorCode::RealtimeHost);
    ExitCode::from(2)
}

fn publish_output(temporary: &Path, output: &Path, force: bool) -> io::Result<()> {
    if force {
        return fs::rename(temporary, output);
    }

    fs::hard_link(temporary, output)?;
    fs::remove_file(temporary)
}

fn read_input(path: &Path, max_source_bytes: usize) -> Result<(String, String), String> {
    let file = File::open(path)
        .map_err(|error| format!("error[E5000]: could not read '{}': {error}", path.display()))?;
    let read_limit = u64::try_from(max_source_bytes)
        .ok()
        .and_then(|limit| limit.checked_add(1))
        .unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    file.take(read_limit)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("error[E5000]: could not read '{}': {error}", path.display()))?;
    if bytes.len() > max_source_bytes {
        if let Err(error) = std::str::from_utf8(&bytes[..max_source_bytes])
            && error.error_len().is_some()
        {
            return Err(format!(
                "error[E5000]: could not read '{}': {error}",
                path.display()
            ));
        }
        let logical_name = path
            .file_name()
            .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
        return Err(format!(
            "error[E1002]: source '{logical_name}' contains at least {} bytes, exceeding the configured limit of {max_source_bytes}",
            bytes.len()
        ));
    }
    let source = String::from_utf8(bytes)
        .map_err(|error| format!("error[E5000]: could not read '{}': {error}", path.display()))?;
    let file_name = path.file_name().ok_or_else(|| {
        format!(
            "error[E5000]: could not determine logical source name for '{}'",
            path.display()
        )
    })?;
    Ok((file_name.to_string_lossy().into_owned(), source))
}

const STDLIB_NAMESPACE: &str = "stdlib/";
const STDLIB_MODULES: &[(&str, &str)] = &[
    (
        "stdlib/constants.ln",
        include_str!("../stdlib/constants.ln"),
    ),
    ("stdlib/mixing.ln", include_str!("../stdlib/mixing.ln")),
    ("stdlib/events.ln", include_str!("../stdlib/events.ln")),
    ("stdlib/notes.ln", include_str!("../stdlib/notes.ln")),
    (
        "stdlib/automation.ln",
        include_str!("../stdlib/automation.ln"),
    ),
    (
        "stdlib/sequencers.ln",
        include_str!("../stdlib/sequencers.ln"),
    ),
    (
        "stdlib/oscillators.ln",
        include_str!("../stdlib/oscillators.ln"),
    ),
    ("stdlib/filters.ln", include_str!("../stdlib/filters.ln")),
    (
        "stdlib/envelopes.ln",
        include_str!("../stdlib/envelopes.ln"),
    ),
    ("stdlib/random.ln", include_str!("../stdlib/random.ln")),
];

struct FsModuleProvider {
    root: PathBuf,
    entry: ModulePath,
    pending_entry: Option<String>,
}

impl FsModuleProvider {
    fn new(input: &Path, logical_name: &str, source: String) -> Result<Self, String> {
        let entry = ModulePath::new(logical_name).map_err(|error| {
            format!("error[E5000]: invalid entry module name '{logical_name}': {error}")
        })?;
        Ok(Self {
            root: input
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .to_path_buf(),
            entry,
            pending_entry: Some(source),
        })
    }

    const fn entry(&self) -> &ModulePath {
        &self.entry
    }

    fn stdlib_conflict(path: &Path, logical: &ModulePath) -> ModuleProviderError {
        ModuleProviderError::new(format!(
            "error[{}]: local source '{}' conflicts with embedded stdlib namespace `{logical}`; use a path outside `stdlib/`",
            ErrorCode::StdlibNamespaceConflict,
            path.display()
        ))
    }

    fn read_stdlib(
        root: &Path,
        logical: &ModulePath,
    ) -> Result<Option<String>, ModuleProviderError> {
        let path = root.join(logical.as_str());
        let embedded = STDLIB_MODULES
            .iter()
            .find_map(|(path, source)| (logical.as_str() == *path).then_some(*source));
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(embedded.map(str::to_owned));
            }
            Err(error) => {
                return Err(ModuleProviderError::new(format!(
                    "error[E5000]: could not inspect '{}': {error}",
                    path.display()
                )));
            }
        };
        let Some(embedded) = embedded else {
            return Err(Self::stdlib_conflict(&path, logical));
        };
        if !metadata.file_type().is_file() {
            return Err(Self::stdlib_conflict(&path, logical));
        }

        let file = File::open(&path).map_err(|error| {
            ModuleProviderError::new(format!(
                "error[E5000]: could not read '{}': {error}",
                path.display()
            ))
        })?;
        let read_limit = u64::try_from(embedded.len())
            .ok()
            .and_then(|limit| limit.checked_add(1))
            .unwrap_or(u64::MAX);
        let mut bytes = Vec::new();
        file.take(read_limit)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                ModuleProviderError::new(format!(
                    "error[E5000]: could not read '{}': {error}",
                    path.display()
                ))
            })?;
        if bytes.as_slice() != embedded.as_bytes() {
            return Err(Self::stdlib_conflict(&path, logical));
        }
        Ok(Some(embedded.to_owned()))
    }

    fn read_dependency(
        root: &Path,
        logical: &ModulePath,
        max_bytes: usize,
    ) -> Result<Option<String>, ModuleProviderError> {
        let path = root.join(logical.as_str());
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(ModuleProviderError::new(format!(
                    "error[E5000]: could not read '{}': {error}",
                    path.display()
                )));
            }
        };
        let read_limit = u64::try_from(max_bytes)
            .ok()
            .and_then(|limit| limit.checked_add(1))
            .unwrap_or(u64::MAX);
        let mut bytes = Vec::new();
        file.take(read_limit)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                ModuleProviderError::new(format!(
                    "error[E5000]: could not read '{}': {error}",
                    path.display()
                ))
            })?;
        if bytes.len() > max_bytes {
            if let Err(error) = std::str::from_utf8(&bytes[..max_bytes])
                && error.error_len().is_some()
            {
                return Err(ModuleProviderError::new(format!(
                    "error[E5000]: could not read '{}': {error}",
                    path.display()
                )));
            }
            return Err(ModuleProviderError::new(format!(
                "error[E1002]: source '{logical}' contains at least {} bytes, exceeding the remaining aggregate limit of {max_bytes}",
                bytes.len()
            )));
        }
        String::from_utf8(bytes).map(Some).map_err(|error| {
            ModuleProviderError::new(format!(
                "error[E5000]: could not read '{}': {error}",
                path.display()
            ))
        })
    }
}

impl ModuleSourceProvider for FsModuleProvider {
    fn read_module(
        &mut self,
        path: &ModulePath,
        max_bytes: usize,
    ) -> Result<Option<String>, ModuleProviderError> {
        if path == &self.entry
            && let Some(source) = self.pending_entry.take()
        {
            return Ok(Some(source));
        }
        if path.as_str().starts_with(STDLIB_NAMESPACE) {
            return Self::read_stdlib(&self.root, path);
        }
        Self::read_dependency(&self.root, path, max_bytes)
    }
}

fn engine_create_error(sources: &SourceMap, error: EngineCreateError) -> ExitCode {
    match error {
        EngineCreateError::Diagnostic(diagnostic) => source_error(sources, &diagnostic),
        error @ (EngineCreateError::InvalidConfiguration(_)
        | EngineCreateError::SampleRateMismatch { .. }) => {
            eprintln!("error[E4000]: {error}");
            ExitCode::from(2)
        }
        EngineCreateError::VmCreate(linen::vm::VmCreateError::InvalidConfiguration(error)) => {
            eprintln!("error[E4000]: {error}");
            ExitCode::from(2)
        }
        EngineCreateError::VmCreate(linen::vm::VmCreateError::SizeOverflow) => {
            eprintln!("error[E4002]: VM buffer sizes overflow usize");
            ExitCode::from(2)
        }
        EngineCreateError::VmCreate(linen::vm::VmCreateError::EventMemoryLimit {
            requested,
            limit,
        }) => {
            eprintln!(
                "error[E4013]: event working memory requires {requested} bytes, exceeding the configured limit {limit}"
            );
            ExitCode::from(2)
        }
        EngineCreateError::EventConfiguration(error)
        | EngineCreateError::VmCreate(linen::vm::VmCreateError::EventConfiguration(error)) => {
            eprintln!("error[E4013]: {error}");
            ExitCode::from(2)
        }
        EngineCreateError::VmCreate(linen::vm::VmCreateError::VmMemoryLimit {
            requested,
            limit,
        }) => {
            eprintln!(
                "error[E4005]: VM working memory requires {requested} bytes, exceeding the configured limit {limit}"
            );
            ExitCode::from(2)
        }
        error => {
            eprintln!("internal error: {error}");
            ExitCode::from(3)
        }
    }
}

fn source_error(sources: &SourceMap, diagnostic: &Diagnostic) -> ExitCode {
    match linen::render_diagnostic(sources, diagnostic) {
        Ok(rendered) => {
            eprint!("{rendered}");
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("internal error: could not render source diagnostic: {error}");
            ExitCode::from(3)
        }
    }
}

fn create_temporary_output(output: &Path) -> io::Result<(PathBuf, File)> {
    let parent = output.parent().unwrap_or_else(|| Path::new(""));
    let file_name = output
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing output file name"))?
        .to_string_lossy();

    for counter in 0..1_024_u32 {
        let path = parent.join(format!(".{file_name}.{}.{counter}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }

    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a unique temporary output name",
    ))
}

struct PlayOptions {
    input: PathBuf,
    config: RenderConfig,
}

impl PlayOptions {
    fn parse(arguments: &[OsString]) -> Result<Self, ArgumentError> {
        let mut input = None;
        let mut sample_rate = None;
        let mut block_size = None;
        let mut index = 0;

        while index < arguments.len() {
            let argument = &arguments[index];
            if argument == "--sample-rate" || argument == "--block-size" {
                index += 1;
                let value = arguments.get(index).ok_or_else(|| {
                    ArgumentError::Usage(format!(
                        "missing value for {}",
                        argument.to_string_lossy()
                    ))
                })?;
                if argument == "--sample-rate" {
                    if sample_rate.is_some() {
                        return Err(ArgumentError::Usage("duplicate --sample-rate".into()));
                    }
                    sample_rate = Some(parse_number(value, "--sample-rate")?);
                } else {
                    if block_size.is_some() {
                        return Err(ArgumentError::Usage("duplicate --block-size".into()));
                    }
                    block_size = Some(parse_number(value, "--block-size")?);
                }
            } else if argument.to_string_lossy().starts_with('-') {
                return Err(ArgumentError::Usage(format!(
                    "unknown option '{}'",
                    argument.to_string_lossy()
                )));
            } else if input.is_some() {
                return Err(ArgumentError::Usage(
                    "play accepts exactly one input file".into(),
                ));
            } else {
                input = Some(PathBuf::from(argument));
            }
            index += 1;
        }

        let input = input.ok_or_else(|| ArgumentError::Usage("missing input file".into()))?;
        let config = RenderConfig {
            sample_rate: sample_rate.unwrap_or(48_000),
            block_size: block_size.unwrap_or(128),
            ..RenderConfig::default()
        };
        config.validate().map_err(ArgumentError::Config)?;
        Ok(Self { input, config })
    }
}

struct OfflineOptions {
    input: PathBuf,
    output: PathBuf,
    config: RenderConfig,
    force: bool,
}

impl OfflineOptions {
    fn parse(command: &OsStr, arguments: &[OsString]) -> Result<Self, ArgumentError> {
        let mut input = None;
        let mut output = None;
        let mut sample_rate = None;
        let mut block_size = None;
        let mut max_seconds = None;
        let mut force = false;
        let mut index = 0;

        while index < arguments.len() {
            let argument = &arguments[index];
            if argument == "--force" {
                if force {
                    return Err(ArgumentError::Usage("duplicate --force".into()));
                }
                force = true;
                index += 1;
                continue;
            }

            if argument == "--output"
                || argument == "--sample-rate"
                || argument == "--block-size"
                || argument == "--max-seconds"
            {
                index += 1;
                let value = arguments.get(index).ok_or_else(|| {
                    ArgumentError::Usage(format!(
                        "missing value for {}",
                        argument.to_string_lossy()
                    ))
                })?;

                if argument == "--output" {
                    if output.is_some() {
                        return Err(ArgumentError::Usage("duplicate --output".into()));
                    }
                    output = Some(PathBuf::from(value));
                } else if argument == "--sample-rate" {
                    if sample_rate.is_some() {
                        return Err(ArgumentError::Usage("duplicate --sample-rate".into()));
                    }
                    sample_rate = Some(parse_number(value, "--sample-rate")?);
                } else if argument == "--block-size" {
                    if block_size.is_some() {
                        return Err(ArgumentError::Usage("duplicate --block-size".into()));
                    }
                    block_size = Some(parse_number(value, "--block-size")?);
                } else {
                    if max_seconds.is_some() {
                        return Err(ArgumentError::Usage("duplicate --max-seconds".into()));
                    }
                    max_seconds = Some(parse_number(value, "--max-seconds")?);
                }
            } else if argument.to_string_lossy().starts_with('-') {
                return Err(ArgumentError::Usage(format!(
                    "unknown option '{}'",
                    argument.to_string_lossy()
                )));
            } else if input.is_some() {
                return Err(ArgumentError::Usage(format!(
                    "{} accepts exactly one input file",
                    command.to_string_lossy()
                )));
            } else {
                input = Some(PathBuf::from(argument));
            }

            index += 1;
        }

        let input = input.ok_or_else(|| ArgumentError::Usage("missing input file".into()))?;
        let output = output.ok_or_else(|| ArgumentError::Usage("missing --output".into()))?;
        let config = RenderConfig {
            sample_rate: sample_rate.unwrap_or(48_000),
            block_size: block_size.unwrap_or(128),
            max_output_seconds: max_seconds.unwrap_or(600),
            max_delay_buffer_bytes: 64 * 1024 * 1024,
            max_vm_memory_bytes: 64 * 1024 * 1024,
            max_event_memory_bytes: 64 * 1024 * 1024,
        };
        config.validate().map_err(ArgumentError::Config)?;

        Ok(Self {
            input,
            output,
            config,
            force,
        })
    }
}

fn parse_number<T: std::str::FromStr>(
    value: &OsStr,
    option: &'static str,
) -> Result<T, ArgumentError> {
    value
        .to_str()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| ArgumentError::InvalidNumber {
            option,
            value: value.to_string_lossy().into_owned(),
        })
}

enum ArgumentError {
    Usage(String),
    InvalidNumber { option: &'static str, value: String },
    Config(RenderConfigError),
}

fn is_help(argument: &OsStr) -> bool {
    argument == "-h" || argument == "--help"
}

fn is_version(argument: &OsStr) -> bool {
    argument == "-V" || argument == "--version"
}
