#!/usr/bin/env python3
"""RS-044 stage 2b: calls, cached regex and `&ignorecase` in slot-local functions.

Probes builtin and user calls, `=~`/`!~`/`match()` with literal patterns, and
`&ignorecase` reads and `:let &ignorecase`, including their error paths. Each result,
or the error a Lua pcall sees, must match Neovim 0.12.6. Then `gg=G` with
indent/lua.vim must indent like nvim with every `GetLuaIndent()` and
`GetLuaIndentIntern()` call running with slot locals (stats: no dict calls).
"""

from __future__ import annotations

# mode: bare --clean (Lua defaults)

import json
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

LUA_PROBE = r"""
vim.cmd([[
  let g:fired = 0
  autocmd OptionSet ignorecase let g:fired += 1

  function! AstTwice(x)
    return a:x * 2
  endfunction

  function! AstCalls(s, k)
    if 0
      let never = 1
    endif
    let n = strlen(a:s)
    let d = AstTwice(n) + len(a:s)
    if a:k == 0
      return d
    elseif a:k == 1
      return toupper(a:s) .. tolower('ÀB')
    elseif a:k == 2
      return AstNoSuch(1)
    elseif a:k == 3
      return strlen(AstTwice(n) + never)
    elseif a:k == 4
      return str2nr(a:s, 2) + max(a:s)
    endif
    call AstTwice(1)
    return 9
  endfunction

  function! AstExists()
    let n = 1
    return exists('l:n') + exists('*AstTwice') * 2
  endfunction

  function! AstRegex(s, k)
    let p1 = match(a:s, '^\s*\%(if\>\|for\>\)')
    let p2 = match(a:s, 'é')
    let r1 = a:s =~ '\<end\>'
    let r2 = a:s !~# 'END'
    let r3 = a:s =~? 'END'
    if a:k == 0
      return p1 * 1000 + p2
    elseif a:k == 1
      return r1 + r2 * 2 + r3 * 4
    elseif a:k == 2
      return match(a:s, '\(')
    elseif a:k == 3
      return a:s =~ '['
    endif
    return (12345 =~ '23') + match(678, '7') * 2
  endfunction

  function! AstRegexOther(v, k)
    if a:k == 0
      return match(a:v, 'b')
    endif
    return a:v =~ 'b'
  endfunction

  function! AstPreviousMatch(s)
    return match(a:s, '~')
  endfunction

  function! AstPreviousCompare(s)
    return a:s =~ '~'
  endfunction

  function! AstEngineMatch(s)
    return match(a:s, '\%2147483647c')
  endfunction

  function! AstEngineCompare(s)
    return a:s =~ '\%2147483647c'
  endfunction

  function! AstIc(k)
    let saved = &ignorecase
    let &ignorecase = 1
    let hit = ('ABC' =~ 'abc') + ('ABC' == 'abc') * 2 + match('xABC', 'abc') * 4
    let &ic = saved
    if a:k == 0
      return hit
    elseif a:k == 1
      return &ic * 10
    endif
    let &ignorecase = 'x'
    return 1
  endfunction

  function! AstLenLocal(s)
    let l:len = function('strlen')
    return len(a:s)
  endfunction
]])

local calls = 0
local function probe(name, ...)
  calls = calls + 1
  local ok, res = pcall(vim.fn[name], ...)
  if ok then
    return { ok = true, value = res }
  end
  return { ok = false, err = (tostring(res):gsub('^.-(E%d+)', '%1')) }
end

local res = {}
for k = 0, 5 do
  table.insert(res, probe('AstCalls', 'abcé', k))
  table.insert(res, probe('AstCalls', '1011', k))
end
for k = 0, 4 do
  table.insert(res, probe('AstRegex', '  if foo end é', k))
  table.insert(res, probe('AstRegex', 'END', k))
end
for k = 0, 1 do
  table.insert(res, probe('AstRegexOther', { 'a', 'b' }, k))
  table.insert(res, probe('AstRegexOther', 1.5, k))
  table.insert(res, probe('AstRegexOther', { k = 1 }, k))
end
for k = 0, 2 do
  table.insert(res, probe('AstIc', k))
end
table.insert(res, { vim.o.ignorecase, vim.g.fired })
table.insert(res, probe('AstLenLocal', 'abc'))
table.insert(res, probe('AstExists'))

for _, replacement in ipairs({'한글', '다음', '한글'}) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'seed'})
  vim.cmd('1s/seed/' .. replacement .. '/')
  table.insert(res, {
    probe('AstPreviousMatch', replacement),
    vim.fn.match(replacement, '~'),
    probe('AstPreviousCompare', replacement),
  })
end
for _, engine in ipairs({1, 2, 1}) do
  vim.o.regexpengine = engine
  table.insert(res, {probe('AstEngineMatch', 'x'), probe('AstEngineCompare', 'x')})
end
vim.o.regexpengine = 0
local slot_probe_calls = calls - 2

vim.cmd('enew! | set filetype=lua | runtime indent/lua.vim')
local lines = {}
for i = 1, 100 do
  vim.list_extend(lines, { 'local function f' .. i .. '(x)', 'if x > 0 then', 'return x + 1', 'end', 'end' })
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.cmd('silent normal! gg=G')
table.insert(res, vim.api.nvim_buf_get_lines(0, 0, 10, false))
table.insert(res, slot_probe_calls)

local f = assert(io.open(vim.env.PROBE_OUT, 'w'))
f:write(vim.json.encode(res))
f:close()
vim.cmd('qa!')
"""


