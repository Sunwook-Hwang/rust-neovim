local ffi=require('ffi')
ffi.cdef[[extern void *curwin;char *get_showbreak_value(void *);]]
local rows={}
for _,global in ipairs({'','G>'})do
 vim.go.showbreak=global
 for _,localvalue in ipairs({'','N','NO','NON','NONE','NONEX','NONE'..string.rep('x',256),'→',string.rep('>',64)})do
  vim.wo.showbreak=localvalue
  rows[#rows+1]={global=global,localvalue=localvalue,effective=ffi.string(ffi.C.get_showbreak_value(ffi.C.curwin))}
 end
end
io.stdout:write(vim.json.encode(rows));vim.cmd('qa!')
