"""Seven rotated Native OFF / Rust body / first-stage production function samples."""
from pathlib import Path
import hashlib,json,os,statistics,subprocess,tempfile
root=Path(__file__).resolve().parents[1]
out=root/'build/evaluator-encode-bench';out.mkdir(exist_ok=True)
binaries={'c':root/'build/baseline/bin/nvim','body':root/'build/evaluator-encode-preopt/nvim','optimized':root/'build/reovim/bin/nvim'}
samples={name:[]for name in binaries}
for round in range(7):
 names=list(binaries);names=names[round%3:]+names[:round%3]
 for name in names:
  with tempfile.TemporaryDirectory(dir=out) as directory:
   env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_REPORT':directory+'/report','XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache'}
   code='lua dofile('+json.dumps(str(root/'tests/evaluator_encode_bench.lua'))+')'
   p=subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE','--noplugin','-c',code],env=env,cwd=directory,capture_output=True,text=True,timeout=60)
   assert p.returncode==0,(name,p.stderr)
   samples[name].append(json.loads(Path(directory+'/report').read_text()))
rows=[]
for i,row in enumerate(samples['c'][0]):
 timings={name:statistics.median(run[i]['ns']for run in runs)for name,runs in samples.items()}
 rows.append(row|timings|{'vs_c_percent':(timings['optimized']/timings['c']-1)*100,'vs_body_percent':(timings['optimized']/timings['body']-1)*100})
report={'scope':'Production encoder function call time, including Vimscript/call/allocator services; not exclusive Rust body time or E2E. No echo timing because execute output capture adds unrelated work.','rounds':7,'iterations':10000,'binary_sha256':{name:hashlib.sha256(path.read_bytes()).hexdigest()for name,path in binaries.items()},'rows':rows,'samples':samples}
(root/'docs/benchmarks/evaluator-encode-first-stage.json').write_text(json.dumps(report,indent=2)+'\n')
for row in rows:print(row['name'],row['mode'],*[f'{row[k]:.1f}'for k in ['c','body','optimized','vs_c_percent','vs_body_percent']])
