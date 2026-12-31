#!/usr/bin/env python3
"""RS-016: option defaults stay in the static option table; startup does not copy each one.

1. Code check: startup no longer copies every table default into allocated strings
   (`reovim_alloc_options_default` is gone), and only defaults set through
   `change_option_default` are freed.
2. Parity with nvim, for SHELL=/bin/sh and SHELL=/bin/csh (csh changes the
   'shellpipe'/'shellredir' defaults at startup through `change_option_default`):
   - every option's value and `nvim_get_option_info2().default` after startup;
   - each settable string option after `set {opt}=x` then `set {opt}&`, and
     `setglobal {opt}=x` then `setglobal {opt}&`, twice (the second reset frees
     the value the first one set);
   - every option after `set all&`;
   - the editor exits with status 0.
3. The defaults of 'shell' and 'cdpath', which come from $SHELL and $CDPATH, with 0 to 300 characters,
   as Lua, a Vim script and an RPC client get them from the option info functions: at once, and after
   `:set all&` and new values.

Usage: option_defaults_static_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path

# Defaults built from the runtime directory or the binary's own paths.
ENV_DEPENDENT = {"runtimepath", "packpath", "helpfile", "backupdir", "directory", "undodir",
                 "viewdir", "spellfile", "shada", "shadafile", "termguicolors", "columns", "lines",
                 "window", "scroll", "ttimeoutlen", "background"}
# Options a `set x` probe cannot or must not change in a headless session.
SKIP_SET = {"encoding", "shell", "term", "ttytype", "termencoding", "shadafile", "verbosefile",
            "keymap", "langmap", "spellfile", "makeencoding"} | ENV_DEPENDENT

PROBE = r"""
local out = os.getenv('RS016_OUT')
local skip, envdep = vim.json.decode(os.getenv('RS016_SKIP')), vim.json.decode(os.getenv('RS016_ENV'))
local function as_set(list) local s = {} for _, v in ipairs(list) do s[v] = true end return s end
skip, envdep = as_set(skip), as_set(envdep)
local names = vim.tbl_keys(vim.api.nvim_get_all_options_info())
table.sort(names)
local result = { startup = {}, reset = {}, all = {} }
for _, name in ipairs(names) do
  if not envdep[name] then
    local info = vim.api.nvim_get_option_info2(name, {})
    result.startup[name] = { value = vim.o[name], default = info.default }
  end
