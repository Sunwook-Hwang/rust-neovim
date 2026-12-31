#!/usr/bin/env python3
"""Deferred work runs between the keys of a burst exactly where nvim 0.12.6 runs it.

nvim runs its event loop once before each key it reads, also when the keys came all at once. Work that a key puts off
is then seen by the next key: vim.schedule(), vim.defer_fn(f, 0), libuv timers, idle and check handles, an async
handle, a pipe, an RPC notification, thread pool work, jobs and vim.system(), a closing handle and a <C-c> given with
nvim_input(). Each case sends generated keys as one write() to the terminal, with nvim_input(), nvim_feedkeys(),
feedkeys(), :normal, a mapping or a register, in Normal, Insert and Command-line mode. The keys are mappings that put work
off, or plain text for which an autocommand, a callback or an abbreviation does it. Recorded are the order of the keys and callbacks, what each saw, and the text. nvim runs twice; only cases where it agrees with itself count,
and a case that differs is run again on both, up to twice.

Usage: [KEY_BURSTS=n] key_burst_event_order_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import pty
import random
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
WAYS = ["terminal", "terminal", "terminal", "input", "feed_t", "feed_xt", "feed_m", "feedkeys", "normal", "mapping", "macro"]
# Uppercase keys put work off (see `work` below), lowercase ones are typed text.
KINDS = "SDTCAPRWJVXIKZQL"
# What puts work off when the lowercase letter of a kind is typed as text.
PLACES = {"i": ["charpre", "on_lines", "on_bytes", "on_key", "vimscript", "abbreviation"],
          "c": ["cmdchanged", "on_key", "vimscript", "abbreviation"]}
# The cases of finding #653.
FOUND = [("terminal", "i", "TTTTTT"), ("terminal", "i", "DxS"), ("terminal", "i", "Xabcdef"), ("terminal", "n", "DS"),
        
         ("terminal", "i", "CabcdefghijK"), ("input", "i", "DxS"), ("terminal", "c", "TxTxDxS")]

PROBE = r"""
local uv, api = vim.uv, vim.api
local out = assert(io.open(vim.env.PARITY_OUT, 'a'))
vim.o.shortmess, vim.o.timeout, vim.o.ttimeout, vim.o.swapfile = vim.o.shortmess .. 'I', false, false, false
local log, handles, epoch = {}, {}, 0
local function note(text)
  if #log < 4000 then log[#log + 1] = text end
