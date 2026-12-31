#!/usr/bin/env python3
"""A user function that is compiled does with every line what the way line by line does.

The compiler takes `:let`, `:const`, `:call`, `:return`, `:if`, `:while`, `:try` and what belongs to
them, and leaves a function with anything else to the way line by line. So each statement is tried with
each form of expression and with its malformed neighbours: brackets that are missing or doubled, text,
a comment, `|` or `||` behind it, a missing blank, a range, a bang, a modifier, an abbreviation. Then all
operators of `:let` on all kinds of values, locked and shared ones too, and random damage. Each body runs
with its locals in slots, with them in `l:`, and line by line, plain and with `abort`; the messages, the
exception below `:try`, the result, the variables and what the called functions noted must be those of
nvim 0.12.6.
"""

from __future__ import annotations

import os
import random
import re
import sys

from _same_answers import compare_in_slots

GOOD = [
    "1", "-1", "0", "'a'", '"b\\n"', "kk", "l:kk", "a:p", "a:q", "yy", "l:yy", "a:no", "g:zz", "g:no", "[1, 2]", "{'a': 1}", "1.5",
    "v:true", "v:count1", "v:lnum", "v:version", "version", "&ic", "&g:ic", "&nosuch", "@a", '@"', "$HOME == ''", "0x1F", "017", "0b11",
    "9223372036854775807", "9223372036854775808", "-9223372036854775808", "''", "'it''s'", '"\\<Esc>\\x41"', "$'{kk}'", '$"{"a"}"',
    "len('ab')", "Id(3)", "Id( 3 )", "Id(3 , 4)", "Id(3,)", "Id()", "NoSuch(1)", "nosuch(1)", "len()", "len(1, 2)", "len(yy)", "Id(yy)", "Id(NoSuch())",
    "match('abc', 'c')", "match('abc', 'c', 1)", "match(a:q, 'q')", "match('abc', '\\%[')", "(1)", "((kk))", "(kk", "kk)", "()", "", " ",
    "Id(1)->len()", "kk->Id()", "a:q[0]", "a:q[9]", "a:d.k", "a:d.no", "a:d['k']", "Id(1)[0]", "{'a': 1}.a", "function('Id')(1)", "Raise(1)",
    "{-> 5}()", "kk ? 1 : 2", "0 ?? 7", "kk yy", "kk 'c'", "a{'b'}", "0z0102", "Id", "len", "firstline", "a:firstline", "a:0", "a:000", "self",
]
BINARY = ["+", "-", "*", "/", "%", ".", "..", "==", "!=", ">", ">=", "<", "<=", "=~", "!~", "is", "isnot", "&&", "||", "??", "==#", "==?", "=~#", "!~?",
          "is#", ">#", "<=?", "=", "+=", "->", "&", "|", "!", "===", "=~=", "<>", "...", "**", "&&&", "|||"]
SIDES = ["1", "kk", "'5a'", "a:q", "a:d", "1.5", "yy", "Id(2)", "-2", "!kk", "NoSuch()", "0"]
BEHIND = ["{}", "{} \"c", "{}\"c", "{} \"c | let g:zz = 9", "{} | let g:zz = 9", "{}|let g:zz = 9", "{} || let g:zz = 9", "{}||let g:zz = 9",
          "{} || Id(4)", "{} foo", "{} )", "({})", "({}", "-{}", "- {}", "!{}", "!-{}", "--{}", "+{}", "{}\t", "\t{}", "{} 'c | let g:zz = 9", "{},", "{}[", "{}.x", "{} . 'x'",
          "{} .. 'x'", "{}..'x'", "{}.'x'", "{} == 1 ? 2 : 3", "{} ? 2 : 3 || 4", "{} #c", "{}\\", "{} \\| let g:zz = 9"]
