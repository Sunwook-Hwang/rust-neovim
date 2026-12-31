#!/usr/bin/env python3
"""API inputs (Array/Dict/String views) are decoded like nvim 0.12.6, results and errors.

Covers the API entries that read caller-supplied Arrays, Dicts and Strings:
nvim_buf_set_lines/set_text/put string lists, buffer and global marks by name,
keyset option dicts, user command attrs and nvim_cmd args/range, extmark
virt_text/virt_lines/hl_group chunk arrays, window border/bufpos/title arrays,
nvim_win_set_cursor, nvim_echo chunks, nvim_call_atomic, nvim_parse_expression
flags, nvim_get_context types, nvim__redraw range, nvim_feedkeys mode,
nvim_eval_statusline, nvim_input_mouse modifiers, and over RPC nvim_ui_attach
options and nvim_set_client_info version; empty and malformed inputs included.

Usage: api_input_views_parity.py [rvi-binary]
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

enew!
call setline(1, ['alpha', 'beta', 'gamma'])
" string arrays (check_strings) and set_text strings
call Try('set_lines empty', 'nvim_buf_set_lines(0, 0, 0, v:false, [])')
call Try('set_lines two', 'nvim_buf_set_lines(0, 3, 3, v:false, ["d", ""])')
call Try('set_lines nl', 'nvim_buf_set_lines(0, 0, 0, v:false, ["a\nb"])')
call Try('set_lines nonstr', 'nvim_buf_set_lines(0, 0, 0, v:false, ["a", 1])')
call Try('set_text one', 'nvim_buf_set_text(0, 0, 1, 0, 3, ["XY"])')
call Try('set_text empty item', 'nvim_buf_set_text(0, 0, 0, 0, 0, [""])')
call Try('set_text multi', 'nvim_buf_set_text(0, 1, 0, 1, 2, ["p", "", "q"])')
call Try('set_text none', 'nvim_buf_set_text(0, 0, 0, 0, 0, [])')
call Try('lines', 'getline(1, "$")')
call LuaTry('set_text', 'vim.api.nvim_buf_set_text(0, 0, 0, 0, 0, {"L"}) or vim.api.nvim_buf_get_lines(0, 0, -1, false)')
call Try('put empty', 'nvim_put([], "c", v:true, v:false)')
call Try('put two', 'nvim_put(["x", "y"], "l", v:true, v:false)')
call Try('lines put', 'getline(1, "$")')

" marks by API string name
call Try('set_mark a', 'nvim_buf_set_mark(0, "a", 2, 1, {})')
call Try('set_mark empty', 'nvim_buf_set_mark(0, "", 2, 1, {})')
call Try('set_mark long', 'nvim_buf_set_mark(0, "ab", 2, 1, {})')
call Try('get_mark empty', 'nvim_buf_get_mark(0, "")')
call Try('get_mark a', 'nvim_buf_get_mark(0, "a")')
call Try('del_mark empty', 'nvim_buf_del_mark(0, "")')
call Try('del_mark a', 'nvim_buf_del_mark(0, "a")')
call Try('set A', 'nvim_buf_set_mark(0, "A", 1, 0, {})')
call Try('nvim_get_mark empty', 'nvim_get_mark("", {})')
call Try('nvim_get_mark A', 'nvim_get_mark("A", {})[0:2]')
call Try('nvim_del_mark empty', 'nvim_del_mark("")')
call Try('nvim_del_mark a', 'nvim_del_mark("a")')
call Try('nvim_del_mark A', 'nvim_del_mark("A")')
call LuaTry('get_mark nil', 'pcall(vim.api.nvim_buf_get_mark, 0, "")')

" keyset dicts (dict_to_key)
call Try('opts bad key', 'nvim_buf_get_extmarks(0, -1, 0, -1, {"nope": 1})')
call Try('opts empty key', 'nvim_buf_get_extmarks(0, -1, 0, -1, {"": 1})')
call Try('opts bad type', 'nvim_buf_get_extmarks(0, -1, 0, -1, {"limit": "x"})')
call Try('exec2 opts', 'nvim_exec2("echo 1", {"output": v:true})')

" user commands and nvim_cmd
call Try('ucmd', 'nvim_create_user_command("ProbeA", "let g:pa = [<q-args>, <count>]", {"nargs": "*", "range": "%"})')
call Try('ucmd count', 'nvim_create_user_command("ProbeB", "let g:pb = <count>", {"count": 5})')
call Try('ucmd nargs bad', 'nvim_create_user_command("ProbeC", "echo", {"nargs": "x"})')
call Try('ucmd nargs empty', 'nvim_create_user_command("ProbeC", "echo", {"nargs": ""})')
call Try('ucmd range str', 'nvim_create_user_command("ProbeC", "echo", {"range": "x"})')
call Try('ucmd count str', 'nvim_create_user_command("ProbeC", "echo", {"count": "x"})')
call Try('ucmd list', 'map(nvim_get_commands({}), {k, v -> [v.nargs, v.range, v.count]})')
call Try('cmd args', 'nvim_cmd({"cmd": "ProbeA", "args": ["x", "y z"]}, {})')
call Try('cmd args empty', 'nvim_cmd({"cmd": "ProbeA", "args": []}, {})')
call Try('pa', 'g:pa')
call Try('cmd range', 'nvim_cmd({"cmd": "ProbeA", "range": [1, 2]}, {})')
call Try('pa range', 'g:pa')
call Try('cmd range 3', 'nvim_cmd({"cmd": "ProbeA", "range": [1, 2, 3]}, {})')
call Try('cmd range neg', 'nvim_cmd({"cmd": "ProbeA", "range": [-1]}, {})')
call Try('cmd count arg', 'nvim_cmd({"cmd": "ProbeB", "args": ["3"]}, {})')
call Try('pb', 'g:pb')
call Try('cmd echo', 'nvim_cmd({"cmd": "echo", "args": ["1+1"]}, {"output": v:true})')
call Try('cmd bad arg type', 'nvim_cmd({"cmd": "echo", "args": [[]]}, {"output": v:true})')
call LuaTry('cmd', 'vim.api.nvim_cmd({cmd = "echo", args = {"\"a\""}}, {output = true})')

" extmark chunk/hl arrays
let s:ns = nvim_create_namespace('')
let s:ns2 = nvim_create_namespace('probe_views')
call Try('ns empty name', 's:ns > 0')
call Try('ns named', 'nvim_get_namespaces()["probe_views"] == s:ns2')
hi ProbeA guifg=red
hi ProbeB guibg=blue
call Try('vt empty', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": []})')
call Try('vt empty chunk', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": [[]]})')
call Try('vt empty text', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": [[""]]})')
call Try('vt hl list empty', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": [["a", []]]})')
call Try('vt hl list', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": [["a", ["ProbeA", "ProbeB"]]]})')
call Try('vt bad chunk', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": ["a"]})')
call Try('vt too long', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_text": [["a", "ProbeA", 1]]})')
call Try('vl empty', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_lines": []})')
call Try('vl lines', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_lines": [[], [["x", "ProbeA"]]]})')
call Try('vl bad', 'nvim_buf_set_extmark(0, s:ns, 0, 0, {"virt_lines": ["x"]})')
call Try('hl_group list', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"end_col": 1, "hl_group": ["ProbeA", "ProbeB"]})')
call Try('hl_group list empty', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"end_col": 1, "hl_group": []})')
call Try('hl_group int', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"end_col": 1, "hl_group": 1})')
call Try('hl_group float', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"end_col": 1, "hl_group": 1.5})')
call Try('hl_eol int', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"hl_eol": 1})')
call Try('hl_eol str', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"hl_eol": "x"})')
call Try('hl_eol nil', 'luaeval("vim.api.nvim_buf_set_extmark(0, _A, 1, 0, {hl_eol = vim.NIL})", s:ns)')
call Try('sign_text empty', 'nvim_buf_set_extmark(0, s:ns, 1, 0, {"sign_text": ""})')
call Try('marks', 'nvim_buf_get_extmarks(0, s:ns, 0, -1, {"details": v:true})')
call Try('marks type empty', 'nvim_buf_get_extmarks(0, s:ns, 0, -1, {"type": ""})')
call Try('marks start list', 'nvim_buf_get_extmarks(0, s:ns, [0], -1, {})')
call Try('marks start empty', 'nvim_buf_get_extmarks(0, s:ns, [], -1, {})')
call Try('ns_set wins empty', 'nvim__ns_set(s:ns, {"wins": []})')

" window config arrays
let s:fb = nvim_create_buf(v:false, v:true)
call Try('border empty', 'nvim_open_win(s:fb, v:false, {"relative": "editor", "row": 1, "col": 1, "width": 5, "height": 2, "border": []})')
call Try('border pairs', 'nvim_win_get_config(nvim_open_win(s:fb, v:false, {"relative": "editor", "row": 1, "col": 1, "width": 5, "height": 2, "border": [["x", "ProbeA"], ["", ""]]})).border')
call Try('border bad pair', 'nvim_open_win(s:fb, v:false, {"relative": "editor", "row": 1, "col": 1, "width": 5, "height": 2, "border": [["x", "ProbeA", 1]]})')
call Try('border 3', 'nvim_open_win(s:fb, v:false, {"relative": "editor", "row": 1, "col": 1, "width": 5, "height": 2, "border": ["a", "b", "c"]})')
call Try('bufpos empty', 'nvim_open_win(s:fb, v:false, {"relative": "win", "row": 1, "col": 1, "width": 5, "height": 2, "bufpos": []})')
call Try('bufpos ok', 'nvim_win_get_config(nvim_open_win(s:fb, v:false, {"relative": "win", "row": 1, "col": 1, "width": 5, "height": 2, "bufpos": [1, 0]})).bufpos')
call Try('title chunks', 'nvim_win_get_config(nvim_open_win(s:fb, v:false, {"relative": "editor", "row": 1, "col": 1, "width": 5, "height": 2, "border": "single", "title": [["t", "ProbeA"]]})).title')
call Try('title empty chunks', 'nvim_open_win(s:fb, v:false, {"relative": "editor", "row": 1, "col": 1, "width": 5, "height": 2, "border": "single", "title": []})')
only!

" cursor, echo, call_atomic, parse_expression, context, redraw, runtime, feedkeys, statusline
call Try('cursor empty', 'nvim_win_set_cursor(0, [])')
call Try('cursor one', 'nvim_win_set_cursor(0, [1])')
call Try('cursor str', 'nvim_win_set_cursor(0, ["1", 0])')
call Try('cursor ok', 'nvim_win_set_cursor(0, [2, 1])')
call Try('cursor get', 'nvim_win_get_cursor(0)')
call Try('echo empty', 'nvim_echo([], v:false, {})')
call Try('echo empty text', 'nvim_echo([[""]], v:false, {})')
call Try('echo empty chunk', 'nvim_echo([[]], v:false, {})')
call Try('echo three', 'nvim_echo([["a", "ProbeA", 1]], v:false, {})')
call Try('echo nonlist', 'nvim_echo(["a"], v:false, {})')
call Try('echo hl', 'execute("call nvim_echo([[''hi'', ''ProbeA''], [''there'']], v:false, {})")')
call Try('echo int text', 'nvim_echo([[1]], v:false, {})')
call Try('echo hl int', 'execute("call nvim_echo([[''a'', 1]], v:false, {})")')
call Try('echo hl bad', 'nvim_echo([["a", []]], v:false, {})')
call Try('echo hl unknown', 'execute("call nvim_echo([[''a'', ''NoSuchHlProbe'']], v:false, {})")')
call Try('echo err hist', 'nvim_echo([["eé", "ProbeA"], ["", ""], ["z"]], v:true, {"err": v:true})')
call Try('echo hist', 'execute("1messages")')
call LuaTry('echo', 'pcall(vim.api.nvim_echo, {{"x", "ProbeB"}, {"y", 5}}, true, {})')
call Try('echo hist lua', 'execute("1messages")')
call Try('out_write empty', 'nvim_out_write("")')
call Try('pexpr no flags', 'nvim_parse_expression("a+b", "", v:false)')
call Try('pexpr flags', 'nvim_parse_expression("a+b", "mE", v:false)')
call Try('pexpr bad flag', 'nvim_parse_expression("a", "z", v:false)')
call Try('context types empty', 'sort(keys(nvim_get_context({"types": []})))')
call Try('context types', 'keys(nvim_get_context({"types": ["bufs", 1, "nope"]}))')
call Try('redraw range bad', 'nvim__redraw({"range": [1]})')
call Try('redraw range ok', 'nvim__redraw({"range": [0, 1]})')
call Try('get_runtime empty', 'nvim__get_runtime([], v:false, {"do_source": v:true})')
call Try('feedkeys empty mode', 'nvim_feedkeys("", "", v:false)')
call Try('feedkeys x mode', 'nvim_feedkeys("ix\<Esc>", "xn", v:false)')
call Try('after feedkeys', 'getline(1, "$")')
call Try('stl empty', 'nvim_eval_statusline("", {})')
call Try('stl text', 'nvim_eval_statusline("ab%=c", {"maxwidth": 10})')
call Try('stl expr', 'nvim_eval_statusline("%!\"x\"", {})')
call Try('stl hl', 'nvim_eval_statusline("%#ProbeA#a%*b", {"highlights": v:true})')
call Try('mouse empty mods', 'nvim_input_mouse("left", "press", "", 0, 0, 0)')
call Try('mouse mods', 'nvim_input_mouse("wheel", "up", "C-S", 0, 0, 0)')
call Try('mouse bad', 'nvim_input_mouse("nope", "press", "", 0, 0, 0)')

" RPC: ui_attach options dict, client_info version dict
let s:ch = jobstart([v:progpath, '--clean', '--headless', '--embed'], {'rpc': v:true})
call Try('atomic empty', 'rpcrequest(s:ch, "nvim_call_atomic", [])')
call Try('atomic two', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", ["1+1"]], ["nvim_get_current_line", []]])')
call Try('atomic bad', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval", ["1+"]], ["nvim_eval", ["2"]]])')
call Try('atomic shape', 'rpcrequest(s:ch, "nvim_call_atomic", [["nvim_eval"]])')
call Try('atomic nonlist', 'rpcrequest(s:ch, "nvim_call_atomic", ["x"])')
call Try('client_info empty', 'rpcrequest(s:ch, "nvim_set_client_info", "probe", {}, "remote", {}, {})')
call Try('client_info get', 'rpcrequest(s:ch, "nvim_get_chan_info", 0).client')
call Try('client_info major', 'rpcrequest(s:ch, "nvim_set_client_info", "probe", {"major": 1, "minor": 2}, "remote", {}, {})')
call Try('client_info get2', 'rpcrequest(s:ch, "nvim_get_chan_info", 0).client')
call Try('ui_attach bad', 'rpcrequest(s:ch, "nvim_ui_attach", 40, 10, {"nope": 1})')
call Try('ui_attach bad type', 'rpcrequest(s:ch, "nvim_ui_attach", 40, 10, {"rgb": 1})')
call Try('ui_attach empty', 'rpcrequest(s:ch, "nvim_ui_attach", 40, 10, {})')
call Try('ui_detach', 'rpcrequest(s:ch, "nvim_ui_detach")')
call jobstop(s:ch)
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
        return out.read_text(encoding="utf-8", errors="backslashreplace").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("api_input_views_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 120:
        print("api_input_views_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("api_input_views_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"api_input_views_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"api_input_views_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
