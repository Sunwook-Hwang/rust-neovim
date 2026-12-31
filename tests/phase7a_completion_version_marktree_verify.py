"""Verify Phase 7A: completion/, version/ and marktree/ call Rust directly.

(a) No internal `extern "C"` block is left in `completion/**` (except `completion/retired.rs`,
    deferred to quadrant 1 z2), `version.rs` + `version/**` or `marktree.rs` + `marktree/**`.
(b) The callback fields the completion hosts used to carry are gone: `AttributeHost` has no
    `compare` / `error` / `address_count` / `buffer_flag`, `UserHost` has no
    `completion_count` / `custom` / `custom_list`, and `BoundaryHost` holds only `base` and
    `line`. The folded scalars are consts with the original C values.
(c) The retired layout harnesses (`tests/foundations_layout.{c,py}`, `tests/marktree_layout.py`,
    `tests/misc2_retired_usercmd_verify.py`) are gone and nothing in the Makefile runs them.
(d) If `build/reovim/bin/nvim` exists: user commands (define, list, -complete, -addr, -nargs,
    buffer-local, Lua callback, delete) and `:version` work headlessly.
"""
from pathlib import Path
import json
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
STORAGE_SRC = ROOT / 'crates/storage/src'


def scoped_files():
    for base in ('completion', 'version', 'marktree'):
        root = SRC if (SRC / f'{base}.rs').is_file() else STORAGE_SRC
        yield from (root / f'{base}.rs',)
        yield from sorted((root / base).rglob('*.rs'))


def struct_fields(path: Path, name: str) -> list[str]:
    text = path.read_text()
    m = re.search(r'pub struct ' + name + r'\s*\{([^}]*)\}', text, re.S)
    assert m, (path, name)
    return re.findall(r'pub\s+(\w+)\s*:', m.group(1))


def main() -> int:
    for path in scoped_files():
        if path == ROOT / 'crates/features/src/completion/retired.rs':
            continue
        text = path.read_text()
        assert not re.search(r'extern\s+"C(?:-unwind)?"\s*\{', text), f'extern block left in {path}'

    attributes = struct_fields(ROOT / 'crates/features/src/completion/attributes.rs', 'AttributeHost')
    for field in ('compare', 'error', 'address_count', 'buffer_flag'):
        assert field not in attributes, ('AttributeHost', field)
    user = struct_fields(ROOT / 'crates/features/src/completion/user.rs', 'UserHost')
    for field in ('completion_count', 'custom', 'custom_list'):
        assert field not in user, ('UserHost', field)
    assert struct_fields(ROOT / 'crates/features/src/completion/boundary.rs', 'BoundaryHost') == ['base', 'line']

    retired = (ROOT / 'crates/features/src/completion/user_context/usercmd_retired.rs').read_text()
    consts = {'EXPAND_USER_DEFINED': '30', 'EXPAND_USER_LIST': '31', 'UC_BUFFER': '1',
              'COMPLETION_COUNT': '64'}
    for name, value in consts.items():
        assert re.search(rf'const {name}: \w+ = {value};', retired), name
    assert 'pub(in crate::completion) const ADDRESS_COUNT: usize = 8;' in (
        ROOT / 'crates/features/src/completion/attributes.rs').read_text()

    makefile = (ROOT / 'Makefile').read_text()
    for harness in ('foundations_layout.c', 'foundations_layout.py', 'marktree_layout.py',
                    'misc2_retired_usercmd_verify.py'):
        assert not (ROOT / 'tests' / harness).exists(), harness
        assert harness not in makefile, harness

    nvim = ROOT / 'build/reovim/bin/nvim'
    checks = 'static (a)-(c)'
    if nvim.exists():
        script = r'''
command! -nargs=1 -complete=file -bang Foo let g:foo = <q-args> . '<bang>'
command! -buffer -range -addr=lines Bar let g:bar = <line1> . ':' . <line2>
lua vim.api.nvim_create_user_command('Baz', function(o) vim.g.baz = o.args end, {nargs = '?'})
Foo! x
1,1Bar
Baz hello
let g:list = execute('command Foo')
let g:compl = getcompletion('Fo', 'command')
let g:info = nvim_get_commands({})['Baz']
delcommand Foo
let g:gone = exists(':Foo')
let g:ver = execute('version')
let g:out = [g:foo, g:bar, g:baz, g:list =~# 'Foo' ? 'listed' : 'missing', index(g:compl, 'Foo') >= 0, g:info.nargs, g:gone, g:ver =~# 'NVIM v0.12' ? 'ver' : 'nover']
call writefile([json_encode(g:out)], $OUT)
qa!
'''
        out = ROOT / 'build/phase7a-verify'
        out.mkdir(parents=True, exist_ok=True)
        (out / 'probe.vim').write_text(script)
        env = {'OUT': str(out / 'result.json'), 'VIMRUNTIME': str(ROOT / 'upstream/neovim/runtime'),
               'PATH': '/usr/bin:/bin', 'HOME': str(out)}
        subprocess.run([str(nvim), '--headless', '-u', 'NONE', '-i', 'NONE', '-S', str(out / 'probe.vim')],
                       env=env, check=True, timeout=60, stdin=subprocess.DEVNULL)
        got = json.loads((out / 'result.json').read_text())
        expected = ['x!', '1:1', 'hello', 'listed', 1, '?', 0, 'ver']
        assert got == expected, got
        checks += ' + runtime (d)'
    print(f'phase7a completion/version/marktree verify: {checks} passed')
    return 0


if __name__ == '__main__':
    sys.exit(main())
