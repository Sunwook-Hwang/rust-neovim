-- Direct production sign-text contracts; no input/redraw/UI scenario is driven.
local ffi = require('ffi')
ffi.cdef[[
typedef struct { char *name,*icon; uint32_t text[2]; int line,highlight,cursorline,number,priority; } SignDefinition;
int init_sign_text(SignDefinition *,uint32_t *,char *);
size_t describe_sign_text(char *,uint32_t *);
extern int called_emsg;
]]
local function hex(text)
  return (text:gsub('.',function(c) return string.format('%02x',c:byte()) end))
end
local inputs={'','a','ab','abc',' ','  ','a b','a\\ b','\\ ','\\\\','a\\','é','éa','界','界a','a界','́','á','áb','🙂','❤️','\t','\n','\1','\255','\192\128','\226','\226\130','a\255','\240\159\153\130'}
inputs[#inputs+1]='a'..string.rep('́',20)
inputs[#inputs+1]='́'..string.rep('́',20)
inputs[#inputs+1]='❤️a'
inputs[#inputs+1]='👩‍💻'
inputs[#inputs+1]='\248\136\128\128\128'
inputs[#inputs+1]='\252\132\128\128\128\128'
local records={}
for _,input in ipairs(inputs) do
  for _,defined in ipairs({false,true}) do
    local source=ffi.new('char[?]',#input+1,input)
    -- Invalid sign text can write a third slot in the pinned Native body;
    -- provide readable/writable backing capacity and compare only defined output.
    local output=ffi.new('uint32_t[64]')
    local definition=ffi.new('SignDefinition[1]')
    local errors=ffi.C.called_emsg
    local ok=ffi.C.init_sign_text(defined and definition or nil,output,source)
    local row={input=hex(input),defined=defined,ok=ok,mutated=hex(ffi.string(source)),errors=ffi.C.called_emsg-errors}
    if ok~=0 then
      local rendered=ffi.new('char[64]')
      local len=tonumber(ffi.C.describe_sign_text(rendered,output))
      row.rendered=hex(ffi.string(rendered,len))
      row.length=len
    end
    records[#records+1]=row
  end
end
io.stdout:write(vim.json.encode(records),'\n')
