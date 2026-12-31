#!/usr/bin/env python3
"""Bug #46 regression: syntax `load_current_state` restoring non-empty saved SynState.

Verifies that Vim syntax highlighting restores saved SynState entries without
panicking/aborting (SIGABRT) and matches official nvim 0.12.6 `synIDattr`
results across:
  1. Multi-line C block comment (100+ lines) with backward jump & mid-comment edit.
  2. Nested C regions (preprocessor + multi-line block comment + code + string)
     with multiple backward/forward `synID` queries and edits.

Usage: syntax_load_state_parity_bug46.py [RVI_BINARY]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_NVIM = str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")

LUA_SCRIPT = r"""
local results = {}

-- Case 1: Exact Bug #46 repro (C multi-line block comment + backward jump + edit)
vim.cmd("enew!")
vim.cmd("syntax enable")
vim.bo.syntax = "c"
local lines1 = { "/*" }
for i = 1, 100 do
  lines1[#lines1 + 1] = "comment line " .. i
end
lines1[#lines1 + 1] = "*/"
lines1[#lines1 + 1] = "int after_comment = 42;"
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines1)
results.c_comment_90 = vim.fn.synIDattr(vim.fn.synID(90, 1, 1), "name")
results.c_comment_50 = vim.fn.synIDattr(vim.fn.synID(50, 1, 1), "name")
results.c_after_103 = vim.fn.synIDattr(vim.fn.synID(103, 1, 1), "name")
vim.api.nvim_buf_set_lines(0, 50, 51, false, { "edited comment line" })
results.c_comment_55_after_edit = vim.fn.synIDattr(vim.fn.synID(55, 1, 1), "name")
results.c_comment_10_after_edit = vim.fn.synIDattr(vim.fn.synID(10, 1, 1), "name")

-- Case 2: Nested C regions (if-block + preprocessor + multi-line comment + string)
vim.cmd("enew!")
vim.bo.syntax = "c"
local lines2 = { "int f(void) {", "  if (1) {", "    /*" }
for i = 1, 80 do
  lines2[#lines2 + 1] = "    nested comment " .. i
end
lines2[#lines2 + 1] = "    */"
lines2[#lines2 + 1] = '    const char *s = "hello";'
lines2[#lines2 + 1] = "    /*"
for i = 1, 60 do
  lines2[#lines2 + 1] = "    second comment " .. i
end
lines2[#lines2 + 1] = "    */"
lines2[#lines2 + 1] = "  }"
lines2[#lines2 + 1] = "  return 0;"
lines2[#lines2 + 1] = "}"
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines2)
results.nested_140 = vim.fn.synIDattr(vim.fn.synID(140, 6, 1), "name")
results.nested_40 = vim.fn.synIDattr(vim.fn.synID(40, 6, 1), "name")
results.nested_85_str = vim.fn.synIDattr(vim.fn.synID(85, 22, 1), "name")
results.nested_120 = vim.fn.synIDattr(vim.fn.synID(120, 6, 1), "name")
vim.api.nvim_buf_set_lines(0, 35, 36, false, { "    updated nested comment" })
results.nested_60_after_edit = vim.fn.synIDattr(vim.fn.synID(60, 6, 1), "name")
results.nested_148_ret = vim.fn.synIDattr(vim.fn.synID(148, 3, 1), "name")

io.write("JSON:" .. vim.json.encode(results) .. "\n")
"""


def run_nvim(bin_path: str, script_path: str, is_rvim: bool) -> dict:
    env = editor_env(bin_path)
    if is_rvim:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [bin_path, "--headless", "--clean", "-i", "NONE", "-l", script_path],
        capture_output=True,
        text=True,
        timeout=20,
        env=env,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"{bin_path} exited with rc={proc.returncode}\n"
            f"stdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    combined = proc.stdout + "\n" + proc.stderr
    for line in combined.splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise AssertionError(f"missing JSON output from {bin_path}:\n{combined}")


def main() -> int:
    rvim = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim-verify/bin/nvim")
    oracle = DEFAULT_NVIM if os.path.exists(DEFAULT_NVIM) else oracle_path()

    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(LUA_SCRIPT)
        script_path = tf.name

    try:
        got = run_nvim(rvim, script_path, is_rvim=True)
        assert got["c_comment_90"] == "cComment", f"unexpected synID: {got}"
        assert got["c_comment_50"] == "cComment", f"unexpected synID: {got}"
        assert got["c_comment_55_after_edit"] == "cComment", f"unexpected synID: {got}"
        if oracle:
            want = run_nvim(oracle, script_path, is_rvim=False)
            assert got == want, f"parity mismatch:\n  rvim: {got}\n  nvim: {want}"
            print(f"PASS syntax_load_state_parity_bug46 ({len(got)} checks match nvim)")
        else:
            print(f"PASS syntax_load_state_parity_bug46 ({len(got)} checks; no oracle nvim)")
    finally:
        try:
            os.unlink(script_path)
        except OSError:
            pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
