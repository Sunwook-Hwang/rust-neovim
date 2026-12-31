-- Production entry-point timings; tree setup is outside read-operation intervals.
local source = assert(io.open('tests/marktree_native_probe.lua')):read('*a')
assert(loadstring(source:sub(1, assert(source:find('local records=', 1, true)) - 1)))()
local ffi = require('ffi')
local rows = {}
local function record(name, count, iterations, operation)
  collectgarbage('collect')
  local sum = 0
  local start = vim.uv.hrtime()
  for i = 1, iterations do sum = sum + operation(i) end
  rows[#rows + 1] = {case=name, count=count, iterations=iterations,
    ns=tonumber(vim.uv.hrtime()-start)/iterations, checksum=sum}
end
for _, count in ipairs({64, 1024}) do
  local tree, it = ffi.new('MarkTree[1]'), ffi.new('MarkTreeIter[1]')
  for id=1,count do
    ffi.C.marktree_put_test(tree, 1, id, id*2, id%11, false,
      id*2+7, id%13, true, true)
  end
  record('lookup-hit', count, 100000, function(i)
    local k=ffi.C.marktree_lookup_ns(tree,1,i%count+1,false,it)
    return tonumber(k.id)
  end)
  record('lookup-miss', count, 100000, function(i)
    local k=ffi.C.marktree_lookup_ns(tree,2,i%count+1,false,it)
    return tonumber(k.flags)
  end)
  record('position-get', count, 100000, function(i)
    local found=ffi.C.marktree_itr_get(tree,(i%count+1)*2,0,it)
    return found and tonumber(ffi.C.marktree_itr_current(it).id) or 0
  end)
  record('forward-scan', count, count==64 and 3000 or 200, function()
    local sum,ok=0,ffi.C.marktree_itr_first(tree,it)
    while ok do
      sum=sum+tonumber(ffi.C.marktree_itr_current(it).id)
      ok=ffi.C.marktree_itr_next(tree,it)
    end
    return sum
  end)
  record('splice-roundtrip', count, 2000, function()
    ffi.C.marktree_splice(tree,1,0,0,0,1,0)
    ffi.C.marktree_splice(tree,1,0,1,0,0,0)
    return tonumber(tree[0].n_keys)
  end)
  ffi.C.marktree_clear(tree)
  record('insert-clear', count, count==64 and 300 or 30, function()
    for id=1,count do
      ffi.C.marktree_put_test(tree,1,id,id*2,id%11,false,id*2+7,id%13,true,true)
    end
    local sum=tonumber(tree[0].n_keys)
    ffi.C.marktree_clear(tree)
    return sum
  end)
end
io.write(vim.json.encode(rows),'\n')
