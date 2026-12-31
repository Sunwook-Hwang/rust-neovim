#!/usr/bin/env python3
"""Undo file names and what reading or writing an undo file says are those of nvim 0.12.6.

Each case runs in a fresh tree on both editors; messages, results, file names and permissions are
compared. The undo file name goes through 'undodir' parts, symbolic links and munged separators.
"""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

CHANGE = "edit! file\ncall setline(1, 'x')\n"
CASES = {
    'name beside the file': "set undodir=.\necho undofile('file') undofile('sub/f') undofile('sub/../f')",
    'name in a directory': "set undodir=ud\necho undofile('file')\nset undodir=ud///\necho undofile('sub/f')",
    'first usable directory': "set undodir=none,ud,.\necho undofile('file')\nset undodir=none,.\necho undofile('file')",
    'made for the last part': "set undodir=none,made\necho undofile('file') isdirectory('none') isdirectory('made')",
    'no usable directory': "set undodir=file\necho undofile('file')",
    'no directory at all': "set undodir=\necho undofile('file')",
    'empty name': "set undodir=.\necho undofile('') .. '|'",
    'multibyte name': "set undodir=ud\necho undofile('sub/é漢')",
    'link': "set undodir=.,ud\necho undofile('link') undofile('sub/chain')\nset undodir=ud\necho undofile('sub/chain')",
    'broken link': "set undodir=.\necho undofile('broken')",
    'endless link': "set undodir=.\necho undofile('loop')",
    'write and read': CHANGE + "1verbose wundo u1\nedit! other\ncall setline(1, 'x')\n1verbose rundo u1\n"
                      "1verbose wundo! u1",
    'wundo over another file': CHANGE + "wundo file\n1verbose wundo! file",
    'wundo nothing to undo': "edit! file\n1verbose wundo u1\necho filereadable('u1')",
    'wundo cannot open': CHANGE + "wundo none/u1",
    'wundo cannot read': CHANGE + "wundo secret",
    'rundo missing': "edit! file\nrundo none",
    'rundo not an undo file': "edit! file\nrundo file",
    'rundo version': CHANGE + "wundo u1\nlet b = readblob('u1')\nlet b[9] = 9\ncall writefile(b, 'u1')\nrundo u1",
    'rundo damaged': CHANGE + "wundo u1\ncall writefile(readblob('u1')[:60], 'u1')\nrundo u1",
    'rundo other text': CHANGE + "wundo u1\ncall setline(1, 'y')\nrundo u1",
    'undofile round trip': "set undofile undodir=ud\n" + CHANGE + "1verbose write\nbwipe!\n1verbose edit file\n"
                           "undo\necho getline(1)",
    'undofile without a directory': "set undofile undodir=file\n" + CHANGE + "1verbose write",
    'undofile through a link': "set undofile undodir=ud\nedit! link\ncall setline(1, 'x')\nwrite\n"
                               "echo readdir('ud')\nbwipe!\n1verbose edit link",
    'permissions': "set undofile undodir=ud\ncall setfperm('file', 'rw-r-----')\n" + CHANGE + "write\n"
                   "echo map(readdir('ud'), 'getfperm(\"ud/\" .. v:val)')",
    'summary': CHANGE + "call append(1, ['a', 'b'])\nundo\nredo\nundo\nundo 0\nundolist\nundo 9\nearlier 1f",
    'empty undo list': "new\nundolist",
}


def run(editor, body, root):
    work = root / 'work'
    for name in ('ud', 'sub', 'home'):
        (work / name).mkdir(parents=True)
    (work / 'file').write_text('text\n')
    (work / 'other').write_text('text\n')
    (work / 'secret').write_text('text\n')
    (work / 'secret').chmod(0)
    for link, target in {'link': 'file', 'sub/chain': '../link', 'broken': 'gone', 'loop': 'loop'}.items():
        (work / link).symlink_to(target)
    lines = ''.join(f'  try\n    {line}\n  catch\n    echo v:exception\n  endtry\n'
                    for line in body.splitlines())
    (root / 'case.vim').write_text(f"redir! > {root}/out\n{lines}redir END\nqall!\n")
    env = editor_env(editor, work / 'home')
    done = subprocess.run([str(editor), '--headless', '-n', '--clean', '-S', str(root / 'case.vim')],
                          cwd=work, env=env, capture_output=True, timeout=60)
    text = (root / 'out').read_bytes()
    for path in (str(root), str(root).replace('/', '%')):
        text = text.replace(os.fsencode(path), b'ROOT')
    return done.returncode, re.sub(rb'\d+ seconds? ago|\d\d:\d\d:\d\d', b'WHEN', text)


def main():
    if os.geteuid() == 0:
        print('SKIP: root may read anything')
        return
    binary = Path(sys.argv[1]).resolve()
    failed = 0
    for name, body in CASES.items():
        results = []
        for editor in (pinned_nvim(), binary):
            with tempfile.TemporaryDirectory() as tmp:
                results.append(run(editor, body, Path(tmp).resolve()))
        if '-v' in sys.argv:
            print(name, results[0])
        if results[0] != results[1]:
            failed += 1
            print(f'FAIL {name}:\n  nvim {results[0]}\n  rvim {results[1]}')
    assert not failed, f'{failed} of {len(CASES)} cases differ'
    print(f'ok: {len(CASES)} cases')


if __name__ == '__main__':
    main()