end
local function keep(handle)
  handles[#handles + 1] = handle
  return handle
end
-- A callback of the case that runs now, not of one before it.
local function callback(name, f)
  local mine = epoch
  return function(...)
    if mine ~= epoch then return end
    note(name .. (vim.in_fast_event() and '' or '[' .. vim.fn.getline('.') .. vim.fn.getcmdline() .. ']') .. api.nvim_get_mode().mode)
    if f then f(...) end
  end
end
_G.Notified = function(id) callback('rpc' .. id)() end
local own = vim.fn.sockconnect('pipe', vim.v.servername, { rpc = true })
local pair = uv.socketpair(nil, nil, { nonblock = true }, { nonblock = true })
local reader, writer = uv.new_pipe(false), uv.new_pipe(false)
reader:open(pair[1])
writer:open(pair[2])
local read = function() end
reader:read_start(function(_, data) read(data) end)
local function ticks(name, handle)
  local n = 0
  handle:start(callback(name, function()
    n = n + 1
    if n == 4 then handle:stop() end
  end))
end
local work = {
  S = function(n) vim.schedule(callback('schedule' .. n)) end,
  D = function(n) vim.defer_fn(callback('defer' .. n), 0) end,
  T = function(n) keep(uv.new_timer()):start(0, 0, callback('timer' .. n)) end,
  C = function(n)
    local timer, count = keep(uv.new_timer()), 0
    local function again()
      count = count + 1
      if count < 6 then timer:start(0, 0, callback('chain' .. n, again)) end
    end
    timer:start(0, 0, callback('chain' .. n, again))
  end,
  A = function(n) keep(uv.new_async(callback('async' .. n))):send() end,
  P = function(n)
    read = callback('pipe' .. n)
    writer:write('x')
  end,
  R = function(n) vim.rpcnotify(own, 'nvim_exec_lua', 'Notified(...)', { n }) end,
  W = function(n)
    uv.fs_stat('/', callback('work' .. n))
    uv.sleep(15)
  end,
  J = function(n)
    vim.fn.jobstart({ '/usr/bin/true' }, { on_exit = callback('job' .. n) })
    uv.sleep(40)
  end,
  V = function(n)
    vim.system({ '/usr/bin/true' }, {}, callback('system' .. n))
    uv.sleep(40)
  end,
  X = function(n) keep(uv.new_timer()):start(0, 0, callback('interrupt' .. n, function() api.nvim_input('<C-c>') end)) end,
  I = function(n) ticks('idle' .. n, keep(uv.new_idle())) end,
  K = function(n) ticks('check' .. n, keep(uv.new_check())) end,
  Z = function(n) uv.new_timer():close(callback('closed' .. n)) end,
  Q = function(n) keep(uv.new_timer()):start(0, 0, callback('typing' .. n, function() api.nvim_input('y') end)) end,
  L = function(n)
    keep(uv.new_timer()):start(2, 0, callback('late' .. n))
    uv.sleep(4)
  end,
}
local count = 0
for key, start in pairs(work) do
  vim.keymap.set({ 'n', 'i', 'c' }, key, function()
    count = count + 1
    note(key .. count .. vim.fn.getline('.') .. vim.fn.getcmdline())
    start(count)
  end)
end
-- Only the place of the case is set up, and it calls no Vimscript function: any other script that runs for the key could be
-- what makes the editor look for the event.
local function typed(key)
  local start = key == key:lower() and work[key:upper()]
  if not start then return end
  count = count + 1
  note(key .. count)
  start(count)
end
_G.Typed = typed
_G.Expanded = function(key)
  typed(key)
  return key
end
local group = api.nvim_create_augroup('places', {})
local on_key = api.nvim_create_namespace('places')
local places = {
  mapping = function() end,
  charpre = function()
    api.nvim_create_autocmd('InsertCharPre', { group = group, callback = function() typed(vim.v.char) end })
  end,
  cmdchanged = function(keys)
    local at = 0
    api.nvim_create_autocmd('CmdlineChanged', { group = group, callback = function()
      at = at + 1
      typed(keys:sub(at, at))
    end })
  end,
  vimscript = function()
    vim.cmd([[autocmd places InsertCharPre * call v:lua.Typed(v:char)
      autocmd places CmdlineChanged * call v:lua.Typed(getcmdline()[-1:])]])
  end,
  on_lines = function()
    local mine = epoch
    api.nvim_buf_attach(0, false, { on_lines = function()
      if mine ~= epoch then return true end
      typed(api.nvim_get_current_line():sub(-1))
    end })
  end,
  on_bytes = function()
    local mine = epoch
    api.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, _, _, _, _, _, _, _, _, new)
      if mine ~= epoch then return true end
      if new == 1 then typed(api.nvim_get_current_line():sub(-1)) end
    end })
  end,
  on_key = function() vim.on_key(typed, on_key) end,
  abbreviation = function()
    for key in pairs(work) do
      vim.cmd(('noreabbrev <expr> %s v:lua.Expanded("%s")'):format(key:lower(), key:lower()))
    end
  end,
}
local function set_place(place, keys)
  api.nvim_clear_autocmds({ group = group })
  vim.on_key(nil, on_key)
  vim.cmd('abclear')
  places[place](keys)
end
vim.keymap.set('n', 'x', function() note('x') end)
vim.keymap.set('n', 'y', function() note('y') end)
-- With mapped keys waiting, the loop runs only at every 1000th key or line of anything. Start each case right after one.
local due, armed = false, false
vim.keymap.set('n', '<F6>', function()
  if armed then return end
  armed = true
  uv.new_timer():start(0, 0, function() due = true end)
end)
vim.keymap.set('n', '<F7>', function() _G.found = due end)
local function start_count()
  _G.found, due, armed = false, false, false
  for _ = 1, 3000 do
    armed = false
    vim.cmd('normal ' .. vim.keycode('<F6><F7>'))
    if _G.found then return end
    due = false
  end
