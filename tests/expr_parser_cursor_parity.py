#!/usr/bin/env python3
"""The expression parser (eval0..eval7, literals, subscripts, calls, lambdas) matches nvim 0.12.6.

Every expression runs in several contexts: evaluated, inside try/catch, behind every kind of
short circuit, in a skipped `:if 0` body, and followed by trailing text. The value, every error
message and the order of side effects are compared. Part of the corpus comes from a seeded
grammar fuzzer that also damages its output, so the error paths see combinations nobody listed.
Usage: expr_parser_cursor_parity.py [rvi-binary] [--seed N] [--count N]
"""
from __future__ import annotations

import argparse
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

VALID = r"""
1 + 2 * 3 - 4 / 2 % 3
-7 / 2
-7 % 3
7 / 0
-7 / 0
0 / 0
7 % 0
1.5 + 2
1.0e3 / 4
1.5e-3 * 2
3.0 / 0
10 - 2.5
!0 + !1
!!3
-+-5
- - 5
!-0
-!0
!1.5
-1.5
-'5'
+'12abc'
1 . 2
1 .. 2
1.2.3
'a' . 'b' .. 'c'
1 . 2 + 3
'a' .. 1 + 2
2 * 3 .. 4
1 == 1
1 != 1
'a' == 'A'
'a' ==? 'A'
'a' ==# 'A'
'abc' =~ '^a.c$'
'abc' =~? 'B'
'abc' =~# 'B'
'abc' !~ 'b'
'abc' !~? 'X'
'a' < 'b'
'a' >= 'b'
'a' <=? 'B'
'a' ># 'B'
[1] is [1]
[1] isnot [1]
[1] == [1]
g:l is g:l
g:l isnot g:l
'a' is? 'A'
'a' is# 'A'
'a' isnot? 'A'
1 isx
'1' == 1
1 is 1
1 ? 2 : 3
0 ? 2 : 3
1 ? 0 ? 1 : 2 : 3
0 ? 1 : 0 ? 2 : 3
1 ?2:3
0 ?? 5
4 ?? 5
'' ?? [] ?? 'x'
[] ?? {} ?? 0
1 && 2
1 && 0 || 1
0 || 0
0 || 1 && 1
T(0) && T(1) || T(2)
T(1) || T(2)
T(0) ? T(1) : T(2)
T(1) ? T(3) : T(2)
T(0) ?? T(4)
0x1F
0X1f
0b101
0B11
0o17
0O17
017
018
08.5
0xfg
0b12
0o8
9223372036854775807
9223372036854775808
99999999999999999999
0x7fffffffffffffff
0xffffffffffffffff
1e5
1.0e
1.0e+
1.5E+3
1.
1.x
0z
0zDEADBEEF
0zDE.AD.BE.EF
0Zff
0z00.
0z00 + 0z11
0z0102[0]
0z010203[1:]
'it''s'
''
''''
'\n'
"\n\t\e\r\b\f\\\""
"\x41\X42\u00e9\U0001f600\101\7\0abc"
"\xg\ug"
"\<Esc>\<C-a>\<S-F5>\<lt>\<M-x>\<>\<bogus>"
"\q\é"
"é漢字"
"e\u0301x"
''.""
$HOME == expand('$HOME')
$XP_VAR
$XP_VAR .. 'x'
$XP_VAR[0]
$XP_UNSET
$XP_UNSET == ''
$XP_VAR.'a'
$
&ts
&ts + 1
&g:ts
&l:ts
&tabstop
&ts.'x'
&number
&t_Co
&t_zz
&filetype
&ts*2
@a
@a .. 'x'
@"
@@
@_
@a[1]
@A
@/
@
[]
[1,2,3]
[1, 2, 3,]
[ 1 , [2, [3]] , ]
[1,2,3][0]
[1,2,3][-1]
[1,2,3][0:1]
[1,2,3][:]
[1,2,3][1:]
[1,2,3][:1]
[1,2,3][ 1 : 2 ]
[1,2,3][-2:-1]
[1] + [2]
[[1,2],[3]][0][1]
{}
{'a':1}
{'a':1,}
{'a' : 1 , 'b' : {'c':[1]}}
{1:2, 'x' .. 'y': 3}
{'a':1}.a
{'a':1}['a']
{'a':{'b':2}}.a.b
{'a':{'b':2}}['a'].b
{'a':[1,2]}.a[1]
{'0':1}.0
#{a:1,b-c:2,3d:4}
#{a: 1, b: #{c: 2}}
#{}
#{ a : 1 }
g:d.k
g:d['k']
g:d.k .. 'x'
g:d.f()
g:d.f().v
g:d .k
g:d. k
g:d.k.j
g:l[0]
g:l [0]
g:l[ 0 ]
g:l[g:l[0]]
g:s[1]
g:s[1:2]
g:s[-1]
g:s[-2:]
g:s[99]
g:s[2:1]
123[1]
g:d->keys()
g:l->len()
g:l->map({_, v -> v * 2})
g:l->map({_, v -> v * 2})->join('-')
g:l->copy()->filter('v:val > 1')->map('v:val .. v:key')
'abc'->toupper()
'abc' -> toupper()
'abc'-> toupper()
5->{x -> x * 2}()
5->{x, y -> x * y}(3)
g:l->{l -> l[0]}()
-5->abs()
-5.5->abs()
(-5)->abs()
!5->empty()
'ab'->g:d.up()
'ab'->g:F()
'ab'->g:FL[0]()
'ab'->T()
'ab'->s:x()
{-> 1}()
{x -> x + 1}(2)
{x, y -> x .. y}('a', 'b')
{x, ... -> a:000}(1, 2, 3)
{... -> a:0}(1, 2)
{-> {-> 3}()}()
{x -> {y -> x + y}}(1)(2)
{ x -> x }(7)
{x->x}(8)
{x -> x}
{'a': {-> 5}}.a()
{-> [1, 2]}()[1]
{-> {'q': 9}}().q
function('len')([1,2])
function('T', [5])()
g:F('zz')
g:FL[0]('yy')
T(1) + T(2) * T(3)
max([1, 5, 3])
max( [1, 5, 3] )
len ([1])
strlen('abc') + len([1])
printf('%d %s', 1, 'x')
printf("%s", "a|b")
has('nvim')
v:true
v:false
v:null
v:true + 1
!v:true
v:true ? 1 : 2
v:version
v:val
v:lua.math.abs(-3)
v:lua.string.rep('a', 3)
'ab'->v:lua.string.upper()
v:lua.nope.nope()
v:lua.
v:lua
v:lua.x
len(g:) > 0
len(b:)
a{'b'}c
abc
g:a{'b'}c
g:a{'b' .. ''}{'c'}
g:{'abc'}
g:{'a'.'b'}c
g:a{'b'}c[0]
g:n{1+1}
g:a{g:in{1}}c
g:Fn{'c'}('w')
s:x
<SID>x
<SNR>1_x
<SNR>1_x()
foo#bar
foo#bar()
exists('*T') && T(9)
(1 + 2) * 3
((((1))))
( 1 )
(g:l)[1]
('abc')[1]
(g:F)('v')
(1) [0]
$"a{1+1}b"
$'a{1+1}b'
$"{g:s}"
$"{{x}} {g:l[0]} {'}'}"
$'{{x}} {g:l[0]} {"}"}'
$"\x41{'a'}\t"
$"{$'{1}'}"
$"{ 1 }"
$"a" .. $'b'
$""
$"{{-> 1}()}"
$"{g:l->len()}{g:d.k}"
$"{T(1)}{T(2)}"
$"{[1,2]}"
$"é{'漢'}"
string($"{1}")[0:1]
1 | 2
1 " comment
g:s[0] . g:s[1]
{'a': 1}->has_key('a')
g:l[0] ? 'y' : 'n'
[1,2][0]+1
g:l == [1,2,3] && g:d.k == 'v'
"a" == 'a' ? "b" : 'c'
type({-> 0})
eval('1 + 2')
eval("[1, 'x']")
eval('g:s') .. eval("$'{1}'")
execute('echo 1 + 1')
map([1,2], 'v:val * 2')
map({'a':1}, {k, v -> k .. v})
sort([3,1,2], {a, b -> a - b})
reduce([1,2,3], {a, b -> a + b}, 0)
"""

