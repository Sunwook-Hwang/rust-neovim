-- Actual production fold query/update entry points; setup and buffers outside timing.
local ffi=require('ffi')
ffi.cdef[[typedef struct {int line,level,low,lines;} FoldInfo;extern void *curwin;bool hasFoldingWin(void*,int,int*,int*,bool,FoldInfo*);FoldInfo fold_info(void*,int);void foldUpdate(void*,int,int);]]
local rows={};local loops=2000
for _,count in ipairs({8,128}) do
 for _,method in ipairs({'manual','indent','expr'}) do
  vim.cmd('enew!');vim.wo.foldmethod='manual';vim.wo.foldminlines=0;vim.wo.foldenable=true
  local lines={};for i=1,count do lines[i]=(i%8>=2 and i%8<=6 and '    'or '')..'line '..i end
  vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
  if method=='manual' then for i=2,count-3,8 do vim.cmd(i..','..math.min(i+4,count)..'fold')end
  elseif method=='expr' then vim.wo.foldexpr='v:lnum % 8 >= 2 && v:lnum % 8 <= 6 ? 1 : 0' end
  vim.wo.foldmethod=method
  for _,level in ipairs({0,1,99}) do
   vim.wo.foldlevel=level;vim.cmd('redraw!')
   local win=ffi.C.curwin;local first,last=ffi.new('int[1]'),ffi.new('int[1]');local info=ffi.new('FoldInfo[1]')
   for op=0,3 do
    local sum=0
    local function call(i)
     local line=i%count+1
     if op<2 then first[0]=0;last[0]=0;info[0].level=0;local yes=ffi.C.hasFoldingWin(win,line,first,last,op==0,info);return (yes and 1 or 0)+first[0]+last[0]+info[0].level
     elseif op==2 then local x=ffi.C.fold_info(win,line);return x.level+x.lines
     else ffi.C.foldUpdate(win,line,line);return 1 end
    end
    for i=1,100 do call(i)end
    local start=vim.uv.hrtime();for i=1,loops do sum=sum+call(i)end
    rows[#rows+1]={condition=method..'/'..count..'/'..level..'/'..op,ns=(vim.uv.hrtime()-start)/loops,checksum=sum}
   end
  end
 end
end
io.write(vim.json.encode(rows));vim.cmd('qa!')
