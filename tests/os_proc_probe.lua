local ffi = require('ffi')
ffi.cdef[[
int os_proc_children(int, int **, size_t *);
bool os_proc_running(int);
bool os_proc_tree_kill(int, int);
void xfree(void *);
]]
local C, uv, rows = ffi.C, vim.uv, {}
local function record(...) rows[#rows + 1] = { ... } end
local function children(pid)
  local out, count = ffi.new('int *[1]'), ffi.new('size_t[1]', 37)
  local code = C.os_proc_children(pid, out, count)
  local set = {}
  if out[0] ~= nil then
    for i = 0, tonumber(count[0]) - 1 do set[out[0][i]] = true end
    C.xfree(out[0])
  end
  return code, set, tonumber(count[0])
end
local me, absent = uv.os_getpid(), 2147483647
local rc, _, untouched = children(-1)
assert(rc == 2 and untouched == 37)
record('negative input', rc, untouched)
local status, _, n = children(absent)
record('missing', status, n, C.os_proc_running(absent))
record('current', C.os_proc_running(me))
assert(not C.os_proc_tree_kill(0, 15))
record('refuse zero', true)
for _, sig in ipairs({ 15, 9 }) do
  local handle, pid, exited
  handle, pid = uv.spawn(vim.v.progpath, {
    args = { '--headless', '-u', 'NONE', '-i', 'NONE', '-c', 'lua vim.wait(15000)', '-c', 'qa!' },
    detached = true, stdio = { nil, nil, nil },
  }, function() exited = true; handle:close() end)
  assert(handle and pid > 0)
  local ok, failure = pcall(function()
    assert(C.os_proc_running(pid))
    local own, found = children(me)
    assert(own == 0 and found[pid], 'could not enumerate editor-owned child: '..own)
    local leaf, _, count = children(pid)
    assert(leaf == 0 and count == 0)
    record('live child', sig, found[pid], count, C.os_proc_running(pid))
    local matches = vim.tbl_contains(vim.api.nvim_get_proc_children(me), pid)
    record('public children', sig, matches)
    if ffi.os == 'Windows' then
      local info = vim.api.nvim_get_proc(pid)
      record('public info', info.pid == pid, info.ppid == me, info.name:lower())
    end
    assert(C.os_proc_tree_kill(pid, sig))
    assert(vim.wait(3000, function() return exited end))
    local post, remaining = children(me)
    assert(post == 0 and not remaining[pid] and not C.os_proc_running(pid))
    record('reaped child', sig, exited, not remaining[pid], C.os_proc_running(pid))
  end)
  if not exited then
    handle:kill(9)
    vim.wait(3000, function() return exited end)
  end
  assert(ok, failure)
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
