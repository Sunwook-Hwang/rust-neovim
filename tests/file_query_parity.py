#!/usr/bin/env python3
"""What nvim 0.12.6 answers about a path, and what it leaves on disk, is what rvim does.

Existence, kind, mode, owner, link identity, delete(), the readonly checks of :write, a file that goes away
under a buffer, the files of an external diff, the error file of :make, the directories of a quickfix list
and :redir. Each case runs in a fresh tree on both editors; messages, results and the tree are compared.
"""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

CASES = {
    'readable': "echo map(['file', 'locked', 'ro', 'none', '', 'link', 'dead'], 'filereadable(v:val)')",
    'writable': "echo map(['file', 'locked', 'readonly', 'ro', 'w', 'none', 'new', 'link', 'dead'],"
                " 'filewritable(v:val)')",
    'kind': "echo map(['file', 'ro', 'none', 'link', 'dirlink', 'dead'], '[getftype(v:val), isdirectory(v:val),"
            " getfperm(v:val), getfsize(v:val)]')",
    'delete file': "echo delete('file') delete('file') delete('w') delete('')",
    'delete directory': "echo delete('w', 'd') delete('w', 'd') delete('full', 'd') delete('file', 'd')",
    'delete link': "echo delete('dead') delete('dirlink') isdirectory('full')",
    'delete recursive': "echo delete('full', 'rf') delete('none', 'rf')",
    'delete not allowed': "echo delete('ro/in') delete('ro/in', 'rf')",
    'delete invalid UTF-8 name': r'''echo delete("n\xff\xfe") filereadable("n\xff\xfe")''',
    'glob links': "echo sort(glob('*', 1, 1, 0)) sort(glob('*', 1, 1, 1))",
    'glob literal link': "echo glob('dead', 1, 1, 0) glob('dead', 1, 1, 1)",
    'findfile': "echo findfile('in', 'full/**;') finddir('sub', 'full/**') findfile('in', 'dirlink/**', -1)",
    'findfile loop': "echo findfile('zz', 'loop/**') findfile('in', 'loop/**', -1)",
    'same file twice': "edit file\nedit link\necho bufnr('$') bufname('%')\nedit ./full/../file\necho bufnr('$')",
    'read locked': "edit locked\nread locked",
    'read directory': "read ro",
    'read missing': "read none",
    'write readonly': "edit readonly\ncall setline(1, 'x')\necho &readonly\nwrite",
    'write readonly forced': "edit readonly\ncall setline(1, 'x')\nwrite!\necho readfile('readonly') getfperm('readonly')",
    'write over other': "edit file\nwrite readonly",
    'write directory': "edit file\nwrite ro",
    'write link with backup': "set backup backupcopy=no backupdir=.\nedit link\ncall setline(1, 'x')\nwrite\n"
                              "echo getftype('link') readfile('file')",
    'patchmode copies': "set patchmode=.orig backupcopy=yes\nedit file\ncall setline(1, 'x')\nwrite\n"
                        "echo readfile('file.orig') getfperm('file.orig')",
    'file goes away': "edit file\ncall delete('file')\nchecktime\necho v:warningmsg",
    'file is created': "edit new\ncall writefile(['a'], 'new')\nchecktime\necho v:warningmsg",
    'file grows': "set autoread\nedit file\ncall writefile(['a', 'b'], 'file')\n"
                  "call setfperm('file', 'rw-r-----')\nchecktime\necho getline(1, '$') &readonly",
    'swap file mode': "set swapfile directory=.\ncall setfperm('file', 'rw-r-----')\nedit file\ncall setline(1, 'x')\n"
                      "preserve\necho getfperm(swapname('%'))",
    'external diff': "set diffopt=filler\nedit file\ndiffthis\nvsplit full/in\ndiffthis\necho diff_hlID(1, 1) > 0"
                     " len(glob(fnamemodify(tempname(), ':h') .. '/*', 1, 1))",
    'patched': "set patchexpr=\nedit file\ndiffpatch full/diff\necho getline(1, '$') bufname('%')",
    'make error file': "set makeprg=echo\\ file:1:bad makeef=err##.txt shellpipe=>\nsilent make\n"
                       "echo len(getqflist()) glob('err*', 1, 1)",
    'make temp error file': "set makeprg=echo\\ file:1:bad makeef= shellpipe=>\nsilent make\necho len(getqflist())",
    'temp directory': "echo getfperm(fnamemodify(tempname(), ':h')) isdirectory(fnamemodify(tempname(), ':h'))",
    'rename': "echo rename('file', 'full/moved') rename('none', 'x') rename('full/moved', 'ro/x')",
    'redir to a directory': "try\nredir > full\ncatch\nlet m = v:exception\nendtry\nredir >> ../out\necho m",
    'redir to a file that exists': "try\nredir > file\ncatch\nlet m = v:exception\nendtry\nredir >> ../out\necho m",
    'redir not allowed': "try\nredir > ro/new\ncatch\nlet m = v:exception\nendtry\nredir >> ../out\necho m",
    'redir appends': "redir >> full/in\necho 1\nredir END\nredir! > file\necho 2\nredir END\n"
                     "redir >> ../out\necho readfile('full/in') readfile('file')",
    'update a deleted file': "edit file\ncall delete('file')\nupdate\necho filereadable('file')\nupdate",
    'write over a swap file': "set directory=.\ncall writefile([], '.other.swp')\ncall writefile(['x'], 'other')\n"
                              "edit file\nwrite! other",
    'write into a new directory': "edit none/new\nwrite",
    'names of directories': "echo map(['full', 'full/', 'file', 'none', 'dirlink', 'full/../full'],"
                            " 'fnamemodify(v:val, \":p\")')",
    'find by path and suffix': "set suffixesadd=.x,.y\ncall writefile([], 'full/name.y')\n"
                               "echo findfile('./full/name') findfile('./full') finddir('./full') finddir('./file')"
                               " findfile('name', 'full')",
    'quickfix directories': "call mkdir('full/sub/deep', 'p')\ncall writefile([], 'full/sub/deep/a')\n"
                            "call writefile([], 'full/sub/b')\n"
                            "set errorformat=%DEnter\\ %f,%XLeave\\ %f,%f:%l:%m\n"
                            "cgetexpr ['Enter full', 'in:1:x', 'Enter sub', 'b:2:x', 'Enter deep', 'a:3:x', 'b:4:x',"
                            " 'none:5:x', 'Leave deep', 'in:6:x', 'Enter sub', 'Enter none', 'b:7:x', 'Leave x', 'a:8:x']\n"
                            "echo map(getqflist(), '[bufname(v:val.bufnr), v:val.lnum]')",
    'quickfix directory without a name': "set errorformat=%DEnter\\ %f,%DEnter,%f:%l:%m\ncgetexpr ['Enter', 'a:1:x']",
    'quickfix files': "set errorformat=%+P[%f],(%l)%m,%-Q]\n"
                      "cgetexpr ['[file]', '(1)x', '[full/in]', '(2)x', ']', '(3)x', '[none]', '(4)x', ']', '(5)x']\n"
                      "echo map(getqflist(), '[bufname(v:val.bufnr), v:val.lnum, v:val.text]')",
    'view directory': "set viewdir=none/views\nedit file\nmkview\necho len(glob('none/views/*', 1, 1))",
    'job directory': "call jobstart(['true'], {'cwd': 'file'})",
    'source a directory': "source full\nsource none",
    'help tags of no directory': "helptags none",
    'temp directory goes away': "call delete(fnamemodify(tempname(), ':h'), 'rf')\n"
                                "echo isdirectory(fnamemodify(tempname(), ':h')) fnamemodify(tempname(), ':t')\n"
                                "echo stdpath('run') == fnamemodify(tempname(), ':h')",
    'programs': "call writefile(['#!/bin/sh', 'echo hi'], 'full/tool')\ncall writefile([], 'full/plain')\n"
                "call setfperm('full/tool', 'rwxr-xr-x')\nlet $PATH = 'none:full::' .. $PATH\n"
                "let names = ['tool', 'plain', 'sub', 'full/tool', './full/tool', 'full/plain', 'none', 'full/none', '']\n"
                "echo map(copy(names), 'executable(v:val)')\necho map(names[:-2], 'exepath(v:val)')\n"
                "echo system(['tool']) system(['./full/tool']) exepath('sh') != ''",
    'program with a list': "echo system(['none', 'x'])",
    'job of no program': "echo jobstart(['full/in'])\necho jobstart(['full/none'])",
    'names in another case': "edit FILE\necho bufname('%')\nedit full/IN\necho bufname('%') expand('%:p')\n"
                             "edit LINK\necho bufname('%')\nedit NONE\necho bufname('%')\ncd FULL\necho getcwd()",
    'verbose directory change': "15verbose cd full\n4verbose cd sub\n5verbose lcd ../..\ntry\n5verbose cd none\n"
                                "catch\necho v:exception\nendtry\necho getcwd()",
    'resolve': "echo map(['link', 'dirlink/in', 'dead', 'none', 'loop/loop/file', 'full/../file', './link', ''],"
               " 'resolve(v:val)')",
    'very long names': "echo len(fnamemodify(repeat('d/', 2040), ':p')) len(fnamemodify(repeat('d/', 2100), ':p'))\n"
                       "echo filereadable(repeat('d/', 2100)) len(resolve(repeat('d/', 2100)))",
    'session of another directory': "set sessionoptions=buffers,curdir\nedit file\ncd full\nmksession! ../s.vim\n"
                                    "set sessionoptions=buffers,sesdir\nmksession! ../t.vim\n"
                                    "echo getcwd() filter(readfile('../s.vim') + readfile('../t.vim'), 'v:val =~ \"^cd\\\\|^badd\"')",
    'vimgrep into another directory': "set autochdir\nedit file\nvimgrep /text/ full/in readonly\n"
                                      "echo getcwd() map(getqflist(), 'bufname(v:val.bufnr)')\ncopen\necho getline(1, '$')",
}
# The same with the current directory deleted: nothing can be made relative to it, or absolute.
CASES |= {f'no current directory: {name}': f"filetype off\ncall mkdir('gone')\nedit file\ncd gone\ncall delete('../gone', 'd')\n{body}"
          for name, body in {
    'getcwd': "echo [getcwd(), getcwd(-1, -1), haslocaldir()]\npwd",
    'names': "echo map(['x', '../x', 'x/y', '.', ''], '[fnamemodify(v:val, \":p\"), fnamemodify(v:val, \":.\"),"
             " resolve(v:val), glob(v:val)]')",
    'edit': "edit x\necho bufname('%') expand('%:p') expand('#:p')\nbuffer 1\necho bufname('%') expand('%:.')",
    'find': "echo findfile('file') findfile('file', '..') finddir('x', '**') exepath('./x') executable('sh')",
    'cd back': "try\ncd ..\ncatch\necho v:exception\nendtry\ntry\ncd -\ncatch\necho v:exception\nendtry\necho getcwd()",
    'vimgrep': "vimgrep /text/ ../file\necho len(getqflist())",
    'quickfix': "cgetexpr ['file:1:x']\ncopen\necho getline(1, '$')",
    'session': "try\nmksession ../../s.vim\ncatch\necho v:exception\nendtry\necho getcwd()",
    'lua': "lua vim.print(vim.fn.getcwd(), (vim.uv.cwd()))",
}.items()}

def run(editor, body, root):
    work = root / 'work'
    for name in ('ro', 'w', 'home', 'full/sub'):
        (work / name).mkdir(parents=True)
    for name in ('file', 'locked', 'readonly', 'ro/in', 'full/in'):
        (work / name).write_text('text\n')
    (work / 'full' / 'diff').write_text('--- file\n+++ file\n@@ -1 +1 @@\n-text\n+other\n')
    for name, target in (('link', 'file'), ('dirlink', 'full'), ('dead', 'gone'), ('loop', '.')):
        (work / name).symlink_to(target)
    (work / 'locked').chmod(0)
    (work / 'readonly').chmod(0o444)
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
    # The names of temp files and of the error file hold random letters and the process id.
    text = re.sub(rb'(/nvim\.[^/]+/)\w{6}', rb'\1XXXXXX', re.sub(rb'err\d+', b'errN', text))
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
