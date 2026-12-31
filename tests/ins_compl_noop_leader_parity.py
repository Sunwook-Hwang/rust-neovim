#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity test for ins_compl leader delete+reinsert (on_bytes, completion results)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_typed(binary: Path, runtime: Path | None, initial_text: str, setup_lua: str, keys: list[str], result_lua: str) -> dict:
    """Types each of `keys`, which leave no command pending, and returns what `result_lua` gives.

    The request after a key is answered when the key was handled, so no key waits behind another
    (which starts no completion) however slow the machine is."""
    with tempfile.TemporaryDirectory() as td:
        env = editor_env(binary, Path(td))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = EmbedSession([str(binary), "--clean", "-u", "NONE", "-i", "NONE", "-n", "--embed"], env)
        try:
            editor.attach_ui(100, 30, {})
            # A collection that takes longer than the timeout is cut short.
            setup_lua = "vim.o.autocompletetimeout = 100000\nvim.o.completetimeout = 0\n" + setup_lua
            lines = initial_text.splitlines()
            editor.request("nvim_exec_lua", ["vim.api.nvim_buf_set_lines(0, 0, -1, true, ...)\n" + setup_lua, [lines]])
            for key in keys:
                editor.request("nvim_input", [key])
                editor.request("nvim_exec_lua", ["return vim.fn.mode(1)", []])
            return editor.request("nvim_exec_lua", ["return " + result_lua, []])
        finally:
            editor.close()


def case_autocomplete_on_bytes(binary: Path, runtime: Path | None, delay_ms: int, at_once: bool) -> dict:
    setup = f"""
vim.o.swapfile = false
vim.o.completeopt = 'menu,menuone,noselect,popup,fuzzy'
vim.o.autocompletedelay = {delay_ms}
vim.bo.autocomplete = true
_G._ob = 0
vim.api.nvim_buf_attach(0, false, {{
  on_bytes = function() _G._ob = _G._ob + 1 end,
}})
"""
    # In one go every key finds the next one waiting, which starts no completion.
    keys = ["3GA0123456789<Esc>"] if at_once else ["3GA", *"0123456789", "<Esc>"]
    result = """{
  ob = _G._ob,
  line3 = vim.api.nvim_buf_get_lines(0, 2, 3, false)[1],
  completed_item = vim.v.completed_item,
}
"""
    return run_typed(
        binary,
        runtime,
        "local comment_0 = 1\nlocal comment_1 = 2\n  local total = 1 -- comment_0\n",
        setup,
        keys,
        result,
    )


def case_completion_parity(binary: Path, runtime: Path | None) -> dict:
    setup = """
vim.o.swapfile = false
vim.o.completeopt = 'menu,menuone,noselect'
vim.o.autocompletedelay = 0
vim.bo.autocomplete = true
function _G.MyComplete(findstart, base)
  if findstart == 1 then
    local line = vim.api.nvim_get_current_line()
    local col = vim.api.nvim_win_get_cursor(0)[2]
    local start = col
    while start > 0 and line:sub(start, start):match('[%w_]') do
      start = start - 1
    end
    return start
  end
  local items = { 'alpha_one', 'alpha_two', 'beta_one' }
  local res = {}
  for _, w in ipairs(items) do
    if w:sub(1, #base) == base then res[#res + 1] = w end
  end
  return res
end
vim.bo.completefunc = 'v:lua.MyComplete'
"""
    keys = [
        # 1) Select match via <C-n> and accept via <C-y> on line 4
        "4GA", *"val", "<C-n>", "<C-y>", "<Esc>",
        # 2) Select match via <C-n>, then cancel via <C-e> on line 5, which restores 'val'
        "5GA", *"val", "<C-n>", "<C-e>", "<Esc>",
        # 3) Backspace in leader then select on line 6
        "6GA", *"valx", "<BS>", "<C-n>", "<C-y>", "<Esc>",
        # 4) Mid-word completion ('val|tail') on line 7
        "7G0f|xi", "<C-n>", "<C-y>", "<Esc>",
        # 5) Custom completefunc (<C-x><C-u>) on line 8
        "8GA", *"alp", "<C-x>", "<C-u>", "<C-n>", "<C-y>", "<Esc>",
    ]  # fmt: skip
    result = """{
  lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
}
"""
    return run_typed(
        binary,
        runtime,
        "local value_alpha = 1\nlocal value_beta = 2\nlocal valtail = 3\n-- 4: \n-- 5: \n-- 6: \n-- 7: val|tail\n-- 8: \n",
        setup,
        keys,
        result,
    )


