#!/usr/bin/env python3
"""Bugs #50 + #51 structural regression: syntax.rs pattern/sync_idx/current_state invariants.

Verifies:
  1. Bug #50: `syn_remove_pattern` (`:syntax clear <group>`) updates/invalidates `sync_idx`
     on remaining `grouphere`/`groupthere` sync patterns so `:syntax sync` and `synID(...)`
     never panic (SIGABRT) with OOB slice indexing.
  2. Bug #51: the state of the line looked at last outlives a change of the patterns (#780) and
     may name one that is gone. That never panics in `check_state_ends`; the next line goes on
     with the pattern that is gone, as in nvim (where it is freed memory: nvim shows the same
     or ends) after `:syntax clear <group>`, `:syntax sync clear`, `:syntax cluster`,
     `:syntax match/region/keyword`, `:syntax case`, or `:syntax reset`.
  3. Exact `synID` / `synIDattr` parity against nvim-0.12.6 on all well-defined cases.

Usage: syntax_clear_invariants_parity_bugs_50_51.py [RVI_BINARY]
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

PARITY_LUA = r"""
local results = {}

-- Case 4: Sibling mutations (:syntax cluster, :syntax clear @cluster, :syntax sync clear, :syntax case)
-- Well-defined in both rvim and upstream C nvim-0.12.6 (Cases 1-3 trigger upstream C OOB/UAF in
-- nvim-0.12.6 and are verified strictly on rvim in RVIM_INVARIANT_LUA below).
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "(FOO)", "bar", "baz" })
vim.cmd("syntax case match")
vim.cmd("syntax keyword KwLower foo contained")
vim.cmd("syntax cluster MyCluster contains=KwLower")
vim.cmd("syntax region Wrap start=/(/ end=/)/ contains=@MyCluster")
results.cluster_case_match = vim.fn.synIDattr(vim.fn.synID(1, 2, 1), "name")
vim.cmd("syntax clear @MyCluster")
results.cluster_cleared = vim.fn.synIDattr(vim.fn.synID(2, 1, 1), "name")
vim.cmd("syntax case ignore")
vim.cmd("syntax keyword KwAny FOO")
results.case_ignore_kw = vim.fn.synIDattr(vim.fn.synID(1, 2, 1), "name")
vim.cmd("syntax sync clear")
results.after_sync_clear = vim.fn.synIDattr(vim.fn.synID(3, 1, 1), "name")
vim.cmd("syntax clear")
results.after_full_clear = vim.fn.synIDattr(vim.fn.synID(1, 2, 1), "name")

io.write("JSON:" .. vim.json.encode(results) .. "\n")
"""

RVIM_INVARIANT_LUA = r"""
local out = {}

-- Case 1: Bug #50 synID after clearing both Foo and Bar with grouphere Bar
-- (triggers OOB patterns[sync_idx] read / intermittent SIGSEGV in upstream C nvim-0.12.6)
vim.cmd("enew!")
local lines = { "e" }
for i = 1, 60 do
  lines[#lines + 1] = "x"
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.cmd("syntax region Foo start=/a/ end=/b/")
vim.cmd("syntax region Bar start=/c/ end=/d/")
vim.cmd("syntax sync match SyncBar grouphere Bar /e/")
vim.cmd("syntax clear Foo")
out.sync_after_clear_foo = vim.api.nvim_exec2("syntax sync", { output = true }).output
out.synid_after_clear_foo = vim.fn.synIDattr(vim.fn.synID(50, 1, 1), "name")

-- Clearing Bar invalidates SyncBar.sync_idx to NONE_IDX (grouphere NONE, zero OOB)
vim.cmd("syntax clear Bar")
out.sync_after_clear_bar = vim.api.nvim_exec2("syntax sync", { output = true }).output
out.synid_after_clear_bar = vim.fn.synID(50, 1, 1)

-- Case 2: Bug #51 exact repro (cached current_state invalidated on :syntax clear <group>)
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "(ab)", "x" })
vim.cmd("syntax match Foo /ab/ contained")
vim.cmd("syntax region Outer start=/(/ end=/)/ contains=Foo")
out.bug51_before = vim.fn.synIDattr(vim.fn.synID(1, 2, 1), "name")
vim.cmd("syntax clear Outer")
out.bug51_after = vim.fn.synIDattr(vim.fn.synID(2, 1, 1), "name")
out.bug51_line1_after = vim.fn.synIDattr(vim.fn.synID(1, 2, 1), "name")

-- Case 3: Multi-line open region + :syntax clear <group> + forward synID
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "/* open", "inside", "still inside */", "plain" })
vim.cmd("syntax match Inner /inside/ contained")
vim.cmd("syntax region CommentBlk start=/\\/\\*/ end=/\\*\\// contains=Inner")
out.multiline_before_l1 = vim.fn.synIDattr(vim.fn.synID(1, 4, 1), "name")
out.multiline_before_l2 = vim.fn.synIDattr(vim.fn.synID(2, 1, 1), "name")
vim.cmd("syntax clear CommentBlk")
out.multiline_after_l3 = vim.fn.synIDattr(vim.fn.synID(3, 1, 1), "name")
out.multiline_after_l2 = vim.fn.synIDattr(vim.fn.synID(2, 1, 1), "name")

io.write("JSON:" .. vim.json.encode(out) .. "\n")
"""


def run_lua(bin_path: str, script_text: str, is_rvim: bool) -> dict:
    env = editor_env(bin_path)
    if is_rvim:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(script_text)
        script_path = tf.name
    try:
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
    finally:
        try:
            os.unlink(script_path)
        except OSError:
            pass


def main() -> int:
    rvim = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim-verify/bin/nvim")
    oracle = DEFAULT_NVIM if os.path.exists(DEFAULT_NVIM) else oracle_path()

    got = run_lua(rvim, PARITY_LUA, is_rvim=True)
    if oracle:
        want = run_lua(oracle, PARITY_LUA, is_rvim=False)
        assert got == want, f"parity mismatch:\n  rvim: {got}\n  nvim: {want}"

    inv = run_lua(rvim, RVIM_INVARIANT_LUA, is_rvim=True)
    assert "grouphere Bar" in inv["sync_after_clear_foo"], f"expected shifted grouphere Bar: {inv}"
    assert inv["synid_after_clear_foo"] == "Bar", f"expected Bar highlight after clear Foo: {inv}"
    assert "grouphere NONE" in inv["sync_after_clear_bar"], f"expected grouphere NONE: {inv}"
    assert inv["synid_after_clear_bar"] == 0, f"expected 0 synID after clear Bar: {inv}"
    assert inv["bug51_before"] == "Foo", f"bug51_before expected Foo, got {inv}"
    assert inv["bug51_after"] == "Outer", f"bug51_after expected Outer, got {inv}"
    assert inv["bug51_line1_after"] == "", f"bug51_line1_after expected empty, got {inv}"
    assert inv["multiline_before_l1"] == "CommentBlk", f"multiline_before_l1: {inv}"
    assert inv["multiline_before_l2"] == "Inner", f"multiline_before_l2: {inv}"
    assert inv["multiline_after_l3"] == "CommentBlk", f"multiline_after_l3 expected CommentBlk, got {inv}"
    assert inv["multiline_after_l2"] == "", f"multiline_after_l2 expected empty, got {inv}"

    suffix = "match nvim-0.12.6 + 11 structural clear/sync_idx checks" if oracle else "no oracle nvim"
    print(f"PASS syntax_clear_invariants_parity_bugs_50_51 ({len(got)} parity checks {suffix})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
