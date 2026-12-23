use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode,
    source::{SourceId, SourceSpan},
    syntax::{
        BinaryOp, DurationLiteral, EventDecl, EventDirection, Expr, ExprKind, FieldDecl,
        FieldPattern, FieldValue, FunctionDecl, GenericParameter, GenericParameterKind, Identifier,
        ImportDecl, LetDecl, MatchArm, Module, ModuleKind, ModulePathLiteral, ModuleTopDecl,
        Parameter, Pattern, PatternKind, RenderDecl, TokenKind, TopDecl, TypeAnnotation,
        TypeArgument, TypeArgumentKind, TypeDecl, TypeDeclKind, TypeName, UnaryOp, VariantDecl,
    },
};

use super::{Lexer, Program, Token, lexer::DEFAULT_MAX_TOKENS};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParserConfig {
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_tokens: usize,
}

impl Default for ParserConfig {
    fn default() -> Self {
        Self {
            max_depth: 128,
            max_nodes: 10_000,
            max_tokens: DEFAULT_MAX_TOKENS,
        }
    }
}

pub fn parse(source: &str, source_id: SourceId) -> Result<Program, Diagnostic> {
    parse_with_config(source, source_id, ParserConfig::default())
}

pub fn parse_with_config(
    source: &str,
    source_id: SourceId,
    config: ParserConfig,
) -> Result<Program, Diagnostic> {
    let tokens = Lexer::new(source, source_id)
        .with_max_tokens(config.max_tokens)
        .tokenize()?;
    parse_tokens_with_config(&tokens, source_id, config)
}

pub fn parse_module(
    source: &str,
    source_id: SourceId,
    kind: ModuleKind,
) -> Result<Module, Diagnostic> {
    parse_module_with_config(source, source_id, kind, ParserConfig::default())
}

pub fn parse_module_with_config(
    source: &str,
    source_id: SourceId,
    kind: ModuleKind,
    config: ParserConfig,
) -> Result<Module, Diagnostic> {
    let tokens = Lexer::new(source, source_id)
        .with_max_tokens(config.max_tokens)
        .tokenize()?;
    let token_count = tokens.len();
    let mut parser = Parser::new(&tokens, source_id, config);
    parser.allow_qualified_names = true;
    let mut module = parser.parse_module(kind)?;
    module.token_count = token_count;
    module.node_count = parser.nodes;
    Ok(module)
}

pub fn parse_tokens(tokens: &[Token], source_id: SourceId) -> Result<Program, Diagnostic> {
    parse_tokens_with_config(tokens, source_id, ParserConfig::default())
}

pub fn parse_tokens_with_config(
    tokens: &[Token],
    source_id: SourceId,
    config: ParserConfig,
) -> Result<Program, Diagnostic> {
    let mut parser = Parser::new(tokens, source_id, config);
    parser.allow_qualified_names = true;
    parser.parse_program()
}

fn is_constructor_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
}

fn is_binding_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_lowercase() || ch == '_')
}

pub struct Parser<'tokens> {
    tokens: &'tokens [Token],
    source_id: SourceId,
    current: usize,
    expression_depth: usize,
    nodes: usize,
    allow_qualified_names: bool,
    allow_constructor: bool,
    allow_duration: bool,
    pending_angle_closers: usize,
    pending_angle_span: Option<SourceSpan>,
    config: ParserConfig,
}

impl<'tokens> Parser<'tokens> {
    pub const fn new(tokens: &'tokens [Token], source_id: SourceId, config: ParserConfig) -> Self {
        Self {
            tokens,
            source_id,
            current: 0,
            expression_depth: 0,
            nodes: 0,
            allow_qualified_names: false,
            allow_constructor: true,
            allow_duration: false,
            pending_angle_closers: 0,
            pending_angle_span: None,
            config,
        }
    }

