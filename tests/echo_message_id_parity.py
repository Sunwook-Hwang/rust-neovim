"""The id and kind that nvim_echo() gives a message, as a UI with ext_messages sees them.

Every kind of id runs with every shape of the text. A list without text shows nothing, and the next
message then takes the id and the kind over. nvim keeps the caller's memory for that (a freed text
shows up as the id), so for a text id its next message is compared with the text itself.

Usage: echo_message_id_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local api = vim.api
local out, log = {}, {}
local base = 0
-- New ids count from the last one before the case. A float arrives as a special table and a function as a number of its own, which JSON has no form for.
local function plain(value)
  if type(value) == 'function' then return 'function' end
  if type(value) == 'number' and value > base and value < 999999 then return '+' .. value - base end
  return type(value) == 'table' and vim.inspect(value) or value
end
vim.ui_attach(api.nvim_create_namespace('events'), { ext_messages = true }, function(event, kind, content, ...)
  if event ~= 'msg_show' then return end
  local text = {}
  for _, chunk in ipairs(content) do text[#text + 1] = chunk[2] end
  local replace, history, append, id = ...
  log[#log + 1] = { kind, table.concat(text, '|'), replace, history, append, plain(id) }
end)
-- Uses the freed memory of the finished call again.
local function churn()
  collectgarbage()
  for i = 1, 40 do pcall(api.nvim_echo, { { ('z'):rep(i) } }, false, { id = ('z'):rep(i), kind = 1 }) end
  for i = 1, 40 do vim.fn.strtrans(('\1'):rep(i)) end
  collectgarbage()
end
local ids = {
  { 'none', nil }, { 'known', 1 }, { 'unknown', 999999 }, { 'zero', 0 }, { 'negative', -1 }, { 'float', 1.5 },
  { 'text', 'm' }, { 'long text', ('long '):rep(60) }, { 'multibyte', '한글' }, { 'empty text', '' }, { 'NUL', 'a\0b' },
  { 'list', { 1 } }, { 'dict', { a = 1 } }, { 'empty table', {} }, { 'true', true }, { 'nil', vim.NIL },
  { 'function', function() end },
}
local texts = { nothing = {}, empty = { { '' } }, line = { { 'text' } }, lines = { { 'one\n' }, { 'two', 'Title' } } }
for _, name in ipairs({ 'nothing', 'empty', 'line', 'lines' }) do
  for _, id in ipairs(ids) do
    if vim.env.SAFE_ONLY and ({ string = 1, table = 1, ['function'] = 1 })[type(id[2])] and (name == 'nothing' or name == 'empty') then goto next end
    for _, kind in ipairs({ '', 'own', ('kind '):rep(40), 'progress' }) do
      for _, history in ipairs({ true, false }) do
        log = {}
        base = api.nvim_echo({ { 'base' } }, false, {})
        vim.cmd('redraw')
        log = {}
        local opts = { id = id[2], source = kind == 'progress' and 'test' or nil, status = kind == 'progress' and 'running' or nil }
        if kind ~= '' then opts.kind = kind end
        local ok, got = pcall(api.nvim_echo, texts[name], history, opts)
        opts = nil
        churn()
        vim.cmd('redraw')
        local shown = log
        log = {}
        vim.cmd('echo "next"')
        vim.cmd('redraw')
        vim.cmd('echo "last"')
        vim.cmd('redraw')
        out[#out + 1] = { ('%s|%s|%s|%s'):format(name, id[1], kind:sub(1, 4), history), type(id[2]) == 'string' and id[2] or vim.NIL, ok, plain(got), shown, log }
      end
    end
    ::next::
  end
end
local file = assert(io.open('out.json', 'wb'))
file:write(vim.json.encode(out))
file:close()
vim.cmd('qa!')
"""


def run(binary: Path, **extra: str) -> dict[str, list]:
    with tempfile.TemporaryDirectory() as name:
        home = Path(name)
        (home / "probe.lua").write_text(PROBE, encoding="utf-8")
        done = subprocess.run([binary, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", "probe.lua"],
                              cwd=home, env=editor_env(binary, home, **extra), capture_output=True, timeout=120)
        out = home / "out.json"
        assert out.exists(), f"{binary}: rc={done.returncode} {done.stderr[-600:]!r}"
        return {row[0]: row[1:] for row in json.loads(out.read_text(errors="backslashreplace"))}


def without_text(row: list, text: str | None, got: object) -> list:
    """The row of the number id 1, as it is with the id `text`, or with one of another type (None)."""
    _, ok, _, shown, log = row
    events = [[[*event[:5], text if event[5] == 1 else event[5]] for event in part] for part in (shown, log)]
    return [text, ok, text if ok and text is not None else got, *events]


def main() -> int:
    ours = run(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi").resolve())
    theirs = run(pinned_nvim(), SAFE_ONLY="1")
    wrong = 0
    for case, row in ours.items():
        if case in theirs:
            expected = theirs[case]
        else:
            name, _, rest = case.split("|", 2)
            known = theirs[f"{name}|known|{rest}"]
            expected = without_text(known, row[0], row[2])
            if row[0] is None and any(event[5] is None for event in expected[4]):
                expected[4] = [[*event[:5], f"+{number}"] for number, event in enumerate(expected[4], 1)]
        if row != expected:
            wrong += 1
            if wrong <= 6:
                print(f"{case}\nrvim {str(row)[:700]}\nwant {str(expected)[:700]}")
    print(f"echo_message_id_parity: {len(ours)} cases, {len(theirs)} against nvim, {wrong} differ")
    return bool(wrong) or not theirs


if __name__ == "__main__":
    raise SystemExit(main())
