"""confirm() shows the dialog, reads the answer and rejects wrong arguments as nvim 0.12.6 does.

Every dialog type (and every type of value in its place) runs against every message, in the TUI grid
and with the messages of an ext_messages UI. A timer reads the screen while the dialog waits, then
answers it. The other user questions (:confirm, :s///c) share the dialog and run once each.

Usage: confirm_dialog_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import os
import pty
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local api = vim.api
local out, log = {}, {}
vim.opt.shortmess:append('I')
vim.o.swapfile, vim.o.shada, vim.o.columns, vim.o.lines = false, '', 60, 14
if vim.env.EXT == '1' then
  vim.ui_attach(api.nvim_create_namespace('events'), { ext_messages = true }, function(event, kind, content, ...)
    if event == 'msg_show' then
      local text = {}
      for _, chunk in ipairs(content) do text[#text + 1] = chunk[1] .. '/' .. chunk[2] end
      local replace, history, append = ...
      log[#log + 1] = { event, kind, table.concat(text, '|'), replace, history, append }
    elseif event:find('^msg_') then
      log[#log + 1] = { event, vim.inspect(kind) }
    end
  end)
end
local function screen()
  local rows = {}
  for row = 1, vim.o.lines do
    local cells, attrs, last = {}, {}, nil
    for col = 1, vim.o.columns do
      cells[col] = vim.fn.screenstring(row, col)
      local attr = vim.fn.screenattr(row, col)
      if attr ~= last then attrs[#attrs + 1] = col .. ':' .. attr last = attr end
    end
    rows[row] = table.concat(cells):gsub(' +$', '') .. ' #' .. table.concat(attrs, ',')
  end
  return { rows, vim.fn.screenrow(), vim.fn.screencol(), api.nvim_get_mode() }
end
local function case(name, command, keys)
  vim.cmd('messages clear')
  vim.v.errmsg, vim.g.answer, log = '', 'none', {}
  local seen = {}
  local timer = vim.uv.new_timer()
  local step = 0
  timer:start(4, 4, vim.schedule_wrap(function()
    if timer:is_closing() then return end
    step = step + 1
    if step <= #keys then
      seen[step] = screen()
      api.nvim_input(keys[step])
    elseif step > #keys + 200 then
      api.nvim_input('<C-c>')
    end
  end))
  local ok, caught = pcall(vim.cmd, command)
  timer:close()
  while vim.fn.getchar(0) ~= 0 do end
  -- A dialog that never opened leaves the screens to chance.
  if not ok or vim.g.answer == 'none' then seen = {} end
  local messages = vim.fn.execute('messages')
  vim.cmd('redraw')
  out[#out + 1] = { name, ok, ok or tostring(caught), vim.g.answer, vim.v.errmsg, messages, seen, log }
  vim.cmd('silent! only | silent! %bwipeout!')
end

local types = { "'Error'", "'Question'", "'Info'", "'Warning'", "'Generic'", "'e'", "'q'", "'i'", "'w'", "'g'", "''", "'x'",
  "'\\xff'", "'한'", '0', '69', '-1', "0z45", '1.5', "['E']", "{'a': 1}", "function('tr')", 'v:null', 'v:true', 'v:false' }
for _, kind in ipairs(types) do
  for _, message in ipairs({ "'Really?'", "''", '"one\\ntwo"' }) do
    local call = ("let g:answer = confirm(%s, \"&Yes\\n&No\", 2, %s)"):format(message, kind)
    case(call, call, { 'y' })
  end
  case('silent ' .. kind, ("silent let g:answer = confirm('Quiet', '&Ok', 1, %s)"):format(kind), { '<CR>' })
end
local wrong = { '1.5', "['E']", "{'a': 1}", "function('tr')", '0z45', 'v:null', 'v:true', '3', "'2'", "''" }
for _, value in ipairs(wrong) do
  case('message ' .. value, ('let g:answer = confirm(%s)'):format(value), { '<CR>' })
  case('buttons ' .. value, ("let g:answer = confirm('m', %s)"):format(value), { '<CR>' })
  case('default ' .. value, ("let g:answer = confirm('m', \"&A\\n&B\\n&C\", %s)"):format(value), { '<CR>' })
  -- Every wrong argument reports its own error.
  case('all ' .. value, ('let g:answer = confirm(%s, %s, %s, %s)'):format(value, value, value, value), { '<CR>' })
end
for _, keys in ipairs({ { '<CR>' }, { '<Esc>' }, { '<C-c>' }, { 'n' }, { 'N' }, { 'x', 'c' }, { ' ' } }) do
  for _, default in ipairs({ '0', '1', '3', '9', '-1' }) do
    local call = ("let g:answer = confirm('Save?', \"&Yes\\nN&o\\n&Cancel\\nno\", %s, 'Q')"):format(default)
    case(call .. ' ' .. table.concat(keys), call, keys)
  end
end
for _, buttons in ipairs({ [["\n"]], [["a\n\nb"]], [["&&\n&"]], [["&"]], [["&&"]], [["a\n&"]], [["&A\n"]], [["&한\n글&자"]], [["one\ntwo\nthree"]],
  "repeat('x', 70)", [["&A\n&A\n&a"]] }) do
  local call = ("let g:answer = confirm(\"\\ttab \\x01 한\", %s, 1, 'W')"):format(buttons)
  case(call, call, { '<CR>' })
end
case('no arguments', 'let g:answer = confirm()', {})
case('five arguments', "let g:answer = confirm('a', 'b', 1, 'E', 1)", {})
case(':confirm', "edit held | call setline(1, 'x') | let g:answer = 1 | confirm enew", { 'c' })
case(':confirm no', "edit held | call setline(1, 'x') | let g:answer = 1 | confirm enew", { 'n' })
case(':s///c', "call setline(1, ['a', 'a', 'a']) | let g:answer = 1 | %s/a/b/c", { 'y', 'n', 'q' })
local file = assert(io.open('out.json', 'wb'))
file:write(vim.json.encode(out))
file:close()
vim.cmd('qa!')
"""


