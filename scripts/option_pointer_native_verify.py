"""Actual C/Rust production option pointer lookup in default and changed local state."""
from pathlib import Path
import hashlib,json,os,shlex,shutil,statistics,subprocess
r=Path(__file__).resolve().parents[1];o=r/'build/original-c-last-argument';build=r/'build/reovim';archive=build/'rust/release/libreovim_core.a';exe=build/'bin/nvim'
hash_file=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
shutil.copy2(archive,o/'option-pointer-candidate.a');shutil.copy2(exe,o/'option-pointer-candidate-nvim')
first=o/'first-stage-rust/release/libreovim_core.a'
cmd=subprocess.check_output(['ninja','-C',str(build),'-t','commands','bin/nvim'],text=True).splitlines()[-1]
try:
 shutil.copyfile(first,archive);subprocess.run(cmd,shell=True,cwd=build,check=True,stdout=subprocess.DEVNULL)
 shutil.copy2(exe,o/'option-pointer-first-stage-nvim')
finally:
 shutil.copyfile(o/'option-pointer-candidate.a',archive);shutil.copy2(o/'option-pointer-candidate-nvim',exe)
binaries={'original_c':r/'build/baseline/bin/nvim','first_stage':o/'option-pointer-first-stage-nvim','candidate':exe}
report={'scope':'Actual original C and Rust get_varp_from/get_varp_scope_from in full editor; LuaJIT FFI/dispatch and host lookup included, not exclusive own CPU. Six numeric options; default and changed local buffer/window; flags effective/global/local. Values compared across all C/Rust samples and effective values with public API. No allocator/UI/LSP in timed region.',
 'upstream_revision':(r/'upstream/neovim/.upstream-revision').read_text().strip(),'original_C_source_sha256':hash_file(r/'upstream/neovim/src/nvim/option.c'),
 'first_stage_revision':'65ceb12 options port',
 'archives':{'first_stage':hash_file(first),'candidate':hash_file(archive)},'binaries':{n:{'path':str(p),'sha256':hash_file(p)} for n,p in binaries.items()},
 'driver_sha256':hash_file(r/'tests/option_pointer_native_probe.lua'),'samples':7,'raw':{n:[] for n in binaries}}
env=os.environ|{'VIMRUNTIME':str(r/'upstream/neovim/runtime'),'NVIM_LOG_FILE':str(o/'option-pointer-native.log')}
for rep in range(7):
 for name in (list(binaries) if rep%2==0 else list(reversed(binaries))):
  rows=[json.loads(line) for line in subprocess.check_output([str(binaries[name]),'--headless','-u','NONE','-i','NONE','-c','lua dofile('+json.dumps(str(r/'tests/option_pointer_native_probe.lua'), ensure_ascii=False)+')','-c','qa!'],env=env,text=True).splitlines()]
  assert len(rows)==48;report['raw'][name].append(rows);print(name,rep+1,'complete',flush=True)
report['summary']=[]
for i,row in enumerate(report['raw']['original_c'][0]):
 assert all(sample[i]['value']==row['value'] for samples in report['raw'].values() for sample in samples)
for i,row in enumerate(report['raw']['original_c'][0]):
 t={n:statistics.median(rows[i]['ns'] for rows in samples) for n,samples in report['raw'].items()}
 report['summary'].append({'name':row['name'],'state':row['state'],'flag':row['flag'],'median_ns':t,'first_over_C':t['first_stage']/t['original_c'],'candidate_over_first':t['candidate']/t['first_stage'],'candidate_over_C':t['candidate']/t['original_c']})
for n,p in binaries.items():assert hash_file(p)==report['binaries'][n]['sha256']
(r/'results/option-pointer-original-c-functions.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report['summary'],indent=2))
