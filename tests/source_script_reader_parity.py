#!/usr/bin/env python3
"""Compare :source long lines, continued lines, heredocs, and EOF with Neovim."""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env

LONG = "x" * 900
SCRIPT = (
    "let g:n = 0\n"
    + "let g:n += 1\n" * 300
    + f"let g:long = '{LONG}'\n"
    + "let g:cont = [1,\n      \\ 2,\n      \\ 3]\n"
    + "let g:here =<< END\nalpha\n  beta\nEND\n"
    + 'let g:ctrlv = "a\x16\nb"\n'
    + "let g:last = 'tail'"
)
# A script that says what its lines, its encoding and its place in the table of scripts are.
MORE = (
    b"\xef\xbb\xbflet g:m = {'sfile': expand('<sfile>:t'), 'line': expand('<slnum>')}\n"
    b"let g:m.nul = 'a'\0 garbage\n"
    b"scriptencoding latin1\n"
    b"let g:m.latin = '\xe9'\n"
    b"scriptencoding utf-8\n"
    b"let g:m.utf8 = '\xc3\xa9'\n"
    + b"let g:m.wide = '" + b"y" * 300 + b"'\0" + b"z" * 300 + b"\nlet g:m.after = v:errmsg\n"
    + b"let s:mine = [1, {'two': 2}]\n"
    b"function s:Local()\n  return s:mine\nendfunction\n"
    # A string whose line has 248 bytes hides the next one; one byte more or less does not.
    b"for n in [237, 238, 239]\n"
    b"  unlet! g:a g:b g:c\n"
    b"  call nvim_exec2('let g:a=\"' .. repeat('x', n) .. '\"' .. \"\\nlet g:b=1\\nlet g:c=2\", {})\n"
    b"  let g:m[n] = [len(g:a), get(g:, 'b'), get(g:, 'c')]\n"
    b"endfor\n"
    b"let g:m.empty = nvim_exec2('', {'output': v:true})\n"
    b"let g:m.string = nvim_exec2(\"echo 1\\n\\\\ + 2\\n\\\"\\\\ no\\n\\\\ + 3\\nfinish\\necho 9\", {'output': v:true})\n"
    b"let g:m.errors = []\n"
    b"try | call nvim_exec2(\"let a = 1\\nscriptencoding latin1\\nthrow 'x'\", {})\ncatch\n"
    b"  let g:m.errors += [v:exception, v:throwpoint]\nendtry\n"
    b"let s:me = filter(getscriptinfo(), {_, v -> v.name =~ 'more\\.vim$'})[0]\n"
    b"let s:all = getscriptinfo({'sid': s:me.sid})[0]\n"
    b"let g:m.info = [keys(s:me), keys(s:all.variables), s:all.variables.mine, s:all.functions]\n"
    b"let g:m.byname = len(getscriptinfo({'name': 'more\\.vim$'}))\n"
    b"let g:m.listed = map(filter(split(execute('scriptnames'), \"\\n\"), {_, v -> v =~ 'more\\.vim'}), {_, v -> substitute(v, '^ *\\d\\+', 'N', '')})\n"
    b"let g:m.completed = len(filter(getcompletion('', 'scriptnames'), {_, v -> v =~ 'more\\.vim'}))\n"
    b"for a in ['0', '-1', '9999']\n"
    b"  try | call getscriptinfo({'sid': a})\n  catch\n  let g:m.errors += [v:exception]\n  endtry\n"
    b"endfor\n"
    b"try | 9999scriptnames\ncatch\nlet g:m.errors += [v:exception]\nendtry\n"
    b"set verbose=1 verbosefile=\nset ignorecase\nset verbose=0\n"
    b"let g:m.lastset = substitute(execute('verbose set ignorecase?'), 'from .*/', 'from ', '')\n"
    b"enew | call setline(1, ['let g:x = [1,', '\\ 2]', 'let g:y = expand(\"<slnum>\")']) | %source\n"
    b"let g:m.range = [g:x, g:y]\n"
    b"%delete | call setline(1, ['vim.g.z = 1', 'vim.g.w = 2']) | noautocmd setlocal ft=lua | %source\n"
    b"let g:m.lua = [g:z, g:w]\n"
)
PROFILE = [
    "let g:m.report = filter(readfile($SRC_PROF), {_, v -> v =~ 'SCRIPT\\|^Sourced\\|^count\\|n += 1'})",
    "let g:m.report = map(g:m.report, {_, v -> substitute(v, '\\d\\+\\.\\d\\+', 'T', 'g')})[:8]",
]
DUMP = (
    "call writefile([json_encode({'n': g:n, 'long': len(g:long), 'cont': g:cont,"
    " 'here': g:here, 'more': g:m, 'ctrlv': g:ctrlv, 'last': g:last})], $SRC_OUT)"
)


def run(binary: str, td: Path, label: str) -> dict:
    script = td / "probe.vim"
    script.write_bytes(SCRIPT.encode())
    out = td / f"{label}.json"
    env = editor_env(binary)
    env["SRC_OUT"] = str(out)
    prof = td / f"{label}.prof"
    env["SRC_PROF"] = str(prof)
    more = td / "more.vim"
    more.write_bytes(MORE)
    probe = td / "report.vim"
    probe.write_text("\n".join(PROFILE) + "\n")
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE",
         "-c", f"profile start {prof}", "-c", f"profile file {script}",
         "-c", f"source {script}", "-c", "profile stop", "-c", f"source {more}",
         "-S", str(probe), "-c", DUMP, "-c", "qa!"],
        env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
    )
    if not out.is_file():
        raise SystemExit(f"FAIL: {label} wrote no result (rc={proc.returncode})\n{proc.stderr}")
    return json.loads(out.read_text())


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("binary", nargs="?")
    ap.add_argument("--bin")
    a = ap.parse_args()
    rvi = a.bin or a.binary or os.environ.get("RVIM_BIN") or "build/reovim/bin/nvim"
    ref = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
    if not ref.is_file():
        print(f"FAIL: Neovim 0.12.6 not found at {ref}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="rs018-") as d:
        td = Path(d)
        got = run(str(Path(rvi).resolve()), td, "rvi")
        want = run(str(ref), td, "nvim")
    for data in (got, want):
        if not data["more"]["report"]:
            print("FAIL: the profile has no script", file=sys.stderr)
            return 1
    if got != want:
        print(f"FAIL: sourced values differ\n  rvi:  {got}\n  nvim: {want}", file=sys.stderr)
        return 1
    print("PASS: source_script_reader_parity")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
