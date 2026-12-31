-- Direct prompt-controller contracts with preloaded input, no editor key-driving scenario.
local ffi=require('ffi')
ffi.cdef[[
void input_enqueue_raw(const char *,size_t);int ask_yesno(const char *);
int prompt_for_input(char *,int,bool,bool *);
extern int State;extern int no_wait_return;extern bool need_wait_return;
extern int no_mapping;extern int allow_keys;
]]
local records={}
local initial=ffi.C.State
for _,answer in ipairs({'y','n','?y','\027','\003'}) do
 ffi.C.input_enqueue_raw(answer,#answer)
 local result=ffi.C.ask_yesno('controller contract?')
 records[#records+1]={'yesno:'..answer:gsub('.',function(c)return string.format('%02x',c:byte())end),tonumber(result),tonumber(ffi.C.State),tonumber(ffi.C.no_wait_return),ffi.C.need_wait_return}
 assert(ffi.C.State==initial)
end
for _,answer in ipairs({'12\r','0\r','\r','q\r','-7\r','214\r'})do
 ffi.C.input_enqueue_raw(answer,#answer)
 local result=ffi.C.prompt_for_input(nil,0,false,nil)
 records[#records+1]={'number:'..answer:gsub('.',function(c)return string.format('%02x',c:byte())end),tonumber(result),tonumber(ffi.C.no_mapping),tonumber(ffi.C.allow_keys)}
end
io.write(vim.json.encode(records))
