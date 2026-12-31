#!/usr/bin/env python3
"""How a message shows text that is not plain ASCII: control bytes, composing characters, broken UTF-8, with
'isprint' and 'display' changed. The output and the screen are compared with nvim 0.12.6."""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local texts = { '', ' ', '~', 'plain text ~!', 'e\204\129', 'ab e\204\129 cd', '\204\129 first', 'a\226\128\141b', 'x\239\184\143y',
  '\237\149\156\234\184\128 ab', 'tail \237\149\156', 'ab\255cd', 'ab\195', 'ab\195 cd', '\240\159\145\169\226\128\141\240\159\145\167 z',
  'k\226\132\170 s\197\191', '\216\167\217\132 \217\132\216\167 a\217\132\216\167' }
for byte = 1, 255 do texts[#texts + 1] = 'ab' .. string.char(byte) .. 'cd' end
local out = {}
vim.o.more = false
for _, options in ipairs({ '', 'isprint=', 'isprint=@,^a-z,1-31', 'display=uhex', 'arabicshape termbidi' }) do
  if options ~= '' then vim.cmd('set ' .. options) end
  for i, text in ipairs(texts) do
    vim.g.text = text
    for _, command in ipairs({ 'echomsg g:text', 'echo g:text', 'echo [g:text]', 'file `=g:text`' }) do
      if command:sub(1, 4) ~= 'file' or i <= 17 then
        local ok, shown = pcall(vim.fn.execute, command, 'silent!')
        out[#out + 1] = ('%s|%d|%s|%s'):format(options, i, command, tostring(shown))
      end
    end
    if i <= 60 then
      vim.cmd('echomsg g:text')
      vim.cmd('redraw')
      vim.cmd('echomsg g:text')
      local row = {}
      for column = 1, 30 do row[column] = vim.fn.screenstring(vim.o.lines, column) end
      out[#out + 1] = ('%s|%d|screen|%s'):format(options, i, table.concat(row))
    end
  end
  out[#out + 1] = options .. '|messages|' .. vim.fn.execute('messages')
  vim.cmd('messages clear | set isprint& display& arabicshape& termbidi&')
end
local file = assert(io.open(vim.env.OUT, 'wb'))
file:write(vim.json.encode(vim.tbl_map(function(line) return vim.fn.strtrans(line) .. '|' .. vim.text.hexencode(line) end, out)))
file:close()
vim.cmd('qa!')
"""


def run(binary: str, home: Path) -> list[str]:
    import json

    home.mkdir()
    (home / "probe.lua").write_text(PROBE)
    out = home / "out"
    done = subprocess.run(
        [binary, "--clean", "-n", "--headless", "-S", str(home / "probe.lua"), "-c", "cquit"],
        cwd=home, env=editor_env(binary, home, OUT=str(out)), stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL message_unprintable_text_parity: {binary} rc={done.returncode}\n{done.stderr[-600:]!r}")
    return json.loads(out.read_text())


def main() -> None:
    with tempfile.TemporaryDirectory() as root:
        ours, nvim = (run(b, Path(root) / n) for b, n in ((str(Path(sys.argv[1]).resolve()), "rvi"), (str(pinned_nvim()), "nvim")))
    wrong = [f"  nvim {b[:200]}\n  rvi  {a[:200]}" for a, b in zip(ours, nvim) if a != b]
    if wrong or len(ours) != len(nvim):
        raise SystemExit("FAIL message_unprintable_text_parity\n" + "\n".join(wrong[:8]) + f"\n{len(wrong)} of {len(nvim)} differ")
    print(f"PASS message_unprintable_text_parity ({len(nvim)} texts)")


if __name__ == "__main__":
    main()
