#!/usr/bin/env python3
"""Edits go on after the swap file was written: no text comes back from it, none is lost.

The store of a large file writes blocks to the swap file that look like the block tree of a small
one. A line that is read from there has the text of the last `:preserve`, and the next edit builds
on it. Programs of random edits, undo and redo run with the swap file on and `:preserve`, 'updatecount'
or `:w` anywhere between two steps, for one long line, some long lines and many lines, in the large-file
store and in blocks. The text, the byte offsets and the cursor are looked at only after some steps, for
a look flushes the edited line. Then the text on disk after `:w`, and what `:recover` gives after the
editor is killed. All of it must be that of nvim 0.12.6.
Usage: large_file_swap_image_parity.py [rvim-binary [name of a case]]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
MOST_MEMORY = 2 << 20  # KiB

SHAPES = {
    "one line": b"[" + b"1234567," * 12_000 + b"0]\n",
    "long lines": b"".join(b"%d " % i + b"some words " * 900 + b"\n" for i in range(12)),
    "many lines": b"".join(b"line %05d %s\n" % (i, b"x" * (i % 60)) for i in range(4_000)),
}
# The steps of the report: an edit before, between and after two `:preserve` of a file of 17 MB.
REPORTED = [
    ["normal! 0xx"], ["silent preserve"], ["normal! iABC"], ["silent preserve"], ["normal! 0x"], ["look"],
    ["silent undo"], ["silent preserve"], ["silent undo"], ["look"], ["silent redo"], ["normal! 0iZ"], ["look"],
]
SHORTENED = [
    ["11,$delete _"], ["call setline(5, 'one')"], ["silent preserve"], ["call setline(5, 'two')"],
    ["call setline(2, 'second')"], ["call append(0, ['NEW A', 'NEW B'])"], ["look"], ["silent preserve"],
    ["normal! gg2ddJ"], ["look"], ["silent undo"], ["normal! 3GAend"], ["look"],
]
# A read after `:preserve` brought the old root of the image back, and a new swap file got it for its root.
RENEWED = [
    ["call setline(7, 'one')"], ["silent preserve"], ["call getline(1)"], ["set noswapfile"], ["set swapfile"],
    ["call setline(3000, 'two')"], ["100,1100delete _"], ["silent preserve"], ["look"],
]

DRIVER = r"""
local case = vim.json.decode(io.open('case.json'):read('*a'))
local fn, api, seen = vim.fn, vim.api, {}
local state = case.seed
local function random(n) state = (state * 1103515245 + 12345) % 2147483648; return math.floor(state / 65536) % n + 1 end
local function look(name)
  local lines = api.nvim_buf_get_lines(0, 0, -1, true)
  local last = #lines
  seen[#seen + 1] = { name, last, fn.sha256(table.concat(lines, '\n')), fn.line2byte(last + 1), fn.line2byte(math.ceil(last / 2)),
    api.nvim_win_get_cursor(0), fn.changenr(), vim.bo.modified, lines[1]:sub(1, 30), lines[last]:sub(1, 30) }
end
local function line() local last = fn.line('$'); return random(3) == 1 and math.min(random(12), last) or random(last) end
local function text() return ('t%d'):format(random(999)) .. ('w '):rep(random(4) == 1 and random(3000) or random(20)) end
local steps = {
  function() return ('normal! %dG0%dx'):format(line(), random(5)) end,
  function() return ('normal! %dG$%dX'):format(line(), random(5)) end,
  function() return ('normal! %dGI%s'):format(line(), text()) end,
  function() return ('normal! %dGA%s'):format(line(), text()) end,
  function() return ('normal! %d|i%s'):format(random(500), text()) end,
  function() return ('normal! %d|r#'):format(random(90)) end,
  function() return ('normal! %dGo%s'):format(line(), text()) end,
  function() return ('normal! %dG%ddd'):format(line(), random(3)) end,
  function() return ('normal! %dGyyP'):format(line()) end,
  function() return ('normal! %dG%dJ'):format(line(), random(4)) end,
  function() return ("call setline(%d, '%s')"):format(line(), text()) end,
  function() return ("call append(%d, ['%s', '', '%s'])"):format(line() - 1, text(), text()) end,
  function() return ([[silent! %ds/[a-z1-3]\+/<&>/g]]):format(line()) end,
  function() return ([[silent! %ds/ /\r/]]):format(line()) end,
  function() return ('silent! g/%d/s/$/ %s/'):format(random(99), text()) end,
  function() return ('silent %dmove %d'):format(line(), line()) end,
  function() return ('silent %dcopy %d'):format(line(), line()) end,
  function() local first = line(); return ('silent %d,%ddelete _'):format(first, math.min(first + random(40), fn.line('$'))) end,
  function() return ('call getline(%d)'):format(line()) end,
  function() return 'silent! undo' end,
  function() return 'silent! undo' end,
  function() return 'silent! redo' end,
  function() return ('silent! earlier %d'):format(random(4)) end,
  function() return ('silent! later %d'):format(random(4)) end,
  function() return 'enew | call setline(1, "other") | buffer 1' end,
}
local syncs = { 'silent preserve', 'silent preserve', 'silent preserve', 'set updatecount=1 | exe "normal! ix" | set updatecount=200', 'silent write',
  'set noswapfile | set swapfile' }
