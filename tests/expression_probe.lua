-- Compare expression kernels through the real editor, including diagnostics.
local report = {}
local function check(expr)
  local ok, value = pcall(vim.fn.eval, 'string(' .. expr .. ')')
  report[#report+1] = {ok, (tostring(value):gsub(".", function(c) return ("%02x"):format(c:byte()) end))}
end
local values = {'0', '-1', '1', '9223372036854775807', '1.25', '-1.25', 'v:true', 'v:false', 'v:null', '[]', '{}', '0z', '""', '"한글🙂"', '[0,1,2,1]', '{"b":2,"a":1}', '0z00.01.ff', 'v:null_list', 'v:null_dict', 'v:null_blob', 'v:null_string'}
for _, v in ipairs(values) do
  for _, op in ipairs({'abs(%s)', 'float2nr(%s)', 'isinf(%s)', 'isnan(%s)', 'atan2(%s, 2)', 'fmod(%s, 2)', 'pow(%s, 2)', 'invert(%s)', 'and(%s, 7)', 'or(%s, 7)', 'xor(%s, 7)', 'empty(%s)', 'len(%s)', 'type(%s)', 'repeat(%s, 2)', 'flattennew(%s)', 'join(%s, ",")', 'list2str(%s)', 'sort(items(%s))', 'min(%s)', 'max(%s)', 'count(%s, 1)', 'index(%s, 1)', 'has_key(%s, "a")'}) do
    check(op:format(v))
  end
end
for start = -5, 5 do
 for stop = -5, 5 do
  for step = -3, 3 do check(('range(%d,%d,%d)'):format(start,stop,step)) end
 end
end
for _, str in ipairs({'"a한글🙂a"', '"á🇰🇷🙂"', '"العربية"', '"İiIı"', '""', '"AaAaA"'}) do
 for n = -9, 9 do
  check(('charidx(%s,%d)'):format(str,n))
  check(('byteidx(%s,%d)'):format(str,n))
  check(('strgetchar(%s,%d)'):format(str,n))
  for m = -9, 9 do check(('(%s)[%d:%d]'):format(str,n,m)) end
 end
 for _, needle in ipairs({'"a"','"A"','"i"','"İ"','"한"','""'}) do
  for flag = 0, 1 do check(('count(%s,%s,%d)'):format(str,needle,flag)) end
 end
 check(('reverse(%s)'):format(str))
 check(('str2list(%s)'):format(str))
end
for n = 0, 25 do
 local list = n == 0 and '[]' or ('range(%d)'):format(n)
 local blob = 'list2blob('..list..')'
 for _, v in ipairs({list,blob}) do
  for _, op in ipairs({'map(%s,"v:val+1")', 'mapnew(%s,"v:key+v:val")', 'filter(%s,"v:key%%2")', 'foreach(%s,"v:val")', 'reduce(%s,"{a,b -> a+b}",0)', 'reduce(%s,"{a,b -> a+b}")', 'indexof(%s,"v:val==5")', 'repeat(%s,3)'}) do check(op:format(v)) end
  for i = -n-2, n+2 do
   check(('index(%s,5,%d)'):format(v,i))
   check(('indexof(%s,"v:val==5",{"startidx":%d})'):format(v,i))
  end
 end
end
for _, v in ipairs({'[]','[1,2,3]','{}','{"a":1,"b":2}','0z00.01.ff','"a한🙂"'}) do
 for _, expr in ipairs({'"v:val"','"missing_variable"','"v:true"','"[]"','"v:key"','"{k,v -> v}"'}) do
  for _, op in ipairs({'map(%s,%s)','mapnew(%s,%s)','filter(%s,%s)','foreach(%s,%s)','indexof(%s,%s)'}) do check(op:format(v,expr)) end
 end
end
for _, seed in ipairs({'0','1','-1','4294967295','4294967296','"bad"','[]','v:null'}) do
 check(('srand(%s)'):format(seed))
end
vim.cmd([=[
let g:expression_events = []
function! ExpressionWatch(dict, key, change)
 call add(g:expression_events, [a:key, copy(a:change)])
 if a:key == 'a'
  let a:dict.b = 99
  call dictwatcherdel(a:dict, '*', function('ExpressionWatch'))
 endif
endfunction
let d = {'a': 1}
call dictwatcheradd(d, '*', function('ExpressionWatch'))
let d.a = 2
let d.a = 3
let g:expression_watch_result = string([d, g:expression_events])
let g:expression_nested = map([1,2,3], {k,v -> v + reduce([10,20], {a,b -> a+b}, 0)})
let g:expression_key_restore = map([4,5], {k,v -> [k,v,mapnew([7,8], {x,y -> [x,y]}),k,v]})
]=])
report[#report+1] = vim.g.expression_watch_result
report[#report+1] = vim.fn.string(vim.g.expression_nested)
report[#report+1] = vim.fn.string(vim.g.expression_key_restore)
local f = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
f:write(vim.json.encode(report)); f:close()
vim.cmd('qa!')
