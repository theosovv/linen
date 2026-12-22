use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode,
    module::{ModuleGraph, ModuleId},
    source::SourceSpan,
    syntax::{
        BinaryOp, DurationUnit, EventDecl, EventDirection, Expr, ExprKind, FieldDecl, FieldValue,
        FunctionDecl, GenericParameterKind, Identifier, LetDecl, MatchArm, ModuleTopDecl, Pattern,
        PatternKind, Program, RenderDecl, TopDecl, TypeAnnotation, TypeArgument, TypeArgumentKind,
        TypeDecl, TypeDeclKind, TypeName,
    },
};

use super::{
    BindingId, ConstArgument, ContainerType, EvalScalar, EvalValue, EventField, EventType,
    ExportedSymbol, FieldId, FunctionId, FunctionLimits, GenericArgument, InlineFunctionType,
    InlineFunctionTypeId, LayoutContext, LayoutError, OptionType, PatternLimits, Scopes,
    SymbolStorage, TimedField, TimedType, Type, TypeId, TypedBinding, TypedEventDecl, TypedExpr,
    TypedExprKind, TypedFieldDecl, TypedFieldPattern, TypedFieldValue, TypedFunction,
    TypedGenericParameter, TypedInlineParameter, TypedInlineReducer, TypedMatchArm, TypedModule,
    TypedModuleGraph, TypedModuleTopDecl, TypedParameter, TypedPattern, TypedPatternKind,
    TypedProgram, TypedRender, TypedTopDecl, TypedTypeDecl, TypedTypeDeclKind, TypedVariantDecl,
    VariantId, builtin_by_name, layout_of, resolve::Namespace,
};

type Constants = HashMap<BindingId, EvalValue>;
type Values = HashMap<BindingId, Option<EvalValue>>;

fn duplicate_declaration(name: &Identifier, first_span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DuplicateBinding,
        format!("duplicate binding `{}`", name.name),
        DiagnosticLabel::new(
            name.span,
            "this name was already declared in the same scope",
        ),
    )
    .with_secondary(DiagnosticLabel::new(
        first_span,
        format!("first definition of `{}` is here", name.name),
    ))
}

fn semantic_order(graph: &ModuleGraph) -> Vec<ModuleId> {
    fn visit(graph: &ModuleGraph, id: ModuleId, visited: &mut [bool], order: &mut Vec<ModuleId>) {
        if visited[id.index()] {
            return;
        }
        visited[id.index()] = true;
        let module = graph.get(id).expect("a resolved module must exist");
        for import in &module.imports {
            visit(graph, import.target, visited, order);
        }
        order.push(id);
    }

    let mut visited = vec![false; graph.modules.len()];
    let mut order = Vec::with_capacity(graph.modules.len());
    visit(graph, graph.entry, &mut visited, &mut order);
    order
}

fn typed_symbols(declaration: &TypedTopDecl) -> Vec<(&Identifier, ExportedSymbol)> {
    match declaration {
        TypedTopDecl::Binding(binding) => vec![(&binding.name, ExportedSymbol::Value(binding.id))],
        TypedTopDecl::Function(function) => {
            vec![(&function.name, ExportedSymbol::Function(function.id))]
        }
        TypedTopDecl::Event(_) => Vec::new(),
        TypedTopDecl::Type(declaration) => {
            let mut symbols = vec![(&declaration.name, ExportedSymbol::Type(declaration.id))];
            if let TypedTypeDeclKind::Variant(variants) = &declaration.kind {
                symbols.extend(
                    variants
                        .iter()
                        .map(|variant| (&variant.name, ExportedSymbol::Variant(variant.id))),
                );
            }
            symbols
        }
    }
}

fn validate_exported_declarations(
    declarations: &[TypedTopDecl],
    sources: &[ModuleTopDecl],
    symbols: &SymbolStorage,
    public_types: &BTreeSet<TypeId>,
) -> Result<(), Diagnostic> {
    for (declaration, source) in declarations.iter().zip(sources) {
        if !source.exported {
            continue;
        }
        match declaration {
            TypedTopDecl::Binding(binding) => {
                let primary = binding
                    .annotation
                    .as_ref()
                    .map_or(binding.value.span, |annotation| annotation.span);
                check_public_type(binding.value.ty, primary, symbols, public_types)?;
            }
            TypedTopDecl::Function(function) => {
                for parameter in &function.parameters {
                    let ty = symbols
                        .get(parameter.id)
                        .expect("a function parameter must have a stored type")
                        .ty;
                    check_public_type(ty, parameter.annotation.span, symbols, public_types)?;
                }
                check_public_type(
                    function.body.ty,
                    function.result.span,
                    symbols,
                    public_types,
                )?;
            }
            TypedTopDecl::Event(_) => {}
            TypedTopDecl::Type(declaration) => {
                let fields: Vec<&TypedFieldDecl> = match &declaration.kind {
                    TypedTypeDeclKind::Record(fields) => fields.iter().collect(),
                    TypedTypeDeclKind::Variant(variants) => variants
                        .iter()
                        .flat_map(|variant| variant.fields.as_deref().unwrap_or(&[]))
                        .collect(),
                };
                for field in fields {
                    check_public_type(field.ty, field.annotation.span, symbols, public_types)?;
                }
            }
        }
    }
    Ok(())
}

fn check_public_type(
    ty: Type,
    primary: SourceSpan,
    symbols: &SymbolStorage,
    public_types: &BTreeSet<TypeId>,
) -> Result<(), Diagnostic> {
    match ty {
        Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_) => {
            let definition = symbols
                .container(ty)
                .expect("an interned container type must have a definition");
            return check_public_type(definition.element, primary, symbols, public_types);
        }
        Type::Timed(id) => {
            let definition = symbols
                .timed(id)
                .expect("an interned Timed type must have a definition");
            return check_public_type(definition.payload, primary, symbols, public_types);
        }
        Type::Option(id) => {
            let definition = symbols
                .option(id)
                .expect("an interned Option type must have a definition");
            return check_public_type(definition.payload, primary, symbols, public_types);
        }
        Type::Record(_) | Type::Variant(_) => {}
        _ => return Ok(()),
    }
    let (Type::Record(id) | Type::Variant(id)) = ty else {
        unreachable!();
    };
    if public_types.contains(&id) {
        return Ok(());
    }
    let declaration = symbols
        .get_type(id)
        .expect("a referenced named type must have a stored declaration");
    Err(Diagnostic::error(
        ErrorCode::PrivateModuleMember,
        format!(
            "exported API mentions private type `{}`",
            declaration.name.name
        ),
        DiagnosticLabel::new(primary, "this named type is not exported"),
    )
    .with_secondary(DiagnosticLabel::new(
        declaration.name.span,
        "the private type is declared here",
    )))
}

fn namespace_for(module: &TypedModule) -> Namespace {
    let mut private = BTreeMap::new();
    for declaration in &module.declarations {
        if !declaration.exported {
            for (name, _) in typed_symbols(&declaration.declaration) {
                private.insert(name.name.clone(), name.span);
            }
        }
    }
    Namespace {
        exported: module.exports.clone(),
        private,
    }
}

pub fn check_modules(
    graph: &ModuleGraph,
    symbols: &mut SymbolStorage,
    sample_rate: u32,
    limits: FunctionLimits,
    patterns: PatternLimits,
) -> Result<TypedModuleGraph, Diagnostic> {
    symbols.clear();
    symbols.ensure_event_intrinsics(graph.entry_module().ast.span);
    let order = semantic_order(graph);
    let mut constants = HashMap::new();
    let mut functions = Vec::new();
    let mut evaluator = ExpansionEvaluator::new_with_sample_rate(limits, sample_rate, patterns);
    let mut typed_by_id = BTreeMap::new();
    let mut output = None;
    let mut render = None;

    for id in order {
        let parsed = graph.get(id).expect("semantic order contains a module");
        let mut scopes = Scopes::new();
        let mut declared_names = BTreeMap::new();

        for import in &parsed.imports {
            if let Some(first_span) = declared_names.get(&import.alias.name).copied() {
                return Err(duplicate_declaration(&import.alias, first_span));
            }
            let imported = typed_by_id
                .get(&import.target)
                .expect("dependency post-order provides the typed module");
            scopes.define_namespace(import.alias.name.clone(), namespace_for(imported));
            declared_names.insert(import.alias.name.clone(), import.alias.span);
        }

        let source_declarations: Vec<_> = parsed
            .ast
            .declarations
            .iter()
            .map(|declaration| &declaration.declaration)
            .collect();
        let declarations = check_declarations(
            &source_declarations,
            &mut DeclarationContext {
                symbols,
                scopes: &mut scopes,
                constants: &mut constants,
                functions: &mut functions,
                evaluator: &mut evaluator,
                declared_names: &mut declared_names,
                entry: id == graph.entry,
            },
        )?;

        if id == graph.entry {
            let output_id = scopes.lookup_value("out").ok_or_else(|| {
                let render = parsed
                    .ast
                    .render
                    .as_ref()
                    .expect("entry parser guarantees render");
                Diagnostic::error(
                    ErrorCode::MissingOutput,
                    "missing required `out` binding",
                    DiagnosticLabel::new(
                        render.span,
                        "add `let out = ...;` before this render declaration",
                    ),
                )
            })?;
            let output_type = symbols
                .get(output_id)
                .expect("the output binding must have a stored symbol")
                .ty;
            let channels = match output_type {
                Type::Sig => 1,
                Type::Stereo => 2,
                Type::Float => unreachable!("output Float receives an explicit mono lift"),
                _ => unreachable!("non-audio output is rejected before IR lowering"),
            };
            output = Some(output_id);
            render = Some(check_render(
                parsed
                    .ast
                    .render
                    .as_ref()
                    .expect("entry parser guarantees render"),
                sample_rate,
                channels,
            )?);
        }

        let mut public_types = BTreeSet::new();
        for module in typed_by_id.values() {
            for symbol in module.exports.values() {
                if let ExportedSymbol::Type(id) = symbol {
                    public_types.insert(*id);
                }
            }
        }
        for (declaration, source) in declarations.iter().zip(&parsed.ast.declarations) {
            if source.exported
                && let TypedTopDecl::Type(declaration) = declaration
            {
                public_types.insert(declaration.id);
            }
        }
        validate_exported_declarations(
            &declarations,
            &parsed.ast.declarations,
            symbols,
            &public_types,
        )?;

        let mut exports = BTreeMap::new();
        let declarations = declarations
            .into_iter()
            .zip(&parsed.ast.declarations)
            .map(|(declaration, source)| {
                if source.exported {
                    for (name, symbol) in typed_symbols(&declaration) {
                        exports.insert(name.name.clone(), symbol);
                    }
                }
                TypedModuleTopDecl {
                    exported: source.exported,
                    declaration,
                    span: source.span,
                }
            })
            .collect();
        typed_by_id.insert(
            id,
            TypedModule {
                id,
                path: parsed.path.clone(),
                source: parsed.source,
                declarations,
                exports,
                span: parsed.ast.span,
            },
        );
    }

    let modules = (0..graph.modules.len())
        .map(|index| {
            typed_by_id
                .remove(&ModuleId::new(index))
                .expect("every loaded module must be typed")
        })
        .collect();
    Ok(TypedModuleGraph {
        entry: graph.entry,
        modules,
        output: output.expect("entry output is checked"),
        render: render.expect("entry render is checked"),
        span: graph.entry_module().ast.span,
    })
}

struct DeclarationContext<'a> {
    symbols: &'a mut SymbolStorage,
    scopes: &'a mut Scopes,
    constants: &'a mut Constants,
    functions: &'a mut Vec<TypedFunction>,
    evaluator: &'a mut ExpansionEvaluator,
    declared_names: &'a mut BTreeMap<String, SourceSpan>,
    entry: bool,
}

fn check_declarations(
    declarations: &[&TopDecl],
    context: &mut DeclarationContext,
) -> Result<Vec<TypedTopDecl>, Diagnostic> {
    let DeclarationContext {
        symbols,
        scopes,
        constants,
        functions,
        evaluator,
        declared_names,
        entry,
    } = context;
    let mut typed_declarations = Vec::with_capacity(declarations.len());

    for top_declaration in declarations {
        match *top_declaration {
            TopDecl::Type(declaration) => {
                let mut type_context = DeclarationContext {
                    symbols,
                    scopes,
                    constants,
                    functions,
                    evaluator,
                    declared_names,
                    entry: *entry,
                };
                let typed = check_type_declaration(declaration, &mut type_context)?;
                typed_declarations.push(typed);
            }
            TopDecl::Function(function) => {
                if let Some(first_span) = declared_names.get(&function.name.name).copied() {
                    return Err(duplicate_declaration(&function.name, first_span));
                }

                let typed =
                    check_function(function, scopes, symbols, constants, functions, evaluator)?;

                scopes.define_function(function.name.name.clone(), typed.id);
                declared_names.insert(function.name.name.clone(), function.name.span);
                functions.push(typed.clone());
                typed_declarations.push(TypedTopDecl::Function(typed));
            }
            TopDecl::Event(declaration) => {
                if let Some(first_span) = declared_names.get(&declaration.name.name).copied() {
                    return Err(Diagnostic::error(
                        ErrorCode::InvalidEventDeclaration,
                        "duplicate event stream declaration",
                        DiagnosticLabel::new(
                            declaration.name.span,
                            "this event stream name is already declared",
                        ),
                    )
                    .with_secondary(DiagnosticLabel::new(
                        first_span,
                        "the first declaration is here",
                    )));
                }
                let typed = check_event_declaration(declaration, scopes, symbols, *entry)?;
                declared_names.insert(declaration.name.name.clone(), declaration.name.span);
                typed_declarations.push(TypedTopDecl::Event(typed));
            }
            TopDecl::Let(declaration) => {
                if let Some(first_span) = declared_names.get(&declaration.name.name).copied() {
                    return Err(duplicate_declaration(&declaration.name, first_span));
                }

                let mut values = HashMap::new();
                let expected = inference_expected(
                    &declaration.value,
                    declaration.annotation.as_ref(),
                    scopes,
                    symbols,
                )?;
                let value = if let Some(expected) = expected {
                    let mut context = CheckContext {
                        scopes,
                        symbols,
                        constants,
                        functions,
                        evaluator,
                        values: &mut values,
                    };
                    check_expression_expecting(&declaration.value, Some(expected), &mut context)?
                } else {
                    check_expression(
                        &declaration.value,
                        scopes,
                        symbols,
                        constants,
                        functions,
                        evaluator,
                        &mut values,
                    )?
                };
                let value =
                    apply_declaration_type(declaration, value, constants, scopes, symbols, *entry)?;
                let constant = if value.ty == Type::U64 {
                    if matches!(
                        &value.kind,
                        TypedExprKind::BuiltinCall {
                            builtin: super::BuiltinId::U64,
                            ..
                        }
                    ) {
                        evaluator.evaluate(&value, constants, functions, &mut HashMap::new())?
                    } else {
                        evaluate_static_u64(&value, constants, functions, evaluator, &mut values)?
                    }
                } else {
                    evaluator.evaluate(&value, constants, functions, &mut HashMap::new())?
                };
                if value.ty == Type::Float && constant.is_none() {
                    return Err(invalid_float(value.span));
                }

                let id = symbols.define(
                    declaration.name.name.clone(),
                    value.ty,
                    declaration.name.span,
                );

                if let Some(constant) = constant {
                    constants.insert(id, constant);
                }

                scopes.define_value(declaration.name.name.clone(), id);
                declared_names.insert(declaration.name.name.clone(), declaration.name.span);
                typed_declarations.push(TypedTopDecl::Binding(TypedBinding {
                    id,
                    name: declaration.name.clone(),
                    annotation: declaration.annotation.clone(),
                    value,
                    span: declaration.span,
                }));
            }
        }
    }

    Ok(typed_declarations)
}

fn check_event_declaration(
    declaration: &EventDecl,
    scopes: &mut Scopes,
    symbols: &mut SymbolStorage,
    entry: bool,
) -> Result<TypedEventDecl, Diagnostic> {
    if !entry && declaration.direction != EventDirection::Stream {
        return Err(Diagnostic::error(
            ErrorCode::InvalidEventDeclaration,
            "external event streams are allowed only in the entry module",
            DiagnosticLabel::new(
                declaration.name.span,
                "only `event stream` is valid in a library module",
            ),
        ));
    }
    let ty = resolve_type(&declaration.annotation, scopes, symbols)?;
    let Type::Events(_) = ty else {
        return Err(Diagnostic::error(
            ErrorCode::EventDirectionMismatch,
            "event declaration requires `Events<T, N>`",
            DiagnosticLabel::new(
                declaration.annotation.span,
                "this annotation does not declare an event batch",
            ),
        ));
    };
    let definition = symbols
        .container(ty)
        .expect("an interned event batch must have a definition");
    let ConstArgument::Value(capacity) = definition.capacity else {
        return Err(invalid_capacity(declaration.annotation.span));
    };
    let payload = layout_of(definition.element, LayoutContext::EventPayload, symbols)
        .map_err(|error| layout_diagnostic(declaration.annotation.span, error))?;
    let capacity_span =
        if let crate::syntax::TypeName::Applied { arguments, .. } = &declaration.annotation.kind {
            arguments
                .get(1)
                .map_or(declaration.annotation.span, |argument| argument.span)
        } else {
            declaration.annotation.span
        };
    let live = super::batch_live_bytes(payload, capacity)
        .map_err(|error| layout_diagnostic(capacity_span, error))?;
    live.checked_mul(2)
        .ok_or_else(|| layout_diagnostic(capacity_span, LayoutError::Overflow))?;
    let binding = symbols.define(declaration.name.name.clone(), ty, declaration.name.span);
    scopes.define_value(declaration.name.name.clone(), binding);
    Ok(TypedEventDecl {
        id: symbols.define_event_stream(binding, declaration.direction),
        binding,
        direction: declaration.direction,
        name: declaration.name.clone(),
        annotation: declaration.annotation.clone(),
        ty,
        span: declaration.span,
    })
}

fn check_type_declaration(
    declaration: &TypeDecl,
    context: &mut DeclarationContext,
) -> Result<TypedTopDecl, Diagnostic> {
    if declaration.name.name == "Stereo" {
        return Err(Diagnostic::error(
            ErrorCode::DuplicateBinding,
            "type `Stereo` conflicts with a builtin type",
            DiagnosticLabel::new(
                declaration.name.span,
                "this builtin type cannot be replaced",
            ),
        )
        .with_note("user-defined types cannot replace `Stereo`"));
    }

    let mut new_names = BTreeMap::new();
    claim_declaration_name(&declaration.name, context.declared_names, &mut new_names)?;

    let id = TypeId::new(context.symbols.type_len());
    let mut next_variant = context.symbols.variant_len();
    let mut next_field = context.symbols.field_len();
    let kind = match &declaration.kind {
        TypeDeclKind::Record(fields) => {
            let fields = check_type_fields(fields, &mut next_field, context)?;
            TypedTypeDeclKind::Record(fields)
        }
        TypeDeclKind::Variant(variants) => {
            let mut typed_variants = Vec::with_capacity(variants.len());
            for variant in variants {
                claim_declaration_name(&variant.name, context.declared_names, &mut new_names)?;
                let fields = variant
                    .fields
                    .as_deref()
                    .map(|fields| check_type_fields(fields, &mut next_field, context))
                    .transpose()?;
                let variant_id = VariantId::new(next_variant);
                next_variant += 1;
                typed_variants.push(TypedVariantDecl {
                    id: variant_id,
                    parent: id,
                    name: variant.name.clone(),
                    fields,
                    span: variant.span,
                });
            }
            TypedTypeDeclKind::Variant(typed_variants)
        }
    };

    let declaration = TypedTypeDecl {
        id,
        name: declaration.name.clone(),
        kind,
        span: declaration.span,
    };
    context.symbols.define_type(declaration.clone());
    context
        .scopes
        .define_type(declaration.name.name.clone(), id);
    context
        .declared_names
        .insert(declaration.name.name.clone(), declaration.name.span);

    match &declaration.kind {
        TypedTypeDeclKind::Record(fields) => {
            for field in fields {
                context.symbols.define_field(field.clone());
            }
        }
        TypedTypeDeclKind::Variant(variants) => {
            for variant in variants {
                context
                    .scopes
                    .define_variant(variant.name.name.clone(), variant.id);
                context
                    .declared_names
                    .insert(variant.name.name.clone(), variant.name.span);
                context.symbols.define_variant(variant.clone());
                for field in variant.fields.as_deref().unwrap_or(&[]) {
                    context.symbols.define_field(field.clone());
                }
            }
        }
    }

    Ok(TypedTopDecl::Type(declaration))
}

fn claim_declaration_name(
    name: &Identifier,
    existing: &BTreeMap<String, SourceSpan>,
    new_names: &mut BTreeMap<String, SourceSpan>,
) -> Result<(), Diagnostic> {
    if let Some(first_span) = existing
        .get(&name.name)
        .or_else(|| new_names.get(&name.name))
    {
        return Err(duplicate_declaration(name, *first_span));
    }
    new_names.insert(name.name.clone(), name.span);
    Ok(())
}

fn check_type_fields(
    fields: &[FieldDecl],
    next_field: &mut usize,
    context: &mut DeclarationContext,
) -> Result<Vec<TypedFieldDecl>, Diagnostic> {
    let mut seen = BTreeMap::new();
    let mut typed_fields = Vec::with_capacity(fields.len());
    for field in fields {
        if let Some(first_span) = seen.insert(field.name.name.clone(), field.name.span) {
            return Err(Diagnostic::error(
                ErrorCode::DuplicateField,
                format!("duplicate field `{}`", field.name.name),
                DiagnosticLabel::new(field.name.span, "this field is declared twice"),
            )
            .with_secondary(DiagnosticLabel::new(first_span, "the first field is here")));
        }
        let ty = resolve_type(&field.annotation, context.scopes, context.symbols)?;
        let id = FieldId::new(*next_field);
        *next_field += 1;
        typed_fields.push(TypedFieldDecl {
            id,
            name: field.name.clone(),
            annotation: field.annotation.clone(),
            ty,
            span: field.span,
        });
    }
    Ok(typed_fields)
}

