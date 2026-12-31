#!/usr/bin/env python3
"""Bug #53 regression: `infercase` + `ignorecase` + thesaurus/dictionary/keyword completion.

Verifies that `reovim_ins_compl_infercase_gettext` and `reovim_ins_compl_add_infercase`
never panic (SIGABRT) when the completion is shorter than the original word (e.g.
thesaurus `"verylongword"` -> `"BIG"`), never over-read past `length` via `CStr::from_ptr`,
and match official nvim 0.12.6 across shorter, equal, and longer case-inferred completions.

Usage: complete_infercase_parity_bug53.py [RVI_BINARY]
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

THESAURUS_CONTENT = (
    "verylongword BIG Tiny\n"
    "short SUPERLONGWORD lowerlong\n"
    "upper lowerword\n"
    "titlecase LOWERCASE\n"
)


def make_lua(thes_path: str) -> str:
    return f"""
vim.o.ignorecase = true
vim.o.infercase = true
vim.o.thesaurus = {thes_path!r}
local cases = {{
  {{ "bug53_exact_first", "iverylongword\\24\\20\\27" }},
  {{ "bug53_shorter_lower_second", "iverylongword\\24\\20\\14\\27" }},
  {{ "bug53_shorter_upper_second", "iVERYLONGWORD\\24\\20\\14\\27" }},
  {{ "bug53_shorter_title_second", "iVerylongword\\24\\20\\14\\27" }},
  {{ "longer_lower_second", "ishort\\24\\20\\14\\27" }},
  {{ "longer_upper_second", "iSHORT\\24\\20\\14\\27" }},
  {{ "longer_title_second", "iShort\\24\\20\\14\\27" }},
  {{ "equal_upper_second", "iUPPER\\24\\20\\14\\27" }},
  {{ "equal_title_second", "iTitlecase\\24\\20\\14\\27" }},
}}
local results = {{}}
for _, c in ipairs(cases) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {{ "" }})
  vim.api.nvim_feedkeys(c[2], "tx", false)
  results[c[1]] = vim.api.nvim_get_current_line()
end

-- Keyword completion (<C-n>) with infercase in buffer
vim.api.nvim_buf_set_lines(0, 0, -1, false, {{ "FoobarBaz", "" }})
vim.api.nvim_win_set_cursor(0, {{ 2, 0 }})
vim.api.nvim_feedkeys("ifoo\\14\\27", "tx", false)
results.buf_kw_lower = vim.api.nvim_get_current_line()

vim.api.nvim_buf_set_lines(0, 0, -1, false, {{ "foobarbaz", "" }})
vim.api.nvim_win_set_cursor(0, {{ 2, 0 }})
vim.api.nvim_feedkeys("iFOO\\14\\27", "tx", false)
results.buf_kw_upper = vim.api.nvim_get_current_line()

io.write("JSON:" .. vim.json.encode(results) .. "\\n")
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

    with tempfile.TemporaryDirectory() as td:
        thes_path = os.path.join(td, "thes.txt")
        script_path = os.path.join(td, "run.lua")
        Path(thes_path).write_text(THESAURUS_CONTENT)
        Path(script_path).write_text(make_lua(thes_path))

        got = run_nvim(rvim, script_path, is_rvim=True)
        assert got["bug53_shorter_lower_second"] == "big", f"unexpected: {got}"
        assert got["bug53_shorter_upper_second"] == "BIG", f"unexpected: {got}"
        assert got["bug53_shorter_title_second"] == "Big", f"unexpected: {got}"
        assert got["buf_kw_lower"] == "foobarbaz", f"unexpected: {got}"
        assert got["buf_kw_upper"] == "FOOBARBAZ", f"unexpected: {got}"
        if oracle:
            want = run_nvim(oracle, script_path, is_rvim=False)
            assert got == want, f"parity mismatch:\n  rvim: {got}\n  nvim: {want}"
            print(f"PASS complete_infercase_parity_bug53 ({len(got)} checks match nvim-0.12.6)")
        else:
            print(f"PASS complete_infercase_parity_bug53 ({len(got)} checks; no oracle nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
