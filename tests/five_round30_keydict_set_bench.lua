-- Actual nvim_buf_set_extmark entry including Lua binding, validation and canonical children.
local rows={};local uv=vim.uv;local ns=vim.api.nvim_create_namespace('round30-keydict');local api=vim.api
for _,text in ipairs({'a','abcdefgh','한글 é diagnostic'}) do
 api.nvim_buf_set_lines(0,0,-1,false,{text,text})
 for _,kind in ipairs({'point','same_row','implicit_row','other_row'}) do
 for _,numeric in ipairs({false,true})do
  local opts={id=1,hl_group=numeric and api.nvim_get_hl_id_by_name('ErrorMsg')or 'ErrorMsg'}
  if kind=='same_row' then opts.end_row=0;opts.end_col=#text
  elseif kind=='implicit_row' then opts.end_col=#text
  elseif kind=='other_row' then opts.end_row=1;opts.end_col=#text end
  local samples={};local checksum=0
  for sample=1,7 do
   api.nvim_buf_clear_namespace(0,ns,0,-1);collectgarbage('collect')
   for _=1,500 do api.nvim_buf_set_extmark(0,ns,0,0,opts)end
   local t=uv.hrtime()
   for _=1,10000 do checksum=checksum+api.nvim_buf_set_extmark(0,ns,0,0,opts) end
   samples[#samples+1]=(uv.hrtime()-t)/10000
  end
  local details=api.nvim_buf_get_extmark_by_id(0,ns,1,{details=true})
  assert(checksum==70000 and details[1]==0 and details[2]==0)
  if kind~='point' then assert(details[3].end_row==(kind=='other_row' and 1 or 0) and details[3].end_col==#text)end
  rows[#rows+1]={condition=kind..'/'..tostring(numeric)..'/'..text,ns=samples,checksum=checksum,details=details,iterations=10000,samples=7}
 end
 end
end
api.nvim_buf_clear_namespace(0,ns,0,-1)
vim.fn.writefile({vim.json.encode(rows)},vim.env.BENCH_RESULT)