pub fn check_program(
    program: &Program,
    symbols: &mut SymbolStorage,
    sample_rate: u32,
    limits: FunctionLimits,
    patterns: PatternLimits,
) -> Result<TypedProgram, Diagnostic> {
    symbols.clear();
    symbols.ensure_event_intrinsics(program.span);
    let mut scopes = Scopes::new();
    let mut constants = HashMap::new();
    let mut declared_names = BTreeMap::new();
    let mut functions = Vec::new();
    let mut evaluator = ExpansionEvaluator::new_with_sample_rate(limits, sample_rate, patterns);
    let source_declarations: Vec<_> = program.declarations.iter().collect();
    let declarations = check_declarations(
        &source_declarations,
        &mut DeclarationContext {
            symbols,
            scopes: &mut scopes,
            constants: &mut constants,
            functions: &mut functions,
            evaluator: &mut evaluator,
            declared_names: &mut declared_names,
            entry: true,
        },
    )?;

    let output = scopes.lookup_value("out").ok_or_else(|| {
        Diagnostic::error(
            ErrorCode::MissingOutput,
            "missing required `out` binding",
            DiagnosticLabel::new(
                program.render.span,
                "add `let out = ...;` before this render declaration",
            ),
        )
    })?;
    let output_type = symbols
        .get(output)
        .expect("the output binding must have a stored symbol")
        .ty;
    let channels = match output_type {
        Type::Sig => 1,
        Type::Stereo => 2,
        Type::Float => unreachable!("output Float receives an explicit mono lift"),
        _ => unreachable!("non-audio output is rejected before IR lowering"),
    };
    let render = check_render(&program.render, sample_rate, channels)?;

    Ok(TypedProgram {
        declarations,
        output,
        render,
        span: program.span,
    })
}

fn resolve_named_type(
    identifier: &Identifier,
    scopes: &Scopes,
    symbols: &SymbolStorage,
) -> Result<Type, Diagnostic> {
    let id = if identifier.namespace.is_none() {
        if let Some(id) = scopes.lookup_type(&identifier.name) {
            id
        } else if let Some(id) = symbols.event_intrinsic_type(&identifier.name) {
            id
        } else {
            return Err(unknown_type(identifier));
        }
    } else {
        match resolve_qualified(scopes, identifier, false)? {
            ExportedSymbol::Type(id) => id,
            ExportedSymbol::Value(_) | ExportedSymbol::Function(_) | ExportedSymbol::Variant(_) => {
                return Err(unknown_type(identifier));
            }
        }
    };

    let declaration = symbols
        .get_type(id)
        .expect("a resolved type must have a stored declaration");
    Ok(match &declaration.kind {
        TypedTypeDeclKind::Record(_) => Type::Record(id),
        TypedTypeDeclKind::Variant(_) => Type::Variant(id),
    })
}

fn unknown_type(identifier: &Identifier) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::UnknownType,
        format!("unknown type `{}`", identifier.name),
        DiagnosticLabel::new(identifier.span, "no previous declaration defines this type"),
    )
}

fn resolve_type(
    annotation: &TypeAnnotation,
    scopes: &Scopes,
    symbols: &mut SymbolStorage,
) -> Result<Type, Diagnostic> {
    match &annotation.kind {
        TypeName::Float => Ok(Type::Float),
        TypeName::Sig => Ok(Type::Sig),
        TypeName::Sig64 => Ok(Type::Sig64),
        TypeName::U64 => Ok(Type::U64),
        TypeName::Bool => Ok(Type::Bool),
        TypeName::EventId => Ok(Type::EventId),
        TypeName::Stereo => Ok(Type::Stereo),
        TypeName::Named(identifier) => {
            if identifier.namespace.is_none()
                && let Some(id) = scopes.lookup_type_parameter(&identifier.name)
            {
                return Ok(Type::Parameter(id));
            }
            resolve_named_type(identifier, scopes, symbols)
        }
        TypeName::InlineFunction { parameters, result } => {
            let parameters = parameters
                .iter()
                .map(|parameter| resolve_type(parameter, scopes, symbols))
                .collect::<Result<Vec<_>, _>>()?;
            let result = resolve_type(result, scopes, symbols)?;
            Ok(Type::InlineFunction(symbols.intern_inline_function(
                InlineFunctionType { parameters, result },
            )))
        }
        TypeName::Applied { name, arguments } => {
            if name.namespace.is_some() {
                return Err(unsupported_layout(name.span));
            }
            match name.name.as_str() {
                "Seq" | "Store" | "Events" | "Scheduler" => {
                    if arguments.len() != 2 {
                        return Err(type_arity_error(name.span, 2, arguments.len()));
                    }
                    let element = resolve_type_argument(&arguments[0], scopes, symbols)?;
                    let capacity = resolve_const_argument(&arguments[1], scopes)?;
                    let definition = ContainerType { element, capacity };
                    Ok(match name.name.as_str() {
                        "Seq" => Type::Seq(symbols.intern_sequence(definition)),
                        "Store" => Type::Store(symbols.intern_store(definition)),
                        "Scheduler" => Type::Scheduler(symbols.intern_scheduler(definition)),
                        _ => Type::Events(symbols.intern_events(definition)),
                    })
                }
                "Timed" | "Option" => {
                    if arguments.len() != 1 {
                        return Err(type_arity_error(name.span, 1, arguments.len()));
                    }
                    let payload = resolve_type_argument(&arguments[0], scopes, symbols)?;
                    if name.name == "Timed" {
                        Ok(Type::Timed(symbols.intern_timed(TimedType { payload })))
                    } else {
                        Ok(Type::Option(symbols.intern_option(OptionType { payload })))
                    }
                }
                _ => Err(unsupported_layout(name.span)),
            }
        }
    }
}

fn resolve_type_argument(
    argument: &TypeArgument,
    scopes: &Scopes,
    symbols: &mut SymbolStorage,
) -> Result<Type, Diagnostic> {
    let TypeArgumentKind::Type(annotation) = &argument.kind else {
        return Err(unsupported_layout(argument.span));
    };
    resolve_type(annotation, scopes, symbols)
}

fn resolve_const_argument(
    argument: &TypeArgument,
    scopes: &Scopes,
) -> Result<ConstArgument, Diagnostic> {
    match &argument.kind {
        TypeArgumentKind::Type(TypeAnnotation {
            kind: TypeName::Named(identifier),
            ..
        }) if identifier.namespace.is_none() => scopes
            .lookup_const_parameter(&identifier.name)
            .map(ConstArgument::Parameter)
            .ok_or_else(|| invalid_capacity(argument.span)),
        TypeArgumentKind::Value(expression) => match &expression.kind {
            ExprKind::U64(value) => Ok(ConstArgument::Value(*value)),
            ExprKind::Number(value)
                if value.is_finite()
                    && *value >= 0.0
                    && value.fract() == 0.0
                    && *value < 18_446_744_073_709_551_616.0 =>
            {
                Ok(ConstArgument::Value(*value as u64))
            }
            ExprKind::Unary { operand, .. } => match &operand.kind {
                ExprKind::Number(value) if *value == 0.0 => Ok(ConstArgument::Value(0)),
                _ => Err(invalid_capacity(argument.span)),
            },
            ExprKind::Identifier(identifier) if identifier.namespace.is_none() => scopes
                .lookup_const_parameter(&identifier.name)
                .map(ConstArgument::Parameter)
                .ok_or_else(|| invalid_capacity(argument.span)),
            _ => Err(invalid_capacity(argument.span)),
        },
        _ => Err(invalid_capacity(argument.span)),
    }
}

fn type_arity_error(span: SourceSpan, expected: usize, found: usize) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::TypeMismatch,
        "invalid generic type argument count",
        DiagnosticLabel::new(
            span,
            format!("expected {expected} arguments, found {found}"),
        ),
    )
}

fn unsupported_layout(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::UnsupportedLayout,
        "unsupported runtime value layout",
        DiagnosticLabel::new(
            span,
            "this type is not valid in the bounded runtime value layout",
        ),
    )
}

fn invalid_capacity(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::InvalidCapacity,
        "invalid static bounded capacity",
        DiagnosticLabel::new(span, "expected a nonnegative static U64 capacity"),
    )
}

fn layout_diagnostic(span: SourceSpan, error: LayoutError) -> Diagnostic {
    let (code, message) = match error {
        LayoutError::Overflow | LayoutError::InvalidAlignment => (
            ErrorCode::InvalidCapacity,
            "bounded value layout size overflow",
        ),
        LayoutError::Recursive => (
            ErrorCode::InvalidEventUsage,
            "recursive runtime value layout",
        ),
        LayoutError::Unresolved => (ErrorCode::TypeMismatch, "unresolved generic runtime layout"),
        LayoutError::Unsupported => (
            ErrorCode::UnsupportedLayout,
            "unsupported runtime value layout",
        ),
    };
    Diagnostic::error(code, message, DiagnosticLabel::new(span, message))
}

fn check_function(
    function: &FunctionDecl,
    scopes: &mut Scopes,
    symbols: &mut SymbolStorage,
    constants: &Constants,
    functions: &[TypedFunction],
    evaluator: &mut ExpansionEvaluator,
) -> Result<TypedFunction, Diagnostic> {
    let previous_store_initial_policy = evaluator.allow_unknown_store_initial;
    evaluator.allow_unknown_store_initial |= !function.generic_parameters.is_empty();
    scopes.push_scope();

    let result = (|| {
        let mut generic_parameters = Vec::with_capacity(function.generic_parameters.len());
        let mut generic_names = BTreeMap::new();
        for parameter in &function.generic_parameters {
            if let Some(first_span) =
                generic_names.insert(parameter.name.name.clone(), parameter.name.span)
            {
                return Err(duplicate_declaration(&parameter.name, first_span));
            }
            match &parameter.kind {
                GenericParameterKind::Type => {
                    let id = symbols.define_type_parameter();
                    scopes.define_type_parameter(parameter.name.name.clone(), id);
                    generic_parameters.push(TypedGenericParameter::Type {
                        id,
                        name: parameter.name.clone(),
                        span: parameter.span,
                    });
                }
                GenericParameterKind::Const(annotation) => {
                    if resolve_type(annotation, scopes, symbols)? != Type::U64 {
                        return Err(type_mismatch(annotation.span, Type::U64, Type::Float, None));
                    }
                    let id = symbols.define_const_parameter();
                    scopes.define_const_parameter(parameter.name.name.clone(), id);
                    generic_parameters.push(TypedGenericParameter::Const {
                        id,
                        name: parameter.name.clone(),
                        span: parameter.span,
                    });
                }
            }
        }
        let mut parameters = Vec::with_capacity(function.parameters.len());
        let mut parameter_types = Vec::with_capacity(function.parameters.len());

        for parameter in &function.parameters {
            if let Some(first_id) = scopes.current_value(&parameter.name.name) {
                let first = symbols
                    .get(first_id)
                    .expect("a parameter binding must have a stored symbol");

                return Err(duplicate_declaration(&parameter.name, first.span));
            }

            let ty = resolve_type(&parameter.annotation, scopes, symbols)?;
            let id = symbols.define(parameter.name.name.clone(), ty, parameter.name.span);

            scopes.define_value(parameter.name.name.clone(), id);
            parameter_types.push(ty);
            parameters.push(TypedParameter {
                id,
                name: parameter.name.clone(),
                annotation: parameter.annotation.clone(),
                span: parameter.span,
            });
        }

        let mut generic_values = HashMap::new();
        for parameter in &parameters {
            let ty = symbols
                .get(parameter.id)
                .expect("a parameter must have a stored type")
                .ty;
            let value = match ty {
                Type::Float => Some(EvalValue::unknown_float()),
                Type::Sig | Type::Sig64 | Type::U64 | Type::Bool | Type::EventId | Type::Stereo => {
                    Some(EvalValue::runtime())
                }
                Type::Record(_)
                | Type::Variant(_)
                | Type::Parameter(_)
                | Type::InlineFunction(_)
                | Type::Seq(_)
                | Type::Store(_)
                | Type::Events(_)
                | Type::Scheduler(_)
                | Type::Event(_)
                | Type::Timed(_)
                | Type::Option(_)
                | Type::Unit => None,
            };
            generic_values.insert(parameter.id, value);
        }

        let expected_result = if generic_parameters.is_empty() {
            None
        } else {
            Some(resolve_type(&function.result, scopes, symbols)?)
        };
        let body = {
            let mut context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values: &mut generic_values,
            };
            match &function.body.kind {
                ExprKind::Block { bindings, result } => check_block_contents_expecting(
                    &function.body,
                    bindings,
                    result,
                    expected_result,
                    &mut context,
                )?,
                _ if expected_result.is_some() => {
                    check_expression_expecting(&function.body, expected_result, &mut context)?
                }
                _ => check_expression(
                    &function.body,
                    context.scopes,
                    context.symbols,
                    context.constants,
                    context.functions,
                    context.evaluator,
                    context.values,
                )?,
            }
        };
        let result_type = resolve_type(&function.result, scopes, symbols)?;
        if matches!(result_type, Type::InlineFunction(_)) {
            return Err(Diagnostic::error(
                ErrorCode::InvalidEventUsage,
                "inline-only functions cannot be returned as values",
                DiagnosticLabel::new(function.result.span, "this result type cannot escape"),
            ));
        }
        let body = coerce_to_type(body, result_type, Some(function.result.span), constants)?;

        evaluator.evaluate(&body, constants, functions, &mut generic_values)?;

        let parameter_spans = parameters
            .iter()
            .map(|parameter| parameter.annotation.span)
            .collect();
        let id = symbols.define_function_with_generics(
            function.name.name.clone(),
            generic_parameters.clone(),
            parameter_types,
            parameter_spans,
            body.ty,
            function.name.span,
        );

        Ok(TypedFunction {
            id,
            name: function.name.clone(),
            generic_parameters,
            parameters,
            result: function.result.clone(),
            body,
            span: function.span,
        })
    })();

    scopes.pop_scope();
    evaluator.allow_unknown_store_initial = previous_store_initial_policy;
    result
}

struct CheckContext<'a> {
    scopes: &'a mut Scopes,
    symbols: &'a mut SymbolStorage,
    constants: &'a Constants,
    functions: &'a [TypedFunction],
    evaluator: &'a mut ExpansionEvaluator,
    values: &'a mut Values,
}

fn check_block(
    expression: &Expr,
    bindings: &[LetDecl],
    result: &Expr,
    mut context: CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    context.scopes.push_scope();
    let result = check_block_contents(expression, bindings, result, &mut context);
    context.scopes.pop_scope();
    result
}

fn evaluate_static_u64(
    value: &TypedExpr,
    constants: &Constants,
    functions: &[TypedFunction],
    evaluator: &ExpansionEvaluator,
    values: &mut Values,
) -> Result<Option<EvalValue>, Diagnostic> {
    match &value.kind {
        TypedExprKind::U64(value) => Ok(Some(EvalValue::u64(*value))),
        TypedExprKind::BuiltinCall {
            builtin: super::BuiltinId::U64,
            ..
        } => evaluate_during_check(value, constants, functions, evaluator, values),
        TypedExprKind::Identifier { id, .. } => Ok(Some(match values.get(id) {
            Some(value) => value.clone().unwrap_or(EvalValue::runtime()),
            None => constants.get(id).cloned().unwrap_or(EvalValue::runtime()),
        })),
        _ => Ok(Some(EvalValue::runtime())),
    }
}

fn check_block_bindings(
    bindings: &[LetDecl],
    context: &mut CheckContext<'_>,
) -> Result<Vec<TypedBinding>, Diagnostic> {
    let mut typed_bindings = Vec::with_capacity(bindings.len());

    for binding in bindings {
        if let Some(first_id) = context.scopes.current_value(&binding.name.name) {
            let first = context
                .symbols
                .get(first_id)
                .expect("a scoped binding must have a stored symbol");

            return Err(duplicate_declaration(&binding.name, first.span));
        }

        let expected = inference_expected(
            &binding.value,
            binding.annotation.as_ref(),
            context.scopes,
            context.symbols,
        )?;
        let value = if let Some(expected) = expected {
            check_expression_expecting(&binding.value, Some(expected), context)?
        } else {
            check_expression(
                &binding.value,
                context.scopes,
                context.symbols,
                context.constants,
                context.functions,
                context.evaluator,
                context.values,
            )?
        };
        let value = apply_local_annotation(
            binding,
            value,
            context.constants,
            context.scopes,
            context.symbols,
        )?;
        let constant = match value.ty {
            Type::Float
            | Type::Record(_)
            | Type::Variant(_)
            | Type::Seq(_)
            | Type::Timed(_)
            | Type::Option(_) => evaluate_during_check(
                &value,
                context.constants,
                context.functions,
                context.evaluator,
                context.values,
            )?,
            Type::U64 => evaluate_static_u64(
                &value,
                context.constants,
                context.functions,
                context.evaluator,
                context.values,
            )?,
            Type::Parameter(_) => None,
            _ => Some(EvalValue::runtime()),
        };
        let id = context
            .symbols
            .define(binding.name.name.clone(), value.ty, binding.name.span);

        context.values.insert(id, constant);
        context.scopes.define_value(binding.name.name.clone(), id);
        typed_bindings.push(TypedBinding {
            id,
            name: binding.name.clone(),
            annotation: binding.annotation.clone(),
            value,
            span: binding.span,
        });
    }

    Ok(typed_bindings)
}

fn check_block_contents(
    expression: &Expr,
    bindings: &[LetDecl],
    result: &Expr,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    check_block_contents_expecting(expression, bindings, result, None, context)
}

fn check_block_contents_expecting(
    expression: &Expr,
    bindings: &[LetDecl],
    result: &Expr,
    expected: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let typed_bindings = check_block_bindings(bindings, context)?;
    let typed_result = if let Some(expected) = expected {
        check_expression_expecting(result, Some(expected), context)?
    } else {
        check_expression(
            result,
            context.scopes,
            context.symbols,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        )?
    };
    let ty = typed_result.ty;

    Ok(TypedExpr {
        kind: TypedExprKind::Block {
            bindings: typed_bindings,
            result: Box::new(typed_result),
        },
        ty,
        span: expression.span,
    })
}

fn inference_expected(
    expression: &Expr,
    annotation: Option<&TypeAnnotation>,
    scopes: &Scopes,
    symbols: &mut SymbolStorage,
) -> Result<Option<Type>, Diagnostic> {
    let Some(annotation) = annotation else {
        return Ok(None);
    };
    let generic_call = match &expression.kind {
        ExprKind::Sequence(_) | ExprKind::GenericCall { .. } | ExprKind::Match { .. } => true,
        ExprKind::Identifier(identifier) if identifier.name == "None" => true,
        ExprKind::Call { callee, .. }
            if matches!(
                callee.name.as_str(),
                "Some" | "at" | "store_from_seq" | "fold_seq" | "fold_events"
            ) =>
        {
            true
        }
        ExprKind::Call { callee, .. } => {
            let function = if callee.namespace.is_some() {
                let alias = callee
                    .namespace
                    .as_deref()
                    .expect("qualified callee has a namespace");
                scopes
                    .lookup_namespace(&alias.name)
                    .and_then(|namespace| namespace.exported.get(&callee.name))
                    .and_then(|symbol| match symbol {
                        ExportedSymbol::Function(id) => Some(*id),
                        _ => None,
                    })
            } else {
                scopes.lookup_function(&callee.name)
            };
            function.is_some_and(|function| {
                !symbols
                    .get_function(function)
                    .expect("resolved function")
                    .generic_parameters
                    .is_empty()
            })
        }
        _ => false,
    };
    if !generic_call {
        return Ok(None);
    }
    resolve_type(annotation, scopes, symbols).map(Some)
}

fn apply_local_annotation(
    binding: &LetDecl,
    value: TypedExpr,
    constants: &Constants,
    scopes: &Scopes,
    symbols: &mut SymbolStorage,
) -> Result<TypedExpr, Diagnostic> {
    let Some(annotation) = &binding.annotation else {
        return Ok(value);
    };
    let expected = resolve_type(annotation, scopes, symbols)?;

    coerce_to_type(value, expected, Some(annotation.span), constants)
}

fn resolve_qualified(
    scopes: &Scopes,
    identifier: &Identifier,
    callee: bool,
) -> Result<ExportedSymbol, Diagnostic> {
    let alias = identifier
        .namespace
        .as_deref()
        .expect("qualified resolution requires a namespace");
    let code = if callee {
        ErrorCode::UnknownFunction
    } else {
        ErrorCode::UnknownName
    };
    let Some(namespace) = scopes.lookup_namespace(&alias.name) else {
        return Err(Diagnostic::error(
            code,
            format!("unknown module alias `{}`", alias.name),
            DiagnosticLabel::new(alias.span, "no previous import defines this alias"),
        ));
    };

    if let Some(exported) = namespace.exported.get(&identifier.name) {
        return Ok(*exported);
    }
    if let Some(private_span) = namespace.private.get(&identifier.name) {
        return Err(Diagnostic::error(
            ErrorCode::PrivateModuleMember,
            format!("module member `{}` is private", identifier.name),
            DiagnosticLabel::new(
                identifier.span,
                "this declaration is not exported from the imported module",
            ),
        )
        .with_secondary(DiagnosticLabel::new(
            *private_span,
            "the private declaration is here",
        )));
    }

    Err(Diagnostic::error(
        code,
        format!("unknown module member `{}`", identifier.name),
        DiagnosticLabel::new(
            identifier.span,
            format!("module alias `{}` has no such member", alias.name),
        ),
    ))
}

