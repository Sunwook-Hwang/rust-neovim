#!/usr/bin/env python3
"""The dicts of API and builtin functions have their keys in the order of nvim 0.12.6.

string(), :echo, keys(), items() and `for` show the order of the hash table of a dict, and that
depends on the order in which its keys were added. rvim's api metadata had the keys of every
function and UI event in another order, so string(api_info()) and `--api-info` differed.

Every value is taken in Vim script: a dict that goes through a Lua table loses its order
(also inside nvim: nvim_get_proc()). The
editor under test runs in a terminal of the oracle, so that nvim_list_uis() has a UI to show.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
let g:out = []
" The keys in their order, at every level.
function Order(value)
  if type(a:value) == v:t_dict
    return map(items(a:value), {_, item -> [item[0], Order(item[1])]})
  elseif type(a:value) == v:t_list
    return map(copy(a:value), {_, item -> Order(item)})
  endif
  return type(a:value)
endfunction
" One line, without the values that differ between two runs.
function Same(text)
  let l:text = substitute(a:text, "'\\(pid\\|time\\|time_cur\\|lastused\\)': \\zs\\d\\+", 'N', 'g')
  return substitute(substitute(l:text, "\n", ' ', 'g'), '\V' .. escape($VIMRUNTIME, '\'), '$VIMRUNTIME', 'g')
endfunction
function Show(name, value)
  call add(g:out, a:name .. ' order ' .. string(Order(a:value)))
  if type(a:value) == v:t_dict
    call add(g:out, a:name .. ' keys ' .. string(keys(a:value)))
  endif
  " These have counters, the time or the directory of the editor in their values.
  if a:name !~ 'nvim_get_context\|nvim_get_all_options_info\|nvim__.*stats'
    call add(g:out, a:name .. ' string ' .. Same(string(a:value)))
    call add(g:out, a:name .. ' echo ' .. Same(execute('echo a:value')))
  endif
endfunction
function Take(name)
  try
    let l:value = eval(a:name)
  catch
    let l:value = v:exception
  endtry
  call Show(a:name, l:value)
endfunction
function Event(name)
  call Show('v:event ' .. a:name, deepcopy(v:event))
endfunction

set noswapfile shortmess+=IcF hidden undolevels=100
call setline(1, ['one two', 'two (three)', 'three', 'four'])
let g:ns = nvim_create_namespace('order')
call nvim_buf_set_extmark(0, g:ns, 0, 1, {'end_row': 1, 'end_col': 2, 'hl_group': 'Error', 'priority': 7, 'sign_text': 'S', 'number_hl_group': 'Search', 'virt_text': [['a', 'Error'], ['b', ['Search', 'Error']]], 'virt_lines': [[['c', 'Error']]], 'url': 'u', 'conceal': 'x', 'spell': v:true, 'hl_eol': v:true, 'right_gravity': v:false, 'invalidate': v:true})
call nvim_buf_set_extmark(0, g:ns, 2, 0, {'virt_text': [['a', 'Error']], 'virt_text_pos': 'overlay', 'hl_mode': 'combine', 'line_hl_group': 'Error', 'cursorline_hl_group': 'Error', 'virt_text_hide': v:true, 'ephemeral': v:false, 'undo_restore': v:false, 'strict': v:false})
call nvim_set_hl(0, 'OrderA', {'fg': '#112233', 'bg': 'Red', 'sp': 'Blue', 'bold': v:true, 'italic': v:true, 'undercurl': v:true, 'reverse': v:true, 'blend': 20, 'ctermfg': 3, 'ctermbg': 4, 'cterm': {'bold': v:true, 'underline': v:true, 'nocombine': v:true}, 'default': v:true})
call nvim_set_hl(0, 'OrderB', {'link': 'OrderA'})
call nvim_set_hl(g:ns, 'OrderC', {'fg': 1, 'strikethrough': v:true})
nnoremap <silent> <nowait> <expr> gx1 'x'
inoremap <buffer> <script> gx2 <C-o>x
vmap <unique> gx3 y
call nvim_set_keymap('n', 'gx4', 'x', {'desc': 'd', 'noremap': v:true, 'replace_keycodes': v:true, 'expr': v:true})
iabbrev <buffer> teh the
command -nargs=* -bang -range=% -complete=customlist,Order -bar -register OrderOne echo 1
command -buffer -nargs=1 -count=3 -addr=windows -complete=file -keepscript OrderTwo echo 2
command -nargs=? -bang -bar OrderBad echo 3
command OrderThree echo 3
sign define OrderSign text=>> texthl=Error linehl=Search numhl=Error culhl=Search priority=4
sign place 3 line=2 name=OrderSign group=g priority=5 buffer=1
menu Order.One :echo 1<CR>
menu <silent> Order.Two\ x<Tab>gx :echo 2<CR>
amenu 10.20 Order.Sub.Three :echo 3<CR>
tmenu Order.One tip
augroup Order
  autocmd BufReadPost *.order ++once ++nested echo 1
  autocmd User OrderUser echo 2
augroup END
call setqflist([], ' ', {'title': 't', 'context': {'a': 1, 'b': 2}, 'items': [{'bufnr': 1, 'lnum': 2, 'col': 3, 'end_lnum': 4, 'end_col': 5, 'vcol': 0, 'nr': 6, 'text': 'x', 'type': 'E', 'module': 'm', 'pattern': 'p', 'user_data': {'z': 1, 'y': 2}}]})
call setloclist(0, [{'bufnr': 1, 'lnum': 1, 'text': 'l'}])
call settagstack(win_getid(), {'items': [{'tagname': 't', 'from': [1, 1, 1, 0]}]})
normal! G
normal! gg
normal! "ayw
normal! dd
undo
redo
mark a
mark A
normal! fo
let @/ = 'two'
let g:float = nvim_open_win(0, v:false, {'relative': 'editor', 'row': 2, 'col': 3, 'width': 10, 'height': 4, 'border': 'rounded', 'title': 'T', 'footer': [['F', 'Error']], 'style': 'minimal', 'zindex': 60, 'focusable': v:false, 'mouse': v:true, 'hide': v:false, 'fixed': v:true, 'noautocmd': v:true})
let g:timer = timer_start(100000, 'Order', {'repeat': 3})
let g:job = jobstart(['cat'], {'pty': v:false})
split
let w:order = 1
let t:order = 1
let b:order = 1

for s:name in [
      \ 'api_info()', 'nvim_get_api_info()', 'nvim_get_mode()',
      \ "nvim_get_hl(0, {'name': 'OrderA'})", "nvim_get_hl(0, {'name': 'OrderB'})", "nvim_get_hl(0, {'name': 'OrderB', 'link': v:false})",
      \ 'nvim_get_hl(g:ns, {})', 'nvim_get_hl(0, {})', "nvim_get_hl_by_name('OrderA', v:true)", "nvim_get_hl_by_name('OrderA', v:false)",
      \ "nvim_get_keymap('n')", "nvim_get_keymap('v')", "nvim_get_keymap('i')", "nvim_buf_get_keymap(0, 'i')", "nvim_buf_get_keymap(0, 'ia')",
      \ "maparg('gx1', 'n', 0, 1)", "maparg('gx2', 'i', 0, 1)", "maparg('teh', 'i', 1, 1)", 'maplist()', 'maplist(1)',
      \ "nvim_buf_get_extmarks(0, g:ns, 0, -1, {'details': v:true})", "nvim_buf_get_extmarks(0, -1, 0, -1, {'details': v:true})",
      \ "nvim_buf_get_extmark_by_id(0, g:ns, 1, {'details': v:true})", "nvim_buf_get_extmark_by_id(0, g:ns, 1, {'details': v:true, 'hl_name': v:false})",
      \ "nvim_buf_get_extmark_by_id(0, g:ns, 2, {'details': v:true})",
      \ 'nvim_get_commands({})', 'nvim_buf_get_commands(0, {})', "nvim_get_commands({'builtin': v:false})", 'nvim_list_uis()',
      \ 'nvim_get_chan_info(1)', 'nvim_get_chan_info(g:job)', 'nvim_get_chan_info(0)', 'nvim_get_chan_info(99)', 'nvim_list_chans()',
      \ 'getbufinfo()', 'getbufinfo(1)', "getbufinfo({'buflisted': 1})", 'getwininfo()', 'getwininfo(win_getid())', 'gettabinfo()', 'getbufvar(1, "")', 'getwinvar(1, "")', 'gettabvar(1, "")',
      \ "getbufvar(1, '&')", "getwinvar(1, '&')", 'nvim_get_color_map()', 'nvim_get_namespaces()', 'nvim_get_context({})', 'nvim_win_get_config(g:float)', 'nvim_win_get_config(0)',
      \ "nvim_get_option_info2('list', {})", "nvim_get_option_info2('winhighlight', {})", "nvim_get_option_info2('scrolloff', {'win': 0})", 'nvim_get_all_options_info()',
      \ "nvim_parse_cmd('3OrderOne! a b', {})", "nvim_parse_cmd('silent! tab vertical 2split foo', {})", "nvim_parse_cmd('/x/,$delete a', {})", "nvim_parse_cmd('OrderOne', {})",
      \ "nvim_eval_statusline('%#Error#a%*b%f', {'highlights': v:true, 'maxwidth': 20})", "nvim_eval_statusline('%s%l', {'use_statuscol_lnum': 1, 'highlights': v:true})",
      \ "nvim_get_autocmds({'group': 'Order'})", "nvim_get_autocmds({'event': 'User'})", "nvim_exec2('echo 1', {'output': v:true})", 'nvim_exec2("", {})',
      \ "nvim_parse_expression('a + b(1, [2], {3 : 4}).c', 'm', v:true)", "nvim_parse_expression('1 +', '', v:false)", 
      \ 'nvim_win_text_height(0, {})', "nvim_buf_get_mark(0, 'a')", 'nvim_get_vvar("event")', 'nvim_win_get_position(0)',
      \ "getqflist({'all': 1})", 'getqflist()', "getloclist(0, {'all': 1})", 'getloclist(0)', 'gettagstack()', 'getcharsearch()', "getreginfo('a')", "getreginfo('\"')", 'getmarklist()', 'getmarklist(1)',
      \ 'getjumplist()', 'getchangelist()', 'undotree()', 'complete_info()', "complete_info(['mode', 'items', 'selected', 'matches', 'completed', 'preinserted_text'])", 'searchcount()', 'winsaveview()', "menu_get('')", "menu_get('Order', 'n')", 'menu_info("Order.One")',
      \ 'sign_getdefined()', "sign_getplaced(1, {'group': '*'})", 'getscriptinfo()', "getscriptinfo({'sid': 1})", 'getmousepos()', 'screenpos(0, 1, 1)', 'timer_info()', 'timer_info(g:timer)',
      \ "synconcealed(1, 1)", 'getmatches()', 'getcmdscreenpos()', "getregionpos([0, 1, 1, 0], [0, 2, 2, 0])", 'getcellwidths()', 'getstacktrace()', 'wildmenumode()',
      \ "getcompletiontype('echo ')", "json_decode('{\"b\": 1, \"a\": {\"z\": 1, \"y\": [{\"q\": 1, \"p\": 2}]}, \"c\": 3}')",
      \ "deepcopy(getwininfo()[0])", "copy(nvim_get_mode())", "extend(nvim_get_mode(), getwininfo()[0])", "swapinfo('none')", 'swapfilelist()', "nvim__stats()", "nvim__id_dict({'b': 1, 'a': {'d': 1, 'c': 2}})", "msgpackparse(msgpackdump([api_info().version]))",
      \ "digraph_getlist()", 'reg_recording()', 'charclass("a")', "eval('{\"blocking\": 1, \"mode\": 2}')", 'sockconnect', "winlayout()", 'getfontname()', 'spellbadword("teh")', "nvim__buf_stats(0)", "nvim_get_runtime_file('x', 0)",
      \ ]
  call Take(s:name)
endfor

autocmd TextYankPost * call Event('TextYankPost')
autocmd DirChangedPre * call Event('DirChangedPre')
autocmd DirChanged * call Event('DirChanged')
autocmd ModeChanged * call Event('ModeChanged')
autocmd OptionSet * call Event('OptionSet')
autocmd CmdlineEnter,CmdlineChanged,CmdlineLeave * call Event('Cmdline')
autocmd RecordingEnter,RecordingLeave * call Event('Recording')
autocmd WinScrolled,WinResized * call Event('Win')
autocmd CompleteChanged,CompleteDone,CompleteDonePre * call Event('Complete')
autocmd CompleteChanged,CompleteDone * call Take('v:completed_item')
autocmd CompleteChanged * call Take('complete_info()')
autocmd InsertCharPre,InsertEnter,InsertLeave * call Event('Insert')
autocmd BufEnter,BufLeave,WinEnter,WinClosed,TabNew,TabClosed,User * call Event('Buf')
autocmd SafeState,MenuPopup,TermClose,ChanInfo,ChanOpen,UIEnter,Signal * call Event('Other')
normal! yy
normal! "byiw
normal! Vjd
call feedkeys("ccxyz\<Esc>vj\<Esc>:echo 1\<CR>qcq", 'tx')
call setline(1, ['alpha', 'alpine', ''])
call feedkeys("3Gal\<C-n>\<C-n>\<C-y>\<Esc>", 'tx')
call feedkeys("3GS\<C-r>=execute('call complete(1, [{\"word\": \"w1\", \"abbr\": \"a\", \"menu\": \"m\", \"info\": \"i\", \"kind\": \"k\", \"user_data\": {\"b\": 1, \"a\": 2}}, \"w2\"])')\<CR>\<C-n>\<C-y>\<Esc>", 'tx')
set list
lcd .
cd /
tabnew
tabclose
doautocmd User x
vsplit
redraw
resize 3
redraw
call Take('getwininfo()')
call Take('undotree()')
call writefile(g:out, $OUT)
call writefile([], $OUT .. '.done')
"""