vim.o.hidden = true
vim.cmd('edit f')
look('open')
local said = {}
local function run(command)
  said[#said + 1] = command:sub(1, 60)
  if command == 'look' then return look(#said) end
  local ok, message = pcall(vim.cmd, command)
  if not ok then said[#said] = said[#said] .. ' ! ' .. message:sub(1, 200) end
end
for _, step in ipairs(case.steps) do run(step[1]) end
for _ = 1, case.count do
  run(random(4) == 1 and syncs[random(#syncs)] or steps[random(#steps)]())
  if random(3) == 1 then look(#said) end
end
look('end')
vim.cmd('silent write! written')
if case.recover then vim.cmd('silent preserve') end
look('written')
fn.writefile({ vim.json.encode({ seen = seen, said = said }) }, 'report.json')
fn.writefile(api.nvim_buf_get_lines(0, 0, -1, true), 'truth')
fn.writefile({}, 'ready')
"""

RECOVER = "silent! recover f | call writefile(getline(1, '$'), 'recovered') | qall!"


def finish(editor: subprocess.Popen, name: str, done: Path | None = None) -> str:
    """Waits until the editor has ended or `done` is there, and ends it. Says what went wrong."""
    end = time.monotonic() + 120
    try:
        while editor.poll() is None:
            if done and done.exists():
                return ""
            size = subprocess.run(["ps", "-o", "rss=", "-p", str(editor.pid)], capture_output=True, text=True, check=False)
            if int(size.stdout.strip() or 0) > MOST_MEMORY:
                return f"{name} needs more than 2 GB"
            if time.monotonic() > end:
                return f"{name} is not done after 120 s"
            time.sleep(0.05)
        return f"{name} ended with {editor.returncode}" if done or editor.returncode else ""
    finally:
        editor.kill()
        editor.wait()


def run(binary: Path, case: dict, home: Path) -> dict:
    (home / "swap").mkdir(parents=True)
    (home / "f").write_bytes(case["text"])
    (home / "driver.lua").write_text(DRIVER)
    (home / "case.json").write_text(json.dumps({key: case[key] for key in ("seed", "steps", "count", "recover")}))
    env = editor_env(binary, home)
    if case["threshold"]:
        env["RVIM_LARGE_FILE_THRESHOLD"] = str(case["threshold"])
    command = [str(binary), "--clean", "-i", "NONE", "--headless", "--cmd", f"set directory={home}/swap// updatetime=60000"]
    errors = home / "errors"
    problems = []
    for arguments, done in ((["-S", "driver.lua"], home / "ready"), (["-c", RECOVER], None)):
        if done is None and not case["recover"]:
            break
        with errors.open("ab") as output:
            editor = subprocess.Popen([*command, *arguments], cwd=home, env=env, stdin=subprocess.DEVNULL,
                                      stdout=output, stderr=output)
            problems.append(finish(editor, binary.name, done))
    result = {"problems": [problem for problem in problems if problem]}
    if result["problems"]:
        result["problems"].append(errors.read_text(errors="replace")[-600:])
    report = home / "report.json"
    result |= json.loads(report.read_text()) if report.exists() else {"seen": [], "said": []}
    for name in ("written", "truth", "recovered"):
        result[name] = (home / name).read_bytes() if (home / name).exists() else None
    return result


def check(binary: Path, case: dict, home: Path) -> list[str]:
    nvim, rvim = run(ORACLE, case, home / "nvim"), run(binary, case, home / "rvim")
    problems = nvim["problems"] + rvim["problems"]
    for want, got in zip(nvim["seen"], rvim["seen"]):
        if want != got:
            at = got[0] if isinstance(got[0], int) else len(rvim["said"])
            problems.append(f"after {rvim['said'][max(0, at - 8):at]}\n  nvim {want}\n  rvim {got}")
            break
    if nvim["said"] != rvim["said"]:
        problems.append(next(f"nvim {a!r}, rvim {b!r}" for a, b in zip(nvim["said"], rvim["said"]) if a != b))
    if nvim["written"] != rvim["written"] or not rvim["written"]:
        problems.append("the written file is another one")
    if case["recover"] and rvim["recovered"] != rvim["truth"]:
        problems.append("`:recover` does not give the text that was there")
    return problems


def all_cases() -> list[tuple[str, dict]]:
    whole = {"seed": 1, "count": 0, "recover": True}
    cases = [
        ("reported, 17 MB", {**whole, "text": b'{"a":[' + b"1234567," * 2_200_000 + b"0]}\n", "steps": REPORTED, "threshold": 0}),
        ("shortened", {**whole, "text": SHAPES["many lines"], "steps": SHORTENED, "threshold": 65_536}),
        ("new swap file", {**whole, "text": SHAPES["many lines"], "steps": RENEWED, "threshold": 65_536}),
    ]
    for shape, text in SHAPES.items():
        for threshold in (65_536, 0):
            for seed in range(1, 7):
                name = f"{shape}, {'store' if threshold else 'blocks'}, {seed}"
                case = {"seed": seed * 7919, "count": 60, "recover": True, "text": text, "steps": [], "threshold": threshold}
                cases.append((name, case))
    return cases


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    only = sys.argv[2] if len(sys.argv) > 2 else ""
    cases = [(name, case) for name, case in all_cases() if only in name]
    failed = 0
    with tempfile.TemporaryDirectory(prefix="swap-image-") as scratch, ThreadPoolExecutor(2) as pool:
        jobs = [pool.submit(check, binary, case, Path(scratch) / str(i)) for i, (_, case) in enumerate(cases)]
        for (name, _), job in zip(cases, jobs):
            problems = job.result()
            failed += bool(problems)
            for problem in problems:
                print(f"FAIL {name}: {problem}")
    print(f"large_file_swap_image_parity: {len(cases) - failed}/{len(cases)} passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