fn check_function_call_with_generics(
    expression: &Expr,
    callee: &Identifier,
    explicit_generics: &[TypeArgument],
    arguments: &[Expr],
    function: FunctionId,
    expected_result: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let definition = context
        .symbols
        .get_function(function)
        .expect("a resolved function must have a stored symbol")
        .clone();
    let expected = definition.parameter_types.len();
    let found = arguments.len();
    if found != expected {
        let expected_noun = if expected == 1 {
            "argument"
        } else {
            "arguments"
        };
        let found_noun = if found == 1 { "argument" } else { "arguments" };
        return Err(Diagnostic::error(
            ErrorCode::InvalidArity,
            format!("invalid argument count in call to `{}`", callee.name),
            DiagnosticLabel::new(
                callee.span,
                format!("expected {expected} {expected_noun}, found {found} {found_noun}"),
            ),
        ));
    }
    if !explicit_generics.is_empty()
        && explicit_generics.len() != definition.generic_parameters.len()
    {
        return Err(generic_inference_error(callee.span));
    }
    if definition.generic_parameters.is_empty() && !explicit_generics.is_empty() {
        return Err(generic_inference_error(callee.span));
    }

    let mut type_arguments = BTreeMap::new();
    let mut const_arguments = BTreeMap::new();
    if !explicit_generics.is_empty() {
        for (parameter, argument) in definition.generic_parameters.iter().zip(explicit_generics) {
            match parameter {
                TypedGenericParameter::Type { id, .. } => {
                    let TypeArgumentKind::Type(annotation) = &argument.kind else {
                        return Err(generic_inference_error(argument.span));
                    };
                    let ty = resolve_type(annotation, context.scopes, context.symbols)?;
                    type_arguments.insert(*id, ty);
                }
                TypedGenericParameter::Const { id, .. } => {
                    let capacity = resolve_const_argument(argument, context.scopes)?;
                    const_arguments.insert(*id, capacity);
                }
            }
        }
    }

    if !definition.generic_parameters.is_empty()
        && let Some(expected_result) = expected_result
    {
        unify_types(
            definition.result,
            expected_result,
            &mut type_arguments,
            &mut const_arguments,
            context.symbols,
        )
        .map_err(|_| generic_inference_error(expression.span))?;
    }

    let mut typed_arguments: Vec<Option<TypedExpr>> = vec![None; arguments.len()];
    let mut deferred = Vec::new();
    for (index, argument) in arguments.iter().enumerate() {
        let instantiated = instantiate_type(
            definition.parameter_types[index],
            &type_arguments,
            &const_arguments,
            context.symbols,
        );
        if matches!(argument.kind, ExprKind::InlineFunction { .. })
            && let Type::InlineFunction(id) = instantiated
        {
            let unresolved_parameter = context.symbols.inline_function(id).is_some_and(|inline| {
                inline
                    .parameters
                    .iter()
                    .any(|ty| !type_is_fully_instantiated(*ty, context.symbols))
            });
            if unresolved_parameter {
                deferred.push(index);
            }
        }
    }
    for pass in 0..2 {
        let indices: Vec<usize> = if pass == 0 {
            (0..arguments.len())
                .filter(|index| !deferred.contains(index))
                .collect()
        } else {
            deferred.clone()
        };
        for index in indices {
            let argument = &arguments[index];
            let expected_type = definition.parameter_types[index];
            let parameter_span = definition.parameter_spans[index];
            let instantiated = instantiate_type(
                expected_type,
                &type_arguments,
                &const_arguments,
                context.symbols,
            );
            let argument = if let Type::InlineFunction(id) = instantiated
                && matches!(argument.kind, ExprKind::InlineFunction { .. })
            {
                check_inline_mapper_argument(argument, id, context)?
            } else {
                check_expression_expecting(argument, Some(instantiated), context)?
            };
            let argument = if type_is_fully_instantiated(instantiated, context.symbols) {
                coerce_to_type(
                    argument,
                    instantiated,
                    Some(parameter_span),
                    context.constants,
                )?
            } else {
                argument
            };
            unify_types(
                expected_type,
                argument.ty,
                &mut type_arguments,
                &mut const_arguments,
                context.symbols,
            )
            .map_err(|_| {
                type_mismatch(
                    argument.span,
                    instantiated,
                    argument.ty,
                    Some(parameter_span),
                )
            })?;
            typed_arguments[index] = Some(argument);
        }
    }
    let typed_arguments = typed_arguments.into_iter().flatten().collect::<Vec<_>>();
    if !definition.generic_parameters.is_empty()
        && let Some(expected_result) = expected_result
    {
        unify_types(
            definition.result,
            expected_result,
            &mut type_arguments,
            &mut const_arguments,
            context.symbols,
        )
        .map_err(|_| generic_inference_error(expression.span))?;
    }

    let mut generic_arguments = Vec::with_capacity(definition.generic_parameters.len());
    for parameter in &definition.generic_parameters {
        match parameter {
            TypedGenericParameter::Type { id, .. } => {
                let ty = type_arguments
                    .get(id)
                    .copied()
                    .ok_or_else(|| generic_inference_error(callee.span))?;
                generic_arguments.push(GenericArgument::Type(ty));
            }
            TypedGenericParameter::Const { id, .. } => {
                let capacity = const_arguments
                    .get(id)
                    .copied()
                    .ok_or_else(|| generic_inference_error(callee.span))?;
                generic_arguments.push(GenericArgument::Const(capacity));
            }
        }
    }
    let result = instantiate_type(
        definition.result,
        &type_arguments,
        &const_arguments,
        context.symbols,
    );
    let kind = if generic_arguments.is_empty() {
        TypedExprKind::FunctionCall {
            function,
            callee: callee.clone(),
            arguments: typed_arguments,
        }
    } else {
        TypedExprKind::GenericFunctionCall {
            function,
            callee: callee.clone(),
            generic_arguments,
            arguments: typed_arguments,
        }
    };
    Ok(TypedExpr {
        kind,
        ty: result,
        span: expression.span,
    })
}

fn generic_inference_error(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::TypeMismatch,
        "cannot infer a complete generic argument list",
        DiagnosticLabel::new(
            span,
            "provide all type and const arguments or enough typed values",
        ),
    )
}

fn type_is_fully_instantiated(ty: Type, symbols: &SymbolStorage) -> bool {
    match ty {
        Type::Parameter(_) => false,
        Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_) => {
            let definition = symbols.container(ty).expect("interned container");
            !matches!(definition.capacity, ConstArgument::Parameter(_))
                && type_is_fully_instantiated(definition.element, symbols)
        }
        Type::Timed(id) => {
            type_is_fully_instantiated(symbols.timed(id).expect("interned Timed").payload, symbols)
        }
        Type::Event(id) => {
            type_is_fully_instantiated(symbols.event(id).expect("interned Event").payload, symbols)
        }
        Type::Option(id) => type_is_fully_instantiated(
            symbols.option(id).expect("interned Option").payload,
            symbols,
        ),
        Type::InlineFunction(id) => {
            let definition = symbols
                .inline_function(id)
                .expect("interned inline function");
            definition
                .parameters
                .iter()
                .all(|parameter| type_is_fully_instantiated(*parameter, symbols))
                && type_is_fully_instantiated(definition.result, symbols)
        }
        _ => true,
    }
}

fn instantiate_type(
    ty: Type,
    type_arguments: &BTreeMap<super::TypeParameterId, Type>,
    const_arguments: &BTreeMap<super::ConstParameterId, ConstArgument>,
    symbols: &mut SymbolStorage,
) -> Type {
    match ty {
        Type::Parameter(id) => type_arguments.get(&id).copied().unwrap_or(ty),
        Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_) => {
            let definition = symbols
                .container(ty)
                .expect("an interned container must have a definition");
            let definition = ContainerType {
                element: instantiate_type(
                    definition.element,
                    type_arguments,
                    const_arguments,
                    symbols,
                ),
                capacity: instantiate_const(definition.capacity, const_arguments),
            };
            match ty {
                Type::Seq(_) => Type::Seq(symbols.intern_sequence(definition)),
                Type::Store(_) => Type::Store(symbols.intern_store(definition)),
                Type::Events(_) => Type::Events(symbols.intern_events(definition)),
                Type::Scheduler(_) => Type::Scheduler(symbols.intern_scheduler(definition)),
                _ => unreachable!(),
            }
        }
        Type::Timed(id) => {
            let definition = symbols.timed(id).expect("an interned Timed must exist");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Timed(symbols.intern_timed(TimedType { payload }))
        }
        Type::Event(id) => {
            let definition = symbols.event(id).expect("an interned Event must exist");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Event(symbols.intern_event(EventType { payload }))
        }
        Type::Option(id) => {
            let definition = symbols.option(id).expect("an interned Option must exist");
            let payload =
                instantiate_type(definition.payload, type_arguments, const_arguments, symbols);
            Type::Option(symbols.intern_option(OptionType { payload }))
        }
        Type::InlineFunction(id) => {
            let definition = symbols
                .inline_function(id)
                .expect("an interned inline function must exist")
                .clone();
            let parameters = definition
                .parameters
                .into_iter()
                .map(|parameter| {
                    instantiate_type(parameter, type_arguments, const_arguments, symbols)
                })
                .collect();
            let result =
                instantiate_type(definition.result, type_arguments, const_arguments, symbols);
            Type::InlineFunction(
                symbols.intern_inline_function(InlineFunctionType { parameters, result }),
            )
        }
        _ => ty,
    }
}

fn instantiate_const(
    capacity: ConstArgument,
    arguments: &BTreeMap<super::ConstParameterId, ConstArgument>,
) -> ConstArgument {
    match capacity {
        ConstArgument::Parameter(id) => arguments.get(&id).copied().unwrap_or(capacity),
        ConstArgument::Value(_) => capacity,
    }
}

fn unify_types(
    expected: Type,
    actual: Type,
    type_arguments: &mut BTreeMap<super::TypeParameterId, Type>,
    const_arguments: &mut BTreeMap<super::ConstParameterId, ConstArgument>,
    symbols: &mut SymbolStorage,
) -> Result<(), ()> {
    if let Type::Parameter(id) = expected {
        if actual == expected {
            return Ok(());
        }
        if let Some(bound) = type_arguments.get(&id).copied() {
            return unify_types(bound, actual, type_arguments, const_arguments, symbols);
        }
        type_arguments.insert(id, actual);
        return Ok(());
    }
    match (expected, actual) {
        (
            Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_),
            Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_),
        ) if std::mem::discriminant(&expected) == std::mem::discriminant(&actual) => {
            let left = symbols.container(expected).ok_or(())?;
            let right = symbols.container(actual).ok_or(())?;
            unify_types(
                left.element,
                right.element,
                type_arguments,
                const_arguments,
                symbols,
            )?;
            unify_const(left.capacity, right.capacity, const_arguments)
        }
        (Type::Timed(left), Type::Timed(right)) => {
            let left = symbols.timed(left).ok_or(())?.payload;
            let right = symbols.timed(right).ok_or(())?.payload;
            unify_types(left, right, type_arguments, const_arguments, symbols)
        }
        (Type::Event(left), Type::Event(right)) => {
            let left = symbols.event(left).ok_or(())?.payload;
            let right = symbols.event(right).ok_or(())?.payload;
            unify_types(left, right, type_arguments, const_arguments, symbols)
        }
        (Type::Option(left), Type::Option(right)) => {
            let left = symbols.option(left).ok_or(())?.payload;
            let right = symbols.option(right).ok_or(())?.payload;
            unify_types(left, right, type_arguments, const_arguments, symbols)
        }
        (Type::InlineFunction(left), Type::InlineFunction(right)) => {
            let left = symbols.inline_function(left).ok_or(())?.clone();
            let right = symbols.inline_function(right).ok_or(())?.clone();
            if left.parameters.len() != right.parameters.len() {
                return Err(());
            }
            for (left, right) in left.parameters.into_iter().zip(right.parameters) {
                unify_types(left, right, type_arguments, const_arguments, symbols)?;
            }
            unify_types(
                left.result,
                right.result,
                type_arguments,
                const_arguments,
                symbols,
            )
        }
        _ if expected == actual => Ok(()),
        _ => Err(()),
    }
}

fn unify_const(
    expected: ConstArgument,
    actual: ConstArgument,
    arguments: &mut BTreeMap<super::ConstParameterId, ConstArgument>,
) -> Result<(), ()> {
    if let ConstArgument::Parameter(id) = expected {
        if let Some(bound) = arguments.get(&id).copied() {
            return if bound == actual { Ok(()) } else { Err(()) };
        }
        arguments.insert(id, actual);
        return Ok(());
    }
    if expected == actual { Ok(()) } else { Err(()) }
}

fn check_call_expression(
    expression: &Expr,
    callee: &Identifier,
    generic_arguments: &[TypeArgument],
    arguments: &[Expr],
    expected_result: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    if callee.namespace.is_none()
        && generic_arguments.is_empty()
        && let Some(binding) = context.scopes.lookup_value(&callee.name)
        && let Some(Type::InlineFunction(id)) = context.symbols.get(binding).map(|symbol| symbol.ty)
    {
        let definition = context
            .symbols
            .inline_function(id)
            .expect("interned inline function")
            .clone();
        if arguments.len() != definition.parameters.len() {
            return Err(Diagnostic::error(
                ErrorCode::InvalidArity,
                format!("invalid argument count in call to `{}`", callee.name),
                DiagnosticLabel::new(callee.span, "inline function arity does not match"),
            ));
        }
        let mut typed_arguments = Vec::with_capacity(arguments.len());
        for (argument, expected) in arguments.iter().zip(&definition.parameters) {
            let argument = check_expression_expecting(argument, Some(*expected), context)?;
            typed_arguments.push(coerce_to_type(
                argument,
                *expected,
                Some(callee.span),
                context.constants,
            )?);
        }
        return Ok(TypedExpr {
            kind: TypedExprKind::InlineFunctionCall {
                function: binding,
                callee: callee.clone(),
                arguments: typed_arguments,
            },
            ty: definition.result,
            span: expression.span,
        });
    }
    if callee.namespace.is_none() && callee.name == "Some" {
        if !generic_arguments.is_empty() || arguments.len() != 1 {
            return Err(generic_inference_error(expression.span));
        }
        let expected_payload = match expected_result {
            Some(Type::Option(id)) => {
                Some(context.symbols.option(id).expect("interned Option").payload)
            }
            Some(_) => return Err(generic_inference_error(expression.span)),
            None => None,
        };
        let payload = check_expression_expecting(&arguments[0], expected_payload, context)?;
        if let Some(expected_payload) = expected_payload {
            let payload = coerce_to_type(payload, expected_payload, None, context.constants)?;
            let ty = Type::Option(context.symbols.intern_option(OptionType {
                payload: expected_payload,
            }));
            validate_runtime_layout(
                expected_payload,
                LayoutContext::RuntimeValue,
                arguments[0].span,
                context.symbols,
            )?;
            return Ok(TypedExpr {
                kind: TypedExprKind::OptionSome(Box::new(payload)),
                ty,
                span: expression.span,
            });
        }
        let ty = Type::Option(context.symbols.intern_option(OptionType {
            payload: payload.ty,
        }));
        validate_runtime_layout(
            payload.ty,
            LayoutContext::RuntimeValue,
            arguments[0].span,
            context.symbols,
        )?;
        return Ok(TypedExpr {
            kind: TypedExprKind::OptionSome(Box::new(payload)),
            ty,
            span: expression.span,
        });
    }
    let function = if callee.namespace.is_some() {
        match resolve_qualified(context.scopes, callee, true)? {
            ExportedSymbol::Function(function) => Some(function),
            ExportedSymbol::Value(_) => {
                return Err(Diagnostic::error(
                    ErrorCode::UnknownFunction,
                    format!("`{}` is a value, not a function", callee.name),
                    DiagnosticLabel::new(callee.span, "a module value cannot be used as a callee"),
                ));
            }
            ExportedSymbol::Type(_) | ExportedSymbol::Variant(_) => {
                return Err(Diagnostic::error(
                    ErrorCode::UnknownFunction,
                    format!("`{}` is not a function", callee.name),
                    DiagnosticLabel::new(
                        callee.span,
                        "a type or variant constructor cannot be called as a function",
                    ),
                ));
            }
        }
    } else {
        context.scopes.lookup_function(&callee.name)
    };
    if let Some(function) = function {
        return check_function_call_with_generics(
            expression,
            callee,
            generic_arguments,
            arguments,
            function,
            expected_result,
            context,
        );
    }
    if callee.namespace.is_some() {
        return Err(Diagnostic::error(
            ErrorCode::UnknownFunction,
            format!("unknown function `{}`", callee.name),
            DiagnosticLabel::new(callee.span, "this callee is not a function"),
        ));
    }
    let Some(builtin) = builtin_by_name(&callee.name) else {
        return Err(Diagnostic::error(
            ErrorCode::UnknownFunction,
            format!("unknown function `{}`", callee.name),
            DiagnosticLabel::new(callee.span, "this callee is not a builtin function"),
        ));
    };
    if builtin.id == super::BuiltinId::SCHEDULER {
        return check_scheduler_constructor(
            expression,
            generic_arguments,
            arguments,
            expected_result,
            context,
        );
    }
    if !generic_arguments.is_empty() {
        return Err(generic_inference_error(callee.span));
    }
    if builtin.generic {
        return check_bounded_builtin(expression, builtin.id, arguments, expected_result, context);
    }
    if arguments.len() != builtin.signature.parameters.len() {
        let expected = builtin.signature.parameters.len();
        let found = arguments.len();
        let expected_noun = if expected == 1 {
            "argument"
        } else {
            "arguments"
        };
        let found_noun = if found == 1 { "argument" } else { "arguments" };
        return Err(Diagnostic::error(
            ErrorCode::InvalidArity,
            format!("invalid argument count in call to `{}`", callee.name),
            DiagnosticLabel::new(
                callee.span,
                format!("expected {expected} {expected_noun}, found {found} {found_noun}"),
            ),
        ));
    }
    let mut typed_arguments = Vec::with_capacity(arguments.len());
    for (argument, expected) in arguments.iter().zip(builtin.signature.parameters.iter()) {
        let argument = check_expression(
            argument,
            context.scopes,
            context.symbols,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        )?;
        typed_arguments.push(coerce_to_type(
            argument,
            *expected,
            None,
            context.constants,
        )?);
    }
    Ok(TypedExpr {
        kind: TypedExprKind::BuiltinCall {
            builtin: builtin.id,
            callee: callee.clone(),
            arguments: typed_arguments,
        },
        ty: builtin.signature.result,
        span: expression.span,
    })
}

fn check_expression_expecting(
    expression: &Expr,
    expected: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    match &expression.kind {
        ExprKind::InlineFunction { .. } if matches!(expected, Some(Type::InlineFunction(_))) => {
            let Some(Type::InlineFunction(id)) = expected else {
                unreachable!("inline function expectation was matched")
            };
            let definition = context
                .symbols
                .inline_function(id)
                .expect("interned inline function")
                .clone();
            let reducer = check_inline_reducer(
                expression,
                &definition.parameters,
                Some(definition.result),
                context,
            )?;
            Ok(TypedExpr {
                kind: TypedExprKind::InlineFunction(reducer),
                ty: Type::InlineFunction(id),
                span: expression.span,
            })
        }
        ExprKind::Identifier(identifier)
            if identifier.namespace.is_none() && identifier.name == "None" =>
        {
            let Some(Type::Option(id)) = expected else {
                return Err(generic_inference_error(expression.span));
            };
            let payload = context.symbols.option(id).expect("interned Option").payload;
            validate_runtime_layout(
                payload,
                LayoutContext::RuntimeValue,
                identifier.span,
                context.symbols,
            )?;
            Ok(TypedExpr {
                kind: TypedExprKind::OptionNone,
                ty: Type::Option(id),
                span: expression.span,
            })
        }
        ExprKind::Sequence(elements) => check_sequence(expression, elements, expected, context),
        ExprKind::Match { scrutinee, arms } => {
            let mut match_context = CheckContext {
                scopes: context.scopes,
                symbols: context.symbols,
                constants: context.constants,
                functions: context.functions,
                evaluator: context.evaluator,
                values: context.values,
            };
            check_match(expression, scrutinee, arms, expected, &mut match_context)
        }
        ExprKind::Call { callee, arguments } => {
            check_call_expression(expression, callee, &[], arguments, expected, context)
        }
        ExprKind::GenericCall {
            callee,
            generic_arguments,
            arguments,
        } => check_call_expression(
            expression,
            callee,
            generic_arguments,
            arguments,
            expected,
            context,
        ),
        _ => check_expression(
            expression,
            context.scopes,
            context.symbols,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        ),
    }
}

