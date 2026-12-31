#!/usr/bin/env python3
"""Everything that replaces, adds or deletes whole lines, against Neovim 0.12.6.

Each command runs in a buffer with a listener: the lines, line2byte(), the changed ranges and the
counts of deleted bytes, codepoints and UTF-16 units that the listener is told must be the same, and
so must the buffer after an undo and after a redo.

    line_writers_parity.py <editor binary>
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out, big = {}, ('wörld '):rep(900)
local texts = {
  small = { 'one', '\ttwo  tabs', '', 'añ𝄞 four', '  five { x', 'six \t end' },
  empty = { '' },
  long = { big, 'b', big .. 'x', '', 'last' },
}
local function many()
  local lines = {}
  for i = 1, 700 do lines[i] = ('%d %s'):format(i, ('é'):rep(i % 40)) end
  return lines
end
texts.many = many()
local commands = {
  'copy 0', '2,3copy .', 'move 0', '2,3move $', 'copy $', '1,2move 4', 'retab! 4', 'set et | retab', 'retab 3',
  'luado return line:upper()', 'luado return linenr % 2 == 0 and "a\\0b" or nil', 'luado return ""',
  "call setline(1, 'x')", "call setline(2, ['p', '', 'q'])", "call append(0, ['a', 'b'])", "call append('$', 'z')",
  "call setline(1, repeat('é', 5000))", "call setline(line('$') + 1, 'new')", '%delete', '2delete', '$delete', '1,2delete',
  'normal! ONEW', 'normal! oNEW', 'normal! A more', "normal! xiab\rcd\ref", 'normal! 3Oa', 'normal! ddP', 'normal! xU', 'normal! xUU',
  'set ai cin | normal! jjo{x', 'set si | normal! 4Goif {', "normal! gRab\rcd", 'normal! gR\t\tx', "normal! Rab\rc\b\b\b",
  "call setreg('a', 'añ𝄞', 'v') | normal! $\"aP2\"ap", "call setreg('a', 'é', 'v') | normal! \"agP.", "call setreg('a', \"p\\nq\\nñ\", 'v') | normal! l2\"ap",
  "call setreg('a', \"ab\\n\\tc\\né\", \"\\<C-v>\") | normal! l3\"ap", "call setreg('a', ['ab', 'c'], 'b4') | normal! $\"aP\"azp",
  "call setreg('a', ['ab', 'c'], 'b') | set ve=all | normal! 7l\"ap", "call setreg('a', 'x', 'l') | call nvim_put(['m', 'é'], 'c', v:true, v:true)",
  'call nvim_put(["m", "é"], "l", v:true, v:false) | call nvim_put(["w"], "c", v:false, v:true)', "call setreg('a', 'x', 'v') | normal! <C-v>j\"ap",
  "set sts=4 sw=4 | normal! A \t \t\b\b", "set sts=4 noet | normal! A\t\tx\b\b", "normal! gR\tñ\b\b", "normal! gRé\t\b\b\b",
  'set fdm=marker | 1,2fold', 'set fdm=marker cms=/*%s*/ | 1,2fold | normal! zD', 'set fdm=marker | 1fold | 1fold | normal! ggzE',
  'silent %s/$/ {{{/ | set fdm=marker | normal! ggzd', 'silent %!cat', '2,3!sort -r', '1!true', 'silent global/./move 0', '%join', '%s/\\v(.)/\\1\\r/',
  'call nvim_buf_set_lines(0, 0, 1, v:false, ["r"])', 'call nvim_buf_set_lines(0, 0, -1, v:false, ["r", "", "tail"])',
  'call nvim_buf_set_lines(0, 0, 0, v:false, repeat(["ins é"], 300))', 'call nvim_buf_set_lines(0, 0, -1, v:false, [])',
  'call nvim_buf_set_lines(0, -2, -1, v:false, [repeat("w", 9000), "k"])', 'call nvim_buf_set_text(0, 0, 0, 0, 1, ["u", "v"])',
}
local function state()
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, true)
  local bytes = {}
  for _, line in ipairs({ 1, 2, math.floor(#lines / 2), #lines, #lines + 1 }) do bytes[#bytes + 1] = vim.fn.line2byte(line) end
  return { #lines, vim.fn.sha256(table.concat(lines, '\n')), bytes, vim.fn.getpos('.'), vim.bo.modified, vim.fn.foldlevel(1) }
end
for _, name in ipairs({ 'small', 'empty', 'long', 'many' }) do
  for _, command in ipairs(commands) do
    for _, listens in ipairs({ true, false }) do
      vim.cmd('silent! %bwipeout! | enew! | set all& | setlocal undolevels=-1')
      vim.api.nvim_buf_set_lines(0, 0, -1, true, texts[name])
      vim.cmd('setlocal undolevels=1000 nomodified commentstring=')
      local told = {}
      if listens then
        vim.api.nvim_buf_attach(0, false, { utf_sizes = true,
          on_lines = function(_, _, _, first, last, now, bytes, points, units)
            if #told < 40 then told[#told + 1] = { first, last, now, bytes, points, units } end
          end })
      end
      local ok, message = pcall(vim.cmd, vim.api.nvim_replace_termcodes(command, true, false, true))
      local result = { name, command, listens, ok or message:match('Vim.*'), state() }
      result[#result + 1] = told
      vim.cmd('silent! undo') result[#result + 1] = state()
      vim.cmd('silent! redo') result[#result + 1] = state()
      out[#out + 1] = result
    end
  end
end
for _, typed in ipairs({ 'O', 'o', 'Oabc', 'xO' }) do
  vim.cmd('silent! %bwipeout! | enew! | set buftype=prompt')
  vim.fn.prompt_setprompt(vim.fn.bufnr(), 'ask: ')
  vim.cmd('startinsert')
  vim.api.nvim_feedkeys(vim.keycode('some text<Esc>0' .. typed .. 'tail<Esc>'), 'xt', false)
  out[#out + 1] = { 'prompt', typed, vim.api.nvim_buf_get_lines(0, 0, -1, true) }
  vim.cmd('set nomodified')
end
vim.cmd('silent! %bwipeout! | enew! | set buftype=')
vim.fn.histadd('cmd', 'echo 1') vim.fn.histadd('cmd', 'é long one')
vim.api.nvim_create_autocmd('CmdwinEnter', { callback = function()
  out[#out + 1] = { 'cmdwin', vim.api.nvim_buf_get_lines(0, -4, -1, true) }
end })
vim.api.nvim_feedkeys(vim.keycode('q:<C-C><C-C>'), 'xt', false)
vim.fn.writefile({ vim.json.encode(out) }, vim.env.RESULT)
vim.cmd('qall!')
"""


