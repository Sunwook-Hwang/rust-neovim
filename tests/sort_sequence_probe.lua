-- Sorts lists with functions that note each pair they are asked about, and writes one line for each sort.
-- Arguments: the file to write. `SortModel` (set by whoever checks a model of qsort) sorts them once more.
local out = {}
local function mix(state) -- a step of a generator that fits into a Lua number
  return (state * 1103515245 % 4294967296 + 12345) % 2147483648
end
local values = {
  random = function(_, seed) return math.floor(seed / 256) end,
  few = function(_, seed) return math.floor(seed / 65536) % 4 end,
  sorted = function(i) return i end,
  reversed = function(i) return -i end,
  valley = function(i, _, n) return math.abs(i - math.floor(n / 2)) end,
  hill = function(i, _, n) return -math.abs(i - math.floor(n / 2)) end,
  nearly = function(i, seed, n)
    return seed % 65536 < 3000 and math.floor(seed / 65536) % n or i
  end,
  saw = function(i) return i % 7 end,
}
local function by_value(value)
  return function(n, seed)
    local list = {}
    for i = 0, n - 1 do
      seed = mix(seed)
      list[i] = value(i, seed, n)
    end
    return function(a, b)
      return list[a] < list[b] and -1 or list[a] > list[b] and 1 or 0
    end
  end
end
local kinds = {}
for name, value in pairs(values) do
  kinds[name] = by_value(value)
end
-- Functions that contradict themselves.
kinds.always_less = function() return function() return -1 end end
kinds.always_more = function() return function() return 1 end end
kinds.always_same = function() return function() return 0 end end
kinds.by_pair = function(_, seed)
  return function(a, b) return math.floor(mix((seed + a * 7919 + b * 104729) % 2147483648) / 65536) % 3 - 1 end
end
kinds.by_call = function(_, seed)
  return function()
    seed = mix(seed)
    return math.floor(seed / 65536) % 3 - 1
  end
end
kinds.mostly = function(n, seed)
  local right = kinds.random(n, seed)
  return function(a, b)
    seed = mix(seed)
    return math.floor(seed / 65536) % 16 == 0 and 1 or right(a, b)
  end
end
-- McIlroy's function that makes any quicksort slow: it decides which item is small as late as it can.
kinds.adversary = function()
  local solid, count, candidate = {}, 0, -1
  return function(a, b)
    if not solid[a] and not solid[b] then
      solid[a == candidate and a or b], count = count, count + 1
    end
    if not solid[a] then candidate = a elseif not solid[b] then candidate = b end
    local x, y = solid[a] or math.huge, solid[b] or math.huge
    return x < y and -1 or x > y and 1 or 0
  end
end
local names = vim.tbl_keys(kinds)
table.sort(names)

local function run(sort, kind, n, seed)
  local compare, list, calls, hash = kinds[kind](n, seed), {}, 0, 7
  for i = 1, n do list[i] = i - 1 end
  local sorted = sort(list, function(a, b)
    calls, hash = calls + 1, (hash * 31 + a * 65537 + b) % 2147483648
    return compare(a, b)
  end)
  local order = 7
  for _, item in ipairs(sorted) do order = (order * 31 + item) % 2147483648 end
  return ('%s %d calls %d %d order %d'):format(kind, n, calls, hash, order)
end
local function check(kind, n, seed)
  out[#out + 1] = run(vim.fn.sort, kind, n, seed)
  if SortModel then
    local model = run(SortModel, kind, n, seed)
    if model ~= out[#out] then out[#out] = out[#out] .. ' MODEL ' .. model end
  end
end
local seed = 20261229
for n = 0, 300 do
  for _, kind in ipairs(names) do
    seed = mix(seed)
    check(kind, n, seed)
  end
end
for _, n in ipairs({ 500, 1023, 1024, 3001 }) do
  for _, kind in ipairs(names) do check(kind, n, n) end
end
for _, n in ipairs({ 10007, 16384 }) do
  for _, kind in ipairs({ 'random', 'few', 'sorted', 'nearly', 'by_pair', 'adversary' }) do check(kind, n, n) end
end

-- A sort inside of a comparison, and a function that fails in the middle.
local inner = {}
local nested = vim.fn.sort(vim.fn.range(40), function(a, b)
  local pair = vim.fn.sort({ a, b, 20 }, function(x, y)
    inner[#inner + 1] = x .. ',' .. y
    return y - x
  end)
  return pair[1] == a and 1 or -1
end)
out[#out + 1] = 'nested ' .. table.concat(nested, ' ') .. ' ' .. table.concat(inner, ' ')
vim.cmd([[
let g:asked = []
func! Fails(a, b)
  call add(g:asked, [a:a, a:b])
  if len(g:asked) == 25
    throw 'enough'
  endif
  return a:a - a:b
endfunc
let g:list = map(range(30), 'v:val * 11 % 30')
let g:caught = ''
try
  call sort(g:list, 'Fails')
catch
  let g:caught = v:exception
endtry
]])
out[#out + 1] = 'failed ' .. vim.fn.string({ vim.g.list, vim.g.asked, vim.g.caught })
vim.fn.writefile(out, arg[1])
