"""Private matched ty benchmark using actual FLASH/pvi configuration and gd mappings."""
import inspect,json,statistics,subprocess,tempfile,hashlib,shutil,os
from pathlib import Path
import editor_performance as bench
TY=shutil.which('ty');PYTHON=shutil.which('python3')
prelude='''local enable=vim.lsp.enable; vim.lsp.enable=function(names,...) if type(names)=='string' then if names=='ty' then return enable(names,...) end else for _,name in ipairs(names) do if name=='ty' then enable(name,...) end end end end; '''
postlude='''; local old=vim.lsp.config.ty.on_init; vim.lsp.config('ty', {cmd={%s,'server'},capabilities=vim.lsp.protocol.make_client_capabilities(),flags={debounce_text_changes=150},settings={ty={configuration={environment={python=%s}}}},on_init=function(c,...) if old then old(c,...) end; c.settings={ty={configuration={environment={python=%s}}}}; c.config.settings=vim.deepcopy(c.settings) end})'''%(json.dumps(TY),json.dumps(PYTHON),json.dumps(PYTHON))
source=inspect.getsource(bench.run)
source=source.replace('prelude=\'vim.lsp.enable = function() end; vim.lsp.start = function() error("LSP disabled for benchmark") end; \'','prelude=MATCHED_PRELUDE')
source=source.replace("+')'", "+')'+MATCHED_POSTLUDE")
source=source.replace("data['lsp_clients']==0","data['lsp_clients']==1")
context=dict(bench.__dict__,MATCHED_PRELUDE=prelude,MATCHED_POSTLUDE=postlude)
exec(source,context);run=context['run']
LUA=r'''
local function ms(t) return (vim.uv.hrtime()-t)/1e6 end
local function check(ok,message) assert(ok,message) end
local function rss()
 local output=vim.system({'ps','-axo','pid,ppid,rss,comm'},{text=true}):wait().stdout
 local parent=vim.fn.getpid();local editor,server
 for line in output:gmatch('[^\n]+') do
  local pid,ppid,memory,command=line:match('^%s*(%d+)%s+(%d+)%s+(%d+)%s+(.+)$')
  if tonumber(pid)==parent then editor=tonumber(memory)/1024 end
  if tonumber(ppid)==parent and command and command:match('ty$') then check(not server,'multiple ty processes');server=tonumber(memory)/1024 end
 end
 check(editor and server,'RSS sample missing');return editor,server
end
local function execute()
 local m=vim.g.bench_metrics
 local source=vim.api.nvim_get_current_buf();local origin=vim.api.nvim_buf_get_name(source)
 local started=vim.uv.hrtime()
 check(vim.wait(15000,function() local c=vim.lsp.get_clients({bufnr=source,name='ty'}) return #c==1 and c[1].initialized end,1),'ty attach timeout')
 m.attach_wait_ms=ms(started)
 local client=vim.lsp.get_clients({bufnr=source,name='ty'})[1]
 check(#vim.lsp.get_clients()==1,'unexpected extra LSP')
 check(client.config.cmd[1]==vim.env.BENCH_TY,'wrong server executable')
 check(client.config.root_dir==vim.fs.dirname(origin),'wrong project root')
 local caps=client.server_capabilities
 m.server_capabilities=caps;m.client_capabilities=client.config.capabilities;m.settings=client.settings
 m.sync_kind=type(caps.textDocumentSync)=='table' and caps.textDocumentSync.change or caps.textDocumentSync
 m.ty_command=client.config.cmd;m.python=vim.env.BENCH_PYTHON
 local function params() return {textDocument={uri=vim.uri_from_fname(origin)},position={line=1,character=15}} end
 local function request(method,p)
  local t=vim.uv.hrtime();local result=client:request_sync(method,p,10000,source)
  check(result and not result.err,'failed '..method);return ms(t),result.result
 end
 -- The first server request establishes usable analysis, beyond mere attachment.
 local value,result=request('textDocument/definition',params())
 check(result and #result==1,'definition count');check((result[1].uri or result[1].targetUri):match('module_099.py$'),'wrong definition')
 m.first_definition_request_ms=value
 local samples={};for _=1,20 do local elapsed,r=request('textDocument/definition',params());check(r and #r==1,'definition changed');table.insert(samples,elapsed) end
 m.definition_request_samples_ms=vim.list_slice(samples);table.sort(samples);m.definition_request_ms=(samples[10]+samples[11])/2
 check(client:supports_method('textDocument/completion'),'completion unsupported')
 samples={};for _=1,20 do local elapsed,r=request('textDocument/completion',params());local items=r and (r.items or r);check(items and #items>0,'empty completion');m.completion_items=#items;table.insert(samples,elapsed) end
 m.completion_samples_ms=vim.list_slice(samples);table.sort(samples);m.completion_ms=(samples[10]+samples[11])/2
 local function jump()
  vim.api.nvim_win_set_cursor(0,{2,15});local t=vim.uv.hrtime();vim.cmd('normal gd')
  check(vim.wait(10000,function() return vim.api.nvim_buf_get_name(0):match('module_099.py$')~=nil end,1),'mapped gd timeout')
  check(vim.api.nvim_get_current_line():match('^def function_099_009'),'mapped gd wrong target');vim.cmd('redraw!');return ms(t)
 end
 m.first_mapped_gd_ms=jump();samples={}
 for _=1,20 do vim.cmd.edit(vim.fn.fnameescape(origin));table.insert(samples,jump()) end
 m.mapped_gd_samples_ms=vim.list_slice(samples);table.sort(samples);m.mapped_gd_ms=(samples[10]+samples[11])/2
 vim.cmd.edit(vim.fn.fnameescape(origin))
 samples={}
 for _=1,5 do
  local t=vim.uv.hrtime();vim.api.nvim_buf_set_lines(source,1,2,false,{'answer = benchmark_missing_symbol'})
  vim.cmd('doautocmd <nomodeline> TextChanged');vim.cmd('write')
  check(vim.wait(10000,function() for _,d in ipairs(vim.diagnostic.get(source)) do if d.message:find('benchmark_missing_symbol',1,true) then return true end end return false end,1),'diagnostic update timeout')
  table.insert(samples,ms(t))
  t=vim.uv.hrtime();vim.api.nvim_buf_set_lines(source,1,2,false,{'answer = function_099_009(3)'})
  vim.cmd('doautocmd <nomodeline> TextChanged');vim.cmd('write')
  check(vim.wait(10000,function() return #vim.diagnostic.get(source)==0 end,1),'diagnostic clear timeout')
  m.diagnostic_clear_samples_ms=m.diagnostic_clear_samples_ms or {};table.insert(m.diagnostic_clear_samples_ms,ms(t))
 end
 m.diagnostic_error_samples_ms=vim.list_slice(samples);table.sort(samples);m.diagnostic_error_ms=samples[3]
 local clear=vim.list_slice(m.diagnostic_clear_samples_ms);table.sort(clear);m.diagnostic_clear_ms=clear[3]
 m.editor_settled_rss_mib,m.ty_settled_rss_mib=rss();m.sampled_combined_rss_mib=m.editor_settled_rss_mib+m.ty_settled_rss_mib
 check(client==vim.lsp.get_clients({bufnr=source,name='ty'})[1] and not client:is_stopped(),'ty restarted or stopped')
 m.validated_jumps=21;m.validated_diagnostic_cycles=5
 vim.g.bench_metrics=m
 vim.fn.BenchRun(0)
end
local ok,err=xpcall(execute,debug.traceback)
if not ok then local m=vim.g.bench_metrics;m.exception=err;vim.g.bench_metrics=m;vim.fn.BenchFinish(0) end
'''
if __name__=='__main__':
 import argparse
 parser=argparse.ArgumentParser();parser.add_argument('--runs',type=int,default=7);parser.add_argument('--output',required=True);args=parser.parse_args()
 base=Path(tempfile.mkdtemp(prefix='flash-ty-performance-'));project=base/'project';project.mkdir();subprocess.run(['git','init','-q',str(project)],check=True)
 (project/'pyproject.toml').write_text('[project]\nname = "benchmark"\nversion = "0.0.0"\nrequires-python = ">=3.14"\n')
 for i in range(100): (project/f'module_{i:03}.py').write_text(''.join(f'def function_{i:03}_{j:03}(value: int = 0) -> int:\n    return value + {j}\n\n' for j in range(10)))
 fixture=project/'main.py';fixture.write_text('from module_099 import function_099_009\nanswer = function_099_009(3)\n'+''.join(f'value_{i} = {i}\n' for i in range(2,2000)))
 driver=bench.DRIVER.replace("timer_start(500, function('BenchRun'))","timer_start(500, function('BenchLsp'))")
 driver+='\nfunction! BenchLsp(timer) abort\nlua dofile('+json.dumps(str(base/'lsp.lua'))+')\nendfunction\n'
 (base/'driver.vim').write_text(driver);(base/'lsp.lua').write_text(LUA)
 os.environ.update(BENCH_TY=TY,BENCH_PYTHON=PYTHON);os.environ.pop('CONDA_PREFIX',None);os.environ.pop('VIRTUAL_ENV',None)
 report={'date':'2026-10-03','revision':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'ty':subprocess.check_output([TY,'--version'],text=True).strip(),'python':subprocess.check_output([PYTHON,'--version'],text=True).strip(),'ty_executable':TY,'python_executable':PYTHON,'fixture':{'modules':100,'functions':1000,'main_lines':2000,'sha256':hashlib.sha256(fixture.read_bytes()).hexdigest()},'runs':{'flash':[],'pvi':[]},'summary':{}}
 for rep in range(args.runs):
  for profile in (['flash','pvi'] if rep%2==0 else ['pvi','flash']):
   d=run(profile,fixture,base,rep);report['runs'][profile].append(d);print(profile,rep+1,'gd',d['mapped_gd_ms'],'diagnostic',d['diagnostic_error_ms'],flush=True);Path(args.output).write_text(json.dumps(report,indent=2)+'\n')
 for profile,runs in report['runs'].items():
  report['summary'][profile]={key:{'median':statistics.median([d[key] for d in runs]),'min':min(d[key] for d in runs),'max':max(d[key] for d in runs)} for key,value in runs[0].items() if (key.endswith('_ms') or key.endswith('_mib')) and isinstance(value,(float,int))}
 for field in ('client_capabilities','server_capabilities','settings','sync_kind','python','ty_command'):
  reference=report['runs']['flash'][0][field];assert all(d[field]==reference for runs in report['runs'].values() for d in runs),field
 report['matched_conditions_verified']=True
 Path(args.output).write_text(json.dumps(report,indent=2)+'\n')
