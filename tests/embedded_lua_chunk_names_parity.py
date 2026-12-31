#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the file names of runtime Lua code.

The binary carries compiled copies of runtime Lua files. Whatever loads one (require, a plugin/ file,
vim.loader), the code must name the file under $VIMRUNTIME: `:verbose` "Last set from",
debug.getinfo().source and the position in an error message. The modules that nvim itself preloads
(vim.fs, vim.inspect, vim._core.*) keep the short names it gives them. The start mode changes neither.

usage: embedded_lua_chunk_names_parity.py <binary>
"""

import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from _editor_env import ROOT, editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local out = { modules = {} }
local rt = vim.env.VIMRUNTIME
if vim.env.WITH_LOADER == '1' then vim.loader.enable() end
local function short(text)
  return (text:gsub(vim.pesc(rt), '<rt>'):gsub(vim.pesc(vim.fn.resolve(rt)), '<rt>'))
end
for _, name in ipairs({
  'vim.lsp', 'vim.lsp.buf', 'vim.lsp.completion', 'vim.lsp.util', 'vim.treesitter',
  'vim.treesitter.languagetree', 'vim.treesitter.highlighter', 'vim.diagnostic', 'vim.filetype',
  'vim.filetype.detect', 'vim.fs', 'vim.snippet', 'vim.iter', 'vim.health', 'vim.secure', 'man',
  'vim._core.editor', 'vim._core.util', 'vim.inspect', 'vim.loader', 'vim.F', 'vim.keymap',
}) do
  local module = require(name)
  local sources = {}
  if type(module) == 'table' then
    for _, value in pairs(module) do
      if type(value) == 'function' then
        local info = debug.getinfo(value, 'S')
        if info.what ~= 'C' then
          local readable = vim.fn.filereadable(info.source:sub(2))
          sources[short(info.source) .. ' ' .. info.short_src .. ' ' .. readable] = true
        end
      end
    end
  end
  out.modules[name] = vim.fn.sort(vim.tbl_keys(sources))
end
out.verbose = {}
for _, command in ipairs({ 'command Man', 'autocmd nvim.lsp.enable', 'command Inspect', 'command TOhtml',
  'autocmd nvim.lsp', 'nmap grn', 'nmap gx' }) do
  local ok, text = pcall(vim.fn.execute, 'verbose ' .. command)
  local froms = {}
  for from in text:gmatch('Last set from ([^\n]*)') do froms[#froms + 1] = short(vim.fn.expand(from)) end
  out.verbose[command] = { ok, froms }
end
out.errors = {}
for name, call in pairs({
  completion = function() vim.lsp.completion.enable('x', 1, 1) end,
  util = function() vim.lsp.util.convert_input_to_markdown_lines(1, 2, 3) end,
  treesitter = function() vim.treesitter.get_parser(0, 'nosuchlanguage', { error = true }) end,
}) do
  local _, message = pcall(call)
  out.errors[name] = short(tostring(message))
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
"""


# --clean, -u NONE, and a start with a user config, with and without vim.loader.
STARTS = [(["--clean"], "0"), (["--clean"], "1"), (["-u", "NONE"], "0"), ([], "0"), ([], "1")]


def run(binary: Path, runtime: Path, home: Path, args: list[str], loader: str) -> dict:
    # Both editors use the same path: Lua shortens a long name in error messages.
    shutil.rmtree(home, ignore_errors=True)
    home.mkdir()
    link = home / "rt"
    link.symlink_to(runtime)
    config = home / "config/nvim"
    config.mkdir(parents=True)
    (config / "init.lua").write_text("vim.g.mapleader = ' '\n", encoding="utf-8")
    (home / "probe.lua").write_text(PROBE, encoding="utf-8")
    out = home / "out.json"
    result = subprocess.run(
        [str(binary), *args, "--headless", "-n", "-V1", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, VIMRUNTIME=str(link), OUT=str(out), WITH_LOADER=loader,
                       XDG_CONFIG_HOME=str(home / "config"), NVIM_APPNAME="nvim"),
        cwd=home, capture_output=True, text=True, timeout=120,
    )
    if not out.is_file():
        raise SystemExit(f"{binary}: no result\n{result.stderr[-2000:]}")
    # Some runtime files differ from upstream's, so their line numbers do too.
    return json.loads(re.sub(r"(\bline |\.lua:)\d+", r"\1N", out.read_text(encoding="utf-8")))


def main() -> None:
    binary, oracle = Path(sys.argv[1]).resolve(), pinned_nvim()
    failed = 0
    with tempfile.TemporaryDirectory(prefix="chunk-names-") as directory:
        tmp = Path(directory).resolve()
        for args, loader in STARTS:
            want = run(oracle, oracle.parents[1] / "share/nvim/runtime", tmp / "home", args, loader)
            got = run(binary, ROOT / "runtime", tmp / "home", args, loader)
            if "NONE" not in args:
                assert any("plugin/man.lua" in name for name in want["verbose"]["command Man"][1]), want["verbose"]
            assert want["modules"]["vim.lsp.buf"][0].startswith("@<rt>/lua/vim/lsp/buf.lua "), want["modules"]
            for group in want:
                for name, value in want[group].items():
                    if got[group][name] != value:
                        failed += 1
                        print(f"{args} loader={loader} {group} {name}:\n  nvim {value}\n  rvim {got[group][name]}")
    if failed:
        raise SystemExit(f"FAIL: {failed} names differ")
    print("PASS: runtime Lua code names its files as nvim does")


if __name__ == "__main__":
    main()