fn check_sequence(
    expression: &Expr,
    elements: &[Expr],
    expected: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let (expected_element, expected_capacity) = match expected {
        Some(Type::Seq(_)) => {
            let definition = context
                .symbols
                .container(expected.expect("sequence type was matched"))
                .expect("an interned sequence must have a definition");
            (Some(definition.element), Some(definition.capacity))
        }
        Some(_) => return Err(unsupported_layout(expression.span)),
        None => (None, None),
    };
    if elements.is_empty() && expected_element.is_none() {
        return Err(generic_inference_error(expression.span));
    }

    let mut typed = Vec::with_capacity(elements.len());
    if let Some(element_type) = expected_element {
        for element in elements {
            let value = check_expression_expecting(element, Some(element_type), context)?;
            if matches!(element_type, Type::Parameter(_)) {
                typed.push(value);
            } else {
                typed.push(coerce_to_type(
                    value,
                    element_type,
                    None,
                    context.constants,
                )?);
            }
        }
        if matches!(element_type, Type::Parameter(_)) && !typed.is_empty() {
            let common = common_sequence_type(&typed, context.symbols)
                .ok_or_else(|| generic_inference_error(expression.span))?;
            for value in &mut typed {
                *value = coerce_to_type(value.clone(), common, None, context.constants)?;
            }
        }
    } else {
        for element in elements {
            typed.push(check_expression_expecting(element, None, context)?);
        }
        let element_type = common_sequence_type(&typed, context.symbols)
            .ok_or_else(|| type_mismatch(expression.span, typed[0].ty, typed[0].ty, None))?;
        for value in &mut typed {
            let replacement = coerce_to_type(value.clone(), element_type, None, context.constants)?;
            *value = replacement;
        }
    }
    let element_type = typed
        .first()
        .map(|value| value.ty)
        .or(expected_element)
        .expect("a nonempty sequence or an explicit element type is required");
    let capacity = elements.len() as u64;
    if let Some(ConstArgument::Value(expected_capacity)) = expected_capacity
        && expected_capacity != capacity
    {
        return Err(invalid_capacity(expression.span));
    }
    let ty = Type::Seq(context.symbols.intern_sequence(ContainerType {
        element: element_type,
        capacity: ConstArgument::Value(capacity),
    }));
    validate_runtime_layout(
        element_type,
        LayoutContext::SequenceElement,
        expression.span,
        context.symbols,
    )?;
    Ok(TypedExpr {
        kind: TypedExprKind::Sequence(typed),
        ty,
        span: expression.span,
    })
}

fn common_sequence_type(values: &[TypedExpr], symbols: &SymbolStorage) -> Option<Type> {
    let first = values.first()?.ty;
    if values.iter().all(|value| value.ty == Type::Float) {
        return Some(Type::Float);
    }
    if values
        .iter()
        .all(|value| matches!(value.ty, Type::Float | Type::Sig))
    {
        return Some(Type::Sig);
    }
    if values
        .iter()
        .all(|value| matches!(value.ty, Type::Float | Type::Sig64))
    {
        return Some(Type::Sig64);
    }
    values
        .iter()
        .all(|value| same_type(first, value.ty, symbols))
        .then_some(first)
}

fn same_type(left: Type, right: Type, symbols: &SymbolStorage) -> bool {
    if left == right {
        return true;
    }
    match (left, right) {
        (
            Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_),
            Type::Seq(_) | Type::Store(_) | Type::Events(_) | Type::Scheduler(_),
        ) if std::mem::discriminant(&left) == std::mem::discriminant(&right) => {
            let left = symbols.container(left).expect("interned container");
            let right = symbols.container(right).expect("interned container");
            left.capacity == right.capacity && same_type(left.element, right.element, symbols)
        }
        (Type::Timed(left), Type::Timed(right)) => same_type(
            symbols.timed(left).expect("interned Timed").payload,
            symbols.timed(right).expect("interned Timed").payload,
            symbols,
        ),
        (Type::Option(left), Type::Option(right)) => same_type(
            symbols.option(left).expect("interned Option").payload,
            symbols.option(right).expect("interned Option").payload,
            symbols,
        ),
        _ => false,
    }
}

fn validate_runtime_layout(
    ty: Type,
    context: LayoutContext,
    span: SourceSpan,
    symbols: &SymbolStorage,
) -> Result<(), Diagnostic> {
    match layout_of(ty, context, symbols) {
        Ok(_) | Err(LayoutError::Unresolved) => Ok(()),
        Err(error) => Err(layout_diagnostic(span, error)),
    }
}

fn check_scheduler_argument(
    expression: &Expr,
    call_span: SourceSpan,
    context: &mut CheckContext<'_>,
) -> Result<(TypedExpr, ContainerType), Diagnostic> {
    let scheduler = check_expression_expecting(expression, None, context)?;
    let Type::Scheduler(_) = scheduler.ty else {
        return Err(Diagnostic::error(
            ErrorCode::EventDirectionMismatch,
            "scheduler operation requires a Scheduler",
            DiagnosticLabel::new(call_span, "expected Scheduler<T, N>"),
        ));
    };
    let definition = context
        .symbols
        .container(scheduler.ty)
        .expect("interned Scheduler");
    Ok((scheduler, definition))
}

fn check_scheduler_constructor(
    expression: &Expr,
    generic_arguments: &[TypeArgument],
    arguments: &[Expr],
    expected_result: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    if !arguments.is_empty() {
        return Err(Diagnostic::error(
            ErrorCode::InvalidArity,
            "scheduler constructor does not take value arguments",
            DiagnosticLabel::new(expression.span, "expected scheduler<T, N>()"),
        ));
    }
    if generic_arguments.len() != 2 {
        return Err(generic_inference_error(expression.span));
    }
    let element = resolve_type_argument(&generic_arguments[0], context.scopes, context.symbols)?;
    let capacity = resolve_const_argument(&generic_arguments[1], context.scopes)?;
    let definition = ContainerType { element, capacity };
    let ty = Type::Scheduler(context.symbols.intern_scheduler(definition));
    if let Some(expected) = expected_result
        && expected != ty
    {
        return Err(type_mismatch(expression.span, expected, ty, None));
    }
    validate_runtime_layout(
        element,
        LayoutContext::EventPayload,
        generic_arguments[0].span,
        context.symbols,
    )?;
    if let ConstArgument::Value(capacity) = capacity {
        let payload = layout_of(element, LayoutContext::EventPayload, context.symbols)
            .map_err(|error| layout_diagnostic(generic_arguments[0].span, error))?;
        let live = super::scheduler_live_bytes(payload, capacity)
            .map_err(|error| layout_diagnostic(generic_arguments[1].span, error))?;
        live.checked_mul(2)
            .ok_or_else(|| layout_diagnostic(generic_arguments[1].span, LayoutError::Overflow))?;
    }
    Ok(TypedExpr {
        kind: TypedExprKind::Scheduler,
        ty,
        span: expression.span,
    })
}

fn check_bounded_builtin(
    expression: &Expr,
    builtin: super::BuiltinId,
    arguments: &[Expr],
    expected_result: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let expected_arity = match builtin {
        super::BuiltinId::STORE_FROM_SEQ | super::BuiltinId::CLEAR | super::BuiltinId::EVENTS => 1,
        super::BuiltinId::SEQ_GET
        | super::BuiltinId::STORE_GET
        | super::BuiltinId::AT
        | super::BuiltinId::EACH_SEQ
        | super::BuiltinId::EACH_EVENTS
        | super::BuiltinId::EMIT
        | super::BuiltinId::CANCEL
        | super::BuiltinId::FIND => 2,
        super::BuiltinId::STORE_SET
        | super::BuiltinId::SELECT_VALUE
        | super::BuiltinId::FOLD_SEQ
        | super::BuiltinId::FOLD_EVENTS
        | super::BuiltinId::SCHEDULE
        | super::BuiltinId::RESCHEDULE => 3,
        super::BuiltinId::SCHEDULER => 0,
        _ => unreachable!("only bounded builtins use generic builtin checking"),
    };
    if arguments.len() != expected_arity {
        return Err(Diagnostic::error(
            ErrorCode::InvalidArity,
            "invalid bounded builtin argument count",
            DiagnosticLabel::new(
                expression.span,
                format!(
                    "expected {expected_arity} arguments, found {}",
                    arguments.len()
                ),
            ),
        ));
    }
    let callee = match &expression.kind {
        ExprKind::Call { callee, .. } | ExprKind::GenericCall { callee, .. } => callee.clone(),
        _ => unreachable!("bounded builtin checking requires a call expression"),
    };
    let (ty, kind) = match builtin {
        super::BuiltinId::SELECT_VALUE => {
            let condition = check_expression_expecting(&arguments[0], Some(Type::Bool), context)?;
            let condition = coerce_to_type(condition, Type::Bool, None, context.constants)?;
            let when_true = check_expression_expecting(&arguments[1], expected_result, context)?;
            let ty = expected_result.unwrap_or(when_true.ty);
            let when_true = coerce_to_type(when_true, ty, None, context.constants)?;
            let when_false = check_expression_expecting(&arguments[2], Some(ty), context)?;
            let when_false = coerce_to_type(when_false, ty, None, context.constants)?;
            validate_runtime_layout(
                ty,
                LayoutContext::RuntimeValue,
                expression.span,
                context.symbols,
            )?;
            (
                ty,
                TypedExprKind::BuiltinCall {
                    builtin,
                    callee,
                    arguments: vec![condition, when_true, when_false],
                },
            )
        }
        super::BuiltinId::FOLD_SEQ
        | super::BuiltinId::FOLD_EVENTS
        | super::BuiltinId::EACH_SEQ
        | super::BuiltinId::EACH_EVENTS => {
            return check_inline_loop(expression, builtin, arguments, expected_result, context);
        }
        super::BuiltinId::SEQ_GET | super::BuiltinId::STORE_GET => {
            let collection = check_expression_expecting(&arguments[0], None, context)?;
            let element = match collection.ty {
                Type::Seq(_) if builtin == super::BuiltinId::SEQ_GET => {
                    context
                        .symbols
                        .container(collection.ty)
                        .expect("interned Seq")
                        .element
                }
                Type::Store(_) if builtin == super::BuiltinId::STORE_GET => {
                    context
                        .symbols
                        .container(collection.ty)
                        .expect("interned Store")
                        .element
                }
                _ => {
                    return Err(Diagnostic::error(
                        ErrorCode::EventDirectionMismatch,
                        "bounded get received the wrong collection type",
                        DiagnosticLabel::new(
                            arguments[0].span,
                            "expected the matching Seq or Store",
                        ),
                    ));
                }
            };
            let index = check_expression_expecting(&arguments[1], Some(Type::U64), context)?;
            let index = coerce_to_type(index, Type::U64, None, context.constants)?;
            validate_runtime_layout(
                element,
                LayoutContext::SequenceElement,
                arguments[0].span,
                context.symbols,
            )?;
            (
                element,
                TypedExprKind::BuiltinCall {
                    builtin,
                    callee,
                    arguments: vec![collection, index],
                },
            )
        }
        super::BuiltinId::STORE_FROM_SEQ => {
            let expected_initial = match expected_result {
                Some(Type::Store(id)) => {
                    let definition = context
                        .symbols
                        .container(Type::Store(id))
                        .expect("interned Store");
                    Some(Type::Seq(context.symbols.intern_sequence(definition)))
                }
                Some(_) => return Err(generic_inference_error(expression.span)),
                None => None,
            };
            let initial = check_expression_expecting(&arguments[0], expected_initial, context)?;
            let Type::Seq(_) = initial.ty else {
                return Err(Diagnostic::error(
                    ErrorCode::TypeMismatch,
                    "store initial value must be a Seq",
                    DiagnosticLabel::new(arguments[0].span, "expected Seq<T, N>"),
                ));
            };
            let definition = context.symbols.container(initial.ty).expect("interned Seq");
            validate_runtime_layout(
                definition.element,
                LayoutContext::SequenceElement,
                arguments[0].span,
                context.symbols,
            )?;
            let ty = Type::Store(context.symbols.intern_store(definition));
            (
                ty,
                TypedExprKind::BuiltinCall {
                    builtin,
                    callee,
                    arguments: vec![initial],
                },
            )
        }
        super::BuiltinId::STORE_SET => {
            let store = check_expression_expecting(&arguments[0], None, context)?;
            let Type::Store(_) = store.ty else {
                return Err(Diagnostic::error(
                    ErrorCode::EventDirectionMismatch,
                    "store_set requires a Store",
                    DiagnosticLabel::new(arguments[0].span, "expected Store<T, N>"),
                ));
            };
            let element = context
                .symbols
                .container(store.ty)
                .expect("interned Store")
                .element;
            let index = check_expression_expecting(&arguments[1], Some(Type::U64), context)?;
            let index = coerce_to_type(index, Type::U64, None, context.constants)?;
            let value = check_expression_expecting(&arguments[2], Some(element), context)?;
            let value = coerce_to_type(value, element, None, context.constants)?;
            (
                element,
                TypedExprKind::BuiltinCall {
                    builtin,
                    callee,
                    arguments: vec![store, index, value],
                },
            )
        }
        super::BuiltinId::EMIT => {
            let output = check_expression_expecting(&arguments[0], None, context)?;
            let Type::Events(_) = output.ty else {
                return Err(Diagnostic::error(
                    ErrorCode::EventDirectionMismatch,
                    "emit requires an output or internal event stream",
                    DiagnosticLabel::new(arguments[0].span, "expected Events<T, N>"),
                ));
            };
            if let TypedExprKind::Identifier { id, .. } = &output.kind
                && context.symbols.event_stream_direction(*id) == Some(EventDirection::Input)
            {
                return Err(Diagnostic::error(
                    ErrorCode::EventDirectionMismatch,
                    "cannot emit into an external input stream",
                    DiagnosticLabel::new(expression.span, "input streams are read-only"),
                ));
            }
            let payload_type = context
                .symbols
                .container(output.ty)
                .expect("interned Events")
                .element;
            let payload = check_expression_expecting(&arguments[1], Some(payload_type), context)?;
            let payload = coerce_to_type(payload, payload_type, None, context.constants)?;
            validate_runtime_layout(
                payload.ty,
                LayoutContext::EventPayload,
                arguments[1].span,
                context.symbols,
            )?;
            let intrinsics = context.symbols.ensure_event_intrinsics(expression.span);
            (
                Type::Record(intrinsics.schedule_result),
                TypedExprKind::Emit {
                    output: Box::new(output),
                    payload: Box::new(payload),
                },
            )
        }
        super::BuiltinId::SCHEDULE => {
            let (scheduler, definition) =
                check_scheduler_argument(&arguments[0], expression.span, context)?;
            let at = check_expression_expecting(&arguments[1], Some(Type::U64), context)?;
            let at = coerce_to_type(at, Type::U64, None, context.constants)?;
            let payload =
                check_expression_expecting(&arguments[2], Some(definition.element), context)?;
            let payload = coerce_to_type(payload, definition.element, None, context.constants)?;
            validate_runtime_layout(
                payload.ty,
                LayoutContext::EventPayload,
                arguments[2].span,
                context.symbols,
            )?;
            let intrinsics = context.symbols.ensure_event_intrinsics(expression.span);
            (
                Type::Record(intrinsics.schedule_result),
                TypedExprKind::Schedule {
                    scheduler: Box::new(scheduler),
                    at: Box::new(at),
                    payload: Box::new(payload),
                },
            )
        }
        super::BuiltinId::CANCEL => {
            let (scheduler, _) = check_scheduler_argument(&arguments[0], expression.span, context)?;
            let id = check_expression_expecting(&arguments[1], Some(Type::EventId), context)?;
            let id = coerce_to_type(id, Type::EventId, None, context.constants)?;
            (
                Type::Bool,
                TypedExprKind::Cancel {
                    scheduler: Box::new(scheduler),
                    id: Box::new(id),
                },
            )
        }
        super::BuiltinId::RESCHEDULE => {
            let (scheduler, _) = check_scheduler_argument(&arguments[0], expression.span, context)?;
            let id = check_expression_expecting(&arguments[1], Some(Type::EventId), context)?;
            let id = coerce_to_type(id, Type::EventId, None, context.constants)?;
            let new_at = check_expression_expecting(&arguments[2], Some(Type::U64), context)?;
            let new_at = coerce_to_type(new_at, Type::U64, None, context.constants)?;
            let intrinsics = context.symbols.ensure_event_intrinsics(expression.span);
            (
                Type::Record(intrinsics.mutation_result),
                TypedExprKind::Reschedule {
                    scheduler: Box::new(scheduler),
                    id: Box::new(id),
                    new_at: Box::new(new_at),
                },
            )
        }
        super::BuiltinId::FIND => {
            let (scheduler, definition) =
                check_scheduler_argument(&arguments[0], expression.span, context)?;
            let id = check_expression_expecting(&arguments[1], Some(Type::EventId), context)?;
            let id = coerce_to_type(id, Type::EventId, None, context.constants)?;
            let event = Type::Event(context.symbols.intern_event(EventType {
                payload: definition.element,
            }));
            validate_runtime_layout(
                event,
                LayoutContext::RuntimeValue,
                expression.span,
                context.symbols,
            )?;
            let ty = Type::Option(context.symbols.intern_option(OptionType { payload: event }));
            (
                ty,
                TypedExprKind::Find {
                    scheduler: Box::new(scheduler),
                    id: Box::new(id),
                },
            )
        }
        super::BuiltinId::CLEAR => {
            let (scheduler, _) = check_scheduler_argument(&arguments[0], expression.span, context)?;
            (
                Type::U64,
                TypedExprKind::Clear {
                    scheduler: Box::new(scheduler),
                },
            )
        }
        super::BuiltinId::EVENTS => {
            let (scheduler, definition) =
                check_scheduler_argument(&arguments[0], expression.span, context)?;
            (
                Type::Events(context.symbols.intern_events(definition)),
                TypedExprKind::SchedulerEvents {
                    scheduler: Box::new(scheduler),
                },
            )
        }
        super::BuiltinId::SCHEDULER => unreachable!("scheduler constructor is checked separately"),
        super::BuiltinId::AT => {
            let expected_payload = match expected_result {
                Some(Type::Timed(id)) => {
                    Some(context.symbols.timed(id).expect("interned Timed").payload)
                }
                Some(_) => return Err(generic_inference_error(expression.span)),
                None => None,
            };
            let at = check_at_frame(&arguments[0], context)?;
            let payload = check_expression_expecting(&arguments[1], expected_payload, context)?;
            let payload = if let Some(expected) = expected_payload {
                coerce_to_type(payload, expected, None, context.constants)?
            } else {
                payload
            };
            validate_runtime_layout(
                payload.ty,
                LayoutContext::EventPayload,
                arguments[1].span,
                context.symbols,
            )?;
            let ty = Type::Timed(context.symbols.intern_timed(TimedType {
                payload: payload.ty,
            }));
            (
                ty,
                TypedExprKind::At {
                    at: Box::new(at),
                    payload: Box::new(payload),
                },
            )
        }
        _ => unreachable!(),
    };
    Ok(TypedExpr {
        kind,
        ty,
        span: expression.span,
    })
}

fn check_inline_loop(
    expression: &Expr,
    builtin: super::BuiltinId,
    arguments: &[Expr],
    expected_result: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let fold = matches!(
        builtin,
        super::BuiltinId::FOLD_SEQ | super::BuiltinId::FOLD_EVENTS
    );
    let events = matches!(
        builtin,
        super::BuiltinId::FOLD_EVENTS | super::BuiltinId::EACH_EVENTS
    );
    let collection = check_expression_expecting(&arguments[0], None, context)?;
    let element = match (events, collection.ty) {
        (false, Type::Seq(_)) => {
            context
                .symbols
                .container(collection.ty)
                .expect("interned Seq")
                .element
        }
        (true, Type::Events(_)) => {
            let payload = context
                .symbols
                .container(collection.ty)
                .expect("interned Events")
                .element;
            Type::Event(context.symbols.intern_event(EventType { payload }))
        }
        _ => {
            return Err(Diagnostic::error(
                ErrorCode::EventDirectionMismatch,
                "bounded iteration received the wrong collection type",
                DiagnosticLabel::new(
                    arguments[0].span,
                    if events {
                        "expected Events<T, N>"
                    } else {
                        "expected Seq<T, N>"
                    },
                ),
            ));
        }
    };

    let initial = if fold {
        let initial = check_expression_expecting(&arguments[1], expected_result, context)?;
        let initial = if let Some(expected) = expected_result {
            coerce_to_type(initial, expected, None, context.constants)?
        } else {
            initial
        };
        validate_runtime_layout(
            initial.ty,
            LayoutContext::RuntimeValue,
            arguments[1].span,
            context.symbols,
        )?;
        Some(initial)
    } else {
        None
    };
    let parameter_types = if let Some(initial) = &initial {
        vec![initial.ty, element]
    } else {
        vec![element]
    };
    let body_index = usize::from(fold) + 1;
    let expected_body = initial.as_ref().map(|initial| initial.ty);
    let reducer = check_inline_reducer(
        &arguments[body_index],
        &parameter_types,
        expected_body,
        context,
    )?;
    if fold && !ReadOnlyCheck::new(context.functions).check(&reducer.body) {
        return Err(Diagnostic::error(
            ErrorCode::InvalidEventUsage,
            "read-only fold body contains a mutation or stateful DSP",
            DiagnosticLabel::new(
                expression.span,
                "fold reducers may contain only read-only operations and checked validation",
            ),
        ));
    }

    let ty = initial.as_ref().map_or(Type::Unit, |initial| initial.ty);
    let kind = match builtin {
        super::BuiltinId::FOLD_SEQ => TypedExprKind::FoldSeq {
            sequence: Box::new(collection),
            initial: Box::new(initial.expect("fold initial was checked")),
            reducer,
        },
        super::BuiltinId::FOLD_EVENTS => TypedExprKind::FoldEvents {
            events: Box::new(collection),
            initial: Box::new(initial.expect("fold initial was checked")),
            reducer,
        },
        super::BuiltinId::EACH_SEQ => TypedExprKind::EachSeq {
            sequence: Box::new(collection),
            body: reducer,
        },
        super::BuiltinId::EACH_EVENTS => TypedExprKind::EachEvents {
            events: Box::new(collection),
            body: reducer,
        },
        _ => unreachable!("inline loop builtin was matched"),
    };
    Ok(TypedExpr {
        kind,
        ty,
        span: expression.span,
    })
}

