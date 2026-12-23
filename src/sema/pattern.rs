use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode,
    syntax::{Identifier, TypeAnnotation, TypeName},
};

use super::{
    FieldId, OptionTypeId, PatternLimits, SymbolStorage, Type, TypeId, TypedFieldDecl,
    TypedMatchArm, TypedPattern, TypedPatternKind, VariantId,
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Constructor {
    Record(TypeId),
    Variant(VariantId),
    OptionNone,
    OptionSome(OptionTypeId),
}

struct ConstructorInfo {
    name: String,
    fields: Vec<TypedFieldDecl>,
}

struct Analyzer<'a> {
    symbols: &'a SymbolStorage,
    remaining: usize,
    match_span: crate::SourceSpan,
}

pub(crate) fn analyze_match(
    match_span: crate::SourceSpan,
    scrutinee: Type,
    arms: &[TypedMatchArm],
    symbols: &SymbolStorage,
    limits: PatternLimits,
) -> Result<(), Diagnostic> {
    let mut analyzer = Analyzer {
        symbols,
        remaining: limits.max_analysis_steps,
        match_span,
    };
    let mut previous = Vec::new();

    for (index, arm) in arms.iter().enumerate() {
        let row = vec![arm.pattern.clone()];
        if index > 0 && analyzer.useful(&previous, &row, &[scrutinee])?.is_none() {
            return Err(Diagnostic::error(
                ErrorCode::UnreachablePattern,
                "unreachable pattern",
                DiagnosticLabel::new(arm.pattern.span, "previous arms already cover this pattern"),
            ));
        }
        previous.push(row);
    }

    if arms.len() == 1
        && matches!(
            arms[0].pattern.kind,
            TypedPatternKind::Wildcard | TypedPatternKind::Binding { .. }
        )
    {
        analyzer.charge(1)?;
        return Ok(());
    }

    let wildcard = TypedPattern {
        kind: TypedPatternKind::Wildcard,
        ty: scrutinee,
        span: match_span,
    };
    if let Some(witness) = analyzer.useful(&previous, &[wildcard], &[scrutinee])? {
        return Err(Diagnostic::error(
            ErrorCode::NonExhaustiveMatch,
            "non-exhaustive match",
            DiagnosticLabel::new(match_span, "at least one constructor is not covered"),
        )
        .with_note(format!("uncovered pattern: {}", witness.join(" | "))));
    }

    Ok(())
}

