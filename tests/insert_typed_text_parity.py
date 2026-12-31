#!/usr/bin/env python3
"""Typed text goes into the buffer as in nvim 0.12.6: line breaks at 'textwidth' and by
'formatexpr', the end of a three-piece comment, abbreviations in text that is typed ahead, text
that InsertCharPre changes, special keys after CTRL-V, digraphs, CTRL-E and CTRL-Y, CTRL-T and
CTRL-D, the repeat of an insert (`.`, a count, CTRL-A, the "." register) and the line of a prompt
buffer. Compared are the lines, the cursor, the mode, the "." register, the byte events of the
buffer and the messages, each after the insert, after <Esc> and after two repeats.

    insert_typed_text_parity.py <editor binary>
"""
from __future__ import annotations

import itertools
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

SETUP = r"""
vim.o.shortmess, vim.o.timeout, vim.o.ttimeout, vim.o.swapfile = vim.o.shortmess .. 'I', false, false, false
vim.cmd('iabbrev foo <bar>|iabbrev teh the')
vim.keymap.set('i', '<F7>', 'foo (bar 0^ foo 1')
vim.keymap.set('n', 'Q', function() vim.v.errmsg = '' vim.cmd('normal! 2".p') end)
local log = {}
function Format()
  table.insert(log, { 'formatexpr', vim.v.lnum, vim.v.count, vim.v.char })
  return vim.v.char == 'z' and 0 or 1
end
local replace = { x = '', a = 'e\u{301}z', b = '日\r1', c = '0', d = '^', e = '\n', f = '\27', g = '\u{301}' }
function Reset(lines, options, pre)
  vim.cmd('enew!')
  vim.cmd('set textwidth=0 formatoptions& comments& autoindent& list& virtualedit= formatexpr= shiftwidth& vartabstop=')
  if options ~= '' then vim.cmd('set ' .. options) end
  vim.api.nvim_create_augroup('typed', {})
  if pre then
    vim.api.nvim_create_autocmd('InsertCharPre', { group = 'typed', callback = function()
      table.insert(log, { 'char', vim.v.char })
      vim.v.char = replace[vim.v.char] or vim.v.char
      local ok, message = pcall(vim.api.nvim_buf_set_lines, 0, 0, 0, false, { 'no' })
      table.insert(log, { ok, message })
    end })
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_buf_attach(0, false, { on_bytes = function(_, _, tick, ...) table.insert(log, { ... }) end })
  vim.v.errmsg, log = '', {}
end
function Prompt(text, line, col)
  vim.bo.buftype = 'prompt'
  if text ~= '-' then vim.fn.prompt_setprompt(vim.fn.bufnr(), text) end
  vim.fn.prompt_setcallback(vim.fn.bufnr(), function(entered) table.insert(log, { 'entered', entered }) end)
  if line > 0 then pcall(vim.api.nvim_buf_set_mark, 0, ':', line, col, {}) end
end
function State()
  local seen = log
  log = {}
  return { vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.'), vim.fn.mode(1), vim.fn.getreg('.'),
    vim.v.char, vim.v.errmsg, vim.bo.textwidth, vim.inspect(seen) }
end
"""
LINES = [
    [""],
    ["  /* one", "   * two three  ", "\t한글 a\tb e\u0301x", ""],
    ["aaaa bbbb cccc dddd", " - item one", "x"],
]
OPTIONS = ["", "tw=14 fo=tcqron ai", "tw=9 fo=tcqlbB1", "tw=9 fo=tcqv formatexpr=v:lua.Format()", "tw=8 fo=taw ai si sw=3",
           "ai fo+=ro com=s1:/*,mb:*,ex:*/ list ve=all vts=3,5"]  # fmt: skip
KEYS = [
    "Ahello worldly foo wordsz", "A teh foo, foo<Esc>", "2oab 0<Esc>", "3A0<Esc>", "3A^<Esc>", "i0<C-d>x", "A^<C-d>y", "A<C-t>x<C-d>",
    "jA<CR>/", "A<CR>word<CR>/", "A/", "jA /", "RabcdefghiJKLMN", "gRab한<Tab>cd", "A<F7> <F7><Esc>", "R<F7>",
    "A<C-v><F2><C-v><C-Home><C-v><M-x>", "A<M-a><S-F3>", "A<C-v>065<C-v>u65e5<C-v>x41<C-v>0<C-v>^", "A<C-k>e:<C-k>a<Esc>", "A<C-k><F2><C-k>zz",
    "A<C-k><Esc>x<C-k><C-a>", "jA<C-y><C-y><C-e><C-e>", "jlli<C-y><C-e><C-y><C-y><C-e>", "Go<C-y><C-y><C-y><C-y><C-e>",
    "Aabcxdefg<Esc>", "Aaab<Left>c<C-g>ux", "Axyz <C-n>", "A<C-a>", "A<C-r>.<C-@>", "ce0^<Esc>Q", "A日本語 e\u0301 日本語 本<Esc>", "ggOh<CR>^<Esc>",
]  # fmt: skip
PROMPTS = list(itertools.product(["", "-", "> ", "한: "], [0, 1, 3], [0, 2, 40]))
PROMPT_KEYS = ["ihi<CR>there", "Ax<Esc>Iy", "ddiz", "ggdGiq<BS><BS><BS>", "ggix<C-u>y", "Gia<Esc>0iq"]


def run(binary: Path, cases: list[tuple]) -> list:
    result = []
    with tempfile.TemporaryDirectory() as home:
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), True)

        def state(keys: str) -> list:
            editor.request("nvim_input", [keys])
            for _ in range(2):
                mode = editor.request("nvim_get_mode", [])
            return [mode, None if mode["blocking"] else editor.request("nvim_exec_lua", ["return State()", []])]

        try:
            editor.attach_ui(60, 12, {"rgb": True, "ext_linegrid": True})
            editor.request("nvim_exec_lua", [SETUP, []])
            for lines, options, pre, prompt, keys in cases:
                editor.request("nvim_input", ["<C-\\><C-n>"])
                editor.request("nvim_get_mode", [])
                editor.request("nvim_exec_lua", ["Reset(...)", [lines, options, pre]])
                if prompt:
                    editor.request("nvim_exec_lua", ["Prompt(...)", list(prompt)])
                steps = [state(part) for part in (keys, "<Esc>", ".", "2.")]
                editor.request("nvim_command", ["set nomodified"])
                result.append(steps)
        finally:
            editor.close()
    return result


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    cases = [(*case, None, keys) for *case, keys in itertools.product(LINES, OPTIONS, [False, True], KEYS)]
    cases += [(LINES[2], "", False, prompt, keys) for prompt in PROMPTS for keys in PROMPT_KEYS]
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())), (cases,) * 2)
    failures = [(case, a, e) for case, a, e in zip(cases, actual, expected) if a != e]
    for case, a, e in failures[:4]:
        step = next(i for i, (x, y) in enumerate(zip(a, e)) if x != y)
        print(f"{case} step {step}\n  editor {a[step]}\n  oracle {e[step]}")
    inserted = sum(steps[0][1] is not None and steps[0][1][0] != case[0] for case, steps in zip(cases, expected))
    print(f"{'FAIL' if failures else 'PASS'} {len(cases)} cases, {len(failures)} differ, {inserted} changed the lines")
    return 1 if failures or inserted < len(cases) // 2 else 0


if __name__ == "__main__":
    raise SystemExit(main())
