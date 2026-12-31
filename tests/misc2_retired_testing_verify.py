"""Verify testing.c retirement under REOVIM_RUST_CORE (misc2 batch 6, group x2).

(a) testing.c.o is absent from build/reovim and present in build/baseline.
(c) Every function testing.c exported is defined by libreovim_core.a; the retired host
    tables and callback list are not.
(d) An assert_*() script gives the same v:errors in the Rust-core editor and the C
    baseline.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_testing_defs.h and dropped
`reovim_testing_host`, `reovim_testing_fails_host` and `reovim_testing_native_callbacks`
from the Rust core: the ports now call each other directly, so there are no host fields or
callback addresses left to compare with the C initializers. Their behaviour is covered by
the editor comparison in (d).
"""
from pathlib import Path
import json
import os
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/misc2-retired-testing'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
RETIRED = ['reovim_testing_host', 'reovim_testing_fails_host',
           'reovim_testing_native_callbacks']
def exported_functions():
    header = ROOT / 'build/reovim/include/testing.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
call assert_equal(1, 2)
call assert_notequal(1, 1, 'm')
call assert_fails('call foo()', 'E999')
call assert_fails('echo 1', 'E1')
call assert_inrange(1, 2, 3)
call assert_inrange(1.0, 2.0, 3.5)
call assert_equal({'a': 1, 'b': 2, 'c': 3}, {'a': 1, 'b': 3, 'c': 3})
call assert_equal({'a': 1, 'b': 2}, {'a': 1, 'c': 3})
call assert_equal(repeat('x', 30) . "\t\x01\x7f\\\e\b\f\r\né", 'y')
call assert_exception('x')
try | throw 'abc' | catch | call assert_exception('xyz') | endtry
call assert_equalfile('/nonexistent/reovim-a', '/nonexistent/reovim-b')
call writefile(['abc', 'def'], $TESTING_OUT . '/f1')
call writefile(['abc', 'dxf'], $TESTING_OUT . '/f2')
call writefile(['abc'], $TESTING_OUT . '/f3')
call assert_equalfile($TESTING_OUT . '/f1', $TESTING_OUT . '/f2', 'mm')
call assert_equalfile($TESTING_OUT . '/f1', $TESTING_OUT . '/f3')
call assert_equalfile($TESTING_OUT . '/f3', $TESTING_OUT . '/f1')
call assert_equalfile($TESTING_OUT . '/f1', $TESTING_OUT . '/nonexistent')
let v:errmsg = '' | silent! call assert_fails('call foo()', 3) | call add(v:errors, 'ERR ' . v:errmsg)
let v:errmsg = '' | silent! call assert_fails('call foo()', ['a'], 'm', 'x') | call add(v:errors, 'ERR ' . v:errmsg)
let v:errmsg = '' | silent! call assert_fails('call foo()', 'E117', 'm', 1, 2) | call add(v:errors, 'ERR ' . v:errmsg)
let v:errmsg = '' | silent! call assert_fails('call foo()', ['a', 'b', 'c']) | call add(v:errors, 'ERR ' . v:errmsg)
let v:errmsg = '' | silent! call assert_fails('call foo()', []) | call add(v:errors, 'ERR ' . v:errmsg)
call assert_fails('call foo()', ['E117', 'E9'])
call assert_fails('call foo()', ['E9', 'E117'])
call assert_fails('call foo()', 'E117', 'm', 99)
call assert_fails('call foo()', 'E117', 'm', -1, 'nomatch')
call assert_match('^a', 'ba') | call assert_notmatch('a', 'ba')
call assert_true(0) | call assert_false(1) | call assert_true(v:false) | call assert_report('rep')
call assert_beeps('echo 1') | call assert_nobeep('normal! 0h')
call assert_inrange(5, 1, 3, 'x')
let v:errmsg = '' | silent! call test_garbagecollect_now() | call add(v:errors, 'ERR ' . v:errmsg)
let v:testing = 1 | call test_garbagecollect_now() | call test_write_list_log('x')
call add(v:errors, string([assert_equal(1, 1), assert_true(1), assert_fails('call foo()')]))
call writefile(v:errors, $TESTING_OUT . '/out')
qa!
'''


def run_script():
    script = OUT / 'testing.vim'
    script.write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        (directory / 'out').unlink(missing_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), TESTING_OUT=str(directory),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        # -Es: silent Ex mode, so error messages never wait for a key.
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-Es', '-S', str(script)],
                       env=env, timeout=60, capture_output=True, stdin=subprocess.DEVNULL)
        results[name] = (directory / 'out').read_text().replace(str(directory), '<OUT>')
    assert results['rust'] == results['c'], [
        (a, b) for a, b in zip(results['rust'].splitlines(), results['c'].splitlines())
        if a != b]
    return len(results['c'].splitlines())


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('testing.c.o')), 'testing.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('testing.c.o')), 'build/baseline lost testing.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 15, len(functions)
    missing = [f for f in functions if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [f for f in RETIRED if f in defined]
    assert not revived, f'retired symbols defined again: {revived}'
    errors = run_script()
    report = {'retired': ['testing.c'], 'functions': len(functions),
              'retired_tables_absent': len(RETIRED), 'script_errors_compared': errors}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()
