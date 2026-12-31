#!/usr/bin/env python3
"""Every command that makes missing directories does what nvim 0.12.6 does, messages included.

mkdir(..., 'p'), :write ++p, 'backupdir', 'undodir', the ShaDa file and the default 'spellfile' share
one routine. Each case runs in a fresh tree on both editors; messages, results and the tree are compared.
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

LONG = 'n' * 300
CASES = {
    'nested': "echo mkdir('a/b/c', 'p') isdirectory('a/b/c')",
    'trailing separators': "echo mkdir('a/b//', 'p') mkdir('a/b//', 'p')",
    'existing': "echo mkdir('ro', 'p')",
    'empty name': "echo mkdir('', 'p')",
    'below a file': "echo mkdir('file/x/y', 'p')",
    'not allowed': "echo mkdir('ro/x/y', 'p')",
    'name too long': f"echo mkdir('{LONG}/x', 'p')",
    'invalid UTF-8 name': r'''echo mkdir("file/\xff\xfe/z", 'p')''',
    'permissions': "echo mkdir('p/q', 'p', 0o700) getfperm('p') getfperm('p/q')",
    'deferred delete': "function! F()\ncall mkdir('d/e', 'pR')\necho isdirectory('d/e')\nendfunction\n"
                       "call F()\necho isdirectory('d')",
    'deferred below existing': "function! F()\ncall mkdir('w/e/f', 'pD')\necho isdirectory('w/e/f')\n"
                               "endfunction\ncall F()\necho isdirectory('w') isdirectory('w/e')",
    'write ++p': "write ++p n/m/out.txt",
    'write ++p here': "write ++p out.txt",
    'write ++p below a file': "write ++p file/m/out.txt",
    'write ++p not allowed': "write ++p ro/m/out.txt",
    'write ++p directory name': "write ++p n/m/",
    'backupdir': "set backup backupdir=bk/a\nedit! file\ncall setline(1, 'x')\nwrite",
    'backupdir not allowed': "set backup backupdir=ro/a/b\nedit! file\ncall setline(1, 'x')\nwrite!",
    'undodir': "set undofile undodir=ud/a\nedit! file\ncall setline(1, 'x')\nwrite",
    'undodir not allowed': "set undofile undodir=ro/a/b\nedit! file\ncall setline(1, 'x')\nwrite!",
    'shada': "wshada sh/a/main.shada",
    'shada not allowed': "wshada ro/a/main.shada",
    'shada below a file': "wshada! file/a/main.shada",
}


def run(editor, body, root):
    work = root / 'work'
    for name in ('ro', 'w', 'home'):
        (work / name).mkdir(parents=True)
    (work / 'file').write_text('text\n')
    (work / 'ro').chmod(0o555)
    lines = ''.join(f'  {line}\n' for line in body.splitlines())
    (root / 'case.vim').write_text(
        f"redir! > {root}/out\ntry\n{lines}catch\n  echo v:exception\nendtry\nredir END\nqall!\n")
    env = editor_env(editor, work / 'home')
    done = subprocess.run([str(editor), '--headless', '-n', '--clean', '-S', str(root / 'case.vim')],
                          cwd=work, env=env, capture_output=True, timeout=60)
    (work / 'ro').chmod(0o755)
    tree = sorted(str(p.relative_to(work)).replace(str(work).replace('/', '%'), '')
                  for p in work.rglob('*') if 'home' not in p.parts[len(work.parts):len(work.parts) + 1])
    text = (root / 'out').read_bytes().replace(os.fsencode(str(root)), b'ROOT')
    return done.returncode, text, tree


def main():
    if os.geteuid() == 0:
        print('SKIP: root may write anywhere')
        return
    binary = Path(sys.argv[1]).resolve()
    failed = 0
    for name, body in CASES.items():
        results = []
        for editor in (pinned_nvim(), binary):
            with tempfile.TemporaryDirectory() as tmp:
                results.append(run(editor, body, Path(tmp).resolve()))
        if results[0] != results[1]:
            failed += 1
            print(f'FAIL {name}:\n  nvim {results[0]}\n  rvim {results[1]}')
    assert not failed, f'{failed} of {len(CASES)} cases differ'
    print(f'ok: {len(CASES)} cases')


if __name__ == '__main__':
    main()
