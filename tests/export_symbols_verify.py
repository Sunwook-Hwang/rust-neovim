#!/usr/bin/env python3
"""Verify Rust-mangled (_R*) and internal reovim_* symbols are hidden while C-named symbols stay exported."""
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
RVI_BUILD_RS = ROOT / "crates/rvi/build.rs"
CMAKE_BIN = ROOT / "build/reovim/bin/nvim"
RVI_BIN = ROOT / "target/release/rvi"


def verify_static_contracts() -> None:
    build_rs = RVI_BUILD_RS.read_text()
    assert "-Wl,-export_dynamic" in build_rs
    assert "-Wl,-unexported_symbols_list," in build_rs
    assert '"__R*\\n_reovim_*\\n"' in build_rs
    assert "-Wl,--export-dynamic" in build_rs
    assert "-Wl,--version-script=" in build_rs
    assert "global: *;" in build_rs and "local: _R*; reovim_*;" in build_rs


def list_exported_symbols(binary: Path) -> set[str]:
    if sys.platform == "darwin":
        out = subprocess.check_output(["nm", "-gU", str(binary)], text=True)
        return {parts[-1] for line in out.splitlines() if len(parts := line.split()) >= 3}
    out = subprocess.check_output(["nm", "-D", "--defined-only", str(binary)], text=True)
    return {parts[-1] for line in out.splitlines() if len(parts := line.split()) >= 3}


def strip_platform_prefix(sym: str) -> str:
    if sys.platform == "darwin" and sym.startswith("_"):
        return sym[1:]
    return sym


def check_binary_exports(binary: Path) -> None:
    raw_syms = list_exported_symbols(binary)
    syms = {strip_platform_prefix(s) for s in raw_syms}

    # `reovim_*` are rvi-internal bridges (no upstream or plugin FFI name); exporting them
    # keeps every one alive under -dead_strip / --gc-sections.
    internal = sorted(s for s in syms if s.startswith("reovim_"))
    assert not internal, f"{binary} exported {len(internal)} internal reovim_* symbols: {internal[:5]}"

    rust_mangled = [s for s in syms if s.startswith("_R")]
    assert not rust_mangled, (
        f"{binary} exported {len(rust_mangled)} Rust-mangled _R* symbols: {rust_mangled[:5]}"
    )

    # C-named symbols used by Neovim API, popular LuaJIT FFI plugins (statuscol/ufo/etc.),
    # and internal C-named bridges must remain exported.
    required = [
        "main",
        "nvim_buf_get_lines",
        "nvim_command",
        "nvim_eval",
        "nvim_exec_lua",
        "nvim_get_api_info",
        "curwin",
        "curbuf",
        "win_col_off",
        "build_stl_str_hl",
        "fold_info",
        "ml_get_buf",
        "block_autocmds",
        "unblock_autocmds",
        "Columns",
        "Rows",
        "State",
        "xmalloc",
        "xfree",
        # Plugin ffi.cdef symbols (nvim-ufo, statuscol.nvim, snacks.nvim, nvim-bqf, plenary,
        # fzf-lua, mini.nvim); C v0.12.5 exports them.
        "find_window_by_handle",
        "find_buffer_by_handle",
        "display_tick",
        "next_namespace_id",
        "utf_ptr2len",
        "channel_close",
        "CancelRedo",
    ]
    missing = [s for s in required if s not in syms]
    assert not missing, f"{binary} missing required exported C symbols: {missing}"


def check_runtime_ffi(binary: Path) -> None:
    lua_code = """
local ffi = require('ffi')
ffi.cdef [[
  typedef struct window_S win_T;
  typedef struct file_buffer buf_T;
  typedef struct {} stl_hlrec_t;
  typedef struct {} StlClickRecord;
  typedef struct {} statuscol_T;
  typedef struct { int start; int level; int llevel; int lines; } foldinfo_T;

  int win_col_off(win_T *wp);
  extern win_T *curwin;
  extern buf_T *curbuf;
  extern int Columns;
  extern int Rows;
  char *ml_get_buf(buf_T *buf, int32_t lnum);
  foldinfo_T fold_info(win_T *wp, int32_t lnum);
  int build_stl_str_hl(
    win_T *wp, char *out, size_t outlen, char *fmt, int opt_idx, int opt_scope,
    int fillchar, int maxwidth, stl_hlrec_t **hltab, StlClickRecord **tabtab, statuscol_T *scp
  );
  void *xmalloc(size_t size);
  void xfree(void *ptr);
  void block_autocmds(void);
  void unblock_autocmds(void);
]]
vim.cmd('set number numberwidth=4 signcolumn=yes:4')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'hello_ffi' })
local off = ffi.C.win_col_off(ffi.C.curwin)
assert(off == 12, 'expected win_col_off == 12, got ' .. tostring(off))
local line = ffi.string(ffi.C.ml_get_buf(ffi.C.curbuf, 1))
assert(line == 'hello_ffi', 'expected ml_get_buf == hello_ffi, got ' .. tostring(line))
local fi = ffi.C.fold_info(ffi.C.curwin, 1)
assert(fi.level == 0, 'expected fold_info.level == 0')
local stl_len = ffi.C.build_stl_str_hl(
  ffi.C.curwin, ffi.new('char[256]'), 256, ffi.cast('char*', 'StatusLineOfLength20'),
  -1, 0, 0, 0, nil, nil, nil
)
assert(stl_len == 20, 'expected build_stl_str_hl == 20, got ' .. tostring(stl_len))
assert(ffi.C.Columns > 0 and ffi.C.Rows > 0, 'Columns/Rows invalid')
local p = ffi.C.xmalloc(16)
assert(p ~= nil, 'xmalloc returned nil')
ffi.C.xfree(p)
ffi.C.block_autocmds()
ffi.C.unblock_autocmds()
io.write('FFI_EXPORT_OK\\n')
"""
    env = editor_env(binary)
    res = subprocess.run(
        [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--noplugin", "-c", f"lua {lua_code}", "-c", "qa!"],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert res.returncode == 0, f"{binary} FFI probe failed: {res.stdout}\n{res.stderr}"
    assert "FFI_EXPORT_OK" in res.stdout, f"unexpected stdout: {res.stdout}\n{res.stderr}"


def main() -> None:
    verify_static_contracts()
    assert CMAKE_BIN.exists(), f"missing {CMAKE_BIN}; run make build first"
    check_binary_exports(CMAKE_BIN)
    check_runtime_ffi(CMAKE_BIN)

    if RVI_BIN.exists():
        check_binary_exports(RVI_BIN)
        check_runtime_ffi(RVI_BIN)

    print("export_symbols_verify: ok")


if __name__ == "__main__":
    main()
