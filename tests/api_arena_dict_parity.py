#!/usr/bin/env python3
"""API results built as arena dictionaries match nvim 0.12.6, results and errors.

Covers every API whose returned Dict is assembled pair by pair in the request
arena: nvim_get_autocmds (group/desc/command/callback/buflocal fields), the
pattern lists of nvim_create/clear/exec_autocmds, nvim_get_mode, nvim__stats,
nvim__buf_stats, nvim_win_text_height, nvim_eval_statusline (width, str,
highlights), nvim_parse_cmd mods/filter/magic, nvim_parse_expression AST
nodes and errors, nvim_get_namespaces, nvim_set_client_info and
nvim__complete_set; through Vimscript and Lua.

Usage: api_arena_dict_parity.py [rvi-binary]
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
func NoId(list) abort
  return map(a:list, {_, a -> filter(a, {k -> k !=# 'id' && k !=# 'group'})})
endfunc

" nvim_get_autocmds: every optional field, Vimscript command and Lua callback
augroup DictGroup
  autocmd!
  autocmd BufEnter *.c let g:x = 1
  autocmd BufEnter,BufLeave *.h,*.hpp ++once let g:y = 2
augroup END
autocmd BufWritePre <buffer> let g:z = 3
lua vim.api.nvim_create_autocmd('User', {group = 'DictGroup', pattern = {'P1', 'P2'}, desc = 'lua cb', callback = function() end})
lua vim.api.nvim_create_autocmd('User', {pattern = 'VimCb', callback = 'DictFn'})
call Try('autocmds group', 'NoId(nvim_get_autocmds({"group": "DictGroup"}))')
call Try('autocmds buflocal', 'NoId(nvim_get_autocmds({"event": "BufWritePre", "buffer": 0}))')
call Try('autocmds vim cb', 'NoId(nvim_get_autocmds({"event": "User", "pattern": "VimCb"}))')
call Try('autocmds pattern list', 'len(nvim_get_autocmds({"group": "DictGroup", "pattern": ["*.h", "*.hpp"]}))')
call Try('autocmds pattern str', 'len(nvim_get_autocmds({"group": "DictGroup", "pattern": "*.c,*.h"}))')
call LuaTry('autocmds callback type', 'vim.tbl_map(function(a) return {type(a.callback), a.desc, a.group_name, a.pattern} end, vim.api.nvim_get_autocmds({group = "DictGroup", event = "User"}))')
call Try('autocmds bad pattern', 'nvim_get_autocmds({"pattern": 1})')
call Try('create comma pattern', 'nvim_create_autocmd("User", {"pattern": "A1,A2,,A3", "command": "let g:w = 1"}) > 0')
call Try('create comma got', 'map(nvim_get_autocmds({"event": "User", "pattern": ["A1", "A2", "A3"]}), {_, a -> a.pattern})')
call Try('create buffer', 'nvim_create_autocmd("User", {"buffer": 0, "command": "let g:w = 2"}) > 0')
call Try('create buffer got', 'map(nvim_get_autocmds({"event": "User", "buffer": 0}), {_, a -> [a.buflocal, a.buffer == bufnr(), a.buf == bufnr(), a.pattern =~# "^<buffer=\\d\\+>$"]})')
call Try('create bad buffer', 'nvim_create_autocmd("User", {"buffer": 9999, "command": "let g:w = 2"})')
call Try('exec pattern list', 'nvim_exec_autocmds("User", {"pattern": ["A1", "A3"]})')
call Try('exec ran', 'g:w')
call Try('clear pattern', 'nvim_clear_autocmds({"event": "User", "pattern": "A1,A2"})')
call Try('clear got', 'map(nvim_get_autocmds({"event": "User", "pattern": ["A1", "A2", "A3"]}), {_, a -> a.pattern})')
call Try('clear buffer', 'nvim_clear_autocmds({"event": "User", "buffer": 0})')
call Try('clear buffer got', 'len(nvim_get_autocmds({"event": "User", "buffer": 0}))')

" nvim_get_mode, nvim__stats, nvim__buf_stats
call Try('mode', 'nvim_get_mode()')
call LuaTry('mode', 'vim.api.nvim_get_mode()')
call Try('stats keys', 'sort(keys(nvim__stats()))')
call Try('stats types', 'uniq(sort(map(values(nvim__stats()), {_, v -> type(v)})))')
enew!
call setline(1, ['alpha', 'beta', 'gamma'])
call Try('buf_stats keys', 'sort(keys(nvim__buf_stats(0)))')
call Try('buf_stats lnum', 'nvim__buf_stats(0).current_lnum >= 0')
normal! ggdd
call Try('buf_stats after change', 'sort(keys(nvim__buf_stats(0)))')
undo
call Try('buf_stats after undo', 'sort(keys(nvim__buf_stats(0)))')
call Try('buf_stats bad', 'nvim__buf_stats(9999)')

" nvim_win_text_height
call setline(1, ['short', repeat('x', 300), '', 'end'])
call Try('text_height', 'nvim_win_text_height(0, {})')
call Try('text_height rows', 'nvim_win_text_height(0, {"start_row": 1, "end_row": 1})')
call Try('text_height vcol', 'nvim_win_text_height(0, {"start_row": 1, "end_row": 1, "start_vcol": 10, "end_vcol": 100})')
call Try('text_height max', 'nvim_win_text_height(0, {"max_height": 2})')
call Try('text_height bad', 'nvim_win_text_height(0, {"start_row": 99})')
call Try('text_height badwin', 'nvim_win_text_height(9999, {})')
call LuaTry('text_height', 'vim.api.nvim_win_text_height(0, {})')

" nvim_eval_statusline
hi User1 guifg=red
call Try('stl plain', 'nvim_eval_statusline("abc %l", {})')
call Try('stl hl', 'nvim_eval_statusline("a%#ErrorMsg#b%1*c%*d", {"highlights": v:true})')
call Try('stl width', 'nvim_eval_statusline("%=x%=", {"maxwidth": 9, "fillchar": "-"})')
call Try('stl winbar', 'nvim_eval_statusline("w%#Search#b", {"use_winbar": v:true, "highlights": v:true})')
call Try('stl tabline', 'nvim_eval_statusline("t", {"use_tabline": v:true, "highlights": v:true})')
call Try('stl bad', 'nvim_eval_statusline("x", {"winid": 9999})')
call LuaTry('stl hl', 'vim.api.nvim_eval_statusline("a%#ErrorMsg#b", {highlights = true})')

" nvim_parse_cmd modifier and magic dicts
for c in ['silent! keepalt tab 2verbose filter /pat/ ls', 'filter! /x/ echo 1', 'vertical botright split', 'noautocmd lockmarks write', 'edit %', 'echo "a" | echo "b"']
  call Try('parse_cmd ' .. c, 'nvim_parse_cmd(' .. string(c) .. ', {})')
endfor
call LuaTry('parse_cmd mods', 'vim.api.nvim_parse_cmd("silent tab split", {}).mods')

" nvim_parse_expression AST node dicts and errors
for e in ['a + b', 'g:x.y', '"s" =~? ''p''', '[1, 2', '{x -> x}', '&opt', '$ENV', '@a', 'x[1:2]', '1 is# 2', 'a ==? b', 'x(', '0z0011', '1.5e3']
  call Try('parse_expr ' .. e, 'nvim_parse_expression(' .. string(e) .. ', "", v:true)')
endfor
call Try('parse_expr flags', 'nvim_parse_expression("a b", "m", v:false)')
call Try('parse_expr let', 'nvim_parse_expression("a = 1", "E", v:false)')

" namespaces
call nvim_create_namespace('dictns_b')
call nvim_create_namespace('dictns_a')
call Try('namespaces', 'filter(nvim_get_namespaces(), {k -> k =~# "^dictns_"})')

" client info over RPC: a version dict without 'major' gets one added
let s:ch = jobstart([v:progpath, '--clean', '--headless', '--embed'], {'rpc': v:true})
let s:id = rpcrequest(s:ch, 'nvim_get_api_info')[0]
call rpcrequest(s:ch, 'nvim_set_client_info', 'probe', {'minor': 2}, 'remote', {}, {'website': 'x'})
call Try('client', 'rpcrequest(s:ch, "nvim_get_chan_info", s:id).client')
call rpcrequest(s:ch, 'nvim_set_client_info', 'probe2', {'major': 3, 'patch': 1}, 'ui', {}, {})
call Try('client major', 'rpcrequest(s:ch, "nvim_get_chan_info", s:id).client')
call rpcrequest(s:ch, 'nvim_set_client_info', 'probe3', {}, 'host', {}, {})
call Try('client empty version', 'rpcrequest(s:ch, "nvim_get_chan_info", s:id).client')
call jobstop(s:ch)

" nvim__complete_set
set completeopt=menu
call Try('complete_set nopopup', 'nvim__complete_set(0, {"info": "x"})')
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
    raise SystemExit("api_arena_dict_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 60:
        print("api_arena_dict_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("api_arena_dict_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"api_arena_dict_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"api_arena_dict_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