def run(binary, root, tag):
    work = root / tag
    work.mkdir()
    script, result, home = work / "t.lua", work / "result.json", work / "home"
    script.write_text(SCRIPT)
    home.mkdir()
    done = subprocess.run([str(binary), "--clean", "--headless", "-n", "-S", str(script)], cwd=work, capture_output=True, timeout=300,
                          env=editor_env(binary, home, RESULT=str(result)))
    if not result.exists():
        sys.exit(f"{tag}: no result, rc {done.returncode}\n{done.stderr.decode(errors='replace')[-2000:]}")
    return json.loads(result.read_text())


def main():
    with TemporaryDirectory(prefix="line-writers-") as temporary:
        root = Path(temporary).resolve()
        ours, wanted = run(Path(sys.argv[1]).resolve(), root, "rvim"), run(oracle_path(), root, "nvim")
    differ = [(mine, theirs) for mine, theirs in zip(ours, wanted) if mine != theirs]
    for mine, theirs in differ[:20]:
        print(f"DIFF rvim {str(mine)[:900]}\n     nvim {str(theirs)[:900]}")
    if differ or len(ours) != len(wanted):
        sys.exit(f"line_writers_parity: {len(differ)} of {len(wanted)} differ, {len(ours)} answers")
    print(f"line_writers_parity: OK ({len(wanted)} answers)")


main()
