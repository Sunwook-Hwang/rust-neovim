"""Paired real strdisplaywidth measurements for the ported Unicode pipeline."""
from pathlib import Path
import argparse, json, os, statistics, subprocess, tempfile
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
        result = subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE',
                    '-c','luafile '+str(root/'tests/unicode_bench.lua'),'-c','if v:errmsg != "" | cquit 1 | endif','-c','qa!'],env=env,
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
for key,values in summary.items():
    print(f'{key}: baseline={values["baseline"]:.2f}ms, Rust={values["reovim"]:.2f}ms')
(root/'results').mkdir(exist_ok=True)
(root/'results/unicode-benchmark.json').write_text(json.dumps({
    'samples':args.samples,'baseline_binary':str(binaries['baseline']), 'summary':summary,'raw':raw,
    'scope':'Real strdisplaywidth option pipeline; 20,000 calls per workload; excludes UI painting.'},indent=2))