MALFORMED = r"""
1 +
1 + + 
1 *
* 1
1 /
1 %
1 ==
1 =
1 = 2
1 <> 2
1 === 1
1 ?
1 ? 2
1 ? 2 :
1 ? : 3
1 ? 2 3
0 ? 2 3
0 ? 1 :
0 ??
1 ??
1 &&
1 && && 1
0 ||
|| 1
&& 1
1 & 1
1 .
1 ..
1 ...
!
-
+
)
]
}
(
()
(1
(1, 2)
(1 + 2
((1)
[
[1
[1,
[1 2]
[1, 2
[,]
[1,,2]
[1;2]
[1)
{
{'a'
{'a':
{'a':1
{'a':1,
{'a' 1}
{'a':1 'b':2}
{'a':1, 'a':2}
{,}
{[]:1}
{{}:1}
{'a':}
{a:1}
{'a':1)
#{
#{a
#{a:
#{a:1
#{a 1}
#{'a':1}
#{a:1 b:2}
#{a:1,a:2}
#{,}
#a
#
'abc
"abc
"abc\
"abc\"
'abc''
"\<Esc
$"abc
$'abc
$"a{1"
$"a{1+}"
$"a{"
$"a{}"
$"a{1}
$"a{ }b"
$"a}b"
$'a}b'
$"{1 2}"
$"{nope}"
$"{1}}"
$'{1'
$'{'
$"{'a}"
$"{{}"
$"{"a"}"
$(
$ 1
&
&bogus
&g:
&g:bogus
&l:nope + 1
&x:ts
&1
0z1
0z123
0zGG
0z1.2
0x
0b
1 2
1 abc
'a' 'b'
1.5 % 2
1.5 . 'a'
[] + 1
1 + []
{} + 1
[] * 2
{} . 'a'
'a' . []
function('len') + 1
-[]
!{}
-{}
[1] < [2]
{} > {}
[1] == {}
[1] =~ 1
0z01 < 0z02
1 is
abc is
nope
nope + 1
nope.x
nope[0]
nope()
nope(
g:nope
g:nope.x
s:nope
l:x
a:x
x:y
1abc
g:l[
g:l[0
g:l[]
g:l[0:
g:l[0:1
g:l[0:1:2]
g:l[0 1]
g:l[9]
g:l[0:9]
g:l['a']
g:l[[]]
g:l[{}]
g:l.x
g:d.nope
g:d['nope']
g:d['a':'b']
g:d.
g:d[
g:d[]
g:d[[]]
g:s.x
g:s[[]]
1.5[0]
g:s[1.5]
g:s[1.5:]
g:l[1.5]
g:l[1.5:]
0z010203[1.5]
slice(g:s, 1.5)
slice(g:l, [])
systemlist('echo a', '', 1.5)
tabpagebuflist(1.5)
v:true[0]
v:null.x
g:F[0]
0z0102[5]
0z0102[x]
g:l(1)
g:d.k()
g:s()
1()
'a'()
T(
T(1
T(1,
T(1 2)
T(,)
T(1,,2)
T()
T(1, 2)
T(nope)
T(1 +)
T(1]
len(
len()
len(1, 2)
len(1 2)
len(,1)
max([1, 2)
g:F(
g:F()
g:l->
g:l->1
g:l->len
g:l->len (
g:l->len ()
g:l->len(
g:l->len() x
g:l->nope()
g:l->g:
g:l->(1)()
g:l->('len')()
g:l->(g:F)()
g:l->g:F
g:l->g:d.nope()
g:l->g:l[0]()
g:l->g:l[0 x]()
g:l->function('T', [1])()
g:l->function('len')()
g:l->g:P()
g:l->{
g:l->{x
g:l->{x -> 
g:l->{x -> x}
g:l->{x -> x} ()
g:l->{x -> x x}()
g:l->{x -> nope}()
g:l->v:lua.
g:l->v:lua.x
g:l->v:lua.x y()
g:l->v:lua
{->
{-> 
{-> 1
{-> 1 2}
{x -> x x}
{x, x -> 1}
{x y -> 1}
{x, -> 1}
{x , y -> 1}
{X -> X}(1)
{1 -> 1}
{a: -> 1}
{..., x -> 1}
{x -> x}(
{x -> x}()
{x -> x} (1)
{x -> x}(1, 2, 3)
{-> nope}()
{-> 1 +}()
{-> }
{-> }()
{x = 1 -> x}()
a{
a{'b'
a{'b'}
a{}
a{nope}c
a{1 +}c
a{'b c'}
g:a{[]}c
g:{'}
g:{'a'}{
1 | |
\
~
`ls`
%
^
=
==
,
;
:
?
.
.5
->len()
1->
1->len
''->()
@a b
@a@b
$XP_VAR b
&ts &ts
""x
''''x
[1]x
{}x
(1)x
1x
1.5x
0x1x
g:l x
T(1)x
T(1) T(2)
1 ? nope : 2
0 ? nope : 2
1 ? 2 : nope
nope ? 1 : 2
nope || 1
1 || nope
0 && nope
[nope, 1]
[1, nope]
{'a': nope}
{nope: 1}
(nope)
T(1) + nope + T(2)
[T(1), nope, T(2)]
{'a': T(1), 'b': nope, 'c': T(2)}
T(1)[nope]
[] ? 1 : 2
[] && 1
1 && []
[] || 1
0 || []
[] ?? nope
"""

