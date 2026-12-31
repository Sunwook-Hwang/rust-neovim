"""Production C/first/final contracts with identical isolated filesystem/listen state."""
from pathlib import Path
import json,os,subprocess,tempfile
root=Path(__file__).resolve().parents[1];out=root/'build/evaluator-completion-final-review';reports={}
with tempfile.TemporaryDirectory(dir=out) as d:
 (Path(d)/'build').mkdir()
 for name,binary in {'c':root/'build/baseline/bin/nvim','first':out/'first-stage-nvim','final':root/'build/reovim/bin/nvim'}.items():
  env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_REPORT':d+'/report','XDG_STATE_HOME':d+'/state','XDG_CACHE_HOME':d+'/cache'}
  code='lua local ok,e=xpcall(function()dofile('+json.dumps(str(root/'tests/evaluator_final_probe.lua'), ensure_ascii=False)+')end,debug.traceback);if not ok then io.stderr:write(e);vim.cmd("cquit 1")end'
  p=subprocess.run([str(binary),'--headless','-u','NONE','-i','NONE','--listen',d+'/listen.sock','-c',code],env=env,cwd=d,capture_output=True,text=True,timeout=120)
  assert p.returncode==0,p.stderr
  reports[name]=json.loads(Path(d+'/report').read_text())
(out/'contracts.json').write_text(json.dumps(reports,indent=2)+'\n')
diffs=[(name,i,c,v)for name,rows in reports.items()for i,(c,v)in enumerate(zip(reports['c'],rows))if c!=v]
(out/'differences.json').write_text(json.dumps(diffs,indent=2)+'\n')
assert all(len(x)==len(reports['c'])for x in reports.values())
assert not diffs,diffs[:3]
print(len(reports['c']),'C/first/final contracts matched')
