"""Attribution-only FLASH profiles; profiler timings are never acceptance benchmarks."""
import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--harness', type=Path, required=True)
parser.add_argument('--binary', type=Path, required=True)
args = parser.parse_args()
sys.path.insert(0, str(args.harness.resolve()))
import editor_performance as bench

binary = args.binary.resolve()
identity = hashlib.sha256(binary.read_bytes()).hexdigest()
base = Path(tempfile.mkdtemp(prefix='reovim-layer-profile-'))
registration = base / 'callbacks.lua'
registration.write_text(r'''local original = vim.api.nvim_create_autocmd
local function pack(...) return {n=select('#',...),...} end
local function wrap(fn,key)
  return function(...)
    if not _G.ReovimCallbackStats then return fn(...) end
    local start=vim.uv.hrtime()
    local result=pack(pcall(fn,...))
    local elapsed=(vim.uv.hrtime()-start)/1e6
    local item=_G.ReovimCallbackStats[key] or {calls=0,inclusive_ms=0,max_ms=0}
    item.calls=item.calls+1;item.inclusive_ms=item.inclusive_ms+elapsed;item.max_ms=math.max(item.max_ms,elapsed)
    _G.ReovimCallbackStats[key]=item
    if not result[1] then error(result[2],0) end
    return unpack(result,2,result.n)
  end
end
vim.api.nvim_create_autocmd=function(events,opts)
  if type(opts.callback)=='function' then
    local info=debug.getinfo(opts.callback,'S')
    local names=type(events)=='table' and table.concat(events,',') or events
    opts.callback=wrap(opts.callback,'autocmd:'..names..':'..info.short_src..':'..info.linedefined)
  end
  return original(events,opts)
end
_G.ReovimProfileGlobals=function()
  for name,fn in pairs(_G) do
    if type(fn)=='function' and name:match('^Nopack') then _G[name]=wrap(fn,'global:'..name) end
  end
end
''')
original_config = bench.PROFILES['flash']
loader = base / 'init.lua'
loader.write_text('dofile('+json.dumps(str(registration), ensure_ascii=False)+')\ndofile('+json.dumps(str(original_config), ensure_ascii=False)+')\nReovimProfileGlobals()\n')
bench.PROFILES['flash'] = loader
lua = base / 'profile.lua'
lua.write_text('''local profile = require('jit.profile')
local states, stacks = {}, {}
_G.ReovimCallbackStats = {}
profile.start('fi1',function(th,n,state)
  states[state]=(states[state] or 0)+n
  local key=state..':'..profile.dumpstack(th,'F',5)
  stacks[key]=(stacks[key] or 0)+n
end)
_G.ReovimProfileStop=function()
  profile.stop()
  vim.fn.writefile({vim.json.encode({vm_states=states,stacks=stacks,callbacks_inclusive=_G.ReovimCallbackStats})},vim.g.reovim_lua_profile)
end
''')
wrapper = base / 'nvim'
wrapper.write_text('#!/bin/sh\nexport VIMRUNTIME="'+str(root/'upstream/neovim/runtime')+'"\nexec "'+str(binary)+'" "$@"\n')
wrapper.chmod(0o755)
which, popen = bench.shutil.which, subprocess.Popen
bench.shutil.which = lambda tool: str(wrapper) if tool == 'nvim' else which(tool)
report = {'binary_sha256': identity, 'binary': str(binary), 'base': str(base),
          'scope': 'Attribution only: original FLASH, 4000 cursor/redraw steps plus original edits/window/event phases; profiling overhead present; no LSP.',
          'caveats': ['Vimscript total is inclusive; self still contains native builtins/redraw and is not interpreter CPU.',
                      'LuaJIT C VM samples include delegated core work and waiting; they are not Lua CPU.',
                      'Native inclusive stack counts overlap. Sampling covers a five-second window, not exclusively cursor phase.'],
          'original_config': str(original_config), 'profiles': {}}
try:
    for name, unicode in [('python', False), ('unicode', True)]:
        output = root/'results'/('layer-profile-'+name)
        output.mkdir(parents=True, exist_ok=True)
        fixture = base/(name+'.py')
        fixture.write_text(''.join(f'value_{i} = '+(repr('한글🙂é '*20) if unicode else str(i))+'\n' for i in range(2000)))
        driver = bench.DRIVER.replace('redraw!', 'redraw').replace('range(1,600)', 'range(1,4000)').replace('call cursor(i,1)', 'call cursor((i % 600)+1,1)')
        driver = driver.replace('function! BenchReady(timer) abort', 'function! BenchReady(timer) abort\n  profile start '+str(output/'vimscript.txt')+'\n  profile func *\n  profile file *')
        driver = driver.replace('function! BenchRun(timer) abort', 'function! BenchRun(timer) abort\n  let g:reovim_lua_profile = '+json.dumps(str(output/'luajit.json'), ensure_ascii=False)+'\n  lua dofile('+json.dumps(str(lua), ensure_ascii=False)+')')
        driver = driver.replace('  qa!', '  lua ReovimProfileStop()\n  profile pause\n  profile dump\n  qa!')
        (base/'driver.vim').write_text(driver)
        threads, errors = [], []
        def capture(command, *positional, **keywords):
            process = popen(command, *positional, **keywords)
            if command[0] == str(wrapper):
                def sample():
                    try:
                        time.sleep(1)
                        rows = subprocess.check_output(['ps','-axo','pid=,ppid='],text=True)
                        children=[pid for pid,parent in (row.split() for row in rows.splitlines()) if int(parent)==process.pid]
                        assert len(children)==1, children
                        subprocess.run(['sample',children[0],'5','-file',str(output/'native.txt')],check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
                    except Exception as error:
                        errors.append(str(error))
                thread=threading.Thread(target=sample);thread.start();threads.append(thread)
            return process
        subprocess.Popen = capture
        try:
            diagnostic = bench.run('flash',fixture,base,1)
        finally:
            for thread in threads: thread.join()
            subprocess.Popen = popen
        assert not errors, errors
        report['profiles'][name]={'diagnostic_only_metrics':diagnostic,'driver_sha256':hashlib.sha256(driver.encode()).hexdigest(),'fixture_sha256':hashlib.sha256(fixture.read_bytes()).hexdigest(),
                                  'files':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in output.iterdir()}}
        (root/'results/layer-profile.json').write_text(json.dumps(report,indent=2)+'\n')
        print(name,'profile completed',flush=True)
finally:
    subprocess.Popen = popen
    bench.shutil.which = which
    bench.PROFILES['flash'] = original_config
assert hashlib.sha256(binary.read_bytes()).hexdigest()==identity
print('RESULT',root/'results/layer-profile.json',flush=True)
