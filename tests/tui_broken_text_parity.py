#!/usr/bin/env python3
"""TUI: text that is no UTF-8 goes to the terminal, and comes from it, byte by byte.

The address of a hyperlink (OSC 8) became U+FFFD on the way, and two addresses that differed in such bytes
were one link. Broken bytes stand in every text that the TUI passes on: addresses, title, icon,
`nvim_ui_send()`, and the other way in typed text, a paste and answers of the terminal. What goes out and
what arrives must be that of nvim 0.12.6.

Usage: tui_broken_text_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import re
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path
from tui_probe_colour_parity import Recorded

ROOT = Path(__file__).resolve().parents[1]
TEXTS = [b"\\255", b"\\254", b"a\\195", b"\\195\\169", b"\\237\\160\\128z", b"\\193\\161", b"\\240\\159\\152", b"\\244\\144\\128\\128", b"plain"]
SCRIPT = b"""
vim.o.shortmess = vim.o.shortmess .. 'I'
local texts = {%s}
local ns = vim.api.nvim_create_namespace('test')
local lines = {}
for i = 1, #texts do lines[i] = 'link' .. i end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
for i, text in ipairs(texts) do
  vim.api.nvim_buf_set_extmark(0, ns, i - 1, 0, {end_col = 5, url = 'https://example.com/' .. text})
end
local answers = {}
vim.api.nvim_create_autocmd('TermResponse', {callback = function(ev) answers[#answers + 1] = ev.data.sequence end})
function _G.titles()
  for _, text in ipairs(texts) do
    vim.o.titlestring, vim.o.iconstring = 'title ' .. text, 'icon ' .. text
    vim.o.title, vim.o.icon = true, true
    vim.cmd.redraw()
    vim.wait(30)
    pcall(vim.api.nvim_ui_send, '\\27]777;' .. text .. '\\27\\\\')
  end
  vim.api.nvim_ui_send('\\27]777;all\\27\\\\')
end
function _G.save()
  local out = {}
  for _, text in ipairs(vim.list_extend(vim.api.nvim_buf_get_lines(0, #texts, -1, false), {'answers'})) do out[#out + 1] = vim.inspect(text) end
  for _, text in ipairs(answers) do if text:find('777') then out[#out + 1] = vim.inspect(text) end end
  vim.fn.writefile(out, vim.env.SAVED .. '.new')
  vim.fn.rename(vim.env.SAVED .. '.new', vim.env.SAVED)
end
""" % b", ".join(b"'" + text + b"'" for text in TEXTS)


def raw(text: bytes) -> bytes:
    return re.sub(rb"\\(\d{3})", lambda m: bytes([int(m[1])]), text)


def until(tui: Recorded, done, what: str) -> None:
    for _ in range(200):
        if done():
            return
        tui.pump(0.1)
    raise AssertionError(f"no {what}: {tui.seen[-400:]!r}")


def answers(editor: Path) -> list[bytes]:
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        home = Path(tmp).resolve()
        saved = home / "saved"
        (home / "script.lua").write_bytes(SCRIPT)
        tui = Recorded(editor, editor_env(editor, home, TERM="xterm-256color", SAVED=str(saved)))
        try:
            tui.pump(1.0)
            os.write(tui.fd, f":luafile {home}/script.lua\r".encode())
            until(tui, lambda: tui.seen.count(b"https://example.com/") >= len(TEXTS), "links")
            os.write(tui.fd, b":lua titles()\r")
            until(tui, lambda: b"\x1b]777;all" in tui.seen, "texts of nvim_ui_send()")
            for text in map(raw, TEXTS):
                os.write(tui.fd, b"Gotyped " + text + b" end")
                tui.pump(0.15)
                os.write(tui.fd, b"\x1b")
                tui.pump(0.15)
                os.write(tui.fd, b"\x1b[200~pasted " + text + b" end\x1b[201~")
                tui.pump(0.1)
                os.write(tui.fd, b"\x1b]777;" + text + b"\x1b\\")
                tui.pump(0.1)
            os.write(tui.fd, b":lua save()\r")
            until(tui, saved.exists, "saved text")
            sent = set(re.findall(rb"\x1b\](?:8;id=\d+;|[012];|777;)[^\x07\x1b]*", tui.seen))
            assert tui.quit() == 0
        finally:
            tui.program.close()
        return sorted(sent) + saved.read_bytes().splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    expected, actual = answers(Path(oracle_path())), answers(binary)
    differ = [] if expected == actual else sorted(set(expected) ^ set(actual)) or [b"order"]
    for line in differ:
        print("  only nvim:" if line in expected else "  only rvim:", line)
    print(f"tui_broken_text_parity: {len(expected)} texts, {len(differ)} differ")
    return bool(differ)


if __name__ == "__main__":
    sys.exit(main())
