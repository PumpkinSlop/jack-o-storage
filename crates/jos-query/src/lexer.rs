//! Query lexer, matching RS2 `query.lexer`.

use std::fmt;

/// Source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Name (e.g. `<test>`).
    pub name: String,
    /// Content.
    pub content: String,
}

impl Source {
    /// Construct.
    #[must_use]
    pub fn new(name: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            content: content.into(),
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Source{{name='{}'}}", self.name)
    }
}

/// Inclusive token range (1-based columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenRange {
    /// Start line.
    pub start_line: i32,
    /// Start column.
    pub start_column: i32,
    /// End line.
    pub end_line: i32,
    /// End column.
    pub end_column: i32,
}

impl TokenRange {
    /// Construct.
    #[must_use]
    pub const fn new(start_line: i32, start_column: i32, end_line: i32, end_column: i32) -> Self {
        Self {
            start_line,
            start_column,
            end_line,
            end_column,
        }
    }
}

impl fmt::Display for TokenRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{} - {}:{}",
            self.start_line, self.start_column, self.end_line, self.end_column
        )
    }
}

/// Token location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenPosition {
    /// Source.
    pub source: Source,
    /// Range.
    pub range: TokenRange,
}

impl fmt::Display for TokenPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TokenPosition{{source={}, range={}}}",
            self.source, self.range
        )
    }
}

/// Token kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    /// Integer.
    IntegerNumber,
    /// Float.
    FloatingNumber,
    /// Identifier / quoted string.
    Identifier,
    /// `(`.
    ParenOpen,
    /// `)`.
    ParenClose,
    /// Binary operator.
    BinOp,
    /// Unary operator.
    UnaryOp,
}

/// A scanned token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Text content (quotes stripped for strings).
    pub content: String,
    /// Kind.
    pub token_type: TokenType,
    /// Position.
    pub position: TokenPosition,
}

impl Token {
    /// Construct.
    #[must_use]
    pub fn new(content: impl Into<String>, token_type: TokenType, position: TokenPosition) -> Self {
        Self {
            content: content.into(),
            token_type,
            position,
        }
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Token{{content='{}', type={:?}, position={}}}",
            self.content, self.token_type, self.position
        )
    }
}

/// Mapping from a literal to a token type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexerTokenMapping {
    /// Literal.
    pub value: String,
    /// Type.
    pub token_type: TokenType,
}

impl LexerTokenMapping {
    /// Construct.
    #[must_use]
    pub fn new(value: impl Into<String>, token_type: TokenType) -> Self {
        Self {
            value: value.into(),
            token_type,
        }
    }
}

/// Ordered token mappings (longest match first).
#[derive(Clone)]
pub struct LexerTokenMappings {
    mappings: Vec<LexerTokenMapping>,
}

