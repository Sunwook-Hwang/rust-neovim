#!/usr/bin/env python3
"""Full-options cmdline completion parity against official nvim.

Verifies 1:1 parity of `vim.fn.getcompletion('set <opt>{=,+=,-=}', 'cmdline')`
across all Neovim options (`nvim_get_all_options_info()`), plus cleared
listflag options (`whichwrap`, `formatoptions`, `cpoptions`, `shortmess`,
`mouse`, `concealcursor`) and prefix-completion edge cases. Also the names of the other generic
completions (functions, events, `++opt`, menus, checks), what `vim._expand_pat` may answer, and
what a completion sees when the keys are typed: the text after the cursor, the command after a
bar, and the pattern after a match was inserted.

Regression guard for P0 #9/50 (`whichwrap` erroneously completing `,`).

Usage: option_cmdline_completion_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path

# Options whose default/completed values embed the binary's install or state paths.
ENV_PATH_OPTS = {
    "backupdir",
    "directory",
    "helpfile",
    "packpath",
    "runtimepath",
    "undodir",
    "viewdir",
}

PROBE = r"""
local out = os.getenv('OPTCOMP_OUT')
local skip = {}
for _, v in ipairs(vim.json.decode(os.getenv('OPTCOMP_SKIP'))) do
  skip[v] = true
end

local names = vim.tbl_keys(vim.api.nvim_get_all_options_info())
table.sort(names)

local all_res = {}
for _, name in ipairs(names) do
  if not skip[name] then
    all_res[name] = {
      eq = vim.fn.getcompletion('set ' .. name .. '=', 'cmdline'),
      add = vim.fn.getcompletion('set ' .. name .. '+=', 'cmdline'),
      sub = vim.fn.getcompletion('set ' .. name .. '-=', 'cmdline'),
    }
  end
end

local prefix_cases = {
  'set diffopt=algorithm:',
  'set diffopt=inline:',
  'set eventignore=-',
  'set eventignore=Buf',
  'set fillchars=eob:',
  'set listchars=tab:',
  'set whichwrap=b,',
  'set whichwrap=b,s,',
  'set formatoptions=t',
  'set cpoptions=a',
  'set shortmess=f',
  'set mouse=a',
  'set concealcursor=n',
  'set completeopt=menu,',
  'set wildmode=full:',
  'set encoding=utf',
  'set winhighlight=Norm',
}
local prefix_res = {}
for _, cmd in ipairs(prefix_cases) do
  prefix_res[cmd] = vim.fn.getcompletion(cmd, 'cmdline')
end

-- Clear listflag options so original values do not mask extra/missing flags in `+=`.
local listflag_opts = {
  'whichwrap',
  'formatoptions',
  'cpoptions',
  'shortmess',
  'mouse',
  'concealcursor',
}
local cleared_res = {}
for _, opt in ipairs(listflag_opts) do
  vim.cmd('set ' .. opt .. '=')
  cleared_res[opt] = {
    eq = vim.fn.getcompletion('set ' .. opt .. '=', 'cmdline'),
    add = vim.fn.getcompletion('set ' .. opt .. '+=', 'cmdline'),
    sub = vim.fn.getcompletion('set ' .. opt .. '-=', 'cmdline'),
  }
end

