-- Function-level call, scope and builtin contracts through production dispatch.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report+1] = {label, ok, tostring(value)}
end
local function expr(source)
  record(source, function() return vim.fn.eval('string(' .. source .. ')') end)
end
vim.cmd([[
function! RviBatchSum(a, ...) abort
  let sum = a:a
  for item in a:000
    let sum += item
  endfor
  return sum
endfunction
function! RviBatchRecur(n) abort
  if a:n <= 0
    return 1
  endif
  return a:n * RviBatchRecur(a:n - 1)
endfunction
function! RviBatchDefault(a, b = 7) abort
  return a:a + a:b
endfunction
function! RviBatchClosure(base) abort
  return {item -> a:base + item}
endfunction
function! RviBatchDeferred() abort
  defer add(g:rvi_deferred, 1)
  defer add(g:rvi_deferred, 2)
  return 9
endfunction
let g:rvi_deferred = []
]])
for n = 0, 20 do
  expr(('RviBatchSum(%d,1,2,3)'):format(n))
  expr(('RviBatchDefault(%d)'):format(n))
  expr(('RviBatchDefault(%d,4)'):format(n))
  expr(('RviBatchClosure(%d)(5)'):format(n))
end
for n = 0, 12 do expr(('RviBatchRecur(%d)'):format(n)) end
for _, source in ipairs({
  'RviBatchSum()', 'RviBatchDefault()', 'RviBatchDefault(1,2,3)',
  'call("RviBatchSum",[1,2,3])', 'call(function("RviBatchSum",[4]),[5])',
  'RviBatchDeferred()', 'g:rvi_deferred',
  'has("nvim")', 'has("nvim-0.12")', 'has("patch-9.1.001")',
  'has("unknown_feature")', 'has("pythonx")', 'has("syntax_items")',
  'sha256("한🙂")', 'shellescape("a b")', 'keytrans("abc")',
  'getreginfo("a")', 'getregtype("a")', 'reg_recording()',
  'getpos(".")', 'getcurpos()', 'getcharpos(".")',
  'getcursorcharpos()', 'line("$")', 'line2byte(1)', 'byte2line(1)',
  'nextnonblank(1)', 'prevnonblank(1)', 'tabpagebuflist()',
  'synID(1,1,1)', 'synIDattr(0,"name")', 'synIDtrans(0)',
  'synconcealed(1,1)', 'synstack(1,1)', 'spellbadword("hello")',
  'spellsuggest("hello",3)', 'soundfold("hello")',
  'screenchar(0,0)', 'screenchars(0,0)', 'screenstring(0,0)',
  'screenattr(0,0)', 'screencol()', 'screenrow()',
  'prompt_getinput(bufnr())', 'prompt_getprompt(bufnr())',
  'ctxsize()', 'ctxget(-1)', 'ctxget("bad")',
  'jobpid(-1)', 'jobresize(-1,80,24)', 'jobstop(-1)',
  'chanclose(-1)', 'chansend(-1,"text")',
  'strftime("%Y",0)', 'strptime("%Y","1970")',
  'reltimefloat([0,1])', 'reltimestr([0,1])',
  'execute("echo 1 + 2")', 'execute(["echo 1","echo 2"])',
}) do expr(source) end
record('context roundtrip', function()
  local before = vim.fn.ctxsize()
  vim.fn.ctxpush({'regs','jumps'})
  local context = vim.fn.ctxget()
  vim.fn.ctxset(context)
  vim.fn.ctxpop()
  return before == vim.fn.ctxsize()
end)
record('timer pause/stop ownership', function()
  local id = vim.fn.timer_start(60000, function() end, {['repeat']=3})
  vim.fn.timer_pause(id,1)
  local paused = vim.fn.timer_info(id)[1]
  vim.fn.timer_pause(id,0)
  local resumed = vim.fn.timer_info(id)[1]
  local found = false
  for _, item in ipairs(vim.fn.timer_info()) do
    if item.id == id then found = true end
  end
  vim.fn.timer_stop(id)
  return vim.json.encode({paused.paused,resumed.paused,paused['repeat'],found})
end)
record('timer self-stop reentry', function()
  local calls=0
  local id=vim.fn.timer_start(0,function(timer)
    calls=calls+1
    vim.fn.timer_stop(timer)
    vim.fn.garbagecollect(1)
  end,{['repeat']=-1})
  assert(vim.wait(1000,function() return calls>0 end,1))
  return calls
end)
record('closure GC roots', function()
  local closure=vim.fn.RviBatchClosure(41)
  local cycle={};cycle[1]=cycle
  vim.fn.garbagecollect(1)
  return closure(1)
end)
for _, source in ipairs({'timer_info()', 'timer_info(-1)', 'timer_info("bad")',
  'timer_start(1,42)', 'timer_start(1,"MissingTimer",[])',
  'timer_pause("bad",1)', 'timer_stop("bad")', 'islocked("g:rvi_deferred")',
  'islocked("g:rvi_missing")', 'getreginfo("=")', 'getregtype("=")',
  'ctxpush("bad")', 'ctxset([])', 'ctxset({},"bad")', 'ctxget(99999)'}) do expr(source) end