LET = ["let kk = {}", "let kk={}", "let  kk  =  {}", "let l:kk = {}", "let kk += {}", "let kk+={}", "let kk -= {}", "let kk *= {}", "let kk /= {}", "let kk %= {}",
       "let kk .= {}", "let kk ..= {}", "let kk..={}", "let kk.={}", "let kk + = {}", "let kk =+ {}", "let kk == {}", "let kk =~ {}", "let kk {}", "let {}", "let kk",
       "let yy = {}", "let yy += {}", "let l:yy .= {}", "let a:p = {}", "let a:new = {}", "let v:count = {}", "let v:lnum = {}", "let v:nosuch = {}", "let version = {}", "let g:zz = {}",
       "let g:zz .= {}", "let b:zz = {}", "let [kk, yy] = {}", "let [kk; yy] = {}", "let [kk] = {}", "let [kk, yy] += {}", "let kk[0] = {}", "let a:q[0] = {}", "let a:q[1:] = {}",
       "let a:d.k = {}", "let a:d.new = {}", "let a:d['k'] += {}", "let &ic = {}", "let &l:ic = {}", "let &ic += {}", "let &ic .= {}", "let &nosuch = {}", "let &sw = {}", "let &sw += {}",
       "let &sw .= {}", "let &tags = {}", "let &tags .= {}", "let &tags ..= {}", "let &tags += {}", "let $NOENV = {}", "let $NOENV .= {}", "let @a = {}", 'let @" = {}', 'let @".={}', "let @a .= {}",
       "let Kk = {}", "let l:Kk = {}", "let self = {}", "let firstline = {}", "let l: = {}", "let x:y = {}", "let 1x = {}", "let kk yy = {}", "let kk || let g:zz = {}", "let kk | let g:zz = {}",
       "let len = {}", "let count = {}", "let k{1}k = {}", "let kk =<< END\n{}\nEND", "let kk =<< trim END\n {}\n END", "let kk = {} =<< END", "let! kk = {}", "le kk = {}", "let\"kk = {}", "let'kk = {}", ":let kk = {}", " : : let kk = {}",
       "1let kk = {}", "silent let kk = {}", "silent! let kk = {}", "const cc = {}", "const kk = {}", "const l:cc = {}", "const cc += {}", "cons cc = {}", "const [c1, c2] = {}", "const cc || let g:zz = {}",
       "let kk = yy = {}", "let a:q += {}", "let kk = a:q | let kk += {}"]
CALL = ["call Id({})", "call Id( {} )", "call Id ({})", "call\tId({})", "call (Id({}))", "call ((Id({})))", "call (Id)({})", "call Id({}) + 1", "call Id({}) == 1", "call -Id({})", "call !Id({})",
        "call Id({})[0]", "call Id({})->len()", "call {}->Id()", "call len({})", "call (len({}))", "call match('abc', {})", "call (match('abc', 'b'))", "call match('abc', 'b') + 1", "call add(a:q, {})",
        "call (add(a:q, {}))", "call insert(a:q, {}, 5)", "call extend(a:d, {})", "call remove(a:d, {})", "call Id({}", "call Id{})", "call Id {}", "call {}", "call {}(1)", "call Id", "call Id(", "call", "call \"c", "call Id({}))", "call Id({}){}",
        "call Id({}) {}", "call Id({},", "call Id({},)", "call Id(,{})", "call Id({} {})", "call Id({}, {})", "call Id(1,2,3,4,5,6,7,8,{})", "call g:Id({})", "call s:Id({})", "call l:Id({})", "call a:f({})", "call a:p({})", "call kk({})",
        "call yy({})", "call NoSuch({})", "call nosuch({})", "call v:lua.nosuch({})", "call function('Id')({})", "call call('Id', [{}])", "call 'Id'({})", "call 1Id({})", "call Ranged({})", "1call Ranged({})", "1,3call Ranged({})", "%call Ranged({})",
        "call! Id({})", "cal Id({})", "ca Id({})", "callk Id({})", "call\"Id({})", "call(Id({}))", "silent call Id({})", "silent! call Id({})", "call a:d.fn({})", "call a:d.no({})", "call Raise({})",
        "call Id({}) .. 'x'", "call Id({}) ? 1 : 2", "call Id({}) && Id(4)", "call Id(1 || {}) || let g:zz = 9", "call Id(1) \"{} || let g:zz = 9"]
RETURN = ["return {}", "return{}", "return\t{}", "return({})", "return[{}]", "return -{}", "return ({}", "return {})", "return! {}", "retu {}", "ret {}", "return {} {}", "return", "return \"c", "return | let g:zz = 9", "return || let g:zz = 9", "return 1 || {}",
          "return \"{}", "return 'x", "silent return {}", "1return {}"]
