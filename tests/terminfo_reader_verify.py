#!/usr/bin/env python3
"""Verify the pure-Rust terminfo reader (crates/ui/src/terminfo/reader.rs).

1. Static: rvi no longer binds or links libunibilium (and a built nvim has no unibi_ symbols).
2. Differential, when libunibilium and a C compiler are installed: every compiled
   entry in the usual terminfo directories, truncated and byte-mutated copies of
   the fixtures, and a fixed list of names looked up through the live environment
   are dumped through libunibilium (tests/fixtures/terminfo/unibi_dump.c) and
   through the Rust reader (built standalone with `rustc --test`), and must match.
   The recorded fixtures and absolute capability ID map must also still agree
   with libunibilium.

`--record` refreshes tests/fixtures/terminfo/ from this machine's entries.
The recorded fixtures are checked without libunibilium by `cargo test`.
"""
import os
import random
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIX = ROOT / 'tests/fixtures/terminfo'
READER = ROOT / 'crates/ui/src/terminfo/reader.rs'
HOME_TI = Path.home() / '.terminfo'
DIRS = [Path(p) for p in ('/etc/terminfo', '/lib/terminfo', '/usr/share/terminfo', '/usr/lib/terminfo',
                          '/usr/local/share/terminfo', '/opt/homebrew/opt/ncurses/share/terminfo',
                          '/usr/local/opt/ncurses/share/terminfo')] + [HOME_TI]
NCURSES = '/opt/homebrew/opt/ncurses/share/terminfo'
# Fixture name -> source entry (first that exists) used by --record.
SOURCES = {
    'xterm-256color': [f'{NCURSES}/78/xterm-256color'],
    'screen-256color': [f'{NCURSES}/73/screen-256color'],
    'tmux-256color': [f'{NCURSES}/74/tmux-256color'],
    'alacritty': [f'{NCURSES}/61/alacritty'],
    'wezterm': [f'{NCURSES}/77/wezterm'],
    'vt100': ['/usr/share/terminfo/76/vt100'],
    'dumb': ['/usr/share/terminfo/64/dumb'],
    'xterm-direct': [f'{NCURSES}/78/xterm-direct'],
    'ghostty': [f'{NCURSES}/67/ghostty'],
    'legacy-xterm-256color': ['/usr/share/terminfo/78/xterm-256color'],
}
NAMES = ['xterm-256color', 'screen-256color', 'tmux-256color', 'alacritty', 'xterm-kitty', 'wezterm',
         'vt100', 'dumb', 'xterm-direct', 'ghostty', 'xterm', 'screen', 'linux', 'ansi', 'nsterm',
         'iTerm2.app', 'no-such-terminal', '.hidden', 'a/b']


def static_checks():
    assert not (ROOT / 'crates/core/src/ffi/unibilium.rs').exists(), 'ffi/unibilium.rs still present'
    assert 'unibilium' not in (ROOT / 'crates/core/src/ffi/mod.rs').read_text()
    assert '"unibilium"' not in (ROOT / 'crates/rvi/build.rs').read_text(), 'build.rs still links unibilium'
    assert 'unsafe' not in READER.read_text(), 'reader.rs must stay safe Rust'
    retired = (ROOT / 'crates/ui/src/terminfo/retired.rs').read_text()
    assert 'unibi_' not in retired, 'retired.rs still names unibi_* functions'
    binary = ROOT / 'build/reovim/bin/nvim'
    if binary.is_file() and shutil.which('nm'):
        syms = subprocess.run(['nm', str(binary)], capture_output=True, text=True).stdout
        assert 'unibi_' not in syms, f'{binary} still carries unibilium symbols'
    print('terminfo static checks: ok')


def find_unibilium():
    try:
        out = subprocess.run(['pkg-config', '--cflags', '--libs', 'unibilium'], capture_output=True,
                             text=True, check=True).stdout.split()
        return out
    except (OSError, subprocess.CalledProcessError):
        pass
    for prefix in ('/opt/homebrew/opt/unibilium', '/usr/local/opt/unibilium', '/usr/local', '/usr'):
        if (Path(prefix) / 'include/unibilium.h').exists():
            return [f'-I{prefix}/include', f'-L{prefix}/lib', '-lunibilium']
    return None


def run_dumper(dumper, args, cwd=None):
    out = []
    for i in range(0, len(args), 400):
        out.append(subprocess.run([str(dumper), *args[i:i + 400]], cwd=cwd, capture_output=True,
                                  text=True, check=True).stdout)
    return ''.join(out)


def absolute_ids_entry():
    """A compiled entry with a distinct value in every numeric and string slot."""
    names = b'absolute-ids\0'
    nums = range(1, 40)
    strings = [f'cap-{i:03}\0'.encode('ascii') for i in range(414)]
    table = b''.join(strings)
    offsets = [i * len(strings[0]) for i in range(len(strings))]
    header = struct.pack('<6H', 0o432, len(names), 0, len(nums), len(strings), len(table))
    slots = struct.pack(f'<{len(nums) + len(offsets)}h', *nums, *offsets)
    return header + names + b'\0' * (len(names) % 2) + slots + table


