"""Compare real FLASH editing with the user-provided PTY harness."""
from pathlib import Path
import sys,os,json,hashlib,statistics,tempfile,subprocess
import argparse
parser=argparse.ArgumentParser(description='Reuse the external FLASH PTY harness without changing its files.')
parser.add_argument('--harness',type=Path,required=True,help='Directory containing editor_performance.py')
parser.add_argument('--reference-binary',type=Path,required=True)
parser.add_argument('--control-binary',type=Path)
parser.add_argument('--samples',type=int,default=7)
args=parser.parse_args()
if args.samples<3:parser.error('at least three samples are required')
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(args.harness.resolve()))
import editor_performance as bench
base=Path(tempfile.mkdtemp(prefix='reovim-e2e-isolate-'))
project=base/'project';project.mkdir();subprocess.run(['git','init','-q',str(project)],check=True)
bench.DRIVER=bench.DRIVER.replace('redraw!','redraw')
(base/'driver.vim').write_text(bench.DRIVER)
binaries={'reference':args.reference_binary.resolve(),'optimized':root/'build/reovim/bin/nvim'}
if args.control_binary:binaries={'control':args.control_binary.resolve(),**binaries}
wrappers={}
for name,binary in binaries.items():
 wrapper=base/name
 wrapper.write_text('#!/bin/sh\nexport VIMRUNTIME="'+str(root/'upstream/neovim/runtime')+'"\nexec "'+str(binary)+'" "$@"\n')
 wrapper.chmod(0o755);wrappers[name]=str(wrapper)
normal=bench.shutil.which
report={'base':str(base),'config':str(bench.PROFILES['flash']),'config_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=bench.ROOT,text=True).strip(),'driver_sha256':hashlib.sha256(bench.DRIVER.encode()).hexdigest(),'binaries':{n:{'path':str(p),'sha256':hashlib.sha256(p.read_bytes()).hexdigest()} for n,p in binaries.items()},'samples':args.samples,'runs':{},'summary':{},'scope':'Same-session external PTY benchmark, actual FLASH config, 120x40 terminal, incremental redraw, no LSP or physical input injection.'}
serial=0
for case,unicode in [('python_2k',False),('unicode_2k',True)]:
 fixture=project/(case+'.py')
 fixture.write_text(''.join(f'value_{i} = '+(repr('한글🙂é '*20) if unicode else str(i))+'\n' for i in range(2000)))
 report.setdefault('fixtures',{})[case]={'sha256':hashlib.sha256(fixture.read_bytes()).hexdigest(),'bytes':fixture.stat().st_size}
 report['runs'][case]={n:[] for n in binaries}
 for rep in range(args.samples):
  names=list(binaries);names=names[rep%len(names):]+names[:rep%len(names)]
  if len(names) > 2 and rep%2:names.reverse()
  for name in names:
   bench.shutil.which=lambda tool:wrappers[name] if tool=='nvim' else normal(tool)
   serial+=1;d=bench.run('flash',fixture,base,serial)
   report['runs'][case][name].append(d)
   print(case,name,rep+1,'cursor',round(d['cursor_600_ms'],2),'edits',round(d['edits_100_ms'],2),flush=True)
   (root/'results/practical-benchmark.json').write_text(json.dumps(report,indent=2)+'\n')
 report['summary'][case]={n:{key:statistics.median(r[key] for r in rows) for key in rows[0] if key.endswith('_ms') or key.endswith('_mib')} for n,rows in report['runs'][case].items()}
 (root/'results/practical-benchmark.json').write_text(json.dumps(report,indent=2)+'\n')
assert all(hashlib.sha256(p.read_bytes()).hexdigest()==report['binaries'][n]['sha256'] for n,p in binaries.items())
print(json.dumps(report['summary'],indent=2),flush=True)
