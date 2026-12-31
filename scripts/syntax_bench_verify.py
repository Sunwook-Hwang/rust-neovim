"""Paired syntax execution/state invalidation in actual verified editor binaries."""
from pathlib import Path
import argparse,hashlib,json,os,random,statistics,subprocess,tempfile
root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser()
parser.add_argument('--reference-binary',type=Path,required=True)
parser.add_argument('--control-binary',type=Path)
parser.add_argument('--samples',type=int,default=31)
args=parser.parse_args()
if args.samples<3:parser.error('at least three paired samples are required')
binaries={'reference':args.reference_binary.resolve(),'optimized':root/'build/reovim/bin/nvim'}
if args.control_binary:binaries={'control':args.control_binary.resolve(),**binaries}
identities={name:{'path':str(path),'sha256':hashlib.sha256(path.read_bytes()).hexdigest()} for name,path in binaries.items()}
def run(name):
 with tempfile.TemporaryDirectory(dir=root/'build') as directory:
  env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_REPORT':directory+'/report','XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache'}
  result=subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE','-c','lua local ok,err=pcall(dofile,'+json.dumps(str(root/'tests/syntax_bench.lua'), ensure_ascii=False)+');if not ok then io.stderr:write(tostring(err));vim.cmd("cquit") end'],env=env,cwd=directory,capture_output=True,text=True,timeout=60)
  if result.returncode:raise RuntimeError(name+': '+result.stderr)
  return json.loads(Path(directory+'/report').read_text())
checks={name:run(name) for name in binaries}
assert len({r['checksum'] for r in checks.values()})==1,checks
raw={key:{name:[] for name in binaries} for key in next(iter(checks.values()))['timings']}
for i in range(args.samples):
 names=list(binaries);names=names[i%len(names):]+names[:i%len(names)]
 if len(names) > 2 and i%2:names.reverse()
 for name in names:
  result=run(name);assert result['checksum']==checks[name]['checksum']
  sample = result['timings']
  if not sample or sample.keys() != raw.keys():
      raise ValueError(f"{name} benchmark metrics changed: {sorted(sample.keys() ^ raw.keys())}")
  for key,value in sample.items():raw[key][name].append(value)
 print('syntax sample',i+1,flush=True)
rng=random.Random(20261005)
paired={}
for key,groups in raw.items():
 paired[key]={}
 for baseline in [name for name in binaries if name!='optimized']:
  ratios=[r/c for c,r in zip(groups[baseline],groups['optimized'])]
  estimates=sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(10000))
  paired[key][baseline]={'median_ratio':statistics.median(ratios),'bootstrap_95_interval':[estimates[249],estimates[9749]]}
summary={key:{name:statistics.median(values) for name,values in groups.items()} for key,groups in raw.items()}
for name,path in binaries.items():assert hashlib.sha256(path.read_bytes()).hexdigest()==identities[name]['sha256']
report={'samples':args.samples,'binaries':identities,'driver_sha256':hashlib.sha256((root/'tests/syntax_bench.lua').read_bytes()).hexdigest(),'raw':raw,'paired':paired,'summary':summary,'checksum':next(iter(checks.values()))['checksum'],'scope':'Connected region/keyword recognition with random syntax state restore and editing invalidation; both regexp engines. Headless, no physical input or painting.'}
(root/'results/syntax-benchmark.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(summary,indent=2))
