#!/usr/bin/env python3
"""RS-067: command output split into a list with memchr, not one byte at a time.

`systemlist()`, job stdout lists and the clipboard paste provider (which calls
`systemlist()`) all split command output with `append_lines`.

1. Code check: `append_lines` in evaluator/encode.rs finds each newline with
   memchr, with no per-byte `.position(..)` scan, and looks for NUL once per
   output, not once per line; a line is copied byte by byte only when there is one.
   system() rewrites NUL with `reovim_text_memsub`. `provided_register` takes
   the provider's strings when it holds the only reference (`refs == 1`).
2. Parity with nvim: `systemlist()` and `system()` on empty output, a trailing
   newline, no final newline, CRLF, NUL bytes, a very long line, 60k lines and
   keepempty; buffered and streamed job stdout lists; and a file-backed
   `g:clipboard` for '+' and '*': `:$put +`, `"+p`, getreg() and getreginfo()
   for char, line, block, empty, trailing newline, CRLF and NUL content, the
   bytes the copy side writes, and repeated gets from the provider's cache.

Usage: clipboard_rs067_put_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path

FILES = {
    "empty": b"",
    "nl": b"\n",
    "two_nl": b"\n\n",
    "trailing": b"alpha\nbeta\n",
    "no_final": b"alpha\nbeta",
    "crlf": b"one\r\ntwo\r\n\r\nthree",
    "nul": b"a\x00b\nc\x00\x00\n\x00\n",
    "blank_middle": b"x\n\n\ny\n",
    "long": b"L" * 200_000 + b"\nshort\n" + b"M" * 70_000,
    "lines60k": b"".join(b"line %d some text here abcdefghijklmnop\n" % i for i in range(60_000)),
}

PROBE = r"""
let s:dir = $RS067_DIR
let s:names = split($RS067_NAMES, ',')
let s:res = {}
function! s:job(f, buffered) abort
  let s:chunks = []
  let opts = a:buffered ? {'stdout_buffered': 1} : {'on_stdout': {_, d, __ -> add(s:chunks, d)}}
  let id = jobstart(['cat', a:f], opts)
  call jobwait([id], 10000)
  return a:buffered ? opts.stdout : s:chunks
endfunction
for s:n in s:names
  let s:f = s:dir . '/' . s:n
  let s:res['systemlist ' . s:n] = systemlist(['cat', s:f])
  let s:res['systemlist keep ' . s:n] = systemlist(['cat', s:f], '', 1)
  let s:res['systemlist input ' . s:n] = systemlist(['cat'], readfile(s:f, 'b'))
  let s:res['system ' . s:n] = system(['cat', s:f])
  let s:res['job buffered ' . s:n] = s:job(s:f, 1)
  let s:res['job stream ' . s:n] = len(s:job(s:f, 0)) > 0
  let s:res['job stream joined ' . s:n] = s:chunks
endfor
" The stream chunking depends on pipe reads; compare the joined text only.
for s:n in s:names
  let s:acc = ['']
  for s:d in s:res['job stream joined ' . s:n]
    let s:acc[-1] .= s:d[0]
    call extend(s:acc, s:d[1:])
  endfor
  let s:res['job stream joined ' . s:n] = s:acc
endfor

let s:cb = s:dir . '/clip'
let g:clipboard = {'name': 'rs067file',
      \ 'copy': {'+': ['sh', '-c', 'cat > ' . s:cb], '*': ['sh', '-c', 'cat > ' . s:cb . '.star']},
      \ 'paste': {'+': ['cat', s:cb], '*': ['cat', s:cb . '.star']},
      \ 'cache_enabled': 0}
let s:exe = provider#clipboard#Executable()
let s:res['provider'] = exists('*provider#clipboard#Call') . ' ' . s:exe
let s:cases = [
      \ ['char', ['abc'], 'v'],
      \ ['line', ['one', 'two'], 'V'],
      \ ['block', ['ab', 'cd', 'ef'], 'b'],
      \ ['empty', [], 'v'],
      \ ['empty line', [''], 'V'],
      \ ['trailing', ['x', 'y', ''], 'v'],
      \ ['crlf', ["a\r", "b\r"], 'V'],
      \ ['nul', ["p\nq", "\n", 'r'], 'V'],
      \ ]
for s:reg in ['+', '*']
  let s:file = s:reg ==# '+' ? s:cb : s:cb . '.star'
  for [s:name, s:lines, s:type] in s:cases
    let s:key = s:reg . ' ' . s:name
    call delete(s:file)
    call setreg(s:reg, s:lines, s:type)
    let s:t = reltime()
    while !filereadable(s:file) && reltimefloat(reltime(s:t)) < 5
      sleep 2m
    endwhile
    sleep 20m
    let s:res['copy ' . s:key] = filereadable(s:file) ? readfile(s:file, 'b') : 'missing'
    let s:res['getreg ' . s:key] = getreg(s:reg, 1, 1)
    let s:res['getreg str ' . s:key] = getreg(s:reg)
    let s:info = getreginfo(s:reg)
    let s:res['getreginfo ' . s:key] = [get(s:info, 'regcontents', []), get(s:info, 'regtype', '')]
    let s:res['getregtype ' . s:key] = getregtype(s:reg)
    enew!
    call setline(1, ['first', 'second'])
    call cursor(1, 2)
    silent! execute '$put ' . s:reg
    let s:res['put ' . s:key] = getline(1, '$')
    enew!
    call setline(1, ['first', 'second'])
    call cursor(1, 2)
    silent! execute 'normal! "' . s:reg . 'p'
    let s:res['p ' . s:key] = [getline(1, '$'), getpos('.')]
  endfor