vim.cmd([[
function! RviBatchDict(delta) dict abort
  let self.value += a:delta
  return self.value
endfunction
function! RviBatchArgs(...) abort
  return [a:000, {-> a:000}]
endfunction
function! RviBatchTry(n) abort
  try
    if a:n
      throw 'batch-exception'
    endif
    return 4
  catch /batch-exception/
    return 5
  finally
    let g:rvi_finally += 1
  endtry
endfunction
let g:rvi_finally = 0
let g:rvi_object = {'value': 0, 'apply': function('RviBatchDict')}
let g:rvi_savedargs = RviBatchArgs(1,2,3)
]])
expr('g:rvi_object.apply(3)')
expr('g:rvi_object.apply(4)')
expr('call(g:rvi_object.apply,[5],g:rvi_object)')
expr('RviBatchTry(0)')
expr('RviBatchTry(1)')
expr('g:rvi_finally')
vim.fn.garbagecollect(1)
expr('g:rvi_savedargs[0]')
expr('g:rvi_savedargs[1]()')
record('deletion and retained partial', function()
  vim.cmd('let g:rvi_retained = function("RviBatchDefault")')
  vim.cmd('delfunction RviBatchDefault')
  return vim.fn.eval('g:rvi_retained(2)')
end)
record('iterated destructuring', function()
  vim.cmd('let g:rvi_pairs = [] | for [a,b; tail] in [[1,2,3],[4,5,6,7]] | call add(g:rvi_pairs,[a,b,tail]) | endfor')
  return vim.fn.eval('string(g:rvi_pairs)')
end)
record('blob/string iteration', function()
  vim.cmd('let g:rvi_iter = [] | for b in 0z01.02.ff | call add(g:rvi_iter,b) | endfor')
  vim.cmd('for c in "a한🙂" | call add(g:rvi_iter,c) | endfor')
  return vim.fn.eval('string(g:rvi_iter)')
end)
record('provider reentrant call and scope', function()
  vim.fn.mkdir('autoload/provider','p')
  vim.fn.writefile({
    'function! provider#ruby#Call(method,args) abort',
    '  let nested = RviBatchSum(1,2,3)',
    '  return a:method . ":" . a:args[0] . ":" . nested',
    'endfunction',
  },'autoload/provider/ruby.vim')
  vim.cmd('source autoload/provider/ruby.vim')
  vim.g.loaded_ruby_provider=2
  return vim.fn.rubyeval('request')
end)
for _, source in ipairs({
  'rubyeval(42)', 'has("ruby")',
  'execute("echo execute(\"echo 7\")")',
  'execute("echoerr \"nested error\"", "silent!")',
  'execute([])', 'execute(v:null_list)', 'execute("",0)',
  'system(["/usr/bin/printf","a\\nb"])',
  'systemlist(["/usr/bin/printf","a\\nb\\n"])',
  'system(["/usr/bin/printf","%s","a한🙂"])',
  'system([],"input")', 'system({})', 'systemlist(42)',
  'setreg("a",["one","two"],"V")', 'getreg("a",1,1)',
  'setreg("a","x","a")', 'getreg("a")', 'getreginfo("a")',
}) do expr(source) end
-- C's nullable-string strcmp path is undefined. Verify the guarded Rust path
-- separately; do not count it as a C-equivalence case.
if os.getenv('REOVIM_FUNCTION_BACKEND') == 'rust' then
  local before=vim.fn.ctxsize()
  vim.fn.eval('ctxpush([v:_null_string])')
  assert(vim.fn.ctxsize()==before+1)
  vim.fn.ctxpop()
end
local file = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
file:write(vim.json.encode(report)); file:close()
vim.cmd('qa!')
