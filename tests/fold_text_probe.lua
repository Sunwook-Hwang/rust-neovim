local ffi=require('ffi')
ffi.cdef[[typedef struct FoldTextObj FoldTextObj;typedef struct{char*data;size_t size;} FoldTextString;typedef struct{size_t size,capacity;FoldTextObj*items;}FoldTextArray;struct FoldTextObj{int type;union{bool boolean;int64_t integer;double floating;FoldTextString string;FoldTextArray array;void*dict[3];int luaref;}data;};FoldTextArray reovim_fold_text_fixture(int,int,int,int,int,int,int,int,const char*);int reovim_fold_text_native_layout(void);void api_free_array(FoldTextArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_fold_text_native_layout()==1)
vim.cmd([=[
function! ReovimTextContract()
 call add(g:foldtext_trace,[v:foldstart,v:foldend,v:foldlevel,v:folddashes,win_getid()])
 if g:foldtext_mode==0 | return '' | endif
 if g:foldtext_mode==1 | return "plain\tαβ" | endif
 if g:foldtext_mode==2 | return "ctrl\n\x01" | endif
 if g:foldtext_mode==3 | return "α\u0301 emoji 👩‍💻" | endif
 if g:foldtext_mode==4 | return foldtext() | endif
 if g:foldtext_mode==5 | return [['one','Normal'],['two','Comment'],['','Error']] | endif
 if g:foldtext_mode==6 | return [['left'],[''],['right']] | endif
 if g:foldtext_mode==7 | return [[],['bad']] | endif
 if g:foldtext_mode==8 | return ReovimMissingFoldtextFunction() | endif
 if g:foldtext_mode==9 | return foldtextresult(v:foldstart) | endif
 return {'bad'}
endfunction
]=])
local function convert(v)
 if v.type==1 then return v.data.boolean elseif v.type==2 then return tonumber(v.data.integer) elseif v.type==4 then local s=ffi.string(v.data.string.data,v.data.string.size);return(s:gsub('.',function(c)return string.format('%02x',c:byte())end)) elseif v.type==5 then local a={};for i=0,tonumber(v.data.array.size)-1 do a[#a+1]=convert(v.data.array.items[i])end;return a else error('unexpected fixture value')end
end
local comments={'','/* %s */','// %s',' %s   ','"%s',' [%s] ','  -- %s  '}
local inputs={'/* {{{1 αβ */','// }}}3 tail','" {{{12 x','left {{{ }}}  tail','ά {{{7 👩‍💻 }}}2','raw '..string.char(128)..' {{{9 x','  /* text */  '}
local function run(rust,op,mode,variant,pattern)
 vim.o.splitright=true;vim.cmd('silent! only!');vim.cmd('enew!');local buffer=vim.api.nvim_get_current_buf();vim.wo.foldmethod='manual';vim.wo.foldenable=variant~=5;vim.wo.foldminlines=0;vim.wo.foldlevel=0;vim.wo.foldmarker=pattern%2==0 and '〔,〕'or '{{{,}}}';vim.bo.commentstring=comments[pattern];vim.wo.foldtext=mode==10 and ''or 'ReovimTextContract()';vim.g.foldtext_mode=mode;vim.g.foldtext_trace={}
 local lines={};for i=1,24 do lines[i]='    line '..i end;lines[2]=pattern%3==0 and '   'or pattern%3==1 and ' /* 'or ' // comment {{{1';lines[3]=' * content ά {{{2 }}}2 */';lines[5]='/* body */';lines[12]='〔2 body 〕2';vim.api.nvim_buf_set_lines(0,0,-1,false,lines);vim.cmd('2,10fold');vim.cmd('12,22fold')
 local original_win=vim.api.nvim_get_current_win();if variant%2==1 then vim.cmd('vsplit');vim.wo.foldtext=mode==10 and ''or 'ReovimTextContract()';vim.api.nvim_set_current_win(original_win)end
 local output={};local sequence=op>=2 and {2,12,12,2}or {2};
 for step,first in ipairs(sequence)do
  if variant==4 and op==1 then first=0 end
  local last=variant==3 and 25 or first==12 and 22 or 10
  vim.v.errmsg='';local a=lib.reovim_fold_text_fixture(rust,op,first,last,({0,1,2,20,21,25,40,3,7,2})[variant+1],step==1 and 1 or 0,variant==2 and 3 or 0,variant,inputs[pattern]);local snapshot={};for i=0,tonumber(a.size)-1 do snapshot[#snapshot+1]=convert(a.items[i])end;ffi.C.api_free_array(a);output[#output+1]={snapshot,vim.v.errmsg}
 end
 -- Window ids are process-local; retain trace contents and whether evaluation used current/other window.
 local trace=vim.g.foldtext_trace;for _,entry in ipairs(trace)do entry[5]=entry[5]==original_win and 'current'or 'other'end
 output[#output+1]=trace;vim.cmd('silent! only!');vim.api.nvim_buf_delete(buffer,{force=true});return output
end
local rows={}
for op=0,3 do for mode=0,10 do for variant=0,9 do for pattern=1,7 do
 local c=run(0,op,mode,variant,pattern);local rust=run(1,op,mode,variant,pattern);assert(vim.deep_equal(c,rust),op..'/'..mode..'/'..variant..'/'..pattern..'\n'..vim.inspect({c,rust}));rows[#rows+1]={op,mode,variant,pattern,c}
end end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
