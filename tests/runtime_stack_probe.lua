local api, fn, rows = vim.api, vim.fn, {}
local dir = fn.tempname()
fn.mkdir(dir,'p')
local files = {dir..'/outer.vim',dir..'/inner.vim'}
local function norm(value)
  return (value:gsub(vim.pesc(dir), '<TMP>'):gsub('<SNR>%d+_', '<SNR>_'):gsub('script %d+', 'script <ID>'))
end
_G.capture_runtime_stack = function(label, sfile, stack, script, frames)
  local cleaned = {}
  for _, frame in ipairs(frames) do
    cleaned[#cleaned+1] = {norm(frame.filepath), frame.lnum, frame.event or '', type(frame.funcref)}
  end
  rows[#rows+1] = {label,norm(sfile),norm(stack),norm(script),cleaned}
end
local function capture(label)
  return "call v:lua.capture_runtime_stack('"..label.."',expand('<sfile>'),expand('<stack>'),expand('<script>'),getstacktrace())"
end
fn.writefile({capture('script'), 'function! StackProbeInner(depth)', capture('function'),
  'if a:depth > 0', 'call StackProbeInner(a:depth - 1)', 'endif', 'endfunction',
  'autocmd User StackProbeEvent '..capture('autocmd')}, files[2])
fn.writefile({'execute "source " . fnameescape(' .. fn.string(files[2]) .. ')',
  'call StackProbeInner(2)', 'doautocmd User StackProbeEvent', capture('back at script')},files[1])
vim.cmd.source(fn.fnameescape(files[1]))
vim.cmd('autocmd! User StackProbeEvent')
vim.cmd('delfunction StackProbeInner')
fn.delete(dir,'rf')
fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
