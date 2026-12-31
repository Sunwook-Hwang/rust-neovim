#!/usr/bin/env python3
"""Check Unicode 17 width and editing boundaries against Neovim 0.12.6."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
PROBE = """
local api, fn = vim.api, vim.fn
local function probe(width_char, tail)
  local text = 'A' .. fn.nr2char(tail)
  api.nvim_buf_set_lines(0, 0, -1, false, {text .. 'B'})
  vim.cmd('normal! gg0x')
  return {fn.strdisplaywidth(fn.nr2char(width_char)), fn.strchars(text, 1), fn.str2list(fn.getline(1), 1)}
end
io.write(vim.json.encode({
  unicode18 = probe(0x1F6D9, 0x1ADE),
  existing = probe(0x1F600, 0x0301),
}) .. '\\n')
"""


def run(binary: Path, runtime: Path | None, script: Path) -> dict:
    env = editor_env(str(binary.resolve()))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0, f"{binary}: {result.stdout}\n{result.stderr}"
    return json.loads(result.stdout)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim")
    expected = {"unicode18": [1, 2, [0x1ADE, 66]], "existing": [2, 1, [66]]}
    with TemporaryDirectory(prefix="unicode-baseline-") as tmp:
        script = Path(tmp) / "probe.lua"
        script.write_text(PROBE, encoding="utf-8")
        if ORACLE.is_file():
            version = subprocess.check_output([str(ORACLE), "--version"], text=True).splitlines()[0]
            assert version == "NVIM v0.12.6", f"unexpected oracle {version} at {ORACLE}"
            want = run(ORACLE, None, script)
            assert want == expected, f"Neovim 0.12.6: {want} != {expected}"
        else:
            print(f"unicode_baseline_parity: oracle unavailable at {ORACLE}; checking fixed expectations")
        got = run(binary, ROOT / "runtime", script)
        assert got == expected, f"rvim Unicode baseline: {got} != {expected}"
    print("unicode_baseline_parity: Unicode 17 width and deletion PASS")


if __name__ == "__main__":
    main()
