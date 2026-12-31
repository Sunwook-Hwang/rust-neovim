-- Compare actual Vimscript results, errors, aliases and garbage collection.
local report = {}
local function evaluate(expression)
  local ok, value = pcall(vim.fn.eval, 'string(' .. expression .. ')')
  report[#report + 1] = {ok, tostring(value)}
end
local values = {'[]', '{}', '0z', 'v:null', 'v:true', 'v:false', '0', '-9223372036854775807 - 1',
  '9223372036854775807', '1.25', '"한글🙂"', '[1, "two", v:null, v:true, 1.5]',
  '{"": 0, "한글": [1,2], "a": {"b": 3}}', '0z00.01.7f.80.ff'}
for _, value in ipairs(values) do
  for _, operation in ipairs({'copy(%s)', 'deepcopy(%s)', 'empty(%s)', 'len(%s)',
    'string(%s)', 'type(%s)', 'float2nr(%s)', 'str2nr(%s)', 'get(%s, 0)',
    'reverse(copy(%s))', 'blob2list(%s)', 'list2blob(%s)'}) do
    evaluate(operation:format(value))
  end
end
for size = 0, 80 do
  local list = size == 0 and '[]' or ('range(0,%d)'):format(size - 1)
  local blob = 'list2blob(' .. list .. ')'
  for _, container in ipairs({list, blob}) do
    for i = -size - 2, size + 2 do
      evaluate(('(%s)[%d]'):format(container, i))
      for _, j in ipairs({-size-1, -1, 0, size-1, size+1}) do
        evaluate(('(%s)[%d:%d]'):format(container, i, j))
      end
    end
  end
end
vim.cmd([=[
let g:value_report = []
for n in range(0, 100)
  let l = n ? range(n) : []
  let alias = l
  call extend(l, l, len(l) / 2)
  call add(g:value_report, string([l, alias is l]))
  if len(l) > 2
    call remove(l, 1, -2)
    call insert(l, ['nested', {'value': n}], 1)
    let shallow = copy(l)
    let deep = deepcopy(l)
    call add(g:value_report, string([shallow == deep, shallow[1] is l[1], deep[1] is l[1]]))
    call add(g:value_report, string(flatten(deepcopy(l), 2)))
  endif
  let b = list2blob(n ? range(n) : [])
  if len(b) > 2
    let b[0:1] = 0zff.80
    call add(g:value_report, string([b, remove(b, 1, -2)]))
  endif
  let d = {'': n, 'a': [n], '한글🙂': {'b': n}}
  call extend(d, {'a': 42, 'new': n}, 'keep')
  call add(g:value_report, string(sort(items(d))))
  call extend(d, {'a': 42, 'new': n}, 'force')
  call add(g:value_report, string(sort(items(d))))
  call remove(d, '')
  call filter(d, 'v:key == "a"')
  call add(g:value_report, string(d))
endfor
let cycle = []
call add(cycle, cycle)
let cloned = deepcopy(cycle)
call add(g:value_report, string([cycle == cloned, cloned[0] is cloned, copy(cycle)[0] is cycle]))
let dc = {}
let dc.self = dc
let dclone = deepcopy(dc)
call add(g:value_report, string([dc == dclone, dclone.self is dclone]))
unlet cycle cloned dc dclone
call garbagecollect(1)
let locked = [1, {'nested': [2]}]
lockvar! locked
call add(g:value_report, string([islocked('locked'), islocked('locked[1].nested')]))
let unlocked = deepcopy(locked)
call add(unlocked, 3)
call add(g:value_report, string(unlocked))
unlockvar! locked
]=])
report[#report + 1] = vim.g.value_report
assert(#vim.v.errors == 0, table.concat(vim.v.errors, '\n'))
vim.fn.writefile({vim.json.encode(report)}, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
