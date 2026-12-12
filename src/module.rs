use std::{collections::BTreeMap, error::Error, fmt};

use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode,
    source::{SourceId, SourceMap, SourceSpan},
    syntax::{Identifier, Module, ModuleKind, ParserConfig, parse_module_with_config},
};

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ModulePath(String);

impl ModulePath {
    pub fn new(path: impl Into<String>) -> Result<Self, ModulePathError> {
        let path = path.into();
        if path.is_empty() {
            return Err(ModulePathError::Empty);
        }
        if path.starts_with('/') {
            return Err(ModulePathError::Absolute(path));
        }
        if path
            .chars()
            .any(|ch| ch == '\\' || ch == ':' || ch.is_control())
        {
            return Err(ModulePathError::InvalidCharacter(path));
        }

        let mut segments = Vec::new();
        for segment in path.split('/') {
            match segment {
                "" => return Err(ModulePathError::EmptySegment(path)),
                "." => {}
                ".." => {
                    if segments.pop().is_none() {
                        return Err(ModulePathError::EscapesRoot(path));
                    }
                }
                segment => segments.push(segment),
            }
        }

        let canonical = segments.join("/");
        let valid_file_name = canonical
            .rsplit('/')
            .next()
            .is_some_and(|name| name.len() > 3 && name.ends_with(".ln"));
        if !valid_file_name {
            return Err(ModulePathError::MissingExtension(path));
        }

        Ok(Self(canonical))
    }

    pub fn resolve(&self, imported: &str) -> Result<Self, ModulePathError> {
        if imported.starts_with('/') {
            return Err(ModulePathError::Absolute(imported.to_string()));
        }
        let parent = self.0.rsplit_once('/').map_or("", |(parent, _)| parent);
        let joined = if parent.is_empty() {
            imported.to_string()
        } else {
            format!("{parent}/{imported}")
        };
        Self::new(joined)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ModulePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModulePathError {
    Empty,
    Absolute(String),
    EscapesRoot(String),
    InvalidCharacter(String),
    EmptySegment(String),
    MissingExtension(String),
}

impl fmt::Display for ModulePathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("module path must not be empty"),
            Self::Absolute(path) => write!(formatter, "module path `{path}` must be relative"),
            Self::EscapesRoot(path) => {
                write!(
                    formatter,
                    "module path `{path}` escapes the source-set root"
                )
            }
            Self::InvalidCharacter(path) => write!(
                formatter,
                "module path `{path}` contains a backslash, colon, or control character"
            ),
            Self::EmptySegment(path) => {
                write!(formatter, "module path `{path}` contains an empty segment")
            }
            Self::MissingExtension(path) => write!(
                formatter,
                "module path `{path}` must name a file with the .ln extension"
            ),
        }
    }
}

impl Error for ModulePathError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModuleSourceSetError {
    InvalidPath(ModulePathError),
    DuplicatePath(ModulePath),
}

impl fmt::Display for ModuleSourceSetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath(error) => error.fmt(formatter),
            Self::DuplicatePath(path) => {
                write!(
                    formatter,
                    "module source `{path}` was supplied more than once"
                )
            }
        }
    }
}

impl Error for ModuleSourceSetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidPath(error) => Some(error),
            Self::DuplicatePath(_) => None,
        }
    }
}

impl From<ModulePathError> for ModuleSourceSetError {
    fn from(error: ModulePathError) -> Self {
        Self::InvalidPath(error)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModuleSourceSet {
    entry: ModulePath,
    sources: BTreeMap<ModulePath, String>,
}

impl ModuleSourceSet {
    pub fn new(
        entry: impl Into<String>,
        source: impl Into<String>,
    ) -> Result<Self, ModulePathError> {
        let entry = ModulePath::new(entry)?;
        let mut sources = BTreeMap::new();
        sources.insert(entry.clone(), source.into());
        Ok(Self { entry, sources })
    }

    pub fn add_module(
        &mut self,
        path: impl Into<String>,
        source: impl Into<String>,
    ) -> Result<(), ModuleSourceSetError> {
        let path = ModulePath::new(path)?;
        if self.sources.contains_key(&path) {
            return Err(ModuleSourceSetError::DuplicatePath(path));
        }
        self.sources.insert(path, source.into());
        Ok(())
    }

    pub const fn entry(&self) -> &ModulePath {
        &self.entry
    }

    pub fn entry_source(&self) -> &str {
        self.sources
            .get(&self.entry)
            .expect("the entry source is inserted with its path")
    }

    pub fn source(&self, path: &ModulePath) -> Option<&str> {
        self.sources.get(path).map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ModulePath, &str)> {
        self.sources
            .iter()
            .map(|(path, source)| (path, source.as_str()))
    }

    pub fn len(&self) -> usize {
        self.sources.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModuleProviderError {
    message: String,
}

impl ModuleProviderError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ModuleProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ModuleProviderError {}

pub trait ModuleSourceProvider {
    fn read_module(
        &mut self,
        path: &ModulePath,
        max_bytes: usize,
    ) -> Result<Option<String>, ModuleProviderError>;
}

impl ModuleSourceProvider for &ModuleSourceSet {
    fn read_module(
        &mut self,
        path: &ModulePath,
        _max_bytes: usize,
    ) -> Result<Option<String>, ModuleProviderError> {
        Ok(self.source(path).map(str::to_owned))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModuleLoadError {
    Diagnostic(Diagnostic),
    Provider(ModuleProviderError),
}

impl fmt::Display for ModuleLoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Diagnostic(diagnostic) => diagnostic.fmt(formatter),
            Self::Provider(error) => error.fmt(formatter),
        }
    }
}

impl Error for ModuleLoadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Diagnostic(diagnostic) => Some(diagnostic),
            Self::Provider(error) => Some(error),
        }
    }
}