# Statements around expressions: lvalues, option/env/register targets, line continuation, scopes.
STATEMENTS = [
    "let g:d2 = {'a': [1,2]} | let g:d2.a[1] = 5 | let g:r = g:d2",
    "let g:d2 = {} | let g:d2['x' .. 'y'] = 1 | let g:d2.z = 2 | let g:r = g:d2",
    "let g:l2 = [1,2,3,4] | let g:l2[1:2] = [8,9] | let g:r = g:l2",
    "let g:l2 = [1,2,3,4] | let g:l2[1:] = [8] | let g:r = g:l2",
    "let g:l2 = [1,2] | let g:l2[0 = 3",
    "let g:l2 = [1,2] | let g:l2[] = 3",
    "let g:l2 = [1,2] | let g:l2[0 1] = 3",
    "let g:l2 = [1,2] | let g:l2[nope] = 3",
    "let g:v{'x'}y = 4 | let g:r = g:vxy | unlet g:v{'x'}y",
    "let g:v{'x' = 4",
    "let g:v{nope}y = 4",
    "let g:v{'x'}{1+1} = 4 | let g:r = g:vx2",
    "unlet g:v{'nope'}y",
    "unlet g:l[nope]",
    "unlet g:d[0 1]",
    "let [a, b] = [1, 2] | let g:r = a + b",
    "let [a, b] = [1, 2, 3]",
    "let [a; b] = [1, 2, 3] | let g:r = b",
    "let [a, b = [1, 2]",
    "let g:x = 1 2",
    "let g:x = ",
    "let g:x = 1 | let g:r = g:x",
    "let g:x += nope",
    "let $XP_NEW = 'a' | let $XP_NEW .= 'b' | let g:r = $XP_NEW",
    "let @b = 'q' | let @b .= 'r' | let g:r = @b",
    "let &sw = &ts * 2 | let g:r = &sw",
    "let &sw = nope",
    "let &sw .= 1",
    "let &nope = 1",
    "let g:l g:s g:d.k",
    "let g:l[0] g:l[nope]",
    "let g:a{'b'}c",
    "let g:l x",
    "echo 1 2 'a' . 'b' [1] {'a':1}",
    "echo 1 nope 2",
    "echo 1 2 )",
    "echo g:l[0] (1)",
    "echon 1 2 | echo 3",
    "echomsg 'a' 'b'",
    "execute 'let g:r = ' .. 1 .. 2",
    "execute 'let g:r = ' 5",
    "execute 'echo nope'",
    "execute 'echo' '1 +'",
    "call T(1)",
    "call T(1) | let g:r = 2",
    "call T(1).x",
    "call T(1)[0]",
    "call T(1",
    "call T(1) x",
    "call g:d.f()",
    "call g:d.nope()",
    "call {x -> T(x)}(3)",
    "call {-> T(3)}() | let g:r = 1",
    "call g:FL[0]('q')",
    "call function('T')(4)",
    "call T (4)",
    "call nope(1)",
    "call",
    "for x in [1, 2] | call T(x) | endfor",
    "for x in g:l->copy() | call T(x) | endfor",
    "for x in nope | call T(x) | endfor",
    "for x in [1, 2 | call T(x) | endfor",
    "for [a, b] in [[1, 2], [3, 4]] | call T(a + b) | endfor",
    "if 1 + | call T(1) | endif",
    "if 0 | call T( | elseif 1 | call T(2) | endif",
    "if 0 | let g:x = [1, | endif | let g:r = 1",
    "if 0 | let g:x = $\"{nope}{1 +}\" | else | let g:r = 3 | endif",
    "if 0 | echo a{nope}b g:l->nope() | endif | let g:r = 1",
    "if 1 | let g:r = 1 | elseif nope( | let g:r = 2 | endif",
    "while 0 | echo {-> nope | endwhile",
    "try | throw 'a' .. 1 | catch /a1/ | let g:r = v:exception | endtry",
    "try | echo [1, | catch | let g:r = v:exception .. v:throwpoint[:0] | endtry",
    "try | echo nope + nope2 | catch | let g:r = v:exception | endtry",
    "try | let g:x = {'a': 1 | catch | let g:r = v:exception | endtry",
    "const g:cc{'x'} = 1 | let g:cc{'x'} = 2",
    # An index of the wrong type reports its error, then counts as 0.
    "let g:l2 = [1, 2, 3] | let g:l2[1.5] = 9 | let g:r = g:l2",
    "let g:l2 = [1, 2, 3] | let g:l2[1:1.5] = [9] | let g:r = g:l2",
    "let g:l2 = [1, 2, 3] | unlet g:l2[1.5] | let g:r = g:l2",
    "let g:b2 = 0z010203 | let g:b2[1.5] = 9 | let g:r = g:b2",
    "let v:searchforward = 1.5 | let g:r = v:searchforward",
    "let v:hlsearch = 1.5 | let g:r = v:hlsearch",
    "lockvar g:l[0] | unlockvar g:l[0] | let g:r = islocked('g:l[0]')",
    "let g:r = islocked('g:l[nope]')",
    "let g:r = exists('g:d.k') . exists('g:d.nope') . exists('g:l[0]') . exists('g:l[0')",
    "let g:r = exists('g:a{\"b\"}c') . exists('g:d.k x') . exists('$XP_VAR') . exists('&ts') . exists('@a')",
    "let g:r = [1,\n\\ 2,\n\\ {'a':\n\\ 3}]",
    "let g:r = T(1,\n\\ 2)",
    "let g:r = {x ->\n\\ x + 1}(4)",
    "let g:r = [1,\n\\ nope]",
    "let g:r = 1 +\n\\ 2\n\\ 3",
    "let g:r = 'a'\n\\ .. $\"{1\n\\ + 1}\"",
    "let g:r = [1,\n\"\\ comment\n\\ 2]",
    "let g:r =<< trim eval END\n  a{1+1}b {{x}}\n  {g:s}{'}'}\n  END",
    "let g:r =<< eval END\na{1 +}b\nEND",
    "let g:r =<< eval END\na{1\nEND",
    "let g:r =<< eval END\na}b\nEND",
    "function! XpA(...) abort\nreturn a:0 ? a:1 + nope : a:000\nendfunction\nlet g:r = XpA()\nlet g:r = XpA(1)",
    "function! XpB(a, b = a:a + 1, c = [a:b,\n\\ 2]) abort\nreturn [a:a, a:b, a:c]\nendfunction\nlet g:r = [XpB(1), XpB(1, 5), XpB(1, 5, 6)]",
    "function! XpC(a, b = nope(, c) abort\nendfunction",
    "function! XpD(a = 1, b) abort\nendfunction",
    "function! XpE(a b) abort\nendfunction",
    "function! XpF(a, a) abort\nendfunction",
    "function! XpG(n)\nreturn {-> {-> a:n + 1}}\nendfunction\nlet g:r = XpG(4)()()",
    "function! XpH()\nlet l:v = 3\nlet F = {x -> x + v}\nlet v = 10\nreturn F(1) .. v{''}\nendfunction\nlet g:r = XpH()",
    "function! XpI()\nreturn 1 2\nendfunction\nlet g:r = XpI()",
    "function! XpJ()\nreturn [1,\nendfunction\nlet g:r = XpJ()",
    "function! XpK()\nif 0 | return nope( | endif\nreturn a{'b'}c\nendfunction\nlet g:r = XpK()",
    # A function body line reaches the parser with its trailing blanks; `||` ends a bare :return.
    "function! XpL()\nreturn || 1\nendfunction\nlet g:r = XpL()",
    "function! XpL()\nreturn 1 + \t \nendfunction\nlet g:r = XpL()",
    "function! XpL()\nlet x = 1 + \nendfunction\nlet g:r = XpL()",
    "function! XpL()\nlet g:l[0 = 1 \nendfunction\nlet g:r = XpL()",
    "function! XpL()\nif 0\nelseif 1 + \nendif\nendfunction\nlet g:r = XpL()",
    "function! XpL()\nlet x = 5  \nreturn x \nendfunction\nlet g:r = XpL()",
    "set foldexpr=1 | let g:r = eval('&foldexpr') .. eval('$XP_VAR')",
    "let g:r = eval('1 +')",
    "let g:r = eval('1 2')",
    "let g:r = eval('[1, 2')",
    "let g:r = eval('')",
    "let g:r = eval(' 1 ')",
    "let g:r = eval(\"1\\n+ 2\")",
    "let g:r = map([1, 2], 'v:val +')",
    "let g:r = map([1, 2], 'v:val x')",
    "let g:r = filter([1, 2], 'nope')",
    "let g:r = substitute('abc', 'b', '\\=submatch(0) .. 1 +', '')",
    "let g:r = substitute('abc', 'b', '\\=toupper(submatch(0))', '')",
    "let g:r = luaeval('_A + 1', 1 + 1)",
    # A NUL ends its part of an interpolated string, not the string.
    "let g:r = $\"a\\x00b{1}c\\x00d{2}\"",
    "let g:r = $\"\\x00{'x'}\\x00\"",
    "let g:r = $'it''s {{ {1} }} {2}'",
    "let g:r = $\"a}b{1}\"",
    "let g:r = $'a}b{1}'",
    "let g:r = $'a{1}",
    "let g:r = eval(repeat('(', 300) .. 1 .. repeat(')', 300))",
    "let g:r = eval(repeat('[', 200) .. repeat(']', 200)) isnot 0",
    "let g:r = eval(repeat('-', 50) .. '1')",
    "let g:r = len(eval('[' .. repeat('1,', 5000) .. ']'))",
]

