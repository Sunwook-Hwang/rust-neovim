-- Reproducible LuaJIT FFI recorder for tests/fixtures/vendored/termkey/golden.json.
-- Run against the .21 (5ae20f9b) C-backed binary (which exports termkey_* symbols):
--   env -u VIMRUNTIME /path/to/build/stable/bin/nvim --clean --headless \
--     -l tests/fixtures/vendored/termkey/record_golden.lua > /tmp/golden.json
--
-- Note: golden.json is committed directly from the C-backed .21 build and must
-- never be regenerated from the Rust implementation.

local ffi = require('ffi')

ffi.cdef([[
typedef struct TermKey TermKey;
typedef struct unibi_term unibi_term;

typedef struct {
  int type;
  union {
    long codepoint;
    int number;
    int sym;
    char mouse[4];
  } code;
  int modifiers;
  char utf8[7];
  int event;
} TermKeyKey;

TermKey *termkey_new_abstract(const unibi_term *term, int flags);
void termkey_destroy(TermKey *tk);
size_t termkey_push_bytes(TermKey *tk, const char *bytes, size_t len);
int termkey_getkey(TermKey *tk, TermKeyKey *key);
int termkey_getkey_force(TermKey *tk, TermKeyKey *key);
size_t termkey_strfkey(TermKey *tk, char *buffer, size_t len, TermKeyKey *key, int format);
int termkey_interpret_mouse(TermKey *tk, const TermKeyKey *key, int *ev, int *button, int *line, int *col);
int termkey_interpret_position(TermKey *tk, const TermKeyKey *key, int *line, int *col);
int termkey_interpret_modereport(TermKey *tk, const TermKeyKey *key, int *initial, int *mode, int *value);
int termkey_interpret_csi(TermKey *tk, const TermKeyKey *key, long args[], size_t *nargs, unsigned long *cmd);
int termkey_interpret_string(TermKey *tk, const TermKeyKey *key, const char **strp);
unibi_term *unibi_from_term(const char *name);
void unibi_destroy(unibi_term *ut);
]])

local C = ffi.C
local RES_NONE, RES_KEY, RES_AGAIN, RES_ERROR = 0, 1, 3, 4
local TYPE_UNICODE, TYPE_FUNCTION, TYPE_KEYSYM, TYPE_MOUSE, TYPE_POSITION, TYPE_MODEREPORT, TYPE_UNKNOWN_CSI, TYPE_STRING =
  0, 1, 2, 3, 4, 5, 7, 8

local function bytes_to_arr(s)
  local t = {}
  for i = 1, #s do
    t[i] = string.byte(s, i)
  end
  return t
end

local function record_case(name, flags, term_name, ops)
  local ut = nil
  if term_name then
    ut = C.unibi_from_term(term_name)
  end
  local tk = C.termkey_new_abstract(ut, flags)
  local steps = {}
  local key = ffi.new('TermKeyKey')

  for _, op in ipairs(ops) do
    local kind = op[1]
    if kind == 'push' then
      local s = op[2]
      local n = tonumber(C.termkey_push_bytes(tk, s, #s))
      steps[#steps + 1] = { op = 'push', bytes = bytes_to_arr(s), pushed = n }
    elseif kind == 'getkey' or kind == 'getkey_force' then
      ffi.fill(key, ffi.sizeof(key))
      local res = (kind == 'getkey') and C.termkey_getkey(tk, key) or C.termkey_getkey_force(tk, key)
      local step = { op = kind, res = res }
      if res == RES_KEY then
        step.kind = key.type
        step.modifiers = key.modifiers
        step.event = key.event
        if key.type == TYPE_UNICODE then
          step.code = tonumber(key.code.codepoint)
          step.utf8 = ffi.string(key.utf8)
        elseif key.type == TYPE_FUNCTION then
          step.code = key.code.number
        elseif key.type == TYPE_KEYSYM then
          step.code = key.code.sym
        elseif key.type == TYPE_MOUSE then
          local ev, btn, line, col = ffi.new('int[1]'), ffi.new('int[1]'), ffi.new('int[1]'), ffi.new('int[1]')
          if C.termkey_interpret_mouse(tk, key, ev, btn, line, col) == RES_KEY then
            step.mouse = { ev = ev[0], button = btn[0], line = line[0], col = col[0] }
          end
        elseif key.type == TYPE_POSITION then
          local line, col = ffi.new('int[1]'), ffi.new('int[1]')
          if C.termkey_interpret_position(tk, key, line, col) == RES_KEY then
            step.pos = { line = line[0], col = col[0] }
          end
        elseif key.type == TYPE_MODEREPORT then
          local init, mode, val = ffi.new('int[1]'), ffi.new('int[1]'), ffi.new('int[1]')
          if C.termkey_interpret_modereport(tk, key, init, mode, val) == RES_KEY then
            step.modereport = { initial = init[0], mode = mode[0], value = val[0] }
          end
        elseif key.type == TYPE_UNKNOWN_CSI then
          local args = ffi.new('long[16]')
          local nargs = ffi.new('size_t[1]', 16)
          local cmd = ffi.new('unsigned long[1]')
          if C.termkey_interpret_csi(tk, key, args, nargs, cmd) == RES_KEY then
            local a = {}
            for i = 0, tonumber(nargs[0]) - 1 do
              a[#a + 1] = tonumber(args[i])
            end
            step.csi = { cmd = tonumber(cmd[0]), args = a }
          end
        elseif key.type == TYPE_STRING then
          local sp = ffi.new('const char*[1]')
          if C.termkey_interpret_string(tk, key, sp) == RES_KEY and sp[0] ~= nil then
            step.str = ffi.string(sp[0])
          end
        end
      end
      steps[#steps + 1] = step
    end
  end

  C.termkey_destroy(tk)
  if ut ~= nil then
    C.unibi_destroy(ut)
  end
  return { name = name, flags = flags, term = term_name, steps = steps }
end

local function drain_ops(s)
  local ops = { { 'push', s } }
  for _ = 1, 16 do
    ops[#ops + 1] = { 'getkey' }
  end
  return ops
end

local cases = {
  record_case('basic_ascii_and_c0', 0, nil, drain_ops('aZ \t\r\n\x01\x1b')),
  record_case('lone_esc_force', 776, nil, {
    { 'push', '\x1b' },
    { 'getkey' },
    { 'getkey_force' },
    { 'getkey' },
  }),
  record_case('csi_u_modifiers_and_events', 776, nil, drain_ops('\x1b[97;2u\x1b[97;5:2u\x1b[97;3:3u')),
  record_case('mouse_x10_rxvt_sgr', 0, nil, drain_ops('\x1b[M !!\x1b[<0;300;40M\x1b[<0;500;40m')),
  record_case('terminfo_xterm_256color', 776, 'xterm-256color', drain_ops('\x1bOP\x1bOQ\x1b[15~\x1b[A')),
  record_case('terminfo_tmux_256color', 776, 'tmux-256color', drain_ops('\x1bOP\x1bOQ\x1b[15~\x1b[A')),
}

io.write(vim.json.encode({
  source = 'libtermkey C baseline (.21 / 5ae20f9b)',
  cases = cases,
}), '\n')
