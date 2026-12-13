//! Grid search query lexer and parser.
//!
//! Ported from Refined Storage 2 `refinedstorage-query-parser`
//! (https://github.com/refinedmods/refinedstorage2).
//! Copyright (c) 2020-2026 Refined Mods, MIT.

mod eval;
mod lexer;
mod parser;

pub use eval::{matches_item, parse_query};
pub use lexer::{
    Lexer, LexerException, LexerPosition, LexerTokenMapping, LexerTokenMappings, Source,
    SyntaxHighlightedCharacter, SyntaxHighlighter, SyntaxHighlighterColors, Token, TokenPosition,
    TokenRange, TokenType,
};
pub use parser::{
    Associativity, BinOpNode, LiteralNode, Node, Operator, ParenNode, Parser, ParserException,
    ParserOperatorMappings, UnaryOpNode,
};
