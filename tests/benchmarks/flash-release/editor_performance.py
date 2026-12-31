"""Private benchmark harness: identical PTY/Vimscript workloads, isolated state."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import pty
import select
import shutil
import statistics
import struct
import subprocess
import tempfile
import time
import fcntl
import termios

ROOT = Path(__file__).resolve().parents[1]
PROFILES = {'flash': ROOT/'nvim/.config/nvim/init.lua', 'pvi': ROOT/'nvim-pack/.config/nvim-pack/init.lua', 'vimrc': ROOT/'vim/.vimrc'}
DRIVER = r'''
let g:bench_metrics = {}
function! BenchReady(timer) abort
  redraw!
  call writefile(['ready'], $BENCH_READY)
  call timer_start(500, function('BenchRun'))
endfunction
function! BenchRun(timer) abort
  try
    let g:bench_metrics.lines = line('$')
    let g:bench_metrics.theme = get(g:, 'colors_name', '')
    let g:bench_metrics.restricted = get(b:, 'nopack_large_file', get(b:, 'large_file', 0))
    let g:bench_metrics.lsp_clients = has('nvim') ? luaeval('#vim.lsp.get_clients()') : 0
    let t = reltime()
    for i in range(1,600)
      call cursor(i,1)
      doautocmd <nomodeline> CursorMoved
      redraw!
    endfor
    let g:bench_metrics.cursor_600_ms = reltimefloat(reltime(t))*1000
    let t = reltime()
    for i in range(2,101)
      call setline(i, '# benchmark edit '.i)
      doautocmd <nomodeline> TextChanged
      redraw!
    endfor
    let g:bench_metrics.edits_100_ms = reltimefloat(reltime(t))*1000
    vsplit
    let t = reltime()
    for i in range(1,200)
      wincmd w
      redraw!
    endfor
    let g:bench_metrics.switches_200_ms = reltimefloat(reltime(t))*1000
    let g:bench_step = 0
    let g:bench_time = reltime()
    call timer_start(1, function('BenchStep'))
  catch
    let g:bench_metrics.exception = v:exception
    call BenchFinish(0)
  endtry
endfunction
function! BenchStep(timer) abort
  call cursor(601+g:bench_step, 1)
  redraw!
  let g:bench_step += 1
  if g:bench_step < 100
    call timer_start(1, function('BenchStep'))
  else
    let g:bench_metrics.event_loop_100_ms = reltimefloat(reltime(g:bench_time))*1000
    call timer_start(500, function('BenchFinish'))
  endif
endfunction
function! BenchFinish(timer) abort
  let g:bench_metrics.errmsg = v:errmsg
  let g:bench_metrics.config_ms = g:bench_config_ms
  let g:bench_metrics.final_cursor = line('.')
  let g:bench_metrics.windows = winnr('$')
  let g:bench_metrics.edits_valid = getline(2) ==# '# benchmark edit 2' && getline(101) ==# '# benchmark edit 101'
  call writefile([json_encode(g:bench_metrics)], $BENCH_RESULT)
  qa!
endfunction
augroup Bench
  autocmd!
  autocmd VimEnter * call timer_start(0, function('BenchReady'))
augroup END
'''

def run(profile, fixture, base, repetition):
    directory = base / f'{profile}-{fixture.name}-{repetition}'
    directory.mkdir()
    for item in ['config', 'data', 'state', 'cache']:
        (directory/item).mkdir()
    # Reuse installed packages, without editing installations or fetching anything.
    if profile == 'pvi':
        template=base/'packages'
        installed=Path.home()/'.local/share/nvim-pack/site/pack/core/opt'
        if not template.exists():
            subprocess.run(['cp','-cR',str(installed),str(template)],check=True)
        opt=directory/'data/nvim-pack/site/pack/core/opt'
        opt.parent.mkdir(parents=True)
        # vim.pack requires real plugin directories; only their common parent is linked.
        opt.symlink_to(template, target_is_directory=True)
        config=directory/'config/nvim-pack'
        config.mkdir()
        shutil.copyfile(Path.home()/'.config/nvim-pack/nvim-pack-lock.json', config/'nvim-pack-lock.json')
    ready, result = directory/'ready', directory/'result.json'
    env={**os.environ, 'TERM':'xterm-256color', 'LANG':'en_US.UTF-8', 'LC_ALL':'en_US.UTF-8',
         'NVIM_APPNAME':'nvim-pack' if profile=='pvi' else 'nvim', 'XDG_CONFIG_HOME':str(directory/'config'),
         'XDG_DATA_HOME':str(directory/'data'), 'XDG_STATE_HOME':str(directory/'state'), 'XDG_CACHE_HOME':str(directory/'cache'),
         'VIM_NOPACK_DATA':str(directory/'data/vim'), 'BENCH_READY':str(ready), 'BENCH_RESULT':str(result),
         'NVIM_LOG_FILE':str(directory/'nvim.log')}
    init=directory/'init.vim'
    if profile=='vimrc':
        load='source '+str(PROFILES[profile])
    else:
        prelude='vim.lsp.enable = function() end; vim.lsp.start = function() error("LSP disabled for benchmark") end; '
        if profile=='pvi':
            prelude+='local add = vim.pack.add; vim.pack.add = function(specs, opts) for _, s in ipairs(specs) do local name = s.name or s.src:match("/([^/]+)$"); assert(vim.fn.isdirectory(vim.fn.stdpath("data") .. "/site/pack/core/opt/" .. name)==1, "Missing installed package: " .. name) end; return add(specs, opts) end; '
        load='lua '+prelude+'dofile('+json.dumps(str(PROFILES[profile]))+')'
    init.write_text("let s:time = reltime()\n"+load+"\nlet g:bench_config_ms = reltimefloat(reltime(s:time))*1000\nset noswapfile noundofile\nset shortmess+=I\nsource "+str(base/'driver.vim')+'\n')
    master, slave=pty.openpty()
    fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack('HHHH',40,120,0,0))
    command=[shutil.which('vim' if profile=='vimrc' else 'nvim'), '-N', '-u', str(init), '-i', 'NONE', str(fixture)]
    started=time.monotonic()
    process=subprocess.Popen(command,stdin=slave,stdout=slave,stderr=slave,env=env,cwd=ROOT,start_new_session=True)
    os.close(slave)
    output=bytearray(); startup=None; rss=None; exitcode=None; usage=None
    try:
        while time.monotonic()-started < 40:
            if select.select([master],[],[],0.005)[0]:
                try: output.extend(os.read(master,65536))
                except OSError: pass
            if startup is None and ready.exists():
                startup=(time.monotonic()-started)*1000
                rss=int(subprocess.check_output(['ps','-o','rss=','-p',str(process.pid)],text=True).strip())/1024
            pid,status,resource=os.wait4(process.pid,os.WNOHANG)
            if pid:
                exitcode=os.waitstatus_to_exitcode(status); usage=resource; process.returncode=exitcode; break
        if exitcode is None: raise RuntimeError('Editor benchmark timed out: '+profile)
        if not result.exists():
            raise RuntimeError(f'{profile} failed (exit {exitcode}): '+output[-5000:].decode(errors='replace'))
        data=json.loads(result.read_text())
        data.update(startup_marker_ms=startup, peak_rss_mib=usage.ru_maxrss/(1024*1024), ready_rss_mib=rss,
                    total_cpu_ms=(usage.ru_utime+usage.ru_stime)*1000, exit_code=exitcode)
        assert exitcode==0 and not data.get('exception') and not data['errmsg'], data
        assert data['lsp_clients']==0 and data['edits_valid'] and data['final_cursor']==700 and data['windows']==2, data
        assert bool(data['restricted']) == (fixture.name == 'large_60k.py'), data
        return data
    finally:
        if process.returncode is None:
            process.kill(); process.wait()
        os.close(master)

if __name__=='__main__':
    parser=argparse.ArgumentParser(); parser.add_argument('--runs',type=int,default=7); parser.add_argument('--output',required=True)
    args=parser.parse_args()
    base=Path(tempfile.mkdtemp(prefix='flash-performance-'))
    (base/'driver.vim').write_text(DRIVER)
    small=base/'source_2k.py'; large=base/'large_60k.py'
    small.write_text(''.join(f'value_{i} = {i}\n' for i in range(2000)))
    large.write_text(''.join(f'value_{i} = {i}\n' for i in range(60000)))
    fixtures={'source_2k':small,'large_60k':large,'tracked_git':ROOT/'nvim/.config/nvim/lua/git.lua'}
    report={'date':'2026-10-03','revision':subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
            'platform':platform.platform(),'cpu_cores':os.cpu_count(),'memory_bytes':int(subprocess.check_output(['sysctl','-n','hw.memsize'],text=True).strip()),'machine':subprocess.check_output(['sysctl','-n','hw.model'],text=True).strip(),
            'versions':{tool:subprocess.check_output([tool,'--version'],text=True).splitlines()[0] for tool in ['nvim','vim','ctags']},
            'fixtures':{key:{'sha256':hashlib.sha256(file.read_bytes()).hexdigest(),'bytes':file.stat().st_size,'lines':len(file.read_text().splitlines())} for key,file in fixtures.items()},
            'runs':{},'summary':{}}
    packages=Path.home()/'.local/share/nvim-pack/site/pack/core/opt'
    report['packages']={p.name:subprocess.check_output(['git','-C',str(p),'rev-parse','HEAD'],text=True).strip() for p in packages.iterdir() if (p/'.git').exists()}
    for name, fixture in fixtures.items():
        report['runs'][name]={key:[] for key in PROFILES}
        for repetition in range(args.runs):
            order=list(PROFILES); shift=repetition%3; order=order[shift:]+order[:shift]
            for profile in order:
                data=run(profile,fixture,base,repetition)
                report['runs'][name][profile].append(data)
                print(f'{name} {profile} {repetition+1}/{args.runs}: cursor={data["cursor_600_ms"]:.1f} ms, peak={data["peak_rss_mib"]:.1f} MiB',flush=True)
                Path(args.output).write_text(json.dumps(report,indent=2)+'\n')
        report['summary'][name]={}
        for profile, runs in report['runs'][name].items():
            report['summary'][name][profile]={key:{'median':statistics.median([r[key] for r in runs]),'min':min(r[key] for r in runs),'max':max(r[key] for r in runs)} for key in runs[0] if key.endswith('_ms') or key.endswith('_mib')}
    Path(args.output).write_text(json.dumps(report,indent=2)+'\n')
    print('Results: '+args.output,flush=True)
