-- Command-line function contracts and completion inputs, without UI interactions.
local rows={}
local function check(name,fn)
 local ok,value=pcall(fn);rows[#rows+1]={name,ok,ok and value or tostring(value):gsub('0x%x+','ADDRESS')}
end
for _,name in ipairs({'getcmdline','getcmdpos','getcmdscreenpos','getcmdtype','getcmdcomplpat','getcmdcompltype'})do
 check(name,function()return vim.fn[name]()end)
end
for _,name in ipairs({'mapclear','lmapclear','nmapclear','messages','retab'})do
 for _,suffix in ipairs({'',' ',' <',' c',' -',' invalid'})do
  check(name..suffix,function()return vim.fn.getcompletion(name..suffix,'cmdline')end)
 end
end
for _,mode in ipairs({'','fuzzy','pum','fuzzy,pum'})do
 vim.o.wildoptions=mode
 for _,text in ipairs({'mapclear ','messages ','retab ','set fileformat=','set eventignore=','set concealcursor='})do
  check(mode..':'..text,function()return vim.fn.getcompletion(text,'cmdline')end)
 end
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