endfor
" Paste side alone: the file holds bytes no copy produced.
for s:n in s:names
  call writefile(readfile(s:dir . '/' . s:n, 'b'), s:cb, 'b')
  let s:res['paste getreg ' . s:n] = getreg('+', 1, 1)
  let s:res['paste type ' . s:n] = getregtype('+')
  enew!
  silent! $put +
  let s:res['paste put ' . s:n] = line('$') > 2000 ? [line('$'), getline(2), getline('$')] : getline(1, '$')
endfor
" Cached provider: the copy job stays alive, so get returns the cached list.
let g:clipboard = {'name': 'rs067cache',
      \ 'copy': {'+': ['sh', '-c', 'cat > ' . s:cb . '; sleep 3'], '*': ['sh', '-c', 'cat > ' . s:cb . '; sleep 3']},
      \ 'paste': {'+': ['cat', s:cb], '*': ['cat', s:cb]},
      \ 'cache_enabled': 1}
call provider#clipboard#Executable()
call setreg('+', ['c1', 'c2', 'c3'], 'V')
for s:i in range(3)
  let s:res['cached getreg ' . s:i] = getreg('+', 1, 1)
  enew!
  silent! $put +
  let s:res['cached put ' . s:i] = getline(1, '$')
endfor
call writefile([json_encode(s:res)], $RS067_OUT)
qa!
"""


def code_problems():
    text = (ROOT / "crates" / "expr" / "src" / "value" / "expression" / "evaluator" / "encode.rs").read_text(
        encoding="utf-8")
    body = re.search(r"\npub fn append_lines\(.*?\n\}\n", text, re.S)
    if not body:
        return ["append_lines not found in evaluator/encode.rs"]
    body = body.group(0)
    problems = []
    if ".position(" in body or "memchr::memchr_iter(b'\\n', bytes)" not in body:
        problems.append("append_lines does not find the newlines with memchr")
    if body.count("memchr::memchr(0, ") != 1 or "let has_nul = memchr::memchr(0, bytes)" not in body:
        problems.append("append_lines searches every line for NUL instead of the output once")
    if body.count("without_nul(") != body.count("if has_nul"):
        problems.append("append_lines rewrites NUL bytes in output that has none")
    clip = (ROOT / "crates" / "edit" / "src" / "input" / "clipboard.rs").read_text(encoding="utf-8")
    get = re.search(r"\n(?:pub(?:\(crate\))? )?(?:unsafe )?fn provided_register\(.*?\n\}\n", clip, re.S)
    if not get:
        problems.append("provided_register not found in input/clipboard.rs")
    elif "references() == 1" not in get.group(0):
        problems.append("provided_register copies every provider line even when it holds the only reference")
    system = (ROOT / "crates" / "expr" / "src" / "value" / "expression" / "evaluator" / "system.rs").read_text(
        encoding="utf-8")
    if "if *result.add(i)==0" in system:
        problems.append("system() rewrites NUL bytes in a per-byte loop")
    return problems


def probe(binary, tmp, label, vimruntime):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.vim"
    script.write_text(PROBE, encoding="utf-8")
    data = Path(tmp) / f"data-{label}"
    data.mkdir()
    for name, content in FILES.items():
        (data / name).write_bytes(content)
    env = lua_env()
    env.update(RS067_OUT=str(out), RS067_DIR=str(data), RS067_NAMES=",".join(FILES))
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=180, stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return proc.returncode, json.loads(out.read_text(encoding="utf-8"))


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    failed = False
    for problem in code_problems():
        print(f"RS-067 code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs067-") as tmp:
        rc, got = probe(rvi, tmp, "rvi", runtime)
        _, ref = probe(nvim, tmp, "nvim", None)
    if rc != 0:
        print(f"RS-067: rvi exited {rc}", file=sys.stderr)
        failed = True
    if ref.get("provider") != "1 rs067file":
        print(f"RS-067: nvim clipboard provider not active ({ref.get('provider')!r}); probe broken", file=sys.stderr)
        failed = True
    if ref.get("copy + line") != ["one", "two", ""]:
        print(f"RS-067: nvim copy side wrote {ref.get('copy + line')!r}; probe broken", file=sys.stderr)
        failed = True
    if len(ref.get("systemlist lines60k", [])) != 60_000:
        print("RS-067: nvim systemlist lines60k is not 60000 lines; probe broken", file=sys.stderr)
        failed = True
    for key in sorted(set(ref) | set(got)):
        if got.get(key) != ref.get(key):
            a, b = repr(got.get(key)), repr(ref.get(key))
            print(f"RS-067 MISMATCH {key}:\n  rvi  {a[:300]}\n  nvim {b[:300]}", file=sys.stderr)
            failed = True
    if failed:
        print("FAIL: clipboard_rs067_put_parity")
        return 1
    print(f"PASS: clipboard_rs067_put_parity ({len(ref)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