fn check_inline_reducer(
    expression: &Expr,
    parameter_types: &[Type],
    expected_body: Option<Type>,
    context: &mut CheckContext<'_>,
) -> Result<TypedInlineReducer, Diagnostic> {
    let ExprKind::InlineFunction { parameters, body } = &expression.kind else {
        return Err(Diagnostic::error(
            ErrorCode::InvalidEventUsage,
            "bounded iteration requires an inline reducer",
            DiagnosticLabel::new(expression.span, "expected `(parameters) => expression`"),
        ));
    };
    if parameters.len() != parameter_types.len() {
        return Err(Diagnostic::error(
            ErrorCode::InvalidEventUsage,
            "inline reducer has the wrong parameter count",
            DiagnosticLabel::new(
                expression.span,
                format!("expected {} parameters", parameter_types.len()),
            ),
        ));
    }

    context.scopes.push_scope();
    let mut saved = Vec::new();
    let checked = (|| {
        let mut typed_parameters = Vec::with_capacity(parameters.len());
        for (parameter, ty) in parameters.iter().zip(parameter_types) {
            if let Some(first) = context.scopes.current_value(&parameter.name) {
                let first = context
                    .symbols
                    .get(first)
                    .expect("inline parameter must have a symbol");
                return Err(duplicate_declaration(parameter, first.span));
            }
            let id = context
                .symbols
                .define(parameter.name.clone(), *ty, parameter.span);
            context.scopes.define_value(parameter.name.clone(), id);
            saved.push((id, context.values.insert(id, None)));
            typed_parameters.push(TypedInlineParameter {
                id,
                name: parameter.clone(),
                ty: *ty,
                span: parameter.span,
            });
        }
        let body = check_expression_expecting(body, expected_body, context)?;
        let body = if let Some(expected) = expected_body {
            coerce_to_type(body, expected, None, context.constants)?
        } else {
            body
        };
        Ok(TypedInlineReducer {
            parameters: typed_parameters,
            body: Box::new(body),
            span: expression.span,
        })
    })();
    context.scopes.pop_scope();
    for (id, previous) in saved.into_iter().rev() {
        if let Some(previous) = previous {
            context.values.insert(id, previous);
        } else {
            context.values.remove(&id);
        }
    }
    checked
}

struct ReadOnlyCheck<'a> {
    functions: &'a [TypedFunction],
    lambdas: BTreeMap<BindingId, TypedInlineReducer>,
    visiting_functions: BTreeSet<FunctionId>,
    visiting_lambdas: BTreeSet<BindingId>,
}

impl<'a> ReadOnlyCheck<'a> {
    fn new(functions: &'a [TypedFunction]) -> Self {
        Self {
            functions,
            lambdas: BTreeMap::new(),
            visiting_functions: BTreeSet::new(),
            visiting_lambdas: BTreeSet::new(),
        }
    }

    fn check(&mut self, expression: &TypedExpr) -> bool {
        match &expression.kind {
            TypedExprKind::BuiltinCall {
                builtin, arguments, ..
            } => {
                if matches!(
                    *builtin,
                    super::BuiltinId::PHASE
                        | super::BuiltinId::PHASE_WITH_RESET
                        | super::BuiltinId::DELAY
                        | super::BuiltinId::STORE_FROM_SEQ
                        | super::BuiltinId::STORE_SET
                ) {
                    return false;
                }
                self.check_slice(arguments)
            }
            TypedExprKind::FunctionCall {
                function,
                arguments,
                ..
            }
            | TypedExprKind::GenericFunctionCall {
                function,
                arguments,
                ..
            } => {
                if !self.check_slice(arguments) || !self.visiting_functions.insert(*function) {
                    return false;
                }
                let functions = self.functions;
                let Some(function_def) = functions.get(function.index()) else {
                    self.visiting_functions.remove(function);
                    return false;
                };
                for (parameter, argument) in function_def.parameters.iter().zip(arguments) {
                    if let TypedExprKind::InlineFunction(reducer) = &argument.kind {
                        self.lambdas.insert(parameter.id, reducer.clone());
                    }
                }
                let read_only = self.check(&function_def.body);
                for (parameter, argument) in function_def.parameters.iter().zip(arguments) {
                    if matches!(argument.kind, TypedExprKind::InlineFunction(_)) {
                        self.lambdas.remove(&parameter.id);
                    }
                }
                self.visiting_functions.remove(function);
                read_only
            }
            TypedExprKind::InlineFunction(reducer) => self.check(&reducer.body),
            TypedExprKind::InlineFunctionCall {
                function,
                arguments,
                ..
            } => {
                if !self.check_slice(arguments) || !self.visiting_lambdas.insert(*function) {
                    return false;
                }
                let lambda = self.lambdas.get(function).cloned();
                let read_only = match lambda {
                    Some(lambda) => self.check(&lambda.body),
                    None => false,
                };
                self.visiting_lambdas.remove(function);
                read_only
            }
            TypedExprKind::FoldSeq {
                sequence,
                initial,
                reducer,
            }
            | TypedExprKind::FoldEvents {
                events: sequence,
                initial,
                reducer,
            } => self.check(sequence) && self.check(initial) && self.check(&reducer.body),
            TypedExprKind::EachSeq { .. }
            | TypedExprKind::EachEvents { .. }
            | TypedExprKind::Emit { .. }
            | TypedExprKind::Scheduler
            | TypedExprKind::Schedule { .. }
            | TypedExprKind::Cancel { .. }
            | TypedExprKind::Reschedule { .. }
            | TypedExprKind::Clear { .. }
            | TypedExprKind::Feedback { .. }
            | TypedExprKind::RecordFeedback { .. }
            | TypedExprKind::Step { .. } => false,
            TypedExprKind::Sequence(values) => self.check_slice(values),
            TypedExprKind::At { at, payload } => self.check(at) && self.check(payload),
            TypedExprKind::Find { scheduler, id } => self.check(scheduler) && self.check(id),
            TypedExprKind::SchedulerEvents { scheduler } => self.check(scheduler),
            TypedExprKind::OptionSome(value)
            | TypedExprKind::Group(value)
            | TypedExprKind::LiftFloatToSig(value)
            | TypedExprKind::LiftFloatToSig64(value) => self.check(value),
            TypedExprKind::OptionNone
            | TypedExprKind::Number(_)
            | TypedExprKind::Bool(_)
            | TypedExprKind::U64(_)
            | TypedExprKind::Identifier { .. } => true,
            TypedExprKind::Unary { operand, .. } => self.check(operand),
            TypedExprKind::Binary { left, right, .. } => self.check(left) && self.check(right),
            TypedExprKind::Block { bindings, result } => {
                bindings.iter().all(|binding| self.check(&binding.value)) && self.check(result)
            }
            TypedExprKind::Record { fields, .. } | TypedExprKind::Variant { fields, .. } => {
                fields.iter().all(|field| self.check(&field.value))
            }
            TypedExprKind::FieldAccess { target, .. }
            | TypedExprKind::TimedFieldAccess { target, .. }
            | TypedExprKind::EventFieldAccess { target, .. } => self.check(target),
            TypedExprKind::Match { scrutinee, arms } => {
                self.check(scrutinee) && arms.iter().all(|arm| self.check(&arm.body))
            }
        }
    }

    fn check_slice(&mut self, expressions: &[TypedExpr]) -> bool {
        expressions.iter().all(|expression| self.check(expression))
    }
}

fn check_inline_mapper_argument(
    expression: &Expr,
    inline_id: InlineFunctionTypeId,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let definition = context
        .symbols
        .inline_function(inline_id)
        .expect("interned inline function")
        .clone();
    let expected_body = if type_is_fully_instantiated(definition.result, context.symbols) {
        Some(definition.result)
    } else {
        None
    };
    let reducer = check_inline_reducer(expression, &definition.parameters, expected_body, context)?;
    let ty = context.symbols.intern_inline_function(InlineFunctionType {
        parameters: reducer
            .parameters
            .iter()
            .map(|parameter| parameter.ty)
            .collect(),
        result: reducer.body.ty,
    });
    Ok(TypedExpr {
        kind: TypedExprKind::InlineFunction(reducer),
        ty: Type::InlineFunction(ty),
        span: expression.span,
    })
}

fn check_at_frame(
    expression: &Expr,
    context: &mut CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let (literal, negative) = match &expression.kind {
        ExprKind::Duration(literal) => (Some(literal), false),
        ExprKind::Unary { operand, .. } => match &operand.kind {
            ExprKind::Duration(literal) => (Some(literal), true),
            _ => (None, false),
        },
        _ => (None, false),
    };
    if let Some(literal) = literal {
        let unit = match literal.unit {
            DurationUnit::Milliseconds => 0.001,
            DurationUnit::Seconds => 1.0,
        };
        let seconds = literal.value * unit * if negative { -1.0 } else { 1.0 };
        let scaled = seconds * f64::from(context.evaluator.sample_rate);
        let rounded = scaled.round();
        if !seconds.is_finite()
            || seconds < 0.0
            || !rounded.is_finite()
            || rounded < 0.0
            || rounded > super::MAX_EXACT_FRAME as f64
        {
            return Err(Diagnostic::error(
                ErrorCode::InvalidDuration,
                "invalid event time duration",
                DiagnosticLabel::new(
                    literal.span,
                    "expected a finite nonnegative duration within the exact frame domain",
                ),
            ));
        }
        return Ok(TypedExpr {
            kind: TypedExprKind::U64(if rounded == 0.0 { 0 } else { rounded as u64 }),
            ty: Type::U64,
            span: literal.span,
        });
    }
    let value = check_expression_expecting(expression, Some(Type::U64), context)?;
    coerce_to_type(value, Type::U64, None, context.constants)
}

