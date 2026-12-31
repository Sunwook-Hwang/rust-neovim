#!/usr/bin/env python3
"""A new line begins like in nvim, whatever the line, the options and the way it is opened.

The line that is split, the comment leader and what goes to the new line are owned texts with
lengths. Each text is opened with each way (o, O, <CR> at places in the line, in Insert, Replace and
Virtual Replace mode, with <BS> after it) under each set of options: comment leaders that are
replaced on the left and on the right, wide and composing characters in and next to them,
'smartindent' with '#', braces and parentheses, 'cindent' with a line comment behind code,
'copyindent', 'list' formatting and a prompt buffer. Text, cursor, marks and extmarks must be those
of nvim 0.12.6.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out = {}
vim.cmd('set nofsync noswapfile hidden cpo-=L')
local texts = {
  {}, { '' }, { 'word' }, { '  two words  ' }, { '\t tab in front' },
  { '// one' }, { '  //  two  ' }, { 'code(); // behind' }, { "s = '// no'; /* c */" },
  { '/* start' }, { '/*' }, { '  /* start', '   * middle' }, { '/*', ' * middle', ' */' }, { ' * a */ b', 'c' },
  { '- item', '  more' }, { '\t- item' }, { '> > quoted' }, { '한글// 뒤' }, { '한한 머리말', '둘' }, { '한\tx' }, { 'é- x' }, { '«« deep' },
  { 'if (a) {' }, { '  while (x)', '}' }, { 'f(a,', '    b) {' }, { 'f(a,', '    b);' }, { '}' }, { '#if 1', '  x', '#endif' }, { '  a', '#define b \\', '  c', 'd' },
  { '  /* a', '   * b */', 'c' }, { 'else' }, { '  if x' }, { ' \t mixed' }, { '\\ line' },
}
local options = {
  '', 'ai', 'ai et sw=4', 'ai ci pi noet ts=8 sw=3', 'si ai sw=4', 'si noai sw=4 sr', 'cin sw=4', 'cin nosi fo-=/ fo+=/', 'ai list ts=4', 'lisp ai',
  'ai com=fb:-,://,n:>', 'com=sr:/*,mb:*,ex:*/', 'ai com=s1:/*,mb:*,ex:*/', 'com=srb:/*,mb:**,exr:**/', 'ai com=sl:/*,mb:한,ex:*/',
  'com=b:한,f:«,:»', 'ai com=sr-1:한한,mb:x,ex:y', 'com=sl4:/*,m:+,ex:*/', 'ai com=s:«,m:é,e:»,fr3:-', "ai inde=2", 'com=O://,f:/*',
}
local ways = {
  'ox', 'Ox', 'A\rx', 'I\rx', '3|i\rx', '5|i\r\r', '7|i\r\27', '3|R\rx', '3|R\rx\8\8\8', '2|gR\rxyz', '2|gR\rx\8\8\8', 'A\rx\r', 'o', 'O}', 'o}', 'o{\r}', 'o#x', 'oa\rb\8\8\8\8', '4|i\r\4y', 'j3|i\rz', 'jOz', 'joz',
}
local ns = vim.api.nvim_create_namespace('open-line')
local function answer(tag)
  out[#out + 1] = vim.json.encode({ tag, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos(), vim.fn.getpos("'["),
    vim.fn.getpos("']"), vim.fn.getpos("'a"), vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {}) })
end
for t, text in ipairs(texts) do
  for o, option in ipairs(options) do
    for w, way in ipairs(ways) do
      vim.cmd('enew!')
      vim.bo.formatoptions = (t + w) % 2 == 0 and 'tcroql/' or 'ro2n'
      for word in vim.gsplit(option, ' ', { trimempty = true }) do vim.cmd('setlocal ' .. word) end
      vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
      for l, line in ipairs(text) do
        for _, c in ipairs({ 0, math.floor(#line / 2), #line }) do vim.api.nvim_buf_set_extmark(0, ns, l - 1, c, {}) end
      end
      vim.fn.cursor(1, 1)
      vim.cmd('silent! normal! 03|ma')
      vim.cmd('silent! normal! ' .. way)
      answer({ t, option, way })
      vim.cmd('silent! undo')
      out[#out + 1] = vim.json.encode({ t, o, w, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getcurpos() })
      vim.cmd('bwipe!')
    end
  end
end
-- 'textwidth' opens lines too, with the indent of a list.
for _, option in ipairs(options) do
  for _, fo in ipairs({ 'tcroql', 'tcqn2', 'tca', 'tcqw' }) do
    vim.cmd('enew!')
    vim.bo.formatoptions = fo
    for word in vim.gsplit(option, ' ', { trimempty = true }) do vim.cmd('setlocal ' .. word) end
    vim.bo.textwidth = 16
    for _, line in ipairs({ '1. a list with many words in it', '  // a comment 한글 which goes on and on', '/* start of a long one that is split', '- short dash and more text' }) do
      vim.cmd('silent! normal! Go' .. line)
      answer({ option, fo, line })
    end
    vim.cmd('silent! normal! gggqG')
    answer({ option, fo })
    vim.cmd('bwipe!')
  end
end
-- A prompt keeps its place when a line is opened above it.
for _, prompt in ipairs({ '% ', 'ask> ', '', '한 ' }) do
  vim.cmd('enew!')
  vim.bo.buftype = 'prompt'
  vim.fn.prompt_setprompt(vim.fn.bufnr(), prompt)
  for _, way in ipairs({ 'Aone\27', 'Otwo\27', 'O\27', 'ggOthree\27', 'G3|i\14x\27' }) do
    vim.cmd('silent! normal! ' .. way)
    answer({ prompt, way, vim.fn.getpos("':") })
  end
  vim.bo.buftype = ''
  vim.cmd('bwipe!')
end
vim.fn.writefile(out, 'answers')
vim.cmd('qall!')
"""


def answers(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        script = home / "script.lua"
        script.write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script), "-c", "cquit"],
            cwd=home,
            env=editor_env(binary, home),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=300,
            check=False,
        )
        found = home / "answers"
        assert found.exists(), f"{binary}: no answers, exit {done.returncode}: {done.stderr[-600:]}"
        return found.read_text(errors="backslashreplace").split("\n")


def main() -> int:
    ours, theirs = answers(str(Path(sys.argv[1]).resolve())), answers(str(oracle_path()))
    if len(theirs) < 30000:
        print(f"FAIL open_line_matrix_parity: nvim gave {len(theirs)} answers")
        return 1
    wrong = [(a, b) for a, b in zip(ours, theirs) if a != b]
    if wrong or len(ours) != len(theirs):
        for ours_at, theirs_at in wrong[:3]:
            print(f"rvim {ours_at}\nnvim {theirs_at}")
        print(f"FAIL open_line_matrix_parity: {len(wrong)} of {len(theirs)} differ, {len(ours)} given")
        return 1
    print(f"PASS open_line_matrix_parity ({len(theirs)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
