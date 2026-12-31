#!/usr/bin/env python3
"""Functional findings #84, #85 and #86: behaviour that Neovim v0.12.6 fixed in runtime/.

Each case drives the binary with real keys over --listen/--remote-send (so mode
changes fire ModeChanged as typed keys do) and uses the repo's runtime/.

  #84  Insert-mode <Esc> ends a vim.snippet session (snippet.lua ModeChanged autocmd).
  #85  #has-parent? on the root node is false, not a Lua error (treesitter/query.lua).
  #86  conceal in an injected markdown block counts toward nvim_win_text_height
       (treesitter/highlighter.lua parses the row range end-exclusive).

Usage: runtime_v0126_parity.py BINARY
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path

RUNTIME = Path(__file__).resolve().parents[1] / "runtime"

CASES = {
    "#84 snippet <Esc>": (
        ["i<Cmd>lua vim.snippet.expand('local $1 = ${2:value}')<CR>", "<Esc>"],
        "string([mode(), luaeval('vim.snippet.active()'), getline(1), v:errmsg])",
        "['n', v:false, 'local  = value', '']",
    ),
    "#85 has-parent? root": (
        ["<Cmd>lua local p = vim.treesitter.get_string_parser('local x = 1', 'lua');"
         " local q = vim.treesitter.query.parse('lua', [[((chunk) @root (#has-parent? @root \"chunk\"))]]);"
         " local n = 0; for _ in q:iter_captures(p:parse()[1]:root(), 'local x = 1') do n = n + 1 end;"
         " vim.g.case_result = n<CR>"],
        "string([get(g:, 'case_result', -1), v:errmsg])",
        "[0, '']",
    ),
    "#86 injected conceal height": (
        ["<Cmd>lua vim.wo.conceallevel = 3; vim.api.nvim_buf_set_lines(0, 0, -1, false,"
         " {'filler', '~~~markdown', '```lua', 'print(1)', '```', '~~~', 'tail'});"
         " vim.treesitter.start(0, 'markdown');"
         " vim.g.case_result = vim.api.nvim_win_text_height(0, {}).all<CR>"],
        "string([get(g:, 'case_result', -1), v:errmsg])",
        "[3, '']",
    ),
}


def run_case(binary: str, keys: list[str], probe: str, done: Callable[[str], bool]) -> str:
    """The value of `probe` after `keys`: the first one `done` accepts, or the last one seen."""
    with tempfile.TemporaryDirectory(prefix="rvi-v0126-") as tmp:
        sock = f"{tmp}/sock"
        env = dict(os.environ, NVIM_APPNAME="rvi-v0126", VIMRUNTIME=str(RUNTIME),
                   XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        server = subprocess.Popen(
            [binary, "--headless", "--clean", "-i", "NONE", "-n", "--listen", sock],
            env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        try:
            deadline = time.monotonic() + 60
            while not Path(sock).exists():
                assert time.monotonic() < deadline and server.poll() is None, "server did not listen"
                time.sleep(0.02)

            def client(*args: str) -> str:
                return subprocess.run([binary, "--server", sock, *args], env=env, check=True,
                                      stdin=subprocess.DEVNULL, capture_output=True, text=True,
                                      timeout=60).stdout

            for chunk in keys:
                client("--remote-send", chunk)
            # The keys are typeahead and some effects are vim.schedule()d: nothing says when the
            # last one is in, so ask until the answer is there.
            deadline = time.monotonic() + 30
            while not done(value := client("--remote-expr", probe)) and time.monotonic() < deadline:
                time.sleep(0.02)
            return value
        finally:
            server.kill()
            server.wait()


def main() -> int:
    binary = str(Path(sys.argv[1]).resolve())
    failures = []
    for name, (keys, probe, expected) in CASES.items():
        got = run_case(binary, keys, probe, lambda value: value == expected)
        if got != expected:
            failures.append(f"{name}: expected {expected} got {got}")
    if failures:
        print("runtime_v0126_parity: FAIL\n  " + "\n  ".join(failures))
        return 1
    print(f"runtime_v0126_parity: {len(CASES)} Neovim v0.12.6 runtime fixes hold (#84 #85 #86)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
