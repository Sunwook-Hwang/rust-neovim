#!/usr/bin/env python3
"""Multi-line charwise puts match nvim 0.12.6 (regression: the appended tail line lost its text).

`"ap` of a charwise two-line register on `ABCD` gave `['ABx', 'lABx']` instead of
`['ABx', 'lastCD']`: the tail line reached memline with length 0 and was stored without
its NUL. Covers the put matrix: p/P/gp/gP/]p/[p with counts, 2-line and 4-line charwise
registers (bulk-append path), linewise and blockwise registers, a linewise register put
over a charwise Visual selection (line-split path), multibyte text, undo, nvim_put (one line to
40, every type, NULs, a wrong item),
nvim_paste (CRLF, embedded NUL) and vim.paste.

Usage: put_charwise_multiline_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Rec(label) abort
  let g:out += [a:label .. ' => ' .. string(getline(1, '$')) .. ' ' .. string(getpos('.')[1:2])]
endfunc
func Fresh() abort
  enew!
  call setline(1, ['ABCD', 'efgh'])
  call cursor(1, 2)
endfunc

let s:regs = {'c2': ["x\nlast", 'c'], 'c4': ["one\ntwo\nthree\nfour", 'c'], 'mb': ["가나\n다라마", 'c'], 'l2': ["L1\nL2", 'l'], 'b2': ["ab\ncd", 'b']}
for [name, spec] in items(s:regs)
  for cmd in ['p', 'P', 'gp', 'gP', '3p', '2P', ']p', '[p']
    call Fresh()
    call setreg('a', spec[0], spec[1])
    exe 'normal! "a' .. cmd
    call Rec(name .. ' ' .. cmd)
  endfor
  call Fresh()
  call setreg('a', spec[0], spec[1])
  normal! "ap
  undo
  call Rec(name .. ' p undo')
  call Fresh()
  call setreg('a', spec[0], spec[1])
  normal! $"ap
  call Rec(name .. ' $p')
  call Fresh()
  call setreg('a', spec[0], spec[1])
  normal! vl"ap
  call Rec(name .. ' visual p')
endfor

" linewise register over a charwise Visual selection splits the line
call Fresh()
call setreg('a', "L1\nL2", 'l')
normal! lvl"ap
call Rec('split visual linewise')
call Fresh()
call setreg('a', "L1\nL2", 'l')
normal! l"aP
call Rec('linewise P mid')

" expression register with embedded newlines
call Fresh()
exe "normal! \"=\"x\\nlast\"\<CR>p"
call Rec('expr reg p')
call Fresh()
exe "normal! \"=['L1', 'L2']\<CR>P"
call Rec('expr reg list P')

" API puts
for [t, after, follow] in [['c', v:true, v:false], ['c', v:false, v:true], ['l', v:true, v:true], ['b', v:false, v:false]]
  call Fresh()
  call nvim_put(['x', 'mid', 'last'], t, after, follow)
  call Rec('nvim_put ' .. t .. after .. follow)
endfor
call Fresh()
call nvim_put(['', ''], 'c', v:true, v:false)
call Rec('nvim_put empty lines')
lua << EOF
-- One line, a NUL in the first, a middle and the last line, more lines than fit in a small array,
-- wide text, and a wrong item behind a good one (nothing may be put then).
local many = {}
for i = 1, 40 do many[i] = ('line %d'):format(i):rep(i % 5 + 1) end
local texts = {
  one = {'x'}, none = {''}, nul = {'n\0ul'}, nuls = {'\0a', 'b\0\0c', 'plain', 'end\0'},
  many = many, wide = {'가나', 'é\0', 'z\t'}, trailing = {'a', 'b', ''}, long = {('0123456789'):rep(200)},
  wrong = {'good', 7}, no_lines = {},
}
for _, name in ipairs({'one', 'none', 'nul', 'nuls', 'many', 'wide', 'trailing', 'long', 'wrong', 'no_lines'}) do
  for _, type in ipairs({'c', 'l', 'b', 'b7', '', 'q'}) do
    for _, how in ipairs({{true, false}, {false, true}, {true, true}}) do
      vim.fn.Fresh()
      local tick = vim.b.changedtick
      local ok, err = pcall(vim.api.nvim_put, texts[name], type, how[1], how[2])
      vim.fn.Rec(('put %s %q %s %s: %s %s tick %d marks %s %s'):format(name, type, how[1], how[2],
        ok, err, vim.b.changedtick - tick, vim.inspect(vim.fn.getpos("'[")), vim.inspect(vim.fn.getpos("']"))))
      vim.cmd('silent! undo')
      vim.fn.Rec('undone')
    end
  end
end
EOF
enew!
lua vim.paste({'x', 'last'}, -1)
call Rec('vim.paste')
for [s, crlf] in [["x\nlast", v:false], ["a\r\nb\rc\n\nlast", v:true], ["one\ntwo\x01nul\r\nthree\r\n", v:false], ["\nlast", v:true]]
  enew!
  call nvim_paste(s, crlf, -1)
  call Rec('nvim_paste ' .. string(s) .. crlf)
endfor
enew!
lua vim.api.nvim_paste('n\0ul\nend', false, -1)
call Rec('nvim_paste nul')
call writefile(g:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        out = Path(tmp) / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60, cwd=tmp)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8", errors="replace").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("put_charwise_multiline_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 70:
        print("put_charwise_multiline_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("put_charwise_multiline_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"put_charwise_multiline_parity: FAIL ({len(want)} vs {len(got)} lines, "
              f"{len(diff)} differ)\n" + "\n".join(diff[:10]))
        return 1
    print(f"put_charwise_multiline_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
