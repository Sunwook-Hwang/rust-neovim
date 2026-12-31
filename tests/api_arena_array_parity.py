#!/usr/bin/env python3
"""API results built as arena arrays match nvim 0.12.6, results and errors.

Covers every API whose returned Array is copied into the request arena:
nvim_list_bufs/wins/tabpages, nvim_get_api_info, nvim_get_runtime_file,
nvim_list_runtime_paths, nvim_buf_get_mark, nvim_get_autocmds,
nvim_get_namespaces, nvim_buf_get_extmark_by_id / nvim_buf_get_extmarks
(details, virt_text highlight stacks, limit, reverse ranges), nvim__ns_get,
nvim_win_get_config (bufpos, border highlight pairs, title/footer chunks),
nvim_parse_cmd (args, range) and nvim_parse_expression highlights; each
through Vimscript and Lua.

Usage: api_arena_array_parity.py [rvi-binary]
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
func Try(label, expr) abort
  try
    let g:out += [a:label .. ' => ' .. string(eval(a:expr))]
  catch
    let g:out += [a:label .. ' !! ' .. v:exception]
  endtry
endfunc
func LuaTry(label, code) abort
  call Try('lua ' .. a:label, 'luaeval(' .. string('vim.inspect(' .. a:code .. ')') .. ')')
endfunc

" buffers, windows, tabpages
edit one | edit two | split | vsplit | tabnew | split
call Try('bufs', 'nvim_list_bufs()')
call Try('wins', 'nvim_list_wins()')
call Try('tabs', 'nvim_list_tabpages()')
call LuaTry('bufs', 'vim.api.nvim_list_bufs()')
call LuaTry('wins', 'vim.api.nvim_list_wins()')
call LuaTry('tabs', 'vim.api.nvim_list_tabpages()')
tabonly | only
let s:ch = jobstart([v:progpath, '--clean', '--headless', '--embed'], {'rpc': v:true})
call Try('rpc api_info', 'map(rpcrequest(s:ch, "nvim_get_api_info"), {i, v -> i == 0 ? v > 0 : sort(keys(v))})')
call Try('rpc bufs', 'rpcrequest(s:ch, "nvim_list_bufs")')
call Try('rpc runtime_file', 'rpcrequest(s:ch, "nvim_get_runtime_file", "nope/*", v:true)')
call jobstop(s:ch)

" runtime files on a private 'runtimepath'
let s:rtp = $PROBE_RTP
let &runtimepath = s:rtp
call Try('rtp', 'map(nvim_list_runtime_paths(), {_, p -> p ==# s:rtp ? "RTP" : p})')
call Try('rtfile one', 'map(nvim_get_runtime_file("plugin/*.vim", v:false), {_, p -> fnamemodify(p, ":t")})')
call Try('rtfile all', 'sort(map(nvim_get_runtime_file("plugin/*.vim", v:true), {_, p -> fnamemodify(p, ":t")}))')
call Try('rtfile none', 'nvim_get_runtime_file("nope/*", v:true)')
call Try('rtfile empty', 'len(nvim_get_runtime_file("", v:true))')
call LuaTry('rtfile all', 'vim.tbl_map(function(p) return vim.fn.fnamemodify(p, ":t") end, vim.api.nvim_get_runtime_file("plugin/*.vim", true))')

" marks
enew!
call setline(1, ['alpha', 'beta', 'gamma'])
call cursor(2, 3)
mark a
call Try('mark a', 'nvim_buf_get_mark(0, "a")')
call Try('mark b unset', 'nvim_buf_get_mark(0, "b")')
call Try('mark bad', 'nvim_buf_get_mark(0, "!!")')
call Try('mark badbuf', 'nvim_buf_get_mark(9999, "a")')
call LuaTry('mark a', 'vim.api.nvim_buf_get_mark(0, "a")')

" autocmds
augroup ProbeGroup
  autocmd!
  autocmd BufEnter *.c let g:x = 1
  autocmd BufEnter,BufLeave *.h let g:y = 2
augroup END
call Try('autocmds', 'map(nvim_get_autocmds({"group": "ProbeGroup"}), {_, a -> [a.event, a.pattern, a.command, a.once]})')
call Try('autocmds none', 'nvim_get_autocmds({"group": "ProbeGroup", "event": "BufWrite"})')
call Try('autocmds bad', 'nvim_get_autocmds({"group": "NoSuchGroup"})')
call LuaTry('autocmds', 'vim.tbl_map(function(a) return a.event .. a.pattern end, vim.api.nvim_get_autocmds({group = "ProbeGroup"}))')

" namespaces and extmarks
let s:ns = nvim_create_namespace('probe_ns')
let s:ns2 = nvim_create_namespace('probe_ns2')
call Try('namespaces', 'filter(nvim_get_namespaces(), {k -> k =~# "^probe_"})')
call LuaTry('namespaces', '(function() local t = {} for k, v in pairs(vim.api.nvim_get_namespaces()) do if k:match("^probe_") then t[k] = v end end return t end)()')
hi ProbeA guifg=red
hi ProbeB guibg=blue
let s:m1 = nvim_buf_set_extmark(0, s:ns, 0, 1, {'end_row': 1, 'end_col': 2, 'hl_group': 'ProbeA', 'right_gravity': v:false, 'end_right_gravity': v:true})
let s:m2 = nvim_buf_set_extmark(0, s:ns, 1, 0, {'virt_text': [['v1', 'ProbeA'], ['v2', ['ProbeA', 'ProbeB']], ['v3']], 'virt_text_pos': 'eol'})
let s:m3 = nvim_buf_set_extmark(0, s:ns, 2, 2, {'sign_text': 'S', 'invalidate': v:true, 'undo_restore': v:false})
call Try('by id', 'nvim_buf_get_extmark_by_id(0, s:ns, s:m1, {})')
call Try('by id details', 'nvim_buf_get_extmark_by_id(0, s:ns, s:m2, {"details": v:true})')
call Try('by id hl_name', 'nvim_buf_get_extmark_by_id(0, s:ns, s:m2, {"details": v:true, "hl_name": v:false})')
call Try('by id missing', 'nvim_buf_get_extmark_by_id(0, s:ns, 999, {})')
call Try('by id bad ns', 'nvim_buf_get_extmark_by_id(0, 9999, s:m1, {})')
call Try('marks all', 'nvim_buf_get_extmarks(0, s:ns, 0, -1, {})')
call Try('marks details', 'nvim_buf_get_extmarks(0, s:ns, 0, -1, {"details": v:true})')
call Try('marks limit', 'nvim_buf_get_extmarks(0, s:ns, 0, -1, {"limit": 2})')
call Try('marks reverse', 'nvim_buf_get_extmarks(0, s:ns, -1, 0, {})')
call Try('marks reverse limit', 'nvim_buf_get_extmarks(0, s:ns, -1, 0, {"limit": 1})')
call Try('marks overlap', 'nvim_buf_get_extmarks(0, s:ns, [1, 0], [1, 0], {"overlap": v:true})')
call Try('marks type', 'nvim_buf_get_extmarks(0, -1, 0, -1, {"type": "virt_text"})')
call Try('marks bad type', 'nvim_buf_get_extmarks(0, s:ns, 0, -1, {"type": "nope"})')
call Try('marks empty ns', 'nvim_buf_get_extmarks(0, s:ns2, 0, -1, {})')
call LuaTry('marks details', 'vim.api.nvim_buf_get_extmarks(0, ' .. s:ns .. ', 0, -1, {details = true})')
call Try('ns_get', 'nvim__ns_get(s:ns)')
call Try('ns_set', 'nvim__ns_set(s:ns, {"wins": [win_getid()]})')
call Try('ns_get wins', 'nvim__ns_get(s:ns).wins == [win_getid()]')
call Try('ns_get bad', 'nvim__ns_get(9999)')

" floating window config
let s:fb = nvim_create_buf(v:false, v:true)
let s:fw = nvim_open_win(s:fb, v:false, {'relative': 'win', 'win': win_getid(), 'bufpos': [1, 2], 'row': 1, 'col': 0, 'width': 10, 'height': 2,
      \ 'border': [['+', 'ProbeA'], '-', ['+', 'ProbeB'], '|', '+', '-', '+', '|'],
      \ 'title': [['T1', 'ProbeA'], ['T2', ['ProbeA', 'ProbeB']]], 'title_pos': 'center',
      \ 'footer': 'foot'})
call Try('win config', 'filter(nvim_win_get_config(s:fw), {k -> k !=# "win"})')
call LuaTry('win config', 'vim.api.nvim_win_get_config(' .. s:fw .. ').border')
call Try('win config plain', 'nvim_win_get_config(win_getid())')
call Try('win config bad', 'nvim_win_get_config(9999)')
call nvim_win_set_config(s:fw, {'title': 'Tïtle', 'title_pos': 'right', 'footer': ''})
call Try('win config string title', 'filter(nvim_win_get_config(s:fw), {k -> k =~# "^\\(title\\|footer\\)"})')
call nvim_win_close(s:fw, v:true)

" parsed commands and expressions
for c in ['1,3s/a/b/g', 'echo a b c', 'bdelete 1 2', '5', '2,4delete x', 'tabnext', 'nosuchcmd x', 'normal! dd', 'call Foo(1, 2)']
  call Try('parse_cmd ' .. c, 'nvim_parse_cmd(' .. string(c) .. ', {})')
endfor
call LuaTry('parse_cmd', 'vim.api.nvim_parse_cmd("1,3s/a/b/g", {}).range')
for e in ['a + b', '[1, 2', 'x ? "s" : 3', '']
  call Try('parse_expr ' .. e, 'nvim_parse_expression(' .. string(e) .. ', "", v:true)')
endfor
call writefile(g:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        rtp = tmp_path / "rtp"
        (rtp / "plugin").mkdir(parents=True)
        for name in ("b.vim", "a.vim", "c.lua"):
            (rtp / "plugin" / name).write_text('" probe\n', encoding="utf-8")
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out), PROBE_RTP=str(rtp))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60, cwd=tmp)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("api_arena_array_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 60:
        print("api_arena_array_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("api_arena_array_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"api_arena_array_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"api_arena_array_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
