#!/usr/bin/env python3
"""Values that the editor makes for script code and takes back from it, against nvim 0.12.6.

The dictionary and the list of 'quickfixtextfunc', the dictionary of 'tagfunc', the stack trace of an
exception and the v: variables that a command or an event sets. See dict_typed_reads_parity.py for how a
case runs.
usage: script_call_values_parity.py [binary]
"""

from dict_typed_reads_parity import compare

QF = """let g:seen = []
func! Text(info) abort
call add(g:seen, a:info)
%s
endfunc
let g:error = ''
try
call setqflist([], ' ', {'items': [{'text': 'a', 'lnum': 1}, {'text': 'b'}, {'text': 'c'}], 'quickfixtextfunc': %s})
copen
catch
let g:error = v:exception
endtry
let g:lines = getline(1, '$')
"""
QF_BODIES = ["return ['x', 'y', 'z']", "return ['x']", "return ['x', '', 'z', 'w']", "return []", "return v:_null_list", "return [1, 2, 3]",
             "return ['x', [1], 'z']", "return 'text'", "return {}", "return", "let g:kept = ['k', 'l', 'm']\nreturn g:kept",
             "return map(range(a:info.start_idx, a:info.end_idx), {_, n -> 'n' .. n})", "let a:info.me = a:info\nreturn ['c', 'd', 'e']",
             "throw 'oops'", "call garbagecollect()\nreturn ['x', 'y', 'z']"]
CASES = [("[g:error, g:lines, map(copy(g:seen), {_, v -> [v.quickfix, v.start_idx, v.end_idx, sort(keys(v))]}), exists('g:kept') ? g:kept : 0]", "{}",
          QF % (body, func)) for body in QF_BODIES for func in ("'Text'", "function('Text')", "{info -> Text(info)}")]
CASES += [("[g:error, g:lines, len(g:seen), g:seen[-1].start_idx, g:seen[-1].end_idx]", "{}", QF % ("return ['x', 'y', 'z']", "'Text'") + "try\n" + more + "\ncatch\nlet g:error = v:exception\nendtry") for more in [
    "call setqflist([{'text': 'd'}], 'a')\nlet g:lines = getline(1, '$')", "call setqflist([], 'f')\nlet g:lines = getline(1, '$')",
    "call setqflist([{'text': 'd'}], 'r')\nlet g:lines = getline(1, '$')", "call garbagecollect()\nlet g:seen[0].x = g:seen"]]

TAG = """let g:seen = []
func! Tags(pattern, flags, info) abort
call add(g:seen, [a:pattern, a:flags, a:info])
%s
endfunc
set tagfunc=Tags
"""
ITEM = "{'name': 'one', 'filename': 'nofile_a', 'cmd': '1'%s}"
TAG_BODIES = ["return [" + ITEM % more + "]" for more in ("", ", 'kind': 'f', 'user_data': 'u'", ", 'extra': 'text', 'static': 1", ", 'user_data': [1]",
                                                         ", 'extra': {}")]
TAG_BODIES += ["return []", "return v:null", "return v:_null_list", "return 1", "return [1]", "return [{'name': 'one'}]", "return [{}]",
               "let a:info.me = a:info\nreturn []", "call garbagecollect()\nreturn [" + ITEM % "" + ", " + ITEM % ", 'kind': 'v'" + "]",
               "throw 'oops'", "let g:list = [" + ITEM % "" + "]\nreturn g:list"]
CASES += [("[g:found, map(copy(g:seen), {_, v -> [v[0], v[1], sort(keys(v[2]))]}), exists('g:list') ? g:list : 0]", "{}",
           TAG % body + "let g:found = 0\ntry\nlet g:found = taglist('one')\ncatch\nlet g:found = v:exception\nendtry")
          for body in TAG_BODIES]
CASES += [("[g:error, map(copy(g:seen), {_, v -> [v[0], v[1], get(v[2], 'user_data', 'none')]}), map(gettagstack().items, 'v:val.tagname')]", "{}",
           TAG % body + "let g:error = ''\ntry\ntag one\ntag one\npop\ncatch\nlet g:error = v:exception\nendtry") for body in TAG_BODIES]

