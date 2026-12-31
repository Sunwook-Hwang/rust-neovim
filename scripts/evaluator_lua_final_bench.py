"""Rotated C/first-stage/final production builtin timings; no E2E workload."""
from pathlib import Path
import hashlib,json,os,random,statistics,subprocess,tempfile
root=Path(__file__).resolve().parents[1];out=root/'build/evaluator-lua-final-review';out.mkdir(exist_ok=True)
binaries={'c':root/'build/baseline/bin/nvim','first':root/'build/evaluator-lua-final-review/first-stage-nvim','optimized':root/'build/reovim/bin/nvim'}
raw={name:[]for name in binaries}
for sample in range(7):
 order=list(binaries);order=order[sample%3:]+order[:sample%3]
 for name in order:
  with tempfile.TemporaryDirectory(dir=out)as d:
   env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_REPORT':d+'/report','XDG_STATE_HOME':d+'/state','XDG_CACHE_HOME':d+'/cache'}
   command='lua local ok,e=xpcall(function()dofile('+json.dumps(str(root/'tests/evaluator_lua_bench.lua'), ensure_ascii=False)+')end,debug.traceback);if not ok then io.stderr:write(e);vim.cmd("cquit 1")end'
   p=subprocess.run([str(binaries[name]),'--headless','-u','NONE','-i','NONE','--noplugin','-c',command],env=env,capture_output=True,text=True,timeout=60)
   if p.returncode:raise RuntimeError(name+': '+p.stderr)
   raw[name].append(json.loads(Path(d+'/report').read_text()))
summary=[]
for index,row in enumerate(raw['c'][0]):
 medians={name:statistics.median(sample[index]['ns']for sample in data)for name,data in raw.items()}
 intervals={}
 for comparator in ['first','c']:
  rng=random.Random(20261006+index)
  ratios=[]
  for _ in range(10000):
   picks=[rng.randrange(7)for _ in range(7)]
   ratios.append(statistics.median(raw['optimized'][j][index]['ns']for j in picks)/statistics.median(raw[comparator][j][index]['ns']for j in picks))
  ratios.sort();intervals[comparator]=[ratios[249],ratios[9749]]
 summary.append({'paired_bootstrap_95_ratio_interval':intervals,'label':row['label'],'median_ns':medians,'optimized_over_first':medians['optimized']/medians['first'],'optimized_over_c':medians['optimized']/medians['c']})
report={'scope':'Production EvalFuncDef function pointers with actual Native value/allocator hosts. Includes common LuaJIT FFI loop, result clearing and comparisons; no editor UI, fixture building or Lua builtin dispatch. Own kernel and downstream allocator costs not isolated. Seven rotated samples.','binaries':{name:{'path':str(path),'sha256':hashlib.sha256(path.read_bytes()).hexdigest()}for name,path in binaries.items()},'driver_sha256':hashlib.sha256((root/'tests/evaluator_lua_bench.lua').read_bytes()).hexdigest(),'raw':raw,'summary':summary}
report['first_archive_sha256']=hashlib.sha256((out/'first-stage.a').read_bytes()).hexdigest()
report['final_archive_sha256']=hashlib.sha256((root/'build/reovim/rust/release/libreovim_core.a').read_bytes()).hexdigest()
report['source_first_stage']='a9d996b8e66a69e6cd432ea29131c97e9ba21678'
report['build']='Native clang21 O3 NDEBUG Release; Rust1.99 thinLTO codegen-units1 panic=unwind; C upstream5885a30 OFF, Rust ON'
(out/'functions.json').write_text(json.dumps(report,indent=2)+'\n')
for row in summary:print(json.dumps(row))