# An evaluation that fails inside an operand of `&&` or `||` must not switch the evaluation around
# it on or off: the operands after it and the statements after it show whether it did.
NESTED = ["(", "nope", "eval('(')", "eval('1 && (')", "$\"{(}\"", "$'{nope}'", "g:a{(}c", "g:l[(]", "g:l[nope]",
          "T(nope)", "map([1], 'nope')[0]", "map([1], '0 && (')[0]", "{x -> nope}(1)", "{-> 0 && (}()",
          "execute('let x = 0 && (')", "substitute('a', 'a', '\\=1 || (', '')"]
AROUND = ["0 && %N || T(2)", "1 && %N && T(2)", "1 || %N || T(2)", "0 || %N || T(2)", "T(1) && (%N) ? T(3) : T(4)",
          "[(0 && %N) || T(6), T(7)]"]
# The operand is never in the index of an assignment: nvim 0.12.6 parses those with one shared
# context that a failing operand leaves switched off, so after `let g:l[0 && (] = 1` every
# `let g:l[0] = 1` of the session is an E908. rvi has no such state; see KEEPS_ASSIGNING.
AFTERWARDS = """let g:r = []
call add(g:r, {expr})
let g:r += [g:l[0], T('after') && T('and')]
let g:r += [g:l[0 && {nested}]]
let g:r += [g:l, g:l[0] || T('or'), $'{T(5)}']
let g:r += [g:l[1 || {nested}]]
let g:l[T(0) || T(1)] = 8
let g:r += [g:l, g:l[1] && T('last')]"""
KEEPS_ASSIGNING = "let g:l[0 && (] = 5\nlet g:l[0] = 6\nlet g:l[1 && 1] = 7\nlet g:r = g:l"

