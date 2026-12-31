"""Asks rvim and the nvim 0.12.6 oracle the cases of a Lua script and compares what they put down.

A script has functions `C.<case>`, or names of cases behind `-- cases:`, each run in an editor of its own after its start files, and may have
`E.<case>`, which runs before them, as the first line of an init.lua does. `put(...)` writes one line of the
answer; what the editor says on stderr belongs to the answer too.
"""
# make-test: skip import-only helper exercised by the parity tests

from __future__ import annotations

import difflib
import re
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory
from _same_answers import _watched

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "tests/fixtures/lua_files"

BEFORE = r"""
C, E = {}, {}
local answer = assert(io.open('answer', 'a'))
function put(...)
  local t = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    t[i] = type(v) == 'string' and v or vim.inspect(v)
  end
  answer:write((table.concat(t, ' '):gsub('\n', '\\n')), '\n')
  answer:flush()
end
dofile('script.lua')
if E[vim.env.CASE] then E[vim.env.CASE]() end
"""
AFTER = r"""
local ok, e = xpcall(C[vim.env.CASE], function(e) return tostring(e) end)
if not ok then put('CASE ERROR', e) end
vim.cmd('qa!')
"""


def _plain(line: str) -> str:
    """`line` without what differs between two installs: the folder of the runtime, whole or cut by LuaJIT, and
    addresses."""
    # Lua cuts the front off a long path, and an installed runtime can have another name.
    line = re.sub(r"(?:\.\.\.|/)[^\s:'\"<>]*?/lua/vim/", "<rt>/lua/vim/", line)
    line = re.sub(r"\.\.\.[^\s:'\"<>]*?/runtime/", "<rt>/", line)
    line = re.sub(r"/[^\s:'\"<>]*?/runtime/", "<rt>/", line)
    line = re.sub(r"vim/diagnostic\.lua:\d+", "vim/diagnostic.lua", line)  # has lines of its own
    return re.sub(r"0x[0-9a-f]+", "0x", line)


def _ask(binary: Path, script: Path, case: str) -> list[str]:
    with same_directory() as work:
        home = work / "home"
        home.mkdir()
        (home / "before.lua").write_text(BEFORE, encoding="utf-8")
        (home / "after.lua").write_text(AFTER, encoding="utf-8")
        (home / "script.lua").write_bytes(script.read_bytes())
        env = editor_env(binary, home, LANG="en_US.UTF-8", CASE=case, TMPDIR=str(home), XDG_RUNTIME_DIR=str(home))
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "--cmd", "luafile before.lua", "-c", "luafile after.lua"]
        status, said = _watched(command, 60, cwd=home, env=env)
        answer = home / "answer"
        text = answer.read_bytes().decode("utf-8", "backslashreplace") if answer.exists() else ""
        # The calls that led to an error are compared where a case asks for them.
        messages = [line for line in said.decode("utf-8", "backslashreplace").splitlines() if not line.startswith("\t")]
        return [_plain(line) for line in [*text.splitlines(), f"exit {status}", *messages]]


def _cases(text: str) -> list[str]:
    more = [name for line in re.findall(r"^-- cases: (.*)", text, re.M) for name in line.split()]
    return re.findall(r"^(?:function )?C\.(\w+)", text, re.M) + more


def compare(argv: list[str], names: list[str]) -> int:
    """The exit status of a test: 0 when both editors answer every case of the scripts `names` alike."""
    oracle = oracle_path()
    if oracle is None:
        print("SKIP: nvim 0.12.6 is not available")
        return 0
    binary = Path(argv[1] if len(argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    failed = 0
    for name in names:
        script = SCRIPTS / f"{name}.lua"
        cases = argv[2:] or _cases(script.read_text(encoding="utf-8"))
        for case in cases:
            nvim, rvim = _ask(Path(oracle), script, case), _ask(binary, script, case)
            if nvim == rvim:
                print(f"ok: {name} {case}, {len(nvim)} lines")
                continue
            failed += 1
            print(f"FAIL: {name} {case}")
            for line in list(difflib.unified_diff(nvim, rvim, "nvim", "rvim", lineterm="", n=0))[2:22]:
                print(f"  {line[:400]}")
            sys.stdout.flush()
    print(f"{failed} cases differ" if failed else "every case is as in nvim")
    return 1 if failed else 0
