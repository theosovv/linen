use crate::{
    Diagnostic, DiagnosticLabel, ErrorCode,
    source::{SourceId, SourceSpan},
    syntax::{DurationUnit, TokenKind},
};

use super::Token;

pub(crate) const DEFAULT_MAX_TOKENS: usize = 100_000;

pub fn lex(source: &str, source_id: SourceId) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(source, source_id).tokenize()
}

pub struct Lexer<'source> {
    source: &'source str,
    source_id: SourceId,
    start: usize,
    offset: usize,
    tokens: Vec<Token>,
    max_tokens: usize,
}

impl<'source> Lexer<'source> {
    pub fn new(source: &'source str, source_id: SourceId) -> Self {
        Self {
            source,
            source_id,
            start: 0,
            offset: 0,
            tokens: Vec::new(),
            max_tokens: DEFAULT_MAX_TOKENS,
        }
    }

    pub const fn with_max_tokens(mut self, max_tokens: usize) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    pub fn tokenize(mut self) -> Result<Vec<Token>, Diagnostic> {
        while let Some(ch) = self.peek() {
            self.start = self.offset;

            match ch {
                ' ' | '\t' | '\r' | '\n' => {
                    self.advance();
                }
                '0' if matches!(self.peek_next(), Some('x' | 'X')) => {
                    self.lex_u64_literal()?;
                }
                '0'..='9' => {
                    self.number()?;
                }
                'a'..='z' | 'A'..='Z' | '_' => {
                    self.identifier()?;
                }
                '"' => {
                    self.module_path()?;
                }
                '+' => {
                    self.advance();
                    self.add_token(TokenKind::Plus)?;
                }
                '-' => {
                    self.advance();
                    self.add_token(TokenKind::Minus)?;
                }
                '*' => {
                    self.advance();
                    self.add_token(TokenKind::Star)?;
                }
                '/' => {
                    self.advance();

                    if self.consume_if('/') {
                        while self.peek().is_some_and(|ch| ch != '\n') {
                            self.advance();
                        }
                    } else {
                        self.add_token(TokenKind::Slash)?;
                    }
                }
                '.' if self.peek_next().is_some_and(|ch| ch.is_ascii_digit()) => {
                    self.advance();
                    return Err(self.error(
                        ErrorCode::UnknownCharacter,
                        "unexpected character '.'",
                        "a number cannot start with a decimal point",
                    ));
                }
                '.' => {
                    self.advance();
                    self.add_token(TokenKind::Dot)?;
                }
                '(' => {
                    self.advance();
                    self.add_token(TokenKind::LeftParen)?;
                }
                ')' => {
                    self.advance();
                    self.add_token(TokenKind::RightParen)?;
                }
                '{' => {
                    self.advance();
                    self.add_token(TokenKind::LeftBrace)?;
                }
                '}' => {
                    self.advance();
                    self.add_token(TokenKind::RightBrace)?;
                }
                '[' => {
                    self.advance();
                    self.add_token(TokenKind::LeftBracket)?;
                }
                ']' => {
                    self.advance();
                    self.add_token(TokenKind::RightBracket)?;
                }
                ',' => {
                    self.advance();
                    self.add_token(TokenKind::Comma)?;
                }
                ':' => {
                    self.advance();
                    self.add_token(TokenKind::Colon)?;
                }
                '=' => {
                    self.advance();
                    if self.consume_if('>') {
                        self.add_token(TokenKind::FatArrow)?;
                    } else if self.consume_if('=') {
                        self.add_token(TokenKind::EqualEqual)?;
                    } else {
                        self.add_token(TokenKind::Equal)?;
                    }
                }
                '!' => {
                    self.advance();
                    if self.consume_if('=') {
                        self.add_token(TokenKind::NotEqual)?;
                    } else {
                        return Err(self.error(
                            ErrorCode::UnknownCharacter,
                            "unexpected character '!'",
                            "this character is not valid in linen source",
                        ));
                    }
                }
                '<' => {
                    self.advance();
                    if self.consume_if('<') {
                        self.add_token(TokenKind::ShiftLeft)?;
                    } else if self.consume_if('=') {
                        self.add_token(TokenKind::LessEqual)?;
                    } else {
                        self.add_token(TokenKind::Less)?;
                    }
                }
                '>' => {
                    self.advance();
                    if self.consume_if('>') {
                        self.add_token(TokenKind::ShiftRight)?;
                    } else if self.consume_if('=') {
                        self.add_token(TokenKind::GreaterEqual)?;
                    } else {
                        self.add_token(TokenKind::Greater)?;
                    }
                }
                '^' => {
                    self.advance();
                    self.add_token(TokenKind::Xor)?;
                }
                '|' => {
                    self.advance();
                    if self.consume_if('>') {
                        self.add_token(TokenKind::PipeGreater)?;
                    } else {
                        self.add_token(TokenKind::Pipe)?;
                    }
                }
                ';' => {
                    self.advance();
                    self.add_token(TokenKind::Semicolon)?;
                }
                _ => {
                    self.advance();

                    return Err(self.error(
                        ErrorCode::UnknownCharacter,
                        format!("unexpected character {ch:?}"),
                        "this character is not valid in linen source",
                    ));
                }
            }
        }

        self.start = self.offset;
        self.add_token(TokenKind::Eof)?;

        Ok(self.tokens)
    }

    fn module_path(&mut self) -> Result<(), Diagnostic> {
        self.advance();
        let content_start = self.offset;

        while let Some(ch) = self.peek() {
            if ch == '"' {
                let value = self.source[content_start..self.offset].to_string();
                self.advance();
                self.add_token(TokenKind::ModulePath(value))?;
                return Ok(());
            }
            if matches!(ch, '\n' | '\r') {
                break;
            }
            self.advance();
        }

        Err(self.error(
            ErrorCode::InvalidModulePathLiteral,
            "unterminated module path literal",
            "expected a closing quote before the end of the line",
        ))
    }

