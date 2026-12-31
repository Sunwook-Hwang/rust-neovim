"""Paired real editor calls for the 113-function expression-core batch."""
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
              'XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache'}
        env.pop('REOVIM_EXPRESSION_PROFILE', None)
        env.pop('REOVIM_REPORT', None)
        result = subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE',
                    '-c',"lua local ok, err = pcall(dofile, "+json.dumps(str(root/'tests/expression_bench.lua'), ensure_ascii=False)+") if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit') end"],env=env,
                    cwd=directory,capture_output=True,text=True,timeout=60,check=True)
        return json.loads(result.stdout)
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
(root/'results/expression-benchmark.json').write_text(json.dumps({
    'samples':args.samples,'baseline_binary':str(binaries['baseline']), 'summary':summary,'raw':raw,
    'paired':paired, 'binary_sha256':{name:hashlib.sha256(path.read_bytes()).hexdigest() for name,path in binaries.items()},
    'scope':'Twenty iterations per workload; range/count/index/minmax/repeat use 25,600 items, join 5,000, items 1,000 dictionary keys, map/filter/reduce 2,000; setup and Lua marshalling excluded; server computation only.'},indent=2))
