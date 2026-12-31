"""Sample a sustained rendering workload with macOS sample (requires local RPC)."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--binary', type=Path, default=root / 'build/baseline/bin/nvim')
parser.add_argument('--workload', choices=('all', 'cursor', 'wide', 'full'), default='all')
args = parser.parse_args()
binary = args.binary.resolve()
results = root / 'results'
results.mkdir(exist_ok=True)
suffix = '' if args.workload == 'all' else '-' + args.workload
output = results / f'render-profile-{binary.parent.parent.name}{suffix}.txt'
script = (root / 'tests/render_bench.lua').read_text()
script = script.replace(
    "local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2)))",
    'local root = ' + json.dumps(str(root), ensure_ascii=False))
parts = script.split('1, 500 do')
assert len(parts) == 3, 'Expected cursor and overwrite loops'
counts = [100000 if args.workload in ('all', name) else 1 for name in ('cursor', 'wide')]
script = parts[0] + f'1, {counts[0]} do' + parts[1] + f'1, {counts[1]} do' + parts[2]
full_count = 100000 if args.workload == 'full' else 40000 if args.workload == 'all' else 1
script = script.replace('1, 200 do', f'1, {full_count} do')
with tempfile.TemporaryDirectory(dir=root / 'build') as directory:
    tmp = Path(directory)
    lua = tmp / 'profile.lua'
    lua.write_text(script)
    env = os.environ | dict(NVIM_PRG=str(binary), VIMRUNTIME=str(root / 'upstream/neovim/runtime'),
                            XDG_CONFIG_HOME=str(tmp / 'config'), XDG_DATA_HOME=str(tmp / 'data'),
                            XDG_STATE_HOME=str(tmp / 'state'), XDG_CACHE_HOME=str(tmp / 'cache'),
                            TMPDIR=str(tmp), REOVIM_REPORT=str(tmp / 'report'), LC_ALL='en_US.UTF-8')
    with (tmp / 'log').open('w') as log:
        process = subprocess.Popen([str(binary), '-ll', str(lua)], env=env, stdout=log, stderr=log)
        try:
            time.sleep(.5)
            rows = subprocess.check_output(['ps', '-axo', 'pid=,ppid='], text=True)
            children = [pid for pid, parent in (row.split() for row in rows.splitlines())
                        if int(parent) == process.pid]
            if len(children) != 1:
                raise RuntimeError('Expected one RPC child:\n' + (tmp / 'log').read_text())
            subprocess.run(['sample', children[0], '5', '-file', str(output)], check=True)
            if process.wait(timeout=120):
                raise RuntimeError((tmp / 'log').read_text())
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait()
print(f'Rendering stack sample: {output}')