    fn identifier(&mut self) -> Result<(), Diagnostic> {
        while self.peek().is_some_and(Self::is_identifier_continue) {
            self.advance();
        }

        let span = SourceSpan::new(self.source_id, self.start, self.offset)
            .expect("the lexer should produce valid spans");
        self.ensure_token_budget(span)?;
        let identifier = &self.source[self.start..self.offset];
        let kind = match identifier {
            "let" => TokenKind::Let,
            "render" => TokenKind::Render,
            "Float" => TokenKind::Float,
            "Sig" => TokenKind::Sig,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "type" => TokenKind::Type,
            "match" => TokenKind::Match,
            "mod" => TokenKind::Mod,
            "use" => TokenKind::Use,
            "export" => TokenKind::Export,
            "package" => TokenKind::Package,
            "from" => TokenKind::From,
            "as" => TokenKind::As,
            "feedback" => TokenKind::Feedback,
            "event" => TokenKind::Event,
            "mut" => TokenKind::Mut,
            "where" => TokenKind::Where,
            _ => TokenKind::Identifier(identifier.to_string()),
        };
        self.add_token(kind)?;

        Ok(())
    }

    fn lex_u64_literal(&mut self) -> Result<(), Diagnostic> {
        self.advance();
        self.advance();
        let digits_start = self.offset;
        while self.peek().is_some_and(|ch| ch.is_ascii_hexdigit()) {
            self.advance();
        }
        let digits = &self.source[digits_start..self.offset];
        if digits.is_empty()
            || digits.len() > 16
            || self
                .peek()
                .is_some_and(|ch| Self::is_identifier_continue(ch) || ch == '.')
        {
            while self
                .peek()
                .is_some_and(|ch| Self::is_identifier_continue(ch) || ch == '.')
            {
                self.advance();
            }
            return Err(self.invalid_number());
        }

        let value = u64::from_str_radix(digits, 16)
            .expect("a non-empty hexadecimal literal of at most 16 digits fits U64");
        self.add_token(TokenKind::U64Literal(value))
    }

    fn number(&mut self) -> Result<(), Diagnostic> {
        self.consume_digits();

        if self.peek() == Some('.') {
            self.advance();

            if !self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                return Err(self.invalid_number());
            }

            self.consume_digits();
        }

        if matches!(self.peek(), Some('e' | 'E')) {
            self.advance();

            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }

            if !self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                return Err(self.invalid_number());
            }

            self.consume_digits();
        }

        let number_end = self.offset;
        let unit = if self.consume_if('m') {
            if self.consume_if('s') {
                Some(DurationUnit::Milliseconds)
            } else {
                return Err(self.invalid_number());
            }
        } else if self.consume_if('s') {
            Some(DurationUnit::Seconds)
        } else {
            None
        };

        if self
            .peek()
            .is_some_and(|ch| Self::is_identifier_continue(ch) || ch == '.')
        {
            return Err(self.invalid_number());
        }

        let value = self.source[self.start..number_end]
            .parse::<f64>()
            .expect("the numeric grammar was checked before parsing");

        let kind = match unit {
            Some(unit) => TokenKind::Duration { value, unit },
            None => TokenKind::Number(value),
        };
        self.add_token(kind)?;

        Ok(())
    }

    fn consume_digits(&mut self) {
        while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            self.advance();
        }
    }

    fn invalid_number(&mut self) -> Diagnostic {
        while self
            .peek()
            .is_some_and(|ch| Self::is_identifier_continue(ch) || ch == '.')
        {
            self.advance();
        }

        let literal = &self.source[self.start..self.offset];
        self.error(
            ErrorCode::InvalidNumberOrDuration,
            format!("invalid number or duration `{literal}`"),
            "use forms like `42`, `0.5`, `1e3`, `250ms`, or `2s`",
        )
    }

    fn is_identifier_continue(ch: char) -> bool {
        ch.is_ascii_alphanumeric() || ch == '_'
    }

    fn consume_if(&mut self, expected: char) -> bool {
        if self.peek() != Some(expected) {
            return false;
        }
        self.advance();
        true
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.offset += ch.len_utf8();
        Some(ch)
    }

    fn peek(&self) -> Option<char> {
        self.source.get(self.offset..)?.chars().next()
    }

    fn peek_next(&self) -> Option<char> {
        self.source.get(self.offset + 1..)?.chars().next()
    }

    fn add_token(&mut self, kind: TokenKind) -> Result<(), Diagnostic> {
        let span = SourceSpan::new(self.source_id, self.start, self.offset)
            .expect("the lexer should produce valid spans");
        self.ensure_token_budget(span)?;
        self.tokens.push(Token::new(kind, span));
        Ok(())
    }

    fn ensure_token_budget(&self, span: SourceSpan) -> Result<(), Diagnostic> {
        if self.tokens.len() < self.max_tokens {
            return Ok(());
        }
        Err(Diagnostic::error(
            ErrorCode::TokenLimit,
            "too many tokens in source",
            DiagnosticLabel::new(
                span,
                format!(
                    "this token exceeds the configured maximum of {}",
                    self.max_tokens
                ),
            ),
        ))
    }

    fn error(
        &self,
        code: ErrorCode,
        message: impl Into<String>,
        label: impl Into<String>,
    ) -> Diagnostic {
        let span = SourceSpan::new(self.source_id, self.start, self.offset)
            .expect("the lexer should produce valid spans");
        Diagnostic::error(code, message, DiagnosticLabel::new(span, label))
    }
}