fn check_expression(
    expression: &Expr,
    scopes: &mut Scopes,
    symbols: &mut SymbolStorage,
    constants: &Constants,
    functions: &[TypedFunction],
    evaluator: &mut ExpansionEvaluator,
    values: &mut Values,
) -> Result<TypedExpr, Diagnostic> {
    match &expression.kind {
        ExprKind::Number(value) => {
            let expression = TypedExpr {
                kind: TypedExprKind::Number(*value),
                ty: Type::Float,
                span: expression.span,
            };
            if !value.is_finite() {
                return Err(invalid_float(expression.span));
            }
            Ok(expression)
        }
        ExprKind::Bool(value) => Ok(TypedExpr {
            kind: TypedExprKind::Bool(*value),
            ty: Type::Bool,
            span: expression.span,
        }),
        ExprKind::U64(value) => Ok(TypedExpr {
            kind: TypedExprKind::U64(*value),
            ty: Type::U64,
            span: expression.span,
        }),
        ExprKind::Identifier(identifier) => {
            let id = if identifier.namespace.is_some() {
                let alias = identifier
                    .namespace
                    .as_deref()
                    .expect("a qualified identifier has a namespace");
                if scopes.lookup_namespace(&alias.name).is_none()
                    && scopes.lookup_value(&alias.name).is_some()
                {
                    let mut context = CheckContext {
                        scopes,
                        symbols,
                        constants,
                        functions,
                        evaluator,
                        values,
                    };
                    return check_field_access(expression, identifier, &mut context);
                }
                match resolve_qualified(scopes, identifier, false)? {
                    ExportedSymbol::Value(id) => id,
                    ExportedSymbol::Variant(_) => {
                        let mut context = CheckContext {
                            scopes,
                            symbols,
                            constants,
                            functions,
                            evaluator,
                            values,
                        };
                        return check_constructor(expression, identifier, None, &mut context);
                    }
                    ExportedSymbol::Function(_) => {
                        return Err(Diagnostic::error(
                            ErrorCode::UnknownName,
                            format!("`{}` is a function, not a value", identifier.name),
                            DiagnosticLabel::new(
                                identifier.span,
                                "a function cannot be used as a value",
                            ),
                        ));
                    }
                    ExportedSymbol::Type(_) => {
                        return Err(Diagnostic::error(
                            ErrorCode::UnknownName,
                            format!("`{}` is a type, not a value", identifier.name),
                            DiagnosticLabel::new(
                                identifier.span,
                                "a type cannot be used as a value",
                            ),
                        ));
                    }
                }
            } else {
                if let Some(id) = scopes.lookup_value(&identifier.name) {
                    id
                } else {
                    if identifier.name == "None" {
                        return Err(generic_inference_error(identifier.span));
                    }
                    if scopes.lookup_variant(&identifier.name).is_some() {
                        let mut context = CheckContext {
                            scopes,
                            symbols,
                            constants,
                            functions,
                            evaluator,
                            values,
                        };
                        return check_constructor(expression, identifier, None, &mut context);
                    }
                    return Err(Diagnostic::error(
                        ErrorCode::UnknownName,
                        format!("unknown name `{}`", identifier.name),
                        DiagnosticLabel::new(
                            identifier.span,
                            format!("no previous binding defines `{}`", identifier.name),
                        ),
                    )
                    .with_note(
                        "declare bindings before use; self and forward references are not allowed",
                    ));
                }
            };
            let symbol = symbols
                .get(id)
                .expect("a scoped binding must have a stored symbol");

            Ok(TypedExpr {
                kind: TypedExprKind::Identifier {
                    id,
                    identifier: identifier.clone(),
                },
                ty: symbol.ty,
                span: expression.span,
            })
        }
        ExprKind::Call { callee, arguments } => {
            let mut context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            check_call_expression(expression, callee, &[], arguments, None, &mut context)
        }
        ExprKind::GenericCall {
            callee,
            generic_arguments,
            arguments,
        } => {
            let mut context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            check_call_expression(
                expression,
                callee,
                generic_arguments,
                arguments,
                None,
                &mut context,
            )
        }
        ExprKind::Sequence(elements) => {
            let mut context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            check_sequence(expression, elements, None, &mut context)
        }
        ExprKind::InlineFunction { .. } => Err(Diagnostic::error(
            ErrorCode::InvalidEventUsage,
            "inline reducers are valid only as bounded iteration arguments",
            DiagnosticLabel::new(expression.span, "this reducer cannot escape into a value"),
        )),
        ExprKind::Duration(literal) => Err(Diagnostic::error(
            ErrorCode::UnexpectedToken,
            "duration literal is valid only as the first argument of `at`",
            DiagnosticLabel::new(literal.span, "this duration is outside an `at` call"),
        )),
        ExprKind::Unary { operator, operand } => {
            let operand = check_expression(
                operand, scopes, symbols, constants, functions, evaluator, values,
            )?;
            let ty = operand.ty;
            if matches!(ty, Type::Stereo | Type::Bool) {
                return Err(type_mismatch(operand.span, Type::Sig, ty, None));
            }
            if matches!(ty, Type::Record(_) | Type::Variant(_)) {
                return Err(type_mismatch(operand.span, Type::Sig, ty, None));
            }
            let result = TypedExpr {
                kind: TypedExprKind::Unary {
                    operator: *operator,
                    operand: Box::new(operand),
                },
                ty,
                span: expression.span,
            };
            if ty == Type::Float {
                let _ = evaluate_known(&result, constants)?;
            }
            Ok(result)
        }
        ExprKind::Binary {
            operator,
            left,
            right,
        } => {
            let left = check_expression(
                left, scopes, symbols, constants, functions, evaluator, values,
            )?;
            let right = check_expression(
                right, scopes, symbols, constants, functions, evaluator, values,
            )?;
            if matches!(
                operator,
                BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual
                    | BinaryOp::EqualEqual
                    | BinaryOp::NotEqual
                    | BinaryOp::Xor
                    | BinaryOp::ShiftLeft
                    | BinaryOp::ShiftRight
            ) || matches!(left.ty, Type::Sig64 | Type::U64 | Type::Bool)
                || matches!(right.ty, Type::Sig64 | Type::U64 | Type::Bool)
            {
                return check_extended_binary(expression, *operator, left, right, constants);
            }
            if left.ty == Type::Stereo {
                return Err(type_mismatch(left.span, Type::Sig, Type::Stereo, None));
            }
            if right.ty == Type::Stereo {
                return Err(type_mismatch(right.span, Type::Sig, Type::Stereo, None));
            }
            for operand in [&left, &right] {
                if matches!(operand.ty, Type::Record(_) | Type::Variant(_)) {
                    return Err(type_mismatch(operand.span, Type::Sig, operand.ty, None));
                }
            }
            let ty = if left.ty == Type::Sig || right.ty == Type::Sig {
                Type::Sig
            } else {
                Type::Float
            };
            let left = if left.ty == Type::Float && ty == Type::Sig {
                lift_to_sig(left, constants)?
            } else {
                left
            };
            let right = if right.ty == Type::Float && ty == Type::Sig {
                lift_to_sig(right, constants)?
            } else {
                right
            };
            let result = TypedExpr {
                kind: TypedExprKind::Binary {
                    operator: *operator,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                ty,
                span: expression.span,
            };
            if ty == Type::Float {
                let _ = evaluate_known(&result, constants)?;
            }
            Ok(result)
        }
        ExprKind::Group(inner) => {
            let inner = check_expression(
                inner, scopes, symbols, constants, functions, evaluator, values,
            )?;
            let ty = inner.ty;
            Ok(TypedExpr {
                kind: TypedExprKind::Group(Box::new(inner)),
                ty,
                span: expression.span,
            })
        }
        ExprKind::Block { bindings, result } => {
            let context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            check_block(expression, bindings, result, context)
        }
        ExprKind::Feedback {
            name,
            binder_annotation,
            initial,
            body,
        } => {
            let context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            if let Some(annotation) = binder_annotation {
                check_extended_feedback(expression, name, annotation, initial, body, context)
            } else {
                check_feedback(expression, name, initial, body, context)
            }
        }
        ExprKind::Constructor { path, fields } => {
            let mut context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            check_constructor(expression, path, Some(fields), &mut context)
        }
        ExprKind::Match { scrutinee, arms } => {
            let mut context = CheckContext {
                scopes,
                symbols,
                constants,
                functions,
                evaluator,
                values,
            };
            check_match(expression, scrutinee, arms, None, &mut context)
        }
    }
}

#[derive(Clone, Copy)]
enum ConstructorKind {
    Record(TypeId),
    Variant(VariantId),
}

fn resolve_constructor(
    identifier: &Identifier,
    scopes: &Scopes,
    symbols: &SymbolStorage,
    expected: Option<Type>,
) -> Result<ConstructorKind, Diagnostic> {
    let unknown = || {
        Diagnostic::error(
            ErrorCode::UnknownName,
            format!("unknown constructor `{}`", identifier.name),
            DiagnosticLabel::new(
                identifier.span,
                "no previous type or variant defines this constructor",
            ),
        )
    };

    if identifier.namespace.is_none() {
        if let Some(variant) = scopes.lookup_variant(&identifier.name) {
            return Ok(ConstructorKind::Variant(variant));
        }
        if let Some(variant) = symbols.event_intrinsic_variant_for_type(&identifier.name, expected)
        {
            return Ok(ConstructorKind::Variant(variant));
        }
        if let Some(record) = scopes.lookup_type(&identifier.name) {
            let declaration = symbols
                .get_type(record)
                .expect("a resolved type must have a stored declaration");
            if matches!(&declaration.kind, TypedTypeDeclKind::Record(_)) {
                return Ok(ConstructorKind::Record(record));
            }
        }
        return Err(unknown());
    }

    match resolve_qualified(scopes, identifier, false)? {
        ExportedSymbol::Variant(variant) => Ok(ConstructorKind::Variant(variant)),
        ExportedSymbol::Type(record) => {
            let declaration = symbols
                .get_type(record)
                .expect("a resolved type must have a stored declaration");
            if matches!(&declaration.kind, TypedTypeDeclKind::Record(_)) {
                Ok(ConstructorKind::Record(record))
            } else {
                Err(unknown())
            }
        }
        ExportedSymbol::Value(_) | ExportedSymbol::Function(_) => Err(unknown()),
    }
}

fn constructor_type_and_fields(
    constructor: ConstructorKind,
    symbols: &SymbolStorage,
) -> (Type, Option<Vec<TypedFieldDecl>>) {
    match constructor {
        ConstructorKind::Record(record) => {
            let declaration = symbols
                .get_type(record)
                .expect("a record constructor must have a stored declaration");
            let TypedTypeDeclKind::Record(fields) = &declaration.kind else {
                unreachable!("record constructor resolution guarantees a record")
            };
            (Type::Record(record), Some(fields.clone()))
        }
        ConstructorKind::Variant(variant) => {
            let declaration = symbols
                .get_variant(variant)
                .expect("a variant constructor must have a stored declaration");
            (
                Type::Variant(declaration.parent),
                declaration.fields.clone(),
            )
        }
    }
}

fn check_constructor(
    expression: &Expr,
    path: &Identifier,
    fields: Option<&[FieldValue]>,
    context: &mut CheckContext,
) -> Result<TypedExpr, Diagnostic> {
    let constructor = resolve_constructor(path, context.scopes, context.symbols, None)?;
    let (ty, expected_fields) = constructor_type_and_fields(constructor, context.symbols);
    let has_fields = fields.is_some();
    if expected_fields.is_some() != has_fields {
        let message = if has_fields {
            "unit constructor cannot have a record payload"
        } else {
            "this constructor requires a record payload"
        };
        return Err(Diagnostic::error(
            ErrorCode::TypeMismatch,
            message,
            DiagnosticLabel::new(path.span, "constructor form does not match its declaration"),
        ));
    }

    let expected_fields = expected_fields.unwrap_or_default();
    let source_fields = fields.unwrap_or(&[]);
    let names: Vec<_> = source_fields.iter().map(|field| &field.name).collect();
    let shape = check_field_shape(path, &expected_fields, &names)?;
    let mut typed_fields = Vec::with_capacity(source_fields.len());

    for (field, (field_id, declaration)) in source_fields.iter().zip(shape) {
        let value = check_expression(
            &field.value,
            context.scopes,
            context.symbols,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        )?;
        let value = coerce_to_type(
            value,
            declaration.ty,
            Some(declaration.annotation.span),
            context.constants,
        )?;
        typed_fields.push(TypedFieldValue {
            field: field_id,
            name: field.name.clone(),
            value,
            span: field.span,
        });
    }

    let kind = match constructor {
        ConstructorKind::Record(record) => TypedExprKind::Record {
            record,
            fields: typed_fields,
        },
        ConstructorKind::Variant(variant) => TypedExprKind::Variant {
            variant,
            fields: typed_fields,
        },
    };
    Ok(TypedExpr {
        kind,
        ty,
        span: expression.span,
    })
}

fn check_field_shape<'a>(
    path: &Identifier,
    expected: &'a [TypedFieldDecl],
    actual: &[&Identifier],
) -> Result<Vec<(FieldId, &'a TypedFieldDecl)>, Diagnostic> {
    let mut seen = BTreeMap::new();
    let mut shape = Vec::with_capacity(actual.len());

    for name in actual {
        let Some(declaration) = expected
            .iter()
            .find(|declaration| declaration.name.name == name.name)
        else {
            return Err(Diagnostic::error(
                ErrorCode::UnknownField,
                format!("unknown field `{}`", name.name),
                DiagnosticLabel::new(name.span, "the constructor does not declare this field"),
            ));
        };
        if let Some(first_span) = seen.insert(name.name.clone(), name.span) {
            return Err(Diagnostic::error(
                ErrorCode::DuplicateField,
                format!("duplicate field `{}`", name.name),
                DiagnosticLabel::new(name.span, "this field occurs more than once"),
            )
            .with_secondary(DiagnosticLabel::new(
                first_span,
                "the first occurrence is here",
            )));
        }
        shape.push((declaration.id, declaration));
    }

    let missing: Vec<_> = expected
        .iter()
        .filter(|declaration| !actual.iter().any(|name| name.name == declaration.name.name))
        .collect();
    if let Some(first_missing) = missing.first() {
        let names = missing
            .iter()
            .map(|field| field.name.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(Diagnostic::error(
            ErrorCode::MissingField,
            format!(
                "missing field{} {names}",
                if missing.len() == 1 { "" } else { "s" }
            ),
            DiagnosticLabel::new(
                path.span,
                "this constructor does not cover every declared field",
            ),
        )
        .with_secondary(DiagnosticLabel::new(
            first_missing.name.span,
            "the first missing field is declared here",
        ))
        .with_note(format!("missing fields in declaration order: {names}")));
    }

    Ok(shape)
}

fn check_field_access(
    expression: &Expr,
    identifier: &Identifier,
    context: &mut CheckContext,
) -> Result<TypedExpr, Diagnostic> {
    let namespace = identifier
        .namespace
        .as_deref()
        .expect("record projection requires a receiver name");
    let receiver = context
        .scopes
        .lookup_value(&namespace.name)
        .expect("field access routing requires a local receiver binding");
    let receiver_symbol = context
        .symbols
        .get(receiver)
        .expect("the receiver binding must have a stored symbol");
    if let Type::Event(id) = receiver_symbol.ty {
        let payload = context
            .symbols
            .event(id)
            .expect("interned Event type")
            .payload;
        let (field, ty) = match identifier.name.as_str() {
            "id" => (EventField::Id, Type::EventId),
            "at" => (EventField::At, Type::U64),
            "sequence" => (EventField::Sequence, Type::U64),
            "payload" => (EventField::Payload, payload),
            _ => {
                return Err(Diagnostic::error(
                    ErrorCode::UnknownField,
                    format!("unknown Event field `{}`", identifier.name),
                    DiagnosticLabel::new(
                        identifier.member_span,
                        "expected `id`, `at`, `sequence` or `payload`",
                    ),
                ));
            }
        };
        let target = TypedExpr {
            kind: TypedExprKind::Identifier {
                id: receiver,
                identifier: namespace.clone(),
            },
            ty: receiver_symbol.ty,
            span: namespace.span,
        };
        return Ok(TypedExpr {
            kind: TypedExprKind::EventFieldAccess {
                target: Box::new(target),
                field,
                identifier: Identifier::new(identifier.name.clone(), identifier.member_span),
            },
            ty,
            span: expression.span,
        });
    }
    if let Type::Timed(id) = receiver_symbol.ty {
        let payload = context
            .symbols
            .timed(id)
            .expect("interned Timed type")
            .payload;
        let (field, ty) = match identifier.name.as_str() {
            "at" => (TimedField::At, Type::U64),
            "payload" => (TimedField::Payload, payload),
            _ => {
                return Err(Diagnostic::error(
                    ErrorCode::UnknownField,
                    format!("unknown Timed field `{}`", identifier.name),
                    DiagnosticLabel::new(identifier.member_span, "expected `at` or `payload`"),
                ));
            }
        };
        let target = TypedExpr {
            kind: TypedExprKind::Identifier {
                id: receiver,
                identifier: namespace.clone(),
            },
            ty: receiver_symbol.ty,
            span: namespace.span,
        };
        return Ok(TypedExpr {
            kind: TypedExprKind::TimedFieldAccess {
                target: Box::new(target),
                field,
                identifier: Identifier::new(identifier.name.clone(), identifier.member_span),
            },
            ty,
            span: expression.span,
        });
    }
    let Type::Record(record) = receiver_symbol.ty else {
        return Err(Diagnostic::error(
            ErrorCode::TypeMismatch,
            format!(
                "field access requires a named record, found `{:?}`",
                receiver_symbol.ty
            ),
            DiagnosticLabel::new(namespace.span, "this receiver is not a record"),
        ));
    };
    let declaration = context
        .symbols
        .get_type(record)
        .expect("a resolved record type must have a stored declaration");
    let TypedTypeDeclKind::Record(fields) = &declaration.kind else {
        unreachable!("record type must contain record fields")
    };
    let field = fields
        .iter()
        .find(|field| field.name.name == identifier.name)
        .cloned()
        .ok_or_else(|| {
            Diagnostic::error(
                ErrorCode::UnknownField,
                format!("unknown field `{}`", identifier.name),
                DiagnosticLabel::new(
                    identifier.member_span,
                    "the record does not declare this field",
                ),
            )
        })?;
    let target = TypedExpr {
        kind: TypedExprKind::Identifier {
            id: receiver,
            identifier: namespace.clone(),
        },
        ty: receiver_symbol.ty,
        span: namespace.span,
    };
    let field_identifier = Identifier::new(identifier.name.clone(), identifier.member_span);

    Ok(TypedExpr {
        kind: TypedExprKind::FieldAccess {
            target: Box::new(target),
            field: field.id,
            identifier: field_identifier,
        },
        ty: field.ty,
        span: expression.span,
    })
}

fn check_match(
    expression: &Expr,
    scrutinee: &Expr,
    arms: &[MatchArm],
    expected_result: Option<Type>,
    context: &mut CheckContext,
) -> Result<TypedExpr, Diagnostic> {
    let scrutinee = check_expression(
        scrutinee,
        context.scopes,
        context.symbols,
        context.constants,
        context.functions,
        context.evaluator,
        context.values,
    )?;
    let scrutinee_type = scrutinee.ty;
    if !matches!(
        scrutinee_type,
        Type::Record(_) | Type::Variant(_) | Type::Option(_)
    ) {
        return Err(Diagnostic::error(
            ErrorCode::TypeMismatch,
            format!("match requires a named record or variant, found `{scrutinee_type:?}`"),
            DiagnosticLabel::new(scrutinee.span, "this value cannot be matched structurally"),
        ));
    }

    let mut typed_arms = Vec::with_capacity(arms.len());
    for arm in arms {
        context.scopes.push_scope();
        let checked = (|| {
            let pattern = check_pattern(&arm.pattern, scrutinee_type, context)?;
            let body = check_expression_expecting(&arm.body, expected_result, context)?;
            Ok(TypedMatchArm {
                pattern,
                body,
                span: arm.span,
            })
        })();
        context.scopes.pop_scope();
        typed_arms.push(checked?);
    }

    if typed_arms.is_empty() {
        super::pattern::analyze_match(
            expression.span,
            scrutinee_type,
            &typed_arms,
            context.symbols,
            context.evaluator.patterns,
        )?;
        unreachable!("an empty match is always non-exhaustive for inhabited named types")
    }

    let first_span = typed_arms[0].body.span;
    let mut result_type = expected_result.unwrap_or(typed_arms[0].body.ty);
    for arm in &typed_arms[1..] {
        result_type = match (result_type, arm.body.ty) {
            (left, right) if left == right => left,
            (Type::Float, Type::Sig) | (Type::Sig, Type::Float) => Type::Sig,
            (expected, actual) => {
                return Err(type_mismatch(
                    arm.body.span,
                    expected,
                    actual,
                    Some(first_span),
                ));
            }
        };
    }
    if result_type == Type::Sig {
        for arm in &mut typed_arms {
            if arm.body.ty == Type::Float {
                arm.body = lift_to_sig(arm.body.clone(), context.constants)?;
            }
        }
    }

    super::pattern::analyze_match(
        expression.span,
        scrutinee_type,
        &typed_arms,
        context.symbols,
        context.evaluator.patterns,
    )?;
    validate_match_arms(&typed_arms, context)?;

    Ok(TypedExpr {
        kind: TypedExprKind::Match {
            scrutinee: Box::new(scrutinee),
            arms: typed_arms,
        },
        ty: result_type,
        span: expression.span,
    })
}

fn validate_match_arms(
    arms: &[TypedMatchArm],
    context: &mut CheckContext<'_>,
) -> Result<(), Diagnostic> {
    for arm in arms {
        let mut saved = Vec::new();
        let matched = bind_eval_pattern(&arm.pattern, None, context.values, &mut saved);
        debug_assert_ne!(matched, EvalPatternMatch::Mismatch);
        let result = evaluate_during_check(
            &arm.body,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        );
        restore_eval_values(context.values, saved);
        result?;
    }
    Ok(())
}

fn check_pattern(
    pattern: &Pattern,
    expected: Type,
    context: &mut CheckContext,
) -> Result<TypedPattern, Diagnostic> {
    match &pattern.kind {
        PatternKind::Wildcard => Ok(TypedPattern {
            kind: TypedPatternKind::Wildcard,
            ty: expected,
            span: pattern.span,
        }),
        PatternKind::Binding(identifier) => {
            if let Some(first_id) = context.scopes.current_value(&identifier.name) {
                let first = context
                    .symbols
                    .get(first_id)
                    .expect("a pattern binding must have a stored symbol");
                return Err(duplicate_declaration(identifier, first.span));
            }
            let id = context
                .symbols
                .define(identifier.name.clone(), expected, identifier.span);
            context.scopes.define_value(identifier.name.clone(), id);
            Ok(TypedPattern {
                kind: TypedPatternKind::Binding {
                    id,
                    identifier: identifier.clone(),
                },
                ty: expected,
                span: pattern.span,
            })
        }
        PatternKind::OptionSome(payload) => {
            let Type::Option(id) = expected else {
                return Err(type_mismatch(pattern.span, expected, expected, None));
            };
            let payload_type = context.symbols.option(id).expect("interned Option").payload;
            let payload = check_pattern(payload, payload_type, context)?;
            Ok(TypedPattern {
                kind: TypedPatternKind::OptionSome(Box::new(payload)),
                ty: expected,
                span: pattern.span,
            })
        }
        PatternKind::Constructor { path, fields } => {
            if path.namespace.is_none()
                && path.name == "None"
                && fields.is_none()
                && let Type::Option(_) = expected
            {
                return Ok(TypedPattern {
                    kind: TypedPatternKind::OptionNone,
                    ty: expected,
                    span: pattern.span,
                });
            }
            let constructor =
                resolve_constructor(path, context.scopes, context.symbols, Some(expected))?;
            let (actual, expected_fields) =
                constructor_type_and_fields(constructor, context.symbols);
            if actual != expected {
                return Err(type_mismatch(pattern.span, expected, actual, None));
            }
            let has_fields = fields.is_some();
            if expected_fields.is_some() != has_fields {
                return Err(Diagnostic::error(
                    ErrorCode::TypeMismatch,
                    "constructor pattern form does not match its declaration",
                    DiagnosticLabel::new(path.span, "payload braces do not match the constructor"),
                ));
            }

            let expected_fields = expected_fields.unwrap_or_default();
            let source_fields = fields.as_deref().unwrap_or(&[]);
            let names: Vec<_> = source_fields.iter().map(|field| &field.name).collect();
            let shape = check_field_shape(path, &expected_fields, &names)?;
            let mut typed_fields = Vec::with_capacity(source_fields.len());
            for (field, (field_id, declaration)) in source_fields.iter().zip(shape) {
                let nested = check_pattern(&field.pattern, declaration.ty, context)?;
                typed_fields.push(TypedFieldPattern {
                    field: field_id,
                    name: field.name.clone(),
                    pattern: nested,
                    span: field.span,
                });
            }

            let kind = match constructor {
                ConstructorKind::Record(record) => TypedPatternKind::Record {
                    record,
                    fields: typed_fields,
                },
                ConstructorKind::Variant(variant) => TypedPatternKind::Variant {
                    variant,
                    fields: typed_fields,
                },
            };
            Ok(TypedPattern {
                kind,
                ty: expected,
                span: pattern.span,
            })
        }
    }
}

fn check_extended_binary(
    expression: &Expr,
    operator: BinaryOp,
    left: TypedExpr,
    right: TypedExpr,
    constants: &Constants,
) -> Result<TypedExpr, Diagnostic> {
    let comparison = matches!(
        operator,
        BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::EqualEqual
            | BinaryOp::NotEqual
    );
    let word_only = matches!(
        operator,
        BinaryOp::Xor | BinaryOp::ShiftLeft | BinaryOp::ShiftRight
    );
    let left_span = left.span;
    let right_span = right.span;
    let numeric_type = if word_only || left.ty == Type::U64 || right.ty == Type::U64 {
        Type::U64
    } else if left.ty == Type::Sig64 || right.ty == Type::Sig64 {
        Type::Sig64
    } else if comparison && (left.ty == Type::Sig || right.ty == Type::Sig) {
        Type::Sig
    } else {
        return Err(type_mismatch(left_span, Type::Sig64, left.ty, None));
    };

    if word_only && (left.ty != Type::U64 || right.ty != Type::U64) {
        return Err(type_mismatch(right_span, Type::U64, right.ty, None));
    }
    if operator == BinaryOp::Divide && numeric_type == Type::U64 {
        return Err(type_mismatch(right_span, Type::Sig64, Type::U64, None));
    }

    let left = coerce_to_type(left, numeric_type, None, constants)?;
    let right = coerce_to_type(right, numeric_type, None, constants)?;
    let ty = if comparison { Type::Bool } else { numeric_type };

    Ok(TypedExpr {
        kind: TypedExprKind::Binary {
            operator,
            left: Box::new(left),
            right: Box::new(right),
        },
        ty,
        span: expression.span,
    })
}

fn check_extended_feedback(
    expression: &Expr,
    name: &Identifier,
    annotation: &TypeAnnotation,
    initial: &Expr,
    body: &Expr,
    mut context: CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let feedback_type = match &annotation.kind {
        TypeName::Sig => return check_feedback(expression, name, initial, body, context),
        TypeName::Sig64 => Type::Sig64,
        TypeName::U64 => Type::U64,
        TypeName::Named(_) => {
            if let Type::Record(record) = resolve_type(annotation, context.scopes, context.symbols)?
            {
                return check_record_feedback(
                    expression, annotation, record, name, initial, body, context,
                );
            }
            return Err(Diagnostic::error(
                ErrorCode::TypeMismatch,
                "feedback binder must have type `Sig`, `Sig64`, `U64` or a flat record",
                DiagnosticLabel::new(annotation.span, "this feedback type is not supported"),
            ));
        }
        _ => {
            return Err(Diagnostic::error(
                ErrorCode::TypeMismatch,
                "feedback binder must have type `Sig`, `Sig64`, `U64` or a flat record",
                DiagnosticLabel::new(annotation.span, "this feedback type is not supported"),
            ));
        }
    };
    let typed_initial = check_expression(
        initial,
        context.scopes,
        context.symbols,
        context.constants,
        context.functions,
        context.evaluator,
        context.values,
    )?;
    match feedback_type {
        Type::Sig64 => {
            if typed_initial.ty != Type::Float {
                return Err(type_mismatch(
                    initial.span,
                    Type::Float,
                    typed_initial.ty,
                    None,
                ));
            }
            evaluate_during_check(
                &typed_initial,
                context.constants,
                context.functions,
                context.evaluator,
                context.values,
            )?;
        }
        Type::U64 => {
            let static_initial = matches!(
                &typed_initial.kind,
                TypedExprKind::U64(_)
                    | TypedExprKind::BuiltinCall {
                        builtin: super::BuiltinId::U64,
                        ..
                    }
            );
            if typed_initial.ty != Type::U64 || !static_initial {
                return Err(Diagnostic::error(
                    ErrorCode::TypeMismatch,
                    "U64 feedback initial must be a static U64 literal or `u64(Float)`",
                    DiagnosticLabel::new(initial.span, "runtime feedback initial is not allowed"),
                ));
            }
            evaluate_during_check(
                &typed_initial,
                context.constants,
                context.functions,
                context.evaluator,
                context.values,
            )?;
        }
        _ => panic!("extended feedback type was already matched"),
    }

    context.scopes.push_scope();
    let result = (|| {
        let id = context
            .symbols
            .define(name.name.clone(), feedback_type, name.span);
        context.scopes.define_value(name.name.clone(), id);

        let ExprKind::Block { bindings, result } = &body.kind else {
            panic!("feedback parser must produce a block body");
        };
        let typed_body = check_block_contents(body, bindings, result, &mut context)?;
        let body_span = typed_body.span;
        let TypedExprKind::Block { bindings, result } = typed_body.kind else {
            panic!("checked feedback body must remain a block");
        };
        let result = coerce_to_type(*result, feedback_type, None, context.constants)?;
        let typed_body = TypedExpr {
            kind: TypedExprKind::Block {
                bindings,
                result: Box::new(result),
            },
            ty: feedback_type,
            span: body_span,
        };

        Ok(TypedExpr {
            kind: TypedExprKind::Feedback {
                id,
                name: name.clone(),
                initial: Box::new(typed_initial),
                body: Box::new(typed_body),
            },
            ty: feedback_type,
            span: expression.span,
        })
    })();
    context.scopes.pop_scope();
    result
}

fn record_feedback_error(span: SourceSpan, message: &'static str) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::TypeMismatch,
        message,
        DiagnosticLabel::new(span, "invalid atomic record feedback"),
    )
}

fn step_output_leaf_status(ty: Type, symbols: &SymbolStorage) -> Option<bool> {
    match ty {
        Type::Sig | Type::Sig64 | Type::U64 | Type::Bool | Type::Stereo => Some(true),
        Type::Record(record) => {
            let declaration = symbols.get_type(record)?;
            let TypedTypeDeclKind::Record(fields) = &declaration.kind else {
                return None;
            };
            let mut has_leaves = false;
            for field in fields {
                has_leaves |= step_output_leaf_status(field.ty, symbols)?;
            }
            Some(has_leaves)
        }
        Type::Float
        | Type::Variant(_)
        | Type::EventId
        | Type::Parameter(_)
        | Type::InlineFunction(_)
        | Type::Seq(_)
        | Type::Store(_)
        | Type::Events(_)
        | Type::Scheduler(_)
        | Type::Event(_)
        | Type::Timed(_)
        | Type::Option(_)
        | Type::Unit => None,
    }
}

fn step_output_type_is_valid(ty: Type, symbols: &SymbolStorage) -> bool {
    step_output_leaf_status(ty, symbols) == Some(true)
}