PRELUDE = r"""
let s:trace = []
function! T(x, ...) abort
  call add(s:trace, a:x)
  return a:x
endfunction
function! Reset() abort
  let s:trace = []
  let g:l = [1, 2, 3]
  let g:s = 'hello'
  let g:abc = 'ABC'
  let g:n2 = 'N2'
  let g:in1 = 'b'
  let g:d = {'k': 'v', 'f': {-> {'v': 7}}, 'up': function('toupper')}
  let g:F = {x -> 'F' .. string(x)}
  let g:FL = [g:F]
  let g:P = function('T', [1])
  let g:Fnc = g:F
  unlet! g:r
endfunction
let $XP_VAR = 'env'
let @a = 'reg'
let s:out = []
function! Value() abort
  try
    return exists('g:r') ? strtrans(string(g:r)) : '<none>'
  catch
    return v:exception
  endtry
endfunction
" Messages, value and side effects of one command block. Lambda numbers are kept: both sides
" must create the same lambdas in the same order.
function! Run(tag, cmd) abort
  call Reset()
  let v:errmsg = ''
  let text = ''
  let thrown = ''
  try
    let text = execute(a:cmd, 'silent!')
  catch
    let thrown = v:exception
  endtry
  let value = Value()
  call add(s:out, a:tag .. ' => ' .. value .. ' | ' .. strtrans(text) .. ' | ' .. strtrans(v:errmsg)
        \ .. ' | ' .. strtrans(thrown) .. ' | ' .. strtrans(string(s:trace)))
endfunction
function! Try(tag, cmd) abort
  call Reset()
  let thrown = ''
  try
    call execute(a:cmd, "")
  catch
    let thrown = v:exception
  endtry
  let value = Value()
  call add(s:out, a:tag .. ' => ' .. value .. ' | ' .. strtrans(thrown) .. ' | ' .. strtrans(string(s:trace)))
endfunction
"""

