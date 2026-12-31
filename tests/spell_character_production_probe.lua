local rows={};local root=vim.env.REOVIM_SPELL_ROOT
vim.o.swapfile=false;vim.opt.runtimepath:prepend(root);vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
local inputs={'','hello world','helllo world','Hello World','HELLO WORLD','CamelCase','camelCase','XMLParser','XMLparser','Straße','STRASSE','Σ','ΑΣ','ΑΣΑ','ςα','界α word','العربية hello','áhello','hello🙂world','hello\'world','hello-world','hello123World','  *#/\t hello\nworld',string.rep('A',280)}
local function append(name,call)
 vim.v.errmsg='';local ok,result=pcall(call)
 rows[#rows+1]={name=name,ok=ok,value=ok and result or tostring(result),errmsg=vim.v.errmsg}
end
for _,casemap in ipairs({'internal,keepascii','internal','keepascii',''})do
 vim.o.casemap=casemap
 for _,language in ipairs({'fixture','fixture,cjk','en','en_us'})do
  vim.bo.spelllang=language;vim.wo.spell=true
  for _,camel in ipairs({false,true})do
   vim.bo.spelloptions=camel and 'camel' or ''
   for _,input in ipairs(inputs)do
    local label=casemap..':'..language..':'..tostring(camel)..':'..input
    append(label..':bad',function()return vim.fn.spellbadword(input)end)
    append(label..':lua',function()return vim.spell.check(input)end)
    append(label..':suggest',function()return vim.fn.spellsuggest(input,4)end)
    vim.api.nvim_buf_set_lines(0,0,-1,false,{input:gsub('\n',' '),'world helllo'})
    vim.api.nvim_win_set_cursor(0,{1,0})
    append(label..':navigation',function()vim.cmd('normal! ]s');return {vim.api.nvim_win_get_cursor(0),vim.fn.spellbadword()}end)
   end
  end
 end
end
for _,option in ipairs({'spelllang','spellfile'})do
 for _,value in ipairs({'','en','en_us','en-us','en,cjk','a.add','a.add,b.add','bad.txt','a/b.add','a{b.add','a\\,b.add','@en'})do
  append(option..':'..value,function()vim.bo[option]=value;return vim.bo[option]end)
 end
end
vim.wo.spell=false;append('disabled lookup',function()return vim.fn.spellbadword('helllo')end)
vim.bo.spelllang='';append('empty language Lua',function()return vim.spell.check('helllo')end)
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
