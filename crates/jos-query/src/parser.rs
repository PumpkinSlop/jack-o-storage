//! Query parser, matching RS2 `query.parser`.

use std::fmt;

use crate::lexer::{Token, TokenType};

/// Operator associativity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Associativity {
    /// Left.
    Left,
    /// Right.
    Right,
}

/// Binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operator {
    /// Precedence (higher binds tighter).
    pub level: i32,
    /// Associativity.
    pub associativity: Associativity,
}

impl Operator {
    /// Construct.
    #[must_use]
    pub const fn new(level: i32, associativity: Associativity) -> Self {
        Self {
            level,
            associativity,
        }
    }
}

/// Binary operator table.
#[derive(Clone, Default)]
pub struct ParserOperatorMappings {
    map: std::collections::HashMap<String, Operator>,
}

impl ParserOperatorMappings {
    /// RS2 `DEFAULT_MAPPINGS`.
    #[must_use]
    pub fn default_mappings() -> Self {
        Self::new()
            .add_binary_operator("||", Operator::new(0, Associativity::Left))
            .add_binary_operator("&&", Operator::new(1, Associativity::Left))
    }

    /// Empty.
    #[must_use]
    pub fn new() -> Self {
        Self {
            map: std::collections::HashMap::new(),
        }
    }

    /// Register.
    #[must_use]
    pub fn add_binary_operator(mut self, content: impl Into<String>, operator: Operator) -> Self {
        self.map.insert(content.into(), operator);
        self
    }

    /// Lookup.
    #[must_use]
    pub fn get_operator(&self, token: &Token) -> Operator {
        self.map[&token.content]
    }
}

/// Parse error.
#[derive(Debug, Clone)]
pub struct ParserException {
    /// Message.
    pub message: String,
    /// Offending token.
    pub token: Token,
}

impl fmt::Display for ParserException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ParserException {}

/// AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// Literal.
    Literal(LiteralNode),
    /// Binary op.
    BinOp(BinOpNode),
    /// Unary op.
    UnaryOp(UnaryOpNode),
    /// Parentheses group.
    Paren(ParenNode),
}

impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Literal(n) => write!(f, "{n}"),
            Self::BinOp(n) => write!(f, "{n}"),
            Self::UnaryOp(n) => write!(f, "{n}"),
            Self::Paren(n) => write!(f, "{n}"),
        }
    }
}

/// Literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralNode {
    /// Token.
    pub token: Token,
}

impl fmt::Display for LiteralNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.token.content)
    }
}

/// Binary operator node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinOpNode {
    /// Left.
    pub left: Box<Node>,
    /// Right.
    pub right: Box<Node>,
    /// Operator token.
    pub bin_op: Token,
}

impl fmt::Display for BinOpNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({} {} {})", self.left, self.bin_op.content, self.right)
    }
}

/// Unary operator node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnaryOpNode {
    /// Target.
    pub node: Box<Node>,
    /// Operator.
    pub operator: Token,
}

impl fmt::Display for UnaryOpNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.operator.content, self.node)
    }
}

/// Parenthesized node list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParenNode {
    /// Children.
    pub nodes: Vec<Node>,
}

impl fmt::Display for ParenNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = self
            .nodes
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        write!(f, "({inner})")
    }
}

/// Pratt parser.
pub struct Parser {
    tokens: Vec<Token>,
    nodes: Vec<Node>,
    operator_mappings: ParserOperatorMappings,
    position: usize,
}

impl Parser {
    /// Construct.
    #[must_use]
    pub fn new(tokens: Vec<Token>, operator_mappings: ParserOperatorMappings) -> Self {
        Self {
            tokens,
            nodes: Vec::new(),
            operator_mappings,
            position: 0,
        }
    }

    /// Parse. Returns Err on failure.
    pub fn parse(&mut self) -> Result<(), ParserException> {
        while self.is_not_eof() {
            let node = self.parse_expression(0)?;
            self.nodes.push(node);
        }
        Ok(())
    }

    fn parse_expression(&mut self, min_precedence: i32) -> Result<Node, ParserException> {
        let mut lhs = self.parse_atom()?;
        while let Some(cur) = self.current_or_null() {
            if cur.token_type != TokenType::BinOp {
                break;
            }
            let current_op = self.operator_mappings.get_operator(cur);
            if current_op.level < min_precedence {
                break;
            }
            let next_min = if current_op.associativity == Associativity::Left {
                current_op.level + 1
            } else {
                current_op.level
            };
            let op_token = cur.clone();
            self.next();
            if !self.is_not_eof() {
                return Err(ParserException {
                    message: "Unfinished binary operator expression".into(),
                    token: op_token,
                });
            }
            let rhs = self.parse_expression(next_min)?;
            lhs = Node::BinOp(BinOpNode {
                left: Box::new(lhs),
                right: Box::new(rhs),
                bin_op: op_token,
            });
        }
        Ok(lhs)
    }

    fn parse_atom(&mut self) -> Result<Node, ParserException> {
        self.parse_paren()
    }

