//! Evaluate a grid search query against an item name and stored amount.
//!
//! Identifier literals are case-insensitive substrings of the name. `&&` / `||` /
//! `!` follow RS2. Amount unaries (`>`, `>=`, `<`, `<=`, `=`) compare stored count.

use crate::lexer::{Lexer, LexerTokenMappings, Source, TokenType};
use crate::parser::{Node, Parser, ParserException, ParserOperatorMappings};

/// Parse `query` into AST nodes (space-separated expressions AND together).
pub fn parse_query(query: &str) -> Result<Vec<Node>, String> {
    let mut lexer = Lexer::new(
        Source::new("<query>", query),
        LexerTokenMappings::default_mappings(),
    );
    lexer.scan().map_err(|e| e.to_string())?;
    let mut parser = Parser::new(
        lexer.tokens().to_vec(),
        ParserOperatorMappings::default_mappings(),
    );
    parser.parse().map_err(|e: ParserException| e.to_string())?;
    Ok(parser.nodes().to_vec())
}

/// True when `name` / `amount` satisfy `query`. Empty query matches all.
pub fn matches_item(query: &str, name: &str, amount: i64) -> Result<bool, String> {
    let nodes = parse_query(query)?;
    if nodes.is_empty() {
        return Ok(true);
    }
    Ok(nodes.iter().all(|n| eval(n, name, amount)))
}

fn eval(node: &Node, name: &str, amount: i64) -> bool {
    match node {
        Node::Literal(lit) => match lit.token.token_type {
            TokenType::IntegerNumber | TokenType::FloatingNumber => {
                lit.token.content.parse::<i64>().is_ok_and(|n| n == amount)
            }
            _ => name
                .to_ascii_lowercase()
                .contains(&lit.token.content.to_ascii_lowercase()),
        },
        Node::BinOp(op) => {
            let l = eval(&op.left, name, amount);
            let r = eval(&op.right, name, amount);
            match op.bin_op.content.as_str() {
                "||" => l || r,
                _ => l && r,
            }
        }
        Node::UnaryOp(op) => match op.operator.content.as_str() {
            "!" => !eval(&op.node, name, amount),
            ">" => amount_cmp(&op.node, amount, |a, b| a > b),
            ">=" => amount_cmp(&op.node, amount, |a, b| a >= b),
            "<" => amount_cmp(&op.node, amount, |a, b| a < b),
            "<=" => amount_cmp(&op.node, amount, |a, b| a <= b),
            "=" => amount_cmp(&op.node, amount, |a, b| a == b),
            _ => eval(&op.node, name, amount),
        },
        Node::Paren(p) => p.nodes.iter().all(|n| eval(n, name, amount)),
    }
}

fn amount_cmp(node: &Node, amount: i64, cmp: impl Fn(i64, i64) -> bool) -> bool {
    match node {
        Node::Literal(lit) => lit
            .token
            .content
            .parse::<i64>()
            .is_ok_and(|n| cmp(amount, n)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_is_substring() {
        assert!(matches_item("oak", "minecraft:oak_log", 8).unwrap());
        assert!(!matches_item("birch", "minecraft:oak_log", 8).unwrap());
        assert!(matches_item("OAK", "minecraft:oak_log", 8).unwrap());
    }

    #[test]
    fn boolean_ops_and_not() {
        assert!(matches_item("oak && log", "minecraft:oak_log", 1).unwrap());
        assert!(!matches_item("oak && birch", "minecraft:oak_log", 1).unwrap());
        assert!(matches_item("oak || birch", "minecraft:oak_log", 1).unwrap());
        assert!(matches_item("!birch", "minecraft:oak_log", 1).unwrap());
        assert!(!matches_item("!oak", "minecraft:oak_log", 1).unwrap());
    }

    #[test]
    fn amount_unaries() {
        assert!(matches_item(">10", "minecraft:dirt", 11).unwrap());
        assert!(!matches_item(">10", "minecraft:dirt", 10).unwrap());
        assert!(matches_item(">=10", "minecraft:dirt", 10).unwrap());
        assert!(matches_item("=64", "minecraft:dirt", 64).unwrap());
        assert!(matches_item("dirt && >5", "minecraft:dirt", 8).unwrap());
    }

    #[test]
    fn empty_matches_all() {
        assert!(matches_item("", "minecraft:stone", 1).unwrap());
    }
}
