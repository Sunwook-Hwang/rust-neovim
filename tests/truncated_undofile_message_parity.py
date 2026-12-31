"""Every truncation of an undo file is reported as nvim 0.12.6 reports it.

rvim took a line count that the file no longer holds for "no lines" and went on, so the reason in
E825 was "entry end" instead of "line length". The undo file is cut at every
length; message and undo tree are compared.

Usage: truncated_undofile_message_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
WRITER = r"""
set undofile undodir=.
edit a.txt
call setline(1, ['hello world', 'second', 'third'])
write
1d
write
exe "normal! Afoo\<Esc>"
undo
exe "normal! ggobar\<Esc>"
call nvim_buf_set_extmark(0, nvim_create_namespace('n'), 0, 2, {})
normal! x
write
qa!
"""
PROBE = r"""
local undo = vim.env.UNDO_FILE
local bytes = vim.fn.readblob(undo)
local size, out = #bytes, {}
local function try(name, blob)
  vim.fn.writefile(blob, 'damaged.un~')
  vim.cmd('silent! enew! | silent! %bwipeout!')
  vim.cmd('noautocmd edit a.txt')
  vim.v.errmsg = ''
  local ok, err = pcall(vim.cmd, 'rundo damaged.un~')
  out[#out + 1] = ('%s: %s %s seq=%d entries=%d'):format(name, tostring(ok),
    (tostring(err):gsub('^.-(E%d+:)', '%1')),
    vim.fn.undotree().seq_last, #vim.fn.undotree().entries)
end
for length = 0, size - 1 do
  try('cut ' .. length, length == 0 and vim.fn.list2blob({}) or vim.fn.slice(bytes, 0, length))
end
try('whole', bytes)
vim.fn.writefile(vim.split(table.concat(out, '\n'), '\n'), vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def start(binary: Path, home: Path, script: Path, **extra: str) -> None:
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
        env=editor_env(binary, home, **extra),
        cwd=home, timeout=120, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def run(binary: Path, tmp: Path, undo: Path, text: bytes, tag: str) -> list[str]:
    home = tmp / tag
    home.mkdir()
    (home / "a.txt").write_bytes(text)
    probe, out = home / "probe.lua", home / "out"
    probe.write_text(PROBE, encoding="utf-8")
    start(binary, home, probe, PARITY_OUT=str(out), UNDO_FILE=str(undo))
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d).resolve()
        made = tmp / "made"
        made.mkdir()
        (made / "write.vim").write_text(WRITER, encoding="utf-8")
        start(ORACLE, made, made / "write.vim")
        undo = next(made.glob(".a.txt.un~"))
        text = (made / "a.txt").read_bytes()
        got, want = (run(binary, tmp, undo, text, tag) for tag, binary in (("rvi", rvi), ("nvim", ORACLE)))
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 500 or not want[-1].startswith("whole: true"):
        bad.append((f"{len(got)} lines, last {got[-1]}", f"{len(want)} lines, last {want[-1]}"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"truncated_undofile_message_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