impl From<Diagnostic> for ModuleLoadError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Diagnostic(diagnostic)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ModuleId(usize);

impl ModuleId {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModuleLimits {
    pub max_modules: usize,
    pub max_depth: usize,
}

impl Default for ModuleLimits {
    fn default() -> Self {
        Self {
            max_modules: 128,
            max_depth: 32,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedImport {
    pub alias: Identifier,
    pub target: ModuleId,
    pub path: ModulePath,
    pub span: crate::SourceSpan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedModule {
    pub id: ModuleId,
    pub path: ModulePath,
    pub source: SourceId,
    pub depth: usize,
    pub imports: Vec<ResolvedImport>,
    pub ast: Module,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModuleGraph {
    pub entry: ModuleId,
    pub modules: Vec<ParsedModule>,
}

impl ModuleGraph {
    pub fn get(&self, id: ModuleId) -> Option<&ParsedModule> {
        self.modules.get(id.index())
    }

    pub fn entry_module(&self) -> &ParsedModule {
        self.get(self.entry)
            .expect("the entry module must belong to its graph")
    }
}

struct Loader<'a, P: ModuleSourceProvider> {
    provider: &'a mut P,
    sources: &'a mut SourceMap,
    entry_root_prefix: String,
    max_source_bytes: usize,
    remaining_source_bytes: usize,
    parser: ParserConfig,
    limits: ModuleLimits,
    ids: BTreeMap<ModulePath, ModuleId>,
    modules: Vec<ParsedModule>,
    active: Vec<ModuleId>,
    active_imports: Vec<SourceSpan>,
}

impl<P: ModuleSourceProvider> Loader<'_, P> {
    fn resolve_import(
        &self,
        importer: &ModulePath,
        imported: &str,
    ) -> Result<ModulePath, ModulePathError> {
        let relative = importer
            .as_str()
            .strip_prefix(&self.entry_root_prefix)
            .expect("loaded modules must remain within the entry root");
        let relative = ModulePath::new(relative)
            .expect("a root-relative importer must retain a valid module path");
        let resolved = if imported.starts_with("stdlib/") {
            ModulePath::new(imported)?
        } else {
            relative.resolve(imported)?
        };
        ModulePath::new(format!("{}{resolved}", self.entry_root_prefix))
    }

    fn check_depth(
        &self,
        depth: usize,
        import_span: Option<SourceSpan>,
    ) -> Result<(), ModuleLoadError> {
        if depth <= self.limits.max_depth {
            return Ok(());
        }
        Err(Diagnostic::error(
            ErrorCode::ModuleDepthLimit,
            "module dependency depth limit exceeded",
            DiagnosticLabel::new(
                import_span.expect("an over-depth dependency has an import"),
                format!(
                    "this module exceeds the configured maximum depth of {}",
                    self.limits.max_depth
                ),
            ),
        )
        .into())
    }

    fn load(
        &mut self,
        path: ModulePath,
        depth: usize,
        import_span: Option<SourceSpan>,
        kind: ModuleKind,
    ) -> Result<ModuleId, ModuleLoadError> {
        if let Some(id) = self.ids.get(&path).copied() {
            if self.active.contains(&id) {
                let span = import_span.expect("a cycle closes at an import");
                let mut diagnostic = Diagnostic::error(
                    ErrorCode::ModuleCycle,
                    format!("module import cycle includes `{path}`"),
                    DiagnosticLabel::new(span, "this import closes the dependency cycle"),
                );
                if self.active.last().copied() != Some(id) {
                    for active_import in &self.active_imports {
                        diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                            *active_import,
                            "this import belongs to the active module path",
                        ));
                    }
                }
                return Err(diagnostic.into());
            }
            self.check_depth(depth, import_span)?;
            return Ok(id);
        }

        if let Some(span) = import_span {
            if self.modules.len() >= self.limits.max_modules {
                return Err(Diagnostic::error(
                    ErrorCode::ModuleCountLimit,
                    "module count limit exceeded",
                    DiagnosticLabel::new(
                        span,
                        format!(
                            "this module exceeds the configured maximum of {}",
                            self.limits.max_modules
                        ),
                    ),
                )
                .into());
            }
            self.check_depth(depth, Some(span))?;
        }

        let source = self
            .provider
            .read_module(&path, self.remaining_source_bytes)
            .map_err(ModuleLoadError::Provider)?;
        let Some(source) = source else {
            if let Some(span) = import_span {
                return Err(Diagnostic::error(
                    ErrorCode::MissingModule,
                    format!("missing module `{path}`"),
                    DiagnosticLabel::new(span, "this path has no supplied source"),
                )
                .into());
            }
            return Err(ModuleLoadError::Provider(ModuleProviderError::new(
                format!("entry module `{path}` was not found"),
            )));
        };

        if import_span.is_none() && self.modules.len() >= self.limits.max_modules {
            let source_id = self.store_source(&path, &source)?;
            return Err(Diagnostic::error(
                ErrorCode::ModuleCountLimit,
                "module count limit exceeded",
                DiagnosticLabel::new(
                    SourceSpan::empty(source_id, 0),
                    "the entry module exceeds the configured maximum of zero",
                ),
            )
            .into());
        }

        let source_id = self.store_source(&path, &source)?;
        let ast = parse_module_with_config(&source, source_id, kind, self.parser)?;
        self.parser.max_tokens = self
            .parser
            .max_tokens
            .checked_sub(ast.token_count)
            .expect("the parser enforces the remaining token budget");
        self.parser.max_nodes = self
            .parser
            .max_nodes
            .checked_sub(ast.node_count)
            .expect("the parser enforces the remaining AST budget");

        let id = ModuleId::new(self.modules.len());
        self.ids.insert(path.clone(), id);
        self.modules.push(ParsedModule {
            id,
            path: path.clone(),
            source: source_id,
            depth,
            imports: Vec::new(),
            ast: ast.clone(),
        });
        self.active.push(id);
        if let Some(import_span) = import_span {
            self.active_imports.push(import_span);
        }

        let resolved: Result<Vec<ResolvedImport>, ModuleLoadError> = (|| {
            let mut resolved = Vec::with_capacity(ast.imports.len());
            for import in &ast.imports {
                let target_path =
                    self.resolve_import(&path, &import.path.value)
                        .map_err(|error| {
                            Diagnostic::error(
                                ErrorCode::InvalidModulePath,
                                format!("invalid module path: {error}"),
                                DiagnosticLabel::new(
                                    import.path.span,
                                    "this path cannot identify a module in the source-set root",
                                ),
                            )
                        })?;
                let target = self.load(
                    target_path.clone(),
                    depth + 1,
                    Some(import.path.span),
                    ModuleKind::Library,
                )?;
                resolved.push(ResolvedImport {
                    alias: import.alias.clone(),
                    target,
                    path: target_path,
                    span: import.path.span,
                });
            }
            Ok(resolved)
        })();

        self.active.pop();
        if import_span.is_some() {
            self.active_imports.pop();
        }
        let resolved = resolved?;
        self.modules[id.index()].imports = resolved;
        Ok(id)
    }

    fn store_source(
        &mut self,
        path: &ModulePath,
        source: &str,
    ) -> Result<SourceId, ModuleLoadError> {
        if source.len() <= self.remaining_source_bytes {
            self.remaining_source_bytes -= source.len();
            return Ok(self.sources.add_source(path.as_str(), source));
        }

        let mut end = self.remaining_source_bytes.min(source.len());
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        let source_id = self.sources.add_source(path.as_str(), &source[..end]);
        Err(Diagnostic::error(
            ErrorCode::SourceLimit,
            format!(
                "module graph contains at least {} bytes, exceeding the aggregate limit of {}",
                self.max_source_bytes.saturating_add(1),
                self.max_source_bytes
            ),
            DiagnosticLabel::new(
                SourceSpan::empty(source_id, end),
                "the aggregate source byte limit ends here",
            ),
        )
        .into())
    }
}

pub fn load_module_graph(
    supplied: &ModuleSourceSet,
    sources: &mut SourceMap,
    max_source_bytes: usize,
    parser: ParserConfig,
    limits: ModuleLimits,
) -> Result<ModuleGraph, ModuleLoadError> {
    let mut provider = supplied;
    load_module_graph_with(
        &mut provider,
        supplied.entry(),
        sources,
        max_source_bytes,
        parser,
        limits,
    )
}

pub fn load_module_graph_with<P: ModuleSourceProvider>(
    provider: &mut P,
    entry_path: &ModulePath,
    sources: &mut SourceMap,
    max_source_bytes: usize,
    parser: ParserConfig,
    limits: ModuleLimits,
) -> Result<ModuleGraph, ModuleLoadError> {
    let entry_root_prefix = entry_path
        .as_str()
        .rsplit_once('/')
        .map_or_else(String::new, |(parent, _)| format!("{parent}/"));
    let mut loader = Loader {
        provider,
        sources,
        entry_root_prefix,
        max_source_bytes,
        remaining_source_bytes: max_source_bytes,
        parser,
        limits,
        ids: BTreeMap::new(),
        modules: Vec::new(),
        active: Vec::new(),
        active_imports: Vec::new(),
    };
    let entry = loader.load(entry_path.clone(), 0, None, ModuleKind::Entry)?;
    Ok(ModuleGraph {
        entry,
        modules: loader.modules,
    })
}
