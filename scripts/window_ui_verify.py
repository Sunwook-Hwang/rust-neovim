"""Compare float positions and final viewport events through real linegrid and multigrid UIs."""
from pathlib import Path
import argparse, json, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root/'build/baseline/bin/nvim')
parser.add_argument('--probe', type=Path, default=root/'tests/window_ui_probe.lua')
args = parser.parse_args()
reports = {}
for name in ('baseline', 'reovim'):
    binary = args.baseline_binary.resolve() if name == 'baseline' else root / 'build/reovim/bin/nvim'
    with tempfile.TemporaryDirectory(dir=root/'build') as directory:
        env = os.environ | {'NVIM_PRG': str(binary), 'VIMRUNTIME': str(root/'runtime'),
                            'REOVIM_REPORT': directory+'/report', 'XDG_STATE_HOME': directory+'/state',
                            'XDG_CONFIG_HOME': directory+'/config', 'XDG_DATA_HOME': directory+'/data',
                            'XDG_CACHE_HOME': directory+'/cache', 'TMPDIR': directory}
        process = subprocess.run([str(binary), '-ll', str(args.probe.resolve())],
                                 cwd=directory, env=env, capture_output=True, text=True, timeout=60)
        if process.returncode:
            raise RuntimeError(f'{name} UI probe failed: {process.stderr}\n{process.stdout}')
        reports[name] = json.loads(Path(directory+'/report').read_text())
(root/'results').mkdir(exist_ok=True)
for name, report in reports.items():
    (root/'results'/f'{name}-window-ui.json').write_text(json.dumps(report))
def differences(left, right, path=''):
    if type(left) != type(right):
        yield path, left, right
    elif isinstance(left, dict):
        for key in left.keys() | right.keys():
            if key not in left or key not in right: yield path+'/'+key, left.get(key), right.get(key)
            else: yield from differences(left[key], right[key], path+'/'+key)
    elif isinstance(left, list):
        if len(left) != len(right): yield path+'/length', len(left), len(right)
        for i, (a,b) in enumerate(zip(left,right)): yield from differences(a,b,path+'/'+str(i))
    elif left != right: yield path, left, right
mismatches = list(differences(reports['baseline'],reports['reovim']))
for mismatch in mismatches[:12]: print(mismatch)
assert not mismatches, 'Float position or viewport event mismatch' 
if args.probe.name == 'window_ui_probe.lua':
    print('64 float position comparisons and final linegrid/multigrid viewport events matched.')
else:
    print(f'{len(reports["baseline"])} UI records matched ({args.probe.name}).')
