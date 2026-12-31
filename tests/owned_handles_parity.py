#!/usr/bin/env python3
"""Lists and dictionaries that the editor holds while script code runs, against nvim 0.12.6.

Each case keeps, empties or drops such a container inside the callback that gets it, asks for a garbage
collection, and looks at what is left afterwards. See dict_typed_reads_parity.py for how a case runs.
usage: owned_handles_parity.py [binary]
"""

from dict_typed_reads_parity import compare

GC = "call garbagecollect()"
FIND = "call writefile(['x'], 'one.txt') | func! Find(arg, cmd)\nlet g:seen += [[a:arg, a:cmd]]\n{}\nendfunc\nset findfunc=Find"
QF = ("func! Text(info)\nlet g:kept = a:info\n" + GC + "\n{}\nendfunc\n"
      "call setqflist([{{'text': 'a', 'lnum': 1}}, {{'text': 'b', 'lnum': 2}}])\nset quickfixtextfunc=Text")
JOB = ("func! Out(id, data, name) dict\nlet g:kept = a:data\nlet self.n = get(self, 'n', 0) + 1\n" + GC
       + "\ncall add(g:seen, [copy(a:data), a:name])\nendfunc")
CASES = [(call, "{}", "\n".join(("let g:seen = []", setup))) for call, setup in [
    # 'findfunc': the answer is copied, also when the script keeps it, or is refused.
    ("[getcompletion('find ', 'cmdline'), g:seen]", FIND.format("return ['one.txt', 'two', 3]")),
    ("[execute('find o'), expand('%:t'), g:seen]", FIND.format("let g:kept = ['one.txt', 'two']\nreturn g:kept")),
    ("[execute('2find o'), expand('%:t'), g:kept]", FIND.format("let g:kept = ['one.txt', 'two']\nreturn g:kept")),
    ("[execute('3find o'), expand('%:t')]", FIND.format("return ['one.txt', 'two']")),
    ("[execute('find o'), expand('%:t')]", FIND.format("return []")),
    ("[execute('find o'), expand('%:t')]", FIND.format("return v:_null_list")),
    ("getcompletion('find ', 'cmdline')", FIND.format("return v:_null_list")),
    ("[execute('find o'), expand('%:t')]", FIND.format("return 'one.txt'")),
    ("[execute('find o'), expand('%:t')]", FIND.format("return {'a': 1}")),
    ("[execute('find o'), expand('%:t')]", FIND.format("throw 'no'")),
    # Completion by a list from Vim script and from Lua.
    ("[getcompletion('T ', 'cmdline'), g:kept]", "func! C(a, l, p)\nlet g:kept = ['b', 'a', 3, ['x'], '']\nreturn g:kept\nendfunc\ncommand! -nargs=1 -complete=customlist,C T echo"),
    ("getcompletion('T ', 'cmdline')", "func! C(a, l, p)\nreturn v:_null_list\nendfunc\ncommand! -nargs=1 -complete=customlist,C T echo"),
    ("getcompletion('T ', 'cmdline')", "func! C(a, l, p)\nreturn 'x'\nendfunc\ncommand! -nargs=1 -complete=customlist,C T echo"),
    ("getcompletion('L ', 'cmdline')", "lua vim.api.nvim_create_user_command('L', '', {nargs = 1, complete = function() return {'b', 'a', 3} end})"),
    ("getcompletion('L ', 'cmdline')", "lua vim.api.nvim_create_user_command('L', '', {nargs = 1, complete = function() return 7 end})"),
    # 'quickfixtextfunc' keeps or changes its argument, or gives something else.
    ("[execute('copen'), getline(1, '$'), g:kept, islocked('g:kept.id')]", QF.format("return ['x', 'y']")),
    ("[execute('copen'), getline(1, '$'), len(g:kept)]", QF.format("return []")),
    ("[execute('copen'), getline(1, '$'), len(g:kept)]", QF.format("return 'x'")),
    ("[execute('copen'), getline(1, '$')]", QF.format("let a:info.more = 1\nreturn ['x']")),
    ("[execute('copen'), getline(1, '$')]", QF.format("call remove(a:info, 'id')\nreturn v:_null_list")),
    # Entries that lose their list while a buffer is made for them.
    ("[setqflist(g:l), len(getqflist()), len(g:l)]", "let g:l = [{'filename': 'n1', 'lnum': 1}, {'filename': 'n2', 'lnum': 2}, 5]\nautocmd BufAdd * silent! call remove(g:l, 0) | " + GC),
    # matchfuzzy() with a callback that drops the item.
    ("[matchfuzzy(g:l, 'a', {'text_cb': {d -> remove(d, 't')}}), g:l]", "let g:l = [{'t': 'ab'}, {'t': 'b'}, {'t': 'xa'}]"),
    ("matchfuzzypos([{'t': 'ab'}, {'t': 'xa'}], 'a', {'text_cb': {d -> [d.t, garbagecollect()][0]}})", ""),
    # Jobs: the environment, the lines, a dictionary with methods.
    ("[jobwait([jobstart('echo $A-$TERM-$B', {'env': {'A': 'x y', 'B': 7}, 'on_stdout': function('Out')})]), g:seen, g:kept]", JOB),
    ("[jobwait([jobstart('echo $A-$HOME', {'clear_env': 1, 'env': {'A': 'z'}, 'on_stdout': function('Out')})]), g:seen]", JOB),
    ("[jobwait([jobstart(['sh', '-c', 'printf \"a\\nb\"; exit 3'], {'stdout_buffered': 1, 'on_stdout': function('Out'), 'on_exit': function('Out')})]), g:seen]", JOB.replace("copy(a:data)", "a:data")),
    ("[jobwait([jobstart('echo x', g:o)]), g:o.stdout, get(g:o, 'n')]", "let g:o = {'stdout_buffered': 1}"),
    ("jobstart(['no-such-program'], {'env': {'A': 1}})", ""),
    ("jobstart('true', {'env': [1]})", ""),
    ("jobstart('true', {'pty': 1, 'detach': 1, 'env': {'A': 1}})", ""),
    ("[jobwait([termopen('echo $TERM')]), &buftype]", "enew!"),
    ("termopen('true', 5)", ""),
    # Watchers that take the dictionary away.
    ("[g:seen, exists('g:d')]", "let g:d = {'a': 1}\nfunc! W(d, k, v)\nunlet! g:d\n" + GC + "\nlet g:seen += [[copy(a:d), a:k, a:v]]\nlet g:kept = a:v\nendfunc\ncall dictwatcheradd(g:d, '*', 'W')\nlet g:d.b = [2]\n" + GC),
    ("[g:kept, g:d]", "let g:d = {'a': 1}\nfunc! W(d, k, v)\nlet g:kept = a:v\nendfunc\ncall dictwatcheradd(g:d, '*', 'W')\nlet g:d.a = {'x': 2}\ncall remove(g:d, 'a')"),
    # Scopes that end while a script still refers to them.
    ("[g:kept, len(g:kept)]", "new\nlet b:x = [1]\nlet g:kept = b:\nbwipe!\n" + GC),
    ("[g:kept, len(g:kept)]", "new\nlet w:x = {'a': [2]}\nlet g:kept = w:\nclose\n" + GC),
    ("[g:kept, len(g:kept)]", "tabnew\nlet t:x = 3\nlet g:kept = t:\ntabclose\n" + GC),
    ("g:F()", "new\nlet b:x = 4\nlet g:F = function({-> len(self)}, b:)\nbwipe!\n" + GC),
    # A function made in a dictionary that its own definition is part of.
    ("[g:d.f(), g:d.n]", "let g:d = {'n': 1}\nfunc g:d.f() dict\nlet self.n += 1\nunlet g:d.f\n" + GC + "\nreturn self.n\nendfunc"),
    ("sort(keys(g:d))", "let g:d = {}\nfunc g:d.a()\nendfunc\nsilent! func g:d.a()\nendfunc\nfunc! g:d.a()\nendfunc\nfunc g:d.b()\nendfunc"),
    # substitute() with a function, copies of nested containers.
    ("[substitute('abab', 'a\\(b\\)', {m -> [m[1], extend(g:seen, copy(m))][0]}, 'g'), g:seen]", ""),
    ("[deepcopy(g:l), copy(g:l), g:l is copy(g:l), deepcopy(g:l, 1)[0] is g:l[0]]", "let g:l = [[1], {'a': [2]}]\nlet g:l += [g:l[0]]"),
    ("len(deepcopy(g:l)[1])", "let g:l = [1]\ncall add(g:l, g:l)"),
    ("g:x", "lua << EOF\nvim.g.x = 1\nvim.g.x = vim.g.x + 1\nEOF\nlua << EOF\nEOF"),
    ("[execute('ltag one'), getloclist(0)]", "call writefile([\"one\\tf.c\\t/^int one$/\", \"one\\tg.c\\t3\"], 'tags')\nset tags=tags"),
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
