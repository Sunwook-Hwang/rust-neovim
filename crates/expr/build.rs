//! Lets the unit tests of `reovim-expr` link.
use std::env;

/// Functions of the layers above this crate whose address is in one of its static tables. The macOS
/// loader wants an address for them when the test binary starts; every other missing function is
/// looked up at its first call. An option callback added in one of those layers belongs here too: without it the test run stops with "symbol not found in flat namespace".
const TABLE_UPCALLS: [&str; 10] = [
    "reovim_upcall_opt_did_set_completefunc",
    "reovim_upcall_opt_did_set_findfunc",
    "reovim_upcall_opt_did_set_langmap",
    "reovim_upcall_opt_did_set_omnifunc",
    "reovim_upcall_opt_did_set_operatorfunc",
    "reovim_upcall_opt_did_set_runtimepackpath",
    "reovim_upcall_opt_did_set_thesaurusfunc",
    "reovim_upcall_l4e_cmd_get_command_name",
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
