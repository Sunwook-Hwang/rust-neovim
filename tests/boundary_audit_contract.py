#!/usr/bin/env python3
"""Contract tests for scripts/boundary_audit.py and monotonic C-Rust boundary ceilings."""
import json
import re
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import boundary_audit  # noqa: E402


def test_classify_extern_symbol_distinguishes_trampolines_and_external_libs():
    core_fns = {"xfree", "path_tail", "semsg", "buf_valid"}
    assert boundary_audit.classify_extern_symbol("xfree", core_fns) == "neovim_c_core"
    assert boundary_audit.classify_extern_symbol("path_tail", core_fns) == "neovim_c_core"
    assert boundary_audit.classify_extern_symbol("uv_fs_stat", core_fns) == "libuv"
    assert boundary_audit.classify_extern_symbol("lua_pcall", core_fns) == "lua_luajit"
    assert boundary_audit.classify_extern_symbol("luaopen_luv", core_fns) == "luv"
    assert boundary_audit.classify_extern_symbol("luv_set_loop", core_fns) == "luv"
    assert boundary_audit.classify_extern_symbol("ts_parser_new", core_fns) == "treesitter"
    assert boundary_audit.classify_extern_symbol("vterm_new", core_fns) == "vterm"
    assert boundary_audit.classify_extern_symbol("termkey_new", core_fns) == "termkey"
    assert boundary_audit.classify_extern_symbol("reovim_os_open", core_fns) == "reovim_internal"
    assert boundary_audit.classify_extern_symbol("memcpy", core_fns) == "libc_posix"


def test_dummy_host_and_static_detection():
    snippet = """
#[repr(C)]
pub struct FooHost(pub u8);
pub(crate) struct BarHost(pub(super) u8);
pub struct DefaultFiletypeHost;
pub static reovim_foo_host: FooHost = FooHost(0);
static REOVIM_BAR_HOST: BarHost = BarHost(0);
"""
    assert boundary_audit.count_dummy_host_structs(snippet) == 2
    assert boundary_audit.count_host_statics(snippet) == 2


def test_no_mangle_static_detection():
    snippet = """
#[unsafe(no_mangle)]
pub static mut Columns: i32 = 80;
#[unsafe(export_name = "Rows")]
static mut ROWS_INNER: i32 = 24;
pub static mut InternalOnly: i32 = 0;
"""
    assert boundary_audit.count_no_mangle_statics(snippet) == 2


def test_exported_names_and_nvim_list():
    snippet = """
#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_let(command: ExCommand<'_>) {}
#[unsafe(export_name = "vim_strnsize")]
// SAFETY: a comment and an attribute may stand between the name and the item.
#[inline(never)]
pub(crate) unsafe extern "C" fn display_size(text: *const u8) -> i32 { 0 }
#[unsafe(no_mangle)]
pub static mut Columns: i32 = 80;
#[unsafe(export_name = "reovim_upcall_core_x")]
pub extern "C" fn x() {}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_new_name() {}
"""
    names = boundary_audit.find_exported_names(snippet)
    assert names == {"ex_let", "vim_strnsize", "Columns", "reovim_new_name"}, names
    nvim = boundary_audit.load_nvim_exports(ROOT)
    assert names - nvim == {"reovim_new_name"}, names - nvim


def test_names_of_nvim_are_c_functions():
    """`ffi.C.did_set_tagfunc` once reached a function with the Rust ABI, which returned through a hidden pointer."""
    snippet = """
#[unsafe(no_mangle)]
pub fn ex_let(command: ExCommand<'_>) {}
#[unsafe(export_name = "get_profile_name")]
// SAFETY: a comment and an attribute may stand between the name and the item.
#[inline(never)]
pub(crate) unsafe fn name() {}
#[unsafe(no_mangle)]
pub extern "Rust" fn ex_unlet() {}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_lockvar() {}
#[unsafe(no_mangle)]
pub static mut Columns: i32 = 80;
macro_rules! e {
    (safe $n:ident, ($($a:ident : $t:ty),*), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) { $b }
    };
    (rust $n:ident, ($($a:ident : $t:ty),*), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub fn $n($($a: $t),*) { $b }
    };
}
e!(safe ex_debug, (), ());
e!(
    rust ex_breakadd, (), ());
macro_rules! table_callback {
    ($n:ident, $target:path) => {
        #[unsafe(export_name = concat!("reovim_upcall_opt_", stringify!($n)))]
        pub fn $n() { $target() }
    };
}
table_callback!(did_set_omnifunc, omni);
macro_rules! by_value {
    ($n:ident, $target:path) => {
        #[unsafe(no_mangle)]
        pub fn $n() { $target() }
    };
}
by_value!(did_set_tagfunc, tag);
"""
    names = boundary_audit.find_rust_abi_exports(snippet)
    assert names == {"ex_let", "get_profile_name", "ex_unlet", "ex_breakadd", "did_set_tagfunc"}, names
    nvim = boundary_audit.load_nvim_exports(ROOT)
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        wrong = boundary_audit.find_rust_abi_exports(path.read_text()) & nvim
        assert not wrong, f"{path.relative_to(ROOT)}: C names of nvim without the C ABI: {sorted(wrong)}"


