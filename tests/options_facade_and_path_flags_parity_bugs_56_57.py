#!/usr/bin/env python3
"""Parity regression test for Bugs #56 and #57.

Bug #56: `crates/core/src/options_facade.rs` hardcoded `COMMAND_HEIGHT_INDEX = 43`
(`kOptClipboard`) instead of `ids::K_OPT_CMDHEIGHT` (44), breaking `ext_messages`
`cmdheight` updates on `vim.ui_attach` / `vim.ui_detach`.

Bug #57: `crates/base/src/paths.rs` set `HOST_PATH_FLAGS = if cfg!(windows) { 1 } else { 0 }`
instead of `if cfg!(windows) { WINDOWS | BACKSLASH } else if cfg!(unix) { UNIX } else { 0 }`,
causing Unix `separator()` to treat `:` as a path separator and corrupting `undofile()`,
`fnamemodify()`, `resolve()`, and `path_tail_cstr`.

Usage: options_facade_and_path_flags_parity_bugs_56_57.py [RVI_BINARY]
"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_CANDIDATES = [
    Path.home() / ".local/opt/nvim-0.12.6/bin/nvim",
]

LUA_PROBE = r"""
local out = {}

-- Bug #56: ext_messages cmdheight attach/detach without mutating clipboard
local ns = vim.api.nvim_create_namespace("bug56_ext")
local clip_before = vim.o.clipboard
local ch_before = vim.o.cmdheight
vim.ui_attach(ns, { ext_messages = true }, function() end)
local ch_during = vim.o.cmdheight
local clip_during = vim.o.clipboard
vim.ui_detach(ns)
local ch_after = vim.o.cmdheight
local clip_after = vim.o.clipboard

vim.o.cmdheight = 2
vim.ui_attach(ns, { ext_messages = true }, function() end)
local ch2_during = vim.o.cmdheight
vim.ui_detach(ns)
local ch2_after = vim.o.cmdheight

out.bug56 = {
  ch_before = ch_before,
  ch_during = ch_during,
  ch_after = ch_after,
  ch2_during = ch2_during,
  ch2_after = ch2_after,
  clip_unchanged = (clip_before == clip_during) and (clip_during == clip_after),
}

-- Bug #57: Unix path separator handling with ':' in filenames
local tmpdir = vim.env.BUG57_TMPDIR
vim.o.undodir = "."
local uf_dot = vim.fn.undofile("/tmp/a:b")
local uf_dot_multi = vim.fn.undofile("/tmp/foo:bar:baz.txt")

local udir = tmpdir .. "/udir"
vim.fn.mkdir(udir, "p")
vim.o.undodir = udir
local uf_dir = vim.fn.undofile("/tmp/a:b")
local uf_dir_multi = vim.fn.undofile("/tmp/foo:bar:baz.txt")

-- Real undofile write under undodir for a filename containing ':'
local colon_file = tmpdir .. "/sample:with:colon.txt"
vim.fn.writefile({ "line1" }, colon_file)
vim.o.undofile = true
vim.cmd("silent edit " .. vim.fn.fnameescape(colon_file))
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "line1", "line2" })
vim.cmd("silent write!")
local uf_real = vim.fn.undofile(colon_file)
local uf_real_exists = vim.fn.filereadable(uf_real)

local tmp_pct = vim.fn.resolve(tmpdir):gsub("/", "%%")
out.bug57 = {
  uf_dot = uf_dot,
  uf_dot_multi = uf_dot_multi,
  uf_dir = uf_dir:gsub(vim.pesc(tmpdir), "<TMP>"),
  uf_dir_multi = uf_dir_multi:gsub(vim.pesc(tmpdir), "<TMP>"),
  uf_real_tail = vim.fn.fnamemodify(uf_real, ":t"):gsub(vim.pesc(tmp_pct), "<TMP_PCT>"),
  uf_real_exists = uf_real_exists,
  fname_t = vim.fn.fnamemodify("/tmp/a:b", ":t"),
  fname_h = vim.fn.fnamemodify("/tmp/a:b", ":h"),
  fname_dir_colon_t = vim.fn.fnamemodify("/tmp/dir:1/a:b.txt", ":t"),
  fname_dir_colon_h = vim.fn.fnamemodify("/tmp/dir:1/a:b.txt", ":h"),
  resolve_colon = vim.fn.resolve("/tmp/a:b"),
  simplify_colon = vim.fn.simplify("/tmp/x:y/../a:b"),
}

