#!/usr/bin/env python3
"""Snippet expansion and inline previews use the grammar bound at module load."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

RUNTIME = Path(__file__).resolve().parents[1] / "runtime"
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local api = vim.api
local module = 'vim.lsp._snippet_grammar'
local grammar = vim.lsp._snippet_grammar
local snippet = require('vim.snippet')
local inline_hits, snippet_hits = 0, 0

api.nvim_set_current_line('tail')
vim.lsp._snippet_grammar = setmetatable({
  parse = function()
    snippet_hits = snippet_hits + 1
    return grammar.parse('${1:다른 문구}$0')
  end,
}, { __index = grammar })
local ok = pcall(snippet.expand, '${1:한글 é}$0')
vim.lsp._snippet_grammar = grammar
local active = snippet.active()
local expansion = { ok, snippet_hits, api.nvim_get_current_line(), active }
snippet.stop()

require('vim.lsp.inline_completion')
package.loaded[module] = {
  parse = function()
    inline_hits = inline_hits + 1
    return grammar.parse('${1:replaced preview}$0')
  end,
}
api.nvim_set_current_line('')
api.nvim_win_set_cursor(0, { 1, 0 })
local capability = require('vim.lsp._capability').all.inline_completion
local bufnr = api.nvim_get_current_buf()
local completor = setmetatable({
  bufnr = bufnr,
  current = { insert_text = { kind = 'snippet', value = '${1:원래 é}\n${0:끝}' } },
}, capability)
completor:show()
package.loaded[module] = grammar
local ns = api.nvim_get_namespaces()['nvim.lsp.inline_completion']
local marks = api.nvim_buf_get_extmarks(bufnr, ns, 0, -1, { details = true })
local ghost = marks[1][4]
local continuation = (ghost.virt_lines or {})[1]
local preview = { inline_hits, ghost.virt_text[1][1], continuation and continuation[1][1] }
io.stdout:write(vim.json.encode({ expansion, preview }))
"""

EXPECTED = [[True, 0, "한글 étail", True], [0, "원래 é", "끝"]]


def check(binary: Path, runtime: Path | None) -> None:
    env = os.environ.copy()
    env.pop("VIMRUNTIME", None)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="snippet-grammar-binding-") as tmp:
        env["XDG_STATE_HOME"] = str(Path(tmp, "state"))
        probe = Path(tmp, "probe.lua")
        probe.write_text(PROBE, encoding="utf-8")
        run = subprocess.run(
            [binary, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-l", probe],
            env=env, cwd=tmp, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=20,
        )
    if run.returncode:
        raise SystemExit(f"{binary} exited {run.returncode}: {run.stderr}")
    got = json.loads(run.stdout)
    if got != EXPECTED:
        raise SystemExit(f"{binary}: expected {EXPECTED!r}, got {got!r}")
    print(f"[OK] {binary}: snippet expansion and preview keep their module-load grammar")


if __name__ == "__main__":
    if ORACLE.is_file():
        check(ORACLE, None)
    check(Path(sys.argv[1]).resolve(), RUNTIME)
