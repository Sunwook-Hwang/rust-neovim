"""Paired server-side rendering measurements using upstream's RPC test client."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--samples', type=int, default=11)
parser.add_argument('--baseline-binary', type=Path, default=root / 'build/baseline/bin/nvim')
args = parser.parse_args()
if args.samples < 3:
    parser.error('--samples must be at least 3')

def run(name):
    binary = args.baseline_binary.resolve() if name == 'baseline' else root / 'build/reovim/bin/nvim'
    with tempfile.TemporaryDirectory(dir=root / 'build') as directory:
        tmp = Path(directory)
        env = os.environ.copy()
        env.update(NVIM_PRG=str(binary), VIMRUNTIME=str(root / 'runtime'),
                   XDG_CONFIG_HOME=str(tmp / 'config'), XDG_DATA_HOME=str(tmp / 'data'),
                   XDG_STATE_HOME=str(tmp / 'state'), XDG_CACHE_HOME=str(tmp / 'cache'),
                   TMPDIR=str(tmp), REOVIM_REPORT=str(tmp / 'report'), LC_ALL='en_US.UTF-8')
        process = subprocess.run([str(binary), '-ll', str(root / 'tests/render_bench.lua')],
                                 cwd=tmp, env=env, capture_output=True, text=True, timeout=45)
        if process.returncode:
            raise RuntimeError(f'{name} rendering benchmark failed:\n{process.stderr}\n{process.stdout}')
        return json.loads((tmp / 'report').read_text())

names = ('baseline', 'reovim')
metrics = {key: {name: [] for name in names} for key in run('baseline')}
run('reovim')
for index in range(args.samples):
    for name in names if index % 2 == 0 else reversed(names):
        sample = run(name)
        if not sample or sample.keys() != metrics.keys():
            raise ValueError(f"{name} benchmark metrics changed: {sorted(sample.keys() ^ metrics.keys())}")
        for key, value in sample.items():
            metrics[key][name].append(value)
summary = {}
for key, values in metrics.items():
    medians = {name: statistics.median(samples) for name, samples in values.items()}
    summary[key] = {**medians, 'reovim_over_baseline': medians['reovim'] / medians['baseline']}
    print(f'{key}: baseline={medians["baseline"]:.2f}ms, Rust={medians["reovim"]:.2f}ms')
results = root / 'results'
results.mkdir(exist_ok=True)
(results / 'render-benchmark.json').write_text(json.dumps({
    'samples': args.samples, 'baseline_binary': str(args.baseline_binary.resolve()), 'summary': summary, 'raw': metrics,
    'scope': 'Server-side redraw with a 160x50 linegrid RPC UI; excludes terminal/GUI painting and physical input latency.',
}, indent=2))