DRIVER = r"""
vim.fn.jobstart({ vim.env.EDITOR_UNDER_TEST, '--clean', '-n', '-i', 'NONE', '-S', 't.vim' },
  { pty = true, width = 100, height = 30, env = { VIMRUNTIME = vim.env.EDITOR_RUNTIME, TERM = 'xterm-256color' } })
vim.wait(60000, function() return vim.uv.fs_stat(vim.env.OUT .. '.done') ~= nil end)
vim.cmd('qa!')
"""


def run(binary: str, driver: str) -> list[str]:
    with same_directory() as home:
        (home / "t.vim").write_text(SCRIPT, encoding="utf-8")
        (home / "t.lua").write_text(DRIVER, encoding="utf-8")
        env = editor_env(driver, home, OUT=str(home / "out"), EDITOR_UNDER_TEST=binary)
        env["EDITOR_RUNTIME"] = editor_env(binary, home)["VIMRUNTIME"]
        done = subprocess.run(
            [driver, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=env, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").splitlines()


def api_info(binary: str) -> str:
    with same_directory() as home:
        done = subprocess.run(
            [binary, "--api-info"], env=editor_env(binary, home), capture_output=True, timeout=60, check=True
        )
        return "--api-info order " + done.stdout.decode("latin1")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    oracle = str(oracle_path())
    got, want = run(rvim, oracle), run(oracle, oracle)
    assert len(got) == len(want) > 700, (len(got), len(want))
    # The metadata as RPC clients get it. Every release of nvim has an order of its own, rvim that of the macOS release,
    # which nvim_version_parity.py compares with this file.
    got.append(api_info(rvim))
    want.append("--api-info order " + (Path(__file__).parent / "fixtures/nvim_api_info.mpack").read_bytes().decode("latin1"))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        at = next((i for i, (a, b) in enumerate(zip(ours, theirs)) if a != b), 0)
        head, start = ours.split(" order ")[0][:80], max(at - 80, 0)
        print(f"FAIL {head}\n     rvim …{ours[start : at + 120]}\n     nvim …{theirs[start : at + 120]}")
    print(f"dict key order: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
