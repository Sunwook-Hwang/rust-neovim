#!/usr/bin/env python3
"""What reading an option of another buffer leaves behind is as in nvim, at every read (#665).

nvim enters the buffer for each read. Coming back it looks the previous window up in the current tab
page, puts the cursor on the text and clears the variables of the autocommand window. rvim did that for
the first read only: later reads took the value without entering the buffer.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
vim.cmd('set nomore hidden noswapfile belloff=all')
local fn, api = vim.fn, vim.api
local out = {}
local readers = {
  bo = function(b) return vim.bo[b].bufhidden end,
  api = function(b) return api.nvim_get_option_value('shiftwidth', { buf = b }) end,
  global = function(b) return api.nvim_get_option_value('tags', { buf = b }) end,
  old = function(b) return api.nvim_buf_get_option(b, 'modified') end,
  getbufvar = function(b) return fn.getbufvar(b, '&bufhidden') end,
  write = function(b) vim.bo[b].textwidth = 7 end,
  wo = function(b) return vim.wo[fn.win_getid(1)].wrap end,
  winbuf = function(b) return vim.wo[fn.win_getid(1, 1)][0].number end,
}
local targets = {
  hidden = function() return fn.bufadd('hidden') end,
  loaded = function() local b = fn.bufadd('loaded') fn.bufload(b) return b end,
  shown = function() vim.cmd('below split shown | wincmd p') return fn.bufnr('^shown$') end,
  tab = function() vim.cmd('tabnew intab | tabprevious') return fn.bufnr('^intab$') end,
  prompt = function() local b = api.nvim_create_buf(false, true) vim.bo[b].buftype = 'prompt' return b end,
  current = function() return api.nvim_get_current_buf() end,
}
local states = {
  plain = function() end,
  tabsplit = function() vim.cmd('tab split') end,
  moved = function() vim.cmd('split | tab split') end,
  wincall = function() vim.cmd('split') fn.win_execute(fn.win_getid(2), 'wincmd p') end,
  past = function() vim.cmd('normal! $') fn.setline('.', 'ab') end,
  curswant = function() vim.cmd('set virtualedit=all | normal! $20l') vim.cmd('set virtualedit=') end,
  visual = function() vim.cmd('normal! gg0v3l') end,
  closed = function() vim.cmd('split | wincmd j | quit') end,
  bufcall = function(b)
    api.nvim_buf_call(b, function() vim.wo.number = true vim.w.kept = 1 vim.g.made = fn.bufadd('made' .. fn.reltimestr(fn.reltime())) end)
  end,
}
local function sorted(t) local k = vim.tbl_keys(t) table.sort(k) return k end
for _, r in ipairs(sorted(readers)) do for _, t in ipairs(sorted(targets)) do for _, s in ipairs(sorted(states)) do for reads = 0, 3 do
  vim.cmd('silent! tabonly! | silent! only! | enew! | silent! %bwipeout!')
  vim.g.made = nil
  fn.setline(1, { 'a line of text', 'second line', 'third' })
  vim.cmd('split')
  local first = fn.win_getid(1)
  local buf = targets[t]()
  for _ = 1, math.max(reads - 1, 0) do readers[r](buf) end
  states[s](buf)
  if reads > 0 then readers[r](buf) end
  local handles = fn.win_getid() - first
  local line = { r, t, s, reads, fn.winnr(), fn.winnr('#'), fn.winnr('$'), fn.tabpagenr(), fn.tabpagenr('#'), handles,
    fn.mode(1), vim.inspect(fn.getcurpos()):gsub('%s', ''), vim.inspect(fn.winsaveview()):gsub('%s', '') }
  if vim.g.made then
    vim.cmd('sbuffer ' .. vim.g.made)
    line[#line + 1] = tostring(vim.wo.number) .. tostring(vim.w.kept)
  end
  if s == 'moved' then
    api.nvim_win_set_config(fn.win_getid(fn.tabpagewinnr(1, '#'), 1), { split = 'right', win = 0 })
    line[#line + 1] = 'moved ' .. fn.winnr('#')
  end
  vim.cmd('silent! wincmd p')
  line[#line + 1] = fn.winnr()
  vim.cmd('execute "normal! \\<Esc>"')
  for i = 1, #line do line[i] = tostring(line[i]) end
  out[#out + 1] = table.concat(line, ' ')
end end end end
fn.writefile(out, 'out')
vim.cmd('qall!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "script.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-i", "NONE", "-S", "script.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), (binary, done.returncode, done.stderr[-1500:])
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    ours, theirs = run(rvim), run(str(oracle_path()))
    assert len(ours) == len(theirs) > 1000, (len(ours), len(theirs))
    failures = [(o, t) for o, t in zip(ours, theirs) if o != t]
    for got, want in failures[:12]:
        print(f"FAIL\n  rvim {got}\n  nvim {want}")
    print(f"what the read of an option leaves behind: {len(theirs)} reads, {len(failures)} differ")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
