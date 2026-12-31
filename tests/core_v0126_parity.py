#!/usr/bin/env python3
"""The Neovim v0.12.5..v0.12.6 C-core fixes hold in rvim.

Expected values are Neovim v0.12.6's output; v0.12.5 differs on every case marked
"(differs on 0.12.5)". The two memory-safety fixes have no visible difference
without a sanitizer, so their cases only require the editor to stay up. The
audit table is docs/notes/core-v0126-audit.md.

Usage: core_v0126_parity.py BINARY
"""
from __future__ import annotations

import json
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from runtime_v0126_parity import run_case  # noqa: E402

PROBE = r"""
local r = {}
local function try(name, f)
  local ok, v = pcall(f)
  r[name] = ok and v or ('ERR ' .. tostring(v))
end
try('linebreak_tabstop', function()
  vim.cmd('vnew | vertical resize 20 | setl ts=45 linebreak wrap nolist nonumber')
  vim.fn.setline(1, 'foo\tbar')
  vim.cmd('normal! $')
  local v = { vim.fn.winline(), vim.fn.wincol() }
  vim.cmd('bwipe!')
  return v
end)
try('mpack_int', function()
  local out = {}
  for _, n in ipairs({ -2 ^ 33, -2 ^ 31 - 1, 2 ^ 40, -2 ^ 63, 2 ^ 64 }) do
    local enc = vim.mpack.encode(n)
    out[#out + 1] = { (enc:gsub('.', function(c) return ('%02x'):format(c:byte()) end)), vim.mpack.decode(enc) == n }
  end
  return out
end)
try('setf_after_empty_filetype', function()
  local file = vim.fn.tempname() .. '.md'
  vim.fn.writefile({ '# hi' }, file)
  vim.cmd('filetype on')
  vim.cmd('autocmd FileType * :')
  vim.cmd('autocmd BufReadPre * ++once doautoall FileType')
  vim.cmd(('autocmd User X ++nested edit %s'):format(vim.fn.fnameescape(file)))
  vim.cmd('doautocmd User X')
  local ft = vim.bo.filetype
  vim.cmd('bwipe!')
  return ft
end)
try('menu_get', function()
  vim.cmd('noremenu Probe.N :echo<CR>')
  vim.cmd('menu <script> Probe.S :echo<CR>')
  vim.cmd('menu Probe.M :echo<CR>')
  local out = {}
  for _, item in ipairs(vim.fn.menu_get('Probe', 'n')[1].submenus) do
    out[#out + 1] = { item.name, item.mappings.n.noremap, item.mappings.n.sid }
  end
  vim.cmd('aunmenu Probe')
  return out
end)
try('shada_truncated_string', function()
  local file = vim.fn.tempname()
  local f = assert(io.open(file, 'wb'))
  f:write('\004\000\007\146\000\165AAAA')
  f:close()
  local ok, err = pcall(vim.cmd, 'rshada! ' .. vim.fn.fnameescape(file))
  return ok and 'no error' or (tostring(err):match('E575:.*') or tostring(err))
end)
try('statuscolumn_many_items', function()
  vim.cmd('set nonumber signcolumn=yes')
  local a = vim.api.nvim_eval_statusline(('%='):rep(99) .. '%s', { use_statuscol_lnum = 1 })
  vim.cmd('set number numberwidth=4')
  local b = vim.api.nvim_eval_statusline(('%='):rep(149) .. '%l ', { use_statuscol_lnum = 1 })
  vim.cmd('set nonumber signcolumn=auto')
  return { a.str, b.str }
end)
try('terminal_wide_char_1col', function()
  vim.cmd('botright vnew | vertical resize 1')
  vim.api.nvim_chan_send(vim.api.nvim_open_term(0, {}), 'キ')
  vim.wait(50)
  vim.cmd('bwipe!')
  return 'alive'
end)
vim.g.core_probe = vim.json.encode(r)
"""

EXPECTED = {
    # 8fc148f vim-patch 9.2.1162 (differs on 0.12.5: [3, 3])
    "linebreak_tabstop": [3, 8],
    # efa6905 (differs on 0.12.5: 2^64 packed as uint64 ff..ff)
    "mpack_int": [["d3fffffffe00000000", True], ["d3ffffffff7fffffff", True],
                  ["cf0000010000000000", True], ["d38000000000000000", True], ["ca5f800000", True]],
    # dd29220 #41711 (differs on 0.12.5: '')
    "setf_after_empty_filetype": "markdown",
    # 17b908f (differs on 0.12.5: N and S both [1, 1])
    "menu_get": [["N", 1, 0], ["S", 0, 1], ["M", 0, 0]],
    # a5fab3a (differs on 0.12.5: reads past the string, "contains string with zero byte inside")
    "shada_truncated_string": "E575: Error while reading ShaDa file: history entry at position 0 "
                              "has wrong history string type",
    # 04197de: heap overflow fix, no visible difference
    "statuscolumn_many_items": ["  ", "    1 "],
    # 0f5a58e vim-patch 8.2.1353: crash fix, no visible difference
    "terminal_wide_char_1col": "alive",
}

# 5eb59f0 (differs on 0.12.5: <S-Del> sent nothing): modified keys reach a terminal.
TERMINAL_KEYS = (
    ["<Cmd>lua vim.g.term_in = ''; vim.api.nvim_open_term(0, {on_input = function(_, _, _, d)"
     " vim.g.term_in = vim.g.term_in .. d end})<CR>", "i", "<S-Del><S-Home><C-Left>", "<C-\\><C-n>"],
    "g:term_in",
    "\x1b[3;2~\x1b[1;2H\x1b[1;5D",
)


def main() -> int:
    binary = str(Path(sys.argv[1]).resolve())
    failures = []
    with tempfile.TemporaryDirectory(prefix="rvi-core-v0126-") as tmp:
        probe = Path(tmp) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        raw = run_case(binary, [f"<Cmd>luafile {probe}<CR>"], "get(g:, 'core_probe', '')", bool)
    got = json.loads(raw or "{}")
    for name, expected in EXPECTED.items():
        if got.get(name) != expected:
            failures.append(f"{name}: expected {expected!r} got {got.get(name)!r}")
    keys, probe_expr, expected = TERMINAL_KEYS
    term = run_case(binary, keys, probe_expr, lambda value: value == expected)
    if term != expected:
        failures.append(f"terminal_modified_keys: expected {expected!r} got {term!r}")
    if failures:
        print("core_v0126_parity: FAIL\n  " + "\n  ".join(failures))
        return 1
    print(f"core_v0126_parity: {len(EXPECTED) + 1} v0.12.6 C-core cases match")
    return 0


if __name__ == "__main__":
    sys.exit(main())
