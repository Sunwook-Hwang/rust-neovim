local reports, root = {}, vim.fn.tempname()
vim.fn.mkdir(root,'p')
local function call(code)
  local ok, value = pcall(vim.api.nvim_exec2, code, {output=true})
  reports[#reports+1] = {ok, ok and value.output or tostring(value):match('E%d+')}
end
for _,count in ipairs({0,1,20,120,500}) do
  local lines={'let g:rvi_joined = "start"'}
  for i=1,count do
    if i%5==0 then lines[#lines+1]=' "\\ ignored continuation' end
    lines[#lines+1]='   \\ . "'..(i%7)..'"'
  end
  lines[#lines+1]='echo len(g:rvi_joined) .. ":" .. strpart(g:rvi_joined,-3)';call(table.concat(lines,'\n'))
end
for _,code in ipairs({'', '\n', 'echo 3\n\n', 'for n in [1,2]\n echo n\nendfor\n',
  'try\n finish\nfinally\n let g:rvi_finally = 12\nendtry\nlet g:rvi_finally = 999',
  'echo get(g:,"rvi_finally",0)', 'for n in [1,2]\n if n == 2 | finish | endif\nendfor\necho 900'}) do call(code) end
local source=root..'/cookie.vim'
vim.fn.writefile({'let g:rvi_cookie = [expand("<slnum>")]','for n in range(2)','call add(g:rvi_cookie, expand("<slnum>"))','endfor','finish','call add(g:rvi_cookie,"leak")'},source)
for _=1,2 do vim.cmd.source(vim.fn.fnameescape(source));reports[#reports+1]=vim.g.rvi_cookie end
vim.fn.delete(root,'rf');vim.fn.writefile({vim.json.encode(reports)},assert(vim.env.REOVIM_REPORT))
