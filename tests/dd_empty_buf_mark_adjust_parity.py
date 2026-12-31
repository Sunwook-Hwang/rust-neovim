#!/usr/bin/env python3
"""Parity & regression test for dd/cc/dG/%d on 1-empty-line buffer.

Verifies the distinction between:
  - truly ML_EMPTY buffer (fresh `enew!`) where dd is a no-op
  - non-ML_EMPTY 1-empty-line buffer (after `nvim_buf_set_lines(0, 0, -1, false, {""})`)
    where dd / %d / dG / cc must run mark_adjust, on_bytes, changedtick, b_changed, and undo.
"""

import json
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path


def find_oracle():
    for candidate in (
        os.environ.get("NVIM_ORACLE"),
        os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim"),
        oracle_path(),
    ):
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


CASES = [
    (
        "dd_after_set_lines_empty_mark_adjust",
        """
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, {""})
vim.fn.setpos("'b", {0, 3, 1, 0})
local tick_before = vim.api.nvim_buf_get_changedtick(0)
vim.cmd("normal! dd")
local tick_after = vim.api.nvim_buf_get_changedtick(0)
io.stdout:write(vim.json.encode({
  mark_b = vim.fn.getpos("'b")[2],
  lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
  modified = vim.bo.modified,
  tick_changed = tick_after > tick_before,
}) .. "\\n")
""",
    ),
    (
        "dd_on_fresh_enew_ml_empty",
        """
vim.cmd("enew!")
vim.fn.setpos("'b", {0, 3, 1, 0})
local tick_before = vim.api.nvim_buf_get_changedtick(0)
vim.cmd("normal! dd")
local tick_after = vim.api.nvim_buf_get_changedtick(0)
io.stdout:write(vim.json.encode({
  mark_b = vim.fn.getpos("'b")[2],
  lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
  modified = vim.bo.modified,
  tick_changed = tick_after > tick_before,
}) .. "\\n")
""",
    ),
    (
        "dG_after_set_lines_empty_mark_adjust",
        """
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, {""})
vim.fn.setpos("'b", {0, 3, 1, 0})
vim.cmd("normal! dG")
io.stdout:write(vim.json.encode({
  mark_b = vim.fn.getpos("'b")[2],
  lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
}) .. "\\n")
""",
    ),
    (
        "ex_percent_d_after_set_lines_empty_on_bytes",
        """
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, {""})
local b = vim.api.nvim_get_current_buf()
local events = {}
vim.api.nvim_buf_attach(b, false, {
  on_bytes = function(_, _, _, sr, sc, sb, oer, oec, oeb, ner, nec, neb)
    events[#events + 1] = { sr, sc, sb, oer, oec, oeb, ner, nec, neb }
  end,
})
vim.cmd("silent %d")
io.stdout:write(vim.json.encode({
  events = events,
  lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
}) .. "\\n")
""",
    ),
    (
        "cc_and_undo_after_set_lines_empty",
        """
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, {""})
vim.o.undolevels = vim.o.undolevels
vim.cmd("normal! cchello\\27")
local after_cc = vim.api.nvim_buf_get_lines(0, 0, -1, false)
vim.cmd("silent undo")
local after_undo = vim.api.nvim_buf_get_lines(0, 0, -1, false)
io.stdout:write(vim.json.encode({
  after_cc = after_cc,
  after_undo = after_undo,
}) .. "\\n")
""",
    ),
    (
        "dd_extmark_and_undo_after_set_lines_empty",
        """
vim.cmd("enew!")
vim.api.nvim_buf_set_lines(0, 0, -1, false, {""})
local b = vim.api.nvim_get_current_buf()
local ns = vim.api.nvim_create_namespace("dd_empty_test")
vim.api.nvim_buf_set_extmark(b, ns, 0, 0, { right_gravity = true })
vim.o.undolevels = vim.o.undolevels
vim.cmd("normal! dd")
local marks = vim.api.nvim_buf_get_extmarks(b, ns, 0, -1, {})
io.stdout:write(vim.json.encode({
  marks = marks,
  lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
}) .. "\\n")
""",
    ),
]


def run_case(binary, script, vimruntime=None):
    env = editor_env(binary)
    if vimruntime is not None:
        env["VIMRUNTIME"] = vimruntime
    p = subprocess.run(
        [binary, "-u", "NONE", "-n", "--headless", "-l", script],
        capture_output=True,
        text=True,
        env=env,
        timeout=15,
    )
    return p.returncode, p.stdout.strip(), p.stderr.strip()


def main():
    args = sys.argv[1:]
    if len(args) >= 2 and args[0] == "--bin":
        rvi = args[1]
    elif len(args) >= 1:
        rvi = args[0]
    else:
        rvi = os.path.join(os.path.dirname(__file__), "..", "target", "verify", "rvi")

    vimruntime = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "runtime"))
    oracle = find_oracle()
    if not oracle:
        print("FAIL: no nvim oracle found")
        return 1

    failures = 0
    for name, lua in CASES:
        with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as f:
            f.write(lua)
            script = f.name
        try:
            rc, out, err = run_case(rvi, script, vimruntime=vimruntime)
            orc, oout, oerr = run_case(oracle, script, vimruntime=None)
            if rc != 0 or orc != 0:
                print(f"FAIL {name}: rvi rc={rc} err={err!r} | oracle rc={orc} err={oerr!r}")
                failures += 1
                continue
            got = json.loads(out)
            want = json.loads(oout)
            if got != want:
                print(f"FAIL {name}: rvi={got!r} != oracle={want!r}")
                failures += 1
                continue
            print(f"PASS {name}: {got}")
        finally:
            os.unlink(script)

    if failures:
        print(f"FAILED {failures}/{len(CASES)} cases")
        return 1
    print(f"OK all {len(CASES)} dd_empty_buf_mark_adjust parity cases passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