BLOCK = ["if {}|let g:zz = 1", "if {}|let g:zz = 1|endif", "if({})|let g:zz = 1|endif", "if {} foo|let g:zz = 1|endif", "if|let g:zz = 1|endif", "if {}|let g:zz = 1|else|let g:zz = 2|endif", "if 0|elseif {}|let g:zz = 1|else|let g:zz = 2|endif",
         "if 1|elseif {}|let g:zz = 1|endif", "if 1|elseif|let g:zz = 1|endif", "if 0|elseif|let g:zz = 1|endif", "if {}|elseif 1|let g:zz = 1|else|let g:zz = 2|endif", "if 0|let g:zz = 1|else {}|let g:zz = 2|endif", "if 0|let g:zz = 1|else\"c|let g:zz = 2|endif\"c",
         "if 0|let g:zz = 1|else \"c|let g:zz = 2|endif foo", "if 0|let kk = (|call Id(|return )|endif", "if 0|let kk = {}|call Id({})|endif", "if! {}|let g:zz = 1|endif", "if 1|let g:zz = 1|else|let g:zz = 2|else|let g:zz = 3|endif",
         "if 1|let g:zz = 1|else|let g:zz = 2|elseif 1|let g:zz = 3|endif", "while {}|let g:zz .= 1|break|endwhile", "while|let g:zz .= 1|break|endwhile", "while {} foo|let g:zz .= 1|break|endwhile", "while g:zz < 3|let g:zz += 1|break {}|endwhile", "while g:zz < 3|let g:zz += 1|break|endwhile foo|let g:zz = 5",
         "while g:zz < 3|let g:zz += 1|if 1|break|endwhile|endif", "while g:zz < 3|let g:zz += 1|continue|let g:zz = {}|endwhile \"c", "break", "continue", "endif", "endwhile", "endtry", "finally", "else", "elseif {}", "try {}|let g:zz = 1|finally|let g:zz .= 2|endtry", "try|let g:zz = {}|finally foo|let g:zz .= 2|endtry",
         "try|let g:zz = {}|finally|let g:zz .= 2|endtry foo", "try|let g:zz = {}|endtry|let g:zz .= 3", "try|let g:zz = {}|finally|let g:zz .= 2|finally|let g:zz .= 3|endtry", "try|let kk = {}|finally|let g:zz .= 2|endtry", "try|call Id({})|finally|let kk .= 2|endtry|let g:zz = kk",
         "try|return {}|finally|let g:zz .= 2|endtry", "try|if {}|let g:zz = 4|endif|finally|let g:zz .= 2|endtry", "try|let g:zz = 1|finally|let kk = {}|endtry|let g:zz .= 3", "for i in {}|let g:zz .= string(i)|endfor", "throw {}", "echo {}", "echomsg {}", "echon {}", "execute {}", "eval {}", "unlet kk", "unlet yy", "unlet! yy", "lockvar kk|let kk = {}",
         "lockvar kk|let kk += {}", "\" {}", "", "   ", ":", "::", ":\"c"]

PATTERNS = ["'a'", "'5'", "''", "'\\%['", "'\\('", "'x\\{1,'", "'[a'", '"\\\\z"', "'\\cA'"]
VALUES = ["5", "'5a'", "''", "2.5", "[1, [2]]", "[]", "{'a': [1]}", "{}", "0z0102", "0z", "function('Id')", "function('Id', [1])", "v:true", "v:null", "{-> 1}", "v:_null_list", "v:_null_dict", "v:_null_string", "v:_null_blob"]
OPERATORS = ["=", "+=", "-=", "*=", "/=", "%=", ".=", "..="]
LOCKS = ["", "lockvar 1 g:Src", "lockvar 2 g:Src", "lockvar 3 g:Src", "const g:Held = g:Src", "lockvar 0 g:Src", "lockvar 1 g:Arg", "lockvar 3 g:Arg"]