    fn parse_paren(&mut self) -> Result<Node, ParserException> {
        let current = self.current()?.clone();
        if current.token_type == TokenType::ParenOpen {
            self.next();
            if !self.is_not_eof() {
                return Err(ParserException {
                    message: "Unclosed parenthesis".into(),
                    token: current,
                });
            }
            let mut nodes_in_paren = Vec::new();
            loop {
                let node = self.parse_expression(0)?;
                nodes_in_paren.push(node);
                match self.current_or_null() {
                    None => {
                        return Err(ParserException {
                            message: "Expected ')'".into(),
                            token: self.tokens.last().cloned().unwrap(),
                        });
                    }
                    Some(tok) if tok.token_type == TokenType::ParenClose && tok.content == ")" => {
                        self.next();
                        break;
                    }
                    Some(_) => {}
                }
            }
            return Ok(Node::Paren(ParenNode {
                nodes: nodes_in_paren,
            }));
        }
        self.parse_unary_op()
    }

    fn parse_unary_op(&mut self) -> Result<Node, ParserException> {
        let maybe = self.current()?.clone();
        if maybe.token_type == TokenType::UnaryOp {
            self.next();
            if !self.is_not_eof() {
                return Err(ParserException {
                    message: "Unary operator has no target".into(),
                    token: maybe,
                });
            }
            return Ok(Node::UnaryOp(UnaryOpNode {
                node: Box::new(self.parse_atom()?),
                operator: maybe,
            }));
        }
        self.parse_literal()
    }

    fn parse_literal(&mut self) -> Result<Node, ParserException> {
        let current = self.current()?.clone();
        if matches!(
            current.token_type,
            TokenType::Identifier | TokenType::FloatingNumber | TokenType::IntegerNumber
        ) {
            self.next();
            Ok(Node::Literal(LiteralNode { token: current }))
        } else {
            Err(ParserException {
                message: format!("Unexpected token {}", current.content),
                token: current,
            })
        }
    }

    fn is_not_eof(&self) -> bool {
        self.position < self.tokens.len()
    }

    fn next(&mut self) {
        self.position += 1;
    }

    fn current(&self) -> Result<&Token, ParserException> {
        self.tokens
            .get(self.position)
            .ok_or_else(|| ParserException {
                message: "Unexpected end of tokens".into(),
                token: self.tokens.last().cloned().unwrap_or_else(|| Token {
                    content: String::new(),
                    token_type: TokenType::Identifier,
                    position: crate::lexer::TokenPosition {
                        source: crate::lexer::Source::new("<eof>", ""),
                        range: crate::lexer::TokenRange::new(0, 0, 0, 0),
                    },
                }),
            })
    }