io.stdout:write(vim.json.encode(out) .. "\n")
"""


def find_baseline() -> str | None:
    for path in BASELINE_CANDIDATES:
        if path.is_file() and os.access(path, os.X_OK):
            return str(path)
    return oracle_path()


def run_probe(binary: str, tmpdir: str, use_repo_runtime: bool) -> dict:
    env = editor_env(binary)
    env["BUG57_TMPDIR"] = tmpdir
    if use_repo_runtime:
        rt = ROOT / "runtime"
        if rt.is_dir():
            env["VIMRUNTIME"] = str(rt)
    script = os.path.join(tmpdir, "probe.lua")
    with open(script, "w", encoding="utf-8") as f:
        f.write(LUA_PROBE)
    proc = subprocess.run(
        [binary, "--headless", "--clean", "-l", script],
        capture_output=True,
        text=True,
        timeout=20,
        env=env,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"{binary} exited {proc.returncode}\nstdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    lines = [ln for ln in proc.stdout.splitlines() if ln.strip()]
    if not lines:
        raise RuntimeError(f"{binary} produced empty stdout; stderr:\n{proc.stderr}")
    return json.loads(lines[-1])


def main() -> int:
    if len(sys.argv) > 1:
        cand = sys.argv[1]
    else:
        cand = str(ROOT / "build/reovim-verify/bin/nvim")
        if not os.path.isfile(cand):
            cand = str(ROOT / "target/release/rvi")

    base = find_baseline()

    with tempfile.TemporaryDirectory(prefix="bugs56_57_cand_") as c_tmp:
        got = run_probe(cand, c_tmp, use_repo_runtime=True)

    # Direct semantic assertions (always enforced even without a baseline binary)
    b56 = got["bug56"]
    assert b56["ch_during"] == 0, f"Bug #56: expected cmdheight=0 during ext_messages, got {b56}"
    assert b56["ch_after"] == b56["ch_before"], f"Bug #56: cmdheight not restored: {b56}"
    assert b56["ch2_during"] == 0, f"Bug #56: expected cmdheight=0 during ext_messages (from 2): {b56}"
    assert b56["ch2_after"] == 1, f"Bug #56: expected cmdheight=1 after detach: {b56}"
    assert b56["clip_unchanged"], f"Bug #56: clipboard was unexpectedly mutated: {b56}"

    b57 = got["bug57"]
    assert b57["uf_dot"].endswith("/tmp/.a:b.un~"), f"Bug #57: wrong undofile(.): {b57}"
    assert b57["uf_dir"].endswith("%tmp%a:b"), f"Bug #57: wrong undofile(dir): {b57}"
    assert b57["uf_real_exists"] == 1, f"Bug #57: real undofile not written: {b57}"
    assert b57["fname_t"] == "a:b", f"Bug #57: fnamemodify :t failed: {b57}"
    assert b57["fname_h"] == "/tmp", f"Bug #57: fnamemodify :h failed: {b57}"

    if base:
        with tempfile.TemporaryDirectory(prefix="bugs56_57_base_") as b_tmp:
            want = run_probe(base, b_tmp, use_repo_runtime=False)
        if got != want:
            print("MISMATCH vs baseline nvim:")
            print("  got :", json.dumps(got, sort_keys=True))
            print("  want:", json.dumps(want, sort_keys=True))
            return 1
        print(f"PASS: Bugs #56 + #57 parity verified ({cand} == {base})")
    else:
        print(f"PASS: Bugs #56 + #57 semantic assertions verified ({cand}; no baseline nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
