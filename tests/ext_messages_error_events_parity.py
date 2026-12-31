#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the events an ext_messages UI gets: kind, content, flags, trigger
and number of every msg_* event, for errors and messages with line breaks, tabs, bells and empty parts.

usage: ext_messages_error_events_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, without_time
from _nvim_oracle import pinned_nvim

PROBE = r"""
local api = vim.api
local out, log = {}, {}
api.nvim_set_option_value('ruler', true, {})
api.nvim_set_option_value('showcmd', true, {})
vim.ui_attach(api.nvim_create_namespace('events'), { ext_messages = true, ext_cmdline = vim.env.MORE == '1',
  ext_popupmenu = vim.env.MORE == '1' }, function(event, kind, content, ...)
  if event == 'msg_show' then
    local text = {}
    for _, chunk in ipairs(content) do text[#text + 1] = chunk[2] end
    local replace, history, append, _, trigger = ...
    log[#log + 1] = { event, kind, table.concat(text, '|'), replace, history, append, trigger }
  elseif vim.startswith(event, 'msg_') then
    log[#log + 1] = { event, vim.inspect(kind) }
  end
end)
local function flush()
  for _ = 1, 3 do
    vim.cmd.redraw()
    vim.wait(2)
  end
end
local function case(name, call)
  flush()
  log = {}
  call()
  flush()
  out[#out + 1] = { name, log }
end
for _, sample in ipairs({
  { 'one', 'boom' }, { 'two', 'a\nb' }, { 'first', '\na' }, { 'last', 'a\n' }, { 'gap', 'a\n\nb' }, { 'tabs', '\ta\t\tb\t' }, { 'cr', 'a\r\rb' },
  { 'bell', 'a\7\7b' }, { 'empty', '' }, { 'line', '\n' }, { 'lines', '\n\n' }, { 'control', '\1\n\2' }, { 'wide', '한\n글\n' },
}) do
  local name, text = sample[1], sample[2]
  case('error ' .. name, function() vim.schedule(function() error(text, 0) end) vim.wait(5) end)
  case('position ' .. name, function() vim.schedule(function() error(text) end) vim.wait(5) end)
  case('nvim_echo ' .. name, function() api.nvim_echo({ { text } }, true, {}) end)
  case('chunks ' .. name, function() api.nvim_echo({ { text, 'Error' }, { '' }, { text } }, false, {}) end)
  case('err ' .. name, function() api.nvim_echo({ { text } }, true, { err = true }) end)
  case('print ' .. name, function() print(text) end)
  vim.g.text = text
  for _, command in ipairs({ 'echo', 'echon', 'echomsg', 'echoerr' }) do
    case(command .. ' ' .. name, function() pcall(vim.cmd, command .. ' g:text') end)
  end
  case('feedkeys ' .. name, function() api.nvim_feedkeys(':echo g:text\r', 'ntx', false) end)
  case('throw ' .. name, function() api.nvim_feedkeys(':throw g:text\r', 'ntx', false) end)
end
for _, command in ipairs({
  "lua error('x')", 'lua error()', 'lua error({})', "call luaeval('error(1)')", "echo luaeval('nosuch.x')", 'nosuch',
  'call Nosuch()', 'lua vim.cmd.nosuch()', 'doautocmd User Probe', 'echo ""', 'echo "" ""', 'echo ""|echo 1', '1/nosuch/',
  'messages', 'registers a', 'marks a', 'ls', 'set sw? ts?', 'highlight Normal', 'verbose set sw?', 'undo', 'file',
}) do
  if command == 'doautocmd User Probe' then
    api.nvim_create_autocmd('User', { pattern = 'Probe', callback = function() error('in\n\nautocmd') end })
  end
  case('typed ' .. command, function() api.nvim_feedkeys(':' .. command .. '\r', 'ntx', false) end)
end
api.nvim_buf_set_lines(0, 0, -1, false, { 'one two', 'one', 'three' })
for _, keys in ipairs({ 'dd', 'u', '/one\r', 'n', '/nosuch\r', 'yy', '3yy', 'ia\27', 'v\27', 'qaq', 'ga', 'g8', 'g\7' }) do
  case('keys ' .. keys, function() api.nvim_feedkeys(keys, 'ntx', false) end)
end
-- A kind that the caller builds, set aside and brought back by verbose messages.
for _, sample in ipairs({ { 'own', { kind = 'my' .. 'kind' } }, { 'empty', { kind = '' } }, { 'long', { kind = ('k'):rep(300) } },
  { 'verbose', { verbose = true } }, { 'both', { verbose = true, kind = 'mine' } }, { 'named', { kind = 'verbose' } },
  { 'err', { err = true, kind = 'bad' } } }) do
  local name, opts = sample[1], sample[2]
  for _, history in ipairs({ true, false }) do
    case(('kind %s %s'):format(name, history), function()
      api.nvim_echo({ { 'one' } }, history, opts)
      collectgarbage()
      api.nvim_echo({ { 'two\nlines' } }, history, {})
      vim.cmd('2verbose echo "loud"')
      api.nvim_echo({ { 'three' } }, history, opts)
    end)
  end
end
api.nvim_create_autocmd('User', { pattern = 'Loud', command = 'echo "in"' })
for _, command in ipairs({ '9verbose doautocmd User Loud', '2verbose set sw?', 'messages', '3messages', 'messages clear' }) do
  case('kinds ' .. command, function() api.nvim_feedkeys(':' .. command .. '\r', 'ntx', false) end)
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
"""


def run(binary: Path, home: Path, more: str) -> list:
    home.mkdir()
    (home / "probe.lua").write_text(PROBE, encoding="utf-8")
    out = home / "out.json"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, OUT=str(out), MORE=more, VIM="/usr/share/nvim"), cwd=home,
        capture_output=True, text=True, timeout=120,
    )
    if not out.is_file():
        raise SystemExit(f"{binary}: no result\n{result.stderr[-2000:]}")
    text = without_time(out.read_text(encoding="utf-8")).replace(json.dumps(str(home))[1:-1], "<home>")
    return json.loads(text)


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    failed = total = 0
    with tempfile.TemporaryDirectory(prefix="ext-events-") as directory:
        tmp = Path(directory).resolve()
        for more in ("0", "1"):
            want, got = run(pinned_nvim(), tmp / f"nvim{more}", more), run(binary, tmp / f"rvim{more}", more)
            total += len(want)
            answers = dict(got)
            for name, events in want:
                if answers[name] != events:
                    failed += 1
                    print(f"more={more} {name!r}:\n  nvim {events}\n  rvim {answers[name]}")
    if failed:
        raise SystemExit(f"FAIL: {failed} of {total} cases send other events")
    print(f"PASS: {total} cases send the same msg_* events")


if __name__ == "__main__":
    main()
