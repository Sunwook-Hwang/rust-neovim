#!/usr/bin/env python3
"""The jump list of a window acts as in nvim 0.12.6.

Covers long runs of jumps, CTRL-O and CTRL-I with every 'jumpoptions', splits and tab pages, moved
and deleted lines, deleted and wiped buffers, :clearjumps, :keepjumps and :jumps; and ShaDa jumps:
their place in a full list, files without a buffer, and the keys this version does not know.

A split of a window with such keys crashes nvim when the second window goes (both lists own the same
memory), so those steps are only checked against what must come out.

Usage: window_jump_list_parity.py RVIM
"""
import pathlib
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ORACLE = pinned_nvim()
COMMON = r"""
local fn, api, out = vim.fn, vim.api, {}
local home = fn.getcwd()
local function log(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), ' ') end
local function tail(name) return name and fn.fnamemodify(name, ':t') or '-' end
local function list(win)
  local jumps, texts = api.nvim_win_call(win or 0, fn.getjumplist), {}
  for _, j in ipairs(jumps[1]) do
    local file = j.bufnr > 0 and tail(fn.bufname(j.bufnr)) or j.bufnr
    texts[#texts + 1] = ('%s:%d:%d:%s'):format(file, j.lnum, j.col, tail(j.filename))
  end
  return jumps[2] .. ' ' .. table.concat(texts, ' ')
end
local function try(cmd)
  local ok, err = pcall(vim.cmd, cmd)
  if not ok then log('error', (tostring(err):gsub('.*Vim', 'Vim'):gsub('js:0x%x+', 'js:ADDRESS'))) end
end
local function key(keys) try('exe "normal! ' .. keys .. '"') end
local function finish() fn.writefile(out, vim.env.OUT) vim.cmd('qall!') end
"""
STEPS = r"""
vim.o.hidden = true
local seed = 7
local function pick(n) seed = (seed * 1103515245 + 12345) % 2147483648 return math.floor(seed / 65536) % n + 1 end
for _, name in ipairs({ 'a', 'b', 'c', 'd' }) do try('edit ' .. name .. '.txt') end
local options = { '', 'stack', 'view', 'clean', 'stack,clean', 'stack,view' }
local steps = {
  function() key(pick(38) .. 'G') end,
  function() key(pick(38) .. 'G' .. pick(8) .. '|') end,
  function() try('keepjumps normal! ' .. pick(38) .. 'G') end,
  function() key('\\<C-o>') end,
  function() key(pick(5) .. '\\<C-o>') end,
  function() key('1\\<Tab>') end,
  function() key(pick(5) .. '\\<Tab>') end,
  function() key("''") end,
  function() try('edit ' .. ({ 'a', 'b', 'c', 'd' })[pick(4)] .. '.txt') end,
  function() if #api.nvim_list_wins() < 5 then try(({ 'split', 'tab split', 'vsplit' })[pick(3)]) end end,
  function() if #api.nvim_list_wins() > 2 then try('close') end end,
  function() try('wincmd w') end,
  function() try('tabnext') end,
  function() try(pick(20) .. 'delete') end,
  function() fn.append(pick(20), { 'new', 'lines' }) end,
  function() try('undo') end,
}
for round, jo in ipairs(options) do
  vim.o.jumpoptions = jo
  for i = 1, 150 do
    steps[pick(#steps)]()
    log(round, i, fn.line('.'), fn.col('.'), fn.line('w0'), tail(fn.bufname()), list())
  end
  for _, win in ipairs(api.nvim_list_wins()) do log('window', list(win)) end
  log(fn.execute('jumps'))
  try(({ 'bdelete', 'bwipe!', 'clearjumps', 'bwipe! b.txt', 'bdelete', 'only' })[round])
  for _, win in ipairs(api.nvim_list_wins()) do log('after', list(win)) end
  try('edit b.txt')
end
try('tabonly | only | %bwipe! | clearjumps')
for _, name in ipairs({ 'a', 'c', 'd' }) do
  try('edit! ' .. name .. '.txt')
  for line = 1, 39 do api.nvim_win_set_cursor(0, { line, 2 }) key("m'") end
end
log('full', list())
for _, jo in ipairs({ 'clean', '' }) do
  vim.o.jumpoptions = jo
  key('50\\<C-o>') key('30G') log('middle', list())
end
try('edit! a.txt')
try('filter /a line 1/ jumps')
-- Autocommands that change the list while it is read.
api.nvim_create_autocmd('BufReadPost', { callback = function() vim.cmd('clearjumps') end })
key('1G') key('20G')
try('bwipe! a.txt')
log('wiped', tail(fn.bufname()), list())
log(fn.execute('jumps'))
finish()
"""
SHADA = r"""
vim.o.jumpoptions = ''
try('edit a.txt')
try('rshada many.shada')
log('read', list())
log(fn.execute('jumps'))
key('3\\<C-o>') log(fn.line('.'), tail(fn.bufname()), list())
key('30\\<C-o>') log(fn.line('.'), tail(fn.bufname()), list())
try('rshada again.shada') log('again', list())
-- nvim moves the index on also when it was on the jump right before a new one in a full list.
for count = 1, 98 do
  try('clearjumps | rshada many.shada')
  key(count .. '\\<C-o>')
  try('rshada again.shada') log('after', count, list())
end
try('edit c.txt') try('edit d.txt') log('loaded', list())
try('bwipe! c.txt') log('gone', list())
try('wshada! out.shada')
try('clearjumps | keepjumps wshada! none.shada')
finish()
"""
SPLITS = r"""
try('edit a.txt')
for _, steps in ipairs({
  { 'split', 'close', 'split', 'only' },
  { 'tab split', 'tabclose' },
  { 'split', 'bwipe! b.txt', 'only' },
  { 'split', 'clearjumps', 'wincmd p', 'clearjumps', 'only' },
  { 'vsplit', 'wincmd p', 'close' },
}) do
  try('clearjumps | rshada! keys.shada')
  for _, step in ipairs(steps) do
    try(step)
    collectgarbage()
    for i = 1, 60 do fn.setline(1, ('x'):rep(i)) end
    log(step, list())
  end
end
try('clearjumps | rshada! keys.shada | split | wincmd p | close | wshada! out.shada')
finish()
"""


