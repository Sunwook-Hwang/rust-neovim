"""Run the same function-contract fixture against actual C and current Rust builds."""
from pathlib import Path
import hashlib,json,os,shutil,subprocess,tempfile
root=Path(__file__).resolve().parents[1];out=root/'build/evaluator-lua-contract';out.mkdir(exist_ok=True)
fixture=out/'fixture';fixture.mkdir(exist_ok=True)
reports={}
for name,binary in [('c',root/'build/baseline/bin/nvim'),('rust',root/'build/reovim/bin/nvim')]:
 if fixture.exists():shutil.rmtree(fixture)
 fixture.mkdir()
 with tempfile.TemporaryDirectory(dir=out)as d:
  env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_FIXTURE':str(fixture),'REOVIM_REPORT':d+'/report','XDG_STATE_HOME':d+'/state','XDG_CACHE_HOME':d+'/cache'}
  command='lua local ok,e=xpcall(function()dofile('+json.dumps(str(root/'tests/evaluator_lua_probe.lua'), ensure_ascii=False)+')end,debug.traceback);if not ok then io.stderr:write(e);vim.cmd("cquit 1")end'
  p=subprocess.run([str(binary),'--headless','-u','NONE','-i','NONE','--noplugin','-c',command],env=env,capture_output=True,text=True,timeout=90)
  (out/(name+'.stderr')).write_text(p.stderr)
  if p.returncode:raise RuntimeError(name+': '+p.stderr)
  reports[name]=json.loads(Path(d+'/report').read_text(errors='surrogateescape'));(out/(name+'.json')).write_text(json.dumps(reports[name],ensure_ascii=True,indent=2))
differences=[]
for left,right in zip(reports['c'],reports['rust']):
 if left!=right:differences.append({'c':left,'rust':right})
assert len(reports['c'])==len(reports['rust'])
(out/'differences.json').write_text(json.dumps(differences,ensure_ascii=True,indent=2))
print('Function contracts:',len(reports['c']),'differences:',len(differences))
for difference in differences[:10]:print(json.dumps(difference,ensure_ascii=True))
if differences:raise SystemExit(1)