def entries():
    seen, files = set(), []
    for d in DIRS:
        if not d.is_dir():
            continue
        for dirpath, _, names in os.walk(d):
            for n in sorted(names):
                p = Path(dirpath, n)
                real = p.resolve()
                if p.is_file() and real not in seen:
                    seen.add(real)
                    files.append(str(p))
    return files


def mutations(tmp):
    """Every truncation of two fixtures plus seeded byte flips of one with an ext section."""
    out = []
    rng = random.Random(737)
    for name in ('vt100', 'xterm-direct'):
        data = (FIX / name).read_bytes()
        for n in range(len(data) + 1):
            out.append((f'{name}.trunc{n}', data[:n]))
    data = (FIX / 'xterm-256color').read_bytes()
    for i in range(600):
        b = bytearray(data)
        for _ in range(rng.randint(1, 3)):
            b[rng.randrange(len(b))] = rng.choice([0, 1, 0x7f, 0x80, 0xfe, 0xff, rng.randrange(256)])
        out.append((f'xterm-256color.mut{i}', bytes(b)))
    paths = []
    for label, data in out:
        p = tmp / label
        p.write_bytes(data)
        paths.append(str(p))
    return paths


def main():
    # The installed libunibilium has its own built-in directories; the reader has nvim's
    # (tests/tui_terminfo_matrix_parity.py checks those). Look the names up in one explicit list.
    os.environ['TERMINFO_DIRS'] = f'{NCURSES}:/usr/share/terminfo'
    record = '--record' in sys.argv
    if not record:
        static_checks()
    flags = find_unibilium()
    if flags is None or shutil.which('cc') is None or shutil.which('rustc') is None:
        print('terminfo differential: skipped (libunibilium, cc or rustc not available)')
        return
    with tempfile.TemporaryDirectory() as t:
        tmp = Path(t)
        dumper = tmp / 'unibi_dump'
        subprocess.run(['cc', '-O1', '-o', str(dumper), str(FIX / 'unibi_dump.c'), *flags], check=True)
        ids_entry = FIX / 'absolute-ids'
        ids_map = FIX / 'absolute-ids.dump'
        if record:
            for name, sources in SOURCES.items():
                src = next((Path(s) for s in sources if Path(s).exists()), None)
                if src is not None:
                    shutil.copyfile(src, FIX / name)
            names = [n for n in SOURCES if (FIX / n).exists()]
            (FIX / 'unibilium.dump').write_text(run_dumper(dumper, names, cwd=FIX))
            ids_entry.write_bytes(absolute_ids_entry())
            ids_map.write_text(run_dumper(dumper, ['--ids', ids_entry]))
            print(f'recorded {len(names)} fixtures')
            return
        fixtures = [n for n in SOURCES if (FIX / n).exists()]
        assert run_dumper(dumper, fixtures, cwd=FIX) == (FIX / 'unibilium.dump').read_text(), \
            'recorded unibilium.dump is stale; rerun with --record'
        assert ids_entry.read_bytes() == absolute_ids_entry(), 'absolute-ids fixture is stale'
        ids_dump = run_dumper(dumper, ['--ids', ids_entry])
        assert ids_dump == ids_map.read_text(), 'absolute-ids.dump is stale; rerun with --record'
        print(f'terminfo absolute IDs: {len(ids_dump.splitlines())} capabilities match libunibilium')
        mut_dir = tmp / 'mut'
        mut_dir.mkdir()
        files, muts = entries(), mutations(mut_dir)
        dump = run_dumper(dumper, files + muts) + run_dumper(dumper, ['-t', *NAMES])
        dump_path = tmp / 'unibilium.dump'
        dump_path.write_text(dump)
        test_bin = tmp / 'reader_test'
        subprocess.run(['rustc', '--edition', '2024', '--test', '-O', '-A', 'dead_code', str(READER),
                        '-o', str(test_bin)], check=True)
        res = subprocess.run([str(test_bin), '--include-ignored', '--nocapture', '--test-threads', '1'],
                             env={**os.environ, 'RVI_TERMINFO_DUMP': str(dump_path)},
                             capture_output=True, text=True)
        if res.returncode != 0:
            sys.stdout.write(res.stdout[-6000:] + res.stderr[-3000:])
            sys.exit('terminfo differential: FAILED')
        count = res.stdout.split('terminfo differential: ')[1].split()[0]
        print(f'terminfo differential: {count} entries match unibilium ({len(files)} installed entries, {len(muts)} truncated/mutated, '
              f'{len(NAMES)} names via lookup)')


if __name__ == '__main__':
    main()
