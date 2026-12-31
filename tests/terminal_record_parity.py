#!/usr/bin/env python3
"""A :terminal behaves like nvim 0.12.6 where its state is used from inside its own callbacks.

Each case runs in a fresh editor started with --embed and driven over RPC by the nvim 0.12.6 oracle,
once with the oracle itself and once with the binary under test; the results must be equal:
- TermRequest while rows wait for the scrollback, and the order of replies written by the
  autocommand and by the terminal;
- OSC 52 with a fake clipboard, a title in one and in several pieces, a synchronized update;
- the terminal wiped out inside TermRequest, TermClose, TermEnter and TermLeave;
- the window options that terminal mode changes, after the window shows another buffer;
- pasted text, a cleared and a shortened scrollback;
- mouse events for a terminal that asked for them, and the wheel over another window;
- the order in which one refresh takes several terminals.

Usage: terminal_record_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, runtime_for

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# Runs in every editor under test before its case.
PRELUDE = r"""
vim.g.clipboard = {
  name = 'fake',
  copy = {
    ['+'] = function(lines, kind) table.insert(Log, { '+', lines, kind }) end,
    ['*'] = function(lines, kind) table.insert(Log, { '*', lines, kind }) end,
  },
  paste = { ['+'] = function() return {} end, ['*'] = function() return {} end },
  cache_enabled = 0,
}
Log = {}
function Note(...) table.insert(Log, { ... }) end
function Open()
  Buf = vim.api.nvim_create_buf(true, true)
  vim.api.nvim_win_set_buf(0, Buf)
  Chan = vim.api.nvim_open_term(Buf, {
    on_input = function(_, _, _, data) Note('input', data) end,
  })
  return Buf
end
function Send(text) vim.api.nvim_chan_send(Chan, text) end
function Lines() return vim.api.nvim_buf_get_lines(Buf, 0, -1, false) end
function On(event, callback)
  vim.api.nvim_create_autocmd(event, { callback = callback })
