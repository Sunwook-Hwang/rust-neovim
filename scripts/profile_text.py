"""Sample a selected real text-core workload on macOS."""
from pathlib import Path
import argparse, os, subprocess, tempfile
root=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser()
parser.add_argument('--binary',type=Path,default=root/'build/reovim/bin/nvim')
parser.add_argument('--workload',default='escape',choices=['escape','reverse_clusters','utf16_length','char_length','dictionary'])
args=parser.parse_args()
(root/'results').mkdir(exist_ok=True)
output=root/'results'/f'text-profile-{args.binary.resolve().parent.parent.name}-{args.workload}.txt'
with tempfile.TemporaryDirectory(dir=root/'build') as directory:
 env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache','REOVIM_TEXT_PROFILE':args.workload}
 with open(directory+'/log','w') as log:
  process=subprocess.Popen([str(args.binary.resolve()),'--headless','-u','NONE','-i','NONE','-c','luafile '+str(root/'tests/text_bench.lua'),'-c','if v:errmsg != "" | cquit 1 | endif','-c','qa!'],cwd=directory,env=env,stdout=log,stderr=log)
  try:
   subprocess.run(['sample',str(process.pid),'5','-file',str(output)],check=True)
   if process.wait(timeout=120):raise RuntimeError(Path(directory+'/log').read_text())
  finally:
   if process.poll() is None:process.terminate();process.wait()
print(output)
