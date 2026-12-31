local ffi=require('ffi');ffi.cdef[[bool garbage_collect(bool);bool set_ref_in_quickfix(int);]]
local rows={}
vim.cmd([[function! QfLifecycleCallback(payload, info)
 return a:payload.value
endfunction
function! QfLifecycleSnapshot(loc)
 let q=a:loc?getloclist(0,{'all':1}):getqflist({'all':1})
 if type(q.context)==v:t_dict && has_key(q.context,'self')
  let q.context=[q.context.value,q.context.self.value,q.context.nested]
 endif
 let q.quickfixtextfunc=type(q.quickfixtextfunc)==v:t_func?call(q.quickfixtextfunc,[{}]):string(q.quickfixtextfunc)
 for item in q.items
  if has_key(item,'user_data')
   let item.user_data=[item.user_data.value,item.user_data.self.value,item.user_data.nested]
  endif
 endfor
 return q
endfunction]])
local id=50000
local function record(label,loc)
 id=id+2;local aborted=ffi.C.set_ref_in_quickfix(id)
 rows[#rows+1]={label,loc,aborted,vim.fn.QfLifecycleSnapshot(loc and 1 or 0)}
end
for _,loc in ipairs({false,true})do
 local set=loc and function(a,w)return vim.fn.setloclist(0,{},a,w)end or function(a,w)return vim.fn.setqflist({},a,w)end
 for variant=1,8 do
  assert(set('f',vim.empty_dict())==0)
  for i=1,3 do
   vim.cmd('let g:qf_payload={"value":'..(variant*10+i)..',"nested":[{"ok":1}]} | let g:qf_payload.self=g:qf_payload')
   local name=loc and 'setloclist(0,' or 'setqflist('
   vim.cmd('call '..name..'[]," ",{"items":[{"bufnr":1,"lnum":1,"text":"kept","user_data":g:qf_payload}],"context":g:qf_payload,"quickfixtextfunc":function("QfLifecycleCallback",[g:qf_payload])}) | unlet g:qf_payload')
  end
  rows[#rows+1]={'gc sweep',loc,ffi.C.garbage_collect(true)};record('gc preserved',loc)
  vim.cmd(loc and 'lopen' or 'copen');record('opened',loc)
  if loc and variant%2==0 then
   -- Remove the file window while retaining only its location-list reference window.
   vim.cmd('wincmd p');vim.cmd('close');record('orphan reference',loc)
  elseif variant%3==0 then
   vim.cmd('split');record('reference split',loc);vim.cmd('close')
  end
  assert(set('f',vim.empty_dict())==0);record('freed open',loc)
  assert(set('f',vim.empty_dict())==0);record('freed twice',loc)
  if loc then local ok,e=pcall(vim.cmd,'lclose');rows[#rows+1]={'close',ok,ok and ''or tostring(e)};if not ok then vim.cmd('new');vim.cmd('lclose')end else vim.cmd('cclose')end
  record('after close',loc)
  vim.cmd('tabnew');assert(vim.fn.setloclist(0,{},' ',{items={{bufnr=1,lnum=2,text='other'}},context={other=variant}})==0)
  vim.cmd('tabprevious');rows[#rows+1]={'gc sweep other tab',loc,ffi.C.garbage_collect(true)};record('other tab root',loc)
  vim.cmd('tabnext');record('other tab contents',true);vim.cmd('tabclose')
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
