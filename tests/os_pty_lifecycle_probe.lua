local uv,rows=vim.uv,{}
local function row(...) rows[#rows+1]={...} end
local function done(text,needle)
  return vim.wait(5000,function() return text.output:find(needle,1,true)~=nil end,10)
end
if vim.fn.has('unix')==1 then
  local dir=vim.fn.tempname()
  assert(uv.fs_mkdir(dir,448))
  local child=dir..'/child.sh'
  assert(vim.fn.writefile({
    'stty -echo',
    'printf "size "; stty size',
    'printf "tty "; test -t 0 && test -t 1 && test -t 2 && echo yes',
    'printf "env %s\\n" "$NVIM_PTY_PROBE"',
    'while IFS= read -r line; do',
    '  case "$line" in size) printf "changed "; stty size;;',
    '    bye) exit 17;; esac',
    'done',
  },child)==0)
  for _,dim in ipairs({{80,24},{13,3},{132,47}}) do
    local text={output=''}
    local id=vim.fn.jobstart({'/bin/sh',child},{
      pty=true,width=dim[1],height=dim[2],cwd=dir,env={NVIM_PTY_PROBE='λ'},
      on_stdout=function(_,lines)text.output=text.output..table.concat(lines,'\n')end,
    })
    assert(id>0)
    assert(done(text,'env λ'),text.output)
    local info=vim.api.nvim_get_chan_info(id)
    row('initial size',dim,text.output:match('size (%d+ %d+)'),text.output:find('tty yes',1,true)~=nil)
    row('terminal name',type(info.pty),type(info.pty)=='string' and vim.fn.getftype(info.pty) or '')
    local w,h=dim[2]+3,dim[1]+2
    row('resize',vim.fn.jobresize(id,w,h))
    assert(vim.fn.chansend(id,'size\n')>0)
    assert(done(text,'changed '..h..' '..w),text.output)
    row('resized',text.output:match('changed (%d+ %d+)'))
    assert(vim.fn.chansend(id,'bye\n')>0)
    row('exit',vim.fn.jobwait({id},5000)[1])
  end
  for _,status in ipairs({0,7,42}) do
    local captured={}
    local job=vim.fn.jobstart({'/bin/sh','-c','printf "final-λ"; exit '..status},{pty=true,on_stdout=function(_,lines)
      captured[#captured+1]=table.concat(lines,'\n')
    end})
    assert(job>0)
    row('exit flush',vim.fn.jobwait({job},5000)[1],table.concat(captured):find('final-λ',1,true)~=nil)
  end
  -- Keep the slave open after the child exits. The stream cannot signal EOF yet,
  -- so process teardown must drain the master, including Linux's explicit poll.
  local producer=dir..'/producer.lua'
  assert(vim.fn.writefile({
    "io.stdout:setvbuf('no'); io.write('READY'); io.stdin:read('*l')",
    "local n=tonumber(arg[1]); io.write(('0123456789abcdef'):rep(math.ceil(n/16)):sub(1,n),'END')",
  },producer)==0)
  for _,size in ipairs({1,4095,4096,8193,65537,131071}) do
    local text={output=''}
    local job=vim.fn.jobstart({'/bin/sh','-c','stty -echo -opost; exec "$@"','sh',
      vim.v.progpath,'-l',producer,tostring(size)},{
      pty=true,on_stdout=function(_,lines)text.output=text.output..table.concat(lines,'\n')end,
    })
    assert(job>0 and done(text,'READY'),text.output)
    local slave=assert(uv.fs_open(vim.api.nvim_get_chan_info(job).pty,'r',0))
    assert(vim.fn.chansend(job,'go\n')>0)
    local status=vim.fn.jobwait({job},5000)[1]
    assert(uv.fs_close(slave))
    local expected='READY'..('0123456789abcdef'):rep(math.ceil(size/16)):sub(1,size)..'END'
    assert(status==0 and text.output==expected,('PTY drain %d: status %d, received %d'):format(size,status,#text.output))
    row('drained after exit',size,#text.output,vim.fn.sha256(text.output))
  end
  assert(vim.fn.delete(dir,'rf')==0)
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
