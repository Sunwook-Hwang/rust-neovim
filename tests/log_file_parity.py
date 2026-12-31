#!/usr/bin/env python3
"""rvim logs to the file nvim 0.12.6 logs to, writes the same record there, and says the same when it cannot.

The editor starts with some $NVIM_LOG_FILE and state directory, shows what it made of $NVIM_LOG_FILE and
$__NVIM_LOG_FILE_WANT, and starts a child of itself over RPC that logs errors. The variables, the files with
their records, what the child says on its standard error and how many records it skipped are compared.
"""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

LONG = 'x' * 3000
LOG = r'''
let g:err = []
let ch = jobstart([v:progpath, '--embed', '--headless', '-n', '--clean'], #{rpc: 1,
      \ stderr_buffered: 1, on_stderr: {c, d, n -> extend(g:err, d)}})
call rpcrequest(ch, 'nvim_error_event', 0, 'plain')
SETUP
call rpcrequest(ch, 'nvim_error_event', 1, "two\nlines")
call rpcrequest(ch, 'nvim_error_event', 0, "bytes \xff\xfe \u00e9")
call rpcrequest(ch, 'nvim_error_event', 0, '')
call rpcrequest(ch, 'nvim_error_event', 0, repeat('x', 3000))
let skipped = rpcrequest(ch, 'nvim__stats').log_skip
call chanclose(ch)
call jobwait([ch], 5000)
echo skipped g:err
'''
# name: (environment, what happens to the log once the child is running)
CASES = {
    'nothing is set': ({}, ''),
    'a new file': ({'NVIM_LOG_FILE': 'WORK/new.log'}, ''),
    'a file that exists': ({'NVIM_LOG_FILE': 'WORK/old.log'}, ''),
    'a relative name': ({'NVIM_LOG_FILE': 'new.log'}, ''),
    'a name in the home directory': ({'NVIM_LOG_FILE': '~/new.log'}, ''),
    'a name with a variable': ({'NVIM_LOG_FILE': '$PLACE/new.log', 'PLACE': 'WORK/full'}, ''),
    'an empty name': ({'NVIM_LOG_FILE': ''}, ''),
    'a directory': ({'NVIM_LOG_FILE': 'WORK/full'}, ''),
    'a file in no directory': ({'NVIM_LOG_FILE': 'WORK/none/new.log'}, ''),
    'a file that is locked': ({'NVIM_LOG_FILE': 'WORK/locked'}, ''),
    'a very long name': ({'NVIM_LOG_FILE': 'WORK/' + 'd/' * 2100}, ''),
    'a state directory with a comma': ({'XDG_STATE_HOME': 'WORK/a,b'}, ''),
    'no state directory': ({'XDG_STATE_HOME': 'WORK/ro/state'}, ''),
    'a file for a state directory': ({'XDG_STATE_HOME': 'WORK/old.log'}, ''),
    'no state directory and a directory': ({'XDG_STATE_HOME': 'WORK/ro/state', 'NVIM_LOG_FILE': 'WORK/full'}, ''),
    'no place at all': ({'XDG_STATE_HOME': 'WORK/ro/state', 'CWD': 'WORK/ro'}, ''),
    'no place at all and a directory': ({'XDG_STATE_HOME': 'WORK/ro/state', 'CWD': 'WORK/ro',
                                         'NVIM_LOG_FILE': 'WORK/full'}, ''),
    'the file is locked later': ({'NVIM_LOG_FILE': 'WORK/new.log'}, "call setfperm($NVIM_LOG_FILE, '---------')"),
    'the file is deleted later': ({'NVIM_LOG_FILE': 'WORK/new.log'}, 'call delete($NVIM_LOG_FILE)'),
    'the directory is deleted later': ({'NVIM_LOG_FILE': 'WORK/full/new.log'}, "call delete('full', 'rf')"),
}


def normal(text, root):
    text = text.replace(os.fsencode(str(root)), b'ROOT')
    text = re.sub(rb'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}', b'TIME', text)
    # Without a file nothing was opened, and the cause is that of some call before.
    text = re.sub(rb'FILE \([^)]*\): (?=[\'\n])', b'FILE (ANY): ', text)
    # The name of the instance holds the process id; the function and the line are those of the source.
    text = re.sub(rb'nvim\.\d+\.\d+ *', b'nvim.PID ', text)
    return re.sub(rb'((?:ERR|WRN) TIME \S+) \w+:\d+:', rb'\1 WHERE:', text)


def run(editor, env, setup, root):
    work = root / 'work'
    for name in ('ro', 'home', 'full'):
        (work / name).mkdir(parents=True)
    for name in ('old.log', 'locked'):
        (work / name).write_text('text\n')
    (work / 'locked').chmod(0)
    (work / 'ro').chmod(0o555)
    env = {name: value.replace('WORK', str(work)) for name, value in env.items()}
    cwd = env.pop('CWD', str(work))
    (root / 'case.vim').write_text(
        f"redir! > {root}/out\ntry\n  echo [$NVIM_LOG_FILE, $__NVIM_LOG_FILE_WANT]\n"
        f"{LOG.replace('SETUP', setup)}catch\n  echo v:exception\nendtry\nredir END\nqall!\n")
    full = editor_env(editor, work / 'home')
    full.pop('NVIM_LOG_FILE', None)
    done = subprocess.run([str(editor), '--headless', '-n', '--clean', '-S', str(root / 'case.vim')],
                          cwd=cwd, env=full | env, capture_output=True, timeout=60)
    for name in ('ro', 'locked', 'new.log'):
        if (work / name).exists():
            (work / name).chmod(0o755)
    tree = {str(p.relative_to(work)): normal(p.read_bytes(), root) if p.is_file() else None
            for p in sorted(work.rglob('*'))}
    return done.returncode, normal((root / 'out').read_bytes(), root), tree


def main():
    if os.geteuid() == 0:
        print('SKIP: root may write anywhere')
        return
    binary = Path(sys.argv[1]).resolve()
    failed = logged = 0
    for name, (env, setup) in CASES.items():
        results = []
        for editor in (pinned_nvim(), binary):
            with tempfile.TemporaryDirectory() as tmp:
                results.append(run(editor, env, setup, Path(tmp).resolve()))
        logged += b'async error on channel 1: plain' in b''.join(filter(None, results[0][2].values()))
        if results[0] != results[1]:
            failed += 1
            print(f'FAIL {name}:\n  nvim {results[0]}\n  rvim {results[1]}'.replace(LONG, 'LONG'))
    assert not failed, f'{failed} of {len(CASES)} cases differ'
    assert logged > len(CASES) / 2, f'nvim wrote a record in {logged} cases only'
    print(f'ok: {len(CASES)} cases')


if __name__ == '__main__':
    main()
