local rows, ns = {}, vim.api.nvim_create_namespace('shell stream display')
local root=vim.fn.tempname()
assert(vim.uv.fs_mkdir(root,448))
local script=root..'/print.lua'
assert(vim.fn.writefile({
  'local mode=arg[1]',
  'local function out(fd,text) fd:write(text); fd:flush(); vim.uv.sleep(4) end',
  'if mode=="mixed" then out(io.stdout,"one\\n"); out(io.stderr,"two\\n")',
  'elseif mode=="split" then out(io.stdout,"α-"); out(io.stdout,string.char(0xe2)); out(io.stdout,string.char(0x82)); out(io.stdout,string.char(0xac)); out(io.stdout,"!\\n")',
  'elseif mode=="invalid" then out(io.stderr,"before"); out(io.stderr,string.char(0xe2,0x82))',
  'elseif mode=="zero" then out(io.stdout,"left"..string.char(0).."right\\n")',
  'elseif mode=="large" then out(io.stdout,"FIRST\\n"); for i=1,9 do out(io.stdout,("x"):rep(2500).."\\n") end; out(io.stdout,"LAST\\n")',
  'end',
},script)==0)
vim.o.more=false
for _,mode in ipairs({'mixed','split','invalid','zero','large'}) do
  local events={}
  vim.ui_attach(ns,{ext_messages=true},function(event,kind,chunks)
    if event=='msg_show' then
      local pieces={}
      for _,chunk in ipairs(chunks) do pieces[#pieces+1]=chunk[2] end
      events[#events+1]={kind,table.concat(pieces)}
    end
    return true
  end)
  vim.cmd('!'..vim.fn.shellescape(vim.v.progpath)..' -l '..vim.fn.shellescape(script)..' '..mode)
  vim.wait(60)
  vim.cmd('redraw')
  vim.ui_detach(ns)
  local stdout,stderr,all={},{},{}
  for _,e in ipairs(events) do
    all[#all+1]=e[2]
    if e[1]=='shell_out' then stdout[#stdout+1]=e[2] end
    if e[1]=='shell_err' then stderr[#stderr+1]=e[2] end
  end
  local o,e=table.concat(stdout),table.concat(stderr)
  if mode=='large' then
    assert(o:find('FIRST',1,true) and o:find('LAST',1,true),vim.inspect(vim.tbl_map(function(v)return {v[1],#v[2],v[2]:sub(1,12),v[2]:sub(-12)}end,events)))
    rows[#rows+1]={mode,true,#o < 22500,table.concat(all):find('...',1,true)~=nil}
  else
    rows[#rows+1]={mode,vim.fn.str2list(o,true),vim.fn.str2list(e,true)}
    assert(#o+#e>0,mode)
  end
end
assert(vim.fn.delete(root,'rf')==0)
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
