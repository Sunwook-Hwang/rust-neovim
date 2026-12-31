-- Use only the shared ABI declarations, not the contract workload.
local f=assert(io.open('tests/highlight_native_probe.lua'));local source=f:read('*a');f:close()
assert(loadstring(source:sub(1,assert(source:find('local records={}',1,true))-1)))()
local ffi=require('ffi');local output={}
local function empty()return ffi.new('HlAttrs',{rgb_fg_color=-1,rgb_bg_color=-1,rgb_sp_color=-1,hl_blend=-1,url=-1})end
local ids={};for i=1,64 do local a=empty();a.rgb_fg_color=i*7919;a.rgb_bg_color=i*101;a.hl_blend=i%2==0 and 35 or -1;ids[i]=ffi.C.hl_get_syn_attr(0,0,a)end
local function bench(name,count,fn)
 local sum=0;for i=1,10000 do sum=sum+fn(i)end
 sum=0;local t=vim.uv.hrtime();for i=1,count do sum=sum+fn(i)end
 output[#output+1]={case=name,iterations=count,ns=(vim.uv.hrtime()-t)/count,checksum=sum}
end
bench('combine-cached',400000,function(i)return ffi.C.hl_combine_attr(ids[i%64+1],ids[(i*7)%64+1])end)
local through=ffi.new('bool[1]')
bench('blend-cached',400000,function(i)through[0]=false;return ffi.C.hl_blend_attrs(ids[(i*3)%64+1],ids[(i%32)*2+2],through)end)
bench('blend-through-cached',400000,function(i)through[0]=true;return ffi.C.hl_blend_attrs(ids[(i*3)%64+1],ids[(i%32)*2+2],through)end)
bench('blend-disabled',400000,function(i)through[0]=true;return ffi.C.hl_blend_attrs(ids[(i*3)%64+1],ids[(i%32)*2+1],through)end)
bench('syn-attribute-hit',400000,function(i)return ffi.C.syn_attr2entry(ids[i%64+1]).rgb_fg_color end)
local e=ffi.new('Error[1]',{{type=-1}});local arena=ffi.new('Arena[1]')
bench('attribute-dictionary',60000,function(i)local d=ffi.C.hl_get_attr_by_id(ids[i%64+1],true,arena,e);local n=tonumber(d.size);ffi.C.arena_mem_free(ffi.C.arena_finish(arena));return n end)
local ns=vim.api.nvim_create_namespace('highlight-bench');local groupids={}
for i=1,64 do vim.api.nvim_set_hl(ns,'HighlightBench'..i,{fg=i*19});groupids[i]=ffi.C.syn_name2id('HighlightBench'..i)end
local n=ffi.new('int[1]')
bench('namespace-cached',400000,function(i)n[0]=ns;return ffi.C.ns_get_hl(n,groupids[i%64+1],false,false)end)
io.write(vim.json.encode(output))
