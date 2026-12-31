"""Compare real FLASH editing with the user-provided PTY harness."""
from pathlib import Path
import sys,os,json,hashlib,statistics,tempfile,subprocess
import argparse
parser=argparse.ArgumentParser(description='Reuse the external FLASH PTY harness without changing its files.')
parser.add_argument('--harness',type=Path,required=True,help='Directory containing editor_performance.py')
parser.add_argument('--reference-binary',type=Path,required=True)
parser.add_argument('--samples',type=int,default=7)
parser.add_argument('--output',type=Path,help='New output report path; preserves the default historical checkpoint path')
parser.add_argument('--cached-original',type=Path,help='Completed same-driver C reference samples; reuse only with unchanged config/fixture/build')
args=parser.parse_args()
if args.samples<3:parser.error('at least three samples are required')
root=Path(__file__).resolve().parents[1]
output=args.output.resolve() if args.output else root/'results/input314-reference-e2e.json'
output.parent.mkdir(parents=True,exist_ok=True)
sys.path.insert(0,str(args.harness.resolve()))
import editor_performance as bench
cached=json.loads(args.cached_original.read_text()) if args.cached_original else None
base=Path(cached['base']) if cached else Path(tempfile.mkdtemp(prefix='reovim-e2e-isolate-'))
project=base/'project';project.mkdir(exist_ok=True);subprocess.run(['git','init','-q',str(project)],check=True)
bench.DRIVER=bench.DRIVER.replace('redraw!','redraw')
bench.DRIVER=bench.DRIVER.replace('    let t = reltime()\n    for i in range(1,600)', "    for blob_bytes in [4, 256, 65536]\n      let g:blob_a = list2blob(repeat(range(0,255), blob_bytes == 4 ? 1 : blob_bytes/256))\n      if blob_bytes == 4\n        let g:blob_a = g:blob_a[0:3]\n      endif\n      let g:blob_b = copy(g:blob_a)\n      let matches = 0\n      let t = reltime()\n      for pass in range(1,2000)\n        let matches += (g:blob_a ==# g:blob_b)\n      endfor\n      let g:bench_metrics['blob_equal_'.blob_bytes.'_ms'] = reltimefloat(reltime(t))*1000\n      if matches != 2000\n        throw 'blob equality mismatch'\n      endif\n    endfor\n"+'    let t = reltime()\n    for i in range(1,600)')
bench.DRIVER=bench.DRIVER.replace('    let t = reltime()\n    for i in range(1,600)', "    for seed in ['abcdefgh', '한글🙂é']\n      let t = reltime()\n      for pass in range(1,20000)\n        let g:repeat_out = repeat(seed,128)\n      endfor\n      let g:bench_metrics['repeat_'.strlen(seed).'_ms'] = reltimefloat(reltime(t))*1000\n      if g:repeat_out != join(repeat([seed],128),'')\n        throw 'repeat output mismatch'\n      endif\n    endfor\n"+'    let t = reltime()\n    for i in range(1,600)')
bench.DRIVER=bench.DRIVER.replace('    let t = reltime()\n    for i in range(1,600)', "    let g:map_source = range(0,1999)\n    let t = reltime()\n    for pass in range(1,20)\n      let g:map_out = map(copy(g:map_source),'v:val + 1')\n    endfor\n    let g:bench_metrics['map_20x2k_ms'] = reltimefloat(reltime(t))*1000\n    if len(g:map_out) != 2000 || g:map_out[-1] != 2000\n      throw 'map mismatch'\n    endif\n"+'    let t = reltime()\n    for i in range(1,600)')
bench.DRIVER=bench.DRIVER.replace('    let g:bench_step = 0', "    for suffix_bytes in [16,4096]\n      let completion_text = 'filetype plugin '.repeat('x',suffix_bytes)\n      let expected = getcompletion(completion_text,'cmdline')\n      let t = reltime()\n      for pass in range(1,500)\n        let completed = getcompletion(completion_text,'cmdline')\n      endfor\n      let g:bench_metrics['filetype_completion_'.suffix_bytes.'_ms'] = reltimefloat(reltime(t))*1000\n      if completed != expected\n        throw 'filetype completion mismatch'\n      endif\n    endfor\n    let g:bench_step = 0")
bench.DRIVER=bench.DRIVER.replace('    let g:bench_step = 0', "    for suffix_bytes in [16,4096]\n      let completion_text = 'argdelete one'.repeat(' ',suffix_bytes).'unlikely'\n      let expected = getcompletion(completion_text,'cmdline')\n      let t = reltime()\n      for pass in range(1,500)\n        let completed = getcompletion(completion_text,'cmdline')\n      endfor\n      let g:bench_metrics['argdelete_completion_'.suffix_bytes.'_ms'] = reltimefloat(reltime(t))*1000\n      if completed != expected\n        throw 'argdelete completion mismatch'\n      endif\n    endfor\n    let g:bench_step = 0")
(base/'driver.vim').write_text(bench.DRIVER)
binaries={'reference':args.reference_binary.resolve(),'optimized':root/'build/reovim/bin/nvim'}
# Past snapshot already measured separately; isolate identical C objects here.
wrappers={}
for name,binary in binaries.items():
 wrapper=base/name
 wrapper.write_text('#!/bin/sh\nexport VIMRUNTIME="'+str(root/'upstream/neovim/runtime')+'"\nexec "'+str(binary)+'" "$@"\n')
 wrapper.chmod(0o755);wrappers[name]=str(wrapper)