fn check_record_feedback(
    expression: &Expr,
    annotation: &TypeAnnotation,
    record: TypeId,
    name: &Identifier,
    initial: &Expr,
    body: &Expr,
    mut context: CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let declaration = context
        .symbols
        .get_type(record)
        .expect("a resolved record type must have a declaration");
    let TypedTypeDeclKind::Record(fields) = &declaration.kind else {
        panic!("record type must contain record fields");
    };
    let fields = fields.clone();
    if fields.is_empty() {
        return Err(record_feedback_error(
            annotation.span,
            "record feedback state must contain at least one field",
        ));
    }
    for field in &fields {
        if !matches!(field.ty, Type::Sig | Type::Sig64 | Type::U64) {
            return Err(record_feedback_error(
                field.annotation.span,
                "record feedback state fields must have type `Sig`, `Sig64` or `U64`",
            ));
        }
    }

    let typed_initial = check_expression(
        initial,
        context.scopes,
        context.symbols,
        context.constants,
        context.functions,
        context.evaluator,
        context.values,
    )?;
    if typed_initial.ty != Type::Record(record) {
        return Err(type_mismatch(
            initial.span,
            Type::Record(record),
            typed_initial.ty,
            Some(annotation.span),
        ));
    }
    let TypedExprKind::Record {
        fields: initial_fields,
        ..
    } = &typed_initial.kind
    else {
        return Err(record_feedback_error(
            initial.span,
            "record feedback initial must be a constructor of the annotated state",
        ));
    };

    for initial_field in initial_fields {
        let field = fields
            .iter()
            .find(|field| field.id == initial_field.field)
            .expect("checked constructor field must have a declaration");
        match field.ty {
            Type::Sig | Type::Sig64 => {
                let float_expression = match &initial_field.value.kind {
                    TypedExprKind::LiftFloatToSig(inner)
                    | TypedExprKind::LiftFloatToSig64(inner) => inner,
                    _ => {
                        return Err(record_feedback_error(
                            initial_field.value.span,
                            "record feedback initial must contain static Float values",
                        ));
                    }
                };
                let initial_value = evaluate_during_check(
                    float_expression,
                    context.constants,
                    context.functions,
                    context.evaluator,
                    context.values,
                )?
                .and_then(|value| value.as_float());
                let Some(initial_value) = initial_value else {
                    return Err(record_feedback_error(
                        initial_field.value.span,
                        "record feedback initial must not contain runtime values",
                    ));
                };
                if field.ty == Type::Sig && !(initial_value as f32).is_finite() {
                    return Err(invalid_lifted_float(initial_field.value.span));
                }
            }
            Type::U64 => {
                let static_initial = matches!(
                    evaluate_static_u64(
                        &initial_field.value,
                        context.constants,
                        context.functions,
                        context.evaluator,
                        context.values,
                    )?,
                    Some(EvalValue::U64(_))
                );
                if !static_initial {
                    return Err(record_feedback_error(
                        initial_field.value.span,
                        "U64 record feedback initial must be a static literal, checked `u64(Float)`, or a named constant resolving to those values",
                    ));
                }
            }
            _ => panic!("record feedback field types were validated"),
        }
    }

    context.scopes.push_scope();
    let result = (|| {
        let id = context
            .symbols
            .define(name.name.clone(), Type::Record(record), name.span);
        context.scopes.define_value(name.name.clone(), id);
        let ExprKind::Block { bindings, result } = &body.kind else {
            panic!("feedback parser must produce a block body");
        };
        let typed_bindings = check_block_bindings(bindings, &mut context)?;
        let ExprKind::Call { callee, arguments } = &result.kind else {
            return Err(record_feedback_error(
                result.span,
                "record feedback body must end with `step(output, next)`",
            ));
        };
        if callee.namespace.is_some() || callee.name != "step" || arguments.len() != 2 {
            return Err(record_feedback_error(
                result.span,
                "record feedback body must end with `step(output, next)`",
            ));
        }

        let output = check_expression(
            &arguments[0],
            context.scopes,
            context.symbols,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        )?;
        if !step_output_type_is_valid(output.ty, context.symbols) {
            return Err(record_feedback_error(
                output.span,
                "record feedback output must contain runtime Sig/Sig64/U64/Bool/Stereo leaves",
            ));
        }
        let next = check_expression(
            &arguments[1],
            context.scopes,
            context.symbols,
            context.constants,
            context.functions,
            context.evaluator,
            context.values,
        )?;
        if next.ty != Type::Record(record) {
            return Err(type_mismatch(
                next.span,
                Type::Record(record),
                next.ty,
                Some(annotation.span),
            ));
        }
        let output_type = output.ty;
        let step = TypedExpr {
            kind: TypedExprKind::Step {
                output: Box::new(output),
                next: Box::new(next),
            },
            ty: output_type,
            span: result.span,
        };
        let typed_body = TypedExpr {
            kind: TypedExprKind::Block {
                bindings: typed_bindings,
                result: Box::new(step),
            },
            ty: output_type,
            span: body.span,
        };

        Ok(TypedExpr {
            kind: TypedExprKind::RecordFeedback {
                id,
                name: name.clone(),
                record,
                fields,
                initial: Box::new(typed_initial),
                body: Box::new(typed_body),
            },
            ty: output_type,
            span: expression.span,
        })
    })();
    context.scopes.pop_scope();
    result
}

fn check_feedback(
    expression: &Expr,
    name: &Identifier,
    initial: &Expr,
    body: &Expr,
    mut context: CheckContext<'_>,
) -> Result<TypedExpr, Diagnostic> {
    let typed_initial = check_expression(
        initial,
        context.scopes,
        context.symbols,
        context.constants,
        context.functions,
        context.evaluator,
        context.values,
    )?;
    let typed_initial = coerce_to_type(typed_initial, Type::Float, None, context.constants)?;
    if let Some(value) = evaluate_during_check(
        &typed_initial,
        context.constants,
        context.functions,
        context.evaluator,
        context.values,
    )?
    .and_then(|value| value.as_float())
        && !(value as f32).is_finite()
    {
        return Err(invalid_lifted_float(typed_initial.span));
    }

    context.scopes.push_scope();

    let result = (|| {
        let id = context
            .symbols
            .define(name.name.clone(), Type::Sig, name.span);

        context.scopes.define_value(name.name.clone(), id);

        let ExprKind::Block { bindings, result } = &body.kind else {
            panic!("feedback parser must produce a block body");
        };

        let typed_body = check_block_contents(body, bindings, result, &mut context)?;
        let body_span = typed_body.span;
        let TypedExprKind::Block { bindings, result } = typed_body.kind else {
            panic!("checked feedback body must remain a block");
        };
        let result = coerce_to_type(*result, Type::Sig, None, context.constants)?;
        let typed_body = TypedExpr {
            kind: TypedExprKind::Block {
                bindings,
                result: Box::new(result),
            },
            ty: Type::Sig,
            span: body_span,
        };

        Ok(TypedExpr {
            kind: TypedExprKind::Feedback {
                id,
                name: name.clone(),
                initial: Box::new(typed_initial),
                body: Box::new(typed_body),
            },
            ty: Type::Sig,
            span: expression.span,
        })
    })();

    context.scopes.pop_scope();

    result
}

fn apply_declaration_type(
    declaration: &LetDecl,
    value: TypedExpr,
    constants: &Constants,
    scopes: &Scopes,
    symbols: &mut SymbolStorage,
    entry: bool,
) -> Result<TypedExpr, Diagnostic> {
    if entry && declaration.name.name == "out" {
        if let Some(annotation) = &declaration.annotation {
            let expected = match &annotation.kind {
                TypeName::Float => {
                    return Err(Diagnostic::error(
                        ErrorCode::TypeMismatch,
                        "`out` must have type `Sig` or `Stereo`, not `Float`",
                        DiagnosticLabel::new(
                            annotation.span,
                            "remove this annotation or change it to `Sig` or `Stereo`",
                        ),
                    ));
                }
                TypeName::Sig64 | TypeName::U64 | TypeName::Bool | TypeName::EventId => {
                    return Err(Diagnostic::error(
                        ErrorCode::TypeMismatch,
                        "`out` must have type `Sig` or `Stereo`",
                        DiagnosticLabel::new(
                            annotation.span,
                            "use an explicit conversion to `Sig` or `Stereo`",
                        ),
                    ));
                }
                TypeName::Named(_) | TypeName::Applied { .. } | TypeName::InlineFunction { .. } => {
                    return Err(Diagnostic::error(
                        ErrorCode::TypeMismatch,
                        "`out` must have type `Sig` or `Stereo`, not a named structured type",
                        DiagnosticLabel::new(
                            annotation.span,
                            "remove this annotation or change it to `Sig` or `Stereo`",
                        ),
                    ));
                }
                TypeName::Sig => Type::Sig,
                TypeName::Stereo => Type::Stereo,
            };
            return coerce_to_type(value, expected, Some(annotation.span), constants);
        }

        return match value.ty {
            Type::Float => coerce_to_type(value, Type::Sig, None, constants),
            Type::Sig | Type::Stereo => Ok(value),
            unsupported => Err(type_mismatch(value.span, Type::Sig, unsupported, None)),
        };
    }

    apply_local_annotation(declaration, value, constants, scopes, symbols)
}

fn coerce_to_type(
    expression: TypedExpr,
    expected: Type,
    secondary: Option<SourceSpan>,
    constants: &Constants,
) -> Result<TypedExpr, Diagnostic> {
    match (expression.ty, expected) {
        (actual, expected) if actual == expected => Ok(expression),
        (Type::Float, Type::Sig) => lift_to_sig(expression, constants),
        (Type::Float, Type::Sig64) => lift_to_sig64(expression, constants),
        (actual, expected) => Err(type_mismatch(expression.span, expected, actual, secondary)),
    }
}

fn type_mismatch(
    span: SourceSpan,
    expected: Type,
    actual: Type,
    secondary: Option<SourceSpan>,
) -> Diagnostic {
    let label = if secondary.is_some() {
        format!("this value has type `{actual:?}`")
    } else {
        format!("this expression has type `{actual:?}`; expected `{expected:?}`")
    };
    let diagnostic = Diagnostic::error(
        ErrorCode::TypeMismatch,
        format!("type mismatch: expected `{expected:?}`, found `{actual:?}`"),
        DiagnosticLabel::new(span, label),
    );

    if let Some(span) = secondary {
        diagnostic.with_secondary(DiagnosticLabel::new(
            span,
            format!("this annotation requires type `{expected:?}`"),
        ))
    } else {
        diagnostic
    }
}

fn lift_to_sig(expression: TypedExpr, constants: &Constants) -> Result<TypedExpr, Diagnostic> {
    if let Some(value) = evaluate_known(&expression, constants)? {
        let converted = value as f32;
        if !converted.is_finite() {
            return Err(invalid_lifted_float(expression.span));
        }
    }

    let span = expression.span;
    Ok(TypedExpr {
        kind: TypedExprKind::LiftFloatToSig(Box::new(expression)),
        ty: Type::Sig,
        span,
    })
}

fn lift_to_sig64(expression: TypedExpr, constants: &Constants) -> Result<TypedExpr, Diagnostic> {
    let _ = evaluate_known(&expression, constants)?;
    let span = expression.span;
    Ok(TypedExpr {
        kind: TypedExprKind::LiftFloatToSig64(Box::new(expression)),
        ty: Type::Sig64,
        span,
    })
}

fn evaluate_known(
    expression: &TypedExpr,
    constants: &Constants,
) -> Result<Option<f64>, Diagnostic> {
    let mut evaluator = ExpansionEvaluator::new(FunctionLimits::default());
    evaluator.known_only = true;
    let value = evaluator.evaluate(expression, constants, &[], &mut HashMap::new())?;
    Ok(value.and_then(|value| value.as_float()))
}

fn evaluate_during_check(
    expression: &TypedExpr,
    constants: &Constants,
    functions: &[TypedFunction],
    evaluator: &ExpansionEvaluator,
    values: &mut Values,
) -> Result<Option<EvalValue>, Diagnostic> {
    let mut validation = ExpansionEvaluator::new_with_sample_rate(
        evaluator.limits,
        evaluator.sample_rate,
        evaluator.patterns,
    );
    validation.expanded_nodes = evaluator.expanded_nodes;
    validation.allow_unknown_store_initial = evaluator.allow_unknown_store_initial;
    validation.evaluate(expression, constants, functions, values)
}

fn eval_value_is_static(value: &EvalValue) -> bool {
    match value {
        EvalValue::Scalar(EvalScalar::Float(Some(_)))
        | EvalValue::U64(_)
        | EvalValue::Sig(_)
        | EvalValue::Sig64(_)
        | EvalValue::Bool(_) => true,
        EvalValue::Sequence(elements) => elements
            .iter()
            .all(|value| value.as_ref().is_some_and(eval_value_is_static)),
        EvalValue::Timed { payload, .. } => {
            payload.as_ref().as_ref().is_some_and(eval_value_is_static)
        }
        EvalValue::Option { some, payload } => {
            !some || payload.as_ref().as_ref().is_some_and(eval_value_is_static)
        }
        EvalValue::Record { fields, .. } | EvalValue::Variant { fields, .. } => fields
            .iter()
            .all(|(_, value)| value.as_ref().is_some_and(eval_value_is_static)),
        EvalValue::Scalar(EvalScalar::Float(None) | EvalScalar::Runtime)
        | EvalValue::RuntimeVariant => false,
    }
}

struct ExpansionEvaluator {
    limits: FunctionLimits,
    patterns: PatternLimits,
    sample_rate: u32,
    call_depth: usize,
    expanded_nodes: usize,
    expansion_root: Option<SourceSpan>,
    call_stack: Vec<SourceSpan>,
    known_only: bool,
    allow_unknown_store_initial: bool,
    inline_lambdas: HashMap<BindingId, TypedInlineReducer>,
}

impl ExpansionEvaluator {
    fn new(limits: FunctionLimits) -> Self {
        Self::new_with_sample_rate(limits, 48_000, PatternLimits::default())
    }

    fn new_with_sample_rate(
        limits: FunctionLimits,
        sample_rate: u32,
        patterns: PatternLimits,
    ) -> Self {
        Self {
            limits,
            patterns,
            sample_rate,
            call_depth: 0,
            expanded_nodes: 0,
            expansion_root: None,
            call_stack: Vec::new(),
            known_only: false,
            allow_unknown_store_initial: false,
            inline_lambdas: HashMap::new(),
        }
    }

    fn evaluate(
        &mut self,
        expression: &TypedExpr,
        constants: &Constants,
        functions: &[TypedFunction],
        values: &mut Values,
    ) -> Result<Option<EvalValue>, Diagnostic> {
        self.evaluate_expression(expression, constants, functions, values)
    }