    fn parse_module(&mut self, kind: ModuleKind) -> Result<Module, Diagnostic> {
        if let Some(token) = self
            .tokens
            .iter()
            .find(|token| token.span.source() != self.source_id)
        {
            return Err(self.unexpected_token(Some(token), Some("tokens from the expected source")));
        }

        let mut imports = Vec::new();
        while matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Use)) {
            imports.push(self.parse_import_decl()?);
        }

        let mut declarations = Vec::new();
        while matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Let | TokenKind::Export | TokenKind::Type | TokenKind::Event)
        ) {
            declarations.push(self.parse_module_top_decl()?);
        }

        if kind == ModuleKind::Library {
            if let Some(token) = self.peek()
                && token.kind == TokenKind::Render
            {
                return Err(Diagnostic::error(
                    ErrorCode::MissingOrMisplacedRender,
                    "library module cannot contain a render declaration",
                    DiagnosticLabel::new(token.span, "render is allowed only in the entry module"),
                ));
            }
            if !self.is_at_end() {
                return Err(self.unexpected_token(
                    self.peek(),
                    Some("an import, declaration, or end of the library module"),
                ));
            }
            let start_span = imports
                .first()
                .map(|import| import.span)
                .or_else(|| declarations.first().map(|declaration| declaration.span))
                .unwrap_or_else(|| self.eof_span());
            let end_span = declarations
                .last()
                .map_or(start_span, |declaration| declaration.span);
            return Ok(Module {
                imports,
                declarations,
                render: None,
                span: self.span_between(start_span, end_span)?,
                token_count: 0,
                node_count: 0,
            });
        }

        if self.is_at_end() {
            return Err(Diagnostic::error(
                ErrorCode::MissingOrMisplacedRender,
                "missing render declaration",
                DiagnosticLabel::new(
                    self.eof_span(),
                    "expected a render declaration at the end of the entry module",
                ),
            ));
        }
        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Render)
        ) {
            return Err(self.unexpected_token(
                self.peek(),
                Some("an import, declaration, or render declaration"),
            ));
        }

        let render_keyword_span = self.span_here();
        let render = self.parse_render_decl()?;
        if let Some(token) = self.peek()
            && token.kind != TokenKind::Eof
        {
            return Err(Diagnostic::error(
                ErrorCode::MissingOrMisplacedRender,
                "render declaration must be the last declaration",
                DiagnosticLabel::new(
                    render_keyword_span,
                    "this render is followed by another declaration",
                ),
            )
            .with_secondary(DiagnosticLabel::new(
                token.span,
                "move this declaration before the render declaration",
            )));
        }

        let mut first_out: Option<SourceSpan> = None;
        for declaration in &declarations {
            let TopDecl::Let(binding) = &declaration.declaration else {
                continue;
            };
            if binding.name.name != "out" {
                continue;
            }
            if let Some(first_out) = first_out {
                return Err(Diagnostic::error(
                    ErrorCode::MultipleOutputs,
                    "multiple out bindings",
                    DiagnosticLabel::new(binding.name.span, "the second out binding is here"),
                )
                .with_secondary(DiagnosticLabel::new(
                    first_out,
                    "the first out binding is here",
                )));
            }
            first_out = Some(binding.name.span);
        }
        if first_out.is_none() {
            return Err(Diagnostic::error(
                ErrorCode::MissingOutput,
                "missing out binding",
                DiagnosticLabel::new(
                    render_keyword_span,
                    "the entry module must contain exactly one out binding",
                ),
            ));
        }

        let start_span = imports
            .first()
            .map(|import| import.span)
            .or_else(|| declarations.first().map(|declaration| declaration.span))
            .unwrap_or(render_keyword_span);
        let span = self.span_between(start_span, render.span)?;
        Ok(Module {
            imports,
            declarations,
            render: Some(render),
            span,
            token_count: 0,
            node_count: 0,
        })
    }

    fn parse_import_decl(&mut self) -> Result<ImportDecl, Diagnostic> {
        self.count_declaration()?;
        let keyword = self.expect(TokenKind::Use)?;
        let path = match self.peek() {
            Some(Token {
                kind: TokenKind::ModulePath(value),
                span,
            }) => {
                let path = ModulePathLiteral {
                    value: value.clone(),
                    span: *span,
                };
                self.advance();
                path
            }
            _ => {
                return Err(self.unexpected_token(self.peek(), Some("a quoted module path")));
            }
        };
        self.expect(TokenKind::As)?;
        let alias = self.expect_identifier()?;
        let semicolon = self.expect_semicolon()?;
        let span = self.span_between(keyword.span, semicolon.span)?;
        Ok(ImportDecl { path, alias, span })
    }

    fn parse_module_top_decl(&mut self) -> Result<ModuleTopDecl, Diagnostic> {
        let export = if matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Export)
        ) {
            self.advance().map(|token| token.span)
        } else {
            None
        };
        if export.is_some()
            && !matches!(
                self.peek().map(|token| &token.kind),
                Some(TokenKind::Let | TokenKind::Type)
            )
        {
            return Err(self.unexpected_token(
                self.tokens.get(self.current - 1),
                Some("`let` or `type` after `export`"),
            ));
        }
        let declaration = self.parse_top_decl()?;
        let span = self.span_between(
            export.unwrap_or_else(|| declaration.span()),
            declaration.span(),
        )?;
        Ok(ModuleTopDecl {
            exported: export.is_some(),
            declaration,
            span,
        })
    }

    pub fn parse_program(&mut self) -> Result<Program, Diagnostic> {
        if let Some(token) = self
            .tokens
            .iter()
            .find(|token| token.span.source() != self.source_id)
        {
            return Err(self.unexpected_token(Some(token), Some("tokens from the expected source")));
        }

        let mut declarations = Vec::new();

        while matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Let | TokenKind::Type | TokenKind::Event)
        ) {
            declarations.push(self.parse_top_decl()?);
        }

        if self.is_at_end() {
            return Err(Diagnostic::error(
                ErrorCode::MissingOrMisplacedRender,
                "missing render declaration",
                DiagnosticLabel::new(
                    self.eof_span(),
                    "expected a render declaration at the end of the program",
                ),
            ));
        }

        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Render)
        ) {
            return Err(self.unexpected_token(self.peek(), Some("a let or render declaration")));
        }

        let render_keyword_span = self.span_here();
        let render = self.parse_render_decl()?;

        // Render должен быть последней declaration.
        if let Some(token) = self.peek()
            && token.kind != TokenKind::Eof
        {
            return Err(Diagnostic::error(
                ErrorCode::MissingOrMisplacedRender,
                "render declaration must be the last declaration",
                DiagnosticLabel::new(
                    render_keyword_span,
                    "this render is followed by another declaration",
                ),
            )
            .with_secondary(DiagnosticLabel::new(
                token.span,
                "move this declaration before the render declaration",
            )));
        }

        let mut first_out: Option<SourceSpan> = None;

        for declaration in &declarations {
            let TopDecl::Let(binding) = declaration else {
                continue;
            };
            if binding.name.name != "out" {
                continue;
            }

            if let Some(first_out) = first_out {
                return Err(Diagnostic::error(
                    ErrorCode::MultipleOutputs,
                    "multiple out bindings",
                    DiagnosticLabel::new(binding.name.span, "the second out binding is here"),
                )
                .with_secondary(DiagnosticLabel::new(
                    first_out,
                    "the first out binding is here",
                )));
            }

            first_out = Some(binding.name.span);
        }

        if first_out.is_none() {
            return Err(Diagnostic::error(
                ErrorCode::MissingOutput,
                "missing out binding",
                DiagnosticLabel::new(
                    render_keyword_span,
                    "the program must contain exactly one out binding",
                ),
            ));
        }

        let start_span = declarations
            .first()
            .map_or(render_keyword_span, TopDecl::span);

        let span = self.span_between(start_span, render.span)?;

        Ok(Program {
            declarations,
            render,
            span,
        })
    }

    fn peek(&self) -> Option<&'tokens Token> {
        self.tokens.get(self.current)
    }

    fn advance(&mut self) -> Option<&'tokens Token> {
        let token = self.tokens.get(self.current)?;
        self.current += 1;
        Some(token)
    }

    fn is_at_end(&self) -> bool {
        matches!(
            self.peek().map(|token| &token.kind),
            None | Some(TokenKind::Eof)
        )
    }

    fn eof_span(&self) -> SourceSpan {
        self.tokens.last().map_or_else(
            || SourceSpan::empty(self.source_id, 0),
            |token| SourceSpan::empty(self.source_id, token.span.end()),
        )
    }

    fn expect(&mut self, kind: TokenKind) -> Result<&'tokens Token, Diagnostic> {
        let token = self
            .peek()
            .ok_or_else(|| self.unexpected_token(None, Some("unexpected token")))?;

        if token.kind == kind {
            self.advance();
            return Ok(token);
        }

        let expected = format!("{kind:?}");
        Err(self.unexpected_token(self.peek(), Some(&expected)))
    }

    fn span_here(&self) -> SourceSpan {
        self.peek()
            .map_or_else(|| self.eof_span(), |token| token.span)
    }

    fn unexpected_token(
        &self,
        token: Option<&'tokens Token>,
        expected: Option<&str>,
    ) -> Diagnostic {
        let (span, found) = match token {
            Some(token) => (token.span, format!("{:?}", token.kind)),
            None => (self.eof_span(), "end of input".to_string()),
        };

        let message = match expected {
            Some(expected) => format!("unexpected token {found}, expected {expected}"),
            None => format!("unexpected token {found}"),
        };

        Diagnostic::error(
            ErrorCode::UnexpectedToken,
            message,
            DiagnosticLabel::new(span, "unexpected token here"),
        )
    }

    fn missing_semicolon(&self, token: Option<&'tokens Token>) -> Diagnostic {
        let span = token.map_or_else(
            || self.eof_span(),
            |token| SourceSpan::empty(self.source_id, token.span.start()),
        );
        Diagnostic::error(
            ErrorCode::MissingSemicolon,
            "missing semicolon",
            DiagnosticLabel::new(span, "expected a semicolon here"),
        )
    }

    fn span_between(&self, start: SourceSpan, end: SourceSpan) -> Result<SourceSpan, Diagnostic> {
        if start.source() != end.source() {
            return Err(Diagnostic::error(
                ErrorCode::UnexpectedToken,
                "cannot combine spans from different sources",
                DiagnosticLabel::new(end, "this token belongs to another source"),
            ));
        }

        SourceSpan::new(start.source(), start.start(), end.end()).map_err(|_| {
            Diagnostic::error(
                ErrorCode::UnexpectedToken,
                "token spans are not ordered",
                DiagnosticLabel::new(end, "this token ends before the expression starts"),
            )
        })
    }

    fn parse_nested_expression(&mut self, opening_span: SourceSpan) -> Result<Expr, Diagnostic> {
        self.parse_nested_expression_with_constructor(opening_span, true)
    }

    fn parse_nested_expression_with_constructor(
        &mut self,
        opening_span: SourceSpan,
        allow_constructor: bool,
    ) -> Result<Expr, Diagnostic> {
        if self.expression_depth >= self.config.max_depth {
            return Err(Diagnostic::error(
                ErrorCode::ExpressionDepthLimit,
                "expression nesting limit exceeded",
                DiagnosticLabel::new(
                    opening_span,
                    format!(
                        "this expression exceeds the configured maximum depth of {}",
                        self.config.max_depth
                    ),
                ),
            ));
        }

        let previous = self.allow_constructor;
        self.allow_constructor = allow_constructor;
        self.expression_depth += 1;
        let result = self.parse_expr();
        self.expression_depth -= 1;
        self.allow_constructor = previous;

        result
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start_span = self.span_here();
        let expression = self.parse_additive()?;
        if matches!(
            self.peek().map(|token| &token.kind),
            Some(
                TokenKind::Less
                    | TokenKind::LessEqual
                    | TokenKind::Greater
                    | TokenKind::GreaterEqual
                    | TokenKind::EqualEqual
                    | TokenKind::NotEqual
                    | TokenKind::Xor
                    | TokenKind::ShiftLeft
                    | TokenKind::ShiftRight
            )
        ) {
            return self.parse_extended_binary_expression(expression, start_span);
        }

        if matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::PipeGreater)
        ) {
            return self.parse_pipeline_suffix(expression, start_span);
        }
        Ok(expression)
    }

    fn parse_pipeline_suffix(
        &mut self,
        mut left: Expr,
        start_span: SourceSpan,
    ) -> Result<Expr, Diagnostic> {
        while matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::PipeGreater)
        ) {
            let operator_span = self.expect(TokenKind::PipeGreater)?.span;
            if left.depth() >= self.config.max_depth {
                return Err(self.structural_depth_error(operator_span));
            }

            let callee = self.expect_name()?;
            let generic_arguments = if self.generic_call_ahead() {
                self.parse_generic_arguments()?
            } else {
                Vec::new()
            };
            let left_span = left.span;
            let mut arguments = vec![left];
            let end_span = if matches!(
                self.peek().map(|token| &token.kind),
                Some(TokenKind::LeftParen)
            ) {
                let opening = self.expect(TokenKind::LeftParen)?;
                arguments.extend(self.parse_call_arguments(&callee, opening.span)?);
                self.expect(TokenKind::RightParen)?.span
            } else {
                callee.span
            };

            let span = self.span_between(left_span, end_span)?;
            let kind = if generic_arguments.is_empty() {
                ExprKind::Call { callee, arguments }
            } else {
                ExprKind::GenericCall {
                    callee,
                    generic_arguments,
                    arguments,
                }
            };
            left = self.make_expr_with_depth_span(kind, span, start_span, operator_span)?;

            if matches!(
                self.peek().map(|token| &token.kind),
                Some(TokenKind::LeftParen)
            ) {
                return Err(self.unexpected_token(self.peek(), Some("only one call suffix")));
            }
        }

        Ok(left)
    }

    fn parse_extended_binary_expression(
        &mut self,
        left: Expr,
        start_span: SourceSpan,
    ) -> Result<Expr, Diagnostic> {
        let left = self.parse_shift_tail(left, start_span)?;
        let operator = match self.peek().map(|token| &token.kind) {
            Some(TokenKind::Less) => BinaryOp::Less,
            Some(TokenKind::LessEqual) => BinaryOp::LessEqual,
            Some(TokenKind::Greater) => BinaryOp::Greater,
            Some(TokenKind::GreaterEqual) => BinaryOp::GreaterEqual,
            Some(TokenKind::EqualEqual) => BinaryOp::EqualEqual,
            Some(TokenKind::NotEqual) => BinaryOp::NotEqual,
            _ => return Ok(left),
        };
        let operator_span = self.advance().expect("comparison was checked").span;
        if left.depth() >= self.config.max_depth {
            return Err(self.structural_depth_error(operator_span));
        }
        let right = self.parse_shift_expression()?;
        let span = self.span_between(left.span, right.span)?;
        let result = self.make_expr_with_depth_span(
            ExprKind::Binary {
                operator,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
            start_span,
            operator_span,
        )?;
        if matches!(
            self.peek().map(|token| &token.kind),
            Some(
                TokenKind::Less
                    | TokenKind::LessEqual
                    | TokenKind::Greater
                    | TokenKind::GreaterEqual
                    | TokenKind::EqualEqual
                    | TokenKind::NotEqual
            )
        ) {
            return Err(self.unexpected_token(
                self.peek(),
                Some("a non-associative comparison; add explicit parentheses"),
            ));
        }
        Ok(result)
    }

    fn parse_shift_expression(&mut self) -> Result<Expr, Diagnostic> {
        let start_span = self.span_here();
        let left = self.parse_additive()?;
        self.parse_shift_tail(left, start_span)
    }

    fn parse_shift_tail(&mut self, left: Expr, start_span: SourceSpan) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_xor_tail(left, start_span)?;
        loop {
            let operator = match self.peek().map(|token| &token.kind) {
                Some(TokenKind::ShiftLeft) => BinaryOp::ShiftLeft,
                Some(TokenKind::ShiftRight) => BinaryOp::ShiftRight,
                _ => break,
            };
            let operator_span = self.advance().expect("shift was checked").span;
            if expr.depth() >= self.config.max_depth {
                return Err(self.structural_depth_error(operator_span));
            }
            let right = self.parse_xor_expression()?;
            let span = self.span_between(expr.span, right.span)?;
            expr = self.make_expr_with_depth_span(
                ExprKind::Binary {
                    operator,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
                start_span,
                operator_span,
            )?;
        }
        Ok(expr)
    }

    fn parse_xor_expression(&mut self) -> Result<Expr, Diagnostic> {
        let start_span = self.span_here();
        let left = self.parse_additive()?;
        self.parse_xor_tail(left, start_span)
    }

    fn parse_xor_tail(
        &mut self,
        mut expr: Expr,
        start_span: SourceSpan,
    ) -> Result<Expr, Diagnostic> {
        while matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Xor)) {
            let operator_span = self.expect(TokenKind::Xor)?.span;
            if expr.depth() >= self.config.max_depth {
                return Err(self.structural_depth_error(operator_span));
            }
            let right = self.parse_additive()?;
            let span = self.span_between(expr.span, right.span)?;
            expr = self.make_expr_with_depth_span(
                ExprKind::Binary {
                    operator: BinaryOp::Xor,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
                start_span,
                operator_span,
            )?;
        }
        Ok(expr)
    }

    fn parse_additive(&mut self) -> Result<Expr, Diagnostic> {
        let start_span = self.span_here();
        let mut expr = self.parse_multiplicative()?;

        loop {
            let operator = match self.peek().map(|token| &token.kind) {
                Some(TokenKind::Plus) => BinaryOp::Add,
                Some(TokenKind::Minus) => BinaryOp::Subtract,
                _ => break,
            };

            let operator_span = self.advance().expect("binary operator was checked").span;
            if expr.depth() >= self.config.max_depth {
                return Err(self.structural_depth_error(operator_span));
            }

            let right = self.parse_multiplicative()?;
            let span = self.span_between(expr.span, right.span)?;

            expr = self.make_expr_with_depth_span(
                ExprKind::Binary {
                    operator,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
                start_span,
                operator_span,
            )?;
        }

        Ok(expr)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, Diagnostic> {
        let start_span = self.span_here();
        let mut expr = self.parse_unary()?;

        loop {
            let operator = match self.peek().map(|token| &token.kind) {
                Some(TokenKind::Star) => BinaryOp::Multiply,
                Some(TokenKind::Slash) => BinaryOp::Divide,
                _ => break,
            };

            let operator_span = self.advance().expect("binary operator was checked").span;
            if expr.depth() >= self.config.max_depth {
                return Err(self.structural_depth_error(operator_span));
            }

            let right = self.parse_unary()?;
            let span = self.span_between(expr.span, right.span)?;

            expr = self.make_expr_with_depth_span(
                ExprKind::Binary {
                    operator,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
                start_span,
                operator_span,
            )?;
        }

        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Minus)) {
            return self.parse_postfix();
        }

        let minus = self.advance().expect("minus was checked");
        let operand = self.parse_unary_operand(minus.span)?;
        let span = self.span_between(minus.span, operand.span)?;

        self.make_expr(
            ExprKind::Unary {
                operator: UnaryOp::Negate,
                operand: Box::new(operand),
            },
            span,
            minus.span,
        )
    }

    fn parse_unary_operand(&mut self, minus_span: SourceSpan) -> Result<Expr, Diagnostic> {
        if self.expression_depth >= self.config.max_depth {
            return Err(Diagnostic::error(
                ErrorCode::ExpressionDepthLimit,
                "expression nesting limit exceeded",
                DiagnosticLabel::new(
                    minus_span,
                    format!(
                        "this unary expression exceeds the configured maximum depth of {}",
                        self.config.max_depth
                    ),
                ),
            ));
        }

        self.expression_depth += 1;
        let result = self.parse_postfix();
        self.expression_depth -= 1;

        result
    }

    fn parse_render_decl(&mut self) -> Result<RenderDecl, Diagnostic> {
        self.count_declaration()?;

        let render_token = self.expect(TokenKind::Render)?;
        let mut negative = false;

        if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Minus)) {
            self.advance();

            negative = true;
        }

        let duration = self.expect_duration()?;
        let semicolon = self.expect_semicolon()?;
        let span = self.span_between(render_token.span, semicolon.span)?;

        Ok(RenderDecl {
            negative,
            duration,
            span,
        })
    }

    fn expect_duration(&mut self) -> Result<DurationLiteral, Diagnostic> {
        let token = self
            .peek()
            .ok_or_else(|| self.unexpected_token(None, Some("a duration")))?;

        let duration = match &token.kind {
            TokenKind::Duration { value, unit } => DurationLiteral {
                value: *value,
                unit: *unit,
                span: token.span,
            },
            _ => {
                return Err(self.unexpected_token(Some(token), Some("a duration")));
            }
        };

        self.advance();
        Ok(duration)
    }

    fn parse_top_decl(&mut self) -> Result<TopDecl, Diagnostic> {
        if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Type)) {
            return self.parse_type_declaration().map(TopDecl::Type);
        }
        if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Event)) {
            return self.parse_event_declaration().map(TopDecl::Event);
        }
        if self.function_decl_ahead() {
            return self.parse_function_decl().map(TopDecl::Function);
        }

        self.parse_let_decl().map(TopDecl::Let)
    }

    fn parse_event_declaration(&mut self) -> Result<EventDecl, Diagnostic> {
        self.count_declaration()?;
        let keyword = self.expect(TokenKind::Event)?;
        let direction_token = self.expect_identifier()?;
        let direction = match direction_token.name.as_str() {
            "input" => EventDirection::Input,
            "output" => EventDirection::Output,
            "stream" => EventDirection::Stream,
            _ => {
                return Err(self.unexpected_token(
                    self.tokens.get(self.current - 1),
                    Some("`input`, `output`, or `stream` after `event`"),
                ));
            }
        };
        let name = self.expect_identifier()?;
        let annotation = self.parse_annotation()?.ok_or_else(|| {
            self.unexpected_token(self.peek(), Some("an event stream type annotation"))
        })?;
        let semicolon = self.expect_semicolon()?;
        let span = self.span_between(keyword.span, semicolon.span)?;
        Ok(EventDecl {
            direction,
            name,
            annotation,
            span,
        })
    }

    fn parse_type_declaration(&mut self) -> Result<TypeDecl, Diagnostic> {
        self.count_declaration()?;

        let keyword = self.expect(TokenKind::Type)?;
        let name = self.expect_identifier()?;

        if !is_constructor_name(&name.name) {
            return Err(Diagnostic::error(
                ErrorCode::UnexpectedToken,
                "type name are not PascalCase",
                DiagnosticLabel::new(name.span, "this name must be a PascalCase"),
            ));
        }

        self.expect(TokenKind::Equal)?;

        let next_token = self.peek().map(|token| &token.kind);
        let kind = match next_token {
            Some(TokenKind::LeftBrace) => {
                let (fields, _span) = self.parse_field_declarations()?;

                TypeDeclKind::Record(fields)
            }
            Some(TokenKind::Pipe) => {
                let variants = self.parse_variants()?;

                TypeDeclKind::Variant(variants)
            }
            _ => {
                return Err(self.unexpected_token(self.peek(), Some("{ or |")));
            }
        };
        let semicolon = self.expect_semicolon()?;
        let span = self.span_between(keyword.span, semicolon.span)?;

        Ok(TypeDecl { name, kind, span })
    }

    fn function_decl_ahead(&self) -> bool {
        if !matches!(
            self.tokens.get(self.current).map(|token| &token.kind),
            Some(TokenKind::Let)
        ) || !matches!(
            self.tokens.get(self.current + 1).map(|token| &token.kind),
            Some(TokenKind::Identifier(_))
        ) || !matches!(
            self.tokens.get(self.current + 2).map(|token| &token.kind),
            Some(TokenKind::Equal)
        ) {
            return false;
        }

        let mut cursor = self.current + 3;
        if matches!(
            self.tokens.get(cursor).map(|token| &token.kind),
            Some(TokenKind::Less)
        ) {
            let mut depth = 0_usize;
            loop {
                match self.tokens.get(cursor).map(|token| &token.kind) {
                    Some(TokenKind::Less) => {
                        depth += 1;
                        cursor += 1;
                    }
                    Some(TokenKind::Greater) if depth > 0 => {
                        depth -= 1;
                        cursor += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Some(TokenKind::ShiftRight) if depth >= 2 => {
                        depth -= 2;
                        cursor += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Some(TokenKind::Semicolon | TokenKind::Eof) | None => return false,
                    Some(_) => cursor += 1,
                }
            }
        }
        if !matches!(
            self.tokens.get(cursor).map(|token| &token.kind),
            Some(TokenKind::LeftParen)
        ) {
            return false;
        }
        cursor += 1;
        let mut depth = 1_usize;
        loop {
            match self.tokens.get(cursor).map(|token| &token.kind) {
                Some(TokenKind::LeftParen) => {
                    depth += 1;
                    cursor += 1;
                }
                Some(TokenKind::RightParen) => {
                    depth -= 1;
                    cursor += 1;
                    if depth == 0 {
                        break;
                    }
                }
                Some(TokenKind::Semicolon | TokenKind::Eof) | None => return false,
                Some(_) => cursor += 1,
            }
        }
        if !matches!(
            self.tokens.get(cursor).map(|token| &token.kind),
            Some(TokenKind::Colon)
        ) {
            return false;
        }
        cursor += 2;
        loop {
            match self.tokens.get(cursor).map(|token| &token.kind) {
                Some(TokenKind::FatArrow) => return true,
                Some(TokenKind::Semicolon | TokenKind::Eof) | None => return false,
                Some(_) => cursor += 1,
            }
        }
    }

    fn parse_function_decl(&mut self) -> Result<FunctionDecl, Diagnostic> {
        self.count_declaration()?;

        let token = self.expect(TokenKind::Let)?;
        let name = self.expect_identifier()?;

        self.expect(TokenKind::Equal)?;
        let generic_parameters =
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Less)) {
                self.parse_generic_parameters()?
            } else {
                Vec::new()
            };
        self.expect(TokenKind::LeftParen)?;

        let parameters = self.parse_parameters()?;

        self.expect(TokenKind::RightParen)?;

        let result = self.parse_annotation()?.ok_or_else(|| {
            self.unexpected_token(self.peek(), Some(" return type annotation after `)`"))
        })?;

        self.expect(TokenKind::FatArrow)?;

        let body = self.parse_expr()?;
        let end_function_decl = self.expect(TokenKind::Semicolon)?;
        let span = self.span_between(token.span, end_function_decl.span)?;

        Ok(FunctionDecl {
            name,
            generic_parameters,
            parameters,
            result,
            body,
            span,
        })
    }

    fn parse_generic_parameters(&mut self) -> Result<Vec<GenericParameter>, Diagnostic> {
        self.expect(TokenKind::Less)?;
        let mut parameters = Vec::new();
        loop {
            let start = self.span_here();
            let is_const = matches!(self.peek().map(|token| &token.kind),
                Some(TokenKind::Identifier(name)) if name == "const");
            if is_const {
                self.advance();
            }
            let name = self.expect_identifier()?;
            let kind = if is_const {
                self.expect(TokenKind::Colon)?;
                let annotation = self.parse_type_annotation()?;
                if !matches!(annotation.kind, TypeName::U64) {
                    return Err(self.unexpected_token(
                        self.tokens.get(self.current - 1),
                        Some("`U64` for a const generic parameter"),
                    ));
                }
                GenericParameterKind::Const(annotation)
            } else {
                GenericParameterKind::Type
            };
            let span = self.span_between(start, name.span)?;
            parameters.push(GenericParameter { name, kind, span });
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_angle_close()?;
        Ok(parameters)
    }

    fn parse_parameters(&mut self) -> Result<Vec<Parameter>, Diagnostic> {
        let mut parameters = Vec::new();

        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Identifier(_))
        ) {
            return Ok(parameters);
        }

        loop {
            let identifier = self.expect_identifier()?;

            let type_annotation = self.parse_annotation()?.ok_or_else(|| {
                self.unexpected_token(
                    self.peek(),
                    Some("`: Float`, `: Sig` or `: Stereo` after the parameter name"),
                )
            })?;
            let span = self.span_between(identifier.span, type_annotation.span)?;

            parameters.push(Parameter {
                name: identifier,
                annotation: type_annotation,
                span,
            });

            if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                break;
            }

            self.advance();

            if !matches!(
                self.peek().map(|token| &token.kind),
                Some(TokenKind::Identifier(_))
            ) {
                return Err(self.unexpected_token(self.peek(), Some("a parameter after `,`")));
            }
        }

        Ok(parameters)
    }

    fn parse_let_decl(&mut self) -> Result<LetDecl, Diagnostic> {
        self.count_declaration()?;

        let token = self.expect(TokenKind::Let)?;
        let name = self.expect_identifier()?;
        let annotation = self.parse_annotation()?;

        self.expect(TokenKind::Equal)?;

        let value = self.parse_expr()?;
        let semicolon = self.expect_semicolon()?;
        let span = self.span_between(token.span, semicolon.span)?;

        Ok(LetDecl {
            name,
            annotation,
            value,
            span,
        })
    }

    fn parse_annotation(&mut self) -> Result<Option<TypeAnnotation>, Diagnostic> {
        if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Colon)) {
            return Ok(None);
        }
        self.advance();
        self.parse_type_annotation().map(Some)
    }

    fn expect_angle_close(&mut self) -> Result<SourceSpan, Diagnostic> {
        if self.pending_angle_closers > 0 {
            self.pending_angle_closers -= 1;
            return Ok(self
                .pending_angle_span
                .expect("a pending angle span exists"));
        }
        match self.peek().map(|token| &token.kind) {
            Some(TokenKind::Greater) => Ok(self.advance().expect("greater was checked").span),
            Some(TokenKind::ShiftRight) => {
                let span = self.advance().expect("shift-right was checked").span;
                self.pending_angle_closers = 1;
                self.pending_angle_span = Some(span);
                Ok(span)
            }
            _ => Err(self.unexpected_token(self.peek(), Some("`>`"))),
        }
    }

    fn parse_type_annotation(&mut self) -> Result<TypeAnnotation, Diagnostic> {
        if matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::LeftParen)
        ) {
            return self.parse_inline_function_type_annotation();
        }
        let token = self.peek().ok_or_else(|| {
            self.unexpected_token(None, Some("Float, Sig, Stereo or a named type"))
        })?;
        let (mut kind, mut span) = if matches!(&token.kind, TokenKind::Identifier(_)) {
            let name = self.expect_name()?;
            let span = name.span;
            let kind = if name.namespace.is_none() {
                match name.name.as_str() {
                    "Stereo" => TypeName::Stereo,
                    "Sig64" => TypeName::Sig64,
                    "U64" => TypeName::U64,
                    "Bool" => TypeName::Bool,
                    "EventId" => TypeName::EventId,
                    _ => TypeName::Named(name),
                }
            } else {
                TypeName::Named(name)
            };
            (kind, span)
        } else {
            let (kind, span) = match &token.kind {
                TokenKind::Float => (TypeName::Float, token.span),
                TokenKind::Sig => (TypeName::Sig, token.span),
                _ => {
                    return Err(self.unexpected_token(
                        Some(token),
                        Some("Float, Sig, Stereo or a named type"),
                    ));
                }
            };
            self.advance();
            (kind, span)
        };

        if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Less)) {
            let name = match kind {
                TypeName::Named(name) => name,
                _ => {
                    return Err(
                        self.unexpected_token(self.peek(), Some("a generic named type before `<`"))
                    );
                }
            };
            self.advance();
            let mut arguments = Vec::new();
            loop {
                arguments.push(self.parse_type_argument()?);
                if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                    self.advance();
                    continue;
                }
                break;
            }
            let closing = self.expect_angle_close()?;
            span = self.span_between(span, closing)?;
            kind = TypeName::Applied { name, arguments };
        }
        Ok(TypeAnnotation { kind, span })
    }

    fn parse_inline_function_type_annotation(&mut self) -> Result<TypeAnnotation, Diagnostic> {
        let opening = self.expect(TokenKind::LeftParen)?;
        let mut parameters = Vec::new();
        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightParen)
        ) {
            loop {
                parameters.push(self.parse_type_annotation()?);
                if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.expect(TokenKind::RightParen)?;
        self.expect(TokenKind::FatArrow)?;
        let result = self.parse_type_annotation()?;
        let span = self.span_between(opening.span, result.span)?;
        Ok(TypeAnnotation {
            kind: TypeName::InlineFunction {
                parameters,
                result: Box::new(result),
            },
            span,
        })
    }

    fn parse_type_argument(&mut self) -> Result<TypeArgument, Diagnostic> {
        let start = self.span_here();
        let value_position = matches!(
            self.peek().map(|token| &token.kind),
            Some(
                TokenKind::Number(_)
                    | TokenKind::U64Literal(_)
                    | TokenKind::Minus
                    | TokenKind::LeftParen
                    | TokenKind::Duration { .. }
            )
        ) || matches!(
            self.tokens.get(self.current + 1).map(|token| &token.kind),
            Some(TokenKind::LeftParen)
        );
        let kind = if value_position {
            TypeArgumentKind::Value(self.parse_unary()?)
        } else {
            TypeArgumentKind::Type(self.parse_type_annotation()?)
        };
        let span = self.span_between(start, self.tokens[self.current - 1].span)?;
        Ok(TypeArgument { kind, span })
    }

    fn expect_semicolon(&mut self) -> Result<&'tokens Token, Diagnostic> {
        if matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::Semicolon)
        ) {
            return Ok(self.advance().expect("semicolon was checked"));
        }

        Err(self.missing_semicolon(self.peek()))
    }

    fn expect_identifier(&mut self) -> Result<Identifier, Diagnostic> {
        if let Some(token) = self.peek() {
            match &token.kind {
                TokenKind::Identifier(identifier) => {
                    let name = identifier.clone();
                    let span = token.span;
                    let identifier = Identifier::new(name, span);

                    self.advance();

                    return Ok(identifier);
                }
                _ => {
                    return Err(self.unexpected_token(Some(token), Some("an identifier")));
                }
            }
        }

        Err(self.unexpected_token(self.peek(), Some("Identifier")))
    }

    fn expect_name(&mut self) -> Result<Identifier, Diagnostic> {
        let first = self.expect_identifier()?;
        if !self.allow_qualified_names
            || !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Dot))
        {
            return Ok(first);
        }

        self.advance();
        let member = self.expect_identifier()?;
        let span = self.span_between(first.span, member.span)?;
        if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Dot)) {
            return Err(self.unexpected_token(
                self.peek(),
                Some("the end of a single-level qualified name"),
            ));
        }
        Ok(Identifier::qualified(first, member, span))
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let token = self
            .peek()
            .ok_or_else(|| self.unexpected_token(None, Some("an expression")))?;

        match &token.kind {
            TokenKind::Number(value) => {
                let value = *value;
                let span = token.span;

                self.advance();
                self.make_expr(ExprKind::Number(value), span, span)
            }
            TokenKind::U64Literal(value) => {
                let value = *value;
                let span = token.span;
                self.advance();
                self.make_expr(ExprKind::U64(value), span, span)
            }
            TokenKind::Duration { value, unit } if self.allow_duration => {
                let literal = DurationLiteral {
                    value: *value,
                    unit: *unit,
                    span: token.span,
                };
                let span = token.span;
                self.advance();
                self.make_expr(ExprKind::Duration(literal), span, span)
            }
            TokenKind::True | TokenKind::False => self.parse_bool_literal(),
            TokenKind::Identifier(_) => {
                let identifier = self.expect_name()?;
                if self.allow_constructor
                    && matches!(
                        self.peek().map(|token| &token.kind),
                        Some(TokenKind::LeftBrace)
                    )
                {
                    return self.parse_constructor(identifier);
                }
                let span = identifier.span;
                self.make_expr(ExprKind::Identifier(identifier), span, span)
            }
            TokenKind::LeftParen if self.inline_function_ahead() => self.parse_inline_function(),
            TokenKind::LeftParen => self.parse_group(),
            TokenKind::LeftBrace => self.parse_block_expr(),
            TokenKind::LeftBracket => self.parse_sequence(),
            TokenKind::Feedback => self.parse_feedback(),
            TokenKind::Match => self.parse_match_expression(),
            _ => Err(self.unexpected_token(Some(token), Some("an expression"))),
        }
    }

    fn parse_sequence(&mut self) -> Result<Expr, Diagnostic> {
        let opening = self.expect(TokenKind::LeftBracket)?;
        let mut elements = Vec::new();
        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightBracket)
        ) {
            loop {
                elements.push(self.parse_nested_expression(opening.span)?);
                if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                    self.advance();
                    if matches!(
                        self.peek().map(|token| &token.kind),
                        Some(TokenKind::RightBracket)
                    ) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        let closing = self.expect(TokenKind::RightBracket)?;
        let span = self.span_between(opening.span, closing.span)?;
        self.make_expr(ExprKind::Sequence(elements), span, opening.span)
    }

    fn parse_bool_literal(&mut self) -> Result<Expr, Diagnostic> {
        let token = self.advance().expect("a boolean literal was checked");
        let value = match token.kind {
            TokenKind::True => true,
            TokenKind::False => false,
            _ => panic!("boolean literal was already matched"),
        };
        let span = token.span;
        self.make_expr(ExprKind::Bool(value), span, span)
    }

    fn parse_constructor(&mut self, path: Identifier) -> Result<Expr, Diagnostic> {
        let opening = self.expect(TokenKind::LeftBrace)?;
        let mut fields = Vec::new();

        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightBrace)
        ) {
            loop {
                let name = self.expect_identifier()?;

                self.expect(TokenKind::Colon)?;

                let value = self.parse_nested_expression(opening.span)?;
                let span = self.span_between(name.span, value.span)?;

                fields.push(FieldValue { name, value, span });

                if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                    break;
                }

                self.expect(TokenKind::Comma)?;

                if matches!(
                    self.peek().map(|token| &token.kind),
                    Some(TokenKind::RightBrace)
                ) {
                    break;
                }
            }
        }

        let closing = self.expect(TokenKind::RightBrace)?;
        let span = self.span_between(path.span, closing.span)?;
        let path_span = path.span;

        self.make_expr(ExprKind::Constructor { path, fields }, span, path_span)
    }

    fn parse_pattern(&mut self, nesting: usize) -> Result<Pattern, Diagnostic> {
        let token = self
            .peek()
            .ok_or_else(|| self.unexpected_token(None, Some("a pattern")))?;
        if !matches!(&token.kind, TokenKind::Identifier(_)) {
            return Err(self.unexpected_token(Some(token), Some("a pattern")));
        }

        let path = self.expect_name()?;
        let has_fields = matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::LeftBrace)
        );

        if path.namespace.is_none() && path.name == "_" && !has_fields {
            return self.make_pattern(PatternKind::Wildcard, path.span, path.span, path.span);
        }
        if path.namespace.is_none() && is_binding_name(&path.name) && !has_fields {
            return self.make_pattern(
                PatternKind::Binding(path.clone()),
                path.span,
                path.span,
                path.span,
            );
        }
        if path.namespace.is_none()
            && path.name == "Some"
            && matches!(
                self.peek().map(|token| &token.kind),
                Some(TokenKind::LeftParen)
            )
        {
            if nesting >= self.config.max_depth {
                return Err(self.structural_depth_error(path.span));
            }
            self.expect(TokenKind::LeftParen)?;
            let payload = self.parse_pattern(nesting + 1)?;
            let closing = self.expect(TokenKind::RightParen)?;
            let span = self.span_between(path.span, closing.span)?;
            return self.make_pattern(
                PatternKind::OptionSome(Box::new(payload)),
                span,
                path.span,
                path.span,
            );
        }
        if !is_constructor_name(&path.name) {
            return Err(Diagnostic::error(
                ErrorCode::UnexpectedToken,
                format!(
                    "unexpected identifier `{}`, expected a constructor pattern",
                    path.name
                ),
                DiagnosticLabel::new(
                    path.span,
                    "this is not a valid constructor or binding pattern",
                ),
            ));
        }
        if nesting >= self.config.max_depth {
            return Err(self.structural_depth_error(path.span));
        }

        let (fields, end) = if has_fields {
            let (fields, closing) = self.parse_field_patterns(nesting)?;
            (Some(fields), closing)
        } else {
            (None, path.span)
        };
        let span = self.span_between(path.span, end)?;
        let path_span = path.span;

        self.make_pattern(
            PatternKind::Constructor { path, fields },
            span,
            path_span,
            path_span,
        )
    }

    fn parse_field_patterns(
        &mut self,
        nesting: usize,
    ) -> Result<(Vec<FieldPattern>, SourceSpan), Diagnostic> {
        self.expect(TokenKind::LeftBrace)?;
        let mut fields = Vec::new();

        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightBrace)
        ) {
            loop {
                let name = self.expect_identifier()?;
                let (pattern, span) =
                    if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Colon)) {
                        self.expect(TokenKind::Colon)?;
                        let pattern = self.parse_pattern(nesting + 1)?;
                        let span = self.span_between(name.span, pattern.span)?;
                        (pattern, span)
                    } else {
                        if name.name == "_" || !is_binding_name(&name.name) {
                            return Err(Diagnostic::error(
                                ErrorCode::UnexpectedToken,
                                format!(
                                    "unexpected identifier `{}`, expected `field: pattern`",
                                    name.name
                                ),
                                DiagnosticLabel::new(
                                    name.span,
                                    "pattern shorthand must use a binding identifier",
                                ),
                            ));
                        }
                        let pattern = self.make_pattern(
                            PatternKind::Binding(name.clone()),
                            name.span,
                            name.span,
                            name.span,
                        )?;
                        (pattern, name.span)
                    };

                fields.push(FieldPattern {
                    name,
                    pattern,
                    span,
                });

                if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                    break;
                }

                self.expect(TokenKind::Comma)?;

                if matches!(
                    self.peek().map(|token| &token.kind),
                    Some(TokenKind::RightBrace)
                ) {
                    break;
                }
            }
        }

        let closing = self.expect(TokenKind::RightBrace)?;
        Ok((fields, closing.span))
    }

    fn parse_match_expression(&mut self) -> Result<Expr, Diagnostic> {
        let keyword = self.expect(TokenKind::Match)?;
        let scrutinee = self.parse_nested_expression_with_constructor(keyword.span, false)?;
        let opening = self.expect(TokenKind::LeftBrace)?;
        let mut arms = Vec::new();

        while matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Pipe)) {
            let pipe = self.expect(TokenKind::Pipe)?;
            let pattern = self.parse_pattern(0)?;
            self.expect(TokenKind::FatArrow)?;
            let body = self.parse_nested_expression(opening.span)?;
            let span = self.span_between(pipe.span, body.span)?;

            arms.push(MatchArm {
                pattern,
                body,
                span,
            });

            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                self.advance();
            }
        }

        let closing = self.expect(TokenKind::RightBrace)?;
        let span = self.span_between(keyword.span, closing.span)?;
        self.make_expr(
            ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span,
            keyword.span,
        )
    }

    fn parse_feedback(&mut self) -> Result<Expr, Diagnostic> {
        let keyword = self.expect(TokenKind::Feedback)?;
        let opening = self.expect(TokenKind::LeftParen)?;
        let name = self.expect_identifier()?;
        let binder_annotation =
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Colon)) {
                Some(self.parse_feedback_binder_annotation()?)
            } else {
                None
            };

        self.expect(TokenKind::Comma)?;

        let initial = self.parse_nested_expression(opening.span)?;

        self.expect(TokenKind::RightParen)?;

        let body = self.parse_block_expr()?;
        let span = self.span_between(keyword.span, body.span)?;
        self.make_expr(
            ExprKind::Feedback {
                name,
                binder_annotation,
                initial: Box::new(initial),
                body: Box::new(body),
            },
            span,
            keyword.span,
        )
    }

    fn parse_feedback_binder_annotation(&mut self) -> Result<TypeAnnotation, Diagnostic> {
        Ok(self
            .parse_annotation()?
            .expect("a feedback binder colon was checked"))
    }

    fn parse_block_expr(&mut self) -> Result<Expr, Diagnostic> {
        let start_block = self.expect(TokenKind::LeftBrace)?;

        if self.expression_depth >= self.config.max_depth {
            return Err(Diagnostic::error(
                ErrorCode::ExpressionDepthLimit,
                "expression nesting limit exceeded",
                DiagnosticLabel::new(
                    start_block.span,
                    format!(
                        "this block expression exceeds the configured maximum depth of {}",
                        self.config.max_depth
                    ),
                ),
            ));
        }

        let previous = self.allow_constructor;
        self.allow_constructor = true;
        self.expression_depth += 1;

        let parsed = (|| {
            let mut bindings = Vec::new();

            while matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Let)) {
                bindings.push(self.parse_let_decl()?);
            }

            let result = self.parse_expr()?;
            Ok((bindings, result))
        })();

        self.expression_depth -= 1;
        self.allow_constructor = previous;

        let (bindings, result) = parsed?;

        let end_block = self.expect(TokenKind::RightBrace)?;
        let span = self.span_between(start_block.span, end_block.span)?;

        let block_expr = self.make_expr(
            ExprKind::Block {
                bindings,
                result: Box::new(result),
            },
            span,
            start_block.span,
        )?;

        Ok(block_expr)
    }

    fn parse_group(&mut self) -> Result<Expr, Diagnostic> {
        let opening = self.expect(TokenKind::LeftParen)?;
        let inner = self.parse_nested_expression(opening.span)?;
        let closing = self.expect(TokenKind::RightParen)?;
        let span = self.span_between(opening.span, closing.span)?;

        self.make_expr(ExprKind::Group(Box::new(inner)), span, opening.span)
    }

    fn inline_function_ahead(&self) -> bool {
        let mut cursor = self.current + 1;
        if matches!(
            self.tokens.get(cursor).map(|token| &token.kind),
            Some(TokenKind::RightParen)
        ) {
            return matches!(
                self.tokens.get(cursor + 1).map(|token| &token.kind),
                Some(TokenKind::FatArrow)
            );
        }
        loop {
            if !matches!(
                self.tokens.get(cursor).map(|token| &token.kind),
                Some(TokenKind::Identifier(_))
            ) {
                return false;
            }
            cursor += 1;
            match self.tokens.get(cursor).map(|token| &token.kind) {
                Some(TokenKind::Comma) => cursor += 1,
                Some(TokenKind::RightParen) => {
                    return matches!(
                        self.tokens.get(cursor + 1).map(|token| &token.kind),
                        Some(TokenKind::FatArrow)
                    );
                }
                _ => return false,
            }
        }
    }

    fn parse_inline_function(&mut self) -> Result<Expr, Diagnostic> {
        let opening = self.expect(TokenKind::LeftParen)?;
        let mut parameters = Vec::new();
        while !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightParen)
        ) {
            parameters.push(self.expect_identifier()?);
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RightParen)?;
        self.expect(TokenKind::FatArrow)?;
        let body = self.parse_nested_expression(opening.span)?;
        let span = self.span_between(opening.span, body.span)?;
        self.make_expr(
            ExprKind::InlineFunction {
                parameters,
                body: Box::new(body),
            },
            span,
            opening.span,
        )
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        let generic_arguments =
            if matches!(expr.kind, ExprKind::Identifier(_)) && self.generic_call_ahead() {
                self.parse_generic_arguments()?
            } else {
                Vec::new()
            };

        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::LeftParen)
        ) {
            if !generic_arguments.is_empty() {
                return Err(
                    self.unexpected_token(self.peek(), Some("a call after generic arguments"))
                );
            }
            return Ok(expr);
        }

        let opening = self
            .advance()
            .expect("LeftParen was checked before advancing");
        let callee = match &expr.kind {
            ExprKind::Identifier(identifier) => identifier.clone(),
            _ => {
                return Err(
                    self.unexpected_token(Some(opening), Some("a function name before '('"))
                );
            }
        };
        self.nodes = self
            .nodes
            .checked_sub(1)
            .expect("a parsed call callee has one preliminary expression node");
        let arguments = self.parse_call_arguments(&callee, opening.span)?;
        let closing = self.expect(TokenKind::RightParen)?;
        let span = self.span_between(callee.span, closing.span)?;

        let start_span = callee.span;
        let kind = if generic_arguments.is_empty() {
            ExprKind::Call { callee, arguments }
        } else {
            ExprKind::GenericCall {
                callee,
                generic_arguments,
                arguments,
            }
        };
        expr = self.make_expr_with_depth_span(kind, span, start_span, opening.span)?;

        if matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::LeftParen)
        ) {
            return Err(self.unexpected_token(self.peek(), Some("only one call suffix")));
        }

        Ok(expr)
    }

    fn generic_call_ahead(&self) -> bool {
        if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Less)) {
            return false;
        }
        let mut cursor = self.current;
        let mut depth = 0_usize;
        loop {
            match self.tokens.get(cursor).map(|token| &token.kind) {
                Some(TokenKind::Less) => {
                    depth += 1;
                    cursor += 1;
                }
                Some(TokenKind::Greater) if depth > 0 => {
                    depth -= 1;
                    cursor += 1;
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(cursor).map(|token| &token.kind),
                            Some(TokenKind::LeftParen)
                        );
                    }
                }
                Some(TokenKind::ShiftRight) if depth >= 2 => {
                    depth -= 2;
                    cursor += 1;
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(cursor).map(|token| &token.kind),
                            Some(TokenKind::LeftParen)
                        );
                    }
                }
                Some(TokenKind::Semicolon | TokenKind::Eof) | None => return false,
                Some(_) => cursor += 1,
            }
        }
    }

    fn parse_generic_arguments(&mut self) -> Result<Vec<TypeArgument>, Diagnostic> {
        self.expect(TokenKind::Less)?;
        let mut arguments = Vec::new();
        loop {
            arguments.push(self.parse_type_argument()?);
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_angle_close()?;
        Ok(arguments)
    }

    fn parse_call_arguments(
        &mut self,
        callee: &Identifier,
        opening: SourceSpan,
    ) -> Result<Vec<Expr>, Diagnostic> {
        let mut arguments = Vec::new();
        if matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightParen)
        ) {
            return Ok(arguments);
        }
        loop {
            let previous = self.allow_duration;
            self.allow_duration =
                arguments.is_empty() && callee.namespace.is_none() && callee.name == "at";
            let argument = self.parse_nested_expression(opening);
            self.allow_duration = previous;
            arguments.push(argument?);
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                self.advance();
            } else {
                break;
            }
        }
        Ok(arguments)
    }

    fn structural_depth_error(&self, span: SourceSpan) -> Diagnostic {
        Diagnostic::error(
            ErrorCode::ExpressionDepthLimit,
            "expression nesting limit exceeded",
            DiagnosticLabel::new(
                span,
                format!(
                    "this expression exceeds the configured maximum depth of {}",
                    self.config.max_depth
                ),
            ),
        )
    }

    fn ensure_structural_depth(&self, kind: &ExprKind, span: SourceSpan) -> Result<(), Diagnostic> {
        if Expr::kind_depth(kind).is_some_and(|depth| depth <= self.config.max_depth) {
            return Ok(());
        }
        Err(self.structural_depth_error(span))
    }

    fn make_expr(
        &mut self,
        kind: ExprKind,
        span: SourceSpan,
        start_span: SourceSpan,
    ) -> Result<Expr, Diagnostic> {
        self.make_expr_with_depth_span(kind, span, start_span, start_span)
    }

    fn make_expr_with_depth_span(
        &mut self,
        kind: ExprKind,
        span: SourceSpan,
        start_span: SourceSpan,
        depth_span: SourceSpan,
    ) -> Result<Expr, Diagnostic> {
        self.ensure_structural_depth(&kind, depth_span)?;
        if self.nodes >= self.config.max_nodes {
            return Err(Diagnostic::error(
                ErrorCode::AstNodeLimit,
                "too many nodes in the AST",
                DiagnosticLabel::new(
                    start_span,
                    "this expression exceeds the maximum number of nodes",
                ),
            ));
        }

        self.nodes += 1;
        Ok(Expr::new(kind, span))
    }

    fn parse_variants(&mut self) -> Result<Vec<VariantDecl>, Diagnostic> {
        let mut variants = Vec::new();
        while matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Pipe)) {
            self.expect(TokenKind::Pipe)?;

            let name = self.expect_identifier()?;

            if !is_constructor_name(&name.name) {
                return Err(Diagnostic::error(
                    ErrorCode::UnexpectedToken,
                    "variant name must be PascalCase",
                    DiagnosticLabel::new(
                        name.span,
                        "this name must start with an uppercase ASCII letter",
                    ),
                ));
            }

            let (fields, variant_end) = if matches!(
                self.peek().map(|token| &token.kind),
                Some(TokenKind::LeftBrace)
            ) {
                let (fields, closing) = self.parse_field_declarations()?;
                (Some(fields), closing)
            } else {
                (None, name.span)
            };

            let span = self.span_between(name.span, variant_end)?;

            variants.push(VariantDecl { name, fields, span });
        }

        Ok(variants)
    }

    fn parse_field_declarations(&mut self) -> Result<(Vec<FieldDecl>, SourceSpan), Diagnostic> {
        self.expect(TokenKind::LeftBrace)?;
        let mut fields = Vec::new();

        if !matches!(
            self.peek().map(|token| &token.kind),
            Some(TokenKind::RightBrace)
        ) {
            loop {
                let name = self.expect_identifier()?;
                let annotation = self.parse_annotation()?.ok_or_else(|| {
                    self.unexpected_token(
                        self.peek(),
                        Some("a type annotation after the field name"),
                    )
                })?;
                let span = self.span_between(name.span, annotation.span)?;

                fields.push(FieldDecl {
                    name,
                    annotation,
                    span,
                });

                if !matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Comma)) {
                    break;
                }

                self.expect(TokenKind::Comma)?;

                if matches!(
                    self.peek().map(|token| &token.kind),
                    Some(TokenKind::RightBrace)
                ) {
                    break;
                }
            }
        }

        let closing = self.expect(TokenKind::RightBrace)?;

        Ok((fields, closing.span))
    }

    fn make_pattern(
        &mut self,
        kind: PatternKind,
        span: SourceSpan,
        start_span: SourceSpan,
        depth_span: SourceSpan,
    ) -> Result<Pattern, Diagnostic> {
        let pattern = Pattern::new(kind, span);

        if pattern.depth() > self.config.max_depth {
            return Err(Diagnostic::error(
                ErrorCode::ExpressionDepthLimit,
                "expression nesting limit exceeded",
                DiagnosticLabel::new(
                    depth_span,
                    format!(
                        "this expression exceeds the configured maximum depth of {}",
                        self.config.max_depth
                    ),
                ),
            ));
        }

        if self.nodes >= self.config.max_nodes {
            return Err(Diagnostic::error(
                ErrorCode::AstNodeLimit,
                "too many nodes in the AST",
                DiagnosticLabel::new(
                    start_span,
                    "this expression exceeds the maximum number of nodes",
                ),
            ));
        }

        self.nodes += 1;

        Ok(pattern)
    }

    fn count_declaration(&mut self) -> Result<(), Diagnostic> {
        if self.nodes >= self.config.max_nodes {
            return Err(Diagnostic::error(
                ErrorCode::AstNodeLimit,
                "too many nodes in the AST",
                DiagnosticLabel::new(
                    self.span_here(),
                    "this declaration exceeds the maximum number of nodes",
                ),
            ));
        }

        self.nodes += 1;
        Ok(())
    }
}
