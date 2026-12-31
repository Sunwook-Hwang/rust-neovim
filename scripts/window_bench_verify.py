"""Paired real editor window queries, resizing, context execution and switching."""
from pathlib import Path
import argparse, hashlib, json, os, random, statistics, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root/'build/baseline/bin/nvim')
parser.add_argument('--samples', type=int, default=11)
args = parser.parse_args()
if args.samples < 3:
    parser.error('samples must be at least 3')
binaries = {'baseline':args.baseline_binary.resolve(), 'reovim':root/'build/reovim/bin/nvim'}
def run(name):
    with tempfile.TemporaryDirectory(dir=root/'build') as directory:
        env = os.environ | {'VIMRUNTIME':str(root/'upstream/neovim/runtime'),
              'REOVIM_REPORT':directory+'/report','XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache'}
        env.pop('REOVIM_WORKLOAD', None)
        env.pop('REOVIM_REPEATS', None)
        result = subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE',
                    '-c',"lua local ok, err = pcall(dofile, "+json.dumps(str(root/'tests/window_bench.lua'), ensure_ascii=False)+") if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit') end"],env=env,
                    cwd=directory,capture_output=True,text=True,timeout=60,check=True)
        return json.loads(Path(directory+'/report').read_text())
raw = {key:{'baseline':[],'reovim':[]} for key in run('baseline')}
run('reovim')
for i in range(args.samples):
    for name in ('baseline','reovim') if i%2==0 else ('reovim','baseline'):
        sample = run(name)
        if not sample or sample.keys() != raw.keys():
            raise ValueError(f"{name} benchmark metrics changed: {sorted(sample.keys() ^ raw.keys())}")
        for key,value in sample.items():
            raw[key][name].append(value)
summary = {key:{name:statistics.median(values) for name,values in workloads.items()}
           for key,workloads in raw.items()}
rng = random.Random(20261005)
paired = {}
for key in sorted(raw):
    ratios = [r/c for c,r in zip(raw[key]['baseline'],raw[key]['reovim'])]
    estimates = sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(10000))
    paired[key] = {'median_ratio':statistics.median(ratios),
                   'bootstrap_95_interval':[estimates[249],estimates[9749]]}
for key,values in summary.items():
    print(f'{key}: baseline={values["baseline"]:.2f}ms, Rust={values["reovim"]:.2f}ms')
(root/'results').mkdir(exist_ok=True)
(root/'results/window-benchmark.json').write_text(json.dumps({
    'samples':args.samples,'baseline_binary':str(binaries['baseline']), 'summary':summary,'raw':raw,
    'driver_sha256':hashlib.sha256((root/'tests/window_bench.lua').read_bytes()).hexdigest(),
    'paired':paired, 'binary_sha256':{name:hashlib.sha256(path.read_bytes()).hexdigest() for name,path in binaries.items()},
    'scope':'Mixed split tree: 6000 query sets, 1200 height/width resize pairs, 1500 temporary-window command executions and 5000 actual window switches with target-window assertions; excludes physical input and UI painting.'},indent=2))