normal=bench.shutil.which
report={'base':str(base),'config':str(bench.PROFILES['flash']),'config_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=bench.ROOT,text=True).strip(),'driver_sha256':hashlib.sha256(bench.DRIVER.encode()).hexdigest(),'binaries':{n:{'path':str(p),'sha256':hashlib.sha256(p.read_bytes()).hexdigest()} for n,p in binaries.items()},'samples':args.samples,'runs':{},'summary':{},'scope':'Same-session external PTY benchmark, actual FLASH config, 120x40 terminal, incremental redraw, no LSP or physical input injection.'}
if cached:
 assert cached['samples']>=args.samples
 for case in ('python_2k', 'unicode_2k'):
  reference = cached['runs'].get(case, {}).get('reference', [])
  if len(reference) < cached['samples']:
   raise ValueError(f'Incomplete {case} reference: {len(reference)} of {cached["samples"]} samples')
 for key in ('config','config_commit','driver_sha256'):assert cached[key]==report[key],key
 assert cached['binaries']['reference']['sha256']==report['binaries']['reference']['sha256']
 changed=subprocess.check_output(['git','diff','--name-only','HEAD','--','nvim','tests/editor_performance.py','tests/editor_lsp_performance.py'],cwd=bench.ROOT,text=True)
 assert not changed,changed
 report['original_C_reused_from']=str(args.cached_original.resolve())
 report['scope']='Cached original C reference versus newly measured final; matching source/binary/config commit/driver/fixture identity, not same-session paired timings.'
serial=max((int(p.name.rsplit("-",1)[-1]) for p in base.iterdir() if p.is_dir() and p.name.rsplit("-",1)[-1].isdigit()),default=0)
for case,unicode in [('python_2k',False),('unicode_2k',True)]:
 fixture=project/(case+'.py')
 fixture.write_text(''.join(f'value_{i} = '+(repr('한글🙂é '*20) if unicode else str(i))+'\n' for i in range(60000 if case=='large_60k' else 2000)))
 report.setdefault('fixtures',{})[case]={'sha256':hashlib.sha256(fixture.read_bytes()).hexdigest(),'bytes':fixture.stat().st_size}
 report['runs'][case]={n:[] for n in binaries}
 if cached:
  assert cached['fixtures'][case]==report['fixtures'][case],case
  report['runs'][case]['reference']=cached['runs'][case]['reference']
 for rep in range(args.samples):
  names=list(binaries);names=names[rep%len(names):]+names[:rep%len(names)]
  if len(names) > 2 and rep%2:names.reverse()
  for name in names:
   if cached and name=='reference':continue
   bench.shutil.which=lambda tool:wrappers[name] if tool=='nvim' else normal(tool)
   serial+=1;d=bench.run('flash',fixture,base,serial)
   report['runs'][case][name].append(d)
   print(case,name,rep+1,'cursor',round(d['cursor_600_ms'],2),'edits',round(d['edits_100_ms'],2),flush=True)
   output.write_text(json.dumps(report,indent=2)+'\n')
 report['summary'][case]={n:{key:statistics.median(r[key] for r in rows) for key in rows[0] if key.endswith('_ms') or key.endswith('_mib')} for n,rows in report['runs'][case].items()}
 output.write_text(json.dumps(report,indent=2)+'\n')

report["scope"] += " Covers the 2,000-line Python and Unicode fixtures."
output.write_text(json.dumps(report,indent=2)+"\n")
assert all(hashlib.sha256(p.read_bytes()).hexdigest()==report["binaries"][n]["sha256"] for n,p in binaries.items())