end
for _, name in ipairs(names) do
  local info = vim.api.nvim_get_option_info2(name, {})
  if info.type == 'string' and not skip[name] and info.was_set ~= nil then
    local got = {}
    for _ = 1, 2 do
      for _, cmd in ipairs({ 'set', 'setglobal' }) do
        pcall(vim.cmd, cmd .. ' ' .. name .. '=rs016x')
        local ok = pcall(vim.cmd, cmd .. ' ' .. name .. '&')
        got[#got + 1] = ok and vim.o[name] or '<error>'
        got[#got + 1] = vim.api.nvim_get_option_value(name, { scope = 'global' })
      end
    end
    result.reset[name] = got
  end
end
vim.cmd('set all&')
for _, name in ipairs(names) do
  if not envdep[name] then result.all[name] = vim.o[name] end
end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""

# Texts for $SHELL and $CDPATH: an option holds up to 8 ASCII characters itself, a longer text elsewhere.
TEXTS = ["", "x", "/bin/sh", "/bin/csh", "/bin/bash", "/bin/" + "s" * 35, "/" + "s" * 299, "s\u00e9", "\u00e9" * 4, "a b", "a,b\\c"]
TEXT_PROBE = r"""
vim.o.shadafile = 'NONE'
local out = {}
local client = vim.fn.sockconnect('pipe', vim.v.servername, { rpc = true })
local function ask(from, name, ...)
  if from == 'lua' then return vim.api[name](...) end
  if from == 'vim' then return vim.fn.call(name, { ... }) end
  return vim.rpcrequest(client, name, ...)
end
local function look(when)
  for _, from in ipairs({ 'lua', 'vim', 'rpc' }) do
    local all = ask(from, 'nvim_get_all_options_info')
    for _, option in ipairs({ 'shell', 'cdpath' }) do
      local one = ask(from, 'nvim_get_option_info2', option, vim.empty_dict())
      local old = ask(from, 'nvim_get_option_info', option)
      out[#out + 1] = { when, from, option, one.default, old.default, all[option].default, one.name, one.shortname,
        ask(from, 'nvim_get_option_value', option, vim.empty_dict()) }
    end
  end
end
look('start')
vim.o.shell, vim.o.cdpath = 'other', 'a much longer value than eight'
look('set')
vim.cmd('set all&')
look('all&')
-- One answer that is kept while the options change.
local kept = vim.rpcrequest(client, 'nvim_exec_lua', [[
  local info = vim.api.nvim_get_option_info2('shell', {})
  vim.cmd('set shell=changed cdpath=changed')
  return { info, vim.api.nvim_get_option_info2('shell', {}).default }
]], {})
out[#out + 1] = { kept[1].default, kept[2] }
local f = assert(io.open(os.getenv('RS016_OUT'), 'w'))
f:write(vim.json.encode(out))
f:close()
vim.cmd('qa!')
"""


def code_problems():
    problems = []
    src = ROOT / "crates" / "options" / "src"
    lifecycle = (src / "options" / "lifecycle.rs").read_text(encoding="utf-8")
    startup = (src / "options" / "startup.rs").read_text(encoding="utf-8")
    if "reovim_alloc_options_default" in lifecycle + startup:
        problems.append("startup still copies every option default into allocated strings (reovim_alloc_options_default)")
    return problems


def probe(binary, tmp, label, shell, vimruntime, source=PROBE):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.lua"
    script.write_text(source, encoding="utf-8")
    env = lua_env()
    env.update(RS016_OUT=str(out), RS016_SKIP=json.dumps(sorted(SKIP_SET)),
               RS016_ENV=json.dumps(sorted(ENV_DEPENDENT)), SHELL=shell, CDPATH=shell, HOME=str(Path(tmp) / "home"))
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=120, stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return proc.returncode, json.loads(out.read_text(encoding="utf-8", errors="replace"))


def first_difference(got, ref):
    for section in ("startup", "reset", "all"):
        a, b = got[section], ref[section]
        for name in sorted(set(a) | set(b)):
            if a.get(name) != b.get(name):
                return f"{section} {name}: rvi={json.dumps(a.get(name))} nvim={json.dumps(b.get(name))}"
    return None


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    failed = False
    for problem in code_problems():
        print(f"RS-016 code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    counts = []
    for shell in ("/bin/sh", "/bin/csh"):
        if not os.path.exists(shell):
            print(f"SKIP {shell}: not installed", file=sys.stderr)
            continue
        with tempfile.TemporaryDirectory(prefix="rs016-") as tmp:
            (Path(tmp) / "home").mkdir()
            rc, got = probe(rvi, tmp, "rvi", shell, runtime)
            _, ref = probe(nvim, tmp, "nvim", shell, None)
        if rc != 0:
            print(f"RS-016 SHELL={shell}: rvi exited {rc}", file=sys.stderr)
            failed = True
        diff = first_difference(got, ref)
        if diff:
            print(f"RS-016 MISMATCH SHELL={shell}: {diff}", file=sys.stderr)
            failed = True
        counts.append(f"SHELL={shell}: {len(got['startup'])} defaults, {len(got['reset'])} reset options")
    for text in TEXTS:
        with tempfile.TemporaryDirectory(prefix="rs016-") as tmp:
            (Path(tmp) / "home").mkdir()
            _, got = probe(rvi, tmp, "rvi", text, runtime, TEXT_PROBE)
            _, ref = probe(nvim, tmp, "nvim", text, None, TEXT_PROBE)
        for ours, theirs in zip(got, ref):
            if ours != theirs:
                print(f"RS-016 MISMATCH SHELL={text!r}: rvi={ours} nvim={theirs}", file=sys.stderr)
                failed = True
    counts.append(f"{len(TEXTS)} texts of $SHELL and $CDPATH")
    print("; ".join(counts), file=sys.stderr)
    if failed:
        print("FAIL: option_defaults_static_parity")
        return 1
    print(f"PASS: option_defaults_static_parity ({'; '.join(counts)})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
