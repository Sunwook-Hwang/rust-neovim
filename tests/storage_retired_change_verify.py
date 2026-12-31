"""Verify the change.c retirement under REOVIM_RUST_CORE.

(a) change.c.o is absent from build/reovim and present in build/baseline;
(b) the three remaining Rust-exported storage change host statics hold, field by field, exactly
    the values of the original positional C initializers (parsed from the
    REOVIM_RUST_CORE branch of change.c still on disk, field names from the C headers):
    scalars against the C expression, pointers against the C object/function address.
    Fields that named a `static` callback of change.c (now a private Rust function)
    are checked to be non-null and distinct from every other function in the tables;
(c) every non-static function of the ON build of change.c is defined by
    libreovim_core.a.

The bridge-header removals (PRs #381/#392) deleted nvim/reovim_storage_{change,view}_defs.h,
dropped `reovim_storage_common_host` from the Rust core (checked absent) and reduced
`reovim_storage_open_host` to a one-byte address placeholder (checked present); neither has
fields left to compare. `STORAGE_HOST_TYPES` is the last definition of the three remaining
host types from the deleted headers (still the layout of the Rust hosts), with pointers to
other host types spelled `const void *`.
"""
from pathlib import Path
import json
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / 'upstream/neovim/src/nvim'
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/storage-retired-change'
STORAGE_HOST_TYPES = '''struct ReovimStorageViewHost;
typedef struct ReovimStorageChangeHost {
 const struct ReovimStorageViewHost *views;
 const void *options;size_t comments;
 const void *memline;const void *lifecycle;const void *buffer;const void *window;const void *mbyte;const void *allocation;
 size_t invalid,format,eof,bomb,start_format,start_eof,start_eol,start_bomb,start_encoding;
 bool *redraw_tab,*title;const int *splice_pending,*delcombine,*restart;unsigned onemore;
 void (*status)(buf_T *);
 void (*splice_cols)(buf_T *,int,colnr_T,colnr_T,colnr_T,ExtmarkOp);
 void (*mark_adjust)(linenr_T,linenr_T,linenr_T,linenr_T,ExtmarkOp);
 void (*extmark_adjust)(buf_T *,linenr_T,linenr_T,linenr_T,linenr_T,ExtmarkOp);
 bool (*compose)(const char *,const char *,GraphemeState *);
 int (*force_column)(colnr_T),(*visual_column)(void);
 void (*adjust_cursor)(void);unsigned (*virtual_flags)(win_T *);
 void (*cursor_line)(win_T *);const struct ReovimStorageUndoHost *undo;
 void (*invalid_count)(colnr_T);
 const int *state;size_t list;int replace_flag,virtual_replace_flag,insert_flag;
 const int *showmatch,*rightleft,*silent;char **cpo;
 void (*virtual_column)(win_T *,pos_T *,colnr_T *,colnr_T *,colnr_T *);
 int (*character_cells)(win_T *,char *,colnr_T);
 void (*push_null)(void),(*push_replaced)(char *,size_t);
 bool (*completion_active)(void);void (*match_character)(int);
} ReovimStorageChangeHost;
extern const ReovimStorageChangeHost reovim_storage_change_host;
typedef struct {
 const ReovimStorageChangeHost *change;size_t readonly_lock;const bool *autocmd_busy;const int *rows;int *message_row,*message_column;
 bool *redraw_command;int *message_scroll;const bool *silent_mode;const int *error_silent;const bool *assertion;bool *highlight_match;
 void (*readonly_event)(buf_T *),(*start)(void),(*warning)(void),(*clear)(void);
 bool (*end)(void),(*active)(void);void (*delay)(uint64_t,bool);int (*show_mode)(void);bool (*external_messages)(void);void (*wait_return)(int);
} ReovimStorageNotifyHost;
extern const ReovimStorageNotifyHost reovim_storage_notify_host;
typedef struct ReovimStorageViewHost {
 const ReovimStorageChangeHost *change;const void *updates;
 size_t marktree,tree_keys,modified,top,bottom,extra;int valid_code;
 uint32_t (*metadata)(buf_T *,int);int (*find_entry)(win_T *,linenr_T);
 void (*changed_above)(win_T *),(*changed_before)(win_T *),(*invalidate_bottom)(win_T *),(*approximate_bottom)(win_T *);
 void (*common)(buf_T *,linenr_T,colnr_T,linenr_T,linenr_T);
 bool (*spell)(win_T *);void (*redraw)(win_T *,int);linenr_T (*diff_line)(linenr_T,win_T *);int (*diff_internal)(void);
} ReovimStorageViewHost;
extern const ReovimStorageViewHost reovim_storage_view_host;
'''
HOSTS = (
    ('ReovimStorageChangeHost', 'reovim_storage_change_host'),
    ('ReovimStorageViewHost', 'reovim_storage_view_host'),
    ('ReovimStorageNotifyHost', 'reovim_storage_notify_host'),
)
PLACEHOLDER_HOSTS = ['reovim_storage_open_host']
RETIRED_HOSTS = ['reovim_storage_common_host']
EXPECTED_FUNCTIONS = 30


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'change.c')],
                          check=True, capture_output=True, text=True).stdout


