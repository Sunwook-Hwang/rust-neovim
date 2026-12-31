#!/usr/bin/env python3
"""A text of 2 GiB never ends rvim with a signal (#670).

nvim keeps lengths in an `int`: a text of 2^31 bytes or more is out of memory there ("E41: Out of memory!",
exit code 1), or it crashes. rvim narrowed the length, found room enough in a buffer that had none, and
wrote behind it. Lua makes no string this long: that is a Lua error where a `pcall` can get it, and the
end of the editor with LuaJIT's message where none can, never an unwinding into frames that abort.

One editor runs at a time, and only while there is memory for it.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path

NEEDED = 6 << 30
OVER, LONGEST = 1 << 31, (1 << 31) - 1
# The length of g:s, and what is done with it. nvim crashes with those of the second list.
AS_NVIM = [
    (OVER, "let g:x = strlen(string(g:s))"),
    (OVER, "let g:x = strlen(json_encode(g:s))"),
    (OVER, "let g:x = luaeval('#_A', g:s)"),
    (OVER, "lua local ok, e = pcall(vim.api.nvim_eval, 'g:s') vim.g.x = tostring(ok) .. e"),
    (OVER, "lua local ok, e = pcall(vim.fn['repeat'], 'a', 2^31) vim.g.x = tostring(ok) .. e"),
    (LONGEST, "let g:x = strlen(g:s[1:])"),
]
# nvim crashes with this too, and rvim needs no `int` for it.
JOINED = (OVER, "let g:x = strlen(join([g:s, 'b'], ''))")
ENDS = [
    (OVER, "echo g:s"),
    (OVER, "call setline(1, g:s)"),
    (OVER, "call append(0, g:s)"),
    (OVER, "call nvim_buf_set_lines(0, 0, -1, 0, [g:s])"),
    (OVER, "call nvim_buf_set_text(0, 0, 0, 0, 0, [g:s])"),
    (OVER, "call nvim_set_current_line(g:s)"),
    (OVER, "let g:x = match(g:s, '$')"),
    (OVER, "let g:x = strlen(substitute(g:s, '$', 'c', ''))"),
    (OVER, "lua vim.api.nvim_create_autocmd('User', { callback = function() end }) "
           "vim.cmd('call nvim_exec_autocmds(\"User\", {\"data\": g:s})')"),
]  # fmt: skip

CASES = [*AS_NVIM, JOINED, *ENDS]


def free_memory() -> int:
    if sys.platform == "darwin":
        text = subprocess.run(["vm_stat"], capture_output=True, text=True, check=True).stdout
        size = int(re.search(r"page size of (\d+)", text)[1])
        return size * sum(int(re.search(rf"Pages {kind}:\s+(\d+)", text)[1]) for kind in ("free", "inactive", "speculative"))
    try:
        return int(re.search(r"MemAvailable:\s+(\d+)", Path("/proc/meminfo").read_text())[1]) << 10
    except (OSError, TypeError):
        return os.sysconf("SC_AVPHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")


def run(binary: str, size: int, command: str) -> tuple[int, str, str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.vim").write_text(
            f"let g:s = repeat('a', {size})\nlet g:x = ''\ntry\n{command}\ncatch\nlet g:x = v:exception\nendtry\n"
            "call writefile([json_encode(g:x)], 'out')\nqa!\n"
        )
        done = subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "--headless", "-S", "t.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=300,
        )  # fmt: skip
        last = re.findall(rb"E41: Out of memory!|PANIC: [^\r\n]*", done.stderr[-4000:])
        out = home / "out"
        return done.returncode, out.read_text() if out.exists() else "", last[-1].decode() if last else ""


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    failures = skipped = 0
    for size, command in CASES:
        deadline = time.monotonic() + 20  # the memory of the editor before this one comes back late
        while free_memory() < NEEDED and time.monotonic() < deadline:
            time.sleep(0.5)
        if free_memory() < NEEDED:
            skipped += 1
            continue
        ours = run(rvim, size, command)
        if (size, command) == JOINED:
            want = (0, f"{OVER + 1}\n", "")
        elif (size, command) in ENDS:
            text = "PANIC: unprotected error in call to Lua API (string length overflow)" if command.startswith("lua") else "E41: Out of memory!"
            want = (1, "", text)
        else:
            want = run(str(oracle_path()), size, command)
        if ours != want:
            failures += 1
            print(f"FAIL {size:#x} {command}\n  rvim {json.dumps(ours)[:300]}\n  want {json.dumps(want)[:300]}")
    if skipped:
        print(f"SKIP {skipped} cases: less than {NEEDED >> 30} GiB of memory is free")
    print(f"texts of 2 GiB: {len(CASES) - skipped} cases, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