TRACE = "map(copy(%s), {_, v -> [has_key(v, 'funcref') ? substitute(string(v.funcref), '<lambda>\\d*', 'L', 'g') : 0, sort(keys(v)), v.lnum]})"
THROW = """func! Inner(n) abort
if a:n
return Inner(a:n - 1)
endif
throw 'deep'
endfunc
let g:t = []
let g:u = []
"""
CASES += [("[%s, %s, v:stacktrace is v:null, v:exception]" % (TRACE % "g:t", TRACE % "g:u"), "{}", THROW + body) for body in [
    "try\ncall Inner(0)\ncatch\nlet g:t = v:stacktrace\nendtry",
    "try\ncall Inner(3)\ncatch\nlet g:t = v:stacktrace\nendtry",
    "try\nthrow 'top'\ncatch\nlet g:t = v:stacktrace\nendtry",
    "try\ncall Inner(1)\ncatch\ntry\ncall Inner(2)\ncatch\nlet g:t = v:stacktrace\nendtry\nlet g:u = v:stacktrace\nendtry",
    "try\ntry\ncall Inner(1)\nfinally\nlet g:t = v:stacktrace\nendtry\ncatch\nlet g:u = v:stacktrace\nendtry",
    "try\ntry\ncall Inner(1)\ncatch\nthrow 'again'\nendtry\ncatch\nlet g:t = v:stacktrace\nendtry",
    "try\ncall Inner(1)\ncatch\nlet g:t = v:stacktrace\ncall garbagecollect()\ncall add(g:t, copy(g:t[0]))\nlet g:u = v:stacktrace\nendtry",
    "try\nlet F = {-> Inner(0)}\ncall F()\ncatch\nlet g:t = v:stacktrace\nendtry",
    "try\ncall NoSuch()\ncatch\nlet g:t = v:stacktrace\nendtry",
    "func! Whole()\ntry\ncall Inner(1)\ncatch\nreturn [v:stacktrace, getstacktrace()]\nendtry\nendfunc\nlet [g:t, g:u] = Whole()",
    "for i in range(50)\ntry\ncall Inner(1)\ncatch\nlet g:t = v:stacktrace\nendtry\nendfor"]]

CASES += [(call, "{}", setup) for call, setup in [
    ("[v:oldfiles, type(v:oldfiles)]", "let v:oldfiles = ['a', 'b']"), ("v:oldfiles", "let g:l = [1]\nlet v:oldfiles = g:l\ncall add(g:l, 2)\nunlet g:l"),
    ("execute('let v:oldfiles = 1')", ""), ("[v:errors, v:oldfiles]", "let v:errors = v:oldfiles\ncall assert_equal(1, 2)"),
    ("execute('let v:errors = 1')", ""), ("v:errors", "let v:errors = ['x']\ncall assert_true(0)"),
    ("v:completed_item", "let v:completed_item = {'word': 'x'}"), ("execute('let v:completed_item = 1')", ""),
    ("v:completed_item", "let v:completed_item = {}\nlet g:c = v:completed_item\ncall garbagecollect()"),
    ("[g:c, v:completed_item, islocked('v:completed_item')]",
     "new\nset completeopt=menuone\nautocmd CompleteDone * let g:c = copy(v:completed_item)\ncall setline(1, ['foobar', 'foobaz', ''])\n"
     "call feedkeys(\"GAfoo\\<C-n>\\<C-y>\\<Esc>\", 'xt')"),
    ("[g:c, v:completed_item]",
     "new\nset completeopt=menuone,noselect\nfunc! Omni(f, b)\nreturn a:f ? 0 : [{'word': 'one', 'user_data': {'k': [1]}}, {'word': 'two'}]\nendfunc\nset omnifunc=Omni\n"
     "let g:c = []\nautocmd CompleteDone * call add(g:c, copy(v:completed_item))\ncall feedkeys(\"i\\<C-x>\\<C-o>\\<C-n>\\<C-n>\\<C-e>\\<Esc>\", 'xt')\n"
     "call feedkeys(\"i\\<C-x>\\<C-o>\\<C-n>\\<C-y>\\<Esc>\", 'xt')\ncall garbagecollect()"),
    ("[g:e, v:event, islocked('v:event')]", "let g:e = []\nautocmd TextYankPost * call add(g:e, deepcopy(v:event))\nnew\ncall setline(1, ['a b', 'c'])\nnormal! yyyw"),
    ("[g:n, v:char, v:fname]", "let g:n = []\nautocmd InsertCharPre * let v:char = toupper(v:char) .. '-'\nnew\ncall feedkeys('iab', 'xt')\nlet g:n = getline(1)"),
    ("[g:n, v:register, v:count, v:searchforward]", "let g:n = 0\nlet v:searchforward = 0\nlet g:n = v:searchforward\nlet v:searchforward = 1"),
    ("[g:n, v:statusmsg, v:warningmsg, v:errmsg]", "let g:n = 0\nlet v:statusmsg = 'a'\nlet v:warningmsg = 5\nlet v:errmsg = v:statusmsg .. 'b'"),
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
