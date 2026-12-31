local uv,rows=vim.uv,{}
local function row(...) rows[#rows+1]={...} end
local function start(argv, options)
  local chunks={}
  local opts=vim.tbl_extend('force',{pty=true,on_stdout=function(_,data)
    chunks[#chunks+1]=table.concat(data,'\n')
  end}, options or {})
  local id=vim.fn.jobstart(argv,opts)
  assert(id>0)
  local code=vim.fn.jobwait({id},5000)[1]
  assert(code~=-1)
  return code,(table.concat(chunks):gsub('\r\n','\n'))
end
if vim.fn.has('unix')==1 then
  local dir=vim.fn.tempname();assert(uv.fs_mkdir(dir,448))
  local code,text=start({'/bin/sh','-c','stty -a'},{width=71,height=19})
  -- Some BSD stty variants wrap control characters across lines.
  row('termios',code,text)
  for _,flags in ipairs({{}, {clear_env=true}, {clear_env=true,env={LANG='C',REOVIM_PTY_ARG='λ'}},
                          {env={REOVIM_PTY_ARG='π'}}, {cwd=dir}}) do
    flags.cwd=flags.cwd or dir
    local opts=vim.deepcopy(flags)
    local s,r=start({'/bin/sh','-c','printf "%s\\n" "$PWD" "$REOVIM_PTY_ARG" "$#" "$1" "$2"',
      'sh','two words','α'},opts)
    row('child context',s,r:gsub(dir,'<cwd>',1))
  end
  for _,n in ipairs({0,1,7,63,122,127}) do
    local s,r=start({'/bin/sh','-c','printf "exited"; exit '..n})
    row('exit',n,s,r)
  end
  for _,sig in ipairs({'TERM','KILL','HUP'}) do
    local s,r=start({'/bin/sh','-c','printf "signal"; kill -'..sig..' $$'})
    row('signaled',sig,s,r)
  end
  local invalid=dir..'/invalid'
  assert(vim.fn.writefile({'#!/no-such-pty-probe-interpreter'},invalid)==0)
  assert(uv.fs_chmod(invalid,493))
  local status=start({invalid})
  assert(status==122)
  row('failed exec',status)
  -- Independent jobs can exit before the loop dispatches any SIGCHLD notifications.
  local jobs,statuses={},{}
  for i=1,24 do
    local k=i
    jobs[i]=vim.fn.jobstart({'/bin/sh','-c','read gate; exit '..k},{
      pty=true,on_exit=function(_,code)statuses[k]=code end,
    })
    assert(jobs[i]>0)
  end
  for _,id in ipairs(jobs) do assert(vim.fn.chansend(id,'go\n')>0) end
  vim.fn.jobwait(jobs,5000)
  assert(vim.wait(5000,function()return vim.tbl_count(statuses)==24 end))
  for i=1,24 do assert(statuses[i]==i);row('parallel exit',i,statuses[i])end
  assert(vim.fn.delete(dir,'rf')==0)
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
