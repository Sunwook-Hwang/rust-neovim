local text = ('한글é🙂 abc\\ $\'" '):rep(32)
local path = '/home/user/projects/한글/src/긴경로/components/file.lua'
local comparisons = {'ΣΊΓΜΑ', 'σΊγμα', '한글abc', '한글ABC', 'İ', 'ß', 'αλφα', 'ΑΛΦΑ'}
local workloads = {
  numeric_decimal = function() return vim.fn.str2nr('184467440737095516150000') end,
  numeric_hex = function() return vim.fn.str2nr('0x123456789ABCDEF', 16) end,
  numeric_quoted = function() return vim.fn.str2nr("123'456'789", 10, true) end,
  printf = function() return vim.fn.printf('%+016.8x %-18s %20.7g', 123456, '한글🙂', 1234.5678) end,
  escape = function() return vim.fn.escape(text, 'abc $\\\'"') end,
  reverse_clusters = function() return vim.fn.reverse(text) end,
  char_length = function() return vim.fn.strchars(text) end,
  utf16_length = function() return vim.fn.strutf16len(text) end,
  path_shorten = function() return vim.fn.pathshorten(path, 2) end,
  unicode_compare = function() return vim.fn.sort(vim.deepcopy(comparisons), 'i') end,
}
local names = {'numeric_decimal','numeric_hex','numeric_quoted','printf','escape','reverse_clusters',
               'char_length','utf16_length','path_shorten','unicode_compare'}
local result, checksum = {}, 0
local profile = os.getenv('REOVIM_TEXT_PROFILE')
for _, name in ipairs(names) do
  if not profile or profile == name then
    local start = vim.uv.hrtime()
    for _ = 1, profile and 2000000 or 20000 do
      local output = workloads[name]()
      checksum = checksum + (type(output) == 'number' and 1 or #output)
    end
    result[name] = (vim.uv.hrtime() - start)/1e6
  end
end
if not profile or profile == 'dictionary' then
  local start = vim.uv.hrtime()
  local dictionary_script = [[
    let g:reovim_dict = {}
    for i in range(1, 100000)
      let g:reovim_dict['key_' . i] = i
    endfor
    let g:reovim_sum = 0
    for pass in range(1, 5)
      for i in range(1, 100000)
        let g:reovim_sum += g:reovim_dict['key_' . i]
      endfor
    endfor
  ]]
  if profile then dictionary_script = dictionary_script:gsub('range%(1, 5%)', 'range(1, 100)') end
  vim.cmd(dictionary_script)
  assert(vim.g.reovim_sum == (profile and 500005000000 or 25000250000))
  result.dictionary = (vim.uv.hrtime() - start) / 1e6
  checksum = checksum + 1
end
assert(checksum > 0)
io.write(vim.json.encode(result))
vim.cmd('qa!')
