"""Direct production fuzzy_match_str timing with original C and saved first-stage binaries."""
from pathlib import Path
import argparse,subprocess,json,tempfile,os,hashlib,statistics
root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser()
parser.add_argument('--probe',type=Path,default=root/'tests/foundations_match_bench.lua')
parser.add_argument('--output',type=Path,default=root/'build/foundations-match')
args=parser.parse_args();probe=args.probe.resolve();out=args.output.resolve();out.mkdir(parents=True,exist_ok=True)
binaries={'native':root/'build/baseline/bin/nvim','first':root/'build/foundations-preopt/nvim','optimized':root/'build/reovim/bin/nvim'}
samples=[]
for repetition in range(7):
 names=list(binaries);names=names[repetition%3:]+names[:repetition%3]
 for name in names:
  with tempfile.TemporaryDirectory(dir=out) as tmp:
   env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_REPORT':tmp+'/report','XDG_STATE_HOME':tmp+'/state','XDG_CACHE_HOME':tmp+'/cache'}
   command='lua dofile('+json.dumps(str(probe))+')'
   subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE','-c',command],cwd=tmp,env=env,check=True,capture_output=True,timeout=120)
   for row in json.loads(Path(tmp+'/report').read_text()):samples.append(dict(mode=name,repetition=repetition,**row))
rows=[]
for label in sorted({r['label'] for r in samples}):
 selected=[r for r in samples if r['label']==label];assert len({r['score'] for r in selected})==1
 medians={name:statistics.median(r['ns'] for r in selected if r['mode']==name) for name in binaries}
 rows.append(dict(label=label,score=selected[0]['score'],median_ns=medians,first_stage_change_pct=100*(medians['optimized']/medians['first']-1),native_change_pct=100*(medians['optimized']/medians['native']-1)))
report=dict(scope='Native production function entry points, probe '+str(probe)+';  with actual production hosts; includes FFI call and Lua loop/checksum overhead, excludes editor/UI work. Seven rotated process-order samples; no whole-editor claim.',binaries={name:dict(path=str(path),sha256=hashlib.sha256(path.read_bytes()).hexdigest()) for name,path in binaries.items()},production_archive_sha256=hashlib.sha256((root/'build/reovim/rust/release/libreovim_core.a').read_bytes()).hexdigest(),driver_sha256=hashlib.sha256(probe.read_bytes()).hexdigest(),samples=samples,summary=rows)
(out/'result.json').write_text(json.dumps(report,indent=2)+'\n')
for r in rows:print(r['label'],round(r['first_stage_change_pct'],2),round(r['native_change_pct'],2))
