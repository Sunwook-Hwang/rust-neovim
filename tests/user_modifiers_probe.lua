-- Native expansion contract only; no interactive editor workflow.
vim.cmd([=[command! RustMods let g:rust_mods = [<q-mods>, '<mods>']]=])
local rows={}
for _,mods in ipairs({'','silent','silent!','unsilent','keepalt keepjumps keepmarks keeppatterns lockmarks','noautocmd noswapfile','aboveleft','belowright','botright','topleft','vertical','horizontal','tab','0tab','2tab','verbose','0verbose','5verbose','silent! vertical botright 5verbose'})do
 local ok,err=pcall(vim.cmd,mods..' RustMods')
 rows[#rows+1]={mods,ok,ok and vim.g.rust_mods or tostring(err)}
end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close()
vim.cmd('qa!')