end
local send = {
  terminal = function() end,
  input = function(keys) api.nvim_input(keys) end,
  feed_t = function(keys) api.nvim_feedkeys(keys, 't', false) end,
  feed_m = function(keys) api.nvim_feedkeys(keys, 'm', false) end,
  feed_xt = function(keys) api.nvim_feedkeys(keys, 'xt', false) end,
  feedkeys = function(keys) vim.fn.feedkeys(keys) end,
  normal = function(keys) pcall(vim.cmd, 'normal ' .. keys) end,
  mapping = function(keys)
    vim.keymap.set('n', 'M', keys, { remap = true })
    api.nvim_input('M')
  end,
  macro = function(keys)
    vim.fn.setreg('q', keys)
    api.nvim_input('@q')
  end,
}
local case, watch = 0, uv.new_timer()
local cases = vim.fn.readfile(vim.env.PARITY_CASES)
local function finish()
  local seen, still, turns, mine = #log, 0, 0, epoch
  -- A look is made after the one before it ran: looks that queue up behind a long burst would find it quiet at once.
  local look
  look = vim.schedule_wrap(function()
    if mine ~= epoch then return end
    turns = turns + 1
    still = seen == #log and still + 1 or 0
    seen = #log
    if still < 3 and turns < 80 then return watch:start(25, 0, look) end
    epoch = epoch + 1
    out:write(table.concat(log, ' ') .. ' | ' .. table.concat(vim.fn.getline(1, '$'), '^J') .. ' ' .. api.nvim_get_mode().mode, '\n')
    out:flush()
    for _, handle in ipairs(handles) do
      if not handle:is_closing() then handle:close() end
    end
    handles = {}
  end)
  watch:start(25, 0, look)
