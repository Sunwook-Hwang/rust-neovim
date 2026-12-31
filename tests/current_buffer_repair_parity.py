#!/usr/bin/env python3
"""What puts the current buffer right again, and what does not, is as in nvim (#257).

win_execute(<float>, 'close') can leave the buffer of another window current: typed text would go into
a buffer that is not shown. In nvim everything that visits another buffer or window and comes back
makes the buffer of the current window current again, also reading an option. rvim read the option
without the visit. Every function that looks at another buffer or window is called in that state;
after it the current buffer, the buffer of the window and the place where typed text lands must be
those of nvim 0.12.6.
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out, api, fn = {}, vim.api, vim.fn
vim.cmd('set noswapfile hidden | let g:v = 1')
local options = { 'buftype', 'tabstop', 'undolevels', 'omnifunc', 'modified', 'fileformat', 'autoread',
  'path', 'number', 'wrap', 'statusline', 'scrolloff', 'winhighlight', 'columns', 'filetype' }
local acts = { ['nothing'] = function() end }
for _, name in ipairs(options) do
  acts['get buf ' .. name] = function(b) return api.nvim_get_option_value(name, { buf = b }) end
  acts['get win ' .. name] = function(_, w) return api.nvim_get_option_value(name, { win = w }) end
  acts['get local ' .. name] = function(b) return api.nvim_get_option_value(name, { buf = b, scope = 'local' }) end
  acts['old buf ' .. name] = function(b) return api.nvim_buf_get_option(b, name) end
  acts['old win ' .. name] = function(_, w) return api.nvim_win_get_option(w, name) end
  acts['getbufvar &' .. name] = function(b) return fn.getbufvar(b, '&' .. name) end
  acts['getwinvar &' .. name] = function(_, w) return fn.getwinvar(fn.win_id2win(w), '&' .. name) end
  acts['gettabwinvar &' .. name] = function(_, w) return fn.gettabwinvar(1, w, '&' .. name) end
end
for name, act in pairs({
  ['getbufvar all'] = function(b) return #fn.getbufvar(b, '') end,
  ['getbufvar v'] = function(b) return fn.getbufvar(b, 'changedtick') end,
  ['getwinvar v'] = function(_, w) return fn.getwinvar(w, 'v') end,
  ['getwinvar all'] = function(_, w) return #fn.getwinvar(w, '&') end,
  ['setbufvar'] = function(b) fn.setbufvar(b, 'v', 1) end,
  ['setbufvar &'] = function(b) fn.setbufvar(b, '&tabstop', 3) end,
  ['setwinvar'] = function(_, w) fn.setwinvar(w, 'v', 1) end,
  ['setwinvar &'] = function(_, w) fn.setwinvar(w, '&number', 1) end,
  ['set buf'] = function(b) api.nvim_set_option_value('tabstop', 5, { buf = b }) end,
  ['set win'] = function(_, w) api.nvim_set_option_value('number', true, { win = w }) end,
  ['getbufline'] = function(b) return fn.getbufline(b, 1) end,
  ['setbufline'] = function(b) return fn.setbufline(b, 1, 'x') end,
  ['appendbufline'] = function(b) return fn.appendbufline(b, 1, 'x') end,
  ['deletebufline'] = function(b) return fn.deletebufline(b, 1) end,
  ['buf_get_lines'] = function(b) return api.nvim_buf_get_lines(b, 0, -1, false) end,
  ['buf_set_lines'] = function(b) api.nvim_buf_set_lines(b, 0, -1, false, { 'y' }) end,
  ['buf_set_text'] = function(b) api.nvim_buf_set_text(b, 0, 0, 0, 0, { 'z' }) end,
  ['buf_get_text'] = function(b) return api.nvim_buf_get_text(b, 0, 0, 0, 0, {}) end,
  ['buf_get_mark'] = function(b) return api.nvim_buf_get_mark(b, '"') end,
  ['buf_get_offset'] = function(b) return api.nvim_buf_get_offset(b, 0) end,
  ['buf_line_count'] = function(b) return api.nvim_buf_line_count(b) end,
  ['buf_call'] = function(b) return api.nvim_buf_call(b, fn.bufnr) end,
  ['buf_get_name'] = function(b) return #api.nvim_buf_get_name(b) end,
  ['buf_set_name'] = function(b) api.nvim_buf_set_name(b, 'other') end,
  ['buf_get_keymap'] = function(b) return #api.nvim_buf_get_keymap(b, 'n') end,
  ['buf_get_commands'] = function(b) return #api.nvim_buf_get_commands(b, {}) end,
  ['buf_set_extmark'] = function(b) return api.nvim_buf_set_extmark(b, api.nvim_create_namespace('n'), 0, 0, {}) end,
  ['win_call'] = function(_, w) return api.nvim_win_call(w, fn.bufnr) end,
  ['win_execute'] = function(_, w) return fn.win_execute(w, 'echo 1') end,
  ['win_get_cursor'] = function(_, w) return api.nvim_win_get_cursor(w) end,
  ['win_set_cursor'] = function(_, w) api.nvim_win_set_cursor(w, { 1, 0 }) end,
  ['win_text_height'] = function(_, w) return api.nvim_win_text_height(w, {}).all end,
  ['getwininfo'] = function(_, w) return #fn.getwininfo(w) end,
  ['getbufinfo'] = function(b) return #fn.getbufinfo(b) end,
  ['getmatches'] = function(_, w) return fn.getmatches(w) end,
  ['matchadd'] = function(_, w) return fn.matchadd('Error', 'x', 1, -1, { window = w }) > 0 end,
  ['getcwd'] = function(_, w) return #fn.getcwd(w) > 0 end,
  ['line'] = function(_, w) return fn.line('$', w) end,
  ['getcurpos'] = function(_, w) return fn.getcurpos(w) end,
  ['getjumplist'] = function(_, w) return #fn.getjumplist(w) end,
  ['getloclist'] = function(_, w) return fn.getloclist(w) end,
  ['getcharpos'] = function() return fn.getcharpos('.') end,
  ['getpos'] = function() return fn.getpos("'a") end,
  ['screenpos'] = function(_, w) return fn.screenpos(w, 1, 1) end,
  ['undotree'] = function(b) return fn.undotree(b).seq_last end,
  ['bufload'] = function(b) return fn.bufload(b) end,
  ['prompt'] = function(b) return fn.prompt_getprompt(b) end,
  ['sign_place'] = function(b) return fn.sign_getplaced(b) end,
  ['eval_statusline'] = function(_, w) return api.nvim_eval_statusline('%n', { winid = w }).str end,
  ['get_option_info'] = function(b) return api.nvim_get_option_info2('tabstop', { buf = b }).last_set_sid end,
  ['redraw'] = function() vim.cmd('redraw') end,
  ['vim.bo'] = function(b) return vim.bo[b].tabstop end,
  ['vim.wo'] = function(_, w) return vim.wo[w].wrap end,
  ['doautocmd'] = function(b) api.nvim_exec_autocmds('User', { buffer = b }) end,
  ['silent bufdo'] = function() vim.cmd('silent! checktime') end,
}) do acts[name] = act end
local names = vim.tbl_keys(acts)
table.sort(names)
for _, name in ipairs(names) do
  for _, of in ipairs({ 'this window', 'other window', 'no window' }) do
    vim.cmd('silent! setl nopvw | silent! only! | silent! %bwipe!')
    vim.cmd('enew | call setline(1, "first") | let g:first = bufnr()')
    vim.cmd('new | setl bt=nofile bh=hide nobl | silent! setl pvw')
    local target = fn.bufnr()
    if of == 'other window' then target = vim.g.first end
    if of == 'no window' then target = fn.bufadd('third'); fn.bufload(target) end
    local other = fn.win_getid(of == 'other window' and 2 or 1)
    local float = api.nvim_open_win(0, true, { relative = 'cursor', row = 1, col = 0, width = 20, height = 4 })
    fn.win_execute(float, 'close')
    local before = fn.bufnr() == fn.winbufnr(0)
    local ok, value = pcall(acts[name], target, other)
    local after = fn.bufnr() == fn.winbufnr(0)
    vim.cmd('silent! normal! itext')
    out[#out + 1] = table.concat({ name, of, tostring(before), tostring(after),
      vim.inspect({ ok, ok and value or tostring(value):gsub('.*%.lua:%d+: ', '') }):gsub('%s+', ' '),
      vim.inspect({ fn.getbufline(fn.winbufnr(0), 1, '$'), fn.getbufline(vim.g.first, 1, '$') }):gsub('%s+', ' ') }, ' | ')
  end
end
vim.fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=90,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return out.read_text().replace(str(home), "HOME").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(run, (rvim, str(oracle_path())))
    assert len(got) == len(want) > 300, (len(got), len(want))
    # The state is there before the call, and some calls put it right and some do not.
    assert any(" | false | true | " in line for line in want), want[0]
    assert not any(" | true | " in line.split(" | {")[0][:-7] for line in want), "the state is not there"
    assert any(" | false | false | " in line for line in want), want[0]
    failures = 0
    for ours, theirs in zip(got, want):
        if ours != theirs:
            failures += 1
            print(f"FAIL rvim {ours}\n     nvim {theirs}")
    print(f"calls with the buffer of another window current: {len(want)}, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
