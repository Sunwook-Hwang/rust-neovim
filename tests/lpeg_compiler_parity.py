#!/usr/bin/env python3
"""vim.lpeg, vim.re and vim.glob check and compile patterns like nvim 0.12.6 (#267, #269).

A few patterns by name and thousands of random ones (the same in both editors) are built from every constructor, with
empty and full sets, grammars whose rules are unused, unreachable or recursive, and captures of all kinds. The error text
of each constructor, the results and captures on some subjects, the calls of match-time captures and the number of
backtrack entries needed are compared with nvim.

usage: lpeg_compiler_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

COMMON = r"""
local L=vim.lpeg local P,S,R,V,B,C=L.P,L.S,L.R,L.V,L.B,L.C
local file=assert(io.open(vim.env.LPEG_OUT,'wb')) file:setvbuf('line')
local function out(s) file:write((s:gsub('[%z\n]','?')),'\n') end
local function strip(s) return (tostring(s):gsub('^[^\n]-:%d+: ',''):gsub('0x%x+','PTR')) end
local function show(v) if type(v)~='table' then return strip(v) end
 local t={} for i,x in ipairs(v) do t[i]=show(x) end local keys={} for k in pairs(v) do if type(k)=='string' then keys[#keys+1]=k end end table.sort(keys)
 for _,k in ipairs(keys) do t[#t+1]=strip(k)..'='..show(v[k]) end return '{'..table.concat(t,',')..'}' end
local log
local function answer(f,...) log={} local r={pcall(f,...)} local t={} for i=1,table.maxn(r) do t[i]=show(r[i]) end t[#t+1]=table.concat(log,';') return (table.concat(t,'|')) end
"""

CASES = COMMON + r"""
local re=vim.re
for i,f in ipairs{
 function() return re.match('ab',"S <- A 'b'?  A <- 'a'") end, function() return re.match('12\n',"line <- word %nl?  word <- [0-9]+") end,
 function() return L.match(P{V'A'*P'b'^-1,A=P'a'},'abb') end, function() return L.match(P{V'A'*P'b'^-1,A=P'a'},'aa') end,
 function() return L.match(P{V'A'*P(1)^-1,A=P'a'},'ab') end, function() return L.match(P{V'A'*S'bc'^-1*V'A'*S'bc'^-1,A=P'a'},'abac') end,
 function() return L.match(P{V'A'*(-P'b'+C'b'),A=P'a'},'ab') end, function() return L.match(P{(V'A'*P'b'^-1)^0,A=P'a'},'abaab') end,
 function() return B(S''+P'aaaa'):match('aaaaaa',5) end, function() return B(P'aaaa'+S''):match('aaaaaa',5) end, function() return B(R()+P'aa'):match('aaaaaa',5) end,
 function() return B((S'a'-P'a')+P'aa'):match('aaaaaa',5) end, function() return B(S''):match'a' end, function() return S''^0 end, function() return (P(true)+S'')^0 end,
 function() return C(S'')*P'a' end, function() return C(S''*V'q') end, function() return P{S''*V(1)} end, function() return P{S''+V(1)} end, function() return P{S''^0*V(1)} end,
 function() return (C(S'')+C(''))^0 end, function() return (P(true)-S''):match'a' end, function() return (P'a'-P(false)):match'a' end, function() return (P(1)-P(1)+'a'):match'a' end,
 function() return P{P'a',B=P'a'+P'c'*V'B'*V'D'^0,D=P'd'^-1} end, function() return P{P'',B=P'a'*V'B'*V(1)^1} end, function() return re.compile("S <- 'x'  B <- '(' B ')' w* / 'a'  w <- ' '*") end,
 function() return P{P'a',B=V'D'^0,D=P''}:match'a' end, function() return P{P'a',B=V'D'^0,D=P'',E=V'B'} end, function() return P{P'a',V(3),V(4),'x'*V(2)+V(3)} end,
 function() return P{P'a',B=V'D'}:match'a' end, function() return P{'S',S='x'*V'A',A=P'a'^-1*V'S'^0} end, function() return P{'S',S=1} end, function() return P{'S'} end, function() return P{2,[2]=P'b'}:match'b' end,
 function() return P{P'a',[print]=V'z'} end, function() return P{P'a',b=V(print)} end, function() return P{P'a',b=print} end, function() return P{P'a',['1']=P'b',b=V'1'} end,
 function() return V'x':match'a' end, function() return (P'a'+V'x'*V'y'):match'a' end, function() return C(P{V'a',a=P'b'}*V(3)):match'a' end, function() return B(V'a') end, function() return B(C'a') end, function() return B(P(256)) end,
 function() return B(P{V'a'*V'a',a=P'b'+'c'}):match('bcb',3) end, function() return B(P{V'a',a=P'b'*V'a'+'c'}) end, function() return B(P{P'a',b=C'b'}):match('aa',2) end,
 function() return P'a'^(2^32) end, function() return P'a'^-(2^32) end, function() return ''^0 end, function() return P''^2 end, function() return (P'a'^0)^1 end, function() return ((#P'a')^0) end,
 function() return P'a'*nil end, function() return P'a'+print:x() end, function() return P'a'/nil end, function() return P'a'/true end, function() return P'a'/-1 end, function() return P'a'/40000 end,
} do out('case '..i..' '..answer(f)) end
local function chain(n,last) local g={V(2)} for i=2,n do g[i]=V(i+1) end g[n]=last return P(g) end -- 1000 calls are followed
for _,n in ipairs{2,3,7,250,998,999,1000} do for _,back in ipairs{1,2,3,n-1,n} do if back>0 then out('cycle '..n..' '..back..' '..answer(chain,n,V(back))) end end end
out('rules '..answer(chain,1001,V(1)))
do local function depth(p,open,close) local lo,hi=0,1000 while lo<hi do local m=math.floor((lo+hi+1)/2) if pcall(p.match,p,open:rep(m)..close:rep(m)) then lo=m else hi=m-1 end end return lo end
 local never=#P'x'*#P'y' -- its first set is empty, but it is not the empty set
 for k,p in ipairs{P{'('*V(1)+never*'a'+''},P{'('*V(1)*(never*'a')^0},P{'('*V(1)*(never*'a')^-1},P{'('*V(1)*-never},P{'('*V(1)*S''^0},P{'('*V(1)*S''^-1},P{'('*V(1)*-S''},P{'('*V(1)*B(S'')^-1},P{C(C('('*V(1)*P'')+'')*P''}} do
  out('tail '..k..' '..depth(p,'(','')) end
 local p=P'x' for _=1,150 do p='a'*(p+'b')+'c' end out('deep '..depth(P{'('*V(1)*(p+'')+''},'(','')) end
file:close() vim.cmd'qa!'
"""

RANDOM = COMMON + r"""
local first,last,skipped=loadstring('return '..vim.env.LPEG_RANGE)()
local seed local function rnd(n) seed=(seed*1103515245%2^31+12345)%2^31 return math.floor(seed/65536)%n+1 end
local function pick(t) return t[rnd(#t)] end
local errors,calls,names
local function try(p,f,...) local r,e=pcall(f,p,...) if r then return e end errors[#errors+1]=strip(e) return p end -- a constructor that refuses leaves its operand
local words={'a','b','ab','abc','ba','','aab','\195\169','\0','c'}
local atoms={function() return P(pick(words)) end,function() return P(pick(words)) end,function() return S(pick(words)) end,function() return P(pick{0,1,2,3,-1,-2}) end,function() return S'' end,function() return R() end,
 function() return R'\0\255' end,function() return R'\0`'+R'a\255' end,function() return pick{S'a'-P'a',S'ab'-P'b',P(1)-S'b',S'b'-S'',P(1)-P(1),P(1)-P(false)} end,function() return R'ac' end,function() return R('ab','xz','ca') end,function() return P(rnd(3)>1) end,
 function() return L.utfR(pick{0x20,0x61,0x80,0xe0},pick{0x7f,0xff,0x7ff,0x20ac,0x10ffff}) end,function() return L.Cp() end,function() return pick{L.Cc(),L.Cc(nil),L.Cc'k',L.Cc(1,nil,2)} end,function() return pick{L.Carg(1),L.Carg(2)} end,function() return L.Cb'n' end}
local gen
local function rule(d) return V(pick(names))*gen(d) end
local grammar
local kinds={function(d) return gen(d)*gen(d) end,function(d) return gen(d)*gen(d) end,function(d) return gen(d)*gen(d)*gen(d) end,function(d) return gen(d)*(gen(d)*gen(d)) end,
 function(d) return gen(d)+gen(d) end,function(d) return gen(d)+gen(d) end,function(d) return gen(d)+gen(d)+gen(d) end,function(d) return gen(d)+(gen(d)+gen(d)) end,function(d) return gen(d)+'' end,function(d) return gen(d)-gen(d) end,
 function(d) return try(gen(d),function(p) return p^0 end) end,function(d) return try(gen(d),function(p) return p^0 end) end,function(d) return try(gen(d),function(p) return p^rnd(3) end) end,function(d) return gen(d)^-1 end,function(d) return gen(d)^-(rnd(3)+1) end,
 function(d) return #gen(d) end,function(d) return -gen(d) end,function(d) return try(gen(d),B) end,function(d) return try(gen(d),B) end,
 function(d) return C(gen(d)) end,function(d) return L.Ct(gen(d)) end,function(d) return L.Cs(gen(d)) end,function(d) return L.Cg(gen(d)) end,function(d) return L.Cg(gen(d),'n') end,function(d) return L.Ct(L.Cg(gen(d),'n')*gen(d)) end,
 function(d) return gen(d)/pick{'<%0>','%1','x'} end,function(d) return gen(d)/pick{0,1,2} end,function(d) return gen(d)/{a='A',ab=false,b=7} end,function(d) return gen(d)/function(...) return select('#',...),(...) end end,
 function(d) return L.Cf(gen(d)*gen(d),function(a,b) return tostring(a)..tostring(b) end) end,function(d) return gen(d)*(gen(d)%function(a,b) return tostring(a)..tostring(b) end) end,
 function(d) calls=calls+1 local n=calls return L.Cmt(gen(d),function(_,i,...) log[#log+1]=n..'@'..i if n%4==0 then return false end if n%4==1 then return i,... end return true end) end,
 function(d) return grammar(d) end}
function gen(d) if names and rnd(d>0 and 6 or 3)==1 then return V(pick(names)) end if d<=0 or rnd(5)==1 then return pick(atoms)() end return pick(kinds)(d-1) end
function grammar(d) -- rules may be unused, unreachable, recursive or missing
 local outer=names names=pick{{1},{1,'A'},{1,2},{1,2,3},{1,2,3,4},{1,'A','B'},{1,'A','B','D'},{1,2,3,'A'}} local any=type(names[#names])=='string' and #names>2 -- order of string keys local g={} for _,k in ipairs(names) do g[k]=pick(kinds)(d) if rnd(2)==1 then g[k]=pick{P'a',S'bc',P(1),#P'a'}*g[k] end end
 if rnd(4)==1 and g.A then g[1]='A' end if rnd(40)==1 then g[names[#names]]=nil end names=outer
 return try(P'ab'^-1,function() local r,e=pcall(P,g) if r then return e end error(any and e:gsub("rule '%w+'",'rule') or e,0) end) end
local subjects={'','a','abcab','aabba','bbaca\0','a\195\169bc','caabb'}
local skip={} for _,n in ipairs(skipped) do skip[n]=true end
for n=first,last do if not skip[n] then
 local built={} local function make() seed=n*7919+17 errors={} calls=0 names=nil log={} return n%3==0 and gen(4) or grammar(n%3+1) end
 local ok,p=pcall(make) out(n..' '..(ok and 'built ' or strip(p))..table.concat(errors,'; '))
 if ok then for _,s in ipairs(subjects) do local init=pick{1,1,2,-1} out(n..' '..s..' '..init..' '..answer(L.match,p,s,init,'x','y')) end
  local fits,g=pcall(function() return P{'('*V(1)*-P'~'+'['*V(2),p} end) if fits then -- the entries that p needs, by the '(' that leave room for them
   local s=pick(subjects) local lo,hi=0,398 while lo<hi do local m=math.floor((lo+hi+1)/2) log={} local r,e=pcall(g.match,g,('('):rep(m)..'['..s,1,'x','y') if r or not tostring(e):find'overflow' then lo=m else hi=m-1 end end out(n..' entries '..398-lo) end end
end end
-- the same for the text form, and globs
local re=vim.re local rules local text
local items={"'a'",'"b"',"'ab'","''",'[ab]','[^a]','[a-c]','[]a]','.','%a','%nl','{}','=n','%s*',"'AB'i"}
local forms={function(d) return text(d)..' '..text(d) end,function(d) return text(d)..' '..text(d) end,function(d) return '('..text(d)..' / '..text(d)..')' end,function(d) return '('..text(d)..' / '..text(d)..' / '..text(d)..')' end,
 function(d) return '('..text(d)..')'..pick{'*','+','?','^2','^+1','^-2'} end,function(d) return '('..text(d)..')'..pick{'*','+','?'} end,function(d) return '&('..text(d)..')' end,function(d) return '!('..text(d)..')' end,
 function(d) return '{'..text(d)..'}' end,function(d) return '{| '..text(d)..' |}' end,function(d) return '{~ '..text(d)..' ~}' end,function(d) return '{:'..pick{'',' n:'}..' '..text(d)..' :}' end,function(d) return '('..text(d)..')'..pick{" -> 'x%0'",' -> 1',' -> 0',' -> f',' => m',' -> {}',' ~> g',' >> g'} end}
function text(d) if rules and rnd(d>0 and 5 or 3)==1 then return pick(rules) end if d<=0 or rnd(5)==1 then return pick(items) end return pick(forms)(d-1) end
local defs={f=function(a) return tostring(a)..'!' end,m=function(_,i,a) return i%3~=0,a end,g=function(a,b) return tostring(a)..tostring(b) end}
for n=first,last do seed=n*104729+5 local s rules=nil
 if n%2==0 then s=text(3) else rules=pick{{'S'},{'S','T'},{'S','T','U'}} local t={} for i,k in ipairs(rules) do t[i]=k..' <- '..pick{"'a' ",'[bc] ','',''}..text(2) end s=table.concat(t,'  ') end
 local ok,p=pcall(re.compile,s,defs) out('re '..n..' '..s..(ok and '' or ' '..strip(rules and #rules>2 and p:gsub("rule '%w+'",'rule') or p)))
 if ok then for _,q in ipairs(subjects) do out('re '..n..' '..q..' '..answer(p.match,p,q)) end end end
local parts={'*','**','?','[ab]','[!a]','{a,b}','a','b','/','.','{ab,c*}','[a-c]','**/','{,x}','\\*','[','{','{a,{b,c}}'}
for n=first,last do seed=n*15485863+3 local t={} for i=1,rnd(6) do t[i]=pick(parts) end local s=table.concat(t) local ok,p=pcall(vim.glob.to_lpeg,s) local r={}
 for i,q in ipairs{'a','a/b','ab','abc','a/b/c.a','','a.b','/a','*'} do r[i]=ok and tostring(p:match(q)) or '-' end out('glob '..n..' '..s..' '..(ok and '' or strip(p))..table.concat(r,',')) end
file:close() vim.cmd'qa!'
"""

# The first random pattern that crashes nvim is 9270.
COUNT = 9000
# A fold capture without nested captures, the last one inside another capture: nvim reads past that one and takes the next
# capture in its list, rvim finds no value.
FOLD_AT_END = [2922]


def answers(binary: Path, home: str, lua: str) -> list[str]:
    script, result = Path(home, "patterns.lua"), Path(home, "result")
    script.write_text(lua)
    result.unlink(missing_ok=True)
    environment = editor_env(binary, home)
    environment["LPEG_OUT"] = str(result)
    environment["LPEG_RANGE"] = f"1, {COUNT}, {{{', '.join(map(str, FOLD_AT_END))}}}"
    command = [str(binary), "-n", "-i", "NONE", "--clean", "--headless", "-c", f"luafile {script}", "-c", "cq 3"]
    done = subprocess.run(command, env=environment, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
    lines = result.read_bytes().decode(errors="backslashreplace").splitlines() if result.exists() else []
    return lines + [f"exit code {done.returncode} {done.stderr.decode(errors='replace')[-300:]}"]


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    failures = []
    total = 0
    with tempfile.TemporaryDirectory() as scratch:
        home = os.path.realpath(scratch)
        for lua, least in ((CASES, 90), (RANDOM, 10 * COUNT)):
            expected, actual = answers(ORACLE, home, lua), answers(binary, home, lua)
            total += len(expected)
            if len(expected) < least or expected[-1] != "exit code 0 ":
                failures.append(f"nvim did not finish the script: {expected[-3:]}")
            for want, got in zip(expected, actual):
                if want != got:
                    failures.append(f"nvim: {want}\n    rvim: {got}")
            if len(expected) != len(actual):
                failures.append(f"{len(expected)} answers in nvim, {len(actual)} in rvim: {actual[-2:]}")
    for failure in failures[:20]:
        print("FAIL", failure)
    print(f"FAIL ({len(failures)})" if failures else f"PASS ({total} answers)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
