#!/usr/bin/env python3
"""Regression parity test for inline:word / inline:char diff refinement (P0 #11 / R277).

Verifies `diff_hlID()` highlight parity against Neovim for:
- Insertion-only inline diff blocks at start of line (`end == 0`) in 2-way and 3-way diff
- Multibyte UTF-8 separator gaps at start of line and mid-line (including `iskeyword` edge cases)
- Multi-line diff hunks (line-2 insertion-only after line-1 change)
- Empty lines, trailing insertions, `iwhiteall`, and `inline:char` boundary cases.

Usage:
  python3 tests/diff_inline_word_parity.py [path/to/rvi]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RVI = ROOT / "target/release/rvi"


def find_nvim() -> str | None:
    pinned = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
    if pinned.is_file():
        return str(pinned)
    return oracle_path()


def run_editor(bin_path: str, bufs: list[list[str]], diffopt: str, is_rvi: bool, extra_cmd: str = "") -> list:
    env = editor_env(bin_path)

    with tempfile.TemporaryDirectory() as tmp:
        paths = []
        for idx, lines in enumerate(bufs, 1):
            p = os.path.join(tmp, f"b{idx}.txt")
            Path(p).write_text("\n".join(lines) + "\n", encoding="utf-8")
            paths.append(p)
        out = os.path.join(tmp, "out.json")
        script = os.path.join(tmp, "repro.lua")

        cmds = [
            f"vim.opt.diffopt = {json.dumps(diffopt, ensure_ascii=False)}",
            f'vim.cmd("edit " .. vim.fn.fnameescape({json.dumps(paths[0])}))',
            "local wins = { vim.api.nvim_get_current_win() }",
            'vim.cmd("diffthis")',
        ]
        if extra_cmd:
            cmds.append(extra_cmd)
        for p in paths[1:]:
            cmds.append(f'vim.cmd("vsplit " .. vim.fn.fnameescape({json.dumps(p)}))')
            cmds.append("wins[#wins + 1] = vim.api.nvim_get_current_win()")
            cmds.append('vim.cmd("diffthis")')
            if extra_cmd:
                cmds.append(extra_cmd)
        cmds.append('vim.cmd("diffupdate!")')
        cmds.append(
            """
local res = {}
for i, w in ipairs(wins) do
  local b = vim.api.nvim_win_get_buf(w)
  local lines = vim.api.nvim_buf_get_lines(b, 0, -1, false)
  local bl = {}
  vim.api.nvim_win_call(w, function()
    for lnum, line in ipairs(lines) do
      local hls = {}
      for c = 1, #line do
        local id = vim.fn.diff_hlID(lnum, c)
        hls[c] = id > 0 and vim.fn.synIDattr(id, "name") or ""
      end
      bl[lnum] = hls
    end
  end)
  res[i] = bl
end
"""
        )
        cmds.append(
            f'local f = assert(io.open({json.dumps(out)}, "w")); f:write(vim.json.encode(res)); f:close()'
        )
        Path(script).write_text("\n".join(cmds) + "\n", encoding="utf-8")

        subprocess.run(
            [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", script, "+qa!"],
            env=env,
            check=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=15,
        )
        return json.loads(Path(out).read_text(encoding="utf-8"))


CASES: list[tuple[str, list[list[str]], str, str]] = [
    ("r277_2way_start_ins", [["  spaces  "], ["common anchor"]], "internal,filler,closeoff,inline:word", ""),
    ("r277_3way_start_ins", [["  spaces  "], ["  spaces  _0"], ["common anchor"]], "internal,filler,closeoff,inline:word", ""),
    ("utf8_start_ins_emdash", [["—spaces—"], ["common—anchor"]], "internal,filler,closeoff,inline:word", ""),
    ("utf8_start_ins_3way", [["·spaces·"], ["·spaces·_0"], ["common·anchor"]], "internal,filler,closeoff,inline:word", ""),
    ("utf8_sep_gap_midline", [["foo—bar baz"], ["qux—quux corge"]], "internal,filler,closeoff,inline:word", ""),
    ("utf8_sep_gap_isk_high", [["foo—bar baz"], ["qux—quux corge"]], "internal,filler,closeoff,inline:word", 'vim.bo.iskeyword = "@,48-57,_,128-255"'),
    ("utf8_6byte_2char_gap", [["aaaaaa——bbbbbb"], ["cccccc——dddddd"]], "internal,filler,closeoff,inline:word", ""),
    ("utf8_emoji_gap", [["aaaaaa😀bbbbbb"], ["cccccc😀dddddd"]], "internal,filler,closeoff,inline:word", ""),
    ("line2_ins_after_diff_line1", [["aaa xxx", "  spaces  "], ["bbb xxx", "common anchor"]], "internal,filler,closeoff,inline:word", ""),
    ("empty_line_in_hunk", [["", "  spaces  "], ["x", "common anchor"]], "internal,filler,closeoff,inline:word", ""),
    ("iwhiteall_inline_word", [["  spaces  "], ["common anchor"]], "internal,filler,closeoff,iwhiteall,inline:word", ""),
    ("trailing_ins_word", [["foo  "], ["foo bar  baz"]], "internal,filler,closeoff,inline:word", ""),
    ("ascii_5byte_gap_merge", [["aaaaaaaaaa     bbbbbbbbbb"], ["cccccccccc     dddddddddd"]], "internal,filler,closeoff,inline:word", ""),
    ("ascii_6byte_gap_split", [["aaaaaaaaaa      bbbbbbbbbb"], ["cccccccccc      dddddddddd"]], "internal,filler,closeoff,inline:word", ""),
    ("inline_char_start_ins", [["  spaces  "], ["common anchor"]], "internal,filler,closeoff,inline:char", ""),
    ("inline_char_multiline", [["aaa xxx", "  spaces  "], ["bbb xxx", "common anchor"]], "internal,filler,closeoff,inline:char", ""),
]


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else str(DEFAULT_RVI)
    if not Path(rvi_bin).is_file():
        print(f"FAIL diff_inline_word_parity: missing rvi binary at {rvi_bin}", file=sys.stderr)
        return 1
    nvim_bin = find_nvim()
    if nvim_bin is None:
        print("FAIL diff_inline_word_parity: nvim binary not found for parity reference", file=sys.stderr)
        return 1

    failures = 0
    for name, bufs, diffopt, extra in CASES:
        nv = run_editor(nvim_bin, bufs, diffopt, is_rvi=False, extra_cmd=extra)
        rv = run_editor(rvi_bin, bufs, diffopt, is_rvi=True, extra_cmd=extra)
        if nv != rv:
            failures += 1
            print(f"FAIL {name} ({diffopt}):", file=sys.stderr)
            for i in range(len(bufs)):
                if nv[i] != rv[i]:
                    print(f"  Buf {i + 1} nvim: {nv[i]}", file=sys.stderr)
                    print(f"  Buf {i + 1} rvi : {rv[i]}", file=sys.stderr)

    if failures:
        print(f"FAIL diff_inline_word_parity ({failures}/{len(CASES)} cases mismatched)", file=sys.stderr)
        return 1

    print(f"PASS diff_inline_word_parity ({len(CASES)}/{len(CASES)} inline:word/char cases == nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
