#!/usr/bin/env python3
"""CTRL-X CTRL-D and CTRL-X CTRL-I after a space complete an empty word instead of crashing.

The define and include search with every kind of word (empty, a prefix, multibyte, no match) x
'define' x 'ignorecase' x 'infercase', from Insert mode and through :dsearch, :isearch, [d and [i.
Each case runs in its own editor process, so a crash shows as that case's result.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local out = {}
local text = { '#include "inc.h"', '#define onmacro 1', '#define ONUPPER 2', '#define élan 3', '#define', 'one two', '' }
for _, define in ipairs { '', [[^\s*#\s*define]] } do
  for _, ignorecase in ipairs { false, true } do
    for _, infercase in ipairs { false, true } do
      for _, before in ipairs { '', 'x ', 'on', 'x on', 'él', 'É', 'zzz', '(' } do
        vim.o.define, vim.o.include = define, [[^\s*#\s*include]]
        vim.o.ignorecase, vim.bo.infercase = ignorecase, infercase
        for _, keys in ipairs(KEYS) do
          vim.cmd('silent! %d _')
          vim.api.nvim_buf_set_lines(0, 0, -1, true, text)
          vim.api.nvim_buf_set_lines(0, 6, 7, true, { before })
          vim.api.nvim_win_set_cursor(0, { 7, 0 })
          vim.v.errmsg = ''
          local ok, err = pcall(vim.api.nvim_feedkeys, vim.keycode(keys), 'tx', false)
          out[#out + 1] = vim.inspect({ define, ignorecase, infercase, before, keys, ok or tostring(err), vim.v.errmsg,
            vim.api.nvim_win_get_cursor(0), vim.api.nvim_buf_get_lines(0, 5, -1, true) }, { newline = '', indent = '' })
        end
      end
    end
  end
end
vim.fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""
KEYS = [
    "A<C-X><C-D><Esc>", "A<C-X><C-D><C-N><Esc>", "A<C-X><C-D><C-X><C-D><Esc>", "A<C-X><C-I><Esc>",
    "A<C-X><C-I><C-X><C-I><Esc>", "A<C-N><Esc>", "$[d", "$[i", "$[<C-D>", ":dsearch /on/<CR>",
    ":isearch /on/<CR>", ":dsearch //<CR>", ":dsearch on<CR>",
]  # fmt: skip


def run(binary: Path, home: Path, keys: str) -> list[str]:
    home.mkdir()
    script, out = home / "case.lua", home / "out"
    (home / "inc.h").write_text("#define oninclude 4\nonword\n", encoding="utf-8")
    script.write_text(f"local KEYS = {{ [[{keys}]] }}\n{LUA}", encoding="utf-8")
    process = subprocess.run(
        [binary, "--headless", "--clean", "-n", "-i", "NONE", "-S", script],
        env=editor_env(binary, home, OUT=str(out)),
        cwd=home,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=120,
    )
    if process.returncode or not out.exists():
        return [f"{keys}: exit status {process.returncode}"]
    return out.read_text(encoding="utf-8", errors="replace").splitlines()


def main() -> None:
    binary, cases, bad = Path(sys.argv[1]).resolve(), 0, []
    with tempfile.TemporaryDirectory() as scratch:
        for index, keys in enumerate(KEYS):
            got = run(binary, Path(scratch) / f"rvim{index}", keys)
            want = run(Path(pinned_nvim()), Path(scratch) / f"nvim{index}", keys)
            assert len(want) > 1, want
            cases += len(want)
            if len(got) != len(want):
                bad.append((got[0], f"{len(want)} results"))
            bad += [(g, w) for g, w in zip(got, want) if len(got) == len(want) and g != w]
    for g, w in bad[:10]:
        print(f"rvim {g}\nnvim {w}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} differences in {cases} cases")
    print(f"PASS: {cases} include and define searches equal nvim's")


if __name__ == "__main__":
    main()
