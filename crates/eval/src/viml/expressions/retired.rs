//! Retired `viml/parser/expressions.c` node-arity table and ABI layout check.
#![allow(non_upper_case_globals)]
use super::Node;

/// `node_maxchildren`, indexed by `ExprASTNodeType`.
pub static node_maxchildren: [u8; 39] = [
    0, // Missing
    2, // OpMissing
    2, // Ternary
    2, // TernaryValue
    0, // Register
    2, // Subscript
    1, // ListLiteral
    1, // UnaryPlus
    2, // BinaryPlus
    1, // Nested
    2, // Call
    0, // PlainIdentifier
    0, // PlainKey
    2, // ComplexIdentifier
    1, // UnknownFigure
    2, // Lambda
    1, // DictLiteral
    1, // CurlyBracesIdentifier
    2, // Comma
    2, // Colon
    2, // Arrow
    2, // Comparison
    2, // Concat
    2, // ConcatOrSubscript
    0, // Integer
    0, // Float
    0, // SingleQuotedString
    0, // DoubleQuotedString
    2, // Or
    2, // And
    1, // UnaryMinus
    2, // BinaryMinus
    1, // Not
    2, // Multiplication
    2, // Division
    2, // Mod
    0, // Option
    0, // Environment
    2, // Assignment
];

// The original file's `_Static_assert`s on the Rust expression node ABI.
const _: () = assert!(size_of::<Node>() == 72 && core::mem::offset_of!(Node, data) == 48);
