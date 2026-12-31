-- Direct function contracts. No editor UI, user config or E2E workload.
local rows = {}
local function canon(v)
  local t=type(v)
  if t=='string' then local b={};for i=1,#v do b[i]=('%02x'):format(v:byte(i))end;return {'string',table.concat(b)}end
  if t=='table' then local keys={};for k in pairs(v)do keys[#keys+1]=k end;table.sort(keys,function(a,b)return type(a)..tostring(a)<type(b)..tostring(b)end);local out={};for _,k in ipairs(keys)do out[#out+1]={canon(k),canon(v[k])}end;return {'table',out}end
  if t=='number' and (v~=v or math.abs(v)==math.huge)then return {'number',tostring(v)}end
  if t=='userdata' then return {'userdata'}end
  return {t,v}
end
local function check(name,fn)
 local ok,v=pcall(fn)
 if not ok then v=tostring(v):gsub('0x%x+','ADDRESS') end
 rows[#rows+1]={name,ok,canon(v)}
end
assert(type(vim.base64.encode)=='function' and type(vim.base64.decode)=='function')
for _,s in ipairs({'','a','ab','abc','a\0b','한🙂',string.rep('x',1025)})do
 check('base64-roundtrip:'..#s,function()local e=vim.base64.encode(s);return {e,vim.base64.decode(e)}end)
end
for _,s in ipairs({'A','AA','AAA','AA==','AAA=','====','A===','AB==','A\0AA','AA AA','!!!!','YWJj'})do check('base64-decode:'..s,function()return vim.base64.decode(s)end)end
check('base64-arity',function()return vim.base64.encode()end)
check('base64-type',function()return vim.base64.decode({})end)
for _,opts in ipairs({{}, {result_type='indices'}, {result_type='indices',algorithm='minimal'}, {result_type='indices',algorithm='patience'}, {result_type='indices',algorithm='histogram'}, {ctxlen=2,interhunkctxlen=2}, {ignore_whitespace=true}, {ignore_whitespace_change=true}, {ignore_whitespace_change_at_eol=true}, {ignore_cr_at_eol=true}, {ignore_blank_lines=true}, {indent_heuristic=true}, {result_type='indices',linematch=true}, {result_type='indices',linematch=40}, {algorithm='invalid'}, {result_type='invalid'}, {ctxlen='bad'}, {unknown=true}})do
 check('diff:'..vim.inspect(opts),function()return vim.diff('a\nb\n\nc\n','a\nbb\nc\nd\n',opts)end)
end
check('diff-callback',function()local hunks={};vim.diff('a\nb\n','a\nc\n',{on_hunk=function(...)hunks[#hunks+1]={...};return 0 end});return hunks end)
check('diff-callback-error',function()return vim.diff('a\nb\n','a\nc\n',{on_hunk=function()error('controlled hunk error')end})end)
check('diff-type',function()return vim.diff({},'a')end)
check('spell',function()return vim.spell.check('hello zzzzzzzzz world')end)
check('spell-type',function()return vim.spell.check({})end)
vim.api.nvim_buf_set_lines(0,0,-1,false,{'abc\tde','한🙂x','foo (bar (baz))','last'})
local number=vim.fn.bufnr('%')
for _,kind in ipairs({'v','V','\22','\22'..'4'})do for _,exclusive in ipairs({false,true})do
 local opts={type=kind,exclusive=exclusive}
 check('region:'..kind..':'..tostring(exclusive),function()return vim.fn.getregion({number,1,2,0},{number,3,4,0},opts)end)
 check('regionpos:'..kind..':'..tostring(exclusive),function()return vim.fn.getregionpos({number,1,2,0},{number,3,4,0},opts)end)
end end
for _,col in ipairs({0,1,2,7,8,2147483647})do
 check('region-boundary:'..col,function()return vim.fn.getregion({number,1,col,0},{number,2,2,1},{exclusive=true})end)
 check('regionpos-eol:'..col,function()return vim.fn.getregionpos({number,1,2,0},{number,1,col,0},{type='\22'..'4',eol=true})end)
end
check('region-type',function()return vim.fn.getregion({},'bad',{})end)
check('region-options',function()return vim.fn.getregion({number,1,1,0},{number,1,2,0},'bad')end)
for _,pos in ipairs({{1,1},{1,4},{1,100},{2,2},{2,3},{3,1}})do for _,list in ipairs({0,1})do check('virtcol:'..vim.inspect(pos)..':'..list,function()return vim.fn.virtcol(pos,list)end)end end
check('virtcol-window',function()return vim.fn.virtcol({1,4},1,vim.fn.win_getid())end)
check('virtcol-invalid-window',function()return vim.fn.virtcol({1,4},1,-999)end)
for _,name in ipairs({'Normal','String','missinggroup'})do check('highlight:'..name,function()return {vim.fn.hlID(name),vim.fn.hlexists(name)}end)end
for _,flags in ipairs({'n','bn','cn','en','zn','nw','nW','invalid'})do
 vim.fn.cursor(1,1);check('search:'..flags,function()return {vim.fn.search([[a\|bar]],flags),vim.fn.getpos('.')}end)
 vim.fn.cursor(1,1);check('searchpos:'..flags,function()return {vim.fn.searchpos([[a\|bar]],flags),vim.fn.getpos('.')}end)
end
for _,flags in ipairs({'n','bn','nr','nm','ns','invalid'})do vim.fn.cursor(3,5);check('searchpair:'..flags,function()return {vim.fn.searchpair('(','',')',flags),vim.fn.getpos('.')}end)end
check('search-skip',function()vim.fn.cursor(1,1);return vim.fn.search('a','n',0,0,function()return false end)end)
check('wait-true',function()return vim.fn.wait(0,function()return true end,1)end)
check('wait-false',function()return vim.fn.wait(0,function()return false end,1)end)
check('wait-error',function()return vim.fn.wait(0,function()error('controlled wait error')end,1)end)
check('wait-invalid',function()return vim.fn.wait('bad',function()return true end)end)
check('api-call',function()return vim.fn.api_info().version.major end)
check('job-invalid-options',function()return vim.fn.jobstart({'/usr/bin/true'},'bad')end)
check('job-invalid-term',function()return vim.fn.jobstart({'/usr/bin/true'},{term=1})end)
check('job-conflict',function()return vim.fn.jobstart({'/usr/bin/true'},{pty=true,rpc=true})end)
check('job-invalid-cwd',function()return vim.fn.jobstart({'/usr/bin/true'},{cwd='/nonexistent/reovim-contract'})end)
check('job-invalid-env',function()return vim.fn.jobstart({'/usr/bin/true'},{env=7})end)
check('job-environment',function()local output={};local id=vim.fn.jobstart({'/usr/bin/env'},{clear_env=true,env={REOVIM_CONTRACT='value'},stdout_buffered=true,on_stdout=function(_,lines)output=lines end});local status=vim.fn.jobwait({id},2000);table.sort(output);return {status,output}end)
check('jobwait-invalid',function()return vim.fn.jobwait({-1,-99},0)end)
check('testing-equal',function()local n=#vim.v.errors;local a=vim.fn.assert_equal({1,2},{1,2});local b=vim.fn.assert_equal({a=1},{a=2});local out={a,b,#vim.v.errors-n};vim.v.errors={};return out end)
check('testing-range',function()return {vim.fn.assert_inrange(1,3,2),vim.fn.assert_true(1),vim.fn.assert_false(0),vim.fn.assert_match('a.*','abc'),vim.fn.assert_notmatch('z','abc')}end)
check('debug-breakpoints',function()vim.cmd('breakadd func 3 ReovimContract');local listed=vim.fn.execute('breaklist');vim.cmd('breakdel func 3 ReovimContract');return listed end)
check('parser-ast',function()local out={};for _,expr in ipairs({'1+2*3','"abc"','\'a\'\'b\'','[1,2]','a?b:c','{x: 3}','1.25e-3'})do out[#out+1]=vim.api.nvim_parse_expression(expr,'',true)end;return out end)
check('profile-function',function()
 local path=vim.fn.getcwd()..'/build/evaluator-final-profile.txt'
 vim.cmd('function! ReovimProfileContract(x)\n return a:x + 1\nendfunction')
 vim.cmd('profile start '..vim.fn.fnameescape(path));vim.cmd('profile func ReovimProfileContract')
 local first=vim.fn.ReovimProfileContract(4);vim.cmd('profile pause');local second=vim.fn.ReovimProfileContract(7)
 vim.cmd('profile continue');local third=vim.fn.ReovimProfileContract(9);vim.cmd('profile dump');vim.cmd('profile stop')
 local lines=vim.fn.readfile(path);local listed=false;for _,line in ipairs(lines)do if line:match('FUNCTION  ReovimProfileContract')then listed=true end end
 vim.cmd('delfunction ReovimProfileContract');return {first,second,third,listed}
end)
check('testing-fails',function()local a=vim.fn.assert_fails('echo reovim_missing_contract','E121');local b=vim.fn.assert_equalfile('/nonexistent/contract-a','/nonexistent/contract-b');local errors=#vim.v.errors;vim.v.errors={};return {a,b,errors}end)
check('secure-trust-options',function()local old=vim.secure.trust;vim.secure.trust=function(opts)return true,opts.action end;local output=vim.fn.execute('trust ++deny /nonexistent/contract');vim.secure.trust=old;return output end)
-- Tree-sitter production API exercises node/tree/parser/query ownership and callbacks.
vim.opt.runtimepath:append('/opt/homebrew')
assert(vim.treesitter.language.add('lua',{path='/opt/homebrew/lib/nvim/parser/lua.so'}))
check('ts-language',function()return {vim._ts_has_language('lua'),vim._ts_get_language_version()}end)
local parser=vim.treesitter.get_string_parser('local x = 1\nreturn x\n','lua')
local tree=parser:parse()[1];local root=tree:root()
check('ts-root',function()return {root:type(),root:symbol(),root:named(),root:missing(),root:extra(),root:has_changes(),root:has_error(),root:child_count(),root:named_child_count(),{root:range(true)},{root:start()},{root:end_()},root:sexpr()}end)
for i=0,root:child_count() do check('ts-child:'..i,function()local node=root:child(i);if not node then return false end;return {node:type(),node:parent():type(),node:next_sibling() and node:next_sibling():type(),node:prev_sibling() and node:prev_sibling():type(),node:child(0) and node:child(0):type()}end)end
check('ts-descendants',function()return {root:descendant_for_range(0,0,0,5):type(),root:named_descendant_for_range(0,0,0,5):type()}end)
check('ts-copy',function()local copy=tree:copy();return {copy:root():sexpr(),copy:included_ranges(true)}end)
check('ts-query',function()local q=vim.treesitter.query.parse('lua','(identifier) @name');local out={};for id,node in q:iter_captures(root,'local x = 1\nreturn x\n',0,-1)do out[#out+1]={id,node:type(),{node:range()}}end;return {q.captures,out}end)
check('ts-query-error',function()return vim.treesitter.query.parse('lua','(identifier) @name (invalid_node) @bad')end)
check('ts-logger',function()local seen=false;parser._parser:_set_logger(true,true,function()seen=true end);parser:invalidate();parser:parse();local logger=parser._parser:_logger();parser._parser:_set_logger(false,false,function()end);return {seen,type(logger)} end)
check('ts-range',function()parser._parser:set_included_ranges({{0,0,0,0,11,11}});return parser._parser:included_ranges()end)
check('ts-buffer-input',function()
 local buf=vim.api.nvim_create_buf(false,true);vim.api.nvim_buf_set_lines(buf,0,-1,false,{string.rep(' ',257)..'local x=1',string.rep(' ',4096)..'return x'})
 local p=vim.treesitter.get_parser(buf,'lua');local t=p:parse()[1];local result={t:root():type(),{t:root():range(true)},t:root():has_error()};vim.api.nvim_buf_delete(buf,{force=true});return result
end)
check('ts-missing-language',function()return vim.treesitter.language.add('reovim_missing',{path='/nonexistent/reovim-parser.so'})end)
collectgarbage('collect')
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
