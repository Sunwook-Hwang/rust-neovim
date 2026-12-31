#!/usr/bin/env python3
"""lpeg and re: every number that they take, as nvim 0.12.6 takes it (#921).

`lpeg.utfR(from, to)` with an upper end that is negative as a C int matched every character; nvim keeps 24 bits
of it and its sign. Here `P`, `^`, `B`, `R`, `S`, `utfR`, `V`, `Carg`, `Cg`, `Cb`, `Cc`, `/`, the start of a match, `setmaxstack` and
the numbers of `re` get the borders of 8, 16, 24, 32, 53 and 64 bits, fractions and strings, and random patterns look at the
first bytes of a range.

Usage: lpeg_numbers_parity.py [rvi-binary]
"""
from __future__ import annotations

import sys

from _same_answers import compare

LUA = r"""
-- every number that lpeg and re take
local L=vim.lpeg local re=vim.re local out={}
local function show(v) if type(v)=='string' then return ('%q'):format(v):gsub('[^ -~]',function(c) return '\\'..c:byte() end) elseif type(v)=='table' then local r={} for k,x in pairs(v) do r[#r+1]=tostring(k)..'='..show(x) end table.sort(r) return '{'..table.concat(r,',')..'}' else return (tostring(v):gsub('0x%x+','PTR')) end end
local function text(v) return type(v)=='string' and v:gsub('^%S*/([%w_]+%.lua:)','%1') or v end
local function R(n,f,...) local r={pcall(f,...)} local c=select('#',pcall(f,...)) c=math.max(c,#r) local s={} for i=1,math.min(c,12) do s[i]=show(text(r[i])) end out[#out+1]=n..': '..c..' '..table.concat(s,' '):sub(1,220) end
local P31,P32,P53,P63=2^31,2^32,2^53,2^63
local nums={0,1,2,3,-1,-2,-3,0.5,0.99,1.5,1.99,-0.5,-0.99,-1.5,-1.99,'2',' 3 ','0x2','-1','x','',true,vim.NIL,127,128,255,256,257,65535,65536,65537,70000,-65535,-65536,P31-1,P31,P31+1,-P31,-P31-1,-P31+1,P32-1,P32,P32+1,P32+2,-P32,-P32+1,-P32-1,P53,P53+1,-P53,P63,-P63,2^64,2^64+4096,-2^64,1e300,-1e300,1/0,-1/0,0/0,2^40+1,2^40+2}
local small={} for _,n in ipairs(nums) do local v=tonumber(n) small[#small+1]=n end
local subj='abcdefgh'
local function each(f) for i=1,#small do f(show(small[i]),small[i]) end end
-- P(n), as an operand too. A large count is refused or needs much memory: only what stays small.
local function i32(v) v=tonumber(v) if not v or v~=v then return 0 end if v>=P63 or v<-P63 then return 0 end v=v<0 and math.ceil(v) or math.floor(v) v=v%P32 return v>=P31 and v-P32 or v end
each(function(s,v) if math.abs(i32(v))<=300 then
  R('P '..s,function() return L.P(v):match(subj),L.P(v):match(''),L.P(v):match(('x'):rep(300)) end) R('P* '..s,function() return (L.P'a'*v):match(subj),(L.P'z'+v):match(subj),(v*L.P'b'):match(subj),(L.P(1)-v):match(subj) end) R('match '..s,L.match,v,subj) R('#P '..s,function() return (#L.P(v)):match(subj),(-L.P(v)):match(subj) end) end end)
-- p^n
each(function(s,v) local n=i32(v) if n<=300 and n>=-300 then for k,p in ipairs{L.P'a',L.P(1),L.C(1),L.P'a'+L.P'b',L.P'ab'} do
  R('^'..k..' '..s,function() local q=p^v return q:match(''),q:match('a'),q:match('ab'),q:match('aaab'),q:match(('a'):rep(400)),select('#',q:match('abab')) end) end end
  if n<=300 and n>=-300 then R('^empty '..s,function() return (L.P''^v):match('a') end) R('^opt '..s,function() return ((L.P'a'^-1)^v):match('aa') end) end
end)
R('^none',function() return L.P(1).__pow end) R('^nil',function() return L.P(1)^nil end) R('^pat',function() return L.P(1)^L.P(1) end) R('2^p',function() return (2^L.P(1)):match'a' end)
-- init and the limits
each(function(s,v) R('init '..s,L.match,L.Cp(),subj,v) R('init C '..s,L.match,L.C(1),subj,v) R('init B '..s,L.match,L.B('a')*L.Cp(),subj,v) end)
R('init nil',L.match,L.Cp(),subj,nil) R('init none',L.match,L.Cp(),subj)
each(function(s,v) R('maxstack '..s,L.setmaxstack,v) if math.abs(i32(v))<1e6 then R('after maxstack '..s,L.match,L.P{'('*(L.V(1)+'')*')'},('('):rep(20)..(')'):rep(20)) end end) L.setmaxstack(400) R('maxstack nil',L.setmaxstack,nil) R('maxstack none',L.setmaxstack) L.setmaxstack(400)
-- Carg, / number, Cg, Cb, Cc, Cf, acc
each(function(s,v) R('Carg '..s,function() return L.Carg(v):match('a',1,'A','B','C') end) R('/ '..s,function() return ((L.C(1)*L.C(1)*L.C(1))/v):match(subj) end) R('/Cc '..s,function() return (L.Cc(nil,false,3)/v):match(subj) end)
  R('Cg '..s,function() return L.Ct(L.Cg(L.C(1),v)*L.Cg(L.C(1),tonumber(v) or 1)):match(subj) end) R('Cb '..s,function() return (L.Cg(L.C(1),v)*L.Cb(v)):match(subj) end) R('Cb2 '..s,function() return (L.Cg(L.C(1),2)*L.Cb(v)):match(subj) end)
  R('Cc '..s,function() return L.Cc(v,v):match(subj) end) R('Cs '..s,function() return L.Cs(L.P(1)*(L.P(1)/function() return v end)*1):match(subj) end) R('Cmt '..s,function() return L.Cmt(1,function() return v end):match(subj) end) R('Cmt end '..s,function() return L.Cmt(L.P(3),function() return v,'x' end):match(subj) end)
  R('V '..s,function() return L.P{v,[v]=L.C'a'}:match(subj) end) R('V2 '..s,function() return L.P{L.V(v),[2]=L.C'a'}:match(subj) end) R('V3 '..s,function() return L.V(v):match(subj) end)
  R('table '..s,function() return (L.C(1)/{a=v}):match(subj) end) R('ptable '..s,function() return (L.Cc(v)/{[2]='two'}):match(subj) end) R('fold '..s,function() return L.Cf(L.Cc(v)*L.C(1),function(a,b) return tostring(a)..b end):match(subj) end) R('acc '..s,function() return (L.Cc(v)*(L.C(1)%function(a,b) return tostring(a)..b end)):match(subj) end)
  R('string '..s,function() return (L.Cc(v)/'<%1>'):match(subj) end) R('type '..s,L.type,v) R('S '..s,function() return L.S(v):match('2'),L.S(v):match(' ') end) R('R '..s,function() return L.R(v):match('-'),L.R(v):match('2') end)
  R('B '..s,function() if math.abs(i32(v))>300 then return 0 end return L.B(v):match(subj,4),L.B(v):match(subj,1),L.B(v):match(('x'):rep(400),300) end)
end)
for i=0,12 do R('strcap '..i,function() return (L.C(1)*L.C(1)*L.C(1)*L.C(1)*L.C(1)*L.C(1)*L.C(1)*L.C(1)*1*1/('<%'..i..'>')):match('abcdefghij') end) end
for _,n in ipairs{253,254,255,256,257,300,65535,65536} do R('B wide '..n,function() return L.B(L.P(n)):match(('x'):rep(70000),n+1),L.B(L.P(n)):match(('x'):rep(70000),n) end) end
-- utfR. nvim writes over its own memory when a wrong range is asked for its first byte (in a choice, a loop or a
-- lookahead), so that is not asked here.
local chars={'\0','a','A','\127','\194\128','\195\169','\223\191','\224\160\128','\237\160\128','\239\191\191','\240\144\128\128','\244\143\191\191','\244\144\128\128','\192\128','\128','\255','\240\159\152','' }
local ends={0,1,0x41,0x61,0x7f,0x80,0xe9,0x7ff,0x800,0xd800,0xffff,0x10000,0x10ffff,0x110000,-1,-2,-0x41,-0x80,-0x10000,P31-1,P31,P31+0x41,P31+0x61,P31+0x80,P31+0x10ffff,P31+0x800000,P31+0x7fffff,P32-1,P32,P32+0x41,P32+0x61,P32+0x80,P32+0x800,P32+0x10ffff,P32+0x110000,-P32+0x41,-P32+0x61,-P31,-P32,-P32-1,0.5,0x41+0.9,-0.5,-1.5,'0x41','97','x',P53,2^40+0x61,P63,-P63,1/0,0/0,0xff000000,0xff0000ff,0x81000041,0x80ffffff,0xffffff61,0x7fffffff}
for i,a in ipairs(ends) do for j,b in ipairs(ends) do
  R('utfR '..show(a)..' '..show(b)..' #'..i..','..j,function() local p=L.utfR(a,b) local r={} for k,c in ipairs(chars) do r[k]=tostring(p:match(c)) end
    r[#r+1]=text(select(2,pcall(function() local q=L.B(p) local x={} for _,c in ipairs(chars) do x[#x+1]=tostring(q:match(c,#c+1)) end return table.concat(x,',') end)))
    r[#r+1]=tostring((L.C(p)*L.Cp()):match('a\195\169')) return (table.concat(r,' '):gsub('nil','-')) end) end end
for _,c in ipairs{{0x41,0x5a},{0x41,0xe9},{0x80,0x10ffff},{0,0x10ffff},{0x7ff,0x800},{0xd800,0xdfff}} do for k,s in ipairs(chars) do R('utfR in '..c[1]..' '..c[2]..' '..k,function() local p=L.utfR(c[1],c[2]) return (p^0):match(s..s..'a'),(p+L.P'\128'):match(s),(#p):match(s),(-p):match(s),(p^-1*L.Cp()):match(s..s),((p-L.P'a')^1):match(s..'b') end) end end
-- re
for _,n in ipairs{'0','1','2','3','007','300','65535','-1','+1','+0','-0','-3','+3','','x'} do for _,s in ipairs{'','a','aaaa'} do R('re ^'..n..' '..s,function() return re.match(s,"'a'^"..n) end) end R('re =>'..n,function() return re.match('abc','({.}{.}{.}) -> '..n) end) R('re %'..n,function() return re.match('abc','%'..n) end) end
each(function(s,v) R('re.find '..s,function() return re.find(subj,"[c-e]",v) end) R('re.match '..s,function() return re.match(subj,"{.}",v) end) R('re.gsub '..s,function() return re.gsub(subj,"[c-e]",v) end) end)
-- values that are no pattern in a grammar
for i,v in ipairs{vim.NIL,vim.uv.new_timer(),newproxy(),newproxy(true),{},setmetatable({},{}),print,true,1,'x',L.P'a'} do for j,key in ipairs{'r',2,1.5,true,vim.NIL} do
  R('rule '..i..' '..j,function() return L.P{L.P'a',[key]=v}:match'a' end) R('first '..i..' '..j,function() return L.P{key,[key]=v}:match'a' end) end R('one '..i,function() return L.P{v}:match'a' end) end
-- a range beside other patterns: its first bytes decide which tests are made
math.randomseed(7) local seed=7 local function rnd(n) seed=(seed*1103515245+12345)%P31 return math.floor(seed/65536)%n+1 end
local good={0,0x41,0x61,0x7f,0x80,0xe9,0x7ff,0x800,0xd800,0xffff,0x10000,0x1f600,0x10ffff}
local function range() local a,b=good[rnd(#good)],good[rnd(#good)] return L.utfR(math.min(a,b),math.max(a,b)) end
local leafs={range,range,range,function() return L.P(1) end,function() return L.P'a' end,function() return L.P'\195\169' end,function() return L.S'aA\195\240' end,function() return L.Cp() end}
local function tree(d) if d==0 then return leafs[rnd(#leafs)]() end local k=rnd(8) local a=tree(d-1)
  if k<=2 then return a*tree(d-1) elseif k<=4 then return a+tree(d-1) elseif k==5 then return -a*tree(d-1) elseif k==6 then return #a*tree(d-1) elseif k==7 then return a^-2 else local ok,p=pcall(function() return a^0 end) return ok and p or a end end
for i=1,1500 do local ok,p=pcall(tree,1+i%3) if ok then local r={} for k=1,4 do local s='' for _=1,rnd(4) do s=s..chars[rnd(#chars)] end r[k]=show({p:match(s)}) end out[#out+1]='tree '..i..' '..table.concat(r,' ') else out[#out+1]='tree '..i..' '..show(text(p)) end end
for i=1,#out do out[i]=out[i]:gsub('[^ -~]',function(c) return '\\'..c:byte() end) end
vim.g.o = out
"""
SCRIPT = f"lua << EOF\n{LUA}EOF\n"

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
