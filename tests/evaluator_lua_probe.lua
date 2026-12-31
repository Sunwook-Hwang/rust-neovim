-- Function contracts only: no editor UI or end-to-end performance workload.
local rows = {}
local function canonical(v, seen)
  local t=type(v)
  if t=='string' then return {t,v} end
  if t=='number' or t=='boolean' then return {t,tostring(v)} end
  if t~='table' then return {t,tostring(v)} end
  seen=seen or {}; if seen[v] then return {'cycle'} end; seen[v]=true
  local entries={};for k,x in pairs(v) do entries[#entries+1]={canonical(k,seen),canonical(x,seen)} end
  table.sort(entries,function(a,b)return vim.json.encode(a[1])<vim.json.encode(b[1])end)
  seen[v]=nil;return {vim.islist(v) and 'list' or 'dict',entries}
end
local function check(label,fn)
  if os.getenv("REOVIM_PROBE_TRACE") then io.stderr:write(label.."\n");io.stderr:flush()end
  local ok,value=pcall(fn)
  if not ok then value=tostring(value):match('(E%d+:.*)') or tostring(value):gsub('^.-:%d+: ','') end
  rows[#rows+1]={label=label,ok=ok,value=canonical(value)}
end
local function eval(expr)check(expr,function()return vim.fn.eval(expr)end)end
for _,expr in ipairs({"keys({'a':1,'b':2})","values({'a':1,'b':2})","items({'a':1})","extend([1,2],[3])","extendnew([1],[2])","extend({'a':1},{'a':2},'keep')","extendnew({'a':1},{'a':2},'force')","map([1,2,3],'v:val*2')","mapnew([1,2],'v:key+v:val')","filter([1,2,3,4],'v:val%2')","map('abc','toupper(v:val)')","filter({'a':1,'b':2},'v:val>1')","map(0z0102,'v:val+1')","sort([3,1,2])","sort([3,1,2],'N')","sort(['10','2','1'],'n')","sort(['b','A','a'],'i')","uniq([1,1,2,2,1])","uniq(['A','a','b'],'i')","getcharsearch()","mode(1)","state('')","state('moxacSs')","getmarklist()","getjumplist()","getchangelist()","bufnr('%')","last_buffer_nr()","haslocaldir()","getcwd()","string(0z00FF)","str2list('한🙂')","list2str([65,0xD55C])"}) do eval(expr)end
for _,text in ipairs({'null','true','false','0','-1','9223372036854775807','-9223372036854775808','1.25','1e-3','[]','{}','[1,true,null,"a"]','{"a":1,"b":[2,3]}','{"a":1,"a":2}','"\\uD55C"','"\\uD83D\\uDE42"','"\\u0000"','[','{','[1,]','{"a":}','"\\uD800"','"\\uDC00"','"\\uD800x"','01','1e','NaN','Infinity'}) do
 check('json:'..text,function()return vim.fn.json_decode(text)end)
end
for _,n in ipairs({0,1,2,7,31,1023,1024,1025}) do
 for _,seed in ipairs({'a','한🙂','a\0b','\r\n','"\\'}) do
  local text=string.rep(seed,n)
  check('json-roundtrip:'..n..':'..seed,function()return vim.fn.json_decode(vim.fn.json_encode({text,n,true}))end)
  check('mpack-roundtrip:'..n..':'..seed,function()return vim.fn.msgpackparse(vim.fn.msgpackdump({{text,n,true}}))end)
 end
end
for _,value in ipairs({{}, {a=1,b={2,3}}, {['a\0b']=17}, {nested={x={y=true}}}, {vim.NIL,false,true}, {integer=9223372036854775807}})do
 check('mpack-map:'..vim.inspect(value),function()return vim.fn.msgpackparse(vim.fn.msgpackdump({value}))end)
end
for _,bytes in ipairs({{0x80},{0x81,0xa1,0x61,1},{0x82,0xa1,0x61,1,0xa1,0x61,2},{0x81,1,2},{0x81,0xa3,0x61,0,0x62,3},{0x91},{0xc1},{0xc4,3,0x61}})do
 local packed=string.char(unpack(bytes));check('mpack-bytes:'..table.concat(bytes,','),function()return vim.fn.msgpackparse({packed})end)
end
for _,text in ipairs({'','a','ab','한🙂','á','A\0B'}) do
 check('lua-api:'..text,function()vim.g.reovim_lua_probe={text,17,true};return vim.g.reovim_lua_probe end)
 check('lua-stricmp:'..text,function()return vim.stricmp(text,text:upper())end)
 check('lua-iconv:'..text,function()return vim.iconv(text,'utf-8','utf-8')end)
 check('lua-regex:'..text,function()return {vim.regex('a*'):match_str(text)}end)
end
for _,case in ipairs({
 {'stricmp-type',function()return vim.stricmp({},'a')end},
 {'regex-type',function()return vim.regex({})end},
 {'regex-invalid',function()return vim.regex('\\(')end},
 {'wait-negative',function()return vim.wait(-1)end},
 {'wait-uncallable',function()return vim.wait(0,3)end},
 {'wait-interval',function()return vim.wait(0,nil,-1)end},
 {'lua-variable-type',function()vim.g.reovim_error_probe=function()end end},
})do check('lua-error:'..case[1],case[2])end
check('lua-call',function()return vim.call('len',{1,2,3})end)
check('lua-eval',function()return vim.fn.luaeval('{_A[1], _A[2]+2}',{'한',3})end)
check('lua-wait-true',function()return {vim.wait(0,function()return true end,0)}end)
check('lua-wait-false',function()return {vim.wait(0,function()return false end,0)}end)
check('lua-wait-error',function()return {vim.wait(0,function()error('probe')end,0)}end)
check('lua-usercommand',function()
 local captured;vim.api.nvim_create_user_command('ReovimProbe',function(opts)captured=opts end,{nargs='*',bang=true,range=true})
 vim.cmd('silent 1ReovimProbe! a b');vim.api.nvim_del_user_command('ReovimProbe');return captured
end)
check('luado',function()vim.api.nvim_buf_set_lines(0,0,-1,false,{'one','한🙂',''});vim.cmd('1,3luado return linenr .. ":" .. line');return vim.api.nvim_buf_get_lines(0,0,-1,false)end)
check('buffer-edit',function()
 local b=vim.api.nvim_create_buf(true,false);vim.fn.setbufline(b,1,{'one','two'});vim.fn.appendbufline(b,1,{'x','y'});vim.fn.deletebufline(b,2,3);local out=vim.fn.getbufline(b,1,'$');vim.api.nvim_buf_delete(b,{force=true});return out
end)
check('locks',function()vim.cmd("let g:reovim_lock={'a':[1,2]} | lockvar 2 g:reovim_lock");local r=vim.fn.islocked('g:reovim_lock.a');vim.cmd('unlockvar 2 g:reovim_lock | unlet g:reovim_lock');return r end)
check('heredoc',function()vim.cmd('let g:reovim_hd =<< trim END\n  one\n  한🙂\nEND');local r=vim.g.reovim_hd;vim.g.reovim_hd=nil;return r end)
check('context',function()local before=vim.fn.ctxsize();vim.fn.ctxpush({types={'gvars'}});vim.g.reovim_ctx_probe=99;vim.fn.ctxpop();return {before,vim.fn.ctxsize(),vim.g.reovim_ctx_probe}end)
local directory=assert(os.getenv('REOVIM_FIXTURE'));vim.fn.mkdir(directory..'/nested','p')
for _,n in ipairs({0,1,1022,1023,1024,1025,2048})do
 for _,seed in ipairs({'a','\r','한🙂','\239\187\191','x\0y'})do
  local name=directory..'/data';local text=string.rep(seed,n)
  check('file:'..n..':'..seed,function()
   local fd=assert(io.open(name,'wb'));fd:write(text..'\nlast\r\n');fd:close()
   local data={vim.fn.readfile(name),vim.fn.readfile(name,'b'),vim.fn.readfile(name,'',1),vim.fn.readfile(name,'',-1),vim.fn.blob2list(vim.fn.readblob(name,0,9)),vim.fn.getfsize(name)}
   vim.fn.writefile({'one','two\0three'},name,'b');data[#data+1]=vim.fn.readfile(name,'b');return data
  end)
 end
end
for _,expr in ipairs({'fnamemodify("a/b.txt",":t:r")','fnamemodify(".a.b",":e:e")','fnamemodify("a/b/",":h")','fnamemodify("a.txt",":s?txt?md?:t")','fnamemodify("a/b.txt",":p:h:t")','resolve("./nested/../data")','rpcstop("invalid")','rpcstart(1)','termopen(1,2)'})do eval(expr)end
check('fs-list',function()return vim.fn.readdir(directory,function(name)return name=='data' end)end)
check('fs-glob',function()return vim.fn.glob(directory..'/*',false,true)end)
check('luafile',function()
 local path=directory..'/source.lua';local f=assert(io.open(path,'wb'));f:write('vim.g.reovim_source_probe = "한🙂"');f:close();vim.cmd.luafile(path);local r=vim.g.reovim_source_probe;vim.g.reovim_source_probe=nil;return r
end)
check('luafile-error',function()
 local path=directory..'/error.lua';local f=assert(io.open(path,'wb'));f:write('this is invalid lua');f:close();vim.cmd.luafile(path)
end)
check('lua-schedule',function()local x=0;vim.schedule(function()x=3 end);assert(vim.wait(500,function()return x==3 end));return x end)
local output=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));output:write(vim.json.encode(rows));output:close();vim.cmd('qa!')
