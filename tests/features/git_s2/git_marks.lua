local mode = vim.env.RVI_GIT_EXPECT_NATIVE
if mode == 'fallback' then vim.rvim = nil end
local git = vim.rvim and vim.rvim.git
local native = git ~= nil and type(git.marks) == 'function'
assert(native == (mode == '1'), 'wrong Git implementation')

-- These fixtures use simple hunks, where the fallback classifies a replacement as
-- a change, an insertion as an add, and a deletion as a deletion.
local function fallback(base, current, count, dos, bom)
  if dos then base = base:gsub('\r\n', '\n') end
  if bom then base = base:gsub('^\239\187\191', '') end
  local hunks = vim.text.diff(base, current, { result_type = 'indices', algorithm = 'histogram' })
  local marks = {}
  for _, hunk in ipairs(hunks) do
    local removed, start, added = hunk[2], hunk[3], hunk[4]
    local text = added == 0 and '-' or (removed == 0 and '+' or '~')
    local hl = added == 0 and 'DiffDelete' or (removed == 0 and 'DiffAdd' or 'DiffChange')
    for offset = 0, math.max(1, added) - 1 do
      marks[#marks + 1] = { math.max(1, math.min(count, start + offset)) - 1, text, hl }
    end
  end
  return { marks = marks, hunks = hunks }
end

-- Use the same Lua worker construction as FLASH uses, so a main-state-only
-- binding cannot pass.
local function work(base, current, count, dos, bom, use_native)
  if use_native then
    return vim.mpack.encode(vim.rvim.git.marks(base, current, count, dos, bom))
  end
  return ''
end

local out = {}
local ns = vim.api.nvim_create_namespace('git-signs-parity')
for _, input in ipairs({
  { 'a\nb\n', 'a\nc\n', 2, false, false },
  { 'b\n', 'a\nb\n', 2, false, false },
  { 'a\nb\n', 'b\n', 1, false, false },
  { '\239\187\191a\r\nb\r\n', 'a\nc\n', 2, true, true },
  { 'à\n', 'á\n', 1, false, false },
  { 'a\255\n', 'b\255\n', 1, false, false },
}) do
  local result
  if native then
    local job = vim.uv.new_work(work, function(data)
      assert(type(data) == 'string')
      result = vim.mpack.decode(data)
    end)
    assert(job:queue(input[1], input[2], input[3], input[4], input[5], true))
    assert(vim.wait(5000, function() return result ~= nil end), 'Git worker did not finish')
  else
    result = fallback(unpack(input))
  end
  vim.api.nvim_buf_clear_namespace(0, ns, 0, -1)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.split(input[2]:sub(1, -2), '\n'))
  for _, mark in ipairs(result.marks) do
    vim.api.nvim_buf_set_extmark(0, ns, mark[1], 0, {
      sign_text = mark[2], sign_hl_group = mark[3], priority = 5,
    })
  end
  local visible = {}
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, { details = true })) do
    visible[#visible + 1] = { mark[2], mark[4].sign_text, mark[4].sign_hl_group }
  end
  out[#out + 1] = { result.hunks, visible }
end
-- Keep display policy in this config, including for native parsed records.
local status_raw = '# branch.oid 123456789\0# branch.head (detached)\0? new file\0'
local status = native and git.parse_status(status_raw) or {
  branch = '(detached)', oid = '123456789', xy = '??',
}
assert(status.branch == '(detached)' and status.oid == '123456789' and status.xy == '??')
local label = '[' .. (status.branch == '(detached)' and ('HEAD@' .. status.oid:sub(1, 7))
  or status.branch) .. ' ' .. status.xy .. ']'
local blob = '123abc 1 1 1\nauthor Auteur Ñ\nauthor-time 1700000000\nsummary Modify it\n\tcode\n'
local blame = native and git.parse_blame(blob) or {
  hash = '123abc', author = 'Auteur Ñ', timestamp = 1700000000, summary = 'Modify it',
  uncommitted = false,
}
assert(blame.hash == '123abc' and blame.author == 'Auteur Ñ' and blame.timestamp == 1700000000
  and blame.summary == 'Modify it' and not blame.uncommitted)
if native then
  local dirty = git.parse_blame('00000 1 1\nauthor Not Committed Yet\n\tcontent\n')
  assert(dirty.uncommitted and dirty.timestamp == nil)
end
local blame_label = blame.author .. ' • ' .. blame.summary
vim.api.nvim_buf_set_extmark(0, ns, 0, 0, {
  virt_text = { { blame_label, 'Comment' } }, virt_text_pos = 'eol',
})
local extmarks = vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, { details = true, type = 'virt_text' })
assert(#extmarks == 1)
-- A same-size atomic replacement must invalidate cache entries.
local root = vim.fn.getcwd()
vim.fn.mkdir(root .. '/.git', 'p')
local function stamp(path)
  if native then return git.index_stamp(root, path) end
  local index = root .. '/' .. (path or '.git/index')
  local stat = vim.uv.fs_stat(index)
  if not stat then return index .. ':missing' end
  return table.concat({ index, stat.dev, stat.ino, stat.size,
    stat.mtime.sec, stat.mtime.nsec, stat.ctime.sec, stat.ctime.nsec }, ':')
end
local missing = assert(stamp())
vim.fn.writefile({ 'new' }, root .. '/.git/index')
local first = assert(stamp())
assert(first ~= missing and stamp() == first)
vim.fn.writefile({ 'alt' }, root .. '/.git/index.lock')
assert(vim.uv.fs_rename(root .. '/.git/index.lock', root .. '/.git/index'))
assert(stamp() ~= first and stamp('other index') ~= missing)
if native then
  vim.fn.mkdir('linked', 'p')
  vim.fn.writefile({ 'gitdir: ../.git' }, 'linked/.git')
  local linked = assert(git.index_stamp(root .. '/linked'))
  vim.fn.writefile({ 'alt' }, '.git/index.lock')
  assert(vim.uv.fs_rename('.git/index.lock', '.git/index'))
  assert(git.index_stamp(root .. '/linked') ~= linked)
end

out.status = label
out.blame = extmarks[1][4].virt_text
io.write(vim.json.encode({ marks = { unpack(out) }, status = out.status, blame = out.blame }), '\n')
