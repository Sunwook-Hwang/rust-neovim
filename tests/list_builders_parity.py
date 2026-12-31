#!/usr/bin/env python3
"""The lists that the editor itself fills, against nvim 0.12.6: length, types, values and locks.

Each case makes one of them: the answer of a function, the arguments of a provider, `v:event` of an
autocommand, or what a decoder reads. A case runs under `:try` and under `:silent!`, see
dict_typed_reads_parity.py.
usage: list_builders_parity.py [binary]
"""

from dict_typed_reads_parity import compare

LINES = "call setline(1, ['one two', 'three', 'four'])"
FILES = "call mkdir('d/e', 'p') | call writefile(['1', '', '3'], 'd/a.x') | call writefile([], 'd/b.x') | call writefile(['v'], 'd/e/a.x')"
# A provider that keeps the name of the method and its arguments.
RUBY = ("call writefile(['let g:loaded_ruby_provider = 2', 'func provider#ruby#Call(method, args)',"
        " 'call add(g:seen, [a:method, a:args])', 'return 0', 'endfunc'], 'ruby.vim') | source ruby.vim | " + LINES)
CLIPBOARD = ("let g:clipboard = {'name':'t','copy':{'+':{l, t -> add(g:seen, [l, t])},'*':{l, t -> add(g:seen, [l, t])}},"
             "'paste':{'+':{-> [['p1', 'p2'], 'V']},'*':{-> 'text'}}} | unlet! g:loaded_clipboard_provider"
             " | runtime autoload/provider/clipboard.vim | " + LINES)