def drain(terminal: int) -> None:
    try:
        while os.read(terminal, 65536):
            pass
    except OSError:
        pass


def run(binary: Path, ext: str) -> list:
    with tempfile.TemporaryDirectory() as name:
        home = Path(name)
        (home / "probe.lua").write_text(PROBE, encoding="utf-8")
        terminal, child = pty.openpty()
        env = editor_env(binary, home, EXT=ext, TERM="xterm-256color", LC_ALL="en_US.UTF-8")
        editor = subprocess.Popen([binary, "-u", "NONE", "-i", "NONE", "-n", "-S", "probe.lua"],
                                  cwd=home, env=env, stdin=child, stdout=child, stderr=child, start_new_session=True)
        os.close(child)
        threading.Thread(target=drain, args=(terminal,), daemon=True).start()
        try:
            editor.wait(timeout=180)
        finally:
            if editor.poll() is None:
                editor.kill()
                editor.wait()
            os.close(terminal)
        text = (home / "out.json").read_bytes().decode("utf-8", "surrogateescape")
        return json.loads(text.replace(str(home.resolve()), "HOME").replace(str(home), "HOME"))


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi").resolve()
    failures = checked = 0
    for ext in ("0", "1"):
        with ThreadPoolExecutor(2) as pool:
            expected, actual = pool.map(lambda editor: run(editor, ext), (pinned_nvim(), binary))
        assert len(expected) == len(actual), (len(expected), len(actual))
        for want, got in zip(expected, actual):
            checked += 1
            if want != got:
                failures += 1
                if failures <= 8:
                    print(f"ext_messages={ext} {want[0]}")
                    for left, right in zip(want[1:], got[1:]):
                        if left != right:
                            print(f"  nvim: {json.dumps(left, ensure_ascii=False)[:600]}\n  rvim: {json.dumps(right, ensure_ascii=False)[:600]}")
    if failures:
        raise SystemExit(f"FAIL: {failures} of {checked} dialogs differ")
    print(f"PASS: {checked} dialogs equal nvim 0.12.6")


if __name__ == "__main__":
    main()
