#!/usr/bin/env python3
"""A lost backing file must use upstream's idle swap flush sequence."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

LUA = r"""
vim.opt.directory = vim.fn.getcwd()
vim.opt.updatecount = 100000
vim.opt.updatetime = 50
vim.opt.fsync = true
vim.cmd.edit("lines.txt")
assert(vim.fn.line("$") == 10000)
local before = vim.api.nvim__stats().fsync
vim.api.nvim_buf_set_lines(0, 0, 1, false, {"modified"})
assert(vim.uv.fs_unlink(vim.api.nvim_buf_get_name(0)))
local function finish_after_idle()
  local after = vim.api.nvim__stats().fsync
  local swap = vim.fn.swapname(vim.api.nvim_get_current_buf())
  if after == before or swap == "" then
    vim.defer_fn(finish_after_idle, 100)
    return
  end
  vim.cmd.preserve()
  local explicit = vim.api.nvim__stats().fsync - after
  vim.fn.writefile({vim.json.encode({idle = after - before, explicit = explicit,
    swap = vim.uv.fs_stat(swap) ~= nil})}, "stats.json")
  vim.cmd("qa!")
end
vim.defer_fn(finish_after_idle, 200)
"""


def probe(binary: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory(prefix="swap-idle-") as tmp:
        root = Path(tmp)
        (root / "lines.txt").write_text(("a" * 120 + "\n") * 10000)
        (root / "probe.lua").write_text(LUA)
        env = editor_env(binary)
        env["NVIM_LOG_FILE"] = str(root / "editor.log")
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        result = subprocess.run(
            [binary, "--headless", "-u", "NONE", "-i", "NONE", "-S", "probe.lua"],
            cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True,
            timeout=15,
        )
        output = root / "stats.json"
        if result.returncode or not output.is_file():
            raise SystemExit(f"{binary}: no idle result ({result.returncode}): {result.stderr}")
        return json.loads(output.read_text())


if __name__ == "__main__":
    oracle = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
    expected = {"idle": 3, "explicit": 1, "swap": True}
    if oracle.is_file():
        reference = probe(oracle, None)
        assert reference == expected, (oracle, reference, expected)
    binary = Path(sys.argv[1]).resolve()
    observed = probe(binary, Path(__file__).resolve().parents[1] / "runtime")
    assert observed == expected, (binary, observed, expected)
    print("swap_idle_preserve_parity: idle and explicit swap flush counts match")
