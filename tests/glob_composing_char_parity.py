#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity regression test for glob() UTF-8 combining characters (Bug #16)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_probe(binary: Path, runtime: Path | None, test_dir: Path) -> dict:
    lua = f"""
vim.o.fileignorecase = false
local d = {json.dumps(str(test_dir))}
local function names(list)
  local out = {{}}
  for i, p in ipairs(list) do
    out[i] = vim.fn.fnamemodify(p, ':t')
  end
  table.sort(out)
  return out
end
-- Bug #17: searchpairpos() must not match brackets with trailing UTF-8 combining chars
local acute = string.char(204, 129)
local b = vim.api.nvim_create_buf(false, true)
vim.api.nvim_set_current_buf(b)
vim.api.nvim_buf_set_lines(b, 0, -1, false, {{ '()' .. acute .. ')' }})
vim.api.nvim_win_set_cursor(0, {{ 1, 0 }})
local sp_fwd1 = vim.fn.searchpairpos('(', '', ')', 'nW')

vim.api.nvim_buf_set_lines(b, 0, -1, false, {{ '((' .. acute .. '))' }})
vim.api.nvim_win_set_cursor(0, {{ 1, 0 }})
local sp_fwd2 = vim.fn.searchpairpos('(', '', ')', 'nW')

vim.api.nvim_buf_set_lines(b, 0, -1, false, {{ '((' .. acute .. ')' }})
vim.api.nvim_win_set_cursor(0, {{ 1, 4 }})
local sp_bwd = vim.fn.searchpairpos('(', '', ')', 'nbW')

-- v0.4.1 #6: stateful skip expression must not be re-evaluated when a delimiter is followed by non-combining UTF-8 ('한')
vim.api.nvim_buf_set_lines(b, 0, -1, false, {{ '( (x) )한' }})
vim.api.nvim_win_set_cursor(0, {{ 1, 0 }})
_G._skip_cols = {{}}
function _G._record_skip()
  _G._skip_cols[#_G._skip_cols + 1] = vim.fn.col('.')
  return 0
end
local sp_utf8_skip = vim.fn.searchpairpos('(', '', ')', 'nW', 'v:lua._record_skip()')
_G._skip_cols_bwd = {{}}
function _G._record_skip_bwd()
  _G._skip_cols_bwd[#_G._skip_cols_bwd + 1] = vim.fn.col('.')
  return 0
end
vim.api.nvim_win_set_cursor(0, {{ 1, 6 }})
local sp_utf8_skip_bwd = vim.fn.searchpairpos('(', '', ')', 'nbW', 'v:lua._record_skip_bwd()')

print('GLOB_JSON=' .. vim.json.encode({{
  prefix = names(vim.fn.glob(d .. '/a*', 0, 1)),
  prefix_suffix = names(vim.fn.glob(d .. '/a*.txt', 0, 1)),
  suffix = names(vim.fn.glob(d .. '/*.txt', 0, 1)),
  sp_fwd1 = sp_fwd1,
  sp_fwd2 = sp_fwd2,
  sp_bwd = sp_bwd,
  sp_utf8_skip = sp_utf8_skip,
  skip_cols = _G._skip_cols,
  sp_utf8_skip_bwd = sp_utf8_skip_bwd,
  skip_cols_bwd = _G._skip_cols_bwd,
}}))
"""
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    p = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua}", "-c", "qa!"],
        capture_output=True,
        text=True,
        env=env,
        timeout=15,
    )
    assert p.returncode == 0, f"{binary} failed rc={p.returncode}: {p.stderr}"
    for line in (p.stdout + "\n" + p.stderr).splitlines():
        if line.startswith("GLOB_JSON="):
            return json.loads(line[len("GLOB_JSON="):])
    raise AssertionError(f"missing GLOB_JSON: {p.stderr}\n{p.stdout}")


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvi-binary>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    assert ORACLE.exists(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    with tempfile.TemporaryDirectory(prefix="glob-composing-") as td:
        d = Path(td)
        (d / "a.txt").write_text("ok")
        (d / "a\u0301.txt").write_text("combining acute")
        (d / "a한.txt").write_text("non-combining hangul")
        want = run_probe(ORACLE, None, d)
        got = run_probe(rvi, ROOT / "runtime", d)
        assert got == want, f"glob combining-char parity mismatch:\ngot={got}\nwant={want}"

        # v0.4.1 #20: chmod 0444 (readable, non-searchable) directory must not leak entries via d_type fast path
        noexec = d / "noexec_dir"
        noexec.mkdir(mode=0o755)
        (noexec / "secret.txt").write_text("hidden")
        os.chmod(noexec, 0o444)
        try:
            lua_noexec = f"print('NOEXEC=' .. vim.json.encode(vim.fn.glob({json.dumps(str(noexec))} .. '/*.txt', true, true)))"
            def run_noexec(binary, rt):
                env = editor_env(binary)
                if rt is not None:
                    env["VIMRUNTIME"] = str(rt)
                p = subprocess.run(
                    [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua_noexec}", "-c", "qa!"],
                    capture_output=True, text=True, env=env, timeout=15,
                )
                assert p.returncode == 0, p.stderr
                for line in (p.stderr + "\n" + p.stdout).splitlines():
                    if line.startswith("NOEXEC="):
                        return json.loads(line[len("NOEXEC="):])
                raise AssertionError(p.stderr + p.stdout)
            want_nx = run_noexec(ORACLE, None)
            got_nx = run_noexec(rvi, ROOT / "runtime")
            assert got_nx == want_nx == [], f"v0.4.1 #20 noexec dir glob mismatch: got={got_nx}, want={want_nx}"
        finally:
            os.chmod(noexec, 0o755)

        # v0.4.1 #28: '^' is a glob metacharacter in Vim; '*^foo' must not use simple ASCII fast path
        (d / "foo").write_text("f")
        (d / "x^foo").write_text("xf")
        lua_caret = f"print('CARET=' .. vim.json.encode(vim.fn.glob({json.dumps(str(d))} .. '/*^foo', true, true)))"
        def run_caret(binary, rt):
            env = editor_env(binary)
            if rt is not None:
                env["VIMRUNTIME"] = str(rt)
            p = subprocess.run(
                [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua_caret}", "-c", "qa!"],
                capture_output=True, text=True, env=env, timeout=15,
            )
            assert p.returncode == 0, p.stderr
            for line in (p.stderr + "\n" + p.stdout).splitlines():
                if line.startswith("CARET="):
                    return json.loads(line[len("CARET="):])
            raise AssertionError(p.stderr + p.stdout)
        want_c = run_caret(ORACLE, None)
        got_c = run_caret(rvi, ROOT / "runtime")
        assert got_c == want_c, f"v0.4.1 #28 caret glob mismatch: got={got_c}, want={want_c}"
    print(f"PASS glob_composing_char_parity (exact match with nvim 0.12.6: {got})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
