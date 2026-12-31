#!/usr/bin/env python3
"""An error value whose `__tostring` raises does not end rvim: the `pcall` around it gets the inner error (#700).

nvim 0.12.6 calls `__tostring` with no `pcall` of its own, so the inner error goes to the one around the API
function, `vim.fn` function or `vim.wait()` that ran the callback. Each case runs in an editor of its own and
prints what the `pcall`s gave. After many of them nvim hangs or dies when it ends, since the error left its own
frames half done: only what it printed counts. rvim has to end with 0.

Without a `pcall` around it both editors end with LuaJIT's message: tests/parity_28_messages_verify.py.
usage: error_tostring_raises_parity.py [binary]
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

DEFAULT = Path(__file__).resolve().parents[1] / "build/reovim/bin/nvim"
SCRIPT = r"""
local function bad(m) return setmetatable({}, { __tostring = function() error(m or 'inner', 0) end }) end
local tbl = { k = 1 }
local function badv() return setmetatable({}, { __tostring = function() error(tbl) end }) end
local out = {}
local function say(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), '|') end
_G.bad = bad
local cases = {
  function() vim.schedule(function() error(bad()) end) local t = vim.uv.hrtime(); say(pcall(vim.wait, 3000)); say((vim.uv.hrtime() - t) < 1e9) end,
  function() vim.schedule(function() error(badv()) end) local ok, e = pcall(vim.wait, 30); say(ok, e == tbl) end,
  function() say(pcall(vim.api.nvim_buf_call, 0, function() error(bad()) end)) end,
  function() vim.api.nvim_create_autocmd('User', { callback = function() error(bad()) end }); say(pcall(vim.api.nvim_exec_autocmds, 'User', {})) end,
  function() _G.bad = bad; say(pcall(vim.fn.luaeval, 'error(bad())')) end,
  function() _G.bad = bad; say(pcall(vim.api.nvim_exec2, 'lua error(bad())\nlet g:after = 1', {})); say(vim.g.after) end,
  function() _G.bad = bad; say(pcall(vim.cmd, 'lua error(bad())')); end,
  function() _G.bad = bad; say(pcall(vim.cmd, 'try | exe "lua error(bad())" | catch | let g:caught = 1 | endtry')); say(vim.g.caught) end,
  function() vim.schedule(function() error(bad()) end); vim.schedule(function() say('second') end) say(pcall(vim.wait, 30)); say(pcall(vim.wait, 30)) end,
  function() vim.schedule(function() local ok, e = pcall(vim.api.nvim_buf_call, 0, function() error(bad()) end); say('in', ok, e) end) say(pcall(vim.wait, 30)) end,
  function() vim.keymap.set('n', 'x', function() error(bad()) end) say(pcall(vim.cmd, 'normal x')) say(pcall(vim.cmd, 'normal x')) end,
  function() vim.api.nvim_create_user_command('X', function() error(bad()) end, {}) say(pcall(vim.cmd.X)) end,
  function() vim.fn.timer_start(1, function() error(bad()) end) say(pcall(vim.wait, 100)) end,
  function() vim.fn.timer_start(1, function() error(bad()) end) say(pcall(vim.fn.wait, 300, '0')) end,
  function() vim.api.nvim_create_autocmd('BufEnter', { callback = function() error(bad()) end }); say(pcall(vim.cmd.new)) say(#vim.api.nvim_list_wins()) say(pcall(vim.cmd, 'normal ix')) say(vim.api.nvim_get_current_line()) end,
  function() vim.api.nvim_buf_attach(0, false, { on_lines = function() error(bad()) end }) say(pcall(vim.api.nvim_buf_set_lines, 0, 0, -1, false, { 'a', 'b' })) say(vim.api.nvim_buf_line_count(0)) end,
  function() vim.o.opfunc = 'v:lua.O' ; O = function() error(bad()) end say(pcall(vim.cmd, 'normal! g@l')) end,
  function() say(pcall(vim.fn.sort, { 2, 1 }, function() error(bad()) end)) end,
  function() say(pcall(vim.fn.map, { 2, 1 }, function() error(bad()) end)) end,
  function() _G.bad = bad; vim.cmd('func F()\nlua error(bad())\nlet g:after = 1\nendfunc') say(pcall(vim.fn.F)) say(vim.g.after) say(pcall(vim.fn.F)) end,
  function() _G.bad = bad; say(pcall(vim.cmd, 'silent! lua error(bad())')) say(pcall(vim.fn.strlen, 'abc')) end,
  function() W = function() error(bad()) end vim.cmd('func Watch(...)\ncall v:lua.W()\nendfunc') vim.cmd("call dictwatcheradd(g:, 'w', 'Watch')") say(pcall(function() vim.g.w = 1 end)) say(vim.g.w) say(pcall(vim.fn.strlen, 'abc')) end,
}
if vim.g.case == 0 then
  io.stdout:write(#cases)
  vim.cmd('qa!')
end
cases[vim.g.case]()
say('messages', vim.fn.execute('messages'))
io.stdout:write('\n' .. table.concat(out, '\n') .. '\nEND\n')
io.stdout:flush()
vim.cmd('qa!')
"""
# nvim runs on with a mixed up Lua stack when a coroutine waits: `pcall` gives (false, 30) there.
IN_COROUTINE = r"""
local bad = setmetatable({}, { __tostring = function() error('inner', 0) end })
local said
local co = coroutine.create(function()
  vim.schedule(function() error(bad) end)
  local ok, e = pcall(vim.wait, 30)
  said = tostring(ok) .. e
  vim.schedule(function() error(bad) end)
  vim.wait(30)
end)
vim.schedule(function() error(bad) end)
xpcall(vim.wait, function(e) said = e end, 30)
io.stdout:write(said)
local ok, e = coroutine.resume(co)
io.stdout:write(('%s %s %s %s\nEND\n'):format(said, ok, e, coroutine.status(co)))
vim.cmd('qa!')
"""


def answer(binary: Path, script: str, case: int) -> tuple[str, int | None]:
    """What the case printed, and the exit code (`None` for an editor that does not end)."""
    with tempfile.TemporaryDirectory(prefix="tostring-raises-") as temporary:
        work = Path(temporary).resolve()
        (work / "home").mkdir()
        (work / "a.lua").write_text(script)
        command = [str(binary), "--clean", "-n", "--headless", "--cmd", f"let g:case={case}", "-c", "luafile a.lua"]
        env = editor_env(binary, work / "home")
        with (work / "out").open("wb") as out:
            editor = subprocess.Popen(command, cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT)
            try:
                code = editor.wait(timeout=6)
            except subprocess.TimeoutExpired:
                editor.kill()
                editor.wait()
                code = None
        text = (work / "out").read_text(errors="replace")
    return text.split("\nEND")[0].strip(), code


def main() -> int:
    oracle = oracle_path()
    if oracle is None:
        print("SKIP: nvim 0.12.6 is not available")
        return 0
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else DEFAULT).resolve()
    failed = 0
    count = int(answer(binary, SCRIPT, 0)[0])
    for case in range(1, count + 1):
        expected, actual = answer(oracle, SCRIPT, case)[0], answer(binary, SCRIPT, case)
        if actual != (expected, 0):
            failed += 1
            print(f"case {case}\n  nvim: {expected!r}\n  rvim: {actual!r}")
    actual = answer(binary, IN_COROUTINE, 0)
    if actual != ("innerfalseinner false inner dead", 0):
        failed += 1
        print(f"coroutine: {actual!r}")
    print(f"FAIL: {failed} cases" if failed else f"ok: {count + 1} cases")
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
