#!/usr/bin/env python3
"""The dictionaries that the editor itself fills, against nvim 0.12.6: keys, types, values and locks.

Each case makes one of them (the answer of a function, or `v:event` of an autocommand) and compares
its text; keys with a NUL and keys that are taken come in through the API. A case runs under `:try`
and under `:silent!`, see dict_typed_reads_parity.py.
usage: dict_builders_parity.py [binary]
"""

from dict_typed_reads_parity import compare


def event(name: str, *commands: str) -> str:
    """`v:event` of each `name` event that the commands cause, and whether it is locked."""
    steps = ", ".join(f"execute({command!r}, 'silent!')" for command in commands)
    seen = f"au {name} * call add(g:seen, [copy(v:event), islocked('v:event')])"
    return f"[execute({seen!r}), {steps}, execute('au! {name}'), g:seen]"


LINES = "call setline(1, ['one two', 'three', 'four'])"
QF = "call setqflist([{'bufnr':bufnr(),'lnum':2,'col':3,'end_lnum':3,'end_col':1,'text':'t','type':'E','nr':7,'module':'m','pattern':'p','user_data':{'a':[1]}},{'text':''}], 'r')"
CASES = [(call, "{}", f"let g:seen = [] | {setup}") for call, setup in [
    (event("ModeChanged", "normal! v\\<Esc>", "normal! V"), LINES),
    (event("TextYankPost", "normal! yy", 'normal! "ayiw', "normal! dd", "normal! vly"), LINES),
    (event("RecordingLeave", "call feedkeys('qaxq', 'xt')"), LINES),
    (event("CmdlineEnter", "call feedkeys(':\\<Esc>', 'xt')"), LINES),
    (event("CmdlineLeave", "call feedkeys(':\\<Esc>/x\\<CR>', 'xt')"), LINES),
    (event("CmdlineChanged", "call feedkeys(':ab\\<Esc>', 'xt')"), LINES),
    (event("CompleteDone", "call feedkeys('otw\\<C-n>\\<C-y>\\<Esc>', 'xt')"), LINES),
    (event("CompleteChanged", "call feedkeys('ot\\<C-n>\\<C-n>\\<Esc>', 'xt')"), LINES),
    (event("InsertLeave", "call feedkeys('ot\\<C-n>\\<Esc>', 'xt')") + " + [v:completed_item]", LINES),
    ("map(undotree(), {k, v -> k =~ 'time' ? 0 : k == 'entries' ? map(v, {_, e -> sort(keys(e))}) : v})",
     LINES + " | silent undo | call setline(1, 'x') | silent undo 0"),
    ("undotree(99)", LINES),
    ("getmousepos()", LINES),
    ("getscriptinfo({'sid': 1})[0]->keys()", LINES),
    ("getscriptinfo({'name': 'run.vim'})->map({_, s -> [s.version, s.autoload, sort(keys(s))]})", LINES),
    ("getqflist()", QF),
    ("getqflist({'all': 1, 'items': 1})->filter({k, _ -> k != 'changedtick'})", QF),
    ("getqflist({'nr': 9, 'all': 1})", QF),
    ("getloclist(0, {'all': 1})", LINES),
    ("getqflist({'quickfixtextfunc': 1, 'context': 1, 'title': 1})",
     "call setqflist([], ' ', {'context': {'x': 1}, 'title': '', 'quickfixtextfunc': 'len'})"),
    ("[setqflist([], 'r', {'quickfixtextfunc': {i -> [add(g:seen, i), ['a','b']][1]}, 'items': [{'text':'a'},{'text':'b'}]}), execute('copen | cclose'), g:seen]", LINES),
    ("getmarklist() + getmarklist(bufnr())", LINES + " | mark A | mark b"),
    ("swapinfo('/nonexistent')", LINES),
    ("swapinfo('/etc/hosts')", LINES),
    ("sort(keys(swapinfo(swapname(''))))", LINES),
    ("menu_info('Zv')", "menu Zv.One.Two :x<CR> | menu <silent> <script> Zv.Three y"),
    ("[menu_info('Zv.Three'), menu_info('Zv.One', 'i'), menu_info('Zv.None'), menu_info('Zv.Three', 'v')]",
     "nmenu <silent> <script> &Zv.&Three<Tab>act y | tmenu Zv.Three tip"),
    ("menu_get('Zv')", "nmenu <silent> &Zv.&Three<Tab>act y | noremenu Zv.One.Two :x<CR> | tmenu Zv.Three tip"),
    ("[pum_getpos(), maparg('none', 'n', 0, 1), getreginfo('a'), getreginfo('_')]", LINES),
    ("getreginfo()", LINES + " | normal! yy"),
    ("[funcref('len')->get('arity'), {a, b=1, *c -> 0}]", LINES),
    ("get({a, ... -> 0}, 'arity')", LINES),
    ("[getbufvar('', '&')->keys()->sort(), getwinvar(0, '&')->filter({k, _ -> k =~ '^[a-m]'})]", LINES),
    ("[gettagstack(), gettagstack(99)]", "call settagstack(1, {'items': [{'tagname':'a','from':[0,1,1,0],'user_data':'u'}]})"),
    ("complete_info()", LINES),
    ("complete_info(['mode','pum_visible','items','matches','selected','completed','preinserted_text'])", LINES),
    ("[dictwatcheradd(g:w, '*', {d, k, v -> add(g:seen, [k, copy(v)])}), extend(g:w, {'a':1}), remove(g:w, 'a'), g:seen]",
     "let g:w = {}"),
    ("dictwatcheradd(g:w, '*', {d, k, v -> add(g:seen, [k, copy(v)])}) + execute('let g:w.a = [2] | let g:w.b = 0 | unlet g:w.a') + g:seen",
     "let g:w = {'a': 'x'}"),
    ("sort(keys(environ())) == sort(keys(environ()))", LINES),
    ("system(['sh', '-c', 'echo $TERM $ZV'])", "let $ZV = 'x'"),
    ("jobwait([jobstart(['sh', '-c', 'echo $ZV $COLORTERM'], {'env': {'ZV': 'y'}, 'pty': v:true, 'stdout_buffered': v:true, 'on_stdout': {i, d, e -> add(g:seen, [d, e])}})]) + g:seen", LINES),
    ("[jobwait([jobstart(['true'], extend({'n': 1}, g:o))]), keys(g:o), type(g:o.stdout)]",
     "let g:o = {'stdout_buffered': v:true}"),
    ("luaeval('{[\"a\\0b\"] = 1}')", LINES),
    ("luaeval('vim.api.nvim_set_var(\"zv\", {[\"a\\0b\"] = 1})') .. string(g:zv) .. get(g:zv, 'a')", LINES),
    ("luaeval('vim.api.nvim_exec_autocmds(\"User\", {data = {[\"a\\0b\"] = 1}})')", LINES),
    ("[json_decode('{\"a\":1,\"a\":2}'), json_decode('{\"\":1}'), json_decode('{\"a\\u0000\":1}')]", LINES),
    ("msgpackparse(0z82A1610193A1620304)", LINES),
    ("msgpackparse(0z81A1619301C081A162C3)", LINES),
    ("[taglist('zv'), taglist('zv', 'x.c')]",
     "call writefile(['zv\\tx.c\\t/^int zv$/;\"\\tf\\tline:3\\tname:dup\\tkind:v', 'zvb\\tx.c\\t7'], 'tags') | set tags=./tags,tags"),
    ("[execute('ltag /^zv'), getloclist(0)]",
     "call writefile(['zv\\tx.c\\t/^int zv$/;\"\\tf', 'zvb\\tx.c\\t7'], 'tags') | set tags=./tags,tags"),
    ("[execute('tag none', 'silent!'), g:seen]",
     "let &tagfunc = {p, f, i -> [add(g:seen, [p, f, sort(keys(i))]), []][1]}"),
    # Last: the directory stays changed.
    (event("DirChanged", "cd /", "lcd /usr", "tcd /"), LINES),
    (event("DirChangedPre", "cd /usr"), LINES),
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
