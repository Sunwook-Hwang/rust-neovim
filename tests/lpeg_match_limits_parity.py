#!/usr/bin/env python3
"""lpeg.match answers like nvim 0.12.6 at every limit, and a captured value costs no more than there (#572, #570).

A match keeps its values in its own Lua frame, so LuaJIT's limit for a frame is the only one: the counts at
which each kind of capture stops, the nesting and pattern limits, the numbers setmaxstack takes and all the error texts
are compared with nvim. So is the number of backtrack entries that fixed and random patterns need (#243). Cost needs an optimized binary; it is counted in retired instructions, so the load does not matter.

usage: lpeg_match_limits_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

LIMITS = r"""
local ok,e=pcall(function()
local L=vim.lpeg
out={}
local function R(n,f,...) local r={pcall(f,...)} local c=#r local s
 if r[1] then s='ok '..(select('#',unpack(r,2,c)))..' '..tostring(r[2]):sub(1,30):gsub('0x%x+','PTR')..' '..tostring(r[c]):sub(1,30):gsub('0x%x+','PTR') else s='ERR '..tostring(r[2]):gsub('0x%x+','PTR'):sub(1,160) end
 out[#out+1]=n..': '..s end
local x=('x'):rep(9000)
local function lim(n,mk,...) -- largest count that still works
 local lo,hi=1,8200 local a={...} local e
 local p=type(mk)=='userdata' and mk
 local function ok(k) local r,m=pcall(function() (p or mk(k)):match(x:sub(1,k),unpack(a)) end) if not r then e=m end return r end
 while lo<hi do local m=math.floor((lo+hi+1)/2) if ok(m) then lo=m else hi=m-1 end end
 out[#out+1]=n..': limit '..lo..' '..tostring(e):gsub('0x%x+','PTR') end
local function rep(p) return p^0 end
lim('C',rep(L.C(1))) lim('C init',rep(L.C(1)),1) lim('C 5 args',rep(L.C(1)),1,2,3) lim('Cp',rep(L.Cp()*1)) lim('Cc',rep(L.Cc'a'*1)) lim('Cc3',rep(L.Cc(1,2,3)*1))
lim('CC',rep(L.C(L.C(1)))) lim('Carg',rep(L.Carg(1)*1),1,7)
lim('Ct',rep(L.Ct(L.C(1)))) lim('Ct named',rep(L.Ct(L.Cg(L.C(1),'n'))))
lim('Ct inner',function(k) return L.Ct(L.Ct(L.C(1))^0*L.Ct(1)) end) lim('Ct group',function(k) return L.Ct(L.Cg(L.C(1)^0)) end)
lim('func',rep(L.C(1)/function(a) return a end)) lim('func many',function(k) return L.C(1)/function() return unpack({},1,k) end end)
lim('func many then C',function(k) return L.C(1)/function() return unpack({},1,k) end*L.C(1) end)
lim('func args',function(k) return (L.C(1)^0)/function(...) return select('#',...) end end)
lim('Cmt',rep(L.Cmt(1,function() return true,1 end))) lim('Cmt nested',function(k) return L.Cmt(L.C(1)^0,function() return true end) end)
lim('Cmt many',function(k) return L.Cmt(1,function() return true,unpack({},1,k) end) end) lim('Cmt none',rep(L.Cmt(1,function() return true end)))
lim('str',rep(L.C(1)/'%1a')) lim('str0',rep(L.P(1)/'%0a')) lim('query',rep(L.C(1)/{x='y'})) lim('num',rep(L.C(1)*L.C(1)/2)) lim('Cs',rep(L.Cs(L.C(1)/'q')))
lim('Cs inner',function(k) return L.Cs((L.C(1)/'q')^0) end) lim('Cb',function(k) return L.Cg(L.C(1),'n')*(L.Cb'n'*1)^0 end) lim('Cf',function(k) return L.Cf(L.C(1)^0,function(a,b) return a..'' end) end)
lim('acc',function(k) return L.Cc(0)*(L.C(1)%function(a) return a end)^0 end) lim('Cg',rep(L.Cg(L.C(1)))) lim('named only',rep(L.Cg(1,'z')))
for _,n in ipairs{1,199,200,201,202,300} do local p=L.P(1) for _=1,n do p=L.C(p) end R('nest C '..n,p.match,p,'ab') p=L.P(1) for _=1,n do p=L.Ct(p) end R('nest Ct '..n,p.match,p,'ab') end
local G=L.P{'('*(L.V(1)+'')*')'}
for _,m in ipairs{1,400,401,1000} do L.setmaxstack(m) for _,n in ipairs{100,195,197,198,199,200} do R('bt '..m..' '..n,G.match,G,('('):rep(n)..(')'):rep(n)) end end
local D=L.P{L.P(1)*L.V(1)+1} for _,n in ipairs{100,198,199,200,201,400} do R('bt default '..n,D.match,D,('a'):rep(n)) end
L.setmaxstack(400)
for _,m in ipairs{0,-1,1,2^31,2^31-1,1e9,'5','q'} do R('setmax '..m,L.setmaxstack,m) end R('setmax nil',L.setmaxstack) L.setmaxstack(400)
R('m0',L.match) R('m1',L.match,'a') R('m1p',L.match,L.P'a') R('mnil',L.match,nil,'a') R('mnum',L.match,1,12) R('mbad',L.match,print,{}) R('mfn',L.match,function() return 2 end,'abc') R('minit',L.match,L.P(1),'abc','x') R('minit2',L.match,L.P(1),'abc',-1) R('minit3',L.match,L.P(1),'abc',{})
for _,i in ipairs{0,1,3,4,5,-3,-4,2^53,-2^53,1.7,2^31,-2^31} do R('init '..i,L.match,L.Cp(),'abc',i) end
for _,n in ipairs{4,5,9,255} do for _,q in ipairs{0,1,2,65535,32768} do R('B '..n,L.B,L.P(n)) end end
local abc='abcdefghijklmnopqrstuvwxyz'
for n=1,20 do local chars,word=L.P(true),abc:sub(1,n) for c in word:gmatch'.' do chars=chars*c end -- a row of characters, up to the end of the subject
 for k,p in ipairs{chars,L.P(word),L.P(abc:sub(1,n/2))*L.S(abc:sub(n,n))^1+chars} do local s=''
  for _,subject in ipairs{word,word..'z',word..abc,word:sub(1,-2),word:sub(1,-2)..'!',word:sub(1,-2)..'!'..abc,'!'..word:sub(2),''} do
   for init=1,2 do s=s..' '..tostring((L.P(init-1)*p):match(subject)) end s=s..' '..tostring(p:match(('.'):rep(3)..subject,4)) end
  out[#out+1]='row '..k..' '..n..':'..s end end
local function cmt(...) local v={...} return L.Cmt(1,function() return true,unpack(v) end) end -- values of match-time captures that the match gives up
for k,p in ipairs{(cmt(1,2)*cmt(3)*'x'+cmt(4)*L.C(1))^0,(cmt(1,2)*'x'+L.C(1))^0,L.Ct((#(cmt(1)*cmt(2))*cmt(3)+L.C(1))^0),cmt(1)*(cmt(2)*(cmt(3)*'x'+L.C(1))+1)^0,-(cmt(1)*'x')*L.Cmt(cmt(5,6)*L.C(1),function(_,_,...) return true,select('#',...),... end),cmt(1)*'x'} do
 for n=0,5 do local r={p:match(('a'):rep(n))} for i,v in ipairs(r) do r[i]=type(v)=='table' and '{'..table.concat(v,',')..'}' or tostring(v) end out[#out+1]='given up '..k..' '..n..': '..#r..' '..table.concat(r,' ') end end
R('B256',L.B,L.P(256)) R('Bcap',L.B,L.C(1)) R('Bvar',L.B,L.P(1)^0) R('Carg0',L.Carg,0) R('Carg big',L.Carg,65536) R('Carg abs',L.match,L.Carg(2),'a',1,3) R('num big',function() return L.P(1)/70000 end)
R('loop',function() return L.P''^0 end) R('left',function() return L.P{L.V(1)} end) R('norule',function() return L.P{L.V'q'} end) R('cb',L.match,L.Cb'zz','a') R('cb num',L.match,L.Cb(1.5),'a') R('cb tab',L.match,L.Cb({}),'a')
R('num',L.match,L.C(1)/3,'a') R('strcap',L.match,L.C(1)/'%5','a') R('Csbad',L.match,L.Cs(L.P(1)/function() return {} end),'a') R('strval',L.match,L.Cc({})/'%1','a') R('strnone',L.match,(L.P(1)/function() end)/'%1','a') R('Cf0',L.match,L.Cf(1,print),'a') R('acc0',L.match,L.P(1)%print,'a') R('cmt pos',L.match,L.Cmt(1,function() return 9 end),'ab') R('cmt pos0',L.match,L.Cmt(1,function() return 1 end),'ab') R('cmt str',L.match,L.Cmt(1,function() return 'z' end),'ab')
R('fn err',L.match,L.P(1)/function() error('boom') end,'a') R('fn errt',L.match,L.P(1)/function() error({}) end,'a') R('cmt err',L.match,L.Cmt(1,function() error('boom',0) end),'a')
R('q meta',L.match,L.C(1)/setmetatable({},{__index=function(_,k) return k..'!' end}),'a') R('q err',L.match,L.C(1)/setmetatable({},{__index=function() error('ix') end}),'a') R('Ct nan',L.match,L.Ct(L.Cg(1,0/0)),'a') R('cmt back',L.match,(L.Cmt(L.C(1),function(_,_,a) return true,a,2 end)*'z'+L.Cmt(L.C(L.C(1)),function(_,_,a,b) return true,b end))^0*L.Cc'end','abc')
local eq={__eq=function() return true end} R('cb eq',L.match,L.Cg(L.C(1),setmetatable({},eq))*L.Cb(setmetatable({},eq)),'a')
R('size',function() local p=L.P'ab' for _=1,12 do p=p*p end return p:match(('ab'):rep(4096)) end)
R('rules',function() local g={L.V(1)*1+'a'} for i=2,1002 do g[i]=L.P'a' end return L.P(g) end)
for _,n in ipairs{249,250,251,999,1000,1001} do R('rules '..n,function() local g={'a'} for i=2,n do g[i]=L.P'a' end return L.match(g,'a') end) end
local p=L.P{L.C(1)*(L.Cmt('',function(s,i) return true,L.match(L.C(1)^0,s,i) end))} R('nested match',p.match,p,'abcdef')
for i,g in ipairs{"S <- A 'b'?  A <- 'a'","line <- word %nl?  word <- [0-9]+","S <- A [bc]? A .?  A <- 'a'","S <- (A 'b'?)*  A <- 'a'"} do for _,q in ipairs{'ab','aa','a','12\n','12','abac','abaab'} do R('call then optional '..i..q:gsub('\n','n'),vim.re.match,q,g) end end -- #268
for i=1,9000 do out.k=out.k or {} out.k[i]=L.Cc('c'..i) end R('9000 constants',L.match,out.k[9000],'')
end)
print(table.concat(out,'\n')) if not ok then print('SCRIPT',e) end vim.cmd'qa!'
"""

# Every '(' before the pattern fills one backtrack entry, so the deepest nesting that works tells how many the pattern
# itself needs. The random patterns are the same in both editors; match-time captures log their calls.
STACK = r"""
local ok,e=pcall(function()
local L=vim.lpeg local P,V,S,C=L.P,L.V,L.S,L.C
out={}
local log
local function strip(s) return (tostring(s):gsub('^.-:%d+: ',''):gsub('0x%x+','PTR')) end
local function peak(mk,subject) -- entries needed on `subject`, with the answer
 local ok,g=pcall(function() return P{'('*V(1)*')'+'['*V(2),mk(),mk(3),mk(4)} end)
 if not ok then return strip(g) end
 for k=397,0,-1 do log={} local r={pcall(g.match,g,('('):rep(k)..'['..subject..(')'):rep(k))}
  if r[1] or not tostring(r[2]):find('overflow') then for i,v in ipairs(r) do r[i]=strip(v) end return 398-k..' '..table.concat(r,',')..' '..table.concat(log,';') end end
 return 'too deep' end
local function deepest(name,p,open,close) -- nesting at which a recursive pattern stops
 local lo,hi=0,1000 while lo<hi do local m=math.floor((lo+hi+1)/2) if pcall(p.match,p,open:rep(m)..close:rep(m)) then lo=m else hi=m-1 end end
 out[#out+1]=name..': nesting '..lo end
deepest('empty',P{'('*V(1)*')'+''},'(',')') deepest('optional',P{('('*V(1)*')')^-1},'(',')') deepest('star',P{('('*V(1)*')')^0},'(',')')
deepest('text',P{('('*V(1)*')'+(1-S'()'))^0},'(',')') deepest('capture',P{C('('*V(1)*')'+'')},'(',')') deepest('Ct',P{L.Ct('('*V(1)*')'+L.Cc(1))},'(',')')
deepest('inner optional',P{'('*V(1)^-1*')'},'(',')') deepest('inner star',P{'('*V(1)^0*')'},'(',')') deepest('and',P{#P'('*'('*V(1)*')'+''},'(',')')
deepest('not',P{'('*-P'x'*V(1)*')'+''},'(',')') deepest('same first',P{'('*V(1)*')'+P'(('+''},'(',')') deepest('two rules',P{'('*V(2)*')'+'',V(1)},'(',')')
deepest('tail',P{'('*V(1)+''},'(','') deepest('any',P{1*V(1)+''},'(','') deepest('nested grammar',P{'('*P{V(2),P'x'+''}*V(1)*')'+''},'(',')')
deepest('expression',P{V(2)*(S'+-'*V(2))^0,V(3)*(S'*/'*V(3))^0,L.R'09'^1+'('*V(1)*')'+''},'(',')')
deepest('leaf',P{'('*V(1)*')'+V(2),'x'+P'yz'},'(','x)') deepest('leaf last',P{'('*V(1)*')'+V(2)*V(2),P''},'(',')') deepest('leaf choice',P{V(2)*V(1)*V(3)+'',P'('+S'[{'*1,P')'},'(',')')
for n=2,10 do local w=('abcdefghijk'):sub(1,n) local o=w:sub(1,-2)..'!' -- literals as alternatives and as the operand of '-', with the entries they need
 for k,mk in ipairs{function() return P(o)+P(w)+'a' end,function() return (1-P(w))^0 end,function() return V(2)*V(2)+'' end} do
  local g=P{'('*V(1)*')'+'['*V(3),P(o)*L.Cc'o'+P(w)+C'a',mk()} for _,q in ipairs{'',w,o,w..o,'a',w:sub(1,-2),o..'a'} do
   local s='' for _,m in ipairs{396,397,398,399} do local ok,x=pcall(g.match,g,('('):rep(m)..'['..q..(')'):rep(m)) s=s..' '..strip(x) end out[#out+1]='literal '..n..k..q..':'..s end end end
local letters={} for c=33,126 do letters[#letters+1]=string.char(c) end
for _,tail in ipairs{'','!','!?'} do -- rows of alternatives that the first character tells apart, up to more than one table holds
 for _,n in ipairs{2,3,64,94} do local p=P(false) for i=1,n do p=p+C(letters[i]*P(tail)) end
  for _,q in ipairs{p,p+C(2),p+S'ab~'*L.Cc'set',(p+C'~')^0,P{(V(2)+C(1))^0,p}} do local s=''
   for _,c in ipairs{'!','#','a','b','}','~','\0','\255',''} do for _,after in ipairs{'','!','!?','?'} do local r={q:match(c..after)} s=s..' '..#r..tostring(r[1])..tostring(r[2]) end end
   out[#out+1]='row of '..n..tail..':'..s end end end
do local p=P(false) for c=0,255 do p=p+string.char(c)*L.Cc(c) end local s='' for c=0,255 do s=s..' '..tostring(p:match(string.char(c))) end out[#out+1]='all characters:'..s..tostring(p:match'')
 p=P(false) for i=1,300 do p=p+string.char(i%7+97)*P(i%5)*L.Cc(i) end s='' for i=0,9 do s=s..' '..tostring(p:match(string.char(i+96)..('x'):rep(i%6))) end out[#out+1]='300 alternatives:'..s end
deepest('balanced re',require'vim.re'.compile"s <- '(' s ')' / ''",'(',')') deepest('list re',require'vim.re'.compile"s <- ('(' {| s |} ')')?",'(',')')
local seed=20261224 local function rnd(n) seed=(seed*1103515245%2^31+12345)%2^31 return math.floor(seed/65536)%n+1 end
local leaves={function() return P'a' end,function() return P'b' end,function() return S'ab' end,function() return S'bc' end,function() return P(1) end,function() return P'ab' end,function() return P'' end,
 function() return L.utfR(0x80,0x7ff) end,function() return L.utfR(0x100,0x20ac) end,function() return V(3) end,function() return V(4) end,function() return P(2) end,function() return P(false) end,function() return L.Cp() end,function() return L.R('az') end}
local count=0
local gen
local kinds={function(d) return gen(d)*gen(d) end,function(d) return gen(d)*gen(d)*gen(d) end,function(d) return gen(d)+gen(d) end,function(d) return gen(d)+gen(d)+gen(d) end,function(d) return gen(d)+'' end,
 function(d) return gen(d)^0 end,function(d) return gen(d)^1 end,function(d) return gen(d)^-1 end,function(d) return gen(d)^-2 end,function(d) return gen(d)^-3 end,
 function(d) return #gen(d) end,function(d) return -gen(d) end,function(d) return gen(d)-gen(d) end,function(d) return C(gen(d)) end,function(d) return L.Cg(gen(d)) end,
 function(d) return L.B(gen(d)) end,function(d) count=count+1 local n=count return L.Cmt(gen(d),function(_,i) log[#log+1]=n..'@'..i return n%4~=0 end) end,function(d) return P{gen(d),P'a'*V(1)^-1,P'b',P'c'} end}
function gen(d) if d==0 or rnd(5)==1 then return leaves[rnd(#leaves)]() end return kinds[rnd(#kinds)](d-1) end
local works=0
for n=1,2500 do local start=seed
 local function mk(rule) if rule==nil then seed=start count=0 return gen(4) end if rule==3 then return 'a'*gen(1) end return P'b'*V(3)+gen(1) end
 for _,subject in ipairs{'','abcab','bbaca','aa\195\169b','caabb'} do local r=peak(mk,subject) out[#out+1]=n..' '..subject..': '..r if not r:find('^%d') then break end works=works+1 end end
out[#out+1]='matched '..works
end)
print(table.concat(out,'\n')) if not ok then print('SCRIPT',e) end vim.cmd'qa!'
"""

SETUP = """
local L = vim.lpeg
S = ('x'):rep(1000)
P = %s
P:match(S)
"""
STEP = "for _ = 1, 300 do P:match(S) end return select('#', P:match(S))"
LIMIT = 1.15
ROUNDS = 5
COSTS = {
    "C": "L.C(1)^0",
    "Ct": "L.Ct(L.C(1)^0)",
    "named groups": "L.Ct(L.Cg(L.C(1), 'k')^0)",
    "Cs": "L.Cs((L.P'x'/'y')^0)",
    "function": "(L.C(1)/function(x) return x end)^0",
    "no capture": "L.P'y'",
    "two characters": "(L.P'x' * L.P'x')^0",
    "sets": "(L.S'xy' * L.S'xz')^0",
    "choice of three": "(L.P'y' + L.P'zz' + L.P'x')^0",
    "choice of words": "(L.P'foo' + L.P'bar' + 1)^0",
    "choice of two": "(L.P'yz' + L.P'x')^0",
    "same start": "(L.P'xy' + L.P'xx')^0",
    "optional": "(L.P'y'^-1 * L.P'x')^0",
    "difference": "(L.P'x' - L.P'xy')^0",
    "look ahead": "(#L.P'xx' * 1)^0",
    "call": "L.P{(L.P'x' * L.V(2))^0, L.P'x'}",
    "call with a choice": "L.P{L.V(2)^0, L.P'xy' + L.P'xx'}",
    "nested calls": "L.P{L.V(2)^0, L.V(3) * L.V(3), L.V(4) + L.P'y', L.P'xy' + 'x'}",
    "tail call": "L.P{L.P'x' * L.V(1) + L.P(-1)}",
}


def answers(binary: Path, home: str, lua: str) -> list[str]:
    script = Path(home, "limits.lua")
    script.write_text(lua)
    command = [str(binary), "-n", "--clean", "--headless", "-S", str(script)]
    done = subprocess.run(command, env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL,
                          capture_output=True, timeout=120)
    return (done.stdout + done.stderr).decode(errors="replace").replace("\r", "").splitlines()


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    failures = []
    with tempfile.TemporaryDirectory() as scratch:
        home = os.path.realpath(scratch)
        total = 0
        for lua, least in ((LIMITS, 150), (STACK, 5000)):
            expected, actual = answers(ORACLE, home, lua), answers(binary, home, lua)
            total += len(expected)
            if len(expected) < least or any(line.startswith("SCRIPT") for line in expected):
                failures.append(f"nvim did not finish the script: {expected[-3:]}")
            for want, got in zip(expected + ["(nothing)"], actual + ["(nothing)"]):
                if want != got:
                    failures.append(f"nvim: {want}\n    rvim: {got}")
            if len(expected) != len(actual):
                failures.append(f"{len(expected)} answers in nvim, {len(actual)} in rvim")
        if _work_meter.available():
            for name, pattern in COSTS.items():
                # A start of an editor can count 0.12 M more, a fifth of the smallest row, and never less: compare minima.
                counts, answered = ([], []), [None, None]
                for _ in range(ROUNDS):
                    for i, editor in enumerate((ORACLE, binary)):
                        count, answered[i] = _work_meter.lua_work(editor, editor_env(editor, home), SETUP % pattern, STEP)
                        counts[i].append(count)
                (base, cost), (want, got) = map(min, counts), answered
                print(f"{name}: {cost / base:.2f}x nvim")
                if want != got:
                    failures.append(f"{name}: {want} values in nvim, {got} in rvim")
                if cost > base * LIMIT:
                    failures.append(f"{name}: {cost / base:.2f}x the instructions of nvim, at most {LIMIT} expected")
        else:
            print("SKIP cost: no instruction counter here")
    for failure in failures[:20]:
        print("FAIL", failure)
    print("FAIL" if failures else f"PASS ({total} answers)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