end
vim.keymap.set({ 'n', 'i', 'c' }, '<F5>', function()
  api.nvim_input('<C-\\><C-n>')
  vim.defer_fn(function()
    vim.cmd('silent %delete _')
    case, count, log = case + 1, 0, {}
    local way, mode, keys, place = cases[case]:match('^(%S+) (%S) (%S+) (%S+)$')
    keys = keys:gsub('_', ' ')
    local before = ({ n = '', i = 'i', c = ':' })[mode]
    vim.defer_fn(function()
      start_count()
      set_place(place, keys)
      out:write('ready\n')
      out:flush()
      if way ~= 'terminal' then send[way](before .. keys) end
      finish()
    end, 5)
  end, 10)
end)
"""


def cases(count: int) -> list[tuple[str, str, str, str]]:
    rng = random.Random(653)
    table = list(FOUND)
    for i in range(count):
        kinds = rng.sample(KINDS, rng.randint(1, 3)) + ["a", "b", "x"]
        keys = "".join(rng.choice(kinds) for _ in range(rng.randint(3, 9)))
        table.append((WAYS[i % len(WAYS)], "nic"[rng.randrange(3)], rng.choice(kinds[:-3]) + keys))
    # Only the text keys that a Normal mode command does not take for something else.
    table = [(way, mode, keys if mode != "n" else keys.replace("a", "x").replace("b", "x"), "mapping") for way, mode, keys in table]
    for i in range(count * 2 // 3):
        mode = "ic"[i % 2]
        place = PLACES[mode][i // 2 % len(PLACES[mode])]
        # A pipe, an async handle and a notification to itself are ready at once, and only the kernel knows of them.
        kinds = rng.sample(KINDS.lower(), 2) + [rng.choice("apr"), "e", "f", "u"]
        keys = "".join(rng.choice(kinds) for _ in range(rng.randint(4, 12)))
        if place == "abbreviation":
            keys = "_".join(keys) + "_"
        table.append((rng.choice(["terminal", "input", "feed_t", "feed_xt"]), mode, keys, place))
    return table


def run(binary: Path, tmp: Path, table: list[tuple[str, str, str, str]]) -> list[str]:
    tmp.mkdir(parents=True)
    probe, out, data = tmp / "probe.lua", tmp / "out", tmp / "cases"
    probe.write_text(PROBE, encoding="utf-8")
    out.write_text("", encoding="utf-8")
    data.write_text("".join(" ".join(case) + "\n" for case in table), encoding="utf-8")
    main_fd, terminal = pty.openpty()
    editor = subprocess.Popen(
        [str(binary), "--clean", "-i", "NONE", "-n", "--listen", str(tmp / "s"), "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out), PARITY_CASES=str(data), TERM="xterm-256color"), cwd=tmp,
        stdin=terminal, stdout=terminal, stderr=terminal, start_new_session=True,
    )
    os.close(terminal)

    def drain() -> None:
        try:
            while os.read(main_fd, 65536):
                pass
        except OSError:
            pass

    threading.Thread(target=drain, daemon=True).start()
    results: list[str] = []

    def wait(lines: int, seconds: float) -> list[str] | None:
        end = time.monotonic() + seconds
        while time.monotonic() < end and editor.poll() is None:
            written = out.read_text(encoding="utf-8", errors="replace")
            if written.count("\n") >= lines:
                return written.splitlines()
            time.sleep(0.004)
        return None

    try:
        for i, (way, mode, keys, _) in enumerate(table):
            for _ in range(20):
                os.write(main_fd, b"\x1b[15~")
                if wait(2 * i + 1, 60 if i else 1.5):
                    break
            if way == "terminal":
                os.write(main_fd, ({"n": "", "i": "i", "c": ":"}[mode] + keys.replace("_", " ")).encode())
            written = wait(2 * i + 2, 60)
            if written is None:
                return results + [f"no answer, exit status {editor.poll()}"] + ["not run"] * (len(table) - i - 1)
            results.append(written[2 * i + 1])
    finally:
        editor.kill()
        editor.wait()
    return results


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"key_burst_event_order_parity: missing binary {rvi}")
        return 1
    table = cases(int(os.environ.get("KEY_BURSTS", "300")))
    chunks = [table[i::3] for i in range(3)]
    # A short path: the socket of the editor lies in it.
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="kb") as name, ThreadPoolExecutor(9) as pool:
        tmp = Path(name).resolve()
        jobs = [[pool.submit(run, binary, tmp / f"{tag}{i}", chunk) for i, chunk in enumerate(chunks)]
                for binary, tag in ((pinned_nvim(), "n"), (pinned_nvim(), "o"), (rvi, "r"))]
        want, again, got = ([line for job in side for line in job.result()] for side in jobs)
    order = [case for chunk in chunks for case in chunk]
    compared = [(case, w, g) for case, w, a, g in zip(order, want, again, got) if w == a]
    bad = [entry for entry in compared if entry[1] != entry[2]]
    differed = len(bad)
    # A process that the system holds up between two passes of its loop runs one pass more or less, so one row in some
    # ten thousand moves. What the editor does wrong differs each time.
    for _ in range(2):
        if bad:
            again = [case for case, _, _ in bad]
            with tempfile.TemporaryDirectory(dir="/tmp", prefix="kb") as name, ThreadPoolExecutor(2) as pool:
                tmp = Path(name).resolve()
                want, got = pool.map(run, (pinned_nvim(), rvi), (tmp / "n", tmp / "r"), (again, again))
            bad = [entry for entry in zip(again, want, got) if entry[1] != entry[2]]
    for case, w, g in bad[:int(os.environ.get("KEY_SHOW", "8"))]:
        print(f"  {case}\n    nvim: {w}\n    rvim: {g}")
    print(f"key_burst_event_order_parity: {len(compared) - len(bad)}/{len(compared)} match, "
          f"{len(table) - len(compared)} of {len(table)} not the same twice in nvim, "
          f"{differed - len(bad)} differed once and not again")
    return int(bool(bad) or len(compared) < len(table) // 2)


if __name__ == "__main__":
    sys.exit(main())