vim.cmd([[
  menu Rvim.Sub.One <Nop>
  menu Rvim.Two\ words <Nop>
  function! RvimOne()
  endfunction
  function! g:RvimTwo(a)
  endfunction
  function! Listed(lead, line, pos)
    call add(g:seen, ['listed', a:lead, a:line, a:pos, getcmdcompltype(), getcmdcomplpat()])
    return ['alpha one', 'beta']
  endfunction
  function! Joined(lead, line, pos)
    call add(g:seen, ['joined', a:lead, a:line, a:pos, getcmdcompltype(), getcmdcomplpat()])
    return "abc\nabd\nx y"
  endfunction
  command! -nargs=* -complete=customlist,Listed Listed :
  command! -nargs=* -complete=custom,Joined Joined :
  cnoremap <F2> <Cmd>call add(g:seen, [getcmdline(), getcmdpos(), getcmdcomplpat(), getcmdcompltype()])<CR>
  let g:seen = []
]])
vim.api.nvim_create_user_command('Called', ':', {
  nargs = '*',
  complete = function(...)
    vim.fn.add(vim.g.seen, 0)
    vim.g.called = { ... }
    return { 'gamma', 'delta' }
  end,
})
local names_res = {}
for _, wildoptions in ipairs({ '', 'fuzzy' }) do
  vim.o.wildoptions = wildoptions
  for _, cmd in ipairs({
    'call str', 'call Rvim', 'call g:Rvim', 'echo pw', 'echo g:Rvim', 'autocmd Buf', 'autocmd ',
    'e ++', 'e ++f', 'e ++ff=', 'e ++enc=utf', 'e ++bad=', 'e ++ff=x', 'emenu ', 'emenu Rvim.',
    'emenu Rvim.Sub.', 'menu Rvim.', 'checkhealth vim', 'lsp ', 'lsp en', 'history ', 'sign ',
    'syntax ', 'syntime ', 'syntax list @', 'highlight Norm', 'echo $HO', 'set ei=-Buf',
    'set eiw=Win', 'set eiw=', 'set sw-=', 'set t_ab=', 'set wig-=', 'set dip-=in',
    'set cpo=a', 'set tags=', 'command -complete=', 'command -addr=', 'packadd ', 'colorscheme d',
    'filetype ', 'messages ', 'profile ', 'behave ', 'retab ', 'delcommand ', 'delfunction ',
  }) do
    names_res[wildoptions .. '|' .. cmd] = vim.fn.getcompletion(cmd, 'cmdline')
  end
end
vim.o.wildoptions = ''

local typed_res = {}
local function typed(name, keys)
  vim.g.seen = {}
  vim.g.called = nil
  keys = vim.api.nvim_replace_termcodes(keys .. '<F2><Esc>', true, true, true)
  vim.api.nvim_feedkeys(keys, 'tmx', false)
  typed_res[name] = { seen = vim.g.seen, called = vim.g.called or vim.NIL }
end
for _, keys in ipairs({
  ':Listed a cd<Left><Left><Left><Tab>',
  ':Listed a<Tab><Tab>',
  ':Joined ab cd<Left><Left><Left><Tab>',
  ':echo 1|Joined a<Tab><Tab>',
  ':Called g cd<Left><Left><Left><Tab>',
  ':set cpo=a|B<Left><Left><Tab>',
  ':set mouse=nv<Left><Tab>',
  ':set diffopt=algorithm:p,inline:<Left><Left><Left><Left><Left><Left><Left><Left><Tab>',
  ':echo 1|set fillchars=<Tab>',
  ':echo 1|set fillchars=<Tab><Tab>',
  ':echo 1|set diffopt=inline:<Tab><Tab>',
  ':set fillc<Tab>',
  ':set ei=Buf<Tab><Tab><C-P>',
  ':call strl<Tab>',
  ':e ++f<Tab>',
  ':emenu Rvim.<Tab><Tab>',
}) do
  typed(keys, keys)
end

local expand_res = {}
local expand_pat = vim._expand_pat
for name, answer in pairs({
  back_two = { { 'ZZ' }, -2 },
  back_one = { { 'ZZ', 'ZY' }, -1 },
  none = { {}, 0 },
  whole = { { 'one', 'two' }, 0 },
  after_dot = { { 'xx' }, 4 },
  too_long = { { 'ZZ' }, 99 },
  a_number = { { 'ZZ', 3 }, 0 },
  a_key = { { 'ZZ', key = 'x' }, 0 },
  only_keys = { { key = 'x' }, 0 },
  a_hole = { { [1] = 'ZZ', [3] = 'x' }, 0 },
  no_list = { 'ZZ', 0 },
  no_prefix = { { 'ZZ' }, '0' },
  half = { { 'ZZ' }, 0.5 },
}) do
  vim._expand_pat = function()
    return answer[1], answer[2]
  end
  expand_res[name] = {
    cmdline = vim.fn.getcompletion('lua vim.x', 'cmdline'),
    lua = vim.fn.getcompletion('vim.x', 'lua'),
  }
  typed('expand ' .. name, ':lua vim.x<Tab>')
