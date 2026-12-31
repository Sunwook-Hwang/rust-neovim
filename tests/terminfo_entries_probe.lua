local ffi = require('ffi')
ffi.cdef[[
typedef struct {
  bool bce, rgb, underline;
  int max_colors, lines, columns;
  const char *caps[49], *keys[16][2], *fkeys[63];
} TerminfoEntry;
typedef struct { char *block; size_t pos, size; } Arena;
typedef struct { char *data; size_t size; } ApiString;
bool terminfo_is_term_family(const char *, const char *);
bool terminfo_is_bsd_console(const char *);
const TerminfoEntry *terminfo_from_builtin(const char *, char **);
bool terminfo_from_database(TerminfoEntry *, const char *, Arena *);
ApiString terminfo_info_msg(const TerminfoEntry *, const char *, bool);
void *arena_finish(Arena *);
void arena_mem_free(void *);
void xfree(void *);
]]
local result = {}
local C = ffi.C
local function bytes(s)
  return s ~= nil and (ffi.string(s):gsub('.', function(c) return string.format('%02x', c:byte()) end)) or false
end
local function record(ti, name, from_db)
  local msg = C.terminfo_info_msg(ti, name, from_db)
  assert(msg.data[msg.size] == 0)
  local data = { ti.bce, ti.rgb, ti.underline, ti.max_colors, ti.lines, ti.columns,
    vim.fn.sha256(ffi.string(msg.data, msg.size)) }
  C.xfree(msg.data)
  for i = 0, 48 do data[#data + 1] = bytes(ti.caps[i]) end
  for i = 0, 15 do
    for j = 0, 1 do data[#data + 1] = bytes(ti.keys[i][j]) end
  end
  for i = 0, 62 do data[#data + 1] = bytes(ti.fkeys[i]) end
  result[#result + 1] = data
end

local families = { '', 'ansi', 'ghostty', 'xterm-ghostty', 'xterm', 'XTerm', 'vt220', 'vt100',
  'screen', 'tmux', 'rxvt', 'putty', 'linux', 'interix', 'iterm', 'iterm2', 'iTerm.app',
  'iTerm2.app', 'st', 'vte', 'gnome', 'conemu', 'win32con', 'cygwin', 'vtpcon' }
local function builtin(term)
  local name = ffi.new('char *[1]')
  local ti = C.terminfo_from_builtin(term, name)
  result[#result + 1] = ffi.string(name[0])
  return ti
end
record(builtin(nil), 'missing', false)
for _, family in ipairs(families) do
  result[#result + 1] = C.terminfo_is_term_family(nil, family)
  for _, suffix in ipairs({ '', '-256color', '.xterm', '2', '_x', '+x' }) do
    local name = family .. suffix
    for _, prefix in ipairs(families) do
      result[#result + 1] = C.terminfo_is_term_family(name, prefix)
    end
    result[#result + 1] = C.terminfo_is_bsd_console(name)
    local entry = builtin(name)
    if suffix == '' then record(entry, name, false) end
  end
end

-- Populate a private database with ordinary, extended and shifted-key capabilities.
local temp = vim.fn.tempname()
vim.fn.mkdir(temp .. '/db', 'p')
local source = {
  'rviterminfo|Rust port comparison,',
  '  bce, Tc, Su, colors#23, lines#46, cols#91,',
  '  clear=\\E[H\\E[2J, cub1=^H, kbeg=abc, kBEG=def, kf1=one, kf2=two,',
  '  Se=se, Ss=ss, smxx=smxx, setrgbf=rgb%p1%d, setrgbb=bg, Cs=cs, Cr=cr, Smulx=su,',
  'rvisparse|sparse entry,',
  '  cols#2, RGB, kf63=last,',
}
vim.fn.writefile(source, temp .. '/terms')
local compiled = vim.system({ 'tic', '-x', '-o', temp .. '/db', temp .. '/terms' }):wait()
assert(compiled.code == 0, compiled.stderr)
vim.env.TERMINFO = temp .. '/db'
local with_db = vim.env.REOVIM_TEST_NO_UNIBILIUM ~= '1'
for _, name in ipairs({ 'rviterminfo', 'rvisparse', 'rvi-entry-that-does-not-exist' }) do
  local ti, arena = ffi.new('TerminfoEntry'), ffi.new('Arena')
  ti.bce, ti.rgb, ti.underline = true, true, true
  ti.max_colors, ti.lines, ti.columns = 9, 8, 7
  for i = 0, 48 do ti.caps[i] = 'kept' end
  for i = 0, 15 do ti.keys[i][0], ti.keys[i][1] = 'normal', 'shift' end
  for i = 0, 62 do ti.fkeys[i] = 'fkey' end
  local ok = C.terminfo_from_database(ti, name, arena)
  assert(ok == (with_db and name ~= 'rvi-entry-that-does-not-exist'), name)
  result[#result + 1] = ok
  record(ti, name, ok)
  C.arena_mem_free(C.arena_finish(arena))
end
vim.fn.delete(temp, 'rf')
vim.fn.writefile({ vim.json.encode(result) }, assert(vim.env.REOVIM_REPORT))