def case_iskeyword_midword(binary: Path, runtime: Path | None) -> dict:
    """Bug #12: mid-word <C-n> when 'iskeyword' includes '-' must treat '-' as a word char."""
    import subprocess
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    lua = (
        'local api = vim.api; '
        'local b = api.nvim_create_buf(false, true); '
        'api.nvim_buf_set_lines(b, 0, -1, false, {"foo-foo", "other"}); '
        'api.nvim_win_set_buf(0, b); '
        'vim.bo.iskeyword = "@,48-57,_,192-255,-"; '
        'vim.o.completeopt = "menuone,fuzzy,noinsert"; '
        'api.nvim_win_set_cursor(0, {1, 3}); '
        'api.nvim_feedkeys(api.nvim_replace_termcodes('
        '"i<C-n><C-r>=json_encode(map(complete_info([\\"items\\"]).items, \\"v:val.word\\"))<CR><Esc>", '
        'true, false, true), "nx", false); '
        'print("ISK_LINE=" .. api.nvim_buf_get_lines(b, 0, 1, false)[1])'
    )
    p = subprocess.run(
        [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua}", "-c", "qa!"],
        capture_output=True,
        text=True,
        env=env,
        timeout=15,
    )
    assert p.returncode == 0, f"{binary} failed rc={p.returncode}: {p.stderr}"
    for line in (p.stderr + "\n" + p.stdout).splitlines():
        if line.startswith("ISK_LINE="):
            return {"line": line[len("ISK_LINE="):]}
    raise AssertionError(f"missing ISK_LINE: {p.stderr}\n{p.stdout}")


def case_cpt_func_noinsert(binary: Path, runtime: Path | None) -> dict:
    """Bug #19: 'complete' containing 'o' or 'F{func}' with noinsert must not leave orig duplicated."""
    import subprocess
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    lua = (
        'local b = 0; '
        'local out = {}; '
        'vim.bo[b].completeopt = "menu,noinsert"; '
        '_G._omni_seen = {}; '
        '_G._omni_fn = function(fs, base) '
        '  if fs == 1 then return 0 end; '
        '  table.insert(_G._omni_seen, vim.fn.getline(".")); '
        '  return {"foobar"} '
        'end; '
        'vim.api.nvim_buf_set_lines(b, 0, -1, false, {"foo"}); '
        'vim.bo[b].omnifunc = "v:lua._omni_fn"; '
        'vim.bo[b].complete = "o"; '
        'vim.api.nvim_feedkeys("A\\14\\27", "nx", false); '
        'out.omni = _G._omni_seen; '
        '_G._f_seen = {}; '
        '_G._f_fn = function(fs, base) '
        '  if fs == 1 then return 0 end; '
        '  table.insert(_G._f_seen, vim.fn.getline(".")); '
        '  return {"foobar"} '
        'end; '
        'vim.api.nvim_buf_set_lines(b, 0, -1, false, {"foo"}); '
        'vim.bo[b].complete = "Fv:lua._f_fn"; '
        'vim.api.nvim_feedkeys("A\\14\\27", "nx", false); '
        'out.cpt_f = _G._f_seen; '
        'print("CPT_FUNC=" .. vim.json.encode(out))'
    )
    p = subprocess.run(
        [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua}", "-c", "qa!"],
        capture_output=True,
        text=True,
        env=env,
        timeout=15,
    )
    assert p.returncode == 0, f"{binary} failed rc={p.returncode}: {p.stderr}"
    for line in (p.stderr + "\n" + p.stdout).splitlines():
        if line.startswith("CPT_FUNC="):
            return json.loads(line[len("CPT_FUNC="):])
    raise AssertionError(f"missing CPT_FUNC: {p.stderr}\n{p.stdout}")


