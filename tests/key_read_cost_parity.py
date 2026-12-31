#!/usr/bin/env python3
"""A key is read as in nvim 0.12.6, and for less work.

The reader looks at the waiting keys once for each key. It took a copy of their first 64 bytes and flags for that, 90 to 250
instructions more for each key of a mapping, a macro, feedkeys(), :normal and getchar().

First the text and the calls that keys lead to must be nvim's: mappings of every kind, 'langmap', <C-x> mode, modifiers, recording
and a full typeahead. Then each way to read keys has a ceiling on its work, 2 to 3 % over what it is.
usage: key_read_cost_parity.py [binary]; the work part needs an optimized binary.
"""

from __future__ import annotations

import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
ANSWERS = r"""
local api, fn, out = vim.api, vim.fn, {}
vim.o.timeout, vim.o.shortmess = false, vim.o.shortmess .. 'I'
local function hit(name) return ('<Cmd>call add(g:hits, "%s")<CR>'):format(name) end
local function say(name, keys, flags)
  vim.g.hits = {}
  vim.cmd('silent! %delete _ | call setline(1, ["one two three", "0 1 2 3 four", "x"]) | normal! gg0')
  fn.setreg('q', '')
  local ok, why = pcall(api.nvim_feedkeys, vim.keycode(keys), flags or 'xt', false)
  out[#out + 1] = { name, keys, flags or 'xt', ok or why, vim.g.hits, fn.getline(1, '$'), fn.getcurpos(), fn.getreg('q'), fn.mode(1), (vim.v.errmsg:gsub('0x%x+', '')) }
  vim.v.errmsg = ''
end
local map = vim.keymap.set
for lhs, name in pairs {
  a = 'a', ab = 'ab', abc = 'abc', ['<C-x>y'] = 'cxy', ['<M-a>'] = 'ma', ['<F5>'] = 'f5', ['<C-S-F5>'] = 'csf5', ['ö'] = 'oe', ['öx'] = 'oex', ['日本'] = 'ja',
  ['<C-Space>'] = 'cspace', ['0x'] = 'zerox', ['<Space>' .. ('k'):rep(45)] = 'long', ['Û'] = 'meta',
} do map('n', lhs, hit(name)) end
map('n', 'w', hit 'nowait', { nowait = true, buffer = true })
map('n', 'wo', hit 'global wo')
map('n', '<Plug>(p)', hit 'plug')
map('n', 'Q', '<Plug>(p)', { remap = true })
map('n', 'R', 'ab', { remap = true })
map('n', 'S', 'S', { remap = true })
map('n', 'T', 'Tb', { remap = true })
map('n', 'U', 'V', { remap = true })
map('n', 'V', 'U', { remap = true })
map('n', 'E', function() vim.keymap.del('n', 'E') return 'ix<Esc>' end, { expr = true })
map('n', 'F', function() return '' end, { expr = true })
map('n', 'H', function() error('no') end, { expr = true })
map('i', 'jk', '<Esc>')
map('i', '<C-n>', hit 'cn')
map('i', '<C-l>', hit 'cl')
map('l', 'z', 'LL')
map({ 'c' }, 'cc', 'let g:hits += ["cmd"]')
map('v', 'x', hit 'visual')
map('s', 'y', hit 'select')
map('o', 'p', 'iw')
vim.cmd('iabbrev teh the')
local keys = {
  'a', 'ab', 'abc', 'abx', 'abcabc', 'aabab', '<C-x>y', '<C-x>x', '<M-a>', '<F5>', '<C-S-F5>', '<S-F5>', 'ö', 'öx', 'öy', '日本', '日x', '<C-Space>', '0x', '10x', '3l0x',
  '<Space>' .. ('k'):rep(45), '<Space>' .. ('k'):rep(44), 'Û', 'w', 'wo', 'Q', 'R', 'E', 'F', 'ijk', 'ijxjk', 'iteh jk', '<C-l>x', '<C-S-x>', 'i<C-S-n><Esc>',
  'i<C-x><C-n>jk', 'i<C-x><C-l>jk', 'io<C-n><C-n>jk', 'i<C-x><C-u>jk', ':cc<CR>', 'vx', 'gh', 'ghy', 'dp', 'cpnew<Esc>', 'iz<Esc>', 'fzfw', 'qqabq', 'qqihi jk0abcq', 'qqxq@q',
  'qqilong text to repeat<Esc>q2@q', 'r<F5>', 'r<C-v>065', '"qyw"qp', ('l'):rep(200), ('ab'):rep(60), 'ix<C-o>abjk', '<Esc>', 'i<C-v><F5>jk', 'i<C-k>a:jk',
  -- These end in an error, which the next change of mode shows for a second.
  'S', 'T', 'U', 'H',
}
for _, options in ipairs { {}, { langmap = 'xw,wx,qa,äb' }, { langmap = 'xw,wx,qa,äb', langremap = true }, { iminsert = 1, imsearch = 1 }, { paste = true }, { maxmapdepth = 5 } } do
  local old = {}
  for name, value in pairs(options) do old[name] = vim.o[name] vim.o[name] = value end
  for _, one in ipairs(keys) do
    say(vim.inspect(options), one)
    say(vim.inspect(options), one, 'xm')
    say(vim.inspect(options), one, 'xn')
  end
  for name, value in pairs(old) do vim.o[name] = value end
end
-- Keys that a script reads, and keys that wait behind them.
for _, read in ipairs { 'getchar(0)', 'getchar()', 'getcharstr()', 'getchar(1)', 'getcharstr(1, {"simplify": v:false})', 'getchar(0, {"number": v:true})' } do
  for _, one in ipairs { 'a', 'ab', '<C-x>y', '<F5>', 'ö', '<M-a>', '<C-S-x>', '<C-Space>', '日本' } do
    vim.g.read = {}
    vim.cmd('nnoremap <expr> Z [execute("call add(g:read, ' .. read:gsub('"', '\\"') .. ')"), ""][1]')
    say(read, 'Z' .. one .. 'l')
    out[#out + 1] = vim.g.read
  end
end
return out
"""
LINES = "local t = {} for i = 1, 400 do t[i] = ('line ' .. i .. ' the quick brown fox jumps over the lazy dog '):rep(3):sub(1, 110) end vim.api.nvim_buf_set_lines(0, 0, -1, true, t) "
FEED = "vim.api.nvim_feedkeys(K, '%s', false)"
# name: (setup, call, how often, the most work for one call in thousands of instructions). Lower the number with a faster reader.
# It is not a part of nvim's work: nvim asks the system for input after each key, and that count varies.
# Before each typed key the event loop is asked for its timers. The kernel is asked (fstat of the kqueue, 1.8k with the system
# call) only when a script or a system call of the editor could have made an event, and once in a millisecond. A "getchar(0)" from
# Lua always asks, as the script can do anything between two calls: 1.98k -> 3.91k since #653 (nvim 26k). The most is the median of
# five runs and 3 %. The first two were 4.01k and 7.81k until the main loop got an owner that counts who stands on it: 4.10k and 7.86k.
# getchar(0) is 4.48k to 4.50k since values own what they have: about 500 instructions for each call of a builtin from Lua are the
# owned arguments and the owned answer. That is 0.16 of nvim (28.6k).
KEYS = {
    "getchar(0)": ("", "vim.fn.getchar(0)", 20000, 4.7),
    "feedkeys, 1 key": (LINES + "K = 'l'", FEED % "xt", 10000, 8.05),
    "feedkeys, 1000 keys": (LINES + "K = ('lh'):rep(500)", FEED % "xt", 20, 5000),
    "mapping of a mapping": (LINES + "vim.cmd('nmap Za Zb|nmap Zb Zc|nnoremap Zc lh') K = ('Za'):rep(100)", FEED % "xm", 100, 1161),
    "mapping to 10 keys, 200 mappings": (
        LINES + "for i = 1, 200 do vim.keymap.set('n', 'g' .. string.char(97 + i % 26) .. i, 'l') end vim.keymap.set('n', 'Z', 'lhlhlhlhlh') K = ('Z'):rep(100)",
        FEED % "xm", 100, 4380,
    ),
    "<Cmd> mapping": ("vim.keymap.set('n', 'Z', '<Cmd>let g:x=1<CR>') K = ('Z'):rep(100)", FEED % "xm", 100, 1800),
    "macro": (LINES + "vim.fn.setreg('q', ('lh'):rep(50))", "vim.cmd('normal! 10@q')", 20, 4506),
    ":normal": (LINES + "K = 'normal! ' .. ('lh'):rep(50)", "vim.cmd(K)", 100, 467),
    "typed text": ("K = 'i' .. ('some text '):rep(50) .. '\\27'", FEED % "xt", 40, 4301),
}


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    failed = False
    with tempfile.TemporaryDirectory(prefix="key-read-") as home:

        def run(which: Path, setup: str, step: str, ui: int = 0) -> tuple[int, object]:
            return _work_meter.lua_work(which, editor_env(which, home), setup, step, ui)

        oracle = oracle_path()
        want, got = run(oracle, "", ANSWERS)[1], run(binary, "", ANSWERS)[1]
        different = [pair for pair in zip(want, got, strict=True) if pair[0] != pair[1]]
        for pair in different[:8]:
            print("nvim: {}\nrvim: {}".format(*pair))
        failed |= bool(different)
        if not _work_meter.available():
            print("SKIP the work part: no per-process instruction count here")
            return failed
        for name, (setup, call, count, most) in KEYS.items():
            # Once before the count starts, so that what is only done once is not in it.
            step = f"for i = 1, {count} do {call} end return true"
            theirs, ours = (min(run(b, f"{setup} do {call} end", step, 120)[0] for _ in range(3)) for b in (oracle, binary))
            bad = ours > count * most * 1e3
            failed |= bad
            print(f"{'FAIL' if bad else 'ok'} {name}: {ours / count / 1e3:.2f}k instructions, nvim {theirs / count / 1e3:.2f}k = {ours / theirs:.3f}x (most {most}k)")
    print(f"key_read_cost_parity: {len(want)} answers compared, {len(different)} differ")
    return failed


if __name__ == "__main__":
    sys.exit(main())
