-- Direct production function contracts on initialized buffers; no key loop or UI workload.
local ffi = require('ffi')
ffi.cdef[[
void beginline(int); int oneleft(void); int oneright(void);
int cursor_up(int,bool); int cursor_down(int,bool); void update_curswant(void);
int ins_copychar(int); void insertchar(int,int,int);
void input_enqueue_raw(const char *,size_t); int get_keystroke(void *);
extern int mapped_ctrl_c; extern int mod_mask;
extern int State; extern void *curwin;
void cursor_up_inner(void *,int,bool); void cursor_down_inner(void *,int,bool);
]]
local records = {}
local function snapshot(name, result)
 records[#records+1] = {name, result, vim.api.nvim_win_get_cursor(0), vim.api.nvim_buf_get_lines(0,0,-1,true)}
end
local texts = {'', 'abc', '  a\tb', '\t🙂界éx', '🙂', 'é', 'á̂b', 'אבג', '界\tx'}
local b = vim.api.nvim_create_buf(false,true)
vim.api.nvim_set_current_buf(b)
vim.bo.tabstop = 4
vim.bo.formatoptions = ''
vim.bo.textwidth = 0
vim.wo.wrap = false
vim.wo.foldenable = false
local function reset(text, column)
 vim.api.nvim_buf_set_lines(b,0,-1,true,{text,'  middle🙂','last'})
 vim.api.nvim_win_set_cursor(0,{1,column})
 ffi.C.update_curswant()
end
for _,text in ipairs(texts) do
 for _,ve in ipairs({'','onemore','all'}) do
  vim.wo.virtualedit = ve
  for _,list in ipairs({false,true}) do
   vim.wo.list = list
   for column=0,#text do
    for _,op in ipairs({'left','right','up','down','begin0','begin1','begin2','begin3','begin7','copy1','copy2','copy3','copy0','copy4'}) do
     reset(text,column)
     local result = 0
     if op=='left' then result=ffi.C.oneleft()
     elseif op=='right' then result=ffi.C.oneright()
     elseif op=='up' then result=ffi.C.cursor_up(1,false)
     elseif op=='down' then result=ffi.C.cursor_down(1,false)
     elseif op:sub(1,5)=='begin' then ffi.C.beginline(tonumber(op:sub(6)))
     else result=ffi.C.ins_copychar(tonumber(op:sub(5))) end
     snapshot(text..':'..ve..':'..tostring(list)..':'..column..':'..op,tonumber(result))
    end
   end
  end
 end
end
vim.wo.virtualedit = ''
vim.wo.list = false
local folded={}
for line=1,20 do folded[line]='line '..line end
vim.api.nvim_buf_set_lines(b,0,-1,true,folded)
vim.wo.foldmethod='manual'
vim.cmd('3,8fold')
vim.cmd('12,16fold')
local old_state=ffi.C.State
for _,mode in ipairs({1,0x10}) do
 ffi.C.State=mode
 for _,enabled in ipairs({false,true}) do
  vim.wo.foldenable=enabled
  for _,opened in ipairs({'','all'}) do
   vim.o.foldopen=opened
   for line=1,20 do
    for count=0,25 do
     for _,direction in ipairs({'up','down'}) do
      vim.api.nvim_win_set_cursor(0,{line,0})
      if direction=='up' then ffi.C.cursor_up_inner(ffi.C.curwin,count,false)
      else ffi.C.cursor_down_inner(ffi.C.curwin,count,false) end
      snapshot('fold:'..mode..':'..tostring(enabled)..':'..opened..':'..line..':'..count..':'..direction,0)
     end
    end
   end
  end
 end
end
ffi.C.State=old_state
vim.wo.foldenable=false
local saved = ffi.C.State
for _,text in ipairs(texts) do
 for _,mode in ipairs({0x10,0x110,0x310}) do
  for _,character in ipairs({32,65,9,0x754c,0x1f642,0x301}) do
   reset(text,0)
   ffi.C.State=mode
   ffi.C.insertchar(character,4,-1)
   snapshot('insert:'..text..':'..mode..':'..character,0)
  end
 end
end
ffi.C.State=saved
local raw_cases={'A','🙂','界','e','\000',string.char(128,254,88),string.char(128,255,88),string.char(128,252,4)..'A',string.char(128,252,2)..'x',string.char(128,253,35)..'Z'}
for _,scripted in ipairs(raw_cases) do
 for _,mapped in ipairs({0,1,16,255}) do
  for _,mods in ipairs({0,2,4}) do
   ffi.C.mapped_ctrl_c=mapped;ffi.C.mod_mask=mods
   ffi.C.input_enqueue_raw(scripted,#scripted)
   local character=ffi.C.get_keystroke(nil)
   records[#records+1]={'keystroke:'..scripted:gsub('.',function(c)return string.format('%02x',c:byte())end)..':'..mapped..':'..mods,tonumber(character),tonumber(ffi.C.mapped_ctrl_c),tonumber(ffi.C.mod_mask)}
  end
 end
end
io.write(vim.json.encode(records))