impl Analyzer<'_> {
    fn useful(
        &mut self,
        rows: &[Vec<TypedPattern>],
        query: &[TypedPattern],
        types: &[Type],
    ) -> Result<Option<Vec<String>>, Diagnostic> {
        let cells = self.matrix_cells(rows.len(), query.len(), types.len())?;
        self.charge(cells)?;
        self.useful_charged(rows, query, types)
    }

    fn useful_charged(
        &mut self,
        rows: &[Vec<TypedPattern>],
        query: &[TypedPattern],
        types: &[Type],
    ) -> Result<Option<Vec<String>>, Diagnostic> {
        if rows.is_empty() {
            return Ok(Some(self.default_row(types)));
        }
        if query.is_empty() {
            return Ok(None);
        }

        let first_type = types[0];
        if matches!(
            first_type,
            Type::Float | Type::Sig | Type::Sig64 | Type::U64 | Type::Bool | Type::Stereo
        ) {
            let cells = self.matrix_cells(rows.len(), query.len() - 1, types.len() - 1)?;
            self.charge(cells)?;
            let rows = rows.iter().map(|row| row[1..].to_vec()).collect::<Vec<_>>();
            return self.useful_charged(&rows, &query[1..], &types[1..]);
        }

        if let Some(constructor) = constructor_of(&query[0]) {
            let field_count = self.constructor_field_count(constructor);
            self.charge_specialized(rows, query, types, constructor, field_count)?;
            let info = self.constructor_info(constructor);
            let specialized_rows = self.specialize(rows, constructor, &info);
            let specialized_query = self
                .specialize_row(query, constructor, &info)
                .expect("constructor query always specializes");
            let nested_types = self.nested_types(&info, &types[1..]);
            let witness =
                self.useful_charged(&specialized_rows, &specialized_query, &nested_types)?;
            return Ok(witness.map(|witness| self.combine(constructor, &info, witness)));
        }

        for index in 0..self.constructor_count(first_type) {
            let constructor = self.constructor_at(first_type, index);
            let field_count = self.constructor_field_count(constructor);
            self.charge_specialized(rows, query, types, constructor, field_count)?;
            let info = self.constructor_info(constructor);
            let specialized_rows = self.specialize(rows, constructor, &info);
            let specialized_query = self
                .specialize_row(query, constructor, &info)
                .expect("constructor query always specializes");
            let nested_types = self.nested_types(&info, &types[1..]);
            if let Some(witness) =
                self.useful_charged(&specialized_rows, &specialized_query, &nested_types)?
            {
                return Ok(Some(self.combine(constructor, &info, witness)));
            }
        }

        Ok(None)
    }

    fn charge_specialized(
        &mut self,
        rows: &[Vec<TypedPattern>],
        query: &[TypedPattern],
        types: &[Type],
        constructor: Constructor,
        field_count: usize,
    ) -> Result<(), Diagnostic> {
        let row_count = rows
            .iter()
            .filter(|row| pattern_matches_constructor(&row[0], constructor))
            .count();
        let column_count = field_count + types.len() - 1;
        let query_len = field_count + query.len() - 1;
        let cells = self.matrix_cells(row_count, query_len, column_count)?;
        self.charge(cells)
    }

    fn matrix_cells(&self, rows: usize, query: usize, columns: usize) -> Result<usize, Diagnostic> {
        rows.checked_mul(columns)
            .and_then(|cells| cells.checked_add(query))
            .ok_or_else(|| self.limit_error())
    }

    fn specialize(
        &self,
        rows: &[Vec<TypedPattern>],
        constructor: Constructor,
        info: &ConstructorInfo,
    ) -> Vec<Vec<TypedPattern>> {
        rows.iter()
            .filter_map(|row| self.specialize_row(row, constructor, info))
            .collect()
    }

    fn specialize_row(
        &self,
        row: &[TypedPattern],
        constructor: Constructor,
        info: &ConstructorInfo,
    ) -> Option<Vec<TypedPattern>> {
        let first = &row[0];
        let mut result = match &first.kind {
            TypedPatternKind::Wildcard | TypedPatternKind::Binding { .. } => info
                .fields
                .iter()
                .map(|field| TypedPattern {
                    kind: TypedPatternKind::Wildcard,
                    ty: field.ty,
                    span: first.span,
                })
                .collect(),
            TypedPatternKind::Record { record, fields } => {
                if Constructor::Record(*record) != constructor {
                    return None;
                }
                self.order_patterns(fields, &info.fields)
            }
            TypedPatternKind::Variant { variant, fields } => {
                if Constructor::Variant(*variant) != constructor {
                    return None;
                }
                self.order_patterns(fields, &info.fields)
            }
            TypedPatternKind::OptionNone => {
                if constructor != Constructor::OptionNone {
                    return None;
                }
                Vec::new()
            }
            TypedPatternKind::OptionSome(pattern) => {
                if !matches!(constructor, Constructor::OptionSome(_)) {
                    return None;
                }
                vec![(**pattern).clone()]
            }
        };
        result.extend_from_slice(&row[1..]);
        Some(result)
    }

    fn order_patterns(
        &self,
        patterns: &[super::TypedFieldPattern],
        fields: &[TypedFieldDecl],
    ) -> Vec<TypedPattern> {
        fields
            .iter()
            .map(|declaration| {
                patterns
                    .iter()
                    .find(|pattern| pattern.field == declaration.id)
                    .expect("exact field checking guarantees every pattern field")
                    .pattern
                    .clone()
            })
            .collect()
    }

    fn nested_types(&self, info: &ConstructorInfo, rest: &[Type]) -> Vec<Type> {
        info.fields
            .iter()
            .map(|field| field.ty)
            .chain(rest.iter().copied())
            .collect()
    }

    fn combine(
        &self,
        constructor: Constructor,
        info: &ConstructorInfo,
        witness: Vec<String>,
    ) -> Vec<String> {
        let payload = witness[..info.fields.len()].to_vec();
        let mut result = Vec::with_capacity(witness.len() + 1);
        if matches!(constructor, Constructor::OptionSome(_)) {
            result.push(format!("Some({})", payload[0]));
        } else if info.fields.is_empty() {
            result.push(info.name.clone());
        } else {
            let fields = info
                .fields
                .iter()
                .zip(payload)
                .map(|(field, pattern)| format!("{}: {pattern}", field.name.name))
                .collect::<Vec<_>>()
                .join(", ");
            result.push(format!("{} {{ {fields} }}", info.name));
        }
        result.extend_from_slice(&witness[info.fields.len()..]);
        result
    }

    fn default_row(&self, types: &[Type]) -> Vec<String> {
        types.iter().map(|ty| self.default_pattern(*ty)).collect()
    }

    fn default_pattern(&self, ty: Type) -> String {
        match ty {
            Type::Record(record) => {
                let info = self.constructor_info(Constructor::Record(record));
                let fields = vec!["_".to_string(); info.fields.len()];
                self.combine(Constructor::Record(record), &info, fields)
                    .join(" | ")
            }
            Type::Variant(variant) => {
                let declaration = self
                    .symbols
                    .get_type(variant)
                    .expect("a variant type must have a stored declaration");
                let super::TypedTypeDeclKind::Variant(variants) = &declaration.kind else {
                    unreachable!("variant type must contain variants")
                };
                let first = variants.first().expect("variant types must be non-empty");
                let constructor = Constructor::Variant(first.id);
                let info = self.constructor_info(constructor);
                let fields = vec!["_".to_string(); info.fields.len()];
                self.combine(constructor, &info, fields).join(" | ")
            }
            Type::Option(_) => self
                .combine(
                    Constructor::OptionNone,
                    &self.constructor_info(Constructor::OptionNone),
                    Vec::new(),
                )
                .join(" | "),
            _ => "_".to_string(),
        }
    }

    fn constructor_count(&self, ty: Type) -> usize {
        match ty {
            Type::Record(_) => 1,
            Type::Variant(variant) => {
                let declaration = self
                    .symbols
                    .get_type(variant)
                    .expect("a variant type must have a stored declaration");
                let super::TypedTypeDeclKind::Variant(variants) = &declaration.kind else {
                    unreachable!("variant type must contain variants")
                };
                variants.len()
            }
            Type::Option(_) => 2,
            _ => 0,
        }
    }

    fn constructor_at(&self, ty: Type, index: usize) -> Constructor {
        match ty {
            Type::Record(record) => {
                assert_eq!(index, 0, "a record has exactly one constructor");
                Constructor::Record(record)
            }
            Type::Variant(variant) => {
                let declaration = self
                    .symbols
                    .get_type(variant)
                    .expect("a variant type must have a stored declaration");
                let super::TypedTypeDeclKind::Variant(variants) = &declaration.kind else {
                    unreachable!("variant type must contain variants")
                };
                Constructor::Variant(variants[index].id)
            }
            Type::Option(_) if index == 0 => Constructor::OptionNone,
            Type::Option(id) if index == 1 => Constructor::OptionSome(id),
            _ => panic!("primitive types have no pattern constructors"),
        }
    }

    fn constructor_field_count(&self, constructor: Constructor) -> usize {
        match constructor {
            Constructor::Record(record) => {
                let declaration = self
                    .symbols
                    .get_type(record)
                    .expect("a record constructor must have a stored declaration");
                let super::TypedTypeDeclKind::Record(fields) = &declaration.kind else {
                    unreachable!("record constructor must belong to a record")
                };
                fields.len()
            }
            Constructor::Variant(variant) => {
                let declaration = self
                    .symbols
                    .get_variant(variant)
                    .expect("a variant constructor must have a stored declaration");
                declaration.fields.as_ref().map_or(0, Vec::len)
            }
            Constructor::OptionNone => 0,
            Constructor::OptionSome(_) => 1,
        }
    }

    fn constructor_info(&self, constructor: Constructor) -> ConstructorInfo {
        match constructor {
            Constructor::Record(record) => {
                let declaration = self
                    .symbols
                    .get_type(record)
                    .expect("a record constructor must have a stored declaration");
                let super::TypedTypeDeclKind::Record(fields) = &declaration.kind else {
                    unreachable!("record constructor must belong to a record")
                };
                ConstructorInfo {
                    name: declaration.name.name.clone(),
                    fields: fields.clone(),
                }
            }
            Constructor::Variant(variant) => {
                let declaration = self
                    .symbols
                    .get_variant(variant)
                    .expect("a variant constructor must have a stored declaration");
                ConstructorInfo {
                    name: declaration.name.name.clone(),
                    fields: declaration.fields.clone().unwrap_or_default(),
                }
            }
            Constructor::OptionNone => ConstructorInfo {
                name: "None".to_string(),
                fields: Vec::new(),
            },
            Constructor::OptionSome(id) => {
                let payload = self.symbols.option(id).expect("interned Option").payload;
                ConstructorInfo {
                    name: "Some".to_string(),
                    fields: vec![TypedFieldDecl {
                        id: FieldId::new(usize::MAX),
                        name: Identifier::new("payload", self.match_span),
                        annotation: TypeAnnotation {
                            kind: TypeName::Bool,
                            span: self.match_span,
                        },
                        ty: payload,
                        span: self.match_span,
                    }],
                }
            }
        }
    }

    fn charge(&mut self, cells: usize) -> Result<(), Diagnostic> {
        if cells > self.remaining {
            return Err(self.limit_error());
        }
        self.remaining -= cells;
        Ok(())
    }

    fn limit_error(&self) -> Diagnostic {
        Diagnostic::error(
            ErrorCode::PatternAnalysisLimit,
            "pattern analysis step limit exceeded",
            DiagnosticLabel::new(
                self.match_span,
                "this match requires too many analysis steps",
            ),
        )
    }
}

fn pattern_matches_constructor(pattern: &TypedPattern, constructor: Constructor) -> bool {
    match &pattern.kind {
        TypedPatternKind::Wildcard | TypedPatternKind::Binding { .. } => true,
        TypedPatternKind::Record { record, .. } => Constructor::Record(*record) == constructor,
        TypedPatternKind::Variant { variant, .. } => Constructor::Variant(*variant) == constructor,
        TypedPatternKind::OptionNone => constructor == Constructor::OptionNone,
        TypedPatternKind::OptionSome(_) => matches!(constructor, Constructor::OptionSome(_)),
    }
}

fn constructor_of(pattern: &TypedPattern) -> Option<Constructor> {
    match &pattern.kind {
        TypedPatternKind::Record { record, .. } => Some(Constructor::Record(*record)),
        TypedPatternKind::Variant { variant, .. } => Some(Constructor::Variant(*variant)),
        TypedPatternKind::OptionNone => Some(Constructor::OptionNone),
        TypedPatternKind::OptionSome(_) => match pattern.ty {
            Type::Option(id) => Some(Constructor::OptionSome(id)),
            _ => None,
        },
        TypedPatternKind::Wildcard | TypedPatternKind::Binding { .. } => None,
    }
}
