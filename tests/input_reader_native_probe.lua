-- Direct public getchar/typeahead function contracts; no editor key loop.
local ffi = require('ffi')
ffi.cdef[[
typedef struct { unsigned char *tb_buf,*tb_noremap; int tb_buflen,tb_off,tb_len,tb_maplen,tb_silent,tb_no_abbr_cnt,tb_change_cnt; } reader_typebuf;
extern reader_typebuf typebuf; extern int State,KeyStuffed,no_mapping,no_zero_mapping;
extern bool KeyTyped,cmd_silent; extern int mapped_ctrl_c;
void flush_buffers(int); int ins_typebuf(char *,int,int,bool,bool); int vpeekc(void); int vgetc(void);
void stuffcharReadbuff(int); int using_script(void);
]]
local records={}
local function hex(s) return (s:gsub('.',function(c)return string.format('%02x',c:byte())end)) end
local function snapshot(label,result)
 local t=ffi.C.typebuf
 records[#records+1]={label,result,hex(ffi.string(t.tb_buf+t.tb_off,t.tb_len)),hex(ffi.string(t.tb_noremap+t.tb_off,t.tb_len)),t.tb_maplen,t.tb_silent,t.tb_no_abbr_cnt,ffi.C.KeyTyped,ffi.C.KeyStuffed,ffi.C.cmd_silent}
end
local function clear()
 ffi.C.flush_buffers(1);ffi.C.State=1;ffi.C.no_mapping=0;ffi.C.no_zero_mapping=0
 ffi.C.KeyTyped=false;ffi.C.KeyStuffed=0;ffi.C.cmd_silent=false
end
local function insert(s,remap,typed,silent)
 local text=ffi.new('char[?]',#s+1,s)
 assert(ffi.C.ins_typebuf(text,remap,0,not typed,silent)~=0)
end
for _,mode in ipairs({1,8,16}) do
 for _,typed in ipairs({false,true}) do
  for _,silent in ipairs({false,true}) do
   for _,remap in ipairs({0,-1,-2,-3}) do
    clear();ffi.C.State=mode;insert('az',remap,typed,silent)
    local label=table.concat({mode,tostring(typed),tostring(silent),remap},':')
    snapshot(label..':peek',ffi.C.vpeekc());snapshot(label..':get',ffi.C.vgetc())
    snapshot(label..':last',ffi.C.vgetc())
   end
  end
 end
end
local mappings={
 {'ab','XY',{noremap=true}}, {'abc','Z',{noremap=true}},
 {'q','ab',{noremap=false}}, {'0','N',{noremap=true}},
 {'w','T',{noremap=true,nowait=true}}, {'ww','U',{noremap=true}},
}
for _,m in ipairs(mappings) do vim.api.nvim_set_keymap('n',m[1],m[2],m[3]) end
for _,bytes in ipairs({'ab','abc','abz','a','q','0','w','ww','wx'}) do
 for _,disabled in ipairs({0,1}) do
  for _,zero in ipairs({0,1}) do
   clear();ffi.C.no_mapping=disabled;ffi.C.no_zero_mapping=zero;insert(bytes,0,true,false)
   snapshot(bytes..':'..disabled..':'..zero..':peek',ffi.C.vpeekc())
   -- Consume only when peek established a complete key; partial prefixes stay bounded.
   if ffi.C.typebuf.tb_len>0 and bytes~='a' then snapshot(bytes..':'..disabled..':'..zero..':get',ffi.C.vgetc()) end
  end
 end
end
clear();ffi.C.stuffcharReadbuff(88);snapshot('stuff:peek',ffi.C.vpeekc());snapshot('stuff:get',ffi.C.vgetc())
records[#records+1]={'using_script',ffi.C.using_script()}
clear()
io.write(vim.json.encode(records),'\n')
