#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for WS-M3 (per-buffer word token index for <C-n>/<C-p>/fuzzy)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE_LUA = r"""
local api = vim.api
vim.o.swapfile = false
vim.o.complete = '.,w,b'
vim.o.completeopt = 'menuone,noinsert'

local function collect_compl(keys)
  vim.fn.feedkeys(vim.api.nvim_replace_termcodes(keys, true, false, true), 'tx')
  local info = vim.fn.complete_info({ 'items', 'selected' })
  vim.fn.feedkeys(vim.api.nvim_replace_termcodes('<C-e><Esc>', true, false, true), 'tx')
  local words = {}
  for _, it in ipairs(info.items or {}) do
    words[#words + 1] = it.word
  end
  return words
end

-- Create 3 buffers: buf1 (current), buf2, buf3
local buf1 = api.nvim_create_buf(true, false)
local buf2 = api.nvim_create_buf(true, false)
local buf3 = api.nvim_create_buf(true, false)

api.nvim_buf_set_lines(buf2, 0, -1, false, {
  'local wsm3_other_first = 1',
  'local wsm3_other_second = 2',
  'local WSM3_UPPER_OTHER = 3',
  'local wsm3_shared_word = 4',
})
api.nvim_buf_set_lines(buf3, 0, -1, false, {
  'local wsm3_third_alpha = 1',
  'local wsm3_third_beta = 2',
})
api.nvim_buf_set_lines(buf1, 0, -1, false, {
  'local wsm3_top_before = 1',
  'local wsm3_dup_word = 2',
  'local wsm3_mid_line = 3',
  '', -- line 4: cursor editing line
  'local wsm3_below_first = 4',
  'local wsm3_dup_word = 5',
  'local wsm3_below_second = 6',
  'local wsm3_dash-token = 7',
})

api.nvim_set_current_buf(buf1)
local results = {}

-- 1) Forward <C-n>: cursor self-word exclusion + proximity/wrap order across buf1 -> buf2 -> buf3
api.nvim_win_set_cursor(0, { 4, 0 })
results.cn_prefix = collect_compl('iwsm3_<C-n>')

-- 2) Backward <C-p>: exact reverse order
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.cp_prefix = collect_compl('iwsm3_<C-p>')

-- 3) Cursor self-word exclusion when word appears ONLY at cursor
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.self_excluded = collect_compl('iwsm3_unique_only_here<C-n>')

-- 4) ignorecase + smartcase
vim.o.ignorecase = true
vim.o.smartcase = true
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.ic_lower = collect_compl('iwsm3_u<C-n>')
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.sc_upper = collect_compl('iWSM3_U<C-n>')
vim.o.ignorecase = false
vim.o.smartcase = false

-- 5) iskeyword change (`setlocal iskeyword+=-`) must invalidate cache immediately
vim.cmd('setlocal iskeyword+=-')
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.isk_dash = collect_compl('iwsm3_d<C-n>')
vim.cmd('setlocal iskeyword-=-')

-- 6) Insert + undo + redo invalidation
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
vim.fn.feedkeys(vim.api.nvim_replace_termcodes('owsm3_ephemeral_undo_token<Esc>', true, false, true), 'tx')
api.nvim_win_set_cursor(0, { 4, 0 })
results.after_insert = collect_compl('iwsm3_eph<C-n>')
vim.cmd('silent undo')
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.after_undo = collect_compl('iwsm3_eph<C-n>')

