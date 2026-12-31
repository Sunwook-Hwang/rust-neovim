from pathlib import Path
import subprocess,os,json,hashlib,sys
r=Path(__file__).resolve().parents[1];o=r/'build/input314-review';bins={'original_c':r/'build/baseline/bin/nvim','first_stage':o/'first-stage-nvim','final':r/'build/reovim/bin/nvim'};digraph={}
for n,b in bins.items():
 p=o/(n+'-all-digraphs.bin');env=os.environ|{'VIMRUNTIME':str(r/'upstream/neovim/runtime'),'REOVIM_REPORT':str(p)}
 code='lua local ok,e=xpcall(function() dofile('+json.dumps(str(r/'tests/digraph_exhaustive_probe.lua'), ensure_ascii=False)+') end,debug.traceback);if not ok then io.stderr:write(e);vim.cmd("cquit 1") end'
 subprocess.run([str(b),'--headless','-u','NONE','-i','NONE','-c',code],env=env,check=True,capture_output=True,timeout=60);assert p.stat().st_size==1048576;digraph[n]=hashlib.sha256(p.read_bytes()).hexdigest()
assert len(set(digraph.values()))==1;print('Exhaustive digraph original/first/final:262144 values each matched',digraph,flush=True)
subprocess.run([sys.executable,'scripts/regex_probe_verify.py','--probe','tests/editing_input_probe.lua'],cwd=r,check=True)
(r/'results/input314-native-checks.json').write_text(json.dumps({'digraph_values_each':262144,'sha256':digraph,'input_probe_records_each':len(json.loads((r/'results/baseline-regex.json').read_text()))},indent=2)+'\n')
