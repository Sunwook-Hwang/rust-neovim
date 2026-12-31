#!/usr/bin/env python3
# mode: lua_only
"""Multibyte snippet expansion and navigation match Neovim 0.12.6."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

RUNTIME = Path(__file__).resolve().parents[1] / "runtime"

PROBE = r"""
local module = 'vim.lsp._snippet_grammar'
local snippet = vim.snippet
assert(package.loaded[module], 'loading vim.snippet did not load the grammar')
assert(not snippet.active({ direction = 1 }))
snippet.jump(1)
snippet.stop()
snippet.expand('${1:한글} $1 ${2:end}$0')
assert(snippet.active())
local output = { vim.api.nvim_get_current_line(), vim.api.nvim_win_get_cursor(0) }
snippet.jump(1)
output[3] = vim.api.nvim_win_get_cursor(0)
snippet.jump(1)
output[4] = vim.api.nvim_win_get_cursor(0)
output[5] = snippet.active()
assert(output[1] == '한글 한글 end' and output[5] == false, vim.inspect(output))
io.write(vim.json.encode(output), '\n')
"""


def main():
    candidate = Path(sys.argv[1]).resolve()
    oracle = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
    with tempfile.TemporaryDirectory(prefix="rvi-snippet-navigation-") as temp:
        script = Path(temp) / "probe.lua"
        script.write_text(PROBE, encoding="utf-8")

        def run(binary, use_repo_runtime):
            env = dict(os.environ, NVIM_APPNAME="nvim", XDG_STATE_HOME=str(Path(temp, "state")))
            if use_repo_runtime:
                env["VIMRUNTIME"] = str(RUNTIME)
            else:
                env.pop("VIMRUNTIME", None)
            result = subprocess.run(
                [binary, "--headless", "-u", "NONE", "-i", "NONE", "-l", script],
                env=env, capture_output=True, text=True, timeout=10,
            )
            assert result.returncode == 0 and not result.stderr, result.stderr or result.stdout
            return result.stdout

        current = run(candidate, True)
        if oracle.is_file() and candidate != oracle.resolve():
            expected = run(oracle, False)
            assert current == expected, (current, expected)
    print("snippet_navigation_parity: snippet text and navigation match")


if __name__ == "__main__":
    main()
