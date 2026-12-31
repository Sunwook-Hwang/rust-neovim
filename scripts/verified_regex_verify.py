"""Paired literal-search timings against the frozen verified-core build."""
from pathlib import Path
from benchmark_reference import parse_reference
import hashlib,json,os,random,statistics,subprocess,tempfile
root=Path(__file__).resolve().parents[1]
args=parse_reference(root/'build/reference-13bbcc4/bin/nvim', '13bbcc45ada442709ce43aa3880fe44548742422')
bins={'reference':args.baseline_binary.resolve(),'optimized':root/'build/reovim/bin/nvim'}
def run(name):
 with tempfile.TemporaryDirectory(dir=root/'build') as d:
  env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_REPORT':d+'/report','XDG_STATE_HOME':d+'/state','XDG_CACHE_HOME':d+'/cache'}
  subprocess.run([str(bins[name]),'--headless','-u','NONE','-i','NONE','-c','luafile '+str(root/'tests/verified_regex_bench.lua'),'-c','if v:errmsg != "" | cquit 1 | endif','-c','qa!'],env=env,cwd=d,check=True,capture_output=True,timeout=120)
  return json.loads(Path(d+'/report').read_text())
raw={n:[] for n in bins}
for n in bins:run(n)
for i in range(args.samples):
 for n in bins if i%2==0 else reversed(bins):raw[n].append(run(n))
rng=random.Random(20261005);summary={}
for key in raw['reference'][0]:
 ratios=[r[key]/b[key] for b,r in zip(raw['reference'],raw['optimized'])]
 ci=sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(10000))
 summary[key]={'reference_ms':statistics.median(x[key] for x in raw['reference']),'optimized_ms':statistics.median(x[key] for x in raw['optimized']),'ratio':statistics.median(ratios),'ratio_95_interval':[ci[249],ci[9749]]}
report={'reference_commit':args.reference_commit,'samples':args.samples,'summary':summary,'raw':raw,'binary_sha256':{n:hashlib.sha256(b.read_bytes()).hexdigest() for n,b in bins.items()},'scope':'50,000 lines; 40 searchcount calls per case; includes searchcount setup and compilation; excludes buffer creation, input latency and UI.'}
(root/'results').mkdir(exist_ok=True);(root/'results/verified-regex-benchmark.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(summary,indent=2))
