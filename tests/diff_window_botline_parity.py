#!/usr/bin/env python3
"""The bottom line that getwininfo() gives for a diff window right after a change, before a redraw.

An update of the diffs marks the folds of every diff window for an update, and the next question about
the filler lines of such a window does it, after which its bottom line is computed again. rvim answered
that question for a line without filler lines before it came to the folds, and gave the old bottom line.
Layouts x views x changes: getwininfo() and the view of each window after the change, after
:diffupdate and after a redraw.
Usage: diff_window_botline_parity.py RVIM [NVIM_ORACLE]
"""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _nvim_oracle import wrong_rows

RUN = r"""
local a, fn = vim.api, vim.fn
vim.cmd('set nomore noswapfile hidden diffopt=internal,filler')
local pair = { 'edit! a.txt', 'diffthis', 'vnew', 'edit! b.txt', 'diffthis' }
local layouts = {
  pair,
  vim.list_extend(vim.deepcopy(pair), { 'new', 'edit! plain.txt', 'wincmd p' }),
  { 'edit! a.txt', 'diffthis', 'vsplit', 'setl nodiff', 'vnew', 'edit! b.txt', 'diffthis' },
  vim.list_extend(vim.deepcopy(pair), { 'windo set foldmethod=manual' }),
  vim.list_extend(vim.deepcopy(pair), { 'windo set nofoldenable' }),
  vim.list_extend(vim.deepcopy(pair), { 'set diffopt=internal,filler,linematch:60' }),
  vim.list_extend(vim.deepcopy(pair), { 'set diffopt=internal' }),
}
local views = { 'normal! gg', 'normal! 41Gzt', 'normal! 41Gzt5\25', 'normal! 60Gzb', 'normal! 41Gzt2\5' }
local edits = { '', '40d', "40put ='x'", '30,45d', "39put =['1','2','3','4']", "50s/line/LINE/", 'silent %d', 'undo',
  'windo diffoff | windo diffthis', 'set diffopt-=filler | diffupdate | set diffopt+=filler',
  'setl nofoldenable | diffupdate', 'wincmd p | 40,42d', 'setl foldmethod=manual | 40d', 'diffget', 'diffoff!' }
local out = {}
local function state()
  local all = {}
  for _, info in ipairs(fn.getwininfo()) do
    local view = a.nvim_win_call(info.winid, fn.winsaveview)
    all[#all + 1] = { info.winnr, fn.bufname(info.bufnr), info.topline, info.botline, view }
  end
  return all
end
for layout, commands in ipairs(layouts) do
  for _, view in ipairs(views) do
    for _, edit in ipairs(edits) do
      vim.cmd('silent! only! | silent! %bw! | setl nodiff | set diffopt=internal,filler foldmethod& foldenable&')
      for _, command in ipairs(commands) do vim.cmd('silent ' .. command) end
      local row = { layout, view, edit }
      local function add(command)
        local ok, message = pcall(vim.cmd, command)
        row[#row + 1] = { ok, message, state() }
      end
      vim.cmd(view)
      vim.cmd('redraw')
      for _, command in ipairs({ edit, 'diffupdate', 'redraw' }) do add(command) end
      out[#out + 1] = row
    end
  end
end
fn.writefile({ vim.json.encode(out) }, vim.env.RESULT)
vim.cmd('qa!')
"""


def main():
    subject = str(Path(sys.argv[1]).resolve())
    oracle = sys.argv[2] if len(sys.argv) > 2 else oracle_path()
    if oracle is None:
        sys.exit('no nvim to compare with')
    with tempfile.TemporaryDirectory(prefix='diff-botline-') as directory:
        root = Path(directory)
        text = [f'line {n} ' + 'some text of this line ' * 6 for n in range(1, 101)]
        for name, lines in {'plain': text, 'a': text[:40] + ['only a'] * 6 + text[40:],
                            'b': text[:20] + ['only b'] * 3 + text[20:70] + text[75:]}.items():  # fmt: skip
            (root / f'{name}.txt').write_text('\n'.join(lines) + '\n')
        (root / 'run.lua').write_text(RUN)

        def run(editor, result):
            process = subprocess.run([editor, '--clean', '--headless', '-n', '-i', 'NONE', '-c', 'luafile run.lua'],
                                     cwd=root, env=editor_env(editor) | {'RESULT': result}, timeout=250,
                                     stdin=subprocess.DEVNULL, capture_output=True)  # fmt: skip
            assert (root / result).exists(), process.stderr[-2000:]
            return json.loads((root / result).read_text())

        ours, theirs = run(subject, 'ours'), run(oracle, 'theirs')
        why = 'nvim reads freed memory there, in which glibc leaves something else each time'
        rows = lambda answers: [json.dumps(row, sort_keys=True) for row in answers]  # noqa: E731
        wrong = wrong_rows('diff_window_botline_parity', rows(theirs), rows(ours), why, None)
    different = [(ours[row], theirs[row]) for row in wrong]
    for a, b in different[:20]:
        print('DIFF', a[:3])
        for step, x, y in zip(['change', 'diffupdate', 'redraw'], a[3:], b[3:]):
            if x != y:
                print(f'  after {step}\n    rvim {x}\n    nvim {y}')
    print(f'bottom line of diff windows: {len(theirs)} cases, {len(different)} differ from nvim')
    sys.exit(bool(different) or len(ours) != len(theirs))


if __name__ == '__main__':
    main()
