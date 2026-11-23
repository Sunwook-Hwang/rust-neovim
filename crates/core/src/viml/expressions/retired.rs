//! Retired `viml/parser/expressions.c` (REOVIM_RUST_CORE): its exported C entry points,
//! the name/arity tables other code reads and the `reovim_viml_expression_host` table now
//! live here. Every scalar host field is the value of the original C initializer and
//! every pointer names the same object or function (checked by
//! `tests/evalrpc_retired_viml_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Ast, Host, Node, Token, reovim_viml_free_ast, reovim_viml_next_token};
use super::{reovim_viml_parse, reovim_viml_token_string};
use crate::viml::retired::{reovim_key_host, reovim_text_gettext, stderr};
use crate::viml::{self, State};
use core::{ffi::c_void, ptr};

/// `static void *reovim_viml_debug_stream(void) { return stderr; }`
unsafe extern "C" fn reovim_viml_debug_stream() -> *mut c_void {
    unsafe { stderr }
}

/// The `static` C callbacks the table named, for the layout test.
#[unsafe(no_mangle)]
pub static reovim_viml_expression_native_callbacks: [unsafe extern "C" fn() -> *mut c_void; 1] =
    [reovim_viml_debug_stream];

/// A C `const char *const name[]` table.
#[repr(transparent)]
pub struct Names<const N: usize>([*const u8; N]);
unsafe impl<const N: usize> Sync for Names<N> {}

const fn s(text: &'static core::ffi::CStr) -> *const u8 {
    text.as_ptr().cast()
}

/// `east_node_type_tab`, indexed by `ExprASTNodeType`.
#[unsafe(no_mangle)]
pub static east_node_type_tab: Names<39> = Names([
    s(c"Missing"),
    s(c"OpMissing"),
    s(c"Ternary"),
    s(c"TernaryValue"),
    s(c"Register"),
    s(c"Subscript"),
    s(c"ListLiteral"),
    s(c"UnaryPlus"),
    s(c"BinaryPlus"),
    s(c"Nested"),
    s(c"Call"),
    s(c"PlainIdentifier"),
    s(c"PlainKey"),
    s(c"ComplexIdentifier"),
    s(c"UnknownFigure"),
    s(c"Lambda"),
    s(c"DictLiteral"),
    s(c"CurlyBracesIdentifier"),
    s(c"Comma"),
    s(c"Colon"),
    s(c"Arrow"),
    s(c"Comparison"),
    s(c"Concat"),
    s(c"ConcatOrSubscript"),
    s(c"Integer"),
    s(c"Float"),
    s(c"SingleQuotedString"),
    s(c"DoubleQuotedString"),
    s(c"Or"),
    s(c"And"),
    s(c"UnaryMinus"),
    s(c"BinaryMinus"),
    s(c"Not"),
    s(c"Multiplication"),
    s(c"Division"),
    s(c"Mod"),
    s(c"Option"),
    s(c"Environment"),
    s(c"Assignment"),
]);

/// `eltkn_cmp_type_tab`, indexed by `ExprComparisonType`.
#[unsafe(no_mangle)]
pub static eltkn_cmp_type_tab: Names<5> = Names([
    s(c"Equal"),
    s(c"Matches"),
    s(c"Greater"),
    s(c"GreaterOrEqual"),
    s(c"Identical"),
]);

/// `expr_asgn_type_tab`, indexed by `ExprAssignmentType`.
#[unsafe(no_mangle)]
pub static expr_asgn_type_tab: Names<4> =
    Names([s(c"Plain"), s(c"Add"), s(c"Subtract"), s(c"Concat")]);

/// `ccs_tab`, indexed by `ExprCaseCompareStrategy` (0, '#' and '?'); other slots are NULL.
#[unsafe(no_mangle)]
pub static ccs_tab: Names<{ b'?' as usize + 1 }> = {
    let mut names = [ptr::null(); b'?' as usize + 1];
    names[0] = s(c"UseOption");
    names[b'#' as usize] = s(c"MatchCase");
    names[b'?' as usize] = s(c"IgnoreCase");
    Names(names)
};

/// `node_maxchildren`, indexed by `ExprASTNodeType`.
#[unsafe(no_mangle)]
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

#[repr(transparent)]
pub struct ExpressionHost(Host);
unsafe impl Sync for ExpressionHost {}

#[unsafe(no_mangle)]
pub static reovim_viml_expression_host: ExpressionHost = ExpressionHost(Host {
    reader: &raw const viml::retired::reovim_viml_reader_host.0,
    max_children: &raw const node_maxchildren as *const u8,
    // `#ifndef NDEBUG true #else false`: the Release build defines NDEBUG.
    debug_checks: false,
    keys: &raw const reovim_key_host,
    translate: reovim_text_gettext,
    debug_stream: reovim_viml_debug_stream,
    node_names: &raw const east_node_type_tab as *const *const u8,
});

fn host() -> *const Host {
    &raw const reovim_viml_expression_host.0
}

/// # Safety
/// Parser state is initialized; see `reovim_viml_next_token`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn viml_pexpr_next_token(pstate: *mut State, flags: i32) -> Token {
    unsafe { reovim_viml_next_token(pstate, flags, host()) }
}

/// # Safety
/// See `reovim_viml_token_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn viml_pexpr_repr_token(
    pstate: *const State,
    token: Token,
    ret_size: *mut usize,
) -> *const u8 {
    unsafe { reovim_viml_token_string(pstate, token, ret_size) }
}

/// # Safety
/// The AST was returned by `viml_pexpr_parse` and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn viml_pexpr_free_ast(ast: Ast) {
    unsafe { reovim_viml_free_ast(ast, host()) }
}

/// # Safety
/// Parser state is initialized; the returned AST is freed with `viml_pexpr_free_ast`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn viml_pexpr_parse(pstate: *mut State, flags: i32) -> Ast {
    unsafe { reovim_viml_parse(pstate, flags, host()) }
}

// The original file's `_Static_assert`s on the Rust expression node ABI.
const _: () = assert!(size_of::<Node>() == 72 && core::mem::offset_of!(Node, data) == 48);
