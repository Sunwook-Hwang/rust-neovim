-- Observe visual endpoints, registers and buffer contents after actual Normal commands.
local ffi = require('ffi')
ffi.cdef('bool get_visual_text(void *, char **, size_t *);')
local rows = {}
local function run(keys)
  vim.cmd.normal({args={vim.keycode(keys)}, bang=true})
end
local function fresh(sel)
  run('<Esc>')
  vim.cmd('enew! | setlocal foldmethod=manual matchpairs=(:) | set selectmode= virtualedit=block')
  vim.o.selection=sel
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'one 界한 é', '  [two] (three)', '<x>four</x>', '', 'last'})
  vim.fn.setreg('"','previous')
  vim.fn.setreg('a',{'first','  next'},'V')
  vim.api.nvim_win_set_cursor(0,{1,0})
end
local function take(label)
  rows[#rows+1]={label,vim.api.nvim_buf_get_lines(0,0,-1,false),vim.fn.mode(),vim.fn.getcurpos(),
                 vim.fn.getpos('v'),vim.fn.getpos("'<"),vim.fn.getpos("'>"),vim.fn.getreg('"'),
                 vim.fn.getregtype('"'),vim.fn.getreg('a'),vim.fn.getreg('-'),vim.bo.matchpairs}
end
for _,sel in ipairs({'inclusive','exclusive','old'}) do
  for _,keys in ipairs({'3vy','2Vy','<C-v>2ljy','3vV<C-v>o<Esc>', 'dVj','dvj','d<C-v>j',
                        'vllx2vy','Vjy3Vy','<C-v>jlx2<C-v>y','v$y2vy',
                        'vj"apgv','vj"aPgv','<C-v>jl"apgv','Vj"apgv',
                        'ggVG"ap','ggVGp','ggVGP','Vj]p','vllgp','vllgP',
                        'j0f[yi[','j0f(di(','j0f[da]','Gk0dit','ggviW','ggdi?',
                        'gg"ayiwj0"AyiW'}) do
    fresh(sel)
    run(keys)
    assert(vim.bo.matchpairs=='(:)')
    take(sel .. ' ' .. keys)
  end
  for _,keys in ipairs({'v2l','4lv2l','6lv2h','V','Vj','<C-v>2l','v$'}) do
    fresh(sel)
    run(keys)
    local out,len=ffi.new('char *[1]'),ffi.new('size_t[1]')
    local ok=ffi.C.get_visual_text(nil,out,len)
    assert(ok==(keys~='Vj'))
    local text=ok and ffi.string(out[0],tonumber(len[0])) or ''
    if keys=='V' then assert(text=='one 界한 é') end
    rows[#rows+1]={sel,keys,ok,text,vim.fn.mode()}
  end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
