"""Verify Phase 7E: startup/fileio/filesystem/paths/ex_eval/regex/terminfo/garray boundary.

(a) No `extern "C"` block remains in the scope files, except the Windows-only `psepc`
    anchor in `paths/file_search/mod.rs`. External C symbols come from `crate::ffi::*`.
(b) The temp-directory hosts are gone: `TempHost`, `TempHostInit`, `DirectoryHostInit`,
    and the dead `filesystem/directory.rs` (`DirectoryHost`).
(c) The terminfo tables are plain Rust statics (no `no_mangle`); the database is read by
    the pure-Rust `terminfo/reader.rs` (see tests/terminfo_reader_verify.py).
"""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
BASE_SRC = ROOT / 'crates/base/src'
UI_SRC = ROOT / 'crates/ui/src'
SCOPE = ['startup', 'fileio', 'filesystem', 'paths', 'ex_eval', 'regex', 'terminfo']
SCOPE_FILES = ['fileio.rs', 'filesystem.rs', 'paths.rs', 'ex_eval.rs', 'regex.rs',
               'terminfo.rs', 'garray.rs']
EXTERN = re.compile(r'(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}', re.S)
ALLOWED = {('paths/file_search/mod.rs', frozenset({'psepc', 'psepcN'}))}


def scope_files():
    for d in SCOPE:
        base = SRC / d if (SRC / d).is_dir() else UI_SRC / d
        yield from sorted(base.rglob('*.rs'))
    for f in SCOPE_FILES:
        for base in (SRC, BASE_SRC, UI_SRC):
            if (base / f).is_file():
                yield base / f
                break


def main():
    for path in scope_files():
        for base in (SRC, BASE_SRC, UI_SRC):
            if path.is_relative_to(base):
                rel = path.relative_to(base).as_posix()
                break
        if rel == 'startup/globals_retired.rs':
            continue
        for m in EXTERN.finditer(path.read_text()):
            names = frozenset(re.findall(r'\b(?:fn|static(?:\s+mut)?)\s+(\w+)', m.group(1)))
            assert (rel, names) in ALLOWED, f'{rel}: extern block {sorted(names)}'

    assert not (SRC / 'filesystem/directory.rs').exists(), 'filesystem/directory.rs is back'
    for rel in ('filesystem/tempdir.rs', 'fileio/retired.rs'):
        text = (SRC / rel).read_text()
        for name in ('TempHost', 'TempHostInit', 'DirectoryHostInit', 'DirectoryHost'):
            assert not re.search(r'\bstruct\s+%s\b' % name, text), f'{rel}: {name} is back'

    ti_path = SRC / 'terminfo/retired.rs'
    if not ti_path.is_file():
        ti_path = UI_SRC / 'terminfo/retired.rs'
    terminfo = ti_path.read_text()
    for name in ('reovim_ti_builtins', 'reovim_ti_cap_names', 'reovim_ti_key_names',
                 'reovim_ti_fkey_names', 'reovim_ti_database'):
        assert re.search(r'pub static %s\b' % name, terminfo), f'missing {name}'
        assert not re.search(r'no_mangle\)\]\s*pub static %s\b' % name, terminfo), name
    print('ok: phase 7E scope has no local extern blocks; temp/directory hosts retired')


if __name__ == '__main__':
    main()