def bodies() -> list[str]:
    """Bodies whose lines are separated by a newline; `{}` was the place of the expression."""
    r = random.Random(11)
    expressions = list(GOOD)
    expressions += [f"{a} {op} {b}" for op in BINARY for a, b in [(r.choice(SIDES), r.choice(SIDES)) for _ in range(5)]]
    expressions += [f"{a}{op}{b}" for op in BINARY for a, b in [(r.choice(SIDES), r.choice(SIDES)) for _ in range(3)]]
    expressions += [r.choice(["{} {} {} {} {}", "({} {} {}) {} {}", "{} {} ({} {} {})", "Id({} {} {}) {} {}"]).format(
        r.choice(SIDES), r.choice(BINARY[:20]), r.choice(SIDES), r.choice(BINARY[:20]), r.choice(SIDES)) for _ in range(150)]
    expressions += [form.replace("{}", r.choice(GOOD)) for form in BEHIND for _ in range(6)]
    out: list[str] = []
    for index, expression in enumerate(expressions):
        # The expression in one statement of each kind, all statements in turn.
        for forms in (LET, CALL, RETURN):
            out.append(forms[index % len(forms)].replace("{}", expression))
        out += [f"let kk = {expression}", f"return {expression}", f"if {expression}\nlet g:zz = 1\nelse\nlet g:zz = 2\nendif", f"call Id({expression})"]
    for form in LET + CALL + RETURN + BLOCK:
        for expression in ["1", "kk", "Id(3)", "NoSuch()", "'a'", "a:q", "a:d", *r.sample(GOOD, 3)]:
            line = form.replace("{}", expression)
            out.append(line.replace("|", "\n") if form in BLOCK else line)
            if "{}" not in form:
                break
    # Damage: a character less, more or doubled in what stands behind the command.
    for _ in range(int(os.environ.get("DAMAGED", "1500"))):
        form, expression = r.choice(LET[:16] + CALL[:20] + RETURN[:3]), r.choice(expressions)
        command, _, rest = form.replace("{}", expression).partition(" ")
        if not rest:
            continue
        at = r.randrange(len(rest))
        extra = r.choice(["", "", "(", ")", "'", '"', " ", ",", "|", "||", ".", "=", "-", "[", "]", rest[at]])
        out.append(f"{command} {rest[:at]}{extra}{rest[at + r.randint(0, 1):]}")
    # Nested expressions of nothing but what a local in a slot can stand in, with parts that fail.
    def nested(depth: int) -> str:
        if depth == 0 or r.random() < 0.2:
            return r.choice(["1", "0", "-3", "'5a'", "''", '"x"', "kk", "kk", "yy", "a:p", "a:q", "a:d", "a:no", "&ic", "v:true", "v:count1"])
        part = lambda: nested(depth - 1)
        return r.choice([
            lambda: f"{part()} {r.choice(BINARY[:21])} {part()}",
            lambda: f"{part()} {r.choice(BINARY[:27])} {part()}",
            lambda: f"({part()})",
            lambda: f"{r.choice('!-+')}{part()}",
            lambda: f"{r.choice(['Id', 'Id', 'len', 'NoSuch', 'nosuch', 'Raise'])}({part()})",
            lambda: f"Id({part()}, {part()})",
            lambda: f"match({part()}, {r.choice(PATTERNS)})",
            lambda: f"{part()} {r.choice(['=~', '!~', '=~#', '!~?'])} {r.choice(PATTERNS)}",
        ])()

    for number in range(int(os.environ.get("NESTED", "3000"))):
        form = ["let kk = {}", "let yy = {}", "call Id({})", "return {}", "let kk += {}", "let kk ..= {}", "const cc = {}",
                "if {}\ncall Id(1)\nelseif {}\ncall Id(2)\nelse\ncall Id(3)\nendif", "try\nlet kk = {}\nfinally\ncall Id({})\nendtry",
                "try\nreturn {}\nfinally\nlet kk = {}\nendtry", "while Id(kk) < 7\nlet kk += 1\ncall Id({})\nendwhile"][number % 11]
        while "{}" in form:
            form = form.replace("{}", nested(r.randint(1, 3)), 1)
        out.append(form)
    # nvim never ends when a List gets itself as its own end; `:let` alone lists all answers.
    lists = re.compile(r"[\s:]*(silent!? )?let!?\s*(\"|\||$)")
    # Without its end a here document takes the end of the function, and nvim asks for more.
    out = [body for body in dict.fromkeys(out) if "\nEND" in body or "=<<" not in body]
    return [body for body in out if not ("[1:]" in body and "a:q" in body.partition("=")[2]) and not lists.match(body)]


