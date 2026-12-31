#!/usr/bin/env python3
"""The errors of the functions that take a dictionary, for a wrong argument, key or value, against nvim 0.12.6.

Each function gets, in the place of its dictionary, every other kind of value; then the dictionary
without each key that it needs, with a key that it does not know, and with every kind of value under
each key it reads. A case runs under `:try` and under `:silent!`, see dict_typed_reads_parity.py; the
answer, the state it leaves behind and the exact text of the errors are compared.
usage: options_dict_errors_parity.py [binary]
"""

from dict_typed_reads_parity import CALLS as KNOWN, compare

WRONG = "0 7 1.5 '' 'x' v:true v:null [] [1] [{}] {} 0z01".split(" ")
VALUES = "0 5 1.5 '' 'x' v:true v:null [] {} function('len') 0z01".split(" ")
MSGPACK = "{'_TYPE':v:msgpack_types.map,'_VAL':[['a',1]]}"
# As in dict_typed_reads_parity.py: what runs, the dictionary, the keys that get other values.
CALLS = [
    ("get(g:d, 'a')", "{'a':1}", "a"),
    ("get(g:d, 'a', 'none')", "{}", "b"),
    ("has_key(g:d, 'a')", "{'a':1}", "a"),
    ("[g:d.a, g:d['a']]", "{'a':1}", "a"),
    ("remove(g:d, 'a')", "{'a':1}", "a"),
    ("extend(g:d, {'a':2}, 'error')", "{'a':1}", "a"),
    ("extend({'a':2}, g:d, 'keep')", "{'b':1}", "a"),
    ("[keys(g:d), values(g:d), items(g:d)]", "{'a':1}", "a"),
    ("[g:d == {'a':1,'b':[2]}, g:d ==? {'a':'X'}, {'a':1,'c':2} == g:d]", "{'a':1,'b':[2]}", "a b c"),
    ("index([{}, {'a':1}, {'a':'x'}], g:d)", "{'a':1}", "a"),
    ("[assert_equal(g:d, {'a':1,'b':[2],'c':3}), remove(v:errors, 0, -1)]", "{'a':1,'b':[2]}", "a b c d"),
    ("[assert_equal({'a':1,'b':[2],'c':3}, g:d, 'why'), remove(v:errors, 0, -1)]", "{'a':1,'d':g:}", "a b"),
    ("[assert_notequal(g:d, {'a':1}), remove(v:errors, 0, -1)]", "{'a':1}", "a"),
    ("call('len', [[1]], g:d)", "{}", "a"),
    ("dictwatcheradd(g:d, 'a*', 'len') + dictwatcherdel(g:d, 'a*', 'len')", "{}", "a"),
    ("[json_encode(g:d), string(g:d), msgpackdump([g:d])]", MSGPACK, "_TYPE _VAL a"),
    ("luaeval('vim.inspect(_A)', g:d)", MSGPACK, "_TYPE _VAL a"),
    ("luaeval('vim.g.d', 0)", MSGPACK, "_TYPE _VAL a"),
    ("luaeval('{[\"a\\0b\"]={[\"\\0\"]=_A}}', g:d)", "{'a':1}", "a"),
    ("[ctxpush(), ctxset(g:d), map(ctxget(), {_, v -> len(v)}), ctxpop()]", "{'regs':[],'jumps':[]}", "regs jumps bufs gvars funcs"),
    ("getloclist(0, g:d)", "{}", "title nr id idx context items lines efm size winid qfbufnr filewinid"),
    ("[setloclist(0, [g:d]), getloclist(0)]", "{'bufnr':1,'lnum':2}", "bufnr lnum text"),
    ("termopen(['true'], g:d) > 0", "{}", "on_exit env cwd"),
    ("stdioopen(g:d)", "{}", "on_stdin on_print rpc stdin_buffered"),
    ("sockconnect('tcp', '127.0.0.1:1', g:d)", "{}", "rpc data_buffered on_data"),
    ("Job(['true'], g:d)", "{}", "on_stderr on_exit on_stdout env"),
    ("sign_unplacelist([g:d])", "{'id':4}", "id group buffer"),
    ("[win_splitmove(win_getid(), win_getid(), g:d), winnr('$')]", "{}", "vertical rightbelow"),
    ("nvim_set_hl(0, 'Zv', g:d) .. string(nvim_get_hl(0, {'name':'Zv'}))", "{}", "fg bg bold link default blend cterm nokey"),
    ("nvim_get_hl(0, g:d)", "{'name':'Search'}", "name id link create nokey"),
    ("nvim_open_win(0, v:false, g:d) > 0", "{'relative':'editor','row':1,'col':1,'width':3,'height':2}",
     "relative row col width height border title zindex focusable win style nokey"),
    ("nvim_buf_set_extmark(0, nvim_create_namespace('zv'), 0, 0, g:d) > 0", "{}",
     "id end_row end_col hl_group virt_text virt_text_pos virt_lines priority sign_text conceal nokey"),
    ("nvim_buf_get_extmarks(0, nvim_create_namespace('zw'), 0, -1, g:d)", "{}", "limit details type nokey"),
    ("nvim_create_autocmd('User', g:d) > 0", "{'command':'x'}", "command callback pattern group buffer once nested desc nokey"),
    ("nvim_create_augroup('zv', g:d) > 0", "{}", "clear nokey"),
    ("nvim_get_autocmds(g:d)", "{'group':'none'}", "group event pattern buffer nokey"),
    ("nvim_clear_autocmds(g:d)", "{'event':'User'}", "event pattern buffer group nokey"),
    ("nvim_exec_autocmds('User', g:d)", "{}", "pattern group buffer modeline data nokey"),
    ("[nvim_set_keymap('n', 'zv', 'x', g:d), maparg('zv', 'n')]", "{}", "noremap silent expr desc callback nokey"),
    ("nvim_exec2('echo 1', g:d)", "{}", "output nokey"),
    ("nvim_echo([['x']], v:false, g:d)", "{}", "verbose err kind nokey"),
    ("[nvim_create_user_command('Zv', 'x', g:d), nvim_del_user_command('Zv')]", "{}", "nargs bang range count complete desc force nokey"),
    ("nvim_get_option_value('shiftwidth', g:d)", "{}", "scope win buf filetype nokey"),
    ("nvim_set_option_value('shiftwidth', 8, g:d)", "{}", "scope win buf nokey"),
    ("nvim_win_set_config(0, g:d)", "{'width':20}", "relative width height split win nokey"),
    ("nvim_parse_cmd('echo 1', g:d)", "{}", "a"),
    ("nvim_cmd(g:d, {})", "{'cmd':'echo'}", "cmd args bang range count reg mods magic nargs nokey"),
    ("nvim_eval_statusline('x', g:d)", "{}", "winid maxwidth fillchar highlights use_winbar use_tabline use_statuscol_lnum nokey"),
    ("map(nvim_get_context(g:d), {_, v -> len(v)})", "{'types':['regs']}", "types nokey"),
]
CASES = [
    *((call, base, f"let g:d = {value}") for call, base, _ in [*KNOWN, *CALLS] for value in WRONG),
    *((call, base, "let g:d['nokey'] = 1") for call, base, _ in KNOWN),
    *(
        (call, base, change)
        for call, base, keys in CALLS
        for change in ["", *(f"call remove(g:d, '{key}')" for key in keys.split(" ") if f"'{key}':" in base),
                       *(f"let g:d['{key}'] = {value}" for key in keys.split(" ") for value in VALUES)]
    ),
]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
