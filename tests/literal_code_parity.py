#!/usr/bin/env python3
"""A character typed by its code (`i_CTRL-V_digit`) is the one nvim 0.12.6 inserts, and the code ends
at the same key: decimal, octal, hexadecimal and both Unicode forms and mixtures of them, with every
number of digits and every kind of key after them, in Insert, Replace, Virtual Replace, Visual block
insert, `r` and the command line, from feedkeys(), a mapping, `:normal`, with 'langmap', and typed
key by key.

    literal_code_parity.py <editor binary>
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

FORMS = ["", "x", "X", "o", "O", "u", "U", "uo", "xu", "Uu"]
DIGITS = ["", "0", "6", "9", "12", "100", "255", "1F4", "00e9", "1F44D", "0001F44D", "0010FFFF"]
ENDS = ["x", "X", "o", "O", "u", "U", "g", "8", "f", "<Space>", "<CR>", "<Tab>", "<Esc>", "<BS>", "<S-Left>",
        "<C-a>", "<M-x>", "<C-v>", "é"]  # fmt: skip
# How the literal key is reached: the keys before it, the keys after it.
PLACES = {
    "insert": ("a<C-v>", "12z"),
    "insert shifted": ("a<C-S-v>", "12z"),
    "replace": ("R<C-v>", "12z"),
    "virtual replace": ("gR<C-v>", "12z"),
    "block": ("<C-v>jI<C-v>", "12z"),
    "r": ("r<C-v>", "ix"),
    "2r": ("2r<C-v>", "ix"),
    "gr": ("gr<C-v>", "ix"),
    "command line": (':"<C-v>', "12z"),
    "search": ("/a<C-v>", "12z"),
}
WAYS = ["feedkeys", "mapping", "normal", "langmap"]

SETUP = """
vim.g.c = ''
vim.o.showmode, vim.o.timeout = false, false
-- The command line is left with its text saved; everything else is seen in the buffer.
vim.keymap.set('c', '<F2>', '<Cmd>let g:c = getcmdline()<CR><C-c>')
vim.keymap.set({'n', 'x', 'i'}, '<F2>', '<Cmd>let g:c = mode()<CR><C-\\\\><C-n>')
function Reset()
  vim.cmd('silent! bwipeout!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'ab cd', 'second'})
  vim.api.nvim_win_set_cursor(0, {1, 1})
  vim.g.c, vim.v.errmsg = '', ''
end
function State()
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  local pos = vim.api.nvim_win_get_cursor(0)
  local text = table.concat({table.concat(lines, '\\n'), pos[1], pos[2], vim.g.c, vim.v.errmsg}, '|')
  return (text:gsub('[^ -~]', function(c) return ('<%02x>'):format(c:byte()) end))
end
"""
MATRIX = """
-- Silent: after a shown error the next message waits a second.
local function feed(keys)
  vim.g.keys = keys
  vim.cmd("silent! call feedkeys(g:keys, 'xt')")
end
local out = assert(io.open(vim.env.OUT, 'w'))
for line in io.lines(vim.env.CASES) do
  local way, keys = line:match('^(%S+) (.*)$')
  keys = vim.keycode(keys .. '<F2>')
  Reset()
  if way == 'normal' then
    vim.cmd('silent! normal ' .. keys)
  elseif way == 'mapping' then
    vim.keymap.set('n', '<F3>', keys, {remap = true})
    feed(vim.keycode('<F3>'))
  else
    vim.o.langmap = way == 'langmap' and 'xo,oU,1F,gx' or ''
    feed(keys)
  end
  out:write(State(), '\\n')
end
out:close()
vim.cmd('qa!')
"""


def matrix(binary: Path, cases: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script, listed, out = (Path(home, name) for name in ("t.lua", "cases", "out"))
        script.write_text(SETUP + MATRIX)
        listed.write_text("\n".join(cases) + "\n")
        env = {**editor_env(binary, home), "OUT": str(out), "CASES": str(listed)}
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script)]
        subprocess.run(command, env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        return out.read_text().splitlines()


def typed(binary: Path, cases: list[list[str]]) -> list[str]:
    """Every key in a request of its own, so that the editor waits for the next one."""
    with tempfile.TemporaryDirectory() as home:
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), True)
        try:
            editor.attach_ui(40, 6, {"rgb": True, "ext_linegrid": True})
            editor.request("nvim_exec_lua", [SETUP, []])
            result = []
            for keys in cases:
                editor.request("nvim_exec_lua", ["Reset()", []])
                for key in [*keys, "<F2>"]:
                    editor.request("nvim_input", [key])
                    editor.request("nvim_get_mode", [])
                editor.request("nvim_input", ["<C-\\><C-n>"])
                result.append(editor.request("nvim_exec_lua", ["return State()", []]))
            return result
        finally:
            editor.close()


def compare(name: str, function, binary: Path, cases: list) -> int:
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(function, (binary, Path(oracle_path())), (cases,) * 2)
    assert len(expected) == len(cases), f"the oracle answered {len(expected)} of {len(cases)} cases"
    actual += ["no answer"] * (len(cases) - len(actual))
    failures = [(case, a, e) for case, a, e in zip(cases, actual, expected) if a != e]
    for case, a, e in failures[:6]:
        print(f"{case}\n  editor {a}\n  oracle {e}")
    print(f"{'FAIL' if failures else 'PASS'} {name}: {len(cases)} cases, {len(failures)} differ")
    return len(failures)


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary = Path(sys.argv[1]).resolve()
    codes = [(form, digits, end) for form in FORMS for digits in DIGITS for end in ENDS]
    lines = [
        f"{way} {before}{''.join(code)}{after}"
        for before, after in PLACES.values()
        for number, code in enumerate(codes, len(before))
        for way in (WAYS if before == "a<C-v>" else WAYS[number % 4 :][:1])
    ]
    by_hand = [
        [before[:-5], "<C-v>", *form, *digits, end, *after]
        for before, after in (PLACES[name] for name in ("insert", "replace", "r", "command line"))
        for form in ("", "x", "o", "u", "U", "uo")
        for digits in ("", "6", "12", "100", "1F44D")
        for end in ("x", "o", "U", "g", "<Esc>", "<C-c>", "<S-Left>", "<M-x>", "é")
    ]
    failed = compare("run at once", matrix, binary, lines) + compare("typed key by key", typed, binary, by_hand)
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