-- 7) Fuzzy completeopt (<C-n> and <C-p> tie-break order on duplicate words, v0.4.1 #16)
vim.o.completeopt = 'menuone,noinsert,fuzzy'
api.nvim_buf_set_lines(buf1, 3, 4, false, { '' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.fuzzy_cn = collect_compl('iw3bf<C-n>')

local buf3 = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(buf3, 0, -1, false, {
  'foo_alpha foo_beta',
  'foo_gamma foo_alpha',
  'foo_delta',
  'bar_one bar_two bar_one',
})
vim.o.complete = '.,b'
vim.o.completeopt = 'menu,menuone,fuzzy'
api.nvim_buf_set_lines(buf1, 3, 4, false, { 'fo' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.fuzzy_cp_tiebreak = collect_compl('A<C-p>')
api.nvim_buf_set_lines(buf1, 3, 4, false, { 'ba' })
api.nvim_win_set_cursor(0, { 4, 0 })
results.fuzzy_cp_sameline = collect_compl('A<C-p>')

print('\nRESULT_JSON=' .. vim.json.encode(results))
"""


def run_probe(binary: Path, runtime: Path | None) -> dict:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="wsm3-parity-") as td:
        script = Path(td) / "probe.lua"
        script.write_text(
            "local _ok, _err = xpcall(function()\n"
            + PROBE_LUA
            + "\nend, debug.traceback)\n"
            + "if not _ok then io.stderr:write('LUA_ERR: ' .. tostring(_err) .. '\\n'); vim.cmd('cq!') end\n"
            + "vim.cmd('qa!')\n",
            encoding="utf-8",
        )
        proc = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-n",
                "-i",
                "NONE",
                "-S",
                str(script),
            ],
            capture_output=True,
            stdin=subprocess.DEVNULL,
            text=True,
            env=env,
            timeout=30,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{binary} failed (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        for line in (proc.stderr + "\n" + proc.stdout).splitlines():
            pos = line.find("RESULT_JSON=")
            if pos >= 0:
                return json.loads(line[pos + len("RESULT_JSON=") :])
        raise RuntimeError(
            f"{binary} produced no RESULT_JSON:\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )


MULTIBYTE_CASES = [
    ("combining_no_cross", ["e\u0301 e\u0301clair cafe\u0301"], ["", "e", "e\u0301", "ca", "caf"]),
    ("hangul_no_cross", ["한 한글 한자 a ab"], ["", "한", "한글", "a", "ab"]),
    (
        "mixed_cross",
        ["🚀launch 🔥_hot 日本語_関数 a_한글 foo한글 한글foo _x _"],
        ["", "a", "a_", "foo", "한", "한글", "日", "日本", "_", "🚀", "🔥", "l", "関"],
    ),
    ("emoji_zwj", ["👨\u200d👩\u200d👧family 🚀🚀_two 🔥123"], ["", "🚀", "🔥", "f", "fa"]),
]


def run_multibyte_matrix(binary: Path, runtime: Path | None) -> dict:
    lua_parts = [
        """
local b1 = vim.api.nvim_get_current_buf()
_G.cap_mb = function()
  local w = {}
  for _, m in ipairs(vim.fn.complete_info({"matches"}).matches or {}) do w[#w+1] = m.word end
  _G.last_mb = w
  return ""
end
vim.cmd([[inoremap <expr> <F2> v:lua.cap_mb()]])
local out = {}
"""
    ]
    for name, lines, leaders in MULTIBYTE_CASES:
        lua_lines = "{" + ", ".join(json.dumps(x, ensure_ascii=False) for x in lines) + "}"
        lua_leaders = "{" + ", ".join(json.dumps(x, ensure_ascii=False) for x in leaders) + "}"
        for opt in ("menuone,noselect", "menuone,noselect,fuzzy"):
            for direction in ("<C-n>", "<C-p>"):
                for ic in ("false", "true"):
                    key = f"{name}|{opt}|{direction}|ic={ic}"
                    lua_parts.append(
                        f"""
do
  local b2 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b2, 0, -1, false, {lua_lines})
  vim.o.complete = ".,w,b"
  vim.o.completeopt = {json.dumps(opt)}
  vim.o.ignorecase = {ic}
  vim.o.smartcase = false
  local r = {{}}
  for _, p in ipairs({lua_leaders}) do
    vim.api.nvim_buf_set_lines(b1, 0, -1, false, {{""}})
    vim.api.nvim_feedkeys(vim.keycode("i" .. p .. {json.dumps(direction)} .. "<F2><Esc>"), "xt", false)
    r[p == "" and "EMPTY" or p] = _G.last_mb
  end
  out[{json.dumps(key)}] = r
  vim.api.nvim_buf_delete(b2, {{ force = true }})
end
"""
                    )
    with tempfile.TemporaryDirectory(prefix="wsm3-mb-") as tmp:
        tmp_path = Path(tmp)
        script = tmp_path / "matrix.lua"
        out_json = tmp_path / "out.json"
        lua_parts.append(
            f"local f = assert(io.open({json.dumps(str(out_json))}, 'w')); f:write(vim.json.encode(out)); f:close()\n"
        )
        script.write_text("\n".join(lua_parts), encoding="utf-8")
        env = editor_env(binary)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {script}", "-c", "qa!"],
            capture_output=True,
            stdin=subprocess.DEVNULL,
            text=True,
            env=env,
            timeout=60,
        )
        if proc.returncode != 0 or not out_json.is_file():
            raise RuntimeError(f"{binary} multibyte matrix failed (rc={proc.returncode}): {proc.stderr}")
        return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <path-to-rvi>", file=sys.stderr)
        return 2
    rvim = Path(sys.argv[1]).resolve()
    if not ORACLE.exists():
        print(f"FAIL: pinned nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1

    want = run_probe(ORACLE, None)
    got = run_probe(rvim, ROOT / "runtime")
    if got != want:
        print("FAIL: WS-M3 parity mismatch vs nvim 0.12.6", file=sys.stderr)
        print("WANT:", json.dumps(want, indent=2, sort_keys=True), file=sys.stderr)
        print("GOT: ", json.dumps(got, indent=2, sort_keys=True), file=sys.stderr)
        return 1

    want_mb = run_multibyte_matrix(ORACLE, None)
    got_mb = run_multibyte_matrix(rvim, ROOT / "runtime")
    if got_mb != want_mb:
        print("FAIL: WS-M3 multibyte/cross-class matrix mismatch vs nvim 0.12.6", file=sys.stderr)
        for k in sorted(want_mb):
            for lk in sorted(want_mb[k]):
                if want_mb[k][lk] != got_mb[k][lk]:
                    print(f"  [{k}] leader={lk!r}: want={want_mb[k][lk]} got={got_mb[k][lk]}", file=sys.stderr)
        return 1

    print(
        "PASS wsm3_word_index_parity "
        "(<C-n>/<C-p> order, self-word exclusion, ic/smartcase, iskeyword, insert/undo, fuzzy, "
        "224-cell multibyte/emoji/CJK/Hangul/combining/cross-class matrix; exact match with nvim 0.12.6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
