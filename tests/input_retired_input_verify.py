"""Verify input.c retirement under REOVIM_RUST_CORE (batch 11, group x2).

(a) input.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the Rust host static `reovim_prompt_input_host` against
    libreovim_core.a and checks it field by field against the original C initializer
    (parsed from the REOVIM_RUST_CORE branch of input.c, field names from
    reovim_input_prompt_defs.h): every pointer against the address of the C symbol it
    named. The
    field that named the static `reovim_input_translation` points to the Rust port listed
    by `reovim_input_native_callbacks`. The fields Wave 6 removed (REMOVED) must still be
    in the C initializer with the recorded value, and the Rust constants that replaced
    the scalar ones (input/prompt.rs) must equal their C expressions.
(c) Every function input.c exported, the host table and the callback list are defined
    by libreovim_core.a.
(d) A probe that calls ask_yesno(), prompt_for_input() and get_keystroke() through the
    LuaJIT FFI with preloaded input, plus inputlist() driven by feedkeys(), gives the
    same results in the Rust-core editor and the C baseline.
"""
from pathlib import Path
import json
import os
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / 'upstream/neovim/src/nvim'
# reovim_input_prompt_defs.h left the patch in #422; its last content is kept here.
RETIRED_HEADERS = ROOT / 'tests/retired_headers/nvim'
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/input-retired-input'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOST, KIND = 'reovim_prompt_input_host', 'ReovimPromptInputHost'
HEADER = 'reovim_input_prompt_defs.h'
# Static C callbacks of input.c and their Rust ports, in the order of the Rust static
# `reovim_input_native_callbacks`.
CALLBACKS = {'reovim_input_translation': 0}
FUNCTIONS = ['ask_yesno', 'get_keystroke', 'prompt_for_input']
# Fields removed from the host in Phase 2I Wave 6 (C initializer value). The kernels read
# utf8len_tab as crate::utf8::lead_length and msg_scrolled/keep_msg/keep_msg_hl_id through
# the message host; the scalar fields became Rust constants of the same name in
# input/prompt.rs (RUST_CONSTANTS).
REMOVED = {'byte_lengths': 'utf8len_tab', 'scrolled': '&msg_scrolled',
           'keep_message': '&keep_msg', 'keep_highlight': '&keep_msg_hl_id',
           'return_highlight': 'HLF_R', 'expand_nothing': 'EXPAND_NOTHING',
           'ignore_key': 'K_IGNORE', 'left_mouse': 'K_LEFTMOUSE', 'zero_key': 'K_ZERO',
           # Batch 21 h1: pointers to a global or host table; the kernels name it directly.
           'options': '&reovim_option_host', 'allocation': '&reovim_allocation_host',
           'mapped_control_c': '&mapped_ctrl_c', 'wait_return': '&need_wait_return',
           'message_row': '&msg_row'}
RUST_CONSTANTS = ['HLF_R', 'EXPAND_NOTHING', 'K_IGNORE', 'K_LEFTMOUSE', 'K_ZERO']


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'input.c')],
                          check=True, capture_output=True, text=True).stdout


def split_top(text):
    """Split on commas outside parentheses."""
    parts, depth, current = [], 0, ''
    for ch in text:
        depth += ch == '('
        depth -= ch == ')'
        if ch == ',' and depth == 0:
            parts.append(current)
            current = ''
        else:
            current += ch
    return [p.strip() for p in parts + [current] if p.strip()]


def struct_fields(header):
    """[(field, is_pointer)] of the host struct, comma-separated declarators included."""
    m = re.search(r'typedef struct\s*\w*\s*\{([^{}]*?)\}\s*' + KIND + ';', header, re.S)
    assert m, KIND
    fields = []
    for decl in (d.strip() for d in m[1].split(';') if d.strip()):
        if '(*' in decl:
            fields += [(name, True) for name in re.findall(r'\(\*(\w+)\)', decl)]
            continue
        for index, part in enumerate(split_top(decl)):
            if index == 0:
                stars, name = re.fullmatch(r'.*?(\**)\s*(\w+)', part, re.S).groups()
            else:
                stars, name = re.fullmatch(r'(\**)\s*(\w+)', part).groups()
            fields.append((name, bool(stars)))
    return fields


def initializer(source):
    m = re.search(r'const ' + KIND + r' ' + HOST + r'\s*=\s*\{(.*?)\};', source, re.S)
    assert m, HOST
    values = dict(re.fullmatch(r'\.(\w+)\s*=\s*(.+)', v, re.S).groups()
                  for v in split_top(m[1]))
    for field, value in REMOVED.items():
        assert values.pop(field, '').strip() == value, (field, value)
    fields = struct_fields((RETIRED_HEADERS / HEADER).read_text())
    assert [f for f, _ in fields] == list(values), 'initializer order differs from header'
    return [(f, p, values[f].strip()) for f, p in fields]


def rust_constants():
    text = (ROOT / 'crates/edit/src/input/prompt.rs').read_text()
    return {name: re.search(r'const ' + name + r': i32 = (-?\d+);', text)[1]
            for name in RUST_CONSTANTS}


