#!/usr/bin/env python3
"""The functions that make patterns check their arguments and cost like those of nvim 0.12.6 (#570).

Every function of vim.lpeg and every operator gets each pair of values of all types: the error texts, and whether the
result is one of the operands, are compared with nvim. So are grammars with metatables, the number of Lua values a pattern
can hold, errors in the middle of a constructor, patterns that hold themselves, and chains of millions of nodes. A pattern was a Rust object that Lua
reached through two userdata and a table: vim.glob.to_lpeg() needed 6 times the instructions of nvim.

usage: lpeg_constructor_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

CASES = r"""
local L=vim.lpeg local P,S,R,V=L.P,L.S,L.R,L.V
local file=assert(io.open(vim.env.LPEG_OUT,'wb')) file:setvbuf('line') local function out(s) file:write((s:gsub('[%z\n]','?')),'\n') end
local function strip(s) return (tostring(s):gsub('0x%x+','PTR')) end
local mt=getmetatable(P(1))
local a,cap=P'a',P'a'/type
local values={{'none'},{'nil',nil},{'true',true},{'false',false},{'0',0},{'2',2},{'-1',-1},{'1.9',1.9},{'2^32',2^32},{'nan',0/0},{'inf',1/0},{'70000',70000},{'empty',''},{'a','a'},{'ab','ab'},{'"3"','3'},{'"0x10"','0x10'},{'long',('x'):rep(300)},
 {'{}',{}},{'{1}',{1}},{'{"x"}',{'x'}},{'{x}',{x=a}},{'grammar',{'x',x=a*'b'}},{'no rule',{'x',x=a,y=1}},{'open',{V'q'}},{'nul name',{'x\0y'}},{'bytes',{V'\255\254'}},{'loop',{(a+'')*V(1)}},{'index',setmetatable({'x'},{__index=function(_,k) return k=='x' and a end})},
 {'index error',setmetatable({'x'},{__index=function() error'from __index' end})},{'type',type},{'function',function() end},{'thread',coroutine.create(type)},{'stdout',io.stdout},{'NIL',vim.NIL},{'cdata',1LL},{'a pattern',a},{'capture',cap},{'V',V'x'},{'true pattern',P(true)},{'false pattern',P(false)},{'set',S'xy'},{'any',P(1)},{'empty set',S''}}
