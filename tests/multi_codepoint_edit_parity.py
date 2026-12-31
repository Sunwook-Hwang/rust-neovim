#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for Normal mode edits of characters made of several code points.

A screen character can hold a base letter with combining marks, conjoining Hangul, a flag, an emoji
with a skin tone or a ZWJ sequence. Case operators change the base letter and keep the marks; every
other operator, blockwise ones included, takes or leaves the character as a whole. Each edit runs on
each text; the lines, cursor, change marks, register, undo and redo must equal nvim's.

usage: multi_codepoint_edit_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

PROBE = r"""
local api, fn = vim.api, vim.fn
vim.o.columns, vim.o.lines, vim.o.shiftwidth = 80, 20, 2
vim.o.report = 9999
local function keys(s) return api.nvim_replace_termcodes(s, true, true, true) end

local clusters = {
  acute = 'e\u{301}', dot = 'é\u{323}', viet = 'E\u{302}\u{323}', greek = 'ά\u{313}',
  cyrillic = 'а\u{301}', kelvin = '\u{212a}\u{323}', dotless = 'ı\u{323}', dotted = 'İ\u{323}',
  sharp = 'ß\u{323}', longer = 'ⱥ\u{323}', shorter = 'Ⱥ\u{323}', title = 'ǆ\u{30c}',
  thumb = '👍🏽', flag = '🇰🇷', family = '👨‍👩‍👧', hangul = '\u{1112}\u{1161}\u{11ab}',
  heart = '❤\u{fe0f}', han = '漢', kana = 'か\u{3099}', plain = 'é', tab = '\t',
  bad = '\233\204\163',
}
local groups = {
  case = {
    '~', '3~', '~~~~', 'g~~', 'gUU', 'guu', 'g??', 'g~l', 'gU2l', 'gul', 'gUiw', 'g?w', 'g~$', 'gU$',
    'l~', 'l2~', 'lg~l', 'vU', 'vu', 'v~', 'vg?', 'vllU', 'vll~', 'vllu', 'VU', 'Vu', 'V~', 'vjU',
    'gUj', 'g~j', '<C-V>jU', '<C-V>j~', '<C-V>ju', '<C-V>jg?', '<C-V>jl~', 'l<C-V>jU', 'l<C-V>jl~',
    'l<C-V>j$~', '~u', '~.', 'gUl.', 'g~~u', '2l~.', '<C-V>jll~j.',
  },
  tildeop = { '~l', '~w', '~~', '2~l', 'l~l', '~j', '~l.' },
}
local block = {}
for _, at in ipairs({ '', 'l', '2l', '3l' }) do
  for _, op in ipairs({ 'd', 'cZ<Esc>', 'IZ<Esc>', 'AZ<Esc>', 'rz', 'r漢', '>', '<lt>', 'y', 'x', 'sZ<Esc>',
                        'J', 'Yp', 'D', 'C!<Esc>', 'p', 'P', 'o', 'y.', 'yP', 'yp', 'y$p' }) do
    block[#block + 1] = at .. '<C-V>j' .. op
    block[#block + 1] = at .. '<C-V>jl' .. op
  end
  for _, op in ipairs({ 'p', 'P', 'gp', 'gP', '2p', '3P', 'pu', 'p.', ']p' }) do
    block[#block + 1] = at .. '"a' .. op
    block[#block + 1] = at .. '"b' .. op
  end
end
groups.block = block
groups.char = {
  'x', 'X', 'lx', 'lX', '2x', 'dl', 'dh', 'ldh', 'cl!<Esc>', 's!<Esc>', 'r!', '2r!', 'lr漢', 'R!!<Esc>',
  'lR漢<BS>x<Esc>', 'R!!<BS><BS><BS><Esc>', 'a!<Esc>', 'i!<Esc>', 'la!<Esc>', 'yl$p', 'ylP', 'vy$p',
  'vlc!<Esc>', 'vlr!', 'dw', 'dfb', 'A<BS><BS><BS><Esc>', 'lxp', 'xp', 'J', 'gJ', 'D', 'lD', '$x', '$~',
  'a<C-V>u0323<Esc>', 'li<C-W><Esc>', 'li<C-U><Esc>', 'li<Del><Esc>', '>>', 'gRzz<Esc>', 'lgr!', 'lgR漢<Esc>',
}

local function state(first)
  local mark = function(name) return table.concat(api.nvim_buf_get_mark(0, name), ',') end
  return { api.nvim_buf_get_lines(0, 0, -1, false), fn.getpos('.'), fn.virtcol('.'), mark('['),
           mark(']'), first and '' or fn.getreg('"'), first and '' or fn.getregtype('"') }
end
local function hex(value)
  if type(value) ~= 'table' then
    return (tostring(value):gsub('[\128-\255]', function(c) return ('<%x>'):format(c:byte()) end))
  end
  return vim.tbl_map(hex, value)
end

local out = {}
local names = vim.tbl_keys(clusters)
table.sort(names)
for group, edits in pairs(groups) do
  out[group] = {}
  vim.o.tildeop = group == 'tildeop'
  for _, delcombine in ipairs(group == 'char' and { false, true } or { false }) do
    vim.o.delcombine = delcombine
    for _, name in ipairs(names) do
      local cluster = clusters[name]
      for _, virtual in ipairs(group == 'block' and { '', 'block', 'all' } or { '' }) do
        vim.o.virtualedit = virtual
        for _, edit in ipairs(edits) do
          vim.cmd('enew!')
          fn.setreg('a', 'XY\nZ', 'b')
          fn.setreg('b', '漢\n👍🏽q', 'b')
          fn.setreg('"', 'one\ntwo', 'b')
          api.nvim_buf_set_lines(0, 0, -1, false,
            { cluster .. 'aB' .. cluster .. 'c', 'xY' .. cluster .. cluster .. 'b', 'pqrstuvw' })
          vim.o.undolevels = vim.o.undolevels
          local ok, err = pcall(vim.cmd, 'normal! ' .. keys(edit))
          local seen = { ok and '' or err, state() }
          vim.cmd('silent! undo')
          seen[3] = state(true)
          vim.cmd('silent! redo')
          seen[4] = state(true)
          local id = ('%s on %s ve=%s dc=%s'):format(edit, name, virtual, tostring(delcombine))
          out[group][id] = vim.json.encode(hex(seen))
          vim.cmd('bwipe!')
        end
      end
    end
  end
end
vim.fn.writefile({ vim.json.encode(out) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="multi-codepoint-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=300,
        )
        out = Path(home) / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    want, got = run(oracle_path()), run(binary)
    upper = json.loads(want["case"]["gUU on dot ve= dc=false"])[1][0][0]
    assert upper == "<c3><89><cc><a3>AB<c3><89><cc><a3>C", upper
    failed = total = 0
    for group, edits in want.items():
        wrong = [name for name in edits if got[group][name] != edits[name]]
        total += len(edits)
        failed += len(wrong)
        for name in wrong[:3]:
            print(f"{name}:\n  nvim {edits[name]}\n  rvim {got[group][name]}")
        if wrong:
            print(f"{group}: {len(wrong)} of {len(edits)} differ: {'; '.join(wrong[:40])}")
    if failed:
        raise SystemExit(f"FAIL: {failed} of {total} edits differ")
    print(f"PASS: {total} edits keep characters of several code points as nvim does")


if __name__ == "__main__":
    main()