end
function Rows(first, last)
  local rows = {}
  for i = first, last do rows[#rows + 1] = 'row ' .. i end
  return table.concat(rows, '\r\n')
end
"""

# (name, steps). A step is Lua for the editor under test, or keys to type when it starts with '<<'.
# The loop is left alone for a moment after each step. The last step returns the result.
CASES = [
    ("TermRequest with rows for the scrollback", [
        r"""Open(); On('TermRequest', function(ev)
              Note(ev.data.sequence, ev.data.cursor, ev.data.terminator, vim.v.termrequest,
                #Lines())
            end)
            Send(Rows(1, 90) .. '\27]1337;a=1\7' .. Rows(91, 130) .. '\27P+qab\27\\\27_Gx\27\\')
            Send(Rows(131, 140) .. '\27]1337;b\7')""",
        "return { Log, Lines() }"]),
    ("TermRequest when the scrollback drops rows", [
        r"""Open(); vim.bo[Buf].scrollback = 10
            On('TermRequest', function(ev) Note(ev.data.sequence, ev.data.cursor) end)
            Send(Rows(1, 60) .. '\27]1337;a\7' .. Rows(61, 100) .. '\27]1337;b\7')""",
        "return { Log, Lines() }"]),
    ("replies inside TermRequest come first", [
        r"""Open(); On('TermRequest', function(ev)
              Note(ev.data.sequence)
              Send('\27[5n')
            end)
            Send('\27]1337;a\7\27[6n\27]1337;b\7ab\27[6n')""",
        r"Send('\27[6n')", "return Log"]),
    ("OSC 52", [
        r"""Open(); Send('\27]52;c;aGVsbG8Kd29ybGQ=\7'); Send('\27]52;p;' .. ('YWJj'):rep(500))
            Send('\27\\after')""",
        "return { Log, Lines()[1] }"]),
    ("title", [
        r"""Open(); vim.g.buf = Buf; vim.cmd([[
              function! Seen(dict, key, change) abort
                call v:lua.Note('watcher', a:key, a:change)
                call v:lua.vim.api.nvim_buf_line_count(g:buf)
              endfunction
              call dictwatcheradd(b:, 'term_title', 'Seen')]])
            Send('\27]0;whole\7'); Note(vim.b[Buf].term_title)
            Send('\27]2;pie'); Note(vim.b[Buf].term_title); Send('ces'); Send('\7')
            Note(vim.b[Buf].term_title)""",
        "return { Log, Lines() }"]),
    ("synchronized update", [
        r"""Open(); Send('\27[?2026hone\r\ntwo')""",
        r"""Note(Lines()); Send('\r\nthree\27[?2026l')""",
        r"""Note(Lines()); Send(Rows(1, 60))""", "Note(Lines()); return Log"]),
    ("wiped out inside TermRequest", [
        r"""Open(); On('TermRequest', function(ev)
              Note(ev.data.sequence, vim.api.nvim_buf_is_valid(Buf))
              if vim.api.nvim_buf_is_valid(Buf) then
                Note(pcall(vim.cmd, 'bwipeout! ' .. Buf))
              end
            end)
            Send('\27]1337;a\7\27[6n\27]1337;b\7')""",
        "return { Log, vim.api.nvim_buf_is_valid(Buf), #vim.api.nvim_list_chans() }"]),
    ("wiped out inside TermClose", [
        r"""On('TermClose', function(ev)
              Note(vim.v.event.status, ev.data)
              Note(pcall(vim.cmd, 'bwipeout! ' .. ev.buf))
            end)
            vim.cmd('enew'); Job = vim.fn.jobstart({ 'sh', '-c', 'echo out; exit 3' }, { term = true })""",
        "vim.wait(3000, function() return #Log >= 2 end)", "return Log"]),
    ("wiped out inside TermEnter", [
        r"""Open(); On('TermEnter', function(ev) Note(pcall(vim.cmd, 'bwipeout! ' .. ev.buf)) end)
            On('TermLeave', function(ev) Note('leave', ev.buf == Buf) end)""",
        "<<i", "<<x", "return { Log, vim.fn.mode(1), vim.api.nvim_buf_is_valid(Buf) }"]),
    ("wiped out inside TermLeave", [
        r"""Open(); On('TermLeave', function(ev) Note(pcall(vim.cmd, 'bwipeout! ' .. ev.buf)) end)""",
        "<<i", "<<x", r"<<<C-\><C-n>",
        "return { Log, vim.fn.mode(1), vim.api.nvim_buf_is_valid(Buf) }"]),
    ("window options in terminal mode and after", [
        r"""function Opts()
              local o = vim.wo
              Note(vim.fn.mode(1), o.cursorline, o.cursorlineopt, o.cursorcolumn, o.scrolloff,
                o.sidescrolloff)
            end
            Open(); vim.cmd('setlocal cul culopt=both cuc so=3 siso=4'); Opts()""",
        "<<i", "Opts()", r"<<<C-\><C-n>", "Opts()", "<<i",
        "Opts(); vim.cmd('setlocal nocuc | new'); Opts(); vim.cmd('wincmd p')", "Opts()",
        r"<<<C-\><C-n>", "Opts(); return Log"]),
    ("window options when the window shows another buffer", [
        r"""function Opts()
              local o = vim.wo
              Note(vim.fn.mode(1), o.cursorline, o.cursorlineopt, o.cursorcolumn, o.scrolloff,
                o.sidescrolloff)
            end
            Other = vim.api.nvim_create_buf(true, false)
            Open(); vim.bo[Buf].bufhidden = 'hide'
            vim.cmd('setlocal cul culopt=number,line cuc so=3 siso=4')""",
        "<<i", "vim.cmd('buffer ' .. Other); Opts()", "Opts(); vim.cmd('buffer ' .. Buf); Opts()",
        "vim.cmd('new'); vim.api.nvim_win_set_buf(0, Buf); Opts(); return Log"]),
    ("paste", [
        r"""Open(); vim.api.nvim_paste('one\ntwo\27x\n', true, -1)
            Send('\27[?2004h'); vim.api.nvim_paste('a\nb', true, -1)
            vim.api.nvim_paste('s1', true, 1); vim.api.nvim_paste('s2\n', true, 2)
            vim.api.nvim_paste('s3', true, 3)
            vim.fn.setreg('a', { 'r1', 'r2' }, 'V'); vim.cmd('normal! 2"ap')""",
        "return Log"]),
    ("scrollback cleared, shortened and grown", [
        r"""Open(); Send(Rows(1, 80))""",
        "Note(#Lines(), Lines()[1]); vim.bo[Buf].scrollback = 5",
        r"Note(#Lines(), Lines()[1]); Send('\27[3J')",
        r"Note(#Lines(), Lines()[1]); vim.bo[Buf].scrollback = 50; Send('\r\n' .. Rows(81, 200))",
        "Note(#Lines(), Lines()[1], Lines()[#Lines()]); vim.cmd('resize 5')",
        "Note(#Lines(), Lines()[1], vim.fn.line('.')); return Log"]),
    ("theme and focus reports", [
        r"""Open(); Send('\27[?2031h\27[?1004h\27[?996n'); vim.o.background = 'light'""",
        "vim.o.background = 'dark'", "<<i", r"<<<C-\><C-n>", "return Log"]),
    ("mouse events for a terminal that asked for them", [
        r"""Open(); vim.o.mouse = 'a'; vim.cmd('setlocal nonumber')
            Send(Rows(1, 30) .. '\27[?1000h\27[?1002h\27[?1006h')
            function Mouse(button, action, mod, row, col)
              vim.api.nvim_input_mouse(button, action, mod, 0, row, col)
            end""",
        "<<i", "Mouse('left', 'press', '', 2, 4)", "Mouse('left', 'drag', '', 3, 6)",
        "Mouse('left', 'release', '', 3, 6)", "Mouse('right', 'press', 'C', 1, 1)",
        "Mouse('right', 'release', 'C', 1, 1)", "Mouse('wheel', 'up', '', 5, 5)",
        "Mouse('wheel', 'down', 'S', 5, 5)", "Mouse('middle', 'press', 'A', 0, 0)",
        r"Note(vim.fn.mode(1)); Send('\27[?1006l')", "Mouse('left', 'press', '', 2, 4)",
        r"Mouse('left', 'release', '', 2, 4); Send('\27[?1002l\27[?1000l')",
        "Mouse('left', 'press', '', 2, 4)",
        "Note(vim.fn.mode(1), vim.api.nvim_win_get_cursor(0)); return Log"]),
    ("the wheel over another window in terminal mode", [
        r"""vim.o.mouse = 'a'
            local other = {}
            for i = 1, 200 do other[i] = 'line ' .. i end
            vim.api.nvim_buf_set_lines(0, 0, -1, false, other)
            Other = vim.api.nvim_get_current_win()
            vim.cmd('rightbelow split'); Open()
            Send(Rows(1, 60) .. '\27[?1000h\27[?1006h')
            function Wheel(action, win, mod)
              local pos = vim.api.nvim_win_get_position(win)
              vim.api.nvim_input_mouse('wheel', action, mod or '', 0, pos[1] + 1, pos[2] + 2)
            end
            function View()
              Note(vim.fn.mode(1), vim.api.nvim_get_current_win() == Other,
                vim.api.nvim_win_call(Other, vim.fn.winsaveview), vim.fn.line('w0'))
            end""",
        "<<i", "Wheel('down', Other)", "View(); Wheel('down', Other)", "View(); Wheel('up', Other)",
        "View(); Wheel('down', Other, 'S')", "View(); Wheel('down', vim.api.nvim_get_current_win())",
        "View()", r"<<<C-\><C-n>", "View(); return Log"]),
    ("several terminals in one refresh", [
        r"""Bufs, Chans = {}, {}
            for i = 1, 4 do
              Bufs[i], Chans[i] = Open(), Chan
              vim.api.nvim_buf_attach(Bufs[i], false, {
                on_lines = function(_, _, _, first, last, new) Note('lines', i, first, last, new) end,
              })
            end
            On({ 'TextChanged', 'TextChangedT', 'TextChangedI' }, function(ev)
              Note(ev.event, vim.fn.index(Bufs, ev.buf) + 1)
            end)
            function Ticks()
              local ticks = {}
              for i, buf in ipairs(Bufs) do ticks[i] = vim.b[buf].changedtick end
              Note('ticks', ticks)
            end""",
        r"""Ticks(); for _, i in ipairs({ 3, 1, 4, 3, 2 }) do
              vim.api.nvim_chan_send(Chans[i], 'to ' .. i .. '\r\n')
            end""",
        r"""Ticks(); for _, i in ipairs({ 2, 4 }) do
              vim.api.nvim_chan_send(Chans[i], Rows(1, 50))
            end""",
        "<<i",
        r"""Ticks(); for _, i in ipairs({ 4, 2, 1 }) do vim.api.nvim_chan_send(Chans[i], 'x\r\ny') end""",
        "Ticks(); return Log"]),
]

DRIVER = r"""
local job = vim.json.decode(table.concat(vim.fn.readfile(arg[1]), '\n'))
local chan = vim.fn.jobstart({ job.bin, '--clean', '--embed', '--headless', '-n', '-i', 'NONE' },
  { rpc = true, env = { VIMRUNTIME = job.runtime } })
local ok, result = pcall(function()
  vim.rpcrequest(chan, 'nvim_exec_lua', job.prelude, {})
  local result
  for _, step in ipairs(job.steps) do
    if step:sub(1, 2) == '<<' then
      vim.rpcrequest(chan, 'nvim_input', step:sub(3))
    else
      result = vim.rpcrequest(chan, 'nvim_exec_lua', step, {})
    end
    vim.wait(80)
  end
  result = { result, vim.rpcrequest(chan, 'nvim_exec2', 'messages', { output = true }) }
  return result
end)
vim.fn.writefile({ vim.json.encode({ ok, ok and result or tostring(result) }) }, job.out)
vim.fn.jobstop(chan)
"""


def run(binary: Path, steps: list[str], tmp: Path) -> list:
    env = editor_env(ORACLE)
    (tmp / "driver.lua").write_text(DRIVER)
    out = tmp / "out.json"
    out.unlink(missing_ok=True)
    (tmp / "job.json").write_text(json.dumps({
        "bin": str(binary), "runtime": str(runtime_for(binary)), "prelude": PRELUDE, "steps": steps,
        "out": str(out)}))
    subprocess.run([str(ORACLE), "--clean", "--headless", "-l", str(tmp / "driver.lua"),
                    str(tmp / "job.json")], env=env, stdin=subprocess.DEVNULL,
                   capture_output=True, timeout=60, check=False)
    return json.loads(out.read_text()) if out.is_file() else ["no result"]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not binary.is_file() or not ORACLE.is_file():
        print(f"missing {binary} or {ORACLE}")
        return 1
    failed = 0
    with tempfile.TemporaryDirectory(prefix="terminal-record-") as name:
        tmp = Path(name)
        for case, steps in CASES:
            want = run(ORACLE, steps, tmp)
            got = run(binary, steps, tmp)
            # A result that is not one would make any two editors equal.
            same = want == got and want[0] is True
            print(f"{'ok  ' if same else 'FAIL'} {case}")
            if not same:
                failed += 1
                print(f"  nvim: {want}\n  rvi:  {got}")
    print(f"{len(CASES) - failed} of {len(CASES)} cases equal")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