SCRIPT = r"""
set shell=/usr/bin/false
" No program for the clipboard: when it ends without reading, a message comes or does not.
let g:clipboard = {'name': 'own', 'copy': {'+': {l, t -> 0}, '*': {l, t -> 0}}, 'paste': {'+': {-> []}, '*': {-> []}}, 'cache_enabled': 0}
func! Id(...)
  call add(g:notes, a:000[:])
  return a:1
endfunc
" The lines around a body are such that its locals can be in slots: no `g:` name, no List.
func! On()
  call add(g:notes, 'on')
endfunc
func! Shared(value)
  let g:Shared = a:value
endfunc
func! Raise(n)
  call add(g:notes, 'raise')
  throw 'raised ' .. string(a:n)
endfunc
func! Ranged(...) range
  call add(g:notes, ['range', a:firstline, a:lastline])
endfunc
func! Fresh()
  let g:notes = []
  let g:Result = 'none'
  let g:zz = 0
  let b:zz = 0
  let v:errmsg = ''
  let @a = 'reg'
  let @" = 'unn'
  let $NOENV = 'env'
  set ic& sw& tags&
  let g:arg_q = ['q', 7]
  let g:arg_d = {'k': 5, 'fn': function('Id')}
endfunc
func! State()
  return [g:notes, g:zz, b:zz, v:errmsg, @a, @", $NOENV, &ic, &sw, &tags, g:arg_q, keys(g:arg_d), g:arg_d.k]
endfunc
func! Clean(text)
  return substitute(a:text, '<lambda>\d\+\|0x\x\+', 'N', 'g')
endfunc
let s:number = 0
func! Try(body, abort, timer)
  let s:number += 1
  let bodies = {'slots': '', 'names': "let g:unslotted = 1\n", 'read': "execute ''\n"}
  for way in ['slots', 'names', 'read']
    let head = 'func! F(p, q, d, f) ' .. (a:abort ? 'abort' : '') .. "\n" .. bodies[way] .. "let kk = 5\n"
    let tail = "\ncall On()\nreturn kk\nendfunc"
    try
      call execute(head .. a:body .. tail)
    catch
      call add(g:o, s:number .. ' not defined: ' .. v:exception)
      silent! call execute(tail)
      return
    endtry
    " An error can end everything up to the loop that runs the timers, so each call has a timer.
    call timer_start(0, function('Plain', [s:number, way, a:body, funcref('F')]))
    call timer_start(0, function('Caught', [funcref('F')]))
  endfor
endfunc
func! Note(...)
  if exists('g:about')
    call add(g:o, Clean(string(g:about + [g:Result, State()])))
    unlet g:about
  endif
endfunc
func! Plain(number, way, body, function, timer)
  call Note()
  call Fresh()
  let g:about = [a:number, a:way, a:body]
  call add(g:about, execute('let g:Result = a:function(3, g:arg_q, g:arg_d, function("Id"))', 'silent!'))
endfunc
func! Caught(function, timer)
  call Note()
  call Fresh()
  let g:about = ['try']
  try
    call execute('let g:Result = a:function(3, g:arg_q, g:arg_d, function("Id"))')
  catch
    let g:about += [v:exception, substitute(v:throwpoint, '.*\.\.', '', '')]
  endtry
endfunc
func! Locked(way, lock, left, operator, right)
  let first = {'slots': '', 'names': "let g:unslotted = 1\n", 'read': "execute ''\n"}[a:way]
  execute "func! F(p, q)\n" .. first .. "let kk = a:p\nlet yy = kk\nlet kk " .. a:operator .. " a:q\ncall Shared(yy)\nreturn kk\nendfunc"
  for tried in [1, 0]
    unlet! g:Src g:Arg g:Held
    let g:Src = eval(a:left)
    let g:Arg = eval(a:right)
    execute a:lock
    let [g:Result, g:Shared, v:errmsg] = ['none', 'none', '']
    let text = ''
    if tried
      try
        let g:Result = F(g:Src, g:Arg)
      catch
        let text = v:exception
      endtry
    else
      silent! let g:Result = F(g:Src, g:Arg)
      let text = v:errmsg
    endif
    let same = [g:Result is g:Shared, g:Result is g:Src, g:Result is g:Arg]
    let state = string([a:way, tried, a:lock, a:left, a:operator, a:right, text, g:Result, g:Shared, same, g:Src, g:Arg, islocked('g:Src'), islocked('g:Arg')])
    let after = ''
    try
      " What came out is not locked itself, but it can be a List or Blob that is.
      let g:Result += type(g:Result) == type([]) ? [9] : type(g:Result) == type(0z) ? 0z09 : 1
    catch
      let after = v:exception
    endtry
    call add(g:o, Clean(state .. string([after, g:Result, g:Src])))
  endfor
endfunc
"""


def main() -> int:
    def text(value: str) -> str:
        return '"' + value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t") + '"'

    lines = [SCRIPT, "call setline(1, ['1', '2', '3', '4'])"]
    for number, body in enumerate(bodies()):
        lines.append(f"call timer_start(0, function('Try', [{text(body)}, {number % 2}]))")
    r = random.Random(5)
    for lock in LOCKS:
        for left in VALUES:
            for operator in OPERATORS:
                for right in VALUES if not lock else [r.choice(VALUES), left]:
                    for way in ("slots", "names", "read") if r.random() < 0.3 else ("slots",):
                        lines.append(f'call Locked("{way}", "{lock}", {text(left)}, "{operator}", {text(right)})')
    # The timers run when the script is done: the last one starts another one, behind all others.
    lines.append("""func! End(times, timer)
  call Note()
  if a:times
    call timer_start(0, function('End', [a:times - 1]))
  else
    call writefile(g:o, 'out')
    qa!
  endif
endfunc
call timer_start(0, function('End', [3]))
finish""")
    return compare_in_slots(sys.argv, "\n".join(lines), 10000)


if __name__ == "__main__":
    raise SystemExit(main())
