#!/usr/bin/env python3
"""API results assembled from Rust collections into the request arena match nvim 0.12.6.

Covers nvim_get_color_map and color-name lookup (the static color table),
nvim_get_proc_children (results and errors), nvim_list_uis over RPC with
term_name, the ext_tabline tabline_update event via vim.ui_attach,
nvim_call_atomic (results, a failing call, malformed calls), nvim_paste line
splitting (embedded NUL, CRLF) and nvim_eval_statusline highlights; through
Vimscript and Lua.

Usage: api_arena_build_parity.py [rvi-binary]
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

" color table: size, first/last entries, case-insensitive lookup
let s:map = nvim_get_color_map()
call Try('color count', 'len(s:map)')
call Try('color first/last', '[s:map.AliceBlue, s:map.YellowGreen, s:map.Red, get(s:map, "NoSuch", -7)]')
call Try('color keys sample', 'sort(keys(s:map))[0:4] + sort(keys(s:map))[-3:]')
for n in ['AliceBlue', 'aliceblue', 'YellowGreen', 'YELLOWGREEN', 'Grey50', 'LightGoldenrodYellow', 'NoSuchColor', 'fg', '#123456', '']
  call Try('color by name ' .. n, 'nvim_get_color_by_name(' .. string(n) .. ')')
endfor
call LuaTry('color map', '{vim.api.nvim_get_color_map().DarkOrange, vim.tbl_count(vim.api.nvim_get_color_map())}')
hi ProbeColor guifg=yellowgreen guibg=AliceBlue
call Try('hl by color name', 'nvim_get_hl(0, {"name": "ProbeColor"})')

" highlight definitions: each is set in the global and in another namespace, then read back
let s:ns = nvim_create_namespace('probe')
for d in ["{'fg': 'Red', 'bg': '#102030', 'sp': 5}", "{'foreground': 'Red', 'background': 'NONE', 'special': ''}",
      \ "{'fg': 'NoSuch'}", "{'fg': 'NoSuch' . nr2char(10)}", "{'bg': v:true}", "{'sp': []}", "{'ctermfg': 'NoSuch'}",
      \ "{'ctermfg': 'Red', 'ctermbg': 7}", "{'ctermbg': {}}", "{'ctermfg': 'NONE'}", "{'blend': 100}", "{'blend': 101}", "{'blend': -1}",
      \ "{'cterm': {'bold': v:true, 'underdotted': v:true, 'nocombine': v:true}, 'italic': v:true}", "{'cterm': {'nokey': v:true}}",
      \ "{'cterm': {'bold': 'x'}}", "{'cterm': 'bold'}", "{'nokey': 1}", "{'underline': v:true, 'undercurl': v:true, 'strikethrough': v:true}",
      \ "{'link': 'Search'}", "{'link': 'Search', 'fg': 'Red'}", "{'link_global': 'Search'}", "{'link': []}",
      \ "{'update': v:true, 'bold': v:true}", "{'update': v:true, 'bold': v:false, 'fg': 'fg'}", "{'default': v:true, 'fg': 'Blue'}",
      \ "{'default': v:true, 'force': v:true, 'fg': 'Blue'}", "{'reverse': v:true, 'fg_indexed': v:true, 'fg': 1, 'bg_indexed': v:true}", '{}']
  for ns in [0, s:ns]
    call Try('set_hl ' .. d .. (ns ? ' ns' : ''), 'nvim_set_hl(' .. ns .. ', "ProbeDef", ' .. d .. ')')
    call Try('  get', 'nvim_get_hl(' .. ns .. ', {"name": "ProbeDef"})')
    call Try('  get, no link', 'nvim_get_hl(' .. ns .. ', {"name": "ProbeDef", "link": v:false})')
  endfor
  call Try('  listed', 'execute("hi ProbeDef")')
  call Try('  attributes', 'map(["name", "fg", "bg", "sp", "fg#", "bg#", "sp#", "font", "bold", "italic", "ul", "undercurl", "zz"], {_, w -> [synIDattr(hlID("ProbeDef"), w, "gui"), synIDattr(hlID("ProbeDef"), w, "cterm"), synIDattr(9999, w)]})')
endfor
call Try('hl by id', 'nvim_get_hl_by_id(hlID("ProbeColor"), v:true)')
call Try('hl by id, bad', 'nvim_get_hl_by_id(99999, v:true)')
for c in ['hi ProbeDef guifg', 'hi ProbeDef =x', 'hi ProbeDef guifg=', "hi ProbeDef guifg='a", 'hi ProbeDef gui=nope', 'hi ProbeDef ctermfg=nope',
      \ 'hi ProbeDef nokey=1', 'hi link ProbeDef', 'hi link A B C', 'hi ProbeNone', 'hi ProbeDef ctermfg=5 guifg=Red gui=bold,italic guisp=bg',
      \ 'hi clear ProbeDef', 'hi ProbeDef NONE', 'hi! link ProbeDef Search', 'hi link ProbeDef NONE', 'hi default ProbeDef guifg=Blue']
  call Try(c, 'execute(' .. string(c) .. ')')
  call Try('  get', 'nvim_get_hl(0, {"name": "ProbeDef"})')
endfor

" process children
let s:job = jobstart(['sleep', '5'])
sleep 100m
call Try('proc children', 'len(nvim_get_proc_children(getpid())) >= 1')
call Try('proc children type', 'type(nvim_get_proc_children(getpid()))')
call Try('proc children none', 'nvim_get_proc_children(jobpid(s:job))')
call Try('proc children zero', 'nvim_get_proc_children(0)')
call Try('proc children neg', 'nvim_get_proc_children(-1)')
call LuaTry('proc children', 'vim.api.nvim_get_proc_children(vim.fn.jobpid(' .. s:job .. '))')
call jobstop(s:job)

" nvim_list_uis: none locally, one attached UI over RPC
call Try('list_uis', 'nvim_list_uis()')
let s:ch = jobstart([v:progpath, '--clean', '--headless', '--embed'], {'rpc': v:true})
call rpcrequest(s:ch, 'nvim_ui_attach', 40, 10, {'rgb': v:false, 'ext_tabline': v:true, 'term_name': 'xterm-probe', 'term_colors': 88})
call Try('rpc list_uis', 'map(rpcrequest(s:ch, "nvim_list_uis"), {_, u -> filter(u, {k -> k !=# "chan"})})')
call rpcrequest(s:ch, 'nvim_ui_detach')
call Try('rpc list_uis detached', 'rpcrequest(s:ch, "nvim_list_uis")')
call jobstop(s:ch)

" ext_tabline: tabline_update events through vim.ui_attach
lua << EOF
_G.tl_events = {}
local ns = vim.api.nvim_create_namespace('probe_tabline')
vim.ui_attach(ns, { ext_tabline = true }, function(event, ...)
  if event == 'tabline_update' then
    local curtab, tabs, curbuf, bufs = ...
    local t = {}
    for _, tab in ipairs(tabs) do t[#t + 1] = { tab = type(tab.tab), name = tab.name } end
    local b = {}
    for _, buf in ipairs(bufs) do b[#b + 1] = { buffer = type(buf.buffer), name = buf.name } end
    _G.tl_events[#_G.tl_events + 1] = { curtab = type(curtab), tabs = t, curbuf = type(curbuf), buffers = b }
  end
end)
_G.tl_ns = ns
EOF
edit tl_one.txt
tabnew tl_two.txt
split tl_three.txt
enew
setlocal nobuflisted
redraw!
call LuaTry('tabline last', '_G.tl_events[#_G.tl_events]')
call Try('tabline fired', 'luaeval("#_G.tl_events") > 0')
lua vim.ui_detach(_G.tl_ns)
tabonly!
only!

" nvim_call_atomic (RPC only)
let s:ch = jobstart([v:progpath, '--clean', '--headless', '--embed'], {'rpc': v:true})
call rpcrequest(s:ch, 'nvim_set_var', 'probe_x', [1, {'a': 'b'}])
call Try('atomic ok', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", ["1+1"]], ["nvim_get_var", ["probe_x"]], ["nvim_list_uis", []]])')
call Try('atomic fail 2nd', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", ["1+1"]], ["nvim_get_var", ["nope_var"]], ["nvim_eval", ["3"]]])')
call Try('atomic fail 1st', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", ["1+"]]])')
call Try('atomic empty', 'rpcrequest(s:ch, "nvim_call_atomic", [])')
call Try('atomic bad item', 'rpcrequest(s:ch, "nvim_call_atomic", [1])')
call Try('atomic bad size', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval"]])')
call Try('atomic bad name', 'rpcrequest(s:ch, "nvim_call_atomic", [[1, []]])')
call Try('atomic bad args', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", 1]])')
call Try('atomic no fn', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", ["1"]], ["nvim_no_such", []]])')
call Try('atomic after', 'rpcrequest(s:ch, "nvim_eval", "40+2")')
call jobstop(s:ch)

" sizes around a chunk of the arena, and many values in one answer: nothing is lost, cut or mixed up
let s:ch = jobstart([v:progpath, '--clean', '--headless', '--embed'], {'rpc': v:true})
for n in [0, 1, 41, 42, 43, 63, 64, 65, 85, 86, 127, 128, 129, 300, 5000]
  let s:list = range(n)
  let s:texts = map(range(n), {_, v -> repeat('x', v % 7) .. v})
  let s:nested = map(range(n), {_, v -> [v, {'k' .. (v): [v + 0.5, 't' .. v]}, []]})
  let s:dict = {}
  for i in range(n) | let s:dict['key' .. i] = i % 3 ? i : [i, 'v' .. i] | endfor
  for name in ['list', 'texts', 'nested', 'dict']
    call rpcrequest(s:ch, 'nvim_set_var', 'probe', s:[name])
    call Try('size ' .. n .. ' ' .. name, 'rpcrequest(s:ch, "nvim_get_var", "probe") ==# s:' .. name)
    call Try('size ' .. n .. ' ' .. name .. ' len', 'len(rpcrequest(s:ch, "nvim_eval", "g:probe"))')
    call Try('size ' .. n .. ' ' .. name .. ' lua', 'luaeval("vim.deep_equal(vim.rpcrequest(_A[1], \"nvim_get_var\", \"probe\"), _A[2])", [s:ch, s:' .. name .. '])')
  endfor
endfor
for n in [2046, 2047, 2048, 2049, 4094, 4095, 4096, 4097, 100000]
  let s:lines = [repeat('a', n), '', repeat('é', n), 'end']
  call rpcrequest(s:ch, 'nvim_buf_set_lines', 0, 0, -1, v:true, s:lines)
  call Try('text ' .. n, 'rpcrequest(s:ch, "nvim_buf_get_lines", 0, 0, -1, v:true) ==# s:lines')
  call Try('text ' .. n .. ' cut', 'map(rpcrequest(s:ch, "nvim_buf_get_text", 0, 0, 1, 2, 3, {}), {_, t -> len(t)})')
endfor
call jobstop(s:ch)

" nvim_paste line splitting
enew!
lua vim.api.nvim_paste('one\ntwo\0nul\r\nthree\r\n', false, -1)
call Try('paste lines', 'getline(1, "$")')
enew!
lua vim.api.nvim_paste('a\r\nb\rc\n\nlast', true, -1)
call Try('paste crlf', 'getline(1, "$")')
enew!
lua vim.api.nvim_paste('', false, -1)
call Try('paste empty', 'getline(1, "$")')

" nvim_eval_statusline highlights and str
hi User1 guifg=red
hi User3 guifg=blue
call setline(1, 'status')
for s in ['%1*a%3*b%*c%#Search#d', 'plain', '', '%=%l%#NoSuchGroup#x', '%#Error#%-10.5(abc%)%0*end', '%#StatusLine#x', '%#WinBar#x', 'a%#Error#b%*c', '%1*u']
  call Try('stl ' .. s, 'nvim_eval_statusline(' .. string(s) .. ', {"highlights": v:true})')
  call Try('stl winbar ' .. s, 'nvim_eval_statusline(' .. string(s) .. ', {"highlights": v:true, "use_winbar": v:true})')
  call Try('stl tabline ' .. s, 'nvim_eval_statusline(' .. string(s) .. ', {"highlights": v:true, "use_tabline": v:true})')
endfor
call Try('stl statuscol combine', 'nvim_eval_statusline("%s%#SignColumn#x%#LineNr#y", {"highlights": v:true, "use_statuscol_lnum": 1})')
call LuaTry('stl', 'vim.api.nvim_eval_statusline("%1*x%*y", {highlights = true})')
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
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("api_arena_build_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 55:
        print("api_arena_build_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("api_arena_build_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"api_arena_build_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"api_arena_build_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