def case_cpt_tagfunc_thesaurusfunc(binary: Path, runtime: Path | None) -> dict:
    lua = r"""
vim.o.completeopt = 'menuone,noinsert'
_G._tfu_lines = {}
function _G._my_tfu(pat, flags, info)
  _G._tfu_lines[#_G._tfu_lines + 1] = vim.fn.getline('.')
  return { { name = 'foobar', filename = 'a.lua', cmd = '1' } }
end
vim.bo.tagfunc = 'v:lua._my_tfu'
vim.bo.complete = '.,t'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '' })
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('ifo<C-n><Esc>', true, false, true), 'nx', false)
local tfu_seen = _G._tfu_lines

_G._tsrfu_lines = {}
function _G._my_tsrfu(findstart, base)
  if findstart == 1 then return 0 end
  _G._tsrfu_lines[#_G._tsrfu_lines + 1] = vim.fn.getline('.')
  return { 'foobar' }
end
vim.bo.tagfunc = ''
vim.bo.thesaurusfunc = 'v:lua._my_tsrfu'
vim.bo.complete = '.,s'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '' })
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('ifo<C-n><Esc>', true, false, true), 'nx', false)
local tsrfu_seen = _G._tsrfu_lines
print('CPT_TFU=' .. vim.json.encode({ tfu = tfu_seen, tsrfu = tsrfu_seen }))
"""
    env = editor_env(binary)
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
    for line in (p.stderr + "\n" + p.stdout).splitlines():
        if line.startswith("CPT_TFU="):
            return json.loads(line[len("CPT_TFU="):])
    raise AssertionError(f"missing CPT_TFU: {p.stderr}\n{p.stdout}")


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvi-binary>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    assert ORACLE.exists(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    runtime = ROOT / "runtime"

    # 1. Verify exact buffer and on_bytes parity for autocomplete=true
    for delay, at_once in ((100000, True), (0, True), (20, False), (0, False)):
        want = case_autocomplete_on_bytes(ORACLE, None, delay, at_once)
        got = case_autocomplete_on_bytes(rvi, runtime, delay, at_once)
        # nvim deletes and reinserts the leader on every change (#144): same on_bytes count.
        assert got == want, f"delay={delay} at_once={at_once}: {got} != nvim {want}"

    # 2. Verify full completion parity (select, cancel <C-e>, backspace, mid-word, completefunc)
    want_c = case_completion_parity(ORACLE, None)
    got_c = case_completion_parity(rvi, runtime)
    assert got_c == want_c, f"completion parity mismatch:\ngot={json.dumps(got_c, indent=2)}\nwant={json.dumps(want_c, indent=2)}"

    # 3. Verify mid-word <C-n> with custom 'iskeyword' including '-' (Bug #12)
    want_isk = case_iskeyword_midword(ORACLE, None)
    got_isk = case_iskeyword_midword(rvi, runtime)
    assert got_isk == want_isk, f"iskeyword mid-word parity mismatch: got={got_isk} want={want_isk}"

    # 4. Verify 'complete' containing 'o' or 'F{func}' with noinsert (Bug #19)
    want_cpt = case_cpt_func_noinsert(ORACLE, None)
    got_cpt = case_cpt_func_noinsert(rvi, runtime)
    assert got_cpt == want_cpt, f"cpt func noinsert parity mismatch: got={got_cpt} want={want_cpt}"
    assert got_cpt == {"omni": ["foo"], "cpt_f": ["foo"]}, got_cpt

    # 5. Verify 'complete' containing 't'/'s' with tagfunc/thesaurusfunc (v0.4.1 Bug #7)
    want_tfu = case_cpt_tagfunc_thesaurusfunc(ORACLE, None)
    got_tfu = case_cpt_tagfunc_thesaurusfunc(rvi, runtime)
    assert got_tfu == want_tfu, f"cpt tagfunc/thesaurusfunc parity mismatch: got={got_tfu} want={want_tfu}"

    print("PASS ins_compl_noop_leader_parity (exact match with nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