MENU = "amenu A.b :1<CR> | nmenu A.c.d :2<CR> | amenu ]H.x :3<CR>"
FUZZY = "let g:l = ['axb', 'ab', 'xaab', 'none', 'ab', {'t': 'ab'}, 7]"
CASES = [(call, "{}", f"let g:seen = [] | {setup}") for call, setup in [
    ("[len(digraph_getlist()), digraph_getlist()]", "silent! call digraph_set('zv', 'é')"),
    ("[len(digraph_getlist(1)), digraph_getlist(v:true)]", "silent! call digraph_setlist([['zv', '€'], ['a:', 'b']])"),
    ("map(maplist(), {_, m -> [m.lhs, get(m, 'rhs', ''), m.mode, m.buffer]})", "nmap zv x | imap <buffer> <C-v>z y"),
    ("maplist(1)", "iabbrev zv vz"),
    ("matchfuzzy(g:l, 'ab')", FUZZY),
    ("matchfuzzypos(g:l, 'ab')", FUZZY),
    ("matchfuzzypos(g:l, 'zz')", FUZZY),
    ("matchfuzzypos(g:l, 'ab', {'key':'t'})", FUZZY),
    ("matchfuzzypos(g:l, 'ab', {'limit':2,'matchseq':1})", FUZZY),
    ("[execute('ruby abc'), g:seen]", RUBY),
    ("[execute('2,3ruby << EOF'), g:seen]", RUBY),
    ("[execute('2,3rubydo a \"b'), g:seen]", RUBY),
    ("[execute('rubydo'), g:seen]", RUBY),
    ("[execute('2rubyfile x.rb'), map(g:seen, {_, s -> [s[0], fnamemodify(s[1][0], ':t'), s[1][1:]]})]", RUBY),
    ("[setreg('+', ['a', 'b'], 'l'), setreg('*', 'c'), setreg('+', ['x', 'yy'], 'b'), setreg('+', []), g:seen]", CLIPBOARD),
    ("[getreg('+'), getreg('+', 1, 1), getregtype('+'), getreg('*', 1, 1), getregtype('*')]", CLIPBOARD),
    ("[execute('normal! \"+yy\"*yiw'), g:seen]", CLIPBOARD),
    ("[getreg('a', 1, 1), getreg('_', 1, 1), getreg('=', 1, 1), getreg(':', 1, 1)]", "let @a = \"1\\n2\\n\""),
    ("[menu_info(''), menu_info('A'), menu_info(']H'), menu_info('No')]", MENU),
    ("menu_get('')", MENU),
    ("menu_get('A.', 'n')", MENU),
    ("substitute(\"one\\ntwo three\", '\\(o.\\)\\(z\\)\\=', '\\=string([submatch(0, 1), submatch(1, 1), submatch(2, 1), submatch(3, 1)])', 'g')", ""),
    ("[execute('%s/e\\ntw\\=\\(h.*\\nf\\)\\=/\\=add(g:seen, [submatch(0, 1), submatch(1, 1)])[0:-1]/e'), g:seen, getline(1, '$')]", LINES),
    ("findfile('a.x', 'd,d/e,none', -1)", FILES),
    ("[finddir('e', 'd', -1), findfile('none', 'd', -1), findfile('a.x', 'd/**', 2)]", FILES),
    ("[sort(readdir('d')), readdir('d', {n -> n =~ 'b'}), readdir('none')]", FILES),
    ("[glob('d/*', 0, 1), glob('none*', 0, 1), glob('d/*.x')]", FILES),
    ("[globpath('d,d/e', '*.x', 0, 1), globpath('d', 'none', 0, 1), globpath('d,d/e', 'a.x')]", FILES),
    ("[readfile('d/a.x'), readfile('d/b.x'), readfile('d/a.x', 'b'), readfile('d/a.x', '', -2), readfile('d/a.x', '', 1)]", FILES),
    ("[swapfilelist('d'), len(swapfilelist('d'))]", FILES + " | call writefile([], 'd/.a.swp') | call writefile([], 'd/.b.swo')"),
    ("[execute('call F()'), map(g:seen, {_, s -> map(s, {_, i -> [has_key(i, 'funcref'), get(i, 'event', ''), i.lnum]})})]",
     "call writefile(['func F()', 'call add(g:seen, getstacktrace())', 'endfunc'], 'f.vim') | source f.vim"),
    ("[substitute(string(undotree().entries), \"'time': \\\\d*\", 'time', 'g'), len(undotree(1).entries)]", LINES + " | undo | silent! normal! x"),
    ("map(undotree().entries, {_, e -> [e.seq, len(get(e, 'alt', []))]})", "exe \"normal! ia\\<Esc>\" | undo | exe \"normal! ib\\<Esc>\" | undo | exe \"normal! ic\\<Esc>\""),
    ("getqflist({'lines':['a:1:t', 'x'], 'efm':'%f:%l:%m'}).items[0].text", ""),
    ("[getqflist({'items':1}), getqflist({'items':1,'nr':9}), getloclist(0, {'items':0}), getqflist()]", "call setqflist([{'text':'t','lnum':1}])"),
    ("[execute('ltag dup'), map(getloclist(0), {_, i -> [i.lnum, i.text, i.pattern]}), getloclist(0, {'title':1})]",
     "call writefile(['dup\\tx.c\\t/^int zv$/', 'dup\\ty.c\\t7', 'dup\\tz.c\\t/a\\/b$/;\"\\tf'], 'tags') | set tags=./tags,tags"),
    ("[execute('vsplit'), execute('redraw'), nvim_exec_autocmds('WinResized', {}), g:seen]", "au WinResized * call add(g:seen, type(get(v:event, 'windows')))"),
    ("json_decode('[[1,[]],{\"a\":[true,null,1.5]},[],\"\\u0000\"]')", ""),
    ("[json_decode('{\"a\":1,\"a\":2}'), json_decode('{\"\":[1],\"a\":2}'), json_decode('{\"\\u0000\":[1,2]}')]", ""),
    ("[json_decode('[1,2'), 1]", ""),
    ("msgpackparse(0z93010291C0)", ""),
    ("msgpackparse(0z82A16101A16202C40100)", ""),
    ("msgpackparse(0z8201020304)", ""),
    ("msgpackparse(0z82A16101A16102)", ""),
    ("msgpackparse(0z83A16101A16202A16103)", ""),
    ("msgpackparse(0z83A16101A16102A16203A16204)", ""),
    ("msgpackparse(0z82A0010203)", ""),
    ("msgpackparse(0zC70307610A62D40100)", ""),
    ("[msgpackparse(0z9301), 1]", ""),
    ("[luaeval('{1, {2, {}}, \"x\"}'), luaeval('{[\"a\\\\0b\"]={1,2},c=3}'), luaeval('{{}, vim.empty_dict()}')]", ""),
    ("split(\"a  b\\n c\", ' ', 1) + split('') + split('a,b,,c', ',') + split('abc', '\\zs')", ""),
    ("[range(4), range(3, -3, -2), range(0), repeat([1, [2]], 2), repeat([], 3)]", ""),
    ("[[1, 2, 3, 4][1:2], [1, 2][5:], [1, 2][-9:0], remove([1, 2, 3, 4], 1, 2), v:_null_list[0:1]]", ""),
    ("[extend([1], [2, 3], 0), add([], 1), flatten([1, [2, [3]]]), copy([1, [2]]), deepcopy([[1], [2]])]", ""),
    ("systemlist('printf \"a\\n\\nb\\000c\\n\"') + systemlist('printf \"a\\nb\\n\"', '', 1) + systemlist('true')", ""),
    ("[system('cat', [\"a\\nb\", 'c']), systemlist('cat', ['a', ''])]", ""),
    ("[len(v:argv) > 5, v:argv[1:4], islocked('v:argv'), islocked('v:argv[0]'), v:argf, islocked('v:argf'), v:oldfiles]", ""),
    ("[spellsuggest('teh', 3), len(serverlist()), type(serverlist())]", ""),
    ("[len(spellsuggest('teh', 3)), spellsuggest('teh', 3)[0:0], spellsuggest('the', 0)]", "set spell spelllang=en"),
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
