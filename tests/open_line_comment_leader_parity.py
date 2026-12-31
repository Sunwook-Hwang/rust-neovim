#!/usr/bin/env python3
"""Parity & regression test for open_line comment leader handling.

Covers:
  - comments=fb:-, fb:*, fb:+, fl:-, fr:- with o, O, <CR>, gq
  - comments=sr:/*,mb:*,ex:*/ (right/left alignment, non-empty replacement)
  - CJK text in comment leaders/bodies
  - Empty replacement vectors (must never pass 0x1 dangling pointer to vim_strnsize)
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
        "open_o_fb_dash",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fb:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- bullet item"})
vim.cmd("normal! osecond\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["- bullet item", "  second"],
    ),
    (
        "open_O_fb_dash",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fb:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- bullet item"})
vim.cmd("normal! Oabove\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["above", "- bullet item"],
    ),
    (
        "insert_cr_fb_dash",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fb:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- bullet item"})
vim.cmd("normal! A\\rnext\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["- bullet item", "  next"],
    ),
    (
        "gq_fb_dash",
        """
vim.bo.formatoptions = "tcq"
vim.bo.textwidth = 20
vim.bo.comments = "fb:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- bullet item that wraps across lines", "  more text"})
vim.cmd("normal! gggqG")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["- bullet item that", "  wraps across lines", "  more text"],
    ),
    (
        "open_o_fb_star",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fb:*"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"* star item"})
vim.cmd("normal! osecond\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["* star item", "  second"],
    ),
    (
        "open_o_fb_plus",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fb:+"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"+ plus item"})
vim.cmd("normal! osecond\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["+ plus item", "  second"],
    ),
    (
        "open_o_fl_dash",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fl:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- left aligned"})
vim.cmd("normal! osecond\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["- left aligned", "  second"],
    ),
    (
        "open_o_fr_dash",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fr:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- right aligned"})
vim.cmd("normal! osecond\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["- right aligned", "  second"],
    ),
    (
        "open_o_c_block_sr_mb_ex",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "sr:/*,mb:*,ex:*/"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"/* first line"})
vim.cmd("normal! osecond\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["/* first line", " * second"],
    ),
    (
        "open_o_fb_cjk",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "fb:-"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"- 한글 불릿 항목"})
vim.cmd("normal! o다음줄\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["- 한글 불릿 항목", "  다음줄"],
    ),
    (
        "open_o_c_block_cjk",
        """
vim.bo.formatoptions = "tcroq"
vim.bo.comments = "sr:/*,mb:*,ex:*/"
vim.api.nvim_buf_set_lines(0, 0, -1, false, {"/* 한글 주석"})
vim.cmd("normal! o다음줄\\27")
io.stdout:write(vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)) .. "\\n")
""",
        ["/* 한글 주석", " * 다음줄"],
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
    failures = 0

    for name, lua, expected in CASES:
        with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as f:
            f.write(lua)
            script = f.name
        try:
            rc, out, err = run_case(rvi, script, vimruntime=vimruntime)
            if rc != 0:
                print(f"FAIL {name}: rvi exited rc={rc} stderr={err!r}")
                failures += 1
                continue
            got = json.loads(out)
            if oracle:
                orc, oout, oerr = run_case(oracle, script, vimruntime=None)
                if orc == 0:
                    want = json.loads(oout)
                    if got != want:
                        print(f"FAIL {name}: rvi={got!r} != oracle={want!r}")
                        failures += 1
                        continue
            if got != expected:
                print(f"FAIL {name}: rvi={got!r} != expected={expected!r}")
                failures += 1
                continue
            print(f"PASS {name}: {got}")
        finally:
            os.unlink(script)

    if failures:
        print(f"FAILED {failures}/{len(CASES)} cases")
        return 1
    print(f"OK all {len(CASES)} open_line comment leader parity cases passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