    fn current_or_null(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    /// Parsed nodes.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::{Source, TokenPosition, TokenRange};

    fn dummy_pos() -> TokenPosition {
        TokenPosition {
            source: Source::new("<dummy>", ""),
            range: TokenRange::new(0, 0, 0, 0),
        }
    }

    struct ParserBuilder {
        tokens: Vec<Token>,
        mappings: ParserOperatorMappings,
    }

    impl ParserBuilder {
        fn new() -> Self {
            Self {
                tokens: Vec::new(),
                mappings: ParserOperatorMappings::new()
                    .add_binary_operator("=", Operator::new(0, Associativity::Right))
                    .add_binary_operator("||", Operator::new(1, Associativity::Left))
                    .add_binary_operator("&&", Operator::new(2, Associativity::Left))
                    .add_binary_operator("+", Operator::new(3, Associativity::Left))
                    .add_binary_operator("-", Operator::new(3, Associativity::Left))
                    .add_binary_operator("*", Operator::new(4, Associativity::Left))
                    .add_binary_operator("/", Operator::new(4, Associativity::Left))
                    .add_binary_operator("^", Operator::new(5, Associativity::Right)),
            }
        }

        fn token(mut self, content: &str, ty: TokenType) -> Self {
            self.tokens.push(Token::new(content, ty, dummy_pos()));
            self
        }

        fn get_nodes(self) -> Result<Vec<Node>, ParserException> {
            let mut parser = Parser::new(self.tokens, self.mappings);
            parser.parse()?;
            Ok(parser.nodes().to_vec())
        }
    }

    #[test]
    fn test_identifier_literal() {
        let nodes = ParserBuilder::new()
            .token("hello", TokenType::Identifier)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].to_string(), "hello");
    }

    #[test]
    fn test_number_literal() {
        let nodes = ParserBuilder::new()
            .token("1", TokenType::IntegerNumber)
            .token("2.345", TokenType::FloatingNumber)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "1");
        assert_eq!(nodes[1].to_string(), "2.345");
    }

    #[test]
    fn test_simple_binary_operator() {
        let nodes = ParserBuilder::new()
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("2", TokenType::IntegerNumber)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(1 + 2)");
    }

    #[test]
    fn test_left_to_right_binary_operator_associativity() {
        let nodes = ParserBuilder::new()
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("2", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("3", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("4", TokenType::IntegerNumber)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(((1 + 2) + 3) + 4)");
    }

    #[test]
    fn test_right_to_left_binary_operator_associativity() {
        let nodes = ParserBuilder::new()
            .token("1", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("2", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("3", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("4", TokenType::IntegerNumber)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(1 ^ (2 ^ (3 ^ 4)))");
    }

    #[test]
    fn test_binary_operator_associativity() {
        let nodes = ParserBuilder::new()
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("2", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("3", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("4", TokenType::IntegerNumber)
            .token("*", TokenType::BinOp)
            .token("5", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("6", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("7", TokenType::IntegerNumber)
            .get_nodes()
            .unwrap();
        assert_eq!(
            nodes[0].to_string(),
            "(((1 + 2) + 3) + (4 * (5 ^ (6 ^ 7))))"
        );
    }

    #[test]
    fn test_binary_operator_precedence() {
        let nodes = ParserBuilder::new()
            .token("x", TokenType::Identifier)
            .token("=", TokenType::BinOp)
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("2", TokenType::IntegerNumber)
            .token("*", TokenType::BinOp)
            .token("3", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("4", TokenType::IntegerNumber)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(x = ((1 + (2 * 3)) + 4))");
    }

    #[test]
    fn test_logical_operator_precedence() {
        let nodes = ParserBuilder::new()
            .token("x", TokenType::Identifier)
            .token("&&", TokenType::BinOp)
            .token("y", TokenType::Identifier)
            .token("||", TokenType::BinOp)
            .token("z", TokenType::Identifier)
            .token("&&", TokenType::BinOp)
            .token("a", TokenType::Identifier)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "((x && y) || (z && a))");
    }

    #[test]
    fn test_unary_operators() {
        let nodes = ParserBuilder::new()
            .token("!", TokenType::UnaryOp)
            .token("true", TokenType::Identifier)
            .token("++", TokenType::UnaryOp)
            .token("x", TokenType::Identifier)
            .token("!", TokenType::UnaryOp)
            .token("(", TokenType::ParenOpen)
            .token("x", TokenType::Identifier)
            .token("&&", TokenType::BinOp)
            .token("y", TokenType::Identifier)
            .token(")", TokenType::ParenClose)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].to_string(), "!true");
        assert_eq!(nodes[1].to_string(), "++x");
        assert_eq!(nodes[2].to_string(), "!((x && y))");
    }

    #[test]
    fn test_unary_operator_with_no_target() {
        let e = ParserBuilder::new()
            .token("!", TokenType::UnaryOp)
            .get_nodes()
            .unwrap_err();
        assert_eq!(e.message, "Unary operator has no target");
        assert_eq!(e.token.content, "!");
    }

    #[test]
    fn test_parenthesis() {
        let nodes = ParserBuilder::new()
            .token("(", TokenType::ParenOpen)
            .token("1", TokenType::IntegerNumber)
            .token(")", TokenType::ParenClose)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(1)");
    }

    #[test]
    fn test_nested_parenthesis() {
        let nodes = ParserBuilder::new()
            .token("(", TokenType::ParenOpen)
            .token("(", TokenType::ParenOpen)
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("1", TokenType::IntegerNumber)
            .token("*", TokenType::BinOp)
            .token("(", TokenType::ParenOpen)
            .token("2", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("4", TokenType::IntegerNumber)
            .token(")", TokenType::ParenClose)
            .token(")", TokenType::ParenClose)
            .token(")", TokenType::ParenClose)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(((1 + (1 * ((2 ^ 4))))))");
    }

    #[test]
    fn test_unbalanced_parenthesis() {
        let e = ParserBuilder::new()
            .token("(", TokenType::ParenOpen)
            .token("(", TokenType::ParenOpen)
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .token("1", TokenType::IntegerNumber)
            .token("*", TokenType::BinOp)
            .token("(", TokenType::ParenOpen)
            .token("2", TokenType::IntegerNumber)
            .token("^", TokenType::BinOp)
            .token("4", TokenType::IntegerNumber)
            .token(")", TokenType::ParenClose)
            .token(")", TokenType::ParenClose)
            .get_nodes()
            .unwrap_err();
        assert_eq!(e.message, "Expected ')'");
        assert_eq!(e.token.content, ")");
    }

    #[test]
    fn test_unclosed_parenthesis() {
        let e = ParserBuilder::new()
            .token("(", TokenType::ParenOpen)
            .get_nodes()
            .unwrap_err();
        assert_eq!(e.message, "Unclosed parenthesis");
        assert_eq!(e.token.content, "(");
    }

    #[test]
    fn test_multiple_expressions_in_parenthesis() {
        let nodes = ParserBuilder::new()
            .token("(", TokenType::ParenOpen)
            .token("a", TokenType::Identifier)
            .token("b", TokenType::Identifier)
            .token(")", TokenType::ParenClose)
            .get_nodes()
            .unwrap();
        assert_eq!(nodes[0].to_string(), "(a b)");
    }

    #[test]
    fn test_unfinished_binary_operator_expression() {
        let e = ParserBuilder::new()
            .token("1", TokenType::IntegerNumber)
            .token("+", TokenType::BinOp)
            .get_nodes()
            .unwrap_err();
        assert_eq!(e.message, "Unfinished binary operator expression");
        assert_eq!(e.token.content, "+");
    }
}
