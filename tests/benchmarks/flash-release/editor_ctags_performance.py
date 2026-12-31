"""Continue historical ctags comparison with current FLASH and Vim configs."""
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import tempfile
import editor_performance as bench

EXTRA = r'''
function! BenchJump() abort
  let t = reltime()
  call feedkeys('gd', 'xt')
  let wait = reltime()
  while expand('%:t') !=# 'module_099.py'
    if reltimefloat(reltime(wait)) > 10 | throw 'gd timeout' | endif
    sleep 1m
  endwhile
  redraw!
  if getline('.') !~# '^def function_099_009('
    throw 'gd wrong definition: '.getline('.')
  endif
  return reltimefloat(reltime(t))*1000
endfunction
function! BenchTags(timer) abort
  try
    let origin = expand('%:p')
    call cursor(1,1)
    let g:bench_metrics.cold_gd_ms = BenchJump()
    let samples = []
    for i in range(1,20)
      execute 'edit '.fnameescape(origin)
      call cursor(1,1)
      call add(samples, BenchJump())
    endfor
    let g:bench_metrics.warm_gd_samples_ms = samples
    let samples = sort(copy(samples), 'f')
    let g:bench_metrics.warm_gd_ms = (samples[9]+samples[10])/2
    execute 'edit '.fnameescape(origin)
    call BenchRun(0)
  catch
    let g:bench_metrics.exception = v:exception
    call BenchFinish(0)
  endtry
endfunction
'''
if __name__=='__main__':
    import argparse
    parser=argparse.ArgumentParser(); parser.add_argument('--runs',type=int,default=7); parser.add_argument('--output',required=True)
    args=parser.parse_args()
    base=Path(tempfile.mkdtemp(prefix='flash-ctags-performance-'))
    project=base/'project'; project.mkdir()
    subprocess.run(['git','init','-q',str(project)],check=True)
    for i in range(100):
        (project/f'module_{i:03}.py').write_text(''.join(f'def function_{i:03}_{j:03}(value=0):\n    return value + {j}\n\n' for j in range(10)))
    fixture=project/'main.py'; fixture.write_text('function_099_009()\n'+''.join(f'value_{i} = {i}\n' for i in range(1,2000)))
    (base/'driver.vim').write_text(bench.DRIVER.replace("timer_start(500, function('BenchRun'))", "timer_start(500, function('BenchTags'))")+EXTRA)
    bench.PROFILES={k:v for k,v in bench.PROFILES.items() if k!='pvi'}
    report={'date':'2026-10-03','revision':subprocess.check_output(['git','rev-parse','HEAD'],cwd=bench.ROOT,text=True).strip(),
            'ctags':subprocess.check_output(['ctags','--version'],text=True).splitlines()[0],
            'fixture':{'modules':100,'functions':1000,'main_sha256':hashlib.sha256(fixture.read_bytes()).hexdigest()},'runs':{k:[] for k in bench.PROFILES},'summary':{}}
    for repetition in range(args.runs):
        order=list(bench.PROFILES)
        if repetition%2: order.reverse()
        for profile in order:
            data=bench.run(profile,fixture,base,repetition)
            report['runs'][profile].append(data)
            print(f'{profile} {repetition+1}/{args.runs}: cold gd={data["cold_gd_ms"]:.2f}, warm gd={data["warm_gd_ms"]:.2f} ms',flush=True)
            Path(args.output).write_text(json.dumps(report,indent=2)+'\n')
    for profile,runs in report['runs'].items():
        report['summary'][profile]={key:{'median':statistics.median([r[key] for r in runs]),'min':min(r[key] for r in runs),'max':max(r[key] for r in runs)} for key in runs[0] if key.endswith('_ms') or key.endswith('_mib')}
    Path(args.output).write_text(json.dumps(report,indent=2)+'\n')
