#!/usr/bin/env python3
"""Every abbreviation of every command modifier, and the blanks that end an argument, are read as in nvim.

A modifier is looked up by its first letter; an abbreviation that is too short is a command, and one with
a letter too many is not known. Each text is parsed (`nvim_parse_cmd`) and, when it is
harmless, run; the error texts are compared too.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

MODIFIERS = """aboveleft belowright botright browse confirm filter hide horizontal keepalt keepjumps keepmarks
keeppatterns leftabove lockmarks noautocmd noswapfile rightbelow sandbox silent tab topleft unsilent verbose
vertical""".split()
WORDS = sorted({name[:n] for name in MODIFIERS for n in range(1, len(name) + 1)} | {name + "x" for name in MODIFIERS})
LINES = [f"{word}{rest}" for word in WORDS for rest in (" T a", "! T a", " /a/ T a", " keepalt T a", "1 T a", "")]
LINES += [f"{count}tab T a" for count in ("", "0", "1", "2", "9", "$", ".", "-", "+", "+2", "-2")]
LINES += [f"silent! {x}" for x in ("T a", "nosuch", "| T b", '" c')] + ["'<,'>T a", "'<,'>silent T a", "1silent T a", ":: T a"]
LINES += [f"T {arg}{end}" for arg in ("", "a", "a b", "a\\", "a\x16", "\\") for end in ("", " ", "\t ", "  ", " | T c", "  |T c")]
# A command that only starts like a modifier.
LINES += ["let g:log += [1]", "lockvar g:x", "left", "sil", "keep", "ver", "ta", "tabs", "hi", "fil", "no x y", "a", "b", "conf"]
RUNNER = r"""
local lines = vim.json.decode(io.open('lines'):read('*a'))
vim.cmd('command! -bar -nargs=* -range=0 T let g:log += [[<q-args>, <q-mods>, <count>]]')
local out = {}
for _, line in ipairs(lines) do
  vim.g.log = {}
  local ok, parsed = pcall(vim.api.nvim_parse_cmd, line, {})
  local ran, result
  -- Not the commands that read their lines from the user, like :append.
  if not ok or vim.tbl_contains({ 'T', 'let', 'lockvar', 'left', '' }, parsed.cmd) then
    ran, result = pcall(vim.api.nvim_exec2, line, { output = true })
  end
  out[#out + 1] = { line, ok, parsed, ran or false, result or '', vim.g.log, vim.fn.tabpagenr('$'), vim.fn.winnr('$') }
  vim.cmd('silent! only! | silent! tabonly!')
end
io.open('out', 'w'):write(vim.json.encode(out))
vim.cmd('qa!')
"""


def run(binary: str) -> list[object]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "lines").write_text(json.dumps(LINES))
        (home / "r.lua").write_text(RUNNER)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "r.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return json.loads(out.read_text().replace(str(home), "<home>"))


def main() -> int:
    want, got = run(str(oracle_path())), run(str(Path(sys.argv[1]).resolve()))
    assert len(want) == len(got) == len(LINES)
    assert sum(bool(row[3]) for row in want) > 300 and sum(not row[3] for row in want) > 300
    bad = [(w, g) for w, g in zip(want, got, strict=True) if w != g]
    for w, g in bad[:10]:
        print(f"FAIL {w[0]!r}\n  rvim {g[1:]}\n  nvim {w[1:]}")
    print(f"command modifiers: {len(LINES)} lines, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