local names=vim.tbl_keys(L) for k in pairs(mt) do if k~='__index' then names[#names+1]=k end end table.sort(names)
for _,name in ipairs(names) do local f=L[name] or mt[name] if type(f)=='function' and name~='setmaxstack' then
 for _,x in ipairs(values) do for _,y in ipairs(values) do
  local n=x[1]=='none' and 0 or y[1]=='none' and 1 or 2
  if (n>0 or y[1]=='none') and not (name=='__pow' and (y[1]=='70000' or y[1]=='inf')) then
   local r={pcall(function() if n==0 then return f() elseif n==1 then return f(x[2]) end return f(x[2],y[2]) end)}
   local v=r[2] local same=r[1] and (n>0 and rawequal(v,x[2]) and 'first' or n>1 and rawequal(v,y[2]) and 'second') or ''
   out(name..' '..x[1]..' '..y[1]..' '..#r..' '..(r[1] and (L.type(v) or strip(v)) or strip(v))..' '..same)
  end end end end end
for _,v in ipairs{0,1,-1,'7','x',21474836,21474837} do out('setmaxstack '..strip(select(2,pcall(L.setmaxstack,v)))) end L.setmaxstack(400)
local function try(name,f,...) local r={pcall(f,...)} for i=1,table.maxn(r) do r[i]=strip(L.type(r[i]) or r[i]) end out(name..' '..table.concat(r,'|')) end
-- 65535 values: joined ones add up, the same table counts once
local function many(n) local t={} for i=1,n do t[i]=i end local p=L.Cc(unpack(t)) return p end
local k=many(5000) local all=k for _=2,13 do all=all*many(5000) end
try('65000',function() return all end) try('65001',function() return all*L.Cc'x' end) try('65535',function() return all*many(535) end) try('65536',function() return all*many(536) end) try('twice',function() return all*all end)
try('key',function() return (all*many(535))/type end) try('nil key',function() return L.Cg(all*many(535),nil) end) try('rule',function() return P{all*many(535)} end) try('rules',function() return P{all,x=many(536)} end) try('rules fit',function() return P{all,x=many(534)} end)
local d=P'ab' for _=1,16 do d=d*d end try('doubled',function() return d:match(('ab'):rep(65536)),d:match(('ab'):rep(65535)) end)
local r={} for i=1,1001 do r[i]=a end try('too long',function() return P'ab'^1000000000 end) if vim.fn.has('linux') == 0 then --[[ nvim refuses it at 2 GB, rvim at more than Linux may have ]] try('too long doubled',function() local q=P(('x'):rep(100000000)) for _=1,9 do q=q*q end end) end
try('1001 rules',P,r) r[1001]=nil try('1000 rules',P,r)
-- keys keep their values wherever the pattern goes
local function key(i) return L.Cc('k'..i,{i},nil,i) end
local p=key(1)*(key(2)+'x')-key(3)*'z' p=L.Ct(p*P{'S',S=key(4)*V'T',T=key(5)*L.Cg(key(6),'g')*L.Cb'g'})/function(t) return vim.inspect(t) end
try('values',function() return p:match'' end) try('strings',function() return (L.C'a'/'<%1>'*(L.C'b'/'[%1]'))*(L.C'c'/{c='C'}):match'c':len():rep(1) end)
try('string values',function() return ((L.C'a'/'<%1>')*(L.C'b'/'[%1]')*(L.C'c'/'{%0}')):match'abc' end)
-- after an error in a function that runs inside of a constructor, the next one is as before
for _=1,3 do try('error inside',P,setmetatable({'x'},{__index=function() error({}) end})) try('constructor inside',P,setmetatable({'x'},{__index=function() return P'q'*'r' end})) end
try('nested',function() return P(setmetatable({'x'},{__index=function() return P{'y',y=P'n'*V'z',z=P'm'} end})):match'nm' end)
-- identity, metatable, finalizer: a pattern whose finalizer a script calls is freed twice by nvim, which ends it at a later collection
try('gc',function() local q=P'ab' q:match'ab' if not vim.env.LPEG_ORACLE then mt.__gc(q) mt.__gc(q) end return q:match'ab' end) try('gc no pattern',mt.__gc,1) try('metatable',function() return getmetatable(P(2))==mt,mt.__index==L end)
try('no pattern',function() return P'a'*debug.setmetatable(newproxy(),nil) end) try('method',function() return P'a':nothing() end) try('call',function() return P'a':match() end) try('call 2',function() return P'a':match{} end)
do local weak=setmetatable({},{__mode='v'}) for i=1,200 do local f f=function() return f end local q=L.V()*(P(1)/f) f=q weak[i]=q weak[-i]=L.Cmt(P(1),function() return q end) end collectgarbage() collectgarbage() out('cycles '..(vim.tbl_count(weak)<=2 and 'collected' or 'left')) end
try('own key',function() local q=V() return P{q,[q]=a}:match'a' end)
local loc=L.locale() try('locale',function() return loc.alpha:match'x',(loc.digit^1):match'123a',L.locale(loc)==loc end) try('locale fields',L.locale,setmetatable({},{__newindex=function(_,n) error('new '..n,0) end}))
try('long chain',function() local q=P'a' for _=1,3000 do q=q*'b' end return q:match('a'..('b'):rep(3000)) end) try('repeat',function() return (P'a'^20000):match(('a'):rep(20001)) end) try('repeat max',function() return (P'a'^-20000):match(('a'):rep(20001)) end)
-- trees of millions of nodes in a row: made, matched, closed in a grammar and given back, one after the other
try('long repeat',function() local q=P'ab'^4000000 return q:match'ab',(q^-1):match'ab' end)
try('long set',function() return (S'xy'^4000000):match'x' end) try('long behind',L.B,P'ab'^4000000) try('long table',function() return L.Ct(P'ab'^4000000):match'ab' end)
try('long rule',function() local q=P{P'ab'^4000000*V(1)} return q:match'ab' end) try('long rules',function() return P{V(2)*(P'ab'^2000000),P'c'^2000000}:match'c' end)
try('long left',function() local q=P'ab' for _=1,20000 do q=q*'b' end return q:match'ab',P{q*V(1)}:match'ab' end) try('long right',function() local q=P'ab' for _=1,20000 do q=P'b'*q end return q:match'b' end)
try('long choice',function() local q=P'ab' for _=1,10000 do q=q+'b' end for _=1,10000 do q=P'cb'+q end return q:match'ab',P{q+V(1)*'x'} end)
-- operands inside of each other: nvim has no limit but its stack
for name,f in vim.spairs{['and']=function(q) return #q end,seq=function(q) return P'a'*L.Ct(q)*'b' end,choice=function(q) return (q+'x')*'y' end,rep=function(q) return P(1)*q^0 end,opt=function(q) return (P'a'*q)^-1 end} do
 for _,n in ipairs{150,1000,name=='and' and 3000 or name=='seq' and 4000 or nil} do try('nested '..name..n,function() local q=a for _=1,n do q=f(q) end return q:match'aaaa' end) end end
file:close() vim.cmd'qa!'
"""

SETUP = "L=vim.lpeg a,b=L.P'abc',L.S'xyz' f=function() end "
STEP = "for _=1,%d do local _=%s end collectgarbage()"
# expression, repetitions, most it may need of the instructions of nvim
COSTS = {
    "glob": ("vim.glob.to_lpeg('**/file_{1,2}*.{lua,txt}')", 150, 1.4),
    "string": ("L.P'abc'", 20000, 1.55),
    "sequence": ("a*b", 20000, 1.25),
    "choice": ("a+b", 20000, 1.25),
    "function capture": ("a/f", 20000, 1.25),
    "grammar": ("L.P{'S',S=L.V'A',A=a}", 5000, 1.5),
    "text form": ("vim.re.compile('{| ({[a-z]+} / .)* |}')", 1000, 1.4),
}
ROUNDS = 3


def answers(binary: Path, home: str) -> list[str]:
    script, result = Path(home, "constructors.lua"), Path(home, "result")
    script.write_text(CASES)
    result.unlink(missing_ok=True)
    environment = editor_env(binary, home)
    environment["LPEG_OUT"] = str(result)
    if binary == ORACLE:
        environment["LPEG_ORACLE"] = "1"
    command = [str(binary), "-n", "-i", "NONE", "--clean", "--headless", "-c", f"luafile {script}", "-c", "cq 3"]
    done = subprocess.run(command, env=environment, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=900)
    lines = result.read_bytes().decode(errors="backslashreplace").splitlines() if result.exists() else []
    return lines + [f"exit code {done.returncode} {done.stderr.decode(errors='replace')[-300:]}"]


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    failures = []
    with tempfile.TemporaryDirectory() as scratch:
        home = os.path.realpath(scratch)
        expected, actual = answers(ORACLE, home), answers(binary, home)
        if len(expected) < 40000:
            failures.append(f"nvim gave {len(expected)} answers: {expected[-1]}")
        if len(expected) != len(actual):
            failures.append(f"{len(expected)} answers in nvim, {len(actual)} in rvim: {actual[-1]}")
        failures += [f"nvim: {want}\n    rvim: {got}" for want, got in zip(expected, actual) if want != got]
        if _work_meter.available():
            for name, (expression, times, limit) in COSTS.items():
                step = STEP % (times, expression)
                counts = [
                    min(_work_meter.lua_work(editor, editor_env(editor, home), SETUP, step)[0] for _ in range(ROUNDS))
                    for editor in (ORACLE, binary)
                ]
                print(f"{name}: {counts[1] / counts[0]:.2f}x nvim")
                if counts[1] > limit * counts[0]:
                    failures.append(f"{name}: {counts[1]:,} instructions, nvim {counts[0]:,}; the limit is {limit}x")
    for failure in failures[:40]:
        print(f"[FAIL] {failure}")
    if sys.platform == "linux":
        print("lpeg_constructor_parity: no pattern of 2 GB, which nvim refuses for its length and which Linux may not have")
    print(f"{len(failures)} differences" if failures else f"PASS ({len(expected)} answers)")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
