"""Sample the editor core during sustained editing with the external PTY harness."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--harness', type=Path, required=True)
parser.add_argument('--binary', type=Path, required=True)
args = parser.parse_args()
sys.path.insert(0, str(args.harness.resolve()))
import editor_performance as bench

binary = args.binary.resolve()
before = hashlib.sha256(binary.read_bytes()).hexdigest()
base = Path(tempfile.mkdtemp(prefix='reovim-practical-profile-'))
# Extend only the cursor phase; these timings are profiling workloads, not benchmarks.
bench.DRIVER = bench.DRIVER.replace('redraw!', 'redraw').replace(
    'range(1,600)', 'range(1,4000)').replace('call cursor(i,1)', 'call cursor((i % 600)+1,1)')
(base / 'driver.vim').write_text(bench.DRIVER)
wrapper = base / 'nvim'
wrapper.write_text('#!/bin/sh\nexport VIMRUNTIME="' + str(root / 'upstream/neovim/runtime')
                   + '"\nexec "' + str(binary) + '" "$@"\n')
wrapper.chmod(0o755)
normal_which = bench.shutil.which
bench.shutil.which = lambda tool: str(wrapper) if tool == 'nvim' else normal_which(tool)
normal_popen = subprocess.Popen
threads, errors = [], []


def profiled_popen(command, *positional, **keywords):
    process = normal_popen(command, *positional, **keywords)
    if command[0] == str(wrapper):
        output = root / ('results/practical-profile-' + fixture.stem + '.txt')

        def sample_core():
            try:
                time.sleep(1)
                rows = subprocess.check_output(['ps', '-axo', 'pid=,ppid='], text=True)
                children = [pid for pid, parent in (row.split() for row in rows.splitlines())
                            if int(parent) == process.pid]
                if len(children) != 1:
                    raise RuntimeError('Expected one editor core child: ' + str(children))
                subprocess.run(['sample', children[0], '5', '-file', str(output)], check=True)
            except Exception as error:
                errors.append(error)

        thread = threading.Thread(target=sample_core)
        thread.start()
        threads.append(thread)
    return process


subprocess.Popen = profiled_popen
try:
    for unicode in (False, True):
        fixture = base / ('unicode.py' if unicode else 'python.py')
        fixture.write_text(''.join(f'value_{i} = ' +
                          (repr('한글🙂é ' * 20) if unicode else str(i)) + '\n'
                          for i in range(2000)))
        print(json.dumps(bench.run('flash', fixture, base, 1)), flush=True)
        for thread in threads:
            thread.join()
        threads.clear()
        if errors:
            raise errors[0]
finally:
    for thread in threads:
        thread.join()
    subprocess.Popen = normal_popen
    bench.shutil.which = normal_which
assert hashlib.sha256(binary.read_bytes()).hexdigest() == before
print('Profiled binary SHA256: ' + before)
