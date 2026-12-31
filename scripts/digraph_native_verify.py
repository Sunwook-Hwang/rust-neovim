from pathlib import Path
import json,subprocess,os,hashlib,statistics
r=Path(__file__).resolve().parents[1];o=r/'build/input314-review';h=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
bins={'original_c':r/'build/baseline/bin/nvim','first_stage':o/'first-stage-nvim','final':r/'build/reovim/bin/nvim'}
j={'upstream':(r/'upstream/neovim/.upstream-revision').read_text().strip(),'first_stage':'ad5e747, runtime3430d58','scope':'Actual exported production digraph_get in original C and Rust adapters; native default and mutable user tables; includes common LuaJIT FFI and complete forward/reverse lookup. No allocator/UI/LSP in timing. 112 cases per sample, seven alternating each; no C reconstruction.','binaries':{n:{'path':str(p),'sha256':h(p)} for n,p in bins.items()},'archives':{'first_stage':h(o/'first-stage.a'),'final':h(r/'build/reovim/rust/release/libreovim_core.a')},'driver_sha256':h(r/'tests/digraph_native_probe.lua'),'samples':7,'raw':{n:[] for n in bins},'summary':[]}
env=os.environ|{'VIMRUNTIME':str(r/'upstream/neovim/runtime')}
for i in range(7):
 for n in (list(bins) if i%2==0 else list(reversed(bins))):
  code='lua local ok,e=xpcall(function() dofile('+json.dumps(str(r/'tests/digraph_native_probe.lua'), ensure_ascii=False)+') end,debug.traceback); if not ok then io.stderr:write(e); vim.cmd("cquit 1") end'
  rows=[json.loads(line) for line in subprocess.check_output([str(bins[n]),'--headless','-u','NONE','-i','NONE','-c',code,'-c','qa!'],env=env,text=True,timeout=60).splitlines()];assert len(rows)==112;j['raw'][n].append(rows);print(n,i+1,flush=True)
for i,row in enumerate(j['raw']['original_c'][0]):
 assert all(rows[i]['value']==row['value'] for samples in j['raw'].values() for rows in samples)
 t={n:statistics.median(rows[i]['ns'] for rows in samples) for n,samples in j['raw'].items()}
 j['summary'].append({**{k:v for k,v in row.items() if k!='ns'},'median_ns':t,'first_over_C':t['first_stage']/t['original_c'],'final_over_first':t['final']/t['first_stage'],'final_over_C':t['final']/t['original_c']})
for n,p in bins.items():assert h(p)==j['binaries'][n]['sha256']
(r/'results/input314-digraph-functions.json').write_text(json.dumps(j,indent=2)+'\n')
print('Median final/first',statistics.median(row['final_over_first'] for row in j['summary']))
