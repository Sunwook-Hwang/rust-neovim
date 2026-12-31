-- Direct builder calls exercise real option index/scope, sandbox and reset effects.
local ffi=require('ffi')
ffi.cdef[[
extern void *curwin;
int find_option(const char *);
uint32_t schar_from_char(int);
int build_stl_str_hl(void *,char *,size_t,char *,int,int,uint32_t,int,void *,void *,void *,void *);
]]
local index=ffi.C.find_option('statusline')
local records={}
for _,sandbox in ipairs({false,true}) do
  for _,format in ipairs({'%l:%c','%!g:statusline_winid','%{g:actual_curbuf}','%!RviUndefinedStatusValue','%{RviUndefinedStatusValue}'}) do
    vim.wo.statusline=''
    if sandbox then
      vim.cmd('sandbox setlocal statusline='..vim.fn.escape(format,' \\|'))
    else
      vim.wo.statusline=format
    end
    local value=ffi.new('char[?]',#format+1,format)
    local output=ffi.new('char[256]')
    local length=ffi.C.build_stl_str_hl(ffi.C.curwin,output,256,value,index,2,ffi.C.schar_from_char(32),40,nil,nil,nil,nil)
    records[#records+1]={sandbox,format,length,ffi.string(output),vim.wo.statusline,vim.fn.exists('g:statusline_winid'),vim.fn.exists('g:actual_curbuf'),vim.fn.exists('g:actual_curwin')}
  end
end
local out=assert(io.open(os.getenv('REOVIM_REPORT'),'w'))
out:write(vim.json.encode(records));out:close()
vim.cmd('qa!')
