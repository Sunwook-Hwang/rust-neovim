-- Direct Normal highlight changes retain the Native background option flags.
local ffi=require('ffi')
ffi.cdef[[
extern int t_colors;
int find_option(const char *);
bool option_was_set(int);
void reset_option_was_set(int);
void do_highlight(const char *,bool,bool);
]]
local index=ffi.C.find_option('background')
local records={}
for _,colors in ipairs({8,16,256}) do
  ffi.C.t_colors=colors
  for _,background in ipairs({'dark','light'}) do
    for _,user_set in ipairs({false,true}) do
      for _,color in ipairs({'black','white','blue','yellow'}) do
        vim.o.background=background
        if not user_set then ffi.C.reset_option_was_set(index) end
        local before=ffi.C.option_was_set(index)
        ffi.C.do_highlight('Normal ctermbg='..color,true,false)
        records[#records+1]={colors,background,user_set,color,before,vim.o.background,ffi.C.option_was_set(index),vim.api.nvim_get_hl(0,{name='Normal',link=false})}
      end
    end
  end
end
local out=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));out:write(vim.json.encode(records));out:close()
vim.cmd('qa!')
