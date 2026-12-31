#!/usr/bin/env python3
"""What a user command executes: every replacement token against every kind of argument.

Each command's replacement is `call add(g:log, [<token>])` or `let g:raw = ...`, run with arguments that
hold blanks, backslashes, quotes, composing characters and prepended marks, through ':' and through
nvim_cmd() (which passes the arguments already split), with ranges, counts, bangs, registers and
modifiers. The logs and the errors must equal nvim 0.12.6.
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

PROBE = r"""
local result = {}
local function record(key, run)
  vim.g.log, vim.g.raw = {}, nil
  vim.v.errmsg = ''
  local ok, err = pcall(run)
  -- blob2list keeps bytes that are not valid UTF-8 comparable
  local function bytes(v)
    if type(v) == 'table' then return vim.tbl_map(bytes, v) end
    return type(v) == 'string' and vim.fn.keytrans(v) or v
  end
  result[key] = vim.inspect({ bytes(vim.g.log), bytes(vim.g.raw), ok or (tostring(err):gsub('^.-probe.lua:%d+: ', '')), vim.v.errmsg })
end
local function each(names) return vim.split(names, ' ') end

local tokens = each('args bang count line1 line2 range lt reg register mods arg argss')
local cases = {}
for _, quote in ipairs({ '', 'q-', 'f-', 'Q-', 'F-', 'x-' }) do
  for _, token in ipairs(tokens) do
    table.insert(cases, quote .. token)
    table.insert(cases, (quote .. token):upper())
  end
end
vim.list_extend(cases, { '', 'q-', 'f-', '-', '<args>', 'args><q-args', 'f-args>, <f-args' })
local arguments = {
  '', ' ', 'a', 'a b', ' a  b\tc ', [[a\ b c]], [[a\\ b]], [[a\\\ b]], [[tail\]], [[tail\\]], [[a\	b]],
  [["q" 'r']], [[\"x\" y]], 'e\204\129 x', '\204\129 x', 'x\\\204\129 y', '"\204\129 y', '\216\128" b', '\216\128 b',
  '\216\128\\ b', '\128 \255\\', '\237\149\156\234\184\128 \240\159\145\168\226\128\141\240\159\145\169 z',
  string.rep('long word ', 40) .. [[\ "end]], string.rep('x', 40) .. [["y\z]], '<args> <lt>', '~ % #', 'a | b',
}
vim.api.nvim_buf_set_lines(0, 0, -1, true, vim.fn.map(vim.fn.range(1, 9), 'string(v:val)'))
for _, nargs in ipairs({ '*', '1', '?', '0', '+' }) do
  for at, case in ipairs(cases) do
    vim.cmd(("command! -nargs=%s -bang -range -register Raw let g:raw = '<%s>'"):format(nargs, case))
    vim.cmd(('command! -nargs=%s -bang -range -register Log call add(g:log, [<%s>])'):format(nargs, case))
    vim.cmd(('command! -nargs=%s -count=7 Cnt let g:raw = "%s<%s>"'):format(nargs, at, case))
    for _, argument in ipairs(arguments) do
      local key = nargs .. '|' .. case .. '|' .. argument .. '|'
      record(key .. 'log', function() vim.cmd('Log ' .. argument) end)
      record(key .. 'raw', function() vim.cmd('2,4Raw! ' .. argument) end)
      if at % 5 == 0 then
        record(key .. 'cnt', function() vim.cmd('Cnt ' .. argument) end)
        record(key .. 'cnt3', function() vim.cmd('3Cnt ' .. argument) end)
      end
      record(key .. 'api', function()
        vim.api.nvim_cmd({ cmd = 'Log', args = { argument, 'two "w\\', 'x y' }, bang = true, reg = 'a' }, {})
      end)
    end
  end
end
vim.cmd('command! -nargs=* Mods let g:raw = "<mods>"')
vim.cmd("command! -nargs=* QMods call add(g:log, [<q-mods>, '<mods>', <f-mods>])")
local mods = each('aboveleft belowright botright browse confirm hide horizontal keepalt keepjumps keepmarks keeppatterns '
  .. 'leftabove lockmarks noautocmd noswapfile rightbelow sandbox silent silent! tab 0tab 1tab 9tab topleft unsilent '
  .. 'verbose 0verbose 3verbose vertical')
for i, a in ipairs(mods) do
  for j = i, #mods do
    for _, name in ipairs({ 'Mods', 'QMods' }) do
      record(a .. ' ' .. mods[j] .. ' ' .. name, function() vim.cmd(a .. ' ' .. mods[j] .. ' ' .. name .. ' x') end)
    end
  end
end
record('all mods', function() vim.cmd(table.concat(mods, ' ') .. ' QMods x') end)
vim.api.nvim_create_user_command('LuaMods', function(o) vim.g.raw = o.mods end, { nargs = '*' })
record('lua mods', function() vim.cmd(table.concat(mods, ' ') .. ' LuaMods x') end)
record('lua no mods', function() vim.cmd('LuaMods') end)
-- text around the tokens, escaped K_SPECIAL and unclosed '<'
for i, text in ipairs({ 'let g:raw = "<x <args> <" . "y>"', 'let g:raw = "a<lt>b <Tab><args>"', "let g:raw = 'x\192\128\128y <args> \128'",
  "let g:raw = '\128\254X<args>\128\254X'", "let g:raw = '<\128\254X>'", "let g:raw = 'open <args'", 'call add(g:log, <f-args>) | call add(g:log, <q-args>)' }) do
  record('text ' .. i, function() vim.cmd('command! -nargs=* T ' .. text); vim.cmd('T one') end)
end
io.open(os.getenv('OUT'), 'w'):write(vim.json.encode(result))
"""


def run(binary: str) -> dict:
    with tempfile.TemporaryDirectory(prefix="usercmd_replacement_") as tmp:
        home = Path(tmp).resolve()
        (home / "probe.lua").write_text(PROBE)
        out = home / "out.json"
        proc = subprocess.run(
            [str(Path(binary).absolute()), "--clean", "--headless", "-n", "-S", str(home / "probe.lua"), "+qa!"],
            cwd=home, env=editor_env(binary, home, OUT=str(out)), capture_output=True, text=True,
            errors="replace", timeout=240,
        )
        if not out.exists():
            raise SystemExit(f"FAIL: {binary}: no result\n{proc.stderr[-2000:]}")
        return json.loads(out.read_text(errors="surrogateescape").replace(str(home), "HOME"))


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    want, got = run(str(oracle_path())), run(binary)
    keys = [key for key in want if want[key] != got.get(key)] + [key for key in got if key not in want]
    for key in keys[:15]:
        print(f"  {key!r}\n    nvim {want.get(key)}\n    rvim {got.get(key)}", file=sys.stderr)
    if keys:
        print(f"FAIL: usercmd_replacement_parity ({len(keys)} of {len(want)} cases differ)", file=sys.stderr)
        return 1
    print(f"PASS: usercmd_replacement_parity ({len(want)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
