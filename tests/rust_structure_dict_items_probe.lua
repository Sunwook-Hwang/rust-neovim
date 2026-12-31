-- Typed dictionary parents plus reference-sharing and independent output storage.
local report = {}
vim.cmd([=[
let g:dict_rows = []
for n in range(0, 128) + [512, 1024]
  let shared = [n, {'text': '한글🙂', 'bytes': 0z00.7f.80.ff}]
  let d = {}
  for i in range(n)
    let key = i == 0 ? '' : printf('%s%d', i % 3 ? 'key' : '한글🙂', i)
    let d[key] = shared
  endfor
  let ks = keys(d)
  let vs = values(d)
  let pairs = items(d)
  call assert_equal(n, len(ks))
  call assert_equal(n, len(vs))
  call assert_equal(n, len(pairs))
  call add(g:dict_rows, string([n, ks, vs, pairs]))
  for pair in pairs
    call assert_true(pair[1] is shared)
    call assert_true(has_key(d, pair[0]))
  endfor
  for value in vs
    call assert_true(value is shared)
  endfor
  if n
    let saved = pairs[0][0]
    let pairs[0][0] = 'modified key'
    call assert_true(has_key(d, saved))
    let vs[0][0] += 1
    call assert_equal(n + 1, shared[0])
    call add(g:dict_rows, string([saved, pairs[0], shared, d[saved]]))
  endif
endfor
]=])
for _, value in ipairs({'{}','{"": 1, "한글🙂": [1,2], "raw": 0z00.ff}','[]','[1,2]','0z00.7f.80.ff','"한글🙂"','v:null_dict','v:null','v:true','0','1.25','function("tr")'}) do
  for _, operation in ipairs({'keys','values','items'}) do
    local expression = operation .. '(' .. value .. ')'
    local ok, result = pcall(vim.fn.eval, 'string(' .. expression .. ')')
    report[#report + 1] = {expression, ok, tostring(result)}
  end
end
report[#report + 1] = vim.g.dict_rows
assert(#vim.v.errors == 0, table.concat(vim.v.errors, '\n'))
vim.fn.writefile({vim.json.encode(report)}, assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
