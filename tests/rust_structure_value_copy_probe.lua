-- Actual Vimscript copy/deepcopy ownership, sharing, cycles and error records.
local report = {}
local function record(expression)
  local ok, value = pcall(vim.fn.eval, 'string(' .. expression .. ')')
  report[#report + 1] = {expression, ok, tostring(value)}
end
vim.cmd([=[
let g:copy_rows = []
for n in range(0, 256) + [512, 1024]
  let shared = [n, {'text': '한글🙂', 'bytes': 0z00.7f.80.ff}]
  let original = n ? repeat([shared], n) : []
  let shallow = copy(original)
  let deep = deepcopy(original)
  let independent = deepcopy(original, 1)
  call add(g:copy_rows, string([n, shallow == original, deep == original, independent == original, shallow isnot original, deep isnot original]))
  if n
    call assert_true(shallow[0] is shared)
    call assert_true(deep[0] isnot shared)
    call assert_true(independent[0] isnot shared)
    if n > 1
      call assert_true(deep[0] is deep[-1])
      call assert_true(independent[0] isnot independent[-1])
    endif
    let deep[0][1].text = 'changed'
    call assert_equal('한글🙂', shared[1].text)
    call add(g:copy_rows, string([shallow[0] is shared, deep[0] is shared, independent[0] is shared, deep[-1][1].text]))
  endif
  let original = {'': shared, 'a': shared, '한글🙂': n, 'nested': {'list': shared}}
  let shallow = copy(original)
  let deep = deepcopy(original)
  let independent = deepcopy(original, 1)
  call assert_true(shallow.a is shared)
  call assert_true(deep.a isnot shared)
  call assert_true(deep.a is deep[''])
  call assert_true(independent.a isnot independent[''])
  call add(g:copy_rows, string([sort(items(shallow)), sort(items(deep)), sort(items(independent)), deep.a is deep.nested.list]))
endfor
let g:copy_cycle = []
call add(g:copy_cycle, g:copy_cycle)
let g:copy_dict_cycle = {}
let g:copy_dict_cycle.self = g:copy_dict_cycle
let cloned = deepcopy(g:copy_cycle)
let dcloned = deepcopy(g:copy_dict_cycle)
call assert_true(cloned[0] is cloned)
call assert_true(dcloned.self is dcloned)
call add(g:copy_rows, string([cloned == g:copy_cycle, dcloned == g:copy_dict_cycle, copy(g:copy_cycle)[0] is g:copy_cycle, copy(g:copy_dict_cycle).self is g:copy_dict_cycle]))
let g:copy_locked = [1, {'nested': [2]}]
lockvar! g:copy_locked
let unlocked = deepcopy(g:copy_locked)
call add(unlocked, 3)
call add(g:copy_rows, string([unlocked, islocked('g:copy_locked'), islocked('unlocked')]))
unlockvar! g:copy_locked
]=])
for _, value in ipairs({'[]','{}','v:null','v:true','v:false','0','-9223372036854775807 - 1','9223372036854775807','1.25','"한글🙂"','0z00.7f.80.ff','function("tr")','v:null_list','v:null_dict','g:copy_cycle','g:copy_dict_cycle','g:copy_locked'}) do
  for _, operation in ipairs({'copy(%s)','deepcopy(%s)','deepcopy(%s, 0)','deepcopy(%s, 1)'}) do record(operation:format(value)) end
end
for _, expression in ipairs({'deepcopy([], 2)','deepcopy({}, "bad")','deepcopy([] ,[])','copy()','deepcopy()'}) do record(expression) end
report[#report + 1] = vim.g.copy_rows
assert(#vim.v.errors == 0, table.concat(vim.v.errors, '\n'))
vim.fn.writefile({vim.json.encode(report)}, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
