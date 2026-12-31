local rows={}
local program={
  '// name', 'int name;', '', 'int f(int name)', '{',
  '  const char *s = "name";', '  { int name;', '    return name;', '  }',
  '  /* name */ int name;', '  return name;', '}', '', 'int other = name;',
}
local function normal(s) vim.cmd.normal({args={vim.keycode(s)},bang=true}) end
for _,options in ipairs({'ignorecase smartcase wrapscan','noignorecase nosmartcase nowrapscan'}) do
  vim.cmd('set '..options)
  for _,line in ipairs({2,4,8,11,14}) do
    for _,k in ipairs({'gd','gD','1gd','1gD','dgd','ygD'}) do
      vim.cmd('enew! | setlocal comments=s1:/*,mb:*,ex:*/,://')
      vim.api.nvim_buf_set_lines(0,0,-1,false,program)
      vim.fn.setreg('"','')
      vim.api.nvim_win_set_cursor(0,{line,program[line]:find('name',1,true)-1})
      normal(k)
      rows[#rows+1]={options,line,k,vim.fn.getcurpos(),vim.fn.getreg('"'),vim.o.wrapscan,vim.o.smartcase,
                      vim.fn.getpos("''"),vim.api.nvim_buf_get_lines(0,0,-1,false)}
    end
  end
end
for _,name in ipairs({'name','missing','name.','界','a~b'}) do
  for _,global in ipairs({0,1}) do
    for _,block in ipairs({0,1}) do
      vim.cmd('enew!')
      vim.api.nvim_buf_set_lines(0,0,-1,false,{'int 界;', 'int a~b;', unpack(program)})
      vim.api.nvim_win_set_cursor(0,{13,10})
      local found=vim.fn.searchdecl(name,global,block)
      rows[#rows+1]={name,global,block,found,vim.fn.getcurpos(),vim.o.wrapscan,vim.o.smartcase}
    end
  end
end
local original=vim.fn.getcwd()
local dir=vim.fn.fnamemodify(assert(vim.env.REOVIM_REPORT),':h')
vim.cmd.cd(vim.fn.fnameescape(dir))
vim.fn.writefile({'one','two','  three','four'},'target.txt')
for _,case in ipairs({{'gf','target.txt',1},{'gF','target.txt:3',3},{'gF','target.txt:99',4},
                       {'vgf','target.txt',1},{'gf','missing.txt',0}}) do
  vim.cmd('enew! | set noautowrite hidden | setlocal path=.')
  vim.api.nvim_buf_set_lines(0,0,-1,false,{case[2]})
  vim.api.nvim_win_set_cursor(0,{1,0})
  local keys=case[1]=='vgf' and 'v$hgf' or case[1]
  local ok=pcall(normal,keys)
  local file=vim.fn.expand('%:t')
  if case[3]>0 then assert(file=='target.txt' and vim.fn.line('.')==case[3],vim.inspect({case,file,vim.fn.getcurpos()})) end
  rows[#rows+1]={case,ok,file,vim.fn.getcurpos()}
  vim.cmd('silent! bwipeout! target.txt')
end
vim.cmd.cd(vim.fn.fnameescape(original))
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