def run_probe(binary: str, tmpdir: str, label: str, vimruntime: str | None) -> tuple[list, dict | None]:
    lua_path = os.path.join(tmpdir, f"probe_{label}.lua")
    out_path = os.path.join(tmpdir, f"out_{label}.json")
    stats_path = os.path.join(tmpdir, f"stats_{label}.json")
    with open(lua_path, "w", encoding="utf-8") as f:
        f.write(LUA_PROBE)
    env = editor_env(binary)
    env["PROBE_OUT"] = out_path
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
        env["RVI_USERFUNC_STATS_PATH"] = stats_path
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-l", lua_path],
        env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60,
    )
    if proc.returncode != 0 or not os.path.exists(out_path):
        raise AssertionError(f"{label} exited {proc.returncode}\n{proc.stdout}\n{proc.stderr}")
    with open(out_path, encoding="utf-8") as f:
        res = json.load(f)
    counters = None
    if os.path.exists(stats_path):
        with open(stats_path, encoding="utf-8") as f:
            counters = json.load(f)
    return res, counters


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    ref_bin = pinned_nvim()
    if not ref_bin.is_file():
        print(f"FAIL: Neovim 0.12.6 oracle not found at {ref_bin}", file=sys.stderr)
        return 1
    root = os.path.dirname(os.path.abspath(__file__))
    while not os.path.isfile(os.path.join(root, 'Cargo.toml')) or not os.path.isdir(os.path.join(root, 'runtime')):
        root = os.path.dirname(root)
    with tempfile.TemporaryDirectory(prefix="userfunc-ast-") as tmpdir:
        rvi, stats = run_probe(rvi_bin, tmpdir, "rvi", os.path.join(root, "runtime"))
        ref, _ = run_probe(ref_bin, tmpdir, "nvim", None)

    failed = len(rvi) != len(ref)
    for i, (got, want) in enumerate(zip(rvi, ref)):
        if got != want:
            print(f"FAIL: probe {i}\n  rvi:  {got}\n  nvim: {want}", file=sys.stderr)
            failed = True
    # 500 indented lines: a GetLuaIndent() and a GetLuaIndentIntern() call for most.
    want_slots = rvi[-1] + 900
    if not stats or stats.get("dict_calls") != 2 or stats.get("slot_calls", 0) < want_slots:
        print(f"FAIL: expected dict_calls == 2 (AstLenLocal, AstExists), slot_calls >= {want_slots}: {stats}",
              file=sys.stderr)
        failed = True
    if failed:
        return 1
    print(f"PASS userfunc_expr_ast_parity: {len(ref)} results match nvim, stats={stats}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
