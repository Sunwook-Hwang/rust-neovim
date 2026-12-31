#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim._core.defaults after bare startup (`-u NONE -i NONE --noplugin`), rvim vs official Neovim.

Sorted comparison of: (a) `nvim_get_keymap` in every mode (lhs, desc, expr, silent, noremap,
nowait, has rhs/callback), (b) `nvim_get_commands({})`, (c) `nvim_get_autocmds({})`,
(d) `menu_info('PopUp')`, (e) 'grepprg'/'grepformat', (f) buffer/window options after the
default TermOpen autocmd fires on a scratch buffer. Zero differences allowed.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local modes = { "n", "x", "v", "s", "o", "i", "c", "t", "l" }
local keymaps = {}
for _, m in ipairs(modes) do
  local ms = {}
  for _, km in ipairs(api.nvim_get_keymap(m)) do
    ms[#ms + 1] = {
      lhs = km.lhs,
      desc = km.desc or "",
      expr = km.expr == 1,
      silent = km.silent == 1,
      noremap = km.noremap == 1,
      nowait = km.nowait == 1,
      has_rhs_or_cb = (km.rhs ~= nil and km.rhs ~= "") or (km.callback ~= nil),
    }
  end
  table.sort(ms, function(a, b) return a.lhs < b.lhs end)
  keymaps[m] = ms
end

local cmds = {}
for name, c in pairs(api.nvim_get_commands({})) do
  local comp = c.complete
  if type(comp) == "function" or (type(comp) == "string" and (comp:match("^function:") or comp == "customlist")) then
    comp = "<callback>"
  elseif comp == nil then
    comp = ""
  else
    comp = tostring(comp)
  end
  cmds[name] = {
    bang = c.bang == true,
    nargs = tostring(c.nargs or "0"),
    count = c.count ~= nil and c.count ~= false,
    complete = comp,
    desc = c.definition or "",
  }
end

local aus = {}
for _, a in ipairs(api.nvim_get_autocmds({})) do
  aus[#aus + 1] = {
    event = a.event or "",
    pattern = a.pattern or "",
    group = a.group_name or "",
    desc = a.desc or "",
  }
end
table.sort(aus, function(a, b)
  local ka = a.group .. "\0" .. a.event .. "\0" .. a.pattern .. "\0" .. a.desc
  local kb = b.group .. "\0" .. b.event .. "\0" .. b.pattern .. "\0" .. b.desc
  return ka < kb
end)

local menu_raw = vim.fn.menu_info("PopUp")
local menu_submenus = {}
if type(menu_raw) == "table" and type(menu_raw.submenus) == "table" then
  for _, name in ipairs(menu_raw.submenus) do
    menu_submenus[#menu_submenus + 1] = name
  end
  table.sort(menu_submenus)
end

local opts = {
  grepprg = vim.o.grepprg,
  grepformat = vim.o.grepformat,
}

-- (f) Fire TermOpen default autocmd on a scratch buffer with non-default options
-- and record the resulting buffer/window option state (catches no-op callbacks).
vim.cmd("enew")
local tbuf = api.nvim_get_current_buf()
vim.bo[tbuf].modifiable = true
vim.bo[tbuf].undolevels = 100
vim.bo[tbuf].textwidth = 80
vim.wo[0][0].wrap = true
vim.wo[0][0].list = true
vim.wo[0][0].number = true
vim.wo[0][0].relativenumber = true
vim.wo[0][0].signcolumn = "yes"
vim.wo[0][0].foldcolumn = "2"
api.nvim_exec_autocmds("TermOpen", { buffer = tbuf })

local termopen_opts = {
  modifiable = vim.bo[tbuf].modifiable,
  undolevels = vim.bo[tbuf].undolevels,
  scrollback = vim.bo[tbuf].scrollback,
  textwidth = vim.bo[tbuf].textwidth,
  wrap = vim.wo[0][0].wrap,
  list = vim.wo[0][0].list,
  number = vim.wo[0][0].number,
  relativenumber = vim.wo[0][0].relativenumber,
  signcolumn = vim.wo[0][0].signcolumn,
  foldcolumn = vim.wo[0][0].foldcolumn,
  winhighlight = vim.wo[0][0].winhighlight,
}

vim.fn.writefile({ vim.json.encode({
  keymaps = keymaps,
  commands = cmds,
  autocmds = aus,
  menu_submenus = menu_submenus,
  options = opts,
  termopen_options = termopen_opts,
}) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    km = sum(len(v) for v in got["keymaps"].values())
    return [] if km and got["autocmds"] and got["commands"] else [f"rvim defaults look empty: {got}"]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, pre_args=["--noplugin"], check=check))