def uint(number: int) -> bytes:
    return bytes([number]) if number < 128 else b"\xcf" + struct.pack(">Q", number)


def data(value: bytes) -> bytes:
    return b"\xc4" + bytes([len(value)]) + value


def jump(path: pathlib.Path, line: int, time: int, keys: bytes = b"") -> bytes:
    body = bytes([0x83 + bool(keys)]) + b"\xa1f" + data(str(path).encode()) + b"\xa1l" + uint(line)
    body += b"\xa1c" + uint(line % 7) + keys
    return uint(8) + uint(1_700_000_000 + time) + uint(len(body)) + body


def fixture(home: pathlib.Path) -> None:
    for name in "abcd":
        home.joinpath(f"{name}.txt").write_text("".join(f"{name} line {i}\n" for i in range(1, 40)))
    file = lambda i: home / f"{'abcx'[i % 4]}.txt"
    many = [jump(file(i), i % 39 + 1, i * 10) for i in range(130)]
    home.joinpath("many.shada").write_bytes(b"".join(many))
    again = [jump(file(i), i % 11 + 1, i * 45 + 3) for i in range(0, 40, 3)] + many[40:44]
    home.joinpath("again.shada").write_bytes(b"".join(again))
    keys = [jump(file(i), i + 2, i, b"\xa2zz" + data(bytes([i]) * 60)) for i in range(20)]
    home.joinpath("keys.shada").write_bytes(b"".join(keys))


def written_jumps(path: pathlib.Path) -> list[bytes]:
    """The jumps of a ShaDa file, without their times: the last one is the cursor when it was written."""
    raw, at, found = path.read_bytes(), 0, []
    while at < len(raw):
        head = []
        for _ in range(3):
            size = {0xCC: 1, 0xCD: 2, 0xCE: 4, 0xCF: 8}.get(raw[at], 0)
            head.append(int.from_bytes(raw[at + 1 : at + 1 + size], "big") if size else raw[at])
            at += 1 + size
        if head[0] == 8:
            found.append(raw[at : at + head[2]].replace(str(path.parent).encode(), b"~"))
        at += head[2]
    return found


def run(binary: str, steps: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = pathlib.Path(directory).resolve()
        fixture(home)
        script, out = home / "t.lua", home / "out"
        script.write_text(COMMON + steps)
        try:
            result = subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, str(home), OUT=str(out)),
                stdin=subprocess.DEVNULL,
                cwd=home,
                capture_output=True,
                timeout=120,
            )
        except subprocess.TimeoutExpired as error:
            sys.exit(f"FAIL: {binary} did not end: {error.stderr}")
        if result.returncode or not out.exists():
            sys.exit(f"FAIL: {binary} ended with {result.returncode} {result.stderr[-300:]}")
        lines = out.read_text(errors="replace").replace(str(home), "~").splitlines()
        shada = home / "out.shada"
        return lines + [f"written {jump!r}" for jump in (written_jumps(shada) if shada.exists() else [])]


binary = str(pathlib.Path(sys.argv[1]).resolve())
total = 0
for steps in (STEPS, SHADA):
    ours, oracle = run(binary, steps), run(str(ORACLE), steps)
    if "-v" in sys.argv:
        print("\n".join(oracle))
    wrong = [(a, b) for a, b in zip(ours, oracle) if a != b]
    for a, b in wrong[:6]:
        print(f"rvim: {a[:600]}\nnvim: {b[:600]}")
    if wrong or len(ours) != len(oracle):
        sys.exit(f"FAIL: {len(wrong)} lines differ, {len(ours)} lines against {len(oracle)}")
    if max(line.count(".txt:") for line in ours) < 95:
        sys.exit("FAIL: no full list was seen")
    total += len(ours)

ours = run(binary, SPLITS)
if any(line.startswith("error") for line in ours):
    sys.exit(f"FAIL: {ours}")
kept = [i for i in range(20) if any(b"zz" + data(bytes([i]) * 60) in eval(line[8:]) for line in ours if line[:8] == "written ")]
if len(kept) != 20:
    sys.exit(f"FAIL: a split window wrote the unknown keys of {len(kept)} jumps, not 20")
print(f"PASS: {total + len(ours)} lines")