def split_top(text, sep=','):
    parts, depth, cur = [], 0, ''
    for c in text:
        if c in '({':
            depth += 1
        elif c in ')}':
            depth -= 1
        if c == sep and depth == 0:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += c
    if cur.strip():
        parts.append(cur.strip())
    return parts


def field_names(kind, header):
    m = re.search(r'typedef struct(?: \w+)? \{([^}]*)\} ' + kind + ';', header)
    assert m, kind
    names = []
    for decl in split_top(m[1], ';'):
        for piece in split_top(decl):
            f = re.search(r'\(\*\s*(\w+)\)', piece)
            names.append(f[1] if f else re.findall(r'\w+', piece)[-1])
    return names


def is_pointer(value):
    return value.startswith('&') or (re.fullmatch(r'[A-Za-z_]\w*', value) is not None
                                     and re.fullmatch(r'[A-Z0-9_]+|k[A-Z]\w*', value) is None)


def initializers(source):
    header = STORAGE_HOST_TYPES
    statics = set(re.findall(r'^static [^(]*?\**(\w+)\(', source, re.M))
    hosts = []
    for kind, symbol in HOSTS:
        m = re.search(r'const ' + kind + ' ' + symbol + r'\s*=\s*\{(.*?)\n\};', source, re.S)
        assert m, symbol
        values, names = split_top(m[1]), field_names(kind, header)
        assert len(values) == len(names), (kind, len(values), len(names))
        hosts.append((symbol, list(zip(names, values))))
    return hosts, statics


def exported_functions():
    header = ROOT / 'build/reovim/include/change.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


def driver(source, defined, undeclared):
    hosts, statics = initializers(source)
    checks, dummies, helpers, counts = [], [], [], {'scalar': 0, 'pointer': 0, 'helper': 0}
    for symbol, fields in hosts:
        for field, value in fields:
            if not is_pointer(value):
                counts['scalar'] += 1
                checks.append(f'CK({symbol},{field},{value})')
            elif value in statics:
                counts['helper'] += 1
                helpers.append(f'(const void *){symbol}.{field}')
                checks.append(f'CN({symbol},{field})')
            else:
                counts['pointer'] += 1
                target = re.match(r'&?(\w+)', value)[1]
                if target not in defined and target not in dummies \
                        and not target.startswith('reovim_storage_'):
                    dummies.append(target)
                checks.append(f'CP({symbol},{field},{value})')
    includes = sorted({l for l in source.splitlines()
                       if l.startswith('#include') and 'generated' not in l
                       and ('"' not in l or (NATIVE.parent / l.split('"')[1]).exists())})
    code = '\n'.join(includes) + '\n#include <stdio.h>\n' + STORAGE_HOST_TYPES
    # Hosts named by the initializers whose declarations went with the deleted headers.
    code += ''.join(f'extern const char {n};\n' for n in sorted(undeclared))
    code += '\n'.join(f'__typeof__({d}) {d};' for d in dummies) + '\n'
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((long long)(H).F!=(long long)(E))'
             '{fprintf(stderr,"%s.%s: %lld != %s = %lld\\n",#H,#F,(long long)(H).F,#E,'
             '(long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             '#define CN(H,F) if(!(H).F){fprintf(stderr,"%s.%s is NULL\\n",#H,#F);bad++;}\n'
             'int main(void){\n')
    code += '\n'.join(checks) + '\n'
    # Every function pointer of the five tables: helpers must not alias any other entry.
    every = []
    for symbol, fields in hosts:
        every += [f'(const void *){symbol}.{f}' for f, v in fields if is_pointer(v)
                  and not v.startswith('&')]
    code += 'const void *helpers[]={' + ','.join(helpers) + '};\n'
    code += 'const void *every[]={' + ','.join(every) + '};\n'
    code += ('for(size_t i=0;i<sizeof helpers/sizeof *helpers;i++){int n=0;'
             'for(size_t j=0;j<sizeof every/sizeof *every;j++)n+=every[j]==helpers[i];'
             'if(n!=1){fprintf(stderr,"helper %zu aliases %d entries\\n",i,n);bad++;}}\n'
             'if(!bad)puts("retired change.c host values matched");return bad!=0;}\n')
    return code, counts


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    retired = list((ROOT / 'build/reovim').rglob('change.c.o'))
    assert not retired, f'change.c is still compiled: {retired}'
    assert list((ROOT / 'build/baseline').rglob('change.c.o')), 'build/baseline lost change.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == EXPECTED_FUNCTIONS, functions
    missing = [f for f in functions + [h for _, h in HOSTS] + PLACEHOLDER_HOSTS
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [h for h in RETIRED_HOSTS if h in defined]
    assert not revived, f'retired hosts defined again: {revived}'
    source = on_source()
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src']]
    undeclared = set()
    for _ in range(4):
        code, counts = driver(source, defined, undeclared)
        c_file.write_text(code)
        res = subprocess.run(flags + ['-ferror-limit=0', '-fsyntax-only', str(c_file)],
                             capture_output=True, text=True)
        missing = set(re.findall(r"undeclared identifier '(reovim_\w+_host)'", res.stderr))
        if res.returncode == 0 or not missing - undeclared:
            break
        undeclared |= missing
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    report = {'retired': ['change.c'], 'functions': len(functions),
              'scalar_fields': counts['scalar'], 'pointer_fields': counts['pointer'],
              'ported_static_callbacks': counts['helper']}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()
