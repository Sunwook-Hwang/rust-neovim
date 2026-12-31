"""Sample a selected real expression-core workload on macOS."""
from pathlib import Path
import argparse, json, os, subprocess, tempfile
root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser()
parser.add_argument('--binary',type=Path,default=root/'build/reovim/bin/nvim')
parser.add_argument('--workload',default='map',choices=['range','count','index','minmax','repeat','join','items','map','filter','reduce'])
args=parser.parse_args()
(root/'results').mkdir(exist_ok=True)
output=root/'results'/f'expression-profile-{args.binary.resolve().parent.parent.name}-{args.workload}.txt'
with tempfile.TemporaryDirectory(dir=root/'build') as directory:
 env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache','REOVIM_EXPRESSION_PROFILE':args.workload}
 with open(directory+'/log','w') as log:
  process=subprocess.Popen([str(args.binary.resolve()),'--headless','-u','NONE','-i','NONE','-c',"lua local ok, err = pcall(dofile, "+json.dumps(str(root/'tests/expression_bench.lua'), ensure_ascii=False)+") if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit') end"],cwd=directory,env=env,stdout=log,stderr=log)
  try:
   subprocess.run(['sample',str(process.pid),'5','-file',str(output)],check=True)
   if process.wait(timeout=120):raise RuntimeError(Path(directory+'/log').read_text())
  finally:
   if process.poll() is None:process.terminate();process.wait()
print(output)