end
vim._expand_pat = expand_pat

local f = assert(io.open(out, 'w'))
f:write(vim.json.encode({
  all = all_res,
  prefix = prefix_res,
  cleared = cleared_res,
  names = names_res,
  typed = typed_res,
  expand = expand_res,
}))
f:close()
"""


def detect_vimruntime(nvim_bin: str) -> str:
    p = subprocess.run(
        [nvim_bin, "--clean", "--headless", "-u", "NONE", "-i", "NONE",
         "-c", "lua io.write(vim.env.VIMRUNTIME or '')", "-c", "qa!"],
        capture_output=True, text=True, timeout=30,
    )
    return p.stdout.strip() if p.returncode == 0 else ""


def run_probe(binary: str, vimruntime: str) -> dict:
    with tempfile.TemporaryDirectory() as tmp:
        out_path = Path(tmp) / "out.json"
        probe_path = Path(tmp) / "probe.lua"
        probe_path.write_text(PROBE, encoding="utf-8")
        env = lua_env()
        env["OPTCOMP_OUT"] = str(out_path)
        env["OPTCOMP_SKIP"] = json.dumps(sorted(ENV_PATH_OPTS))
        if vimruntime:
            env["VIMRUNTIME"] = vimruntime
        p = subprocess.run(
            [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE",
             "-c", f"luafile {probe_path}", "-c", "qa!"],
            capture_output=True, text=True, timeout=60, env=env,
        )
        if p.returncode != 0:
            raise AssertionError(f"{binary} failed (rc={p.returncode}): {p.stderr}")
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    nvim_bin = oracle_path()
    if not nvim_bin:
        print("SKIP: nvim not found in PATH")
        return 0

    vimruntime = detect_vimruntime(nvim_bin)
    nv = run_probe(nvim_bin, vimruntime)
    rv = run_probe(rvi_bin, vimruntime)

    failures = []
    for section in ("all", "cleared"):
        nv_sec, rv_sec = nv[section], rv[section]
        if set(nv_sec) != set(rv_sec):
            failures.append(
                f"{section} keys differ: only_nvim={sorted(set(nv_sec) - set(rv_sec))} "
                f"only_rvi={sorted(set(rv_sec) - set(nv_sec))}"
            )
        for opt in sorted(set(nv_sec) & set(rv_sec)):
            for op in ("eq", "add", "sub"):
                if nv_sec[opt][op] != rv_sec[opt][op]:
                    failures.append(
                        f"{section}.{opt} ({op}): nvim={nv_sec[opt][op]} rvi={rv_sec[opt][op]}"
                    )

    for cmd in sorted(nv["prefix"]):
        if nv["prefix"][cmd] != rv["prefix"].get(cmd):
            failures.append(
                f"prefix {cmd!r}: nvim={nv['prefix'][cmd]} rvi={rv['prefix'].get(cmd)}"
            )

    for section in ("names", "typed", "expand"):
        for case in sorted(nv[section]):
            if nv[section][case] != rv[section].get(case):
                failures.append(
                    f"{section} {case!r}: nvim={nv[section][case]} rvi={rv[section].get(case)}"
                )
    if nv["typed"]["expand back_two"]["seen"][0][0] != "luZZ":
        failures.append(f"the typed keys do not complete: {nv['typed']['expand back_two']}")

    if failures:
        print(f"FAIL: option_cmdline_completion_parity ({len(failures)} mismatches)", file=sys.stderr)
        for line in failures[:20]:
            print(f"  {line}", file=sys.stderr)
        return 1

    print(
        f"PASS: option_cmdline_completion_parity "
        f"(all={len(nv['all'])} options x 3 ops, cleared={len(nv['cleared'])} listflags, "
        f"prefix={len(nv['prefix'])}, names={len(nv['names'])}, "
        f"typed={len(nv['typed'])}, expand={len(nv['expand'])} cases)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
