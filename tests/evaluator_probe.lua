-- Differential coverage through the editor: parser flags, ownership, scopes and codecs.
local report = {}
local function record(ok, value)
  report[#report+1] = {ok, (tostring(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function check(expr)
  record(pcall(vim.fn.eval, 'string(' .. expr .. ')'))
end
local values = {'0','1','-1','9223372036854775807','-9223372036854775807-1','1.5','-0.0','str2float("nan")','str2float("inf")','""','"123"','"한🙂"','v:true','v:false','v:null','[]','[1,2]','{}','{"a":2}','0z','0z01.ff','v:null_list','v:null_dict','function("len")','function("len",[])'}
for _, a in ipairs(values) do
 for _, b in ipairs(values) do
  for _, op in ipairs({'+','-','*','/','%','==','!=','>#','<=#','is','isnot','=~#','!~?','&&','||','??','..'}) do
   check('('..a..') '..op..' ('..b..')')
  end
  check('('..a..') ? ('..b..') : 7')
 end
 for _, op in ipairs({'!', '-', '+', '!!', '-+-'}) do check(op..'('..a..')') end
 for _, fn in ipairs({'char2nr(%s)','str2float(%s)','eval(%s)','get(%s,0,"fallback")','get(%s,"arity")','json_decode(%s)','msgpackparse(%s)','call(%s,[1])','function(%s)','exists(%s)','escape(%s,"a🙂")'}) do
  check(fn:format(a))
 end
end
for _, expr in ipairs({'[1,2,]','{"a":2,}','#{a:1,b:[2]}','{"a":1,"a":2}','[1 2]','[1,','{"a" 2}','{"a":}','1 ? 2','0 ? missing : 3','1 || missing','0 && missing','0 ?? 9','1 ?? missing','!![]',"'it''s 한글'",'$"a{1+2}b"',"$'{{a}}{7}'",'1 || eval("broken(")','0 ? eval("broken(") : 3','[1,2]->len()','"한🙂"->char2nr()','{a,b -> a+b}(2,3)','[1][0] + {"x":4}.x','[1][0][0]','v:null[0]','function("len")[0]','1.5[0]','0 ? [1,] : 3','$REOVIM_EVAL_EMPTY','$REOVIM_EVAL_MISSING','v:true ? 5 : missing'}) do check(expr) end
for n = 0, 1000 do
 for _, suffix in ipairs({'', "'", "'2", '.1', 'e2', '+1', "..'x'", 'x'}) do check(tostring(n)..suffix) end
end
for _, expr in ipairs({"0x10", "0b11", "017", "09", "1'000", "0'1", "999999999999999999999999999", "1.2.3"}) do check(expr) end
for _, shaped in ipairs({false,true}) do
 vim.o.arabicshape = shaped
 for _, bidi in ipairs({false,true}) do
  vim.o.termbidi = bidi
  for _, text in ipairs({'abc', 'a\r\nb', '\r\n', 'áb', 'a🇰🇷b', 'العربية'}) do
   local literal = vim.fn.string(text)
   check('str2list('..literal..')')
   check('map('..literal..',"v:val")')
   check('matchstrpos('..literal..',"",0,2)')
  end
 end
end
vim.o.arabicshape=true
vim.o.termbidi=false
vim.env.REOVIM_EVAL_EMPTY = ''
for _, name in ipairs({'v:version','version','v:','g:','b:','w:','t:','l:','a:','s:','g:x:y','b:x:y','#bad',':bad','g:missing','v:missing','b:changedtick'}) do
 check('exists('..vim.fn.string(name)..')')
 check(name == "v:" and "sort(keys(v:))" or name)
end
for _, s in ipairs({'','1','-1','1.5','nan','-inf','1e20','1.2e-3',' 3','bad'}) do check('str2float('..vim.fn.string(s)..')') end
for _, s in ipairs({'a한🙂a','abc','','a\nb','á🇰🇷','aaa'}) do
 for _, pat in ipairs({'a','\\v(a)','.', '^', '$', '\\zs','[','\\(a\\)\\?','한'}) do
  for start = -2, 5 do
   for _, fn in ipairs({'match','matchend','matchstr','matchlist','matchstrpos'}) do
    check(fn..'('..vim.fn.string(s)..','..vim.fn.string(pat)..','..start..')')
    check(fn..'('..vim.fn.string(s)..','..vim.fn.string(pat)..','..start..',2)')
   end
  end
  check('split('..vim.fn.string(s)..','..vim.fn.string(pat)..')')
  check('split('..vim.fn.string(s)..','..vim.fn.string(pat)..',1)')
  check('substitute('..vim.fn.string(s)..','..vim.fn.string(pat)..',"X","g")')
  check('matchstrlist(['..vim.fn.string(s)..',"aa"],'..vim.fn.string(pat)..',{"submatches":v:true})')
 end
end
for _, s in ipairs({'[1,2,3]','[{},[1],"한🙂",v:true,v:null]','[]','v:null_list','[function("len")]'}) do
 check('msgpackparse(msgpackdump('..s..'))')
 check('msgpackparse(msgpackdump('..s..',"B"))')
end
for _, blob in ipairs({'0z','0zc1','0z92.01','0zc4.05.01','0z91.91.01','0zdf.ff.ff.ff.ff','0zd9.ff'}) do check('msgpackparse('..blob..')') end
for _, list in ipairs({'[]','[1]','[""]','["x",3]','[repeat(nr2char(145),40)]'}) do check('msgpackparse('..list..')') end
for _, seed in ipairs({'[1,2,3,4]','[0,0,0,0]','[-1,4294967296,123,42]','[1,2,"x",4]','[]','1','v:null_list'}) do
 check('rand('..seed..')')
end
vim.cmd([=[
let g:evaluator_state = []
let g:evaluator_dict = {'a': [1,2,3]}
let g:evaluator_dynamic = 'dict'
let g:evaluator_name = 'g:evaluator_{g:evaluator_dynamic}.a'
call add(g:evaluator_state, eval(g:evaluator_name))
let [g:evaluator_first; g:evaluator_rest] = [1,2,3]
call add(g:evaluator_state, [g:evaluator_first, g:evaluator_rest])
lockvar 2 g:evaluator_dict.a
try
 let g:evaluator_dict.a[0] = 4
catch
 call add(g:evaluator_state, v:exception)
endtry
unlockvar 2 g:evaluator_dict.a
unlet g:evaluator_dict.a[0:1]
call add(g:evaluator_state, copy(g:evaluator_dict))
function! EvaluatorBound(x, y, ...) dict
 return [a:x,a:y,a:000,self.a]
endfunction
let g:Evaluator_partial = function('EvaluatorBound', [7], {'a':8})
call add(g:evaluator_state, call(g:Evaluator_partial,[9,10]))
call add(g:evaluator_state, get(g:Evaluator_partial, 'args'))
call add(g:evaluator_state, get(g:Evaluator_partial, 'dict'))
call add(g:evaluator_state, get(g:Evaluator_partial, 'arity'))
let g:Evaluator_partial_copy = deepcopy(g:Evaluator_partial)
call add(g:evaluator_state, [g:Evaluator_partial == g:Evaluator_partial_copy, g:Evaluator_partial is g:Evaluator_partial_copy])
let b:evaluator_scope = {'a':1}
let w:evaluator_scope = [2]
let t:evaluator_scope = 3
call add(g:evaluator_state, [getbufvar(bufnr(), 'evaluator_scope'), getwinvar(0, 'evaluator_scope'), gettabvar(tabpagenr(),'evaluator_scope')])
call setbufvar(bufnr(), '&tabstop', '0004')
call setwinvar(0, '&number', v:true)
call add(g:evaluator_state, [getbufvar(bufnr(), '&tabstop'), getwinvar(0, '&number')])
for x in ['', '0x', v:null, [], 'garbage']
 try
  call setbufvar(bufnr(), '&tabstop', x)
 catch
  call add(g:evaluator_state, v:exception)
 endtry
endfor
call setbufvar(bufnr(), 'evaluator_scope', 11)
call setwinvar(0, 'evaluator_scope', 12)
call settabvar(tabpagenr(), 'evaluator_scope', 13)
call add(g:evaluator_state, [getbufvar(bufnr(),'evaluator_scope'),getwinvar(0,'evaluator_scope'),gettabvar(tabpagenr(),'evaluator_scope')])
call add(g:evaluator_state, [getbufvar(-1,'missing','D'),getwinvar(-1,'missing','D'),gettabvar(-1,'missing','D')])
call setline(1, ['a한🙂a','aaa','bbb'])
call add(g:evaluator_state, matchbufline(bufnr(), 'a', 1, '$', {'submatches':v:true}))
call add(g:evaluator_state, getpos('.'))
call setpos('.', [0,1,4,0])
call add(g:evaluator_state, getpos('.'))
tabnew
call settabvar(1,'evaluator_other',21)
call add(g:evaluator_state,[gettabvar(1,'evaluator_other'),tabpagenr()])
tabclose
]=])
record(true, vim.fn.eval("string(g:evaluator_state)"))
-- Exercise incremental unpacking across the fixed arena boundary and parser depth limit.
for _, n in ipairs({0,1,4095,4096,4097,12000}) do
 vim.g.evaluator_codec = {('a\0한'):rep(n)}
 check('msgpackparse(msgpackdump(g:evaluator_codec))')
 check('msgpackparse(msgpackdump(g:evaluator_codec,"B"))')
end
for _, n in ipairs({1,31,32,33,40}) do
 vim.g.evaluator_nested = vim.fn['repeat']('[',n)..'0'..vim.fn['repeat'](']',n)
 check('msgpackparse(msgpackdump([eval(g:evaluator_nested)]))')
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close()
vim.cmd('qa!')
