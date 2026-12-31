"""Verify option.c retirement under REOVIM_RUST_CORE (batch 14, group w3).

(a) option.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links libreovim_core.a and compares the Rust data with the C originals:
    - `options[]`: the driver compiles options.generated.h itself (as `expected_options`, all
      option globals defined weakly, every callback the table names given a weak dummy so both
      tables resolve each name to the same address) and compares every entry of the Rust table
      (`reovim_option_lifecycle_host.table`) field by field: names, flags, type, scopes, scope
      indices, variable/flags/values pointers (self references as `&table[i].def_val.data`),
      callbacks, immutability and default values (strings bytewise);
    - the lifecycle, initial and startup host tables against their C initializers (parsed from
      the REOVIM_RUST_CORE branch of option.c): each field bytewise, strings with strcmp, static
      arrays entry by entry; static C helpers that only forwarded are replaced by the function
      they called (`reovim_initial_prefix_compare` -> `strncasecmp`); `runtime_log` (an `ILOG`,
      empty without NVIM_LOG_DEBUG), `save_file_format` and `spell_chartab` (`C`-ABI shims over
      the `C-unwind` Rust `save_file_ff` / `reovim_spell_table_init_direct`) must be non-NULL;
    - the dependent-option fields (REOVIM_DEP), the `p_*_dep_opts` index lists, the buffer-copy
      operations table and the `:set` completion state against the C initializers; the
      option.c file-scope statics (`p_*_nobin`, `p_*_nopaste`, `p_term`, `p_ttytype`) are the
      Rust ones the accessors return, used consistently by every table.
(c) Every function option.c exported (except the dead `reovim_option_private_*` error getters
    and `reovim_option_defaults`, which nothing references), the static `did_set_*` callbacks
    `options[]` names, `p_vfile` and the host tables are defined by libreovim_core.a.
(d) An option script (defaults and metadata of every option, :set forms, 'paste'/'binary'
    dependent options, :setlocal/:setglobal, OptionSet, :mkvimrc, completion, errors) gives the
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
AUTO = ROOT / 'build/reovim/src/nvim/auto'
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/options-retired-option'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
DEAD = {'reovim_option_defaults', 'reovim_option_private_preview_window_error',
        'reovim_option_private_modeline_error', 'reovim_option_private_modeline_expression_error',
        'reovim_option_private_quickfix_min_error', 'reovim_option_private_quickfix_max_error',
        'reovim_option_private_number_required_error'}
FORWARDED = {'reovim_initial_prefix_compare': 'strncasecmp'}
HOSTS = {'reovim_option_lifecycle_host': ('ReovimOptionLifecycleHost', 'reovim_option_lifecycle_defs.h'),
         'reovim_option_initial_host': ('ReovimOptionInitialHost', 'reovim_option_initial_defs.h'),
         'reovim_option_startup_host': ('ReovimOptionStartupHost', 'reovim_option_startup_defs.h')}
# The file-scope statics of option.c, as reached through the Rust accessors.
STATICS = {
    'p_tw_nobin': '(*(OptInt *)bin[0].saved_global)', 'p_wm_nobin': '(*(OptInt *)bin[1].saved_global)',
    'p_ml_nobin': '(*(int *)bin[2].saved_global)', 'p_et_nobin': '(*(int *)bin[3].saved_global)',
    'p_tw_nopaste': '(*(OptInt *)paste[0].saved_global)',
    'p_wm_nopaste': '(*(OptInt *)paste[1].saved_global)',
    'p_sts_nopaste': '(*(OptInt *)paste[2].saved_global)',
    'p_ai_nopaste': '(*(int *)paste[3].saved_global)',
    'p_et_nopaste': '(*(int *)paste[4].saved_global)',
    'p_vsts_nopaste': '(*reovim_paste_strings(1))',
    'p_term': '(*reovim_option_terminal_name(0))', 'p_ttytype': '(*reovim_option_terminal_name(1))',
}


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'option.c')],
                          check=True, capture_output=True, text=True).stdout


def split_top(text):
    """Split on commas outside (), {} and string literals."""
    parts, depth, current, quoted = [], 0, '', False
    for i, ch in enumerate(text):
        if ch == '"' and text[i - 1] != '\\':
            quoted = not quoted
        elif not quoted and ch in '({':
            depth += 1
        elif not quoted and ch in ')}':
            depth -= 1
        if ch == ',' and depth == 0 and not quoted:
            parts.append(current.strip())
            current = ''
        else:
            current += ch
    if current.strip():
        parts.append(current.strip())
    return parts


def struct_fields(kind, header):
    text = ((NATIVE / header) if (NATIVE / header).exists() else (ROOT / 'tests/retired_headers/nvim' / header)).read_text()
    m = (re.search(r'struct ' + kind + r'\s*\{(.*?)\}\s*(?:' + kind + r'\s*)?;', text, re.S)
         or re.search(r'typedef struct\s*\{(.*?)\}\s*' + kind + ';', text, re.S))
    assert m, kind
    fields = []
    for decl in (d.strip() for d in m[1].split(';') if d.strip()):
        if '(*' in decl:
            fields.append(re.search(r'\(\*\s*(\w+)\)', decl)[1])
            continue
        fields += [re.search(r'(\w+)\s*$', part)[1] for part in decl.split(',')]
    return fields


def host_initializer(source, name, kind):
    m = re.search(r'const ' + kind + r' ' + name + r'\s*=\s*\{(.*?)\n\};', source, re.S)
    assert m, name
    body = '\n'.join(line for line in m[1].splitlines())
    designators = re.findall(r'(?:^|[,{\s])\.(\w+)\s*=', re.sub(r'"[^"]*"', '""', body), re.M)
    return body, designators


def callback_names():
    text = (AUTO / 'options.generated.h').read_text()
    did_set = sorted(set(re.findall(r'\.opt_did_set_cb=(\w+),', text)) - {'NULL'})
    expand = sorted(set(re.findall(r'\.opt_expand_cb=(\w+),', text)) - {'NULL'})
    return did_set, expand


def driver(source):
    includes = [line for line in source.splitlines()
                if re.match(r'#\s*include', line) and 'generated' not in line]
    did_set, expand = callback_names()
    code = '#define EXTERN __attribute__((weak))\n' + '\n'.join(includes) + '\n'
    code += ('#include <stdio.h>\n#include <string.h>\n#include <strings.h>\n'
             '#include "nvim/reovim_options_defs.h"\n#include "nvim/reovim_option_initial_defs.h"\n'
             '#include "nvim/reovim_option_startup_defs.h"\n')
    for name in did_set:
        code += f'__attribute__((weak)) const char *{name}(optset_T *a){{(void)a;return NULL;}}\n'
    for name in expand:
        code += (f'__attribute__((weak)) int {name}(optexpand_T *a,int *n,char ***m)'
                 '{(void)a;(void)n;(void)m;return 0;}\n')
    code += '#define options expected_options\n#include "options.generated.h"\n#undef options\n'
    code += ('static int bad;\n'
             '#define FAIL(...) do{fprintf(stderr,__VA_ARGS__);fputc(10,stderr);bad++;}while(0)\n'
             '#define SAME(H,E,F) if(memcmp(&(H).F,&(E).F,sizeof((H).F)))FAIL("%s.%s differs",#H,#F)\n'
             '#define STR(H,E,F) if(((H).F==NULL)!=((E).F==NULL)||((H).F&&strcmp((H).F,(E).F)))'
             'FAIL("%s.%s: %s != %s",#H,#F,(H).F?(H).F:"NULL",(E).F?(E).F:"NULL")\n')
    # Static arrays of option.c the host tables point to (compiled as the C expectations).
    for pattern in (r'static int p_bin_dep_opts\[\] = \{.*?\};', r'static int p_paste_dep_opts\[\] = \{.*?\};',
                    r'static const int reovim_startup_indices\[\]=\{.*?\};',
                    r'static const size_t reovim_startup_sentinels\[\]=\{.*?\};'):
        code += re.search(pattern, source, re.S)[0] + '\n'
    code += 'int main(void){\n'
    code += ('const ReovimDependentOptionField *bin=reovim_dependent_option_fields(0),'
             '*paste=reovim_dependent_option_fields(1);\n')
    for name, expr in STATICS.items():
        code += f'#define {name} {expr}\n'
    # options[]
    code += f'''
const vimoption_T *table=reovim_option_lifecycle_host.table;
if(reovim_option_lifecycle_host.stride!=sizeof(vimoption_T))FAIL("stride %zu",reovim_option_lifecycle_host.stride);
if(ARRAY_SIZE(expected_options)!=kOptCount)FAIL("expected_options has %zu entries",ARRAY_SIZE(expected_options));
for(size_t i=0;i<ARRAY_SIZE(expected_options);i++){{
 const vimoption_T *r=&table[i],*e=&expected_options[i];
 STR(*r,*e,fullname);STR(*r,*e,shortname);SAME(*r,*e,flags);SAME(*r,*e,type);SAME(*r,*e,scope_flags);
 SAME(*r,*e,flags_var);SAME(*r,*e,scope_idx);SAME(*r,*e,immutable);SAME(*r,*e,values);SAME(*r,*e,values_len);
 SAME(*r,*e,opt_did_set_cb);SAME(*r,*e,opt_expand_cb);SAME(*r,*e,def_val.type);
 if(e->var==&e->def_val.data){{if(r->var!=&r->def_val.data)FAIL("options[%zu] (%s).var is not its default",i,e->fullname);}}
 else SAME(*r,*e,var);
 if(e->def_val.type==kOptValTypeString){{
  if(r->def_val.data.string.size!=e->def_val.data.string.size||memcmp(r->def_val.data.string.data,e->def_val.data.string.data,e->def_val.data.string.size+1))
   FAIL("options[%zu] (%s) default %s != %s",i,e->fullname,r->def_val.data.string.data,e->def_val.data.string.data);
 }} else if(e->def_val.type==kOptValTypeBoolean)SAME(*r,*e,def_val.data.boolean);
 else SAME(*r,*e,def_val.data.number);
 SAME(*r,*e,script_ctx);
 if(bad)FAIL("in options[%zu] (%s)",i,e->fullname?e->fullname:"?");
 if(bad)break;
}}
'''
    fields = 0
    for name, (kind, header) in HOSTS.items():
        body, designators = host_initializer(source, name, kind)
        members = struct_fields(kind, header)
        assert set(designators) <= set(members), set(designators) - set(members)
        body = re.sub(r'\.table=options,', '.table=(void *)table,', body)
        for static, target in FORWARDED.items():
            body = re.sub(r'\b' + static + r'\b', target, body)
        arrays = {'indices': ('reovim_startup_indices', 11), 'buffer_sentinels': ('reovim_startup_sentinels', 3)}
        if name == 'reovim_option_startup_host':
            body = body.replace('.clear_strings=reovim_startup_clear_strings,', '')
            body = body.replace('.runtime_log=reovim_startup_runtime_log,', '')
            body = body.replace('.spell_chartab=reovim_spell_table_init_direct,', '')
            body = body.replace('.save_file_format=reovim_startup_save_file_format,', '')
            for field, (array, _) in arrays.items():
                body = body.replace(f'.{field}={array},', '')
        code += f'{{ const {kind} e={{{body}\n}};\n'
        for field in members:
            fields += 1
            if field in ('separator', 'temporary'):
                code += f'STR({name},e,{field});\n'
            elif name == 'reovim_option_startup_host' and field in arrays:
                array, count = arrays[field]
                code += (f'for(int i=0;i<{count};i++)if({name}.{field}[i]!={array}[i])'
                         f'FAIL("{name}.{field}[%d]",i);\n')
            elif field == 'clear_strings':
                code += ('{char **want[]={&fenc_default,&p_term,&p_ttytype};for(int i=0;i<3;i++)'
                         f'if({name}.clear_strings[i]!=want[i])FAIL("{name}.clear_strings[%d]",i);}}\n')
            elif field in ('runtime_log', 'spell_chartab', 'save_file_format'):
                code += f'if(!{name}.{field})FAIL("{name}.{field} is NULL");\n'
            else:
                code += f'SAME({name},e,{field});\n'
        code += '}\n'
    # Dependent options, index lists, completion state.
    dep = re.search(r'#define REOVIM_DEP.*?\n(.*?)#undef REOVIM_DEP', source, re.S)[0]
    code += dep.replace('static const ReovimDependentOptionField binary[]',
                        'const ReovimDependentOptionField ebin[]').replace(
        'static const ReovimDependentOptionField paste[]', 'const ReovimDependentOptionField epaste[]')
    code += '''
for(int i=0;i<4;i++){SAME(bin[i],ebin[i],value);SAME(bin[i],ebin[i],saved);SAME(bin[i],ebin[i],size);SAME(bin[i],ebin[i],global);}
for(int i=0;i<5;i++){SAME(paste[i],epaste[i],value);SAME(paste[i],epaste[i],saved);SAME(paste[i],epaste[i],size);SAME(paste[i],epaste[i],global);}
{const void *s[]={bin[0].saved_global,bin[1].saved_global,bin[2].saved_global,bin[3].saved_global,paste[0].saved_global,
 paste[1].saved_global,paste[2].saved_global,paste[3].saved_global,paste[4].saved_global,reovim_paste_strings(1),
 reovim_option_terminal_name(0),reovim_option_terminal_name(1)};
 for(int i=0;i<12;i++){if(!s[i])FAIL("static %d is NULL",i);for(int j=0;j<i;j++)if(s[i]==s[j])FAIL("statics %d and %d alias",i,j);}}
if(reovim_paste_strings(0)!=&p_vsts)FAIL("reovim_paste_strings(0)");
{int *r=reovim_dependent_option_indices(0);for(size_t i=0;i<ARRAY_SIZE(p_bin_dep_opts);i++)if(r[i]!=p_bin_dep_opts[i])FAIL("p_bin_dep_opts[%zu]",i);}
{int *r=reovim_dependent_option_indices(1);for(size_t i=0;i<ARRAY_SIZE(p_paste_dep_opts);i++)if(r[i]!=p_paste_dep_opts[i])FAIL("p_paste_dep_opts[%zu]",i);}
{const ReovimOptionCompletionState *s=reovim_option_completion_state();
 if(*s->index!=kOptInvalid||*s->start_column||*s->flags||*s->append||memcmp(s->name,"t_\\0\\0\\0",5))FAIL("completion state");}
'''
    ops = re.search(r'static const ReovimBufferOptionOperation operations\[\]=\{.*?\n \};', source, re.S)[0]
    code += ops.replace('static const ReovimBufferOptionOperation operations[]',
                        'const ReovimBufferOptionOperation eops[]') + '\n'
    code += '''
{size_t n=0;const ReovimBufferOptionOperation *r=reovim_buffer_option_operations(&n);
 if(n!=ARRAY_SIZE(eops))FAIL("operations: %zu != %zu",n,ARRAY_SIZE(eops));
 else for(size_t i=0,before=bad;i<n;i++){SAME(r[i],eops[i],kind);SAME(r[i],eops[i],index);SAME(r[i],eops[i],offset);
  SAME(r[i],eops[i],size);SAME(r[i],eops[i],source);SAME(r[i],eops[i],constant);if(bad>before){FAIL("in operations[%zu]",i);break;}}}
if(!bad)printf("retired option tables matched: %zu options\\n",ARRAY_SIZE(expected_options));
return bad!=0;}
'''
    return code, fields, len(did_set) + len(expand)


def exported_functions():
    header = ROOT / 'build/reovim/include/option.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
local r = {}
local function add(v) r[#r + 1] = v end
local function try(cmd)
  local ok, err = pcall(vim.cmd, cmd)
  return ok and 'ok' or tostring(err):gsub('^.-(E%d+)', '%1')
end
local info = vim.api.nvim_get_all_options_info()
local names = vim.tbl_keys(info)
table.sort(names)
for _, name in ipairs(names) do
  if name ~= 'runtimepath' and name ~= 'packpath' then
    add({ name, info[name], vim.api.nvim_get_option_value(name, {}) })
  end
end
add(vim.fn.getcompletion('set ', 'cmdline'))
add(vim.fn.getcompletion('set no', 'cmdline'))
add(vim.fn.getcompletion('set fo=', 'cmdline'))
add(vim.fn.getcompletion('setlocal ts', 'cmdline'))
vim.cmd('enew')
local events = {}
vim.api.nvim_create_autocmd('OptionSet', { pattern = '*', callback = function(a)
  events[#events + 1] = { a.match, vim.v.option_old, vim.v.option_new, vim.v.option_type, vim.v.option_command }
end })
for _, cmd in ipairs({
  'set ts=3 sw=0 sts=-1', 'set tw=40 wm=2 et ai', 'set paste', 'set paste?', 'set nopaste',
  'set binary', 'set nobinary', 'set fo+=ro', 'set fo-=c', 'set fo^=n', 'set cpo-=a',
  'set isk+=-', 'set isk-=_', 'setlocal sw=5', 'setglobal sw=7', 'set sw<', 'set invnu',
  'set nu!', 'set ts&', 'set ts&vim', 'set all&', 'set ww=b,s,<', 'set ve=all', 'set ve=block,onemore',
  'set nosuchoption', 'set ts=x', 'set ts=-1', 'set sw', 'set ff=bogus', 'set ul=-1', 'set ul<',
  'set t_xx=abc', 'set t_Co', 'set wc=<Tab>', 'set wc=^Z', 'set cedit=<C-F>', 'set scl=yes:2',
  'set lcs=tab:>-,trail:~', 'set fcs=eob:x', 'set shm+=I', 'set hl=8:SpecialKey', 'set bkc=yes,auto',
  'set report=0', 'set modeline modelines=3', 'set fdm=marker fdl=2', 'set winhl=Normal:Visual',
  'set lisp lw+=foo', 'set spell spl=en', 'set nospell', 'set cmdheight=2', 'set ch=1',
}) do
  add({ cmd, try(cmd), vim.bo.ts, vim.bo.sw, vim.bo.sts, vim.bo.tw, vim.bo.wm, vim.bo.et, vim.bo.ai, vim.o.paste, vim.bo.bin, vim.bo.fo, vim.o.cpo, vim.bo.isk, vim.wo.nu, vim.o.ve, vim.o.wc, vim.o.ul })
end
add(events)
add(vim.api.nvim_exec2('set', { output = true }).output)
add(vim.api.nvim_exec2('setlocal', { output = true }).output)
add(vim.api.nvim_exec2('verbose set ts?', { output = true }).output)
local file = vim.env.OPT_DIR .. '/mkvimrc.vim'
vim.cmd('mkvimrc! ' .. file)
add(vim.fn.readfile(file))
vim.fn.writefile({ vim.json.encode(r) }, vim.env.OPT_OUT)
'''


def scratch_env(directory):
    env = {k: v for k, v in os.environ.items() if not k.startswith(('NVIM', 'VIM', 'XDG_'))}
    for name in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME'):
        env[name] = str(directory / 'home')
    env['VIMRUNTIME'] = str(ROOT / 'upstream/neovim/runtime')
    return env


def run_script():
    (OUT / 'options.lua').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        (directory / 'home').mkdir(parents=True, exist_ok=True)
        env = dict(scratch_env(directory), OPT_OUT=str(directory / 'out.json'), OPT_DIR=str(directory))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-i', 'NONE', '-c',
                        'luafile ' + str(OUT / 'options.lua'), '-c', 'qa!'],
                       env=env, check=True, timeout=120, capture_output=True, cwd=str(directory))
        text = (directory / 'out.json').read_text().replace(str(directory), 'DIR')
        results[name] = json.loads(text)
    assert results['rust'] == results['c'], [
        (i, a, b) for i, (a, b) in enumerate(zip(results['rust'], results['c'])) if a != b][:5]
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('option.c.o')), 'option.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('option.c.o')), 'build/baseline lost option.c.o'
    source = on_source()
    defined = defined_symbols()
    functions = [f for f in exported_functions() if f not in DEAD and f != 'free_all_options']
    assert len(functions) == 105, len(functions)
    did_set, _ = callback_names()
    statics = sorted(set(did_set) & set(re.findall(r'^static const char \*(did_set_\w+)\(', source, re.M))
                     - {'did_set_shellslash'})  # BACKSLASH_IN_FILENAME (Windows) only
    assert len(statics) == 48, len(statics)
    missing = [f for f in functions + statics + ['p_vfile', *HOSTS] if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    dead = sorted(DEAD & defined)
    assert not dead, f'dead option.c getters exported: {dead}'
    code, fields, callbacks = driver(source)
    c_file, binary = OUT / 'tables.c', OUT / 'tables'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-D_GNU_SOURCE',
             '-DUTF8PROC_STATIC', '-I/opt/homebrew/include', '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    checks = run_script()
    report = {'retired': ['option.c'], 'functions': len(functions), 'static_callbacks': len(statics),
              'host_fields': fields, 'table_callbacks': callbacks,
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()
