#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""Built-in Lua and query ftplugin callbacks (#964 follow-up), rvim vs official Neovim.

1. Lua 'includeexpr' with cwd != project root (dotfiles repro): `mod.lua`, `mod/init.lua`,
   the rtp `lua/` fallback (e.g. `vim.fs`), a missing module, and a real `gf` on
   `require("options")`.
2. Tree-sitter 'foldexpr' on nested Lua folds (foldnestmax=20 and 1) and after an edit.
3. Query 'omnifunc' (fields, predicates, directives, symbols) and Lua 'omnifunc'
   (`vim.lua_omnifunc`) word sets.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, isolated_env, report  # noqa: E402


def run_editor(binary: Path, cwd: Path, td: Path, tag: str, script_body: str) -> dict:
    out_json = td / f"{tag}_out.json"
    init_path = td / f"init_{tag}.lua"
    init_path.write_text("", encoding="utf-8")
    script_vim = td / f"{tag}_driver.vim"
    script_vim.write_text(
        f"""
let g:loaded_python3_provider = 0
let g:loaded_node_provider = 0
let g:loaded_ruby_provider = 0
let g:loaded_perl_provider = 0
syntax on
filetype plugin indent on
{script_body}
call writefile([json_encode(s:res)], '{out_json}')
qa!
""",
        encoding="utf-8",
    )
    cmd = [str(binary), "--headless", "-n", "-i", "NONE", "-u", str(init_path), "-S", str(script_vim)]
    proc = subprocess.run(cmd, cwd=str(cwd), env=isolated_env(td / f"xdg_{tag}"),
                          capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
    if proc.returncode != 0 or not out_json.is_file():
        raise RuntimeError(f"{binary} {tag} failed rc={proc.returncode}\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}")
    res = json.loads(out_json.read_text(encoding="utf-8"))
    # The rtp fallback resolves into each editor's own install: keep the part from "/lua/".
    if isinstance(res.get("inc_rtp"), str):
        res["inc_rtp"] = re.sub(r"^.*(/lua/)", r"<RUNTIME>\1", res["inc_rtp"])
    return res


def check(a: dict, b: dict) -> list[str]:
    bad = []
    for key, suffix in (("inc_opts", "/lua/options.lua"), ("inc_pkg", "/lua/pkg/init.lua"),
                        ("inc_rtp", "/lua/vim/fs.lua"), ("gf_buf", "/lua/options.lua")):
        if not str(a[key]).endswith(suffix):
            bad.append(f"{key}: {a[key]!r} does not end with {suffix}")
    if not any(v.startswith(">") for v in a["folds_20"]):
        bad.append(f"folds_20 has no fold start: {a['folds_20']}")
    # folds_after_edit is compared with Neovim only: its Lua foldexpr reports -1 for lines
    # added in the same tick (the old [">1", "1", "1"] expectation was the Steel engine's).
    for key, word in (("q_eq", "#eq?"), ("q_set", "#set!"), ("q_name", "name:")):
        if word not in a[key]:
            bad.append(f"{key} lacks {word}: {a[key]}")
    if not (b["lo_start"] >= 0 and "nvim_buf_get_lines" in b["lo_words"]):
        bad.append(f"lua_omnifunc: {b}")
    return [f"rvim {x}" for x in bad]


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    with tempfile.TemporaryDirectory(prefix="ftplugin-parity-") as td_s:
        td = Path(td_s).resolve()
        # Create nested dotfiles-like layout under a separate cwd
        cwd_dir = td / "repo_root"
        cfg_dir = cwd_dir / "nvim" / ".config" / "nvim"
        lua_dir = cfg_dir / "lua"
        (lua_dir / "pkg").mkdir(parents=True)
        init_lua = cfg_dir / "init.lua"
        init_lua.write_text(
            'require("options")\n'
            'local function outer()\n'
            '  if true then\n'
            '    return 1\n'
            '  end\n'
            'end\n'
            'local x = 1\n'
            'local function one_liner() return 2 end\n',
            encoding="utf-8",
        )
        (lua_dir / "options.lua").write_text("vim.o.number = true\n", encoding="utf-8")
        (lua_dir / "pkg" / "init.lua").write_text("return {}\n", encoding="utf-8")

        query_dir = td / "queries" / "lua"
        query_dir.mkdir(parents=True)
        query_file = query_dir / "highlights.scm"
        query_file.write_text("(func\n(#eq\n", encoding="utf-8")

        zero_lua_script = f"""
edit {init_lua}
let s:inc_opts = eval(substitute(&l:includeexpr, 'v:fname', '"options"', 'g'))
let s:inc_pkg = eval(substitute(&l:includeexpr, 'v:fname', '"pkg"', 'g'))
let s:inc_rtp = eval(substitute(&l:includeexpr, 'v:fname', '"vim.fs"', 'g'))
let s:inc_miss = eval(substitute(&l:includeexpr, 'v:fname', '"no.such.mod"', 'g'))

" Foldexpr (default foldnestmax=20, clamped foldnestmax=1, and post-edit changedtick invalidation)
setlocal foldmethod=expr foldminlines=1 foldnestmax=20
lua vim.treesitter.get_parser():parse()
let s:folds_20 = map(range(1, line('$')), {{_, l -> eval(substitute(&l:foldexpr, '()', '(' . l . ')', ''))}})
call append(line('$'), ['local function added()', '  return 3', 'end'])
let s:folds_after_edit = map(range(1, line('$')), {{_, l -> eval(substitute(&l:foldexpr, '()', '(' . l . ')', ''))}})
bdelete!
edit {init_lua}
setlocal foldmethod=expr foldminlines=1 foldnestmax=1
let s:folds_1 = map(range(1, line('$')), {{_, l -> eval(substitute(&l:foldexpr, '()', '(' . l . ')', ''))}})

" Real `gf` on require("options")
call cursor(1, 10)
normal! gf
let s:gf_buf = resolve(expand('%:p'))

" Query omnifunc
edit {query_file}
call cursor(1, 5)
let s:q_start1 = eval(&l:omnifunc . "(1, '')")
let s:q_func = eval(&l:omnifunc . "(0, 'func')")
let s:q_eq = eval(&l:omnifunc . "(0, '#eq')")
let s:q_set = eval(&l:omnifunc . "(0, '#set')")
let s:q_name = eval(&l:omnifunc . "(0, 'name')")
call cursor(2, 4)
let s:q_start2 = eval(&l:omnifunc . "(1, '')")

let s:res = {{
  \\ 'inc_opts': s:inc_opts,
  \\ 'inc_pkg': s:inc_pkg,
  \\ 'inc_rtp': s:inc_rtp,
  \\ 'inc_miss': s:inc_miss,
  \\ 'folds_20': s:folds_20,
  \\ 'folds_after_edit': s:folds_after_edit,
  \\ 'folds_1': s:folds_1,
  \\ 'gf_buf': s:gf_buf,
  \\ 'q_start1': s:q_start1,
  \\ 'q_start2': s:q_start2,
  \\ 'q_func': type(s:q_func) == v:t_dict ? sort(copy(s:q_func.words)) : s:q_func,
  \\ 'q_eq': type(s:q_eq) == v:t_dict ? sort(copy(s:q_eq.words)) : s:q_eq,
  \\ 'q_set': type(s:q_set) == v:t_dict ? sort(copy(s:q_set.words)) : s:q_set,
  \\ 'q_name': type(s:q_name) == v:t_dict ? sort(copy(s:q_name.words)) : s:q_name,
  \\ }}
"""
        lua_omni_script = f"""
edit {init_lua}
call append(line('$'), ['vim.api.nvim_buf_get_'])
call cursor(line('$'), 21)
let s:lo_start = eval(&l:omnifunc . "(1, '')")
let s:lo_words = eval(&l:omnifunc . "(0, '')")
let s:res = {{
  \\ 'lo_start': s:lo_start,
  \\ 'lo_words': type(s:lo_words) == v:t_list ? sort(copy(s:lo_words)) : s:lo_words,
  \\ }}
"""
        got = {"a": run_editor(rvim, cwd_dir, td, "rvim_a", zero_lua_script),
               "b": run_editor(rvim, cwd_dir, td, "rvim_b", lua_omni_script)}
        ref = {"a": run_editor(nvim, cwd_dir, td, "nvim_a", zero_lua_script),
               "b": run_editor(nvim, cwd_dir, td, "nvim_b", lua_omni_script)}
    return report(name, got, ref, extra_failures=check(got["a"], got["b"]))


if __name__ == "__main__":
    raise SystemExit(main())
