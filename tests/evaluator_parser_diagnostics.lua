-- Direct static diagnostic-buffer contracts; no editor workflow.
local ffi=require('ffi')
ffi.cdef[[
typedef struct {size_t line,col;} ParserPosition;
typedef struct {ParserPosition start;size_t len;int type;union {
 struct {int type,ccs;bool inv;} cmp;
 struct {const char *name;size_t len;int scope;} opt;
 struct {int scope;bool autoload;} var;
 struct {int type;const char *msg;} err;
 struct {union {double floating;uint64_t integer;} val;uint8_t base;bool is_float;} num;
 int scalar;bool closed;
} data;} LexExprToken;
const char *viml_pexpr_repr_token(const void *,LexExprToken,size_t *);
]]
local rows={}
local function record(token)
 local len=ffi.new('size_t[1]');local p=ffi.C.viml_pexpr_repr_token(nil,token,len);local s=ffi.string(p,len[0]);local bytes={};for i=1,#s do bytes[#bytes+1]=('%02x'):format(s:byte(i))end
 rows[#rows+1]=table.concat(bytes)
end
for kind=0,26 do
 local token=ffi.new('LexExprToken');token.start.line=3;token.start.col=5;token.len=4;token.type=kind
 if kind==0 then token.data.err.msg='controlled error' end
 if kind==17 then token.data.opt.name='tabstop';token.data.opt.len=7 end
 record(token)
end
for _,character in ipairs({-2147483648,-1,0,9,32,48,57,65,126,127,128,2147483647})do local token=ffi.new('LexExprToken');token.type=18;token.data.scalar=character;record(token)end
for comparison=0,4 do for _,strategy in ipairs({0,35,63})do for _,inverse in ipairs({false,true})do local token=ffi.new('LexExprToken');token.type=8;token.data.cmp.type=comparison;token.data.cmp.ccs=strategy;token.data.cmp.inv=inverse;record(token)end end end
for _,scope in ipairs({0,103,108})do local token=ffi.new('LexExprToken');token.type=17;token.data.opt.scope=scope;token.data.opt.name='tabstop';token.data.opt.len=7;record(token)end
for _,value in ipairs({0,1,-1,1.25,1e-30,1e30,math.huge,-math.huge,0/0})do local token=ffi.new('LexExprToken');token.type=14;token.data.num.base=10;token.data.num.is_float=true;token.data.num.val.floating=value;record(token)end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