impl LexerTokenMappings {
    /// RS2 `DEFAULT_MAPPINGS`.
    #[must_use]
    pub fn default_mappings() -> Self {
        Self::new()
            .add_mapping(LexerTokenMapping::new("!", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("@", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("$", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("#", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new(">", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new(">=", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("<", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("<=", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("=", TokenType::UnaryOp))
            .add_mapping(LexerTokenMapping::new("&&", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("||", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("(", TokenType::ParenOpen))
            .add_mapping(LexerTokenMapping::new(")", TokenType::ParenClose))
    }

    /// Empty.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mappings: Vec::new(),
        }
    }

    /// Add a mapping, keeping longest-first then reverse-lexicographic order.
    #[must_use]
    pub fn add_mapping(mut self, mapping: LexerTokenMapping) -> Self {
        self.mappings.push(mapping);
        self.mappings.sort_by(|a, b| {
            let cmp = b.value.len().cmp(&a.value.len());
            if cmp == std::cmp::Ordering::Equal {
                b.value.cmp(&a.value)
            } else {
                cmp
            }
        });
        self
    }

    /// Whether a mapping matches at `position`.
    #[must_use]
    pub fn has_mapping(&self, position: &LexerPosition, source: &Source) -> bool {
        self.find_mapping(position, source).is_some()
    }

    /// First matching mapping.
    #[must_use]
    pub fn find_mapping(
        &self,
        position: &LexerPosition,
        source: &Source,
    ) -> Option<&LexerTokenMapping> {
        let end = position.end_index;
        let content = source.content.as_str();
        for mapping in &self.mappings {
            let len = mapping.value.len();
            if end + len <= content.len() && content[end..end + len] == mapping.value {
                return Some(mapping);
            }
        }
        None
    }
}

impl Default for LexerTokenMappings {
    fn default() -> Self {
        Self::default_mappings()
    }
}

/// Scan cursor.
#[derive(Debug, Clone)]
pub struct LexerPosition {
    start_index: usize,
    end_index: usize,
    start_line: i32,
    end_line: i32,
    start_column: i32,
    end_column: i32,
}

impl Default for LexerPosition {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPosition {
    /// Start of file.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            start_index: 0,
            end_index: 0,
            start_line: 1,
            end_line: 1,
            start_column: 1,
            end_column: 1,
        }
    }

    /// Next line.
    pub fn next_line(&mut self) {
        self.end_line += 1;
        self.end_column = 1;
    }

    /// Advance one.
    pub fn advance(&mut self) {
        self.advance_n(1);
    }

    /// Advance `n`.
    pub fn advance_n(&mut self, n: usize) {
        self.end_index += n;
        self.end_column += n as i32;
    }

    /// Commit start = end.
    pub fn reset(&mut self) {
        self.start_index = self.end_index;
        self.start_line = self.end_line;
        self.start_column = self.end_column;
    }

    /// Advance then reset.
    pub fn advance_and_reset(&mut self) {
        self.advance();
        self.reset();
    }

    /// Current range (end column inclusive, minus one like RS2).
    #[must_use]
    pub fn create_range(&self) -> TokenRange {
        TokenRange::new(
            self.start_line,
            self.start_column,
            self.end_line,
            self.end_column - 1,
        )
    }

    /// Start index.
    #[must_use]
    pub const fn start_index(&self) -> usize {
        self.start_index
    }

    /// End index.
    #[must_use]
    pub const fn get_end_index(&self) -> usize {
        self.end_index
    }
}

/// Lexer failure.
#[derive(Debug, Clone)]
pub struct LexerException {
    /// Range.
    pub range: TokenRange,
    /// Message.
    pub message: String,
}

impl fmt::Display for LexerException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for LexerException {}

/// Lexer.
pub struct Lexer {
    source: Source,
    tokens: Vec<Token>,
    position: LexerPosition,
    token_mappings: LexerTokenMappings,
}

impl Lexer {
    /// Construct.
    #[must_use]
    pub fn new(source: Source, token_mappings: LexerTokenMappings) -> Self {
        Self {
            source,
            tokens: Vec::new(),
            position: LexerPosition::new(),
            token_mappings,
        }
    }

    /// Scan. Panics with [`LexerException`] payload via panic to match RS2 runtime exceptions,
    /// but also returns Result for Rust callers.
    pub fn scan(&mut self) -> Result<(), LexerException> {
        match self.scan_inner() {
            Ok(()) => Ok(()),
            Err(e) => {
                // Tests use Result; also keep message/range.
                Err(e)
            }
        }
    }

    /// Scan, panicking like RS2.
    pub fn scan_unchecked(&mut self) {
        if let Err(e) = self.scan() {
            panic!("{e}");
        }
    }

    fn scan_inner(&mut self) -> Result<(), LexerException> {
        while self.is_not_eof() {
            let current = self.current();
            if current == '\r' {
                self.position.advance_and_reset();
            } else if current == '\n' {
                self.position.advance();
                self.position.next_line();
                self.position.reset();
            } else if current == ' ' {
                self.position.advance_and_reset();
            } else if self
                .token_mappings
                .has_mapping(&self.position, &self.source)
            {
                let mapping = self
                    .token_mappings
                    .find_mapping(&self.position, &self.source)
                    .expect("has_mapping")
                    .clone();
                self.position.advance_n(mapping.value.len());
                self.add_token(mapping.token_type, None);
            } else if current.is_ascii_digit() {
                self.scan_number()?;
            } else if current == '"' {
                self.scan_string()?;
            } else if is_valid_identifier(current) {
                self.scan_identifier();
            } else {
                self.position.advance();
                return Err(LexerException {
                    range: self.position.create_range(),
                    message: format!("Unexpected '{current}'"),
                });
            }
        }
        Ok(())
    }

    fn scan_number(&mut self) -> Result<(), LexerException> {
        while self.is_not_eof() && self.current().is_ascii_digit() {
            self.position.advance();
        }
        if self.is_not_eof() && self.current() == '.' {
            self.scan_floating_point_number()?;
        } else if self.scan_number_with_immediate_proceeding_identifier() {
            self.add_token(TokenType::Identifier, None);
        } else {
            self.add_token(TokenType::IntegerNumber, None);
        }
        Ok(())
    }

    fn scan_floating_point_number(&mut self) -> Result<(), LexerException> {
        self.position.advance();
        if !self.is_not_eof() {
            return Err(LexerException {
                range: self.position.create_range(),
                message: "Unexpected end of number".into(),
            });
        }
        if !self.current().is_ascii_digit() {
            return Err(LexerException {
                range: self.position.create_range(),
                message: "Invalid floating point number".into(),
            });
        }
        while self.is_not_eof() && self.current().is_ascii_digit() {
            self.position.advance();
        }
        if self.scan_number_with_immediate_proceeding_identifier() {
            self.add_token(TokenType::Identifier, None);
        } else {
            self.add_token(TokenType::FloatingNumber, None);
        }
        Ok(())
    }

    fn scan_number_with_immediate_proceeding_identifier(&mut self) -> bool {
        if self.is_not_eof() && is_valid_identifier(self.current()) {
            while self.is_not_eof() && is_valid_identifier(self.current()) {
                self.position.advance();
            }
            true
        } else {
            false
        }
    }

    fn scan_identifier(&mut self) {
        while self.is_not_eof() && is_valid_identifier(self.current()) {
            self.position.advance();
        }
        self.add_token(TokenType::Identifier, None);
    }

    fn scan_string(&mut self) -> Result<(), LexerException> {
        loop {
            self.position.advance();
            if !(self.is_not_eof() && self.current() != '"') {
                break;
            }
        }
        if !self.is_not_eof() {
            return Err(LexerException {
                range: self.position.create_range(),
                message: "Unexpected end of string".into(),
            });
        }
        self.position.advance();
        self.add_token(
            TokenType::Identifier,
            Some(|content: &str| content[1..content.len() - 1].to_string()),
        );
        Ok(())
    }

    fn is_not_eof(&self) -> bool {
        self.position.end_index < self.source.content.len()
    }

    fn current(&self) -> char {
        self.source.content[self.position.end_index..]
            .chars()
            .next()
            .unwrap_or('\0')
    }

    fn add_token(&mut self, token_type: TokenType, modifier: Option<fn(&str) -> String>) {
        let raw = &self.source.content[self.position.start_index..self.position.end_index];
        let token_content = match modifier {
            Some(m) => m(raw),
            None => raw.to_string(),
        };
        let token_position = TokenPosition {
            source: self.source.clone(),
            range: self.position.create_range(),
        };
        self.tokens
            .push(Token::new(token_content, token_type, token_position));
        self.position.reset();
    }

    /// Scanned tokens.
    #[must_use]
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }
}

fn is_valid_identifier(c: char) -> bool {
    c == '_' || c == '/' || c.is_ascii_alphanumeric()
}

/// Highlighted character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxHighlightedCharacter {
    /// Character as string.
    pub character: String,
    /// Color name.
    pub color: String,
}

impl SyntaxHighlightedCharacter {
    /// Construct.
    #[must_use]
    pub fn new(character: impl Into<String>, color: impl Into<String>) -> Self {
        Self {
            character: character.into(),
            color: color.into(),
        }
    }
}

/// Color table.
#[derive(Clone)]
pub struct SyntaxHighlighterColors {
    colors: std::collections::HashMap<TokenType, String>,
    default_color: String,
}

impl SyntaxHighlighterColors {
    /// RS2 `DEFAULT_COLORS`.
    #[must_use]
    pub fn default_colors() -> Self {
        Self::new("WHITE")
            .set_color(TokenType::Identifier, "WHITE")
            .set_color(TokenType::UnaryOp, "AQUA")
            .set_color(TokenType::BinOp, "AQUA")
            .set_color(TokenType::ParenOpen, "YELLOW")
            .set_color(TokenType::ParenClose, "YELLOW")
            .set_color(TokenType::IntegerNumber, "GREEN")
            .set_color(TokenType::FloatingNumber, "GREEN")
    }

    /// Construct.
    #[must_use]
    pub fn new(default_color: impl Into<String>) -> Self {
        Self {
            colors: std::collections::HashMap::new(),
            default_color: default_color.into(),
        }
    }

    /// Set color for a type.
    #[must_use]
    pub fn set_color(mut self, token_type: TokenType, color: impl Into<String>) -> Self {
        self.colors.insert(token_type, color.into());
        self
    }

    /// Color for type.
    #[must_use]
    pub fn get_color(&self, token_type: TokenType) -> &str {
        self.colors
            .get(&token_type)
            .map(String::as_str)
            .unwrap_or(&self.default_color)
    }

    /// Default color.
    #[must_use]
    pub fn default_color(&self) -> &str {
        &self.default_color
    }
}

/// Syntax highlighter.
pub struct SyntaxHighlighter {
    colors: SyntaxHighlighterColors,
}

impl SyntaxHighlighter {
    /// Construct.
    #[must_use]
    pub fn new(colors: SyntaxHighlighterColors) -> Self {
        Self { colors }
    }

    /// Highlight `text` using `tokens`.
    #[must_use]
    pub fn highlight(&self, text: &str, tokens: &[Token]) -> Vec<SyntaxHighlightedCharacter> {
        let mut characters: Vec<SyntaxHighlightedCharacter> = text
            .chars()
            .map(|c| SyntaxHighlightedCharacter::new(c.to_string(), self.colors.default_color()))
            .collect();
        for token in tokens {
            let begin = (token.position.range.start_column - 1) as usize;
            let end = token.position.range.end_column as usize;
            let color = self.colors.get_color(token.token_type).to_string();
            for item in characters.iter_mut().take(end).skip(begin) {
                item.color = color.clone();
            }
        }
        characters
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE_NAME: &str = "<test>";

    fn test_mappings() -> LexerTokenMappings {
        LexerTokenMappings::new()
            .add_mapping(LexerTokenMapping::new("&&", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("(", TokenType::ParenOpen))
            .add_mapping(LexerTokenMapping::new(")", TokenType::ParenClose))
            .add_mapping(LexerTokenMapping::new("+", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("-", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("||", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("*", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("/", TokenType::BinOp))
            .add_mapping(LexerTokenMapping::new("!", TokenType::UnaryOp))
    }

    fn create_lexer(content: &str) -> Lexer {
        Lexer::new(Source::new(SOURCE_NAME, content), test_mappings())
    }

    fn get_tokens(content: &str) -> Vec<Token> {
        let mut lexer = create_lexer(content);
        lexer.scan().expect("scan");
        lexer.tokens().to_vec()
    }

    fn assert_token(token: &Token, content: &str, ty: TokenType) {
        assert_eq!(token.content, content);
        assert_eq!(token.token_type, ty);
    }

    fn assert_position(pos: &TokenPosition, name: &str, sl: i32, sc: i32, el: i32, ec: i32) {
        assert_eq!(pos.source.name, name);
        assert_eq!(pos.range, TokenRange::new(sl, sc, el, ec));
    }

    #[test]
    fn test_invalid_character() {
        let mut lexer = create_lexer("$hello");
        let e = lexer.scan().unwrap_err();
        assert_eq!(e.message, "Unexpected '$'");
        assert_eq!(e.range, TokenRange::new(1, 1, 1, 1));
    }

    #[test]
    fn test_single_identifier() {
        let tokens = get_tokens("hel1lo");
        assert_eq!(tokens.len(), 1);
        assert_token(&tokens[0], "hel1lo", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 6);
    }

    #[test]
    fn test_multiple_identifiers() {
        let tokens = get_tokens("hello wo1rld baz");
        assert_eq!(tokens.len(), 3);
        assert_token(&tokens[0], "hello", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 5);
        assert_token(&tokens[1], "wo1rld", TokenType::Identifier);
        assert_position(&tokens[1].position, SOURCE_NAME, 1, 7, 1, 12);
        assert_token(&tokens[2], "baz", TokenType::Identifier);
        assert_position(&tokens[2].position, SOURCE_NAME, 1, 14, 1, 16);
    }

    #[test]
    fn test_underscore_in_identifier() {
        let tokens = get_tokens("foo_bar");
        assert_token(&tokens[0], "foo_bar", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 7);
    }

    #[test]
    fn test_slash_in_identifier() {
        let tokens = get_tokens("foo/bar");
        assert_token(&tokens[0], "foo/bar", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 7);
    }

    #[test]
    fn test_underscore_and_slash_in_identifier() {
        let tokens = get_tokens("foo/bar_baz");
        assert_token(&tokens[0], "foo/bar_baz", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 11);
    }

    #[test]
    fn test_multiple_underscore_and_slash_in_identifier() {
        let tokens = get_tokens("foo_bar/ba__z/quux_1/e2//d");
        assert_token(
            &tokens[0],
            "foo_bar/ba__z/quux_1/e2//d",
            TokenType::Identifier,
        );
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 26);
    }

    #[test]
    fn test_slash_operator_with_slash_in_identifier() {
        let tokens = get_tokens("/ foo/ /bar");
        assert_eq!(tokens.len(), 4);
        assert_token(&tokens[0], "/", TokenType::BinOp);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 1);
        assert_token(&tokens[1], "foo/", TokenType::Identifier);
        assert_position(&tokens[1].position, SOURCE_NAME, 1, 3, 1, 6);
        assert_token(&tokens[2], "/", TokenType::BinOp);
        assert_position(&tokens[2].position, SOURCE_NAME, 1, 8, 1, 8);
        assert_token(&tokens[3], "bar", TokenType::Identifier);
        assert_position(&tokens[3].position, SOURCE_NAME, 1, 9, 1, 11);
    }

    #[test]
    fn test_single_string_identifier() {
        let tokens = get_tokens("\"h_el1lo\"");
        assert_token(&tokens[0], "h_el1lo", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 9);
    }

    #[test]
    fn test_multiple_string_identifiers() {
        let tokens = get_tokens("\"hello\" \"_World\" \"baz\"");
        assert_eq!(tokens.len(), 3);
        assert_token(&tokens[0], "hello", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 7);
        assert_token(&tokens[1], "_World", TokenType::Identifier);
        assert_position(&tokens[1].position, SOURCE_NAME, 1, 9, 1, 16);
        assert_token(&tokens[2], "baz", TokenType::Identifier);
        assert_position(&tokens[2].position, SOURCE_NAME, 1, 18, 1, 22);
    }

    #[test]
    fn test_empty_string_identifier() {
        let tokens = get_tokens("\"\"");
        assert_token(&tokens[0], "", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 2);
    }

    #[test]
    fn test_unexpected_end_of_string() {
        let mut lexer = create_lexer("\"hello");
        let e = lexer.scan().unwrap_err();
        assert_eq!(e.message, "Unexpected end of string");
        assert_eq!(e.range, TokenRange::new(1, 1, 1, 6));
    }

    #[test]
    fn test_new_lines() {
        let tokens = get_tokens("hello world\r\r\nbaz\n\n123");
        assert_eq!(tokens.len(), 4);
        assert_token(&tokens[0], "hello", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 5);
        assert_token(&tokens[1], "world", TokenType::Identifier);
        assert_position(&tokens[1].position, SOURCE_NAME, 1, 7, 1, 11);
        assert_token(&tokens[2], "baz", TokenType::Identifier);
        assert_position(&tokens[2].position, SOURCE_NAME, 2, 1, 2, 3);
        assert_token(&tokens[3], "123", TokenType::IntegerNumber);
        assert_position(&tokens[3].position, SOURCE_NAME, 4, 1, 4, 3);
    }

    #[test]
    fn test_integer_number() {
        let tokens = get_tokens("123");
        assert_token(&tokens[0], "123", TokenType::IntegerNumber);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 3);
    }

    #[test]
    fn test_integer_number_with_identifier() {
        let tokens = get_tokens("123 test");
        assert_token(&tokens[0], "123", TokenType::IntegerNumber);
        assert_token(&tokens[1], "test", TokenType::Identifier);
    }

    #[test]
    fn test_floating_number() {
        let tokens = get_tokens("123.45");
        assert_token(&tokens[0], "123.45", TokenType::FloatingNumber);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 6);
    }

    #[test]
    fn test_floating_number_with_identifier() {
        let tokens = get_tokens("123.4 test");
        assert_token(&tokens[0], "123.4", TokenType::FloatingNumber);
        assert_token(&tokens[1], "test", TokenType::Identifier);
    }

    #[test]
    fn test_unexpected_end_of_floating_number() {
        let mut lexer = create_lexer("123.");
        let e = lexer.scan().unwrap_err();
        assert_eq!(e.message, "Unexpected end of number");
        assert_eq!(e.range, TokenRange::new(1, 1, 1, 4));
    }

    #[test]
    fn test_invalid_floating_number() {
        let mut lexer = create_lexer("123.abc");
        let e = lexer.scan().unwrap_err();
        assert_eq!(e.message, "Invalid floating point number");
        assert_eq!(e.range, TokenRange::new(1, 1, 1, 4));
    }

    #[test]
    fn test_integer_number_with_immediate_proceeding_identifier() {
        let tokens = get_tokens("123test");
        assert_token(&tokens[0], "123test", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 7);
    }

    #[test]
    fn test_floating_number_with_immediate_proceeding_identifier() {
        let tokens = get_tokens("123.4test");
        assert_token(&tokens[0], "123.4test", TokenType::Identifier);
        assert_position(&tokens[0].position, SOURCE_NAME, 1, 1, 1, 9);
    }

    #[test]
    fn test_token_mappings() {
        let mut lexer = create_lexer("()+-/*!&&||");
        lexer.scan().unwrap();
        let tokens = lexer.tokens();
        assert_eq!(tokens.len(), 9);
        assert_token(&tokens[0], "(", TokenType::ParenOpen);
        assert_token(&tokens[1], ")", TokenType::ParenClose);
        assert_token(&tokens[2], "+", TokenType::BinOp);
        assert_token(&tokens[3], "-", TokenType::BinOp);
        assert_token(&tokens[4], "/", TokenType::BinOp);
        assert_token(&tokens[5], "*", TokenType::BinOp);
        assert_token(&tokens[6], "!", TokenType::UnaryOp);
        assert_token(&tokens[7], "&&", TokenType::BinOp);
        assert_token(&tokens[8], "||", TokenType::BinOp);
        assert_position(&tokens[7].position, SOURCE_NAME, 1, 8, 1, 9);
        assert_position(&tokens[8].position, SOURCE_NAME, 1, 10, 1, 11);
    }

    #[test]
    fn test_syntax_highlighting() {
        let cases: Vec<(&str, Vec<(&str, &str)>)> = vec![
            ("", vec![]),
            (
                "    ",
                vec![
                    (" ", "WHITE"),
                    (" ", "WHITE"),
                    (" ", "WHITE"),
                    (" ", "WHITE"),
                ],
            ),
            (
                "    !e ",
                vec![
                    (" ", "WHITE"),
                    (" ", "WHITE"),
                    (" ", "WHITE"),
                    (" ", "WHITE"),
                    ("!", "AQUA"),
                    ("e", "WHITE"),
                    (" ", "WHITE"),
                ],
            ),
            (
                "hello",
                vec![
                    ("h", "WHITE"),
                    ("e", "WHITE"),
                    ("l", "WHITE"),
                    ("l", "WHITE"),
                    ("o", "WHITE"),
                ],
            ),
            (
                "(123.45)",
                vec![
                    ("(", "YELLOW"),
                    ("1", "GREEN"),
                    ("2", "GREEN"),
                    ("3", "GREEN"),
                    (".", "GREEN"),
                    ("4", "GREEN"),
                    ("5", "GREEN"),
                    (")", "YELLOW"),
                ],
            ),
        ];
        let highlighter = SyntaxHighlighter::new(SyntaxHighlighterColors::default_colors());
        for (text, expected) in cases {
            let mut lexer = Lexer::new(
                Source::new("test", text),
                LexerTokenMappings::default_mappings(),
            );
            lexer.scan().unwrap();
            let chars = highlighter.highlight(text, lexer.tokens());
            let got: Vec<_> = chars
                .iter()
                .map(|c| (c.character.as_str(), c.color.as_str()))
                .collect();
            assert_eq!(got, expected, "text={text:?}");
        }
    }
}
