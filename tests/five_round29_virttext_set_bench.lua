local api=vim.api;local uv=vim.uv;local ns=api.nvim_create_namespace('round29-virttext');local rows={}
api.nvim_buf_set_lines(0,0,-1,false,{'abcdef'})
for _,text in ipairs({'','short','한글 é🙂'})do
 for _,count in ipairs({0,1,2,3,4,8,16})do
  for _,multiple in ipairs({false,true})do
   local chunks={};for _=1,count do chunks[#chunks+1]={text,multiple and {'ErrorMsg','Normal'} or 'ErrorMsg'}end
   local opts={id=1,virt_text=chunks};local ns_per_call={};local sum=0
   for sample=1,5 do
    api.nvim_buf_clear_namespace(0,ns,0,-1);collectgarbage('collect')
    for _=1,500 do api.nvim_buf_set_extmark(0,ns,0,0,opts)end
    local t=uv.hrtime();for _=1,5000 do sum=sum+api.nvim_buf_set_extmark(0,ns,0,0,opts)end
    ns_per_call[#ns_per_call+1]=(uv.hrtime()-t)/5000
   end
   local details=api.nvim_buf_get_extmark_by_id(0,ns,1,{details=true})
   if count>0 then assert(#details[3].virt_text==count)else assert(details[3].virt_text==nil)end
   assert(sum==25000)
   rows[#rows+1]={condition=tostring(count)..'/'..tostring(multiple)..'/'..text,ns=ns_per_call,checksum=sum,details=details,iterations=5000,samples=5}
  end
 end
end
api.nvim_buf_clear_namespace(0,ns,0,-1)
vim.fn.writefile({vim.json.encode(rows)},vim.env.BENCH_RESULT)
