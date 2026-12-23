//! Lets the unit tests of `reovim-expr` link.
use std::env;

/// Functions of the layers above this crate whose address is in one of its static tables. The macOS
/// loader wants an address for them when the test binary starts; every other missing function is
/// looked up at its first call. A builtin function or option callback added in one of those layers
/// belongs here too: without it the test run stops with "symbol not found in flat namespace".
const TABLE_UPCALLS: [&str; 81] = [
    "did_set_completefunc",
    "did_set_findfunc",
    "did_set_langmap",
    "did_set_omnifunc",
    "did_set_operatorfunc",
    "did_set_runtimepackpath",
    "did_set_thesaurusfunc",
    "f_argc",
    "f_argidx",
    "f_arglistid",
    "f_argv",
    "f_assert_beeps",
    "f_assert_equal",
    "f_assert_equalfile",
    "f_assert_exception",
    "f_assert_fails",
    "f_assert_false",
    "f_assert_inrange",
    "f_assert_match",
    "f_assert_nobeep",
    "f_assert_notequal",
    "f_assert_notmatch",
    "f_assert_report",
    "f_assert_true",
    "f_cindent",
    "f_clearmatches",
    "f_complete",
    "f_complete_add",
    "f_complete_check",
    "f_complete_info",
    "f_digraph_get",
    "f_digraph_getlist",
    "f_digraph_set",
    "f_digraph_setlist",
    "f_fullcommand",
    "f_getchar",
    "f_getcharmod",
    "f_getcharstr",
    "f_getmatches",
    "f_getmousepos",
    "f_getscriptinfo",
    "f_getstacktrace",
    "f_hasmapto",
    "f_histadd",
    "f_histdel",
    "f_histget",
    "f_histnr",
    "f_indent",
    "f_last_buffer_nr",
    "f_lispindent",
    "f_maparg",
    "f_mapcheck",
    "f_maplist",
    "f_mapset",
    "f_matchadd",
    "f_matchaddpos",
    "f_matcharg",
    "f_matchdelete",
    "f_preinserted",
    "f_rpcstart",
    "f_rpcstop",
    "f_screenpos",
    "f_setmatches",
    "f_sign_define",
    "f_sign_getdefined",
    "f_sign_getplaced",
    "f_sign_jump",
    "f_sign_place",
    "f_sign_placelist",
    "f_sign_undefine",
    "f_sign_unplace",
    "f_sign_unplacelist",
    "f_termopen",
    "f_test_garbagecollect_now",
    "f_test_write_list_log",
    "f_virtcol2col",
    "method_handlers",
    "reovim_upcall_l4e_cmd_get_command_name",
    "reovim_upcall_l5i_buf_getcmdkeycmd",
    "reovim_upcall_l5i_edit_has_event",
    "reovim_upcall_l5i_os_breakcheck",
];

/// The unit tests link this crate without the layers above it, libuv and LuaJIT, which only the
/// final binary has. Their symbols stay unresolved, so a test that calls one of them crashes.
/// The arguments are for this crate's own link steps only: they never reach the `rvi` link.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            println!("cargo:rustc-link-arg=-Wl,-undefined,dynamic_lookup");
            for name in TABLE_UPCALLS {
                println!("cargo:rustc-link-arg=-Wl,-alias,_rust_eh_personality,_{name}");
            }
        }
        Ok("linux") => println!("cargo:rustc-link-arg=-Wl,--unresolved-symbols=ignore-all"),
        _ => {}
    }
}
