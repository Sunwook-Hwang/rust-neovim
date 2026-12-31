"""Shared by the tests that edit, search or spell-check one very long line.

`compare` runs Lua functions in rvim and nvim and reports each result that differs. `scaling` checks
that the work of a command grows with the length of the line and not with its square: the retired
instructions at 400 kB against those at 100 kB, which do not depend on the load of the machine.
"""
# make-test: skip (module of the long-line tests, not a test)
from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _work_meter import LUA_WORK

# Work below this many instructions is noise from startup.
NOISE = 30_000_000
SHORT, LONG = 10_000, 40_000

PRELUDE = """
local function line(text, count)
  vim.cmd('silent! %bwipeout!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { text:rep(count) })
  vim.fn.cursor(1, 1)
end
local function keys(text) vim.api.nvim_feedkeys(vim.keycode(text), 'ntx', false) end
local function lines() return vim.api.nvim_buf_get_lines(0, 0, -1, false) end
local function digest(value) return vim.fn.sha256(vim.inspect(value)) end
"""


def run(binary: str, script: str, *wrapper: str) -> subprocess.CompletedProcess[str]:
    with tempfile.TemporaryDirectory(prefix="long-line-") as directory:
        path = Path(directory) / "script.lua"
        path.write_text(PRELUDE + script, encoding="utf-8")
        done = subprocess.run(
            [*wrapper, binary, "--clean", "--headless", "-n", "-c", f"luafile {path}", "-c", "cquit"],
            env=editor_env(binary, OUT=f"{directory}/out.json"), capture_output=True, text=True,
            timeout=600, stdin=subprocess.DEVNULL, check=False)
        if done.returncode:
            raise SystemExit(f"FAIL: {binary} exits {done.returncode}: {done.stderr[-600:]}")
        out = Path(directory) / "out.json"
        done.stdout = out.read_text(encoding="utf-8", errors="surrogateescape") if out.exists() else ""
        return done


def compare(binary: str, oracle: str, matrix: str) -> int:
    """Runs `matrix`, which fills the table `result`, in both editors; returns how many rows differ."""
    script = f"""local result = {{}}
{matrix}
local out = io.open(vim.env.OUT, 'w') out:write(vim.json.encode(result)) out:close()
vim.cmd('qa!')"""
    expected, actual = (json.loads(run(editor, script).stdout) for editor in (oracle, binary))
    different = [key for key in expected if actual.get(key) != expected[key]]
    for key in different[:12]:
        print(f"FAIL {key}\n  nvim: {str(expected[key])[:300]!a}\n  rvim: {str(actual.get(key))[:300]!a}")
    print(f"{len(expected) - len(different)}/{len(expected)} rows equal nvim")
    return len(different)


def instructions(binary: str, script: str, setup: str = "") -> int:
    """Instructions the editor retires for the Lua code `script` alone, after `setup`.

    The editor reads its own counter around `script`. The count of the whole process would add startup
    and exit, which differ by millions between two runs on a busy machine.
    """
    done = run(binary, f"""{LUA_WORK}
{setup}
local before = work()
do
{script}
end
local after = work()
local out = io.open(vim.env.OUT, 'w') out:write(('%d'):format((after - before) * 1e6)) out:close()
vim.cmd('qa!')""")
    return int(done.stdout)


def scaling(binary: str, commands: dict[str, str]) -> int:
    """Runs each of `commands` with `count` text units in the line; returns how many grow too fast."""
    failures, startup = 0, instructions(binary, "line('ab (c) d; ', 1)")
    for name, script in commands.items():
        short, long = (instructions(binary, f"local count = {count}\n{script}") - startup
                       for count in (SHORT, LONG))
        growth = long / max(short, NOISE)
        print(f"{name}: 4 times the line, {growth:.1f} times the instructions")
        failures += growth > 6
    return failures


def main(description: str | None, matrix: str, commands: dict[str, str]) -> int:
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), 0
    if oracle:
        failures += compare(binary, oracle, matrix)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    if sys.platform == "darwin":
        failures += scaling(binary, commands)
    print("FAIL" if failures else "PASS")
    return bool(failures)
