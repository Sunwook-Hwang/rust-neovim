-- Real editor coverage for parser boundaries, variable controllers and codecs.
local report = {}
local function record(ok, value)
  report[#report+1] = {ok, (tostring(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function check(expr) record(pcall(vim.fn.eval, 'string('..expr..')')) end
vim.cmd([=[
let g:continuation_name = 'value'
let g:continuation_value = 31
let g:continuation_dict = {'x': [1,2]}
function! s:Continuation(a, b = 7, ...)
 return [a:a,a:b,a:000]
endfunction
let g:Continuation = function('s:Continuation')
let g:continuation_cycle = [1]
call add(g:continuation_cycle, g:continuation_cycle)
]=])
for _, name in ipairs({'g:continuation_value','g:continuation_{g:continuation_name}',
 'g:continuation_dict.x[1]', 'g:continuation_valué', 'g:continuation_한',
 'g:continuation_value:bad', 'gg:continuation_value', 'g:', 'g::x',
 '<SID>Continuation(3)', '<sid>Continuation(3)', 'call(g:Continuation,[3,8,9])',
 'get(g:Continuation,"arity")', 'deepcopy(g:continuation_cycle)[1] is g:continuation_cycle',
 'deepcopy(g:continuation_cycle,1)[1][0]', 'exists("g:continuation_value")'}) do check(name) end
for _, escape in ipairs({'\\x','\\x0','\\x41','\\xFF','\\u','\\u20ac','\\U0001f642',
 '\\777','\\0','\\01','\\n','\\r','\\t','\\b','\\e','\\<C-A>','\\<S-Left>',
 '\\<not-a-key>','\\z','\\"'}) do
 check('"a'..escape..'b"')
 check('$"{1+2}'..escape..'"')
end
for _, text in ipairs({'', 'a\r\nb', 'á̈b', '한🙂x', 'Σİı', '\255\128abc'}) do
 local q = vim.fn.string(text)
 for _, fn in ipairs({'strcharpart','strpart'}) do
  for start=-2,8 do for length=-1,5 do check(fn..'('..q..','..start..','..length..')') end end
 end
 for index=-1,10 do
  for _, fn in ipairs({'charidx','byteidx','byteidxcomp','utf16idx','strgetchar'}) do check(fn..'('..q..','..index..')') end
 end
 for _, mask in ipairs({'', 'ab', 'á', '\128\255'}) do
  for direction=0,2 do check('trim('..q..','..vim.fn.string(mask)..','..direction..')') end
 end
 for _, from in ipairs({'ab','á','한🙂','aa',''}) do
  for _, to in ipairs({'xy','🙂한','x',''}) do check('tr('..q..','..vim.fn.string(from)..','..vim.fn.string(to)..')') end
 end
end
for _, option in ipairs({'isident','isprint','isfname','iskeyword'}) do
 for _, value in ipairs({'@,48-57,_,192-255','a-z,^q','^@,65-90', '1-255', '@,',
   '2147483648', '90-65', 'a-z,A-Z', '_,:,#'}) do
  record(pcall(function() vim.o[option] = value; return vim.fn.strtrans('aZ:# 한\t') end))
 end
end
for _, value in ipairs({'[function("len")]', '{"x":[function("len")]}',
 'g:continuation_cycle', '["\x01\x1f", "한🙂"]', '[0z00ff]',
 '{"x":str2float("nan")}', '{"x":str2float("inf")}'}) do
 check('json_encode('..value..')')
 check('msgpackparse(msgpackdump(['..value..']))')
end
for _, command in ipairs({
 'let $REOVIM_CONTINUATION = "한abc"', 'let $REOVIM_CONTINUATION .= "x"',
 'unlet $REOVIM_CONTINUATION', 'unlet! $REOVIM_CONTINUATION',
 'let @a = "one"', 'let @a .= "two"',
 'redir => g:continuation_redirect', 'silent echo "one"', 'redir END',
 'redir =>> g:continuation_redirect', 'silent echo "two"', 'redir END',
 'lockvar g:continuation_value', 'unlet g:continuation_value',
 'unlockvar g:continuation_value', 'unlet g:continuation_value',
 'unlet g:continuation_value', 'unlet! g:continuation_value'}) do
 local ok, value = pcall(vim.cmd, command)
 record(ok, ok and vim.fn.eval('string([exists("g:continuation_value"),get(g:,"continuation_redirect",""),@a])') or value)
end
vim.o.foldmethod='expr'; vim.o.foldexpr='1'; vim.o.foldtext='"fold:".v:foldstart'
vim.api.nvim_buf_set_lines(0,0,-1,false,{'a','b','c'}); vim.cmd('normal! zx')
check('foldlevel(1)'); check('foldtextresult(1)')
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close()
vim.cmd('qa!')