def driver(source, fields):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line]
    checks, used = [], set()
    scalar = pointer = 0
    for field, is_pointer, value in fields:
        if not is_pointer:
            scalar += 1
            checks.append(f'CK({HOST},{field},{value})')
            continue
        pointer += 1
        name = value.lstrip('&')
        if name in CALLBACKS:
            used.add(name)
            value = f'reovim_input_native_callbacks[{CALLBACKS[name]}]'
        checks.append(f'CP({HOST},{field},{value})')
    assert used == set(CALLBACKS), set(CALLBACKS) ^ used
    for name, value in rust_constants().items():
        checks.append(f'if((long long)({name})!=({value}LL))'
                      f'{{fprintf(stderr,"Rust {name} = {value} != C\\n");bad++;}}')
    code = '\n'.join(includes) + '\n#include <stdio.h>\n'
    code += f'extern const void *const reovim_input_native_callbacks[{len(CALLBACKS)}];\n'
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((long long)(H).F!=(long long)(E))'
             '{fprintf(stderr,"%s.%s: %lld != %s = %lld\\n",#H,#F,(long long)(H).F,#E,'
             '(long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += ('\n'.join(checks)
             + '\nif(!bad)puts("retired input host values matched");return bad!=0;}\n')
    return code, scalar, pointer


def exported_functions():
    header = ROOT / 'build/reovim/include/input.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


PROBE = r'''
local ffi = require('ffi')
ffi.cdef[[
void input_enqueue_raw(const char *, size_t);
int ask_yesno(const char *const);
int get_keystroke(void *);
int prompt_for_input(char *, int, bool, bool *);
extern int State; extern int no_wait_return; extern bool need_wait_return;
extern int no_mapping; extern int allow_keys; extern int cmdline_row; extern int msg_scrolled;
extern char *keep_msg; extern int keep_msg_hl_id; char *xstrdup(const char *);
]]
local C = ffi.C
local r = {}
local function hex(s) return (s:gsub('.', function(c) return string.format('%02x', c:byte()) end)) end
for _, answer in ipairs({'y', 'n', 'Yy', '?n', 'xy', '\027', '\003'}) do
  C.input_enqueue_raw(answer, #answer)
  local result = C.ask_yesno('retired input?')
  r[#r + 1] = {'yesno', hex(answer), tonumber(result), tonumber(C.State),
    tonumber(C.no_wait_return), C.need_wait_return, tonumber(C.cmdline_row)}
end
for _, answer in ipairs({'12\r', '0\r', '\r', 'q\r', '-7\r', '214\r', '3\027', '9\r'}) do
  C.input_enqueue_raw(answer, #answer)
  local prompt = ffi.new('char[?]', 16, 'Pick: ')
  local result = C.prompt_for_input(answer == '9\r' and prompt or nil, 0, false, nil)
  r[#r + 1] = {'number', hex(answer), tonumber(result), tonumber(C.no_mapping),
    tonumber(C.allow_keys)}
end
for _, hl in ipairs({0, 7}) do
  C.keep_msg = C.xstrdup('kept message')
  C.keep_msg_hl_id = hl
  C.input_enqueue_raw('4\r', 2)
  local result = C.prompt_for_input(nil, 0, false, nil)
  r[#r + 1] = {'kept', hl, tonumber(result), C.keep_msg ~= nil and ffi.string(C.keep_msg) or false,
    tonumber(C.keep_msg_hl_id)}
end
for _, answer in ipairs({'5', 'a', '\r', '\027', '0'}) do
  C.input_enqueue_raw(answer, #answer)
  local mouse = ffi.new('bool[1]', false)
  local result = C.prompt_for_input(nil, 0, true, mouse)
  r[#r + 1] = {'onekey', hex(answer), tonumber(result), mouse[0]}
end
for _, answer in ipairs({'a', '\r', '\027', '\128\253\097x', '\003', '\194\169'}) do
  C.input_enqueue_raw(answer, #answer)
  r[#r + 1] = {'keystroke', hex(answer), tonumber(C.get_keystroke(nil))}
end
vim.api.nvim_feedkeys('2\r', 't', false)
r[#r + 1] = {'inputlist', vim.fn.inputlist({'Choose:', '1. one', '2. two', '3. three'})}
vim.api.nvim_feedkeys('\r', 't', false)
r[#r + 1] = {'inputlist-empty', vim.fn.inputlist({'Choose:', '1. one'})}
r[#r + 1] = {'state', tonumber(C.State), tonumber(C.msg_scrolled), C.need_wait_return}
io.stdout:write(vim.json.encode(r))
'''


def run_probe():
    (OUT / 'probe.lua').write_text(PROBE)
    results = {}
    for name, editor in EDITORS.items():
        scratch = OUT / 'home' / name
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        result = subprocess.run([str(editor), '--clean', '--headless', '-n', '-i', 'NONE',
                                 '+luafile ' + str(OUT / 'probe.lua'), '+qa!'],
                                env=env, timeout=60, capture_output=True, text=True)
        assert result.returncode == 0 and 'E5113' not in result.stderr, (name, result.stderr)
        results[name] = (json.loads(result.stdout), result.stderr)
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    return len(results['c'][0])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    def objects(build):  # nvim/input.c.o, not os/input.c.o or tui/input.c.o
        return [p for p in (ROOT / build).rglob('input.c.o') if p.parent.name.endswith('.dir')]
    assert not objects('build/reovim'), 'input.c is still compiled'
    assert objects('build/baseline'), 'build/baseline lost input.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert functions == FUNCTIONS, functions
    missing = [f for f in functions + [HOST, 'reovim_input_native_callbacks']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    source = on_source()
    code, scalar, pointer = driver(source, initializer(source))
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    records = run_probe()
    report = {'retired': ['input.c'], 'functions': len(functions), 'hosts': 1,
              'scalar_fields': scalar, 'pointer_fields': pointer,
              'callbacks': len(CALLBACKS), 'probe_records_compared': records}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()