# Every context an expression is parsed in: (tag, command).
CONTEXTS = [
    ("eval", "let g:r = %E"),
    ("echo", "echo %E"),
    ("list", "let g:r = [%E, T('after')]"),
    ("skip-if", "if 0 | let g:r = %E | endif | let g:r = 'done'"),
    ("skip-and", "let g:r = 0 && (%E)"),
    ("skip-or", "let g:r = 1 || %E"),
    ("skip-tern", "let g:r = 1 ? 'left' : %E"),
    ("skip-tern2", "let g:r = 0 ? %E : 'right'"),
    ("skip-falsy", "let g:r = 3 ?? %E"),
    ("lambda", "let g:r = {-> %E}()"),
    ("arg", "let g:r = T(%E)"),
    ("interp", "let g:r = $'<{%E}>'"),
    ("return", "function! XpR()\nreturn %E\nendfunction\nlet g:r = XpR()"),
]


class Fuzzer:
    """Random expressions over a small grammar, some of them damaged afterwards."""

    ATOMS = ["1", "0", "42", "1.5", "0x1f", "0z12ab", "'s'", "'it''s'", '"d\\n"', '""', "g:l", "g:d",
             "g:s", "g:abc", "g:a{'b'}c", "g:d.k", "g:l[0]", "g:s[1:]", "$XP_VAR", "&ts", "@a", "v:true",
             "v:null", "nope", "[]", "{}", "function('len')", "#{a: 1}", "T(1)", "T(0)", "g:F(2)", "$'x{1}'", "g:d.f()"]
    BINARY = ["+", "-", "*", "/", "%", ".", "..", "==", "!=", "<", ">=", "==?", "==#", "=~", "!~",
              "is", "isnot", "&&", "||", "??"]
    DAMAGE = list("()[]{}'\",:?.+-*&|$@!#0 \\") + ["->", "||", "&&", "..", "nope", "T(3)"]

    # A lone bar would run arbitrary text as a command (`| q`); a whole scope (`g:`, `v:`) holds
    # paths and process ids that differ between the two binaries, `@*` the system clipboard.
    UNUSABLE = re.compile(r"(?<!\|)\|(?!\|)|^\s*\|\||\|\|\s*(?:0x|[a-z]+\b|@)|[a-z]:(?![\w{])|@[*+]")

    def __init__(self, seed: int) -> None:
        self.rng = random.Random(seed)

    def expr(self, depth: int) -> str:
        r = self.rng
        if depth <= 0 or r.random() < 0.15:
            return r.choice(self.ATOMS)
        sp = r.choice([" ", " ", "", "  "])
        sub = lambda: self.expr(depth - 1)
        kind = r.randrange(13)
        if kind <= 3:
            op = r.choice(self.BINARY)
            gap = " " if op.startswith("is") or op == "." else sp
            return f"{sub()}{gap}{op}{gap}{sub()}"
        if kind == 4:
            return f"{r.choice('!-+')}{sp}{sub()}"
        if kind == 5:
            return f"({sp}{sub()}{sp})"
        if kind == 6:
            return f"{sub()} ? {sub()} : {sub()}"
        if kind == 7:
            return "[" + f",{sp}".join(sub() for _ in range(r.randrange(4))) + "]"
        if kind == 8:
            return "{" + ", ".join(f"'{k}':{sp}{sub()}" for k in "abc"[: r.randrange(1, 4)]) + "}"
        if kind == 9:
            index = r.choice([sub(), f"{sub()}:{sub()}", ":", f"{sub()}:"])
            return f"{sub()}[{index}]"
        if kind == 10:
            method = r.choice(["len()", "string()", "T()", "g:F()", "{x -> x}()", "type()", "get(0, 9)"])
            return f"{sub()}->{method}"
        if kind == 11:
            return "{x -> " + sub() + "}(" + sub() + ")"
        return r.choice(["T", "string", "len", "type", "empty"]) + f"({sp}{sub()}{sp})"

    def damaged(self, text: str) -> str:
        r = self.rng
        at = r.randrange(len(text) + 1)
        how = r.randrange(4)
        if how == 0:
            return text[:at]
        if how == 1:
            return text[:at] + text[at + 1:]
        if how == 2:
            return text[:at] + r.choice(self.DAMAGE) + text[at:]
        return text[:at] + r.choice(self.DAMAGE) + text[at + 1:]

    def corpus(self, count: int) -> list[str]:
        out = []
        while len(out) < count:
            text = self.expr(1 + len(out) % 4)
            if len(out) % 3 == 0:
                text = self.damaged(text)
            if not self.UNUSABLE.search(text):
                out.append(text)
        return out


