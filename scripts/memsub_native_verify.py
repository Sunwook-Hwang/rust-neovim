"""Actual C/Rust memchrsub production symbols with fixed density and guarded bounds."""
from pathlib import Path
import hashlib,json,os,shlex,shutil,statistics,subprocess
r=Path(__file__).resolve().parents[1];o=r/'build/original-c-last-argument';build=r/'build/reovim';archive=build/'rust/release/libreovim_core.a';exe=build/'bin/nvim'
hash_file=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
shutil.copy2(archive,o/'memsub-candidate.a');shutil.copy2(exe,o/'memsub-candidate-nvim')
first=o/'first-stage-rust/release/libreovim_core.a'
cmd=subprocess.check_output(['ninja','-C',str(build),'-t','commands','bin/nvim'],text=True).splitlines()[-1]
try:
 shutil.copyfile(first,archive);subprocess.run(cmd,shell=True,cwd=build,check=True,stdout=subprocess.DEVNULL)
 shutil.copy2(exe,o/'memsub-first-stage-nvim')
finally:
 shutil.copyfile(o/'memsub-candidate.a',archive);shutil.copy2(o/'memsub-candidate-nvim',exe)
binaries={'original_c':r/'build/baseline/bin/nvim','first_stage':o/'memsub-first-stage-nvim','candidate':exe}
report={'scope':'Actual production exported memchrsub through LuaJIT FFI in full editors; common Lua/FFI loop overhead and native memchr child included, not own CPU. No C body reconstruction. c==x timings retain match density across iterations; separate c!=x correctness checks; guarded explicit-length boundary including embedded NUL. No allocator/UI/LSP in timed region.',
 'upstream_revision':(r/'upstream/neovim/.upstream-revision').read_text().strip(),'original_C_source_sha256':hash_file(r/'upstream/neovim/src/nvim/memory.c'),
 'first_stage_revision':'65ceb12; memsub scalar body unchanged from original port533beb8',
 'archives':{'first_stage':hash_file(first),'candidate':hash_file(archive)},'binaries':{n:{'path':str(p),'sha256':hash_file(p)} for n,p in binaries.items()},
 'driver_sha256':hash_file(r/'tests/memsub_native_probe.lua'),'samples':7,'raw':{n:[] for n in binaries}}
env=os.environ|{'VIMRUNTIME':str(r/'upstream/neovim/runtime'),'NVIM_LOG_FILE':str(o/'memsub-native.log')}
for rep in range(7):
 for name in (list(binaries) if rep%2==0 else list(reversed(binaries))):
  rows=[json.loads(line) for line in subprocess.check_output([str(binaries[name]),'--headless','-u','NONE','-i','NONE','-l',str(r/'tests/memsub_native_probe.lua')],env=env,text=True).splitlines()]
  assert len(rows)==54;report['raw'][name].append(rows);print(name,rep+1,'complete',flush=True)
report['summary']=[]
for i,row in enumerate(report['raw']['original_c'][0]):
 t={n:statistics.median(rows[i]['ns'] for rows in samples) for n,samples in report['raw'].items()}
 report['summary'].append({'length':row['length'],'mode':row['mode'],'median_ns':t,'first_over_C':t['first_stage']/t['original_c'],'candidate_over_first':t['candidate']/t['first_stage'],'candidate_over_C':t['candidate']/t['original_c']})
for n,p in binaries.items():assert hash_file(p)==report['binaries'][n]['sha256']
(r/'results/memsub-original-c-functions.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report['summary'],indent=2))