    fn evaluate_expression(
        &mut self,
        expression: &TypedExpr,
        constants: &Constants,
        functions: &[TypedFunction],
        values: &mut Values,
    ) -> Result<Option<EvalValue>, Diagnostic> {
        match &expression.kind {
            TypedExprKind::Number(value) => {
                self.charge_node()?;
                if !value.is_finite() {
                    return Err(
                        self.with_call_chain(invalid_float(expression.span), expression.span)
                    );
                }
                Ok(Some(EvalValue::float(*value)))
            }
            TypedExprKind::Bool(value) => {
                self.charge_node()?;
                Ok(Some(EvalValue::Bool(*value)))
            }
            TypedExprKind::U64(value) => {
                self.charge_node()?;
                Ok(Some(EvalValue::u64(*value)))
            }
            TypedExprKind::Identifier { id, identifier } => {
                self.charge_node()?;
                if let Some(value) = values.get(id) {
                    return Ok(value.clone());
                }
                if let Some(value) = constants.get(id) {
                    return Ok(Some(value.clone()));
                }
                if self.known_only {
                    return Ok(None);
                }
                match expression.ty {
                    Type::Record(_) | Type::Variant(_) | Type::Option(_) => {
                        return Ok(Some(EvalValue::RuntimeVariant));
                    }
                    Type::Sig
                    | Type::Sig64
                    | Type::U64
                    | Type::Bool
                    | Type::EventId
                    | Type::Stereo
                    | Type::Unit
                    | Type::InlineFunction(_)
                    | Type::Seq(_)
                    | Type::Store(_)
                    | Type::Events(_)
                    | Type::Scheduler(_)
                    | Type::Event(_)
                    | Type::Timed(_) => {
                        return Ok(Some(EvalValue::runtime()));
                    }
                    Type::Float | Type::Parameter(_) => {}
                }

                let diagnostic = Diagnostic::error(
                    ErrorCode::UnknownName,
                    "unknown constant binding",
                    DiagnosticLabel::new(identifier.span, identifier.name.as_str()),
                );
                Err(self.with_call_chain(diagnostic, expression.span))
            }
            TypedExprKind::InlineFunction(_) => {
                self.charge_node()?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::InlineFunctionCall {
                function,
                arguments,
                ..
            } => {
                self.charge_node()?;
                if let Some(lambda) = self.inline_lambdas.get(function).cloned() {
                    if arguments.len() != lambda.parameters.len() {
                        return Err(self.with_call_chain(
                            generic_inference_error(expression.span),
                            expression.span,
                        ));
                    }
                    let mut evaluated = Vec::with_capacity(arguments.len());
                    for argument in arguments {
                        evaluated.push(
                            self.evaluate_expression(argument, constants, functions, values)?,
                        );
                    }
                    let mut saved = Vec::with_capacity(lambda.parameters.len());
                    for (parameter, value) in lambda.parameters.iter().zip(evaluated) {
                        saved.push((parameter.id, values.get(&parameter.id).cloned()));
                        values.insert(parameter.id, value);
                    }
                    self.call_stack.push(expression.span);
                    let result =
                        self.evaluate_expression(&lambda.body, constants, functions, values);
                    self.call_stack.pop();
                    for (id, previous) in saved.into_iter().rev() {
                        if let Some(previous) = previous {
                            values.insert(id, previous);
                        } else {
                            values.remove(&id);
                        }
                    }
                    return result;
                }
                for argument in arguments {
                    self.evaluate_expression(argument, constants, functions, values)?;
                }
                if matches!(
                    expression.ty,
                    Type::Record(_) | Type::Variant(_) | Type::Option(_)
                ) {
                    Ok(Some(EvalValue::RuntimeVariant))
                } else {
                    Ok(Some(EvalValue::runtime()))
                }
            }
            TypedExprKind::BuiltinCall {
                builtin, arguments, ..
            } => {
                self.charge_node()?;
                let mut noise_seed = None;
                let mut delay_seconds = None;
                let mut store_initial = None;
                for (index, argument) in arguments.iter().enumerate() {
                    let value = self.evaluate_expression(argument, constants, functions, values)?;
                    if *builtin == super::BuiltinId::STORE_FROM_SEQ && index == 0 {
                        store_initial = Some(value.clone());
                    }
                    let value = value.and_then(|value| value.as_float());
                    if *builtin == super::BuiltinId::U64 && index == 0 {
                        noise_seed = value;
                    }
                    if *builtin == super::BuiltinId::DELAY && index == 1 {
                        delay_seconds = value;
                    }
                }
                if *builtin == super::BuiltinId::U64 {
                    let seed_span = arguments[0].span;
                    validate_noise_seed(seed_span, noise_seed)
                        .map_err(|diagnostic| self.with_call_chain(diagnostic, seed_span))?;
                    if let Some(seed) = noise_seed {
                        return Ok(Some(EvalValue::u64(seed as u64)));
                    }
                }
                if *builtin == super::BuiltinId::DELAY
                    && let Some(seconds) = delay_seconds
                {
                    let seconds_span = arguments[1].span;
                    checked_delay_frames(seconds_span, seconds, self.sample_rate)
                        .map_err(|diagnostic| self.with_call_chain(diagnostic, seconds_span))?;
                }
                if *builtin == super::BuiltinId::SELECT_VALUE
                    && matches!(
                        expression.ty,
                        Type::Record(_) | Type::Variant(_) | Type::Option(_)
                    )
                {
                    return Ok(Some(EvalValue::RuntimeVariant));
                }
                if matches!(
                    *builtin,
                    super::BuiltinId::SEQ_GET | super::BuiltinId::STORE_GET
                ) && matches!(expression.ty, Type::Variant(_) | Type::Option(_))
                {
                    return Ok(Some(EvalValue::RuntimeVariant));
                }
                if *builtin == super::BuiltinId::STORE_FROM_SEQ {
                    let static_initial = matches!(
                        store_initial.flatten(),
                        Some(EvalValue::Sequence(elements))
                            if elements.iter().all(|value| value.as_ref().is_some_and(eval_value_is_static))
                    );
                    if !static_initial && !self.allow_unknown_store_initial {
                        let span = arguments[0].span;
                        let diagnostic = Diagnostic::error(
                            ErrorCode::TypeMismatch,
                            "store initial sequence must be graph-construction static",
                            DiagnosticLabel::new(span, "this sequence contains runtime values"),
                        );
                        return Err(self.with_call_chain(diagnostic, span));
                    }
                }
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::FoldSeq {
                sequence, initial, ..
            } => {
                self.charge_node()?;
                self.evaluate_expression(sequence, constants, functions, values)?;
                self.evaluate_expression(initial, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::FoldEvents {
                events, initial, ..
            } => {
                self.charge_node()?;
                self.evaluate_expression(events, constants, functions, values)?;
                self.evaluate_expression(initial, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::EachSeq { sequence, .. } => {
                self.charge_node()?;
                self.evaluate_expression(sequence, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::EachEvents { events, .. } => {
                self.charge_node()?;
                self.evaluate_expression(events, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::Emit { output, payload } => {
                self.charge_node()?;
                self.evaluate_expression(output, constants, functions, values)?;
                self.evaluate_expression(payload, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::Scheduler => {
                self.charge_node()?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::Schedule {
                scheduler,
                at,
                payload,
            } => {
                self.charge_node()?;
                self.evaluate_expression(scheduler, constants, functions, values)?;
                self.evaluate_expression(at, constants, functions, values)?;
                self.evaluate_expression(payload, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::Cancel { scheduler, id } | TypedExprKind::Find { scheduler, id } => {
                self.charge_node()?;
                self.evaluate_expression(scheduler, constants, functions, values)?;
                self.evaluate_expression(id, constants, functions, values)?;
                if matches!(&expression.kind, TypedExprKind::Find { .. }) {
                    Ok(Some(EvalValue::RuntimeVariant))
                } else {
                    Ok(Some(EvalValue::runtime()))
                }
            }
            TypedExprKind::Reschedule {
                scheduler,
                id,
                new_at,
            } => {
                self.charge_node()?;
                self.evaluate_expression(scheduler, constants, functions, values)?;
                self.evaluate_expression(id, constants, functions, values)?;
                self.evaluate_expression(new_at, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::Clear { scheduler } | TypedExprKind::SchedulerEvents { scheduler } => {
                self.charge_node()?;
                self.evaluate_expression(scheduler, constants, functions, values)?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::FunctionCall {
                function,
                arguments,
                ..
            }
            | TypedExprKind::GenericFunctionCall {
                function,
                arguments,
                ..
            } => {
                if self.known_only {
                    return Ok(None);
                }
                self.evaluate_function_call(
                    expression, *function, arguments, constants, functions, values,
                )
            }
            TypedExprKind::Sequence(elements) => {
                self.charge_node()?;
                let mut evaluated = Vec::with_capacity(elements.len());
                for element in elements {
                    evaluated
                        .push(self.evaluate_expression(element, constants, functions, values)?);
                }
                Ok(Some(EvalValue::Sequence(evaluated)))
            }
            TypedExprKind::At { at, payload } => {
                self.charge_node()?;
                let at_value = self.evaluate_expression(at, constants, functions, values)?;
                let payload_value =
                    self.evaluate_expression(payload, constants, functions, values)?;
                match at_value {
                    Some(EvalValue::U64(at)) => Ok(Some(EvalValue::Timed {
                        at,
                        payload: Box::new(payload_value),
                    })),
                    _ => Ok(Some(EvalValue::runtime())),
                }
            }
            TypedExprKind::OptionSome(payload) => {
                self.charge_node()?;
                let payload = self.evaluate_expression(payload, constants, functions, values)?;
                Ok(Some(EvalValue::Option {
                    some: true,
                    payload: Box::new(payload),
                }))
            }
            TypedExprKind::OptionNone => {
                self.charge_node()?;
                Ok(Some(EvalValue::Option {
                    some: false,
                    payload: Box::new(None),
                }))
            }
            TypedExprKind::Unary { operand, .. } => {
                self.charge_node()?;
                let operand = self.evaluate_expression(operand, constants, functions, values)?;
                if expression.ty != Type::Float {
                    return Ok(Some(EvalValue::runtime()));
                }
                let Some(operand) = operand else {
                    return Ok(None);
                };
                let value = match operand {
                    EvalValue::Scalar(EvalScalar::Float(value)) => value.map(|value| -value),
                    _ => panic!("type checking guarantees Float unary operands"),
                };
                if value.is_some_and(|value| !value.is_finite()) {
                    return Err(
                        self.with_call_chain(invalid_float(expression.span), expression.span)
                    );
                }
                Ok(Some(EvalValue::Scalar(EvalScalar::Float(value))))
            }
            TypedExprKind::Binary {
                operator,
                left,
                right,
            } => {
                self.charge_node()?;
                let left = self.evaluate_expression(left, constants, functions, values)?;
                let right_source_span = right.span;
                let right = self.evaluate_expression(right, constants, functions, values)?;
                if right.as_ref().and_then(EvalValue::as_float) == Some(0.0)
                    && *operator == BinaryOp::Divide
                {
                    let diagnostic = Diagnostic::error(
                        ErrorCode::ConstantDivisionByZero,
                        "compile-time division by zero",
                        DiagnosticLabel::new(right_source_span, "this divisor evaluates to zero"),
                    );
                    return Err(self.with_call_chain(diagnostic, right_source_span));
                }
                if expression.ty != Type::Float {
                    return Ok(Some(EvalValue::runtime()));
                }
                let (Some(left), Some(right)) = (left, right) else {
                    return Ok(None);
                };
                let (
                    EvalValue::Scalar(EvalScalar::Float(left)),
                    EvalValue::Scalar(EvalScalar::Float(right)),
                ) = (left, right)
                else {
                    panic!("type checking guarantees Float binary operands");
                };
                let value = match (left, right) {
                    (Some(left), Some(right)) => {
                        let value = match operator {
                            BinaryOp::Add => left + right,
                            BinaryOp::Subtract => left - right,
                            BinaryOp::Multiply => left * right,
                            BinaryOp::Divide => left / right,
                            BinaryOp::Less
                            | BinaryOp::LessEqual
                            | BinaryOp::Greater
                            | BinaryOp::GreaterEqual
                            | BinaryOp::EqualEqual
                            | BinaryOp::NotEqual
                            | BinaryOp::Xor
                            | BinaryOp::ShiftLeft
                            | BinaryOp::ShiftRight => {
                                panic!("extended binary operators do not produce Float")
                            }
                        };
                        if !value.is_finite() {
                            return Err(self
                                .with_call_chain(invalid_float(expression.span), expression.span));
                        }
                        Some(value)
                    }
                    _ => None,
                };
                Ok(Some(EvalValue::Scalar(EvalScalar::Float(value))))
            }
            TypedExprKind::Group(inner) => {
                self.charge_node()?;
                self.evaluate_expression(inner, constants, functions, values)
            }
            TypedExprKind::Block { bindings, result } => {
                self.charge_node()?;
                self.evaluate_block(bindings, result, constants, functions, values)
            }
            TypedExprKind::LiftFloatToSig(inner) => {
                self.charge_node()?;
                let value = self.evaluate_expression(inner, constants, functions, values)?;
                if let Some(value) = value.and_then(|value| value.as_float()) {
                    let converted = value as f32;
                    if !converted.is_finite() {
                        let diagnostic = invalid_lifted_float(expression.span);
                        return Err(self.with_call_chain(diagnostic, expression.span));
                    }
                    return Ok(Some(EvalValue::Sig(converted)));
                }
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::LiftFloatToSig64(inner) => {
                self.charge_node()?;
                let value = self.evaluate_expression(inner, constants, functions, values)?;
                if let Some(value) = value.and_then(|value| value.as_float()) {
                    return Ok(Some(EvalValue::Sig64(value)));
                }
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::Feedback {
                id, initial, body, ..
            } => {
                self.charge_node()?;
                let initial_span = initial.span;
                let initial_value =
                    self.evaluate_expression(initial, constants, functions, values)?;
                if expression.ty == Type::Sig
                    && let Some(value) = initial_value.and_then(|value| value.as_float())
                {
                    let converted = value as f32;
                    if !converted.is_finite() {
                        let diagnostic = invalid_lifted_float(initial_span);
                        return Err(self.with_call_chain(diagnostic, initial_span));
                    }
                }
                let previous = values.get(id).cloned();
                values.insert(*id, Some(EvalValue::runtime()));
                let result = self.evaluate_expression(body, constants, functions, values);
                if let Some(previous) = previous {
                    values.insert(*id, previous);
                } else {
                    values.remove(id);
                }
                result?;
                Ok(Some(EvalValue::runtime()))
            }
            TypedExprKind::RecordFeedback {
                id, initial, body, ..
            } => {
                self.charge_node()?;
                let initial_value =
                    self.evaluate_expression(initial, constants, functions, values)?;
                let previous = values.get(id).cloned();
                values.insert(*id, initial_value);
                let result = self.evaluate_expression(body, constants, functions, values);
                if let Some(previous) = previous {
                    values.insert(*id, previous);
                } else {
                    values.remove(id);
                }
                result
            }
            TypedExprKind::Step { output, next } => {
                self.charge_node()?;
                let output = self.evaluate_expression(output, constants, functions, values)?;
                self.evaluate_expression(next, constants, functions, values)?;
                Ok(output)
            }
            TypedExprKind::Record { .. }
            | TypedExprKind::Variant { .. }
            | TypedExprKind::FieldAccess { .. }
            | TypedExprKind::TimedFieldAccess { .. }
            | TypedExprKind::EventFieldAccess { .. }
            | TypedExprKind::Match { .. } => {
                self.evaluate_structured_expression(expression, constants, functions, values)
            }
        }
    }

    fn evaluate_structured_expression(
        &mut self,
        expression: &TypedExpr,
        constants: &Constants,
        functions: &[TypedFunction],
        values: &mut Values,
    ) -> Result<Option<EvalValue>, Diagnostic> {
        self.charge_node()?;
        match &expression.kind {
            TypedExprKind::Record { record, fields } => {
                let mut evaluated = Vec::with_capacity(fields.len());
                for field in fields {
                    let value =
                        self.evaluate_expression(&field.value, constants, functions, values)?;
                    evaluated.push((field.field, value));
                }
                Ok(Some(EvalValue::Record {
                    record: *record,
                    fields: evaluated,
                }))
            }
            TypedExprKind::Variant { variant, fields } => {
                let mut evaluated = Vec::with_capacity(fields.len());
                for field in fields {
                    let value =
                        self.evaluate_expression(&field.value, constants, functions, values)?;
                    evaluated.push((field.field, value));
                }
                Ok(Some(EvalValue::Variant {
                    variant: *variant,
                    fields: evaluated,
                }))
            }
            TypedExprKind::FieldAccess { target, field, .. } => {
                let target = self.evaluate_expression(target, constants, functions, values)?;
                let Some(target) = target else {
                    return Ok(None);
                };
                let EvalValue::Record { fields, .. } = target else {
                    return Ok(None);
                };
                Ok(fields
                    .into_iter()
                    .find(|(candidate, _)| candidate == field)
                    .and_then(|(_, value)| value))
            }
            TypedExprKind::TimedFieldAccess { target, field, .. } => {
                let target = self.evaluate_expression(target, constants, functions, values)?;
                let Some(EvalValue::Timed { at, payload }) = target else {
                    return Ok(None);
                };
                match field {
                    TimedField::At => Ok(Some(EvalValue::U64(at))),
                    TimedField::Payload => Ok(*payload),
                }
            }
            TypedExprKind::EventFieldAccess { target, .. } => {
                self.evaluate_expression(target, constants, functions, values)?;
                Ok(None)
            }
            TypedExprKind::Match { scrutinee, arms } => {
                let value = self.evaluate_expression(scrutinee, constants, functions, values)?;
                let Some(value) = value else {
                    return self
                        .evaluate_unknown_match_arms(arms, None, constants, functions, values);
                };
                if matches!(value, EvalValue::RuntimeVariant) {
                    return Ok(Some(EvalValue::runtime()));
                }

                for arm in arms {
                    let mut saved = Vec::new();
                    match bind_eval_pattern(&arm.pattern, Some(&value), values, &mut saved) {
                        EvalPatternMatch::Match => {
                            let result =
                                self.evaluate_expression(&arm.body, constants, functions, values);
                            restore_eval_values(values, saved);
                            return result;
                        }
                        EvalPatternMatch::Mismatch => restore_eval_values(values, saved),
                        EvalPatternMatch::Unknown => {
                            restore_eval_values(values, saved);
                            return self.evaluate_unknown_match_arms(
                                arms,
                                Some(&value),
                                constants,
                                functions,
                                values,
                            );
                        }
                    }
                }
                panic!("an exhaustive match must select an arm")
            }
            _ => unreachable!("structured evaluator received a primitive expression"),
        }
    }

    fn evaluate_unknown_match_arms(
        &mut self,
        arms: &[TypedMatchArm],
        value: Option<&EvalValue>,
        constants: &Constants,
        functions: &[TypedFunction],
        values: &mut Values,
    ) -> Result<Option<EvalValue>, Diagnostic> {
        for arm in arms {
            let mut saved = Vec::new();
            let matched = bind_eval_pattern(&arm.pattern, value, values, &mut saved);
            if matched == EvalPatternMatch::Mismatch {
                restore_eval_values(values, saved);
                continue;
            }
            let result = self.evaluate_expression(&arm.body, constants, functions, values);
            restore_eval_values(values, saved);
            result?;
        }
        Ok(None)
    }

    fn evaluate_block(
        &mut self,
        bindings: &[TypedBinding],
        result: &TypedExpr,
        constants: &Constants,
        functions: &[TypedFunction],
        values: &mut Values,
    ) -> Result<Option<EvalValue>, Diagnostic> {
        let mut saved = Vec::with_capacity(bindings.len());
        let result = (|| {
            for binding in bindings {
                let value =
                    self.evaluate_expression(&binding.value, constants, functions, values)?;
                saved.push((binding.id, values.get(&binding.id).cloned()));
                values.insert(binding.id, value);
            }
            self.evaluate_expression(result, constants, functions, values)
        })();

        for (id, previous) in saved.into_iter().rev() {
            if let Some(previous) = previous {
                values.insert(id, previous);
            } else {
                values.remove(&id);
            }
        }
        result
    }

    fn evaluate_function_call(
        &mut self,
        expression: &TypedExpr,
        function: super::FunctionId,
        arguments: &[TypedExpr],
        constants: &Constants,
        functions: &[TypedFunction],
        values: &mut Values,
    ) -> Result<Option<EvalValue>, Diagnostic> {
        if self.call_depth >= self.limits.max_call_depth {
            let diagnostic = Diagnostic::error(
                ErrorCode::FunctionExpansionLimit,
                "function call depth limit exceeded",
                DiagnosticLabel::new(
                    expression.span,
                    format!(
                        "this call exceeds the configured maximum depth of {}",
                        self.limits.max_call_depth
                    ),
                ),
            );
            return Err(self.with_call_chain(diagnostic, expression.span));
        }

        let is_root = self.expansion_root.is_none();
        if is_root {
            self.expansion_root = Some(expression.span);
        }
        self.call_depth += 1;

        let definition = functions
            .get(function.index())
            .expect("a resolved function must have a typed definition");
        let mut saved = Vec::with_capacity(arguments.len());
        let mut saved_lambdas = Vec::with_capacity(arguments.len());
        let result = (|| {
            for (argument, parameter) in arguments.iter().zip(&definition.parameters) {
                let value = self.evaluate_expression(argument, constants, functions, values)?;
                saved.push((parameter.id, values.get(&parameter.id).cloned()));
                values.insert(parameter.id, value);
                saved_lambdas.push((
                    parameter.id,
                    self.inline_lambdas.get(&parameter.id).cloned(),
                ));
                if let TypedExprKind::InlineFunction(reducer) = &argument.kind {
                    self.inline_lambdas.insert(parameter.id, reducer.clone());
                } else {
                    self.inline_lambdas.remove(&parameter.id);
                }
            }

            self.call_stack.push(expression.span);
            let result = self.evaluate_expression(&definition.body, constants, functions, values);
            self.call_stack.pop();
            result
        })();

        for (id, previous) in saved.into_iter().rev() {
            if let Some(previous) = previous {
                values.insert(id, previous);
            } else {
                values.remove(&id);
            }
        }
        for (id, previous) in saved_lambdas.into_iter().rev() {
            if let Some(previous) = previous {
                self.inline_lambdas.insert(id, previous);
            } else {
                self.inline_lambdas.remove(&id);
            }
        }
        self.call_depth -= 1;
        if is_root {
            self.expansion_root = None;
        }
        result
    }

    fn charge_node(&mut self) -> Result<(), Diagnostic> {
        if self.call_depth == 0 {
            return Ok(());
        }
        if self.expanded_nodes >= self.limits.max_expanded_nodes {
            let primary = self
                .expansion_root
                .expect("an active expansion must have a root call");
            let diagnostic = Diagnostic::error(
                ErrorCode::FunctionExpansionLimit,
                "function expansion node limit exceeded",
                DiagnosticLabel::new(
                    primary,
                    format!(
                        "this call exceeds the configured maximum of {} expanded expression visits",
                        self.limits.max_expanded_nodes
                    ),
                ),
            );
            return Err(self.with_call_chain(diagnostic, primary));
        }

        self.expanded_nodes += 1;
        Ok(())
    }

    fn with_call_chain(&self, mut diagnostic: Diagnostic, primary: SourceSpan) -> Diagnostic {
        for &call_span in self.call_stack.iter().rev() {
            if call_span == primary {
                continue;
            }
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                call_span,
                "inlined from this function call",
            ));
        }
        diagnostic
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EvalPatternMatch {
    Match,
    Mismatch,
    Unknown,
}

fn bind_eval_pattern(
    pattern: &TypedPattern,
    value: Option<&EvalValue>,
    values: &mut Values,
    saved: &mut Vec<(BindingId, Option<Option<EvalValue>>)>,
) -> EvalPatternMatch {
    match &pattern.kind {
        TypedPatternKind::Wildcard => EvalPatternMatch::Match,
        TypedPatternKind::Binding { id, .. } => {
            saved.push((*id, values.get(id).cloned()));
            values.insert(*id, value.cloned());
            EvalPatternMatch::Match
        }
        TypedPatternKind::OptionNone => match value {
            None => EvalPatternMatch::Unknown,
            Some(EvalValue::Option { some: false, .. }) => EvalPatternMatch::Match,
            _ => EvalPatternMatch::Mismatch,
        },
        TypedPatternKind::OptionSome(pattern) => match value {
            None => {
                let matched = bind_eval_pattern(pattern, None, values, saved);
                debug_assert_ne!(matched, EvalPatternMatch::Mismatch);
                EvalPatternMatch::Unknown
            }
            Some(EvalValue::Option {
                some: true,
                payload,
            }) => bind_eval_pattern(pattern, payload.as_ref().as_ref(), values, saved),
            _ => EvalPatternMatch::Mismatch,
        },
        TypedPatternKind::Record {
            record: expected,
            fields: patterns,
        } => {
            let fields = match value {
                None => {
                    bind_unknown_pattern_fields(patterns, values, saved);
                    return EvalPatternMatch::Unknown;
                }
                Some(EvalValue::Record { record, fields }) if record == expected => fields,
                _ => return EvalPatternMatch::Mismatch,
            };
            bind_known_pattern_fields(patterns, fields, values, saved)
        }
        TypedPatternKind::Variant {
            variant: expected,
            fields: patterns,
        } => {
            let fields = match value {
                None => {
                    bind_unknown_pattern_fields(patterns, values, saved);
                    return EvalPatternMatch::Unknown;
                }
                Some(EvalValue::Variant { variant, fields }) if variant == expected => fields,
                _ => return EvalPatternMatch::Mismatch,
            };
            bind_known_pattern_fields(patterns, fields, values, saved)
        }
    }
}

fn bind_known_pattern_fields(
    patterns: &[TypedFieldPattern],
    fields: &[(FieldId, Option<EvalValue>)],
    values: &mut Values,
    saved: &mut Vec<(BindingId, Option<Option<EvalValue>>)>,
) -> EvalPatternMatch {
    let mut result = EvalPatternMatch::Match;
    for pattern in patterns {
        let field_value = fields
            .iter()
            .find(|(id, _)| id == &pattern.field)
            .and_then(|(_, value)| value.as_ref());
        match bind_eval_pattern(&pattern.pattern, field_value, values, saved) {
            EvalPatternMatch::Match => {}
            EvalPatternMatch::Mismatch => return EvalPatternMatch::Mismatch,
            EvalPatternMatch::Unknown => result = EvalPatternMatch::Unknown,
        }
    }
    result
}

fn bind_unknown_pattern_fields(
    patterns: &[TypedFieldPattern],
    values: &mut Values,
    saved: &mut Vec<(BindingId, Option<Option<EvalValue>>)>,
) {
    for pattern in patterns {
        let matched = bind_eval_pattern(&pattern.pattern, None, values, saved);
        debug_assert_ne!(matched, EvalPatternMatch::Mismatch);
    }
}

fn restore_eval_values(values: &mut Values, saved: Vec<(BindingId, Option<Option<EvalValue>>)>) {
    for (id, previous) in saved.into_iter().rev() {
        if let Some(previous) = previous {
            values.insert(id, previous);
        } else {
            values.remove(&id);
        }
    }
}

pub(crate) fn checked_delay_frames(
    span: SourceSpan,
    seconds: f64,
    sample_rate: u32,
) -> Result<usize, Diagnostic> {
    if !seconds.is_finite() {
        return Err(invalid_float(span));
    }

    if seconds <= 0.0 {
        return Err(invalid_delay(span));
    }

    let scaled = seconds * f64::from(sample_rate);
    if !scaled.is_finite() {
        return Err(delay_overflow(span));
    }

    let rounded = scaled.round();
    if rounded == 0.0 {
        return Err(invalid_delay(span));
    }

    let upper_exclusive = 2.0_f64.powi(usize::BITS as i32);
    if rounded >= upper_exclusive {
        return Err(delay_overflow(span));
    }

    Ok(rounded as usize)
}

fn validate_noise_seed(span: SourceSpan, seed: Option<f64>) -> Result<(), Diagnostic> {
    let Some(seed) = seed else {
        return Ok(());
    };

    if !seed.is_finite() {
        return Err(invalid_float(span));
    }

    let in_range = (0.0..=9_007_199_254_740_991.0).contains(&seed);
    let is_integer = seed.fract() == 0.0;

    if !in_range || !is_integer {
        return Err(Diagnostic::error(
            ErrorCode::InvalidNoiseSeed,
            "invalid noise seed",
            DiagnosticLabel::new(
                span,
                "expected compile-time integer in 0..=9007199254740991 (2^53 - 1)",
            ),
        ));
    }

    Ok(())
}

fn invalid_float(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::InvalidFloat,
        "compile-time `Float` must be finite",
        DiagnosticLabel::new(span, "this expression evaluates to NaN or infinity"),
    )
}

fn invalid_delay(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::InvalidDelay,
        "invalid delay duration",
        DiagnosticLabel::new(span, "expected positive seconds that round to at one frame"),
    )
}

fn delay_overflow(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::RenderOverflow,
        "delay duration exceeds frame-count limits",
        DiagnosticLabel::new(
            span,
            "seconds multiplied by sample rate overflow the supported usize range",
        ),
    )
}

fn invalid_lifted_float(span: SourceSpan) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::InvalidFloat,
        "`Float` value is too large for `Sig`",
        DiagnosticLabel::new(
            span,
            "converting this expression to `f32` produces infinity",
        ),
    )
}

fn check_render(
    render: &RenderDecl,
    sample_rate: u32,
    channels: u64,
) -> Result<TypedRender, Diagnostic> {
    let mut duration_seconds = match render.duration.unit {
        crate::syntax::DurationUnit::Seconds => render.duration.value,
        crate::syntax::DurationUnit::Milliseconds => render.duration.value / 1_000.0,
    };
    if render.negative {
        duration_seconds = -duration_seconds;
    }

    if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
        return Err(invalid_duration(render, sample_rate));
    }

    let scaled = duration_seconds * f64::from(sample_rate);
    if !scaled.is_finite() {
        return Err(render_overflow(render));
    }

    let rounded = scaled.round();
    if rounded == 0.0 {
        return Err(invalid_duration(render, sample_rate));
    }

    let max_wav_frames = (u32::MAX as u64 - 36) / (2 * channels);
    if rounded >= 18_446_744_073_709_551_616.0 || rounded > max_wav_frames as f64 {
        return Err(render_overflow(render));
    }

    Ok(TypedRender {
        duration: render.duration.clone(),
        duration_seconds,
        render_samples: rounded as u64,
        span: render.span,
    })
}

fn invalid_duration(render: &RenderDecl, sample_rate: u32) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::InvalidDuration,
        "invalid render duration",
        DiagnosticLabel::new(
            render.duration.span,
            format!(
                "expected a finite, positive duration that rounds to at least one sample at {sample_rate} Hz"
            ),
        ),
    )
}

fn render_overflow(render: &RenderDecl) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::RenderOverflow,
        "render duration exceeds WAV size limits",
        DiagnosticLabel::new(
            render.duration.span,
            "sample count or RIFF/PCM size overflows its supported integer range",
        ),
    )
}