def test_repo_metrics_do_not_exceed_baseline():
    baseline_path = ROOT / "docs/boundary-baseline.json"
    assert baseline_path.is_file(), f"Missing baseline file: {baseline_path}"
    baseline = json.loads(baseline_path.read_text())
    metrics = boundary_audit.collect_metrics(ROOT)
    required_keys = (
        "core_c_files_compiled",
        "reovim_bridge_headers",
        "host_structs",
        "dummy_host_structs",
        "host_statics",
        "host_fn_ptrs",
        "host_offset_fields",
        "extern_c_blocks",
        "neovim_core_trampolines_unique",
        "neovim_core_trampolines_refs",
        "reovim_internal_extern_fns",
        "extern_statics_unique",
        "no_mangle_exports",
        "no_mangle_statics",
        "non_nvim_exports",
        "hybrid_c_functions",
    )
    assert metrics["non_nvim_exports"] <= baseline["non_nvim_exports"], (
        "New C name that nvim 0.12.6 does not export; now exported beside nvim's: "
        f"{metrics['non_nvim_export_list']}"
    )
    for key in required_keys:
        assert key in metrics, f"Missing metric {key}"
        assert key in baseline, f"Missing baseline ceiling {key}"
        if key in boundary_audit.REPORT_ONLY_KEYS:
            continue
        assert metrics[key] <= baseline[key], (
            f"Boundary regression on {key}: {metrics[key]} > baseline {baseline[key]}"
        )
    assert metrics["extern_fn_categories_unique"].get("luv", 0) == 0
    # R1b crate-split amendment: at most 1 extern block per crate in `src/upcalls.rs`,
    # zero extern statics in upcalls.rs, and every upcall symbol must have a compile-time
    # signature check in `crates/core/src/upcall_checks.rs`.
    assert not metrics["upcall_extern_statics_by_crate"], (
        f"Unexpected extern statics in upcalls.rs: {metrics['upcall_extern_statics_by_crate']}"
    )
    for crate_name, block_count in metrics["upcall_extern_blocks_by_crate"].items():
        assert block_count <= 1, (
            f"crates/{crate_name}/src/upcalls.rs has {block_count} extern blocks (max 1)"
        )
    all_upcall_fns = sorted(
        {sym for syms in metrics["upcall_extern_fns_by_crate"].values() for sym in syms}
    )
    if all_upcall_fns:
        check_files = sorted((ROOT / "crates/core/src").glob("upcall_checks*.rs"))
        assert check_files, "Missing compile-time upcall checks in crates/core/src/upcall_checks*.rs"
        checks_text = "\n".join(p.read_text() for p in check_files)
        missing_checks = [
            sym
            for sym in all_upcall_fns
            if not re.search(rf"\b(?:upcalls::|(?:check_upcall\w*|c)!\(\s*){re.escape(sym)}\b", checks_text)
        ]
        assert not missing_checks, (
            f"Upcall symbols missing compile-time signature check in upcall_checks*.rs: {missing_checks}"
        )
    print(json.dumps({k: metrics[k] for k in required_keys}, indent=2))


if __name__ == "__main__":
    test_classify_extern_symbol_distinguishes_trampolines_and_external_libs()
    test_dummy_host_and_static_detection()
    test_no_mangle_static_detection()
    test_exported_names_and_nvim_list()
    test_names_of_nvim_are_c_functions()
    test_repo_metrics_do_not_exceed_baseline()
    print("boundary_audit_contract: OK")
