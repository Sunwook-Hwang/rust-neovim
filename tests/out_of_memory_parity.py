#!/usr/bin/env python3
"""An allocation that cannot be made ends rvim as it ends nvim: E41, the files preserved, exit code 1.

rvim aborted, and the unsaved text was in no swap file: a size that overflows is a panic in Vec
("capacity overflow"), and one the allocator refuses ended in the abort of the Rust runtime. Where the
caller of the allocation handles the failure, or nvim checks the size first, there is an error message
and the editor goes on.

Every size here is refused before any memory is used.
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

NARROW = "vsplit | vertical resize 1 | setlocal foldcolumn=1 | "
FATAL = [
    'call len(repeat("ab", 9223372036854775807))',
    'call len(repeat("ab", 4611686018427387904))',
    'call len(repeat("ab", 288230376151711744))',
    'call len(repeat("a", 9223372036854775807))',
    'call len(repeat(" ", 281474976710656))',
    'try | call len(repeat("ab", 9223372036854775807)) | catch | endtry',
    'autocmd VimLeave * call writefile(["left"], "left")\ncall len(repeat("ab", 9223372036854775807))',
    'autocmd VimLeave * call len(repeat("ab", 9223372036854775807))\ncall len(repeat("ab", 9223372036854775807))',
    'function F(...)\n  call len(repeat(" ", 281474976710656))\nendfunction\ncall timer_start(1, "F")\nsleep 200m',
    'lua vim.fn["repeat"]("ab", 2^62)',
    'lua vim.uv.new_timer():start(1, 0, vim.schedule_wrap(function() vim.fn["repeat"](" ", 2^48) end))\nsleep 200m',
    'call append(0, repeat([repeat("x", 60)], 3)) | set showbreak=NONE\n1\n' + NARROW + 'execute "normal! \\<C-v>j$cX\\<Esc>"',
    'call writefile(0z0400CF000400000000000000, "x.shada", "b") | rshada! x.shada',
    'call writefile(0z0400CF400000000000000000, "x.shada", "b") | rshada! x.shada',
]  # fmt: skip
CONTINUES = [
    'echo len(repeat("abc", 9223372036854775807))',
    'echo len(repeat(0z0011, 4611686018427387904))',
    'echo len(repeat(0z01, 4294967296))',
    'echo printf("%9223372036854775807d", 1)',
    'echo printf("%2147483647d", 1)',
    'echo printf("%.2147483647f", 1.5)',
    'echo printf("%-*s", 2147483647, "x")',
    'let @a = repeat("x", 1000)\nnormal! 2147483647"ap',
    'call setreg("a", repeat("x", 1000), "b")\nnormal! 2147483647"ap',
    'lua print(pcall(string.rep, "ab", 2^46))',
    'lua print(pcall(vim.text.indent, 2^46, "ab"))',
    'lua print(pcall(vim.uv.fs_read, vim.uv.fs_open("f.txt", "r", 0), 2^48))',
    'lua print(pcall(vim.mpack.decode, "\\219\\255\\255\\255\\255abc"))',
    'echo msgpackparse(0zdbffffffff616263)',
    'call writefile(0z0400CF800000000000000000, "x.shada", "b") | rshada! x.shada',
]


def run(binary: str, script: str) -> tuple[object, ...]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "swap").mkdir()
        (home / "f.txt").write_text("one\n")
        (home / "t.vim").write_text(script + "\n")
        try:
            done = subprocess.run(
                [binary, "--clean", "-i", "NONE", "--headless", "--cmd", f"set directory={home}/swap//",
                 "-c", "call setline(1, repeat(['UNSAVED WORK'], 3))", "-S", "t.vim", "-c", "echo 'goes on'", "-c", "qa!", "f.txt"],
                cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
            )  # fmt: skip
        except subprocess.TimeoutExpired:
            return ("the editor hangs",)
        kept = any(b"UNSAVED WORK" in swap.read_bytes() for swap in (home / "swap").iterdir())
        text = done.stderr.decode(errors="replace").replace(str(home), "~")
        return done.returncode, kept, (home / "left").exists(), text


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    scripts = FATAL + CONTINUES
    with ThreadPoolExecutor(3) as pool:
        got = list(pool.map(lambda script: run(rvim, script), scripts))
        want = list(pool.map(lambda script: run(str(oracle_path()), script), scripts))
    failures = 0
    for script, ours, theirs in zip(scripts, got, want):
        ends = theirs[0] in (1, 2) and "E41: Out of memory!" in theirs[-1]
        assert ends == (script in FATAL), f"nvim changed: {script}: {theirs}"
        if ours != theirs:
            failures += 1
            print(f"FAIL {script!r}\n  rvim {ours}\n  nvim {theirs}")
    print(f"allocations that cannot be made: {len(scripts)} scripts, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