def quote(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


def cases(seed: int, count: int) -> list[tuple[str, str, str]]:
    """(function, tag, command) for every case, in the order both binaries run them."""
    out = []
    fixed = [line for line in (VALID + MALFORMED).splitlines() if line]
    for expr in fixed + Fuzzer(seed).corpus(count):
        for tag, template in CONTEXTS:
            out.append(("Run", f"{tag}: {expr}", template.replace("%E", expr)))
        out.append(("Try", f"try: {expr}", "let g:r = " + expr))
    nested = [AFTERWARDS.replace("{expr}", outer).replace("{nested}", "%N").replace("%N", inner)
              for inner in NESTED for outer in AROUND]
    for statement in STATEMENTS + nested:
        out.append(("Run", "stmt: " + statement.replace("\n", "<NL>"), statement))
        out.append(("Try", "try-stmt: " + statement.replace("\n", "<NL>"), statement))
    return out


def run(binary: Path, todo: list[tuple[str, str, str]]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        lines = [PRELUDE]
        for i, (function, tag, command) in enumerate(todo):
            if "\n" in command:
                # A multi-line block is sourced, so line continuation is joined by the script reader.
                block = Path(tmp) / f"b{i}.vim"
                block.write_text(command + "\n")
                command = f"source {block.name}"
            lines.append(f"call {function}({quote(tag)}, {quote(command)})")
        lines += [f"call writefile(s:out, {quote(str(out))})", "qa!"]
        script.write_text("\n".join(lines) + "\n")
        env = editor_env(binary, tmp, LC_ALL="en_US.UTF-8")
        try:
            done = subprocess.run([str(binary), "-u", "NONE", "-i", "NONE", "--headless", "-S", str(script)], env=env,
                                  cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        if not out.exists():
            return [f"NO OUTPUT rc={done.returncode} {done.stderr[-400:]!r}"]
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", default=str(ROOT / "rvim"))
    parser.add_argument("--seed", type=int, default=20261224)
    parser.add_argument("--count", type=int, default=400)
    args = parser.parse_args()
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = Path(args.binary).resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    todo = cases(args.seed, args.count)
    got, want = run(rvi, todo), run(ORACLE, todo)
    fails = 0
    if len(want) != len(todo):
        print(f"FAIL the oracle answered {len(want)} of {len(todo)} cases: {want[-1:]}")
        return 1
    for i in range(max(len(got), len(want))):
        g = got[i] if i < len(got) else "<missing>"
        w = want[i] if i < len(want) else "<missing>"
        if g != w:
            fails += 1
            if fails <= 40:
                print(f"FAIL rvi ={g!r}\n     nvim={w!r}")
    alone = run(rvi, [("Run", "keeps assigning", KEEPS_ASSIGNING)])
    if len(alone) != 1 or "=> [6, 7, 3] |" not in alone[0]:
        fails += 1
        print(f"FAIL a failing index expression breaks later assignments: {alone}")
    print(f"expr_parser_cursor_parity: {len(todo) - fails}/{len(todo)} pass (seed {args.seed})")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
