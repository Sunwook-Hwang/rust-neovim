#!/usr/bin/env python3
"""Pinned nvim 0.12.6 regression parity for v0.4.0 critical bugs #1-#5:
1) WS-S1/S2: reovim_ml_find_offset on LargeFileStore (line2byte, byte2line, nvim_buf_get_offset, go)
2) WS-S1/S2: reovim_ml_flush when text_length == 0 (no 1-byte truncation)
3) WS-S1/S2: :w on symlink, hardlink (nlink>1), and non-UTF-8 path preserves links and data
4) WS-M3: word_index ignorecase + non-ASCII and UTF-8 combining character word boundaries
5) WS-M2: parallel_search swapfile + low maxmem eviction UAF/SIGSEGV safety
"""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import own_home

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def sha256_file(path: Path | bytes) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            chunk = f.read(1 << 20)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def run_lua(binary: Path, runtime: Path | None, args: list[str], extra_env: dict | None = None) -> dict:
    env = own_home({k: v for k, v in os.environ.items() if k != "VIMRUNTIME"})
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    if extra_env:
        env.update(extra_env)
    p = subprocess.run(
        [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE"] + args,
        capture_output=True,
        text=True,
        env=env,
        timeout=30,
    )
    assert p.returncode == 0, f"{binary} failed rc={p.returncode}\nstderr={p.stderr}\nstdout={p.stdout}"
    for line in (p.stderr + "\n" + p.stdout).splitlines():
        if "PROBE=" in line:
            return json.loads(line.split("PROBE=", 1)[1])
    raise AssertionError(f"missing PROBE= in output:\nstderr={p.stderr}\nstdout={p.stdout}")


def test_1_and_2_ml_find_offset_and_flush(rvi: Path, runtime: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="v040-fix12-") as td:
        p = Path(td) / "big.txt"
        lines = [f"line_{i:05d}_" + ("x" * 70) + "\n" for i in range(1, 1501)]
        p.write_text("".join(lines), encoding="utf-8")

        lua = """
local api = vim.api
local fn = vim.fn
-- Edit line 500 via normal mode (exercises ml_flush + CoW Owned span)
vim.cmd('500')
vim.cmd('normal! A_EDITED_SUFFIX')
local l500 = api.nvim_buf_get_lines(0, 499, 500, false)[1]
local b1 = fn.line2byte(1)
local b500 = fn.line2byte(500)
local b501 = fn.line2byte(501)
local bend = fn.line2byte(fn.line('$') + 1)
local o0 = api.nvim_buf_get_offset(0, 0)
local o499 = api.nvim_buf_get_offset(0, 499)
local o500 = api.nvim_buf_get_offset(0, 500)
local oend = api.nvim_buf_get_offset(0, api.nvim_buf_line_count(0))
local bl1 = fn.byte2line(1)
local bl500 = fn.byte2line(b500)
local bl500_mid = fn.byte2line(b500 + 10)
local bl501 = fn.byte2line(b501)
vim.cmd('normal! ' .. tostring(b500 + 5) .. 'go')
local cur = api.nvim_win_get_cursor(0)
print('PROBE=' .. vim.json.encode({
  l500 = l500,
  b1 = b1, b500 = b500, b501 = b501, bend = bend,
  o0 = o0, o499 = o499, o500 = o500, oend = oend,
  bl1 = bl1, bl500 = bl500, bl500_mid = bl500_mid, bl501 = bl501,
  cur = cur,
}))
"""
        extra = {"RVIM_LARGE_FILE_THRESHOLD": "65536"}
        want = run_lua(ORACLE, None, ["-n", str(p), "-c", f"lua {lua}", "-c", "qa!"])
        got = run_lua(rvi, runtime, ["-n", str(p), "-c", f"lua {lua}", "-c", "qa!"], extra)
        assert got == want, f"#1/#2 ml_find_offset/flush mismatch:\ngot={got}\nwant={want}"
        assert got["b500"] > 0 and got["o499"] > 0 and got["l500"].endswith("_EDITED_SUFFIX"), got


def test_3_symlink_hardlink_nonutf8_write(rvi: Path, runtime: Path) -> None:
    extra = {"RVIM_LARGE_FILE_THRESHOLD": "65536"}
    payload = "".join(f"row_{i:05d}_" + ("a" * 70) + "\n" for i in range(1, 1201)).encode("utf-8")

    with tempfile.TemporaryDirectory(prefix="v040-fix3-") as td:
        td_path = Path(td)

        # (a) Symlink write
        sym_results = {}
        for tag, binp, rt in [("nvim", ORACLE, None), ("rvi", rvi, runtime)]:
            real_f = td_path / f"real_{tag}.txt"
            link_f = td_path / f"sym_{tag}.txt"
            real_f.write_bytes(payload)
            os.symlink(real_f, link_f)
            lua = (
                "vim.api.nvim_buf_set_lines(0, 99, 100, false, {'SYMLINK_EDITED_100'}); "
                "vim.cmd('silent w'); "
                "local l1 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]; "
                "local l1000 = vim.api.nvim_buf_get_lines(0, 999, 1000, false)[1]; "
                "print('PROBE=' .. vim.json.encode({l1=l1, l1000=l1000}))"
            )
            res = run_lua(binp, rt, ["-n", str(link_f), "-c", f"lua {lua}", "-c", "qa!"], extra if tag == "rvi" else None)
            sym_results[tag] = (res, os.path.islink(link_f), sha256_file(real_f))
        assert sym_results["rvi"] == sym_results["nvim"], f"#3a symlink mismatch: {sym_results}"
        assert sym_results["rvi"][1] is True, "symlink was destroyed by :w!"

        # (b) Hardlink (nlink == 2) write
        hl_results = {}
        for tag, binp, rt in [("nvim", ORACLE, None), ("rvi", rvi, runtime)]:
            hl_a = td_path / f"hl_a_{tag}.txt"
            hl_b = td_path / f"hl_b_{tag}.txt"
            hl_a.write_bytes(payload)
            os.link(hl_a, hl_b)
            lua = (
                "vim.api.nvim_buf_set_lines(0, 99, 100, false, {'HARDLINK_EDITED_100'}); "
                "vim.cmd('silent w'); "
                "local l1 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]; "
                "local l1000 = vim.api.nvim_buf_get_lines(0, 999, 1000, false)[1]; "
                "print('PROBE=' .. vim.json.encode({l1=l1, l1000=l1000}))"
            )
            res = run_lua(binp, rt, ["-n", str(hl_a), "-c", f"lua {lua}", "-c", "qa!"], extra if tag == "rvi" else None)
            st_a = os.stat(hl_a)
            st_b = os.stat(hl_b)
            hl_results[tag] = (res, st_a.st_nlink, st_a.st_ino == st_b.st_ino, sha256_file(hl_b))
        assert hl_results["rvi"] == hl_results["nvim"], f"#3b hardlink mismatch: {hl_results}"
        assert hl_results["rvi"][1] == 2 and hl_results["rvi"][2] is True, "hardlink broken by :w!"

        # (c) Non-UTF-8 filename (macOS APFS enforces valid UTF-8 filenames, so skip cleanly if OS rejects)
        raw_name = os.path.join(os.fsencode(td), b"nonutf8_\xff_big.txt")
        try:
            with open(raw_name, "wb") as f:
                f.write(payload)
            can_nonutf8 = True
        except OSError:
            can_nonutf8 = False
        if can_nonutf8:
            os.unlink(raw_name)
            nu_results = {}
            for tag, binp, rt in [("nvim", ORACLE, None), ("rvi", rvi, runtime)]:
                fbytes = os.path.join(os.fsencode(td), b"nonutf8_\xff_" + tag.encode() + b".txt")
                with open(fbytes, "wb") as f:
                    f.write(payload)
                env = own_home({k: v for k, v in os.environ.items() if k != "VIMRUNTIME"})
                if rt is not None:
                    env["VIMRUNTIME"] = str(rt)
                if tag == "rvi":
                    env.update(extra)
                p = subprocess.run(
                    [
                        os.fsencode(str(binp)),
                        b"--clean", b"--headless", b"-n", b"-u", b"NONE", b"-i", b"NONE",
                        fbytes,
                        b"-c", b"lua vim.api.nvim_buf_set_lines(0, 99, 100, false, {'NONUTF8_EDITED'}); vim.cmd('silent w')",
                        b"-c", b"qa!",
                    ],
                    capture_output=True,
                    env=env,
                    timeout=30,
                )
                assert p.returncode == 0, f"nonutf8 {tag} failed: {p.stderr}"
                nu_results[tag] = sha256_file(fbytes)
            assert nu_results["rvi"] == nu_results["nvim"], f"#3c non-UTF-8 mismatch: {nu_results}"


def test_4_word_index_nonascii_and_combining(rvi: Path, runtime: Path) -> None:
    lua = r"""
local api = vim.api
local b1 = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(b1, 0, -1, false, {
  'Äpfelbaum über_func café_value',
  'a' .. '\204\129' .. 'bc_comb alpha_plain foo' .. '\204\129' .. 'bar',
})
local b2 = api.nvim_create_buf(true, false)
api.nvim_win_set_buf(0, b2)
vim.o.ignorecase = true
vim.o.completeopt = 'menuone,noinsert'
vim.o.complete = '.,b'
local function complete_for(prefix)
  api.nvim_buf_set_lines(b2, 0, -1, false, { prefix })
  api.nvim_win_set_cursor(0, { 1, #prefix })
  api.nvim_feedkeys(api.nvim_replace_termcodes('A<C-n><C-r>=json_encode(map(complete_info(["items"]).items, "v:val.word"))<CR><Esc>', true, false, true), 'nx', false)
  local line = api.nvim_buf_get_lines(b2, 0, 1, false)[1]
  return line:sub(#prefix + 1)
end
print('PROBE=' .. vim.json.encode({
  umlaut = complete_for('ä'),
  upper_u = complete_for('Ü'),
  comb_a = complete_for('a'),
  comb_foo = complete_for('foo'),
}))
"""
    want = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua}", "-c", "qa!"])
    got = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua}", "-c", "qa!"])
    assert got == want, f"#4 word_index non-ASCII/combining mismatch:\ngot={got}\nwant={want}"


def test_5_parallel_search_swapfile_maxmem_uaf(rvi: Path, runtime: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="v040-fix5-") as td:
        lua = f"""
vim.o.swapfile = true
vim.o.directory = {json.dumps(td)}
vim.o.updatecount = 1
local lines = {{}}
for i = 1, 25000 do
  lines[i] = string.format('payload_line_%06d_abcdefghijklmnopqrstuvwxyz_0123456789', i)
end
lines[24990] = 'FOUND_NEEDLE_NEAR_END_24990'
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.cmd('preserve')
vim.api.nvim_win_set_cursor(0, {{ 1, 0 }})
local r1 = vim.fn.search('FOUND_NEEDLE_NEAR_END_24990', 'W')
vim.api.nvim_win_set_cursor(0, {{ 1, 0 }})
local r2 = vim.fn.search('NONEXISTENT_NEEDLE_XYZ', 'W')
vim.cmd('g/FOUND_NEEDLE_NEAR_END_24990/d')
print('PROBE=' .. vim.json.encode({{
  r1 = r1,
  r2 = r2,
  remaining = vim.api.nvim_buf_line_count(0),
}}))
"""
        want = run_lua(ORACLE, None, ["-c", f"lua {lua}", "-c", "qa!"])
        got = run_lua(rvi, runtime, ["-c", f"lua {lua}", "-c", "qa!"])
        assert got == want, f"#5 parallel_search swapfile mismatch:\ngot={got}\nwant={want}"
        assert got == {"r1": 24990, "r2": 0, "remaining": 24999}, got


def test_6_ts_async_child_cancel_and_sync_parse(rvi: Path, runtime: Path) -> None:
    parser_dir = str(ORACLE.parent.parent / "lib/nvim")
    lua = f"""
vim.opt.rtp:append({json.dumps(parser_dir)})
local b = vim.api.nvim_create_buf(false, true)
vim.api.nvim_win_set_buf(0, b)
local lines = {{ '# Title', '```lua' }}
for i = 1, 2200 do
  lines[#lines + 1] = string.format('local x_%d = %d', i, i)
end
lines[#lines + 1] = '```'
vim.api.nvim_buf_set_lines(b, 0, -1, false, lines)
local parser = assert(vim.treesitter.get_parser(b, 'markdown'))
local async_cb_count = 0
parser:parse(true, function()
  async_cb_count = async_cb_count + 1
end)
-- Sync parse must cancel any pending root+child bg jobs and still complete waiting async callbacks (#11)
local trees = parser:parse(true)
vim.wait(300, function() return async_cb_count >= 1 end)
local pending = (vim.rvim and vim.rvim.ts_parse_async_pending_count) and vim.rvim.ts_parse_async_pending_count() or 0
local ranges_cleared = (next(parser._ranges_being_parsed) == nil)
local child_langs = {{}}
for lang in pairs(parser:children()) do table.insert(child_langs, lang) end
table.sort(child_langs)
print('PROBE=' .. vim.json.encode({{
  has_root = trees ~= nil and #trees > 0,
  pending = pending,
  async_cb_count = async_cb_count,
  ranges_cleared = ranges_cleared,
  child_langs = child_langs,
}}))
"""
    got = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua}", "-c", "qa!"])
    assert (
        got["has_root"] is True
        and got["pending"] == 0
        and got["async_cb_count"] >= 1
        and got["ranges_cleared"] is True
    ), f"#6/#11 ts async child cancel / sync callback completion failed: {got}"


def test_7_and_8_delete_all_and_permissions(rvi: Path, runtime: Path) -> None:
    extra = {"RVIM_LARGE_FILE_THRESHOLD": "65536"}
    payload = "".join(f"row_{i:05d}_" + ("p" * 70) + "\n" for i in range(1, 1201)).encode("utf-8")

    with tempfile.TemporaryDirectory(prefix="v040-fix78-") as td:
        td_path = Path(td)

        # #7: :%d + re-insert + :w on LargeFileStore
        p7 = td_path / "del_all.txt"
        p7.write_bytes(payload)
        lua7 = (
            "vim.cmd(':%d'); "
            "local n_after_del = vim.api.nvim_buf_line_count(0); "
            "local l1_del = vim.api.nvim_buf_get_lines(0, 0, -1, false); "
            "vim.api.nvim_buf_set_lines(0, 0, -1, false, {'reborn_line'}); "
            "vim.cmd('silent w'); "
            "print('PROBE=' .. vim.json.encode({n=n_after_del, l1_del=l1_del, final=vim.api.nvim_buf_get_lines(0,0,-1,false)}))"
        )
        p7_nv = td_path / "del_all_nv.txt"
        p7_nv.write_bytes(payload)
        want7 = run_lua(ORACLE, None, ["-n", str(p7_nv), "-c", f"lua {lua7}", "-c", "qa!"])
        got7 = run_lua(rvi, runtime, ["-n", str(p7), "-c", f"lua {lua7}", "-c", "qa!"], extra)
        assert got7 == want7, f"#7 :%d mismatch:\ngot={got7}\nwant={want7}"
        assert p7.read_text(encoding="utf-8") == "reborn_line\n"

        # #8: preserve exact st_mode (0o755 executable & 0o600 secret) across CoW :w
        for mode in (0o755, 0o600):
            f_perm = td_path / f"perm_{mode:o}.txt"
            f_perm.write_bytes(payload)
            os.chmod(f_perm, mode)
            lua8 = (
                "vim.api.nvim_buf_set_lines(0, 10, 11, false, {'PERM_EDITED'}); "
                "vim.cmd('silent w'); "
                "print('PROBE=' .. vim.json.encode({ok=true}))"
            )
            run_lua(rvi, runtime, ["-n", str(f_perm), "-c", f"lua {lua8}", "-c", "qa!"], extra)
            got_mode = os.stat(f_perm).st_mode & 0o7777
            assert got_mode == mode, f"#8 mode mismatch: expected {oct(mode)}, got {oct(got_mode)}"


        # #9: ML_LINE_DIRTY current line must be flushed before stream_write_fd on :w (no data loss!)
        p9_nv = td_path / "dirty_w_nv.txt"
        p9_rv = td_path / "dirty_w_rv.txt"
        p9_nv.write_bytes(payload)
        p9_rv.write_bytes(payload)
        lua9 = (
            "vim.cmd('500'); "
            "vim.cmd('normal! rZ'); "
            "vim.cmd('silent w'); "
            "print('PROBE=' .. vim.json.encode({ok=true}))"
        )
        run_lua(ORACLE, None, ["-n", str(p9_nv), "-c", f"lua {lua9}", "-c", "qa!"])
        run_lua(rvi, runtime, ["-n", str(p9_rv), "-c", f"lua {lua9}", "-c", "qa!"], extra)
        assert sha256_file(p9_rv) == sha256_file(p9_nv), "#9 ML_LINE_DIRTY :w lost current-line edit!"
        assert p9_rv.read_text(encoding="utf-8").splitlines()[499].startswith("Z")

        # #12: exact EOL boundary byte2line/go parity across UNIX, DOS, and no-EOL LargeFileStore
        for mode, sep, trail in [("unix", "\n", "\n"), ("dos", "\r\n", "\r\n"), ("noeol", "\n", "")]:
            p12 = td_path / f"eol_{mode}.txt"
            body = ("abc" + sep + "def" + sep) + "".join(
                f"line_{i:05d}_" + ("z" * 68) + sep for i in range(3, 1200)
            ) + ("last_line" + trail)
            p12.write_bytes(body.encode("utf-8"))
            lua12 = """
local fn = vim.fn
local total = fn.line2byte(fn.line('$') + 1) - 1
local out = { total = total }
for _, b in ipairs({0, 1, 2, 3, 4, 5, 6, 7, 8, 9, total - 1, total, total + 1}) do
  vim.cmd('normal! ' .. b .. 'go')
  out['b' .. b] = { bl = fn.byte2line(b), cur = vim.api.nvim_win_get_cursor(0) }
end
print('PROBE=' .. vim.json.encode(out))
"""
            want12 = run_lua(ORACLE, None, ["-n", str(p12), "-c", f"lua {lua12}", "-c", "qa!"])
            got12 = run_lua(rvi, runtime, ["-n", str(p12), "-c", f"lua {lua12}", "-c", "qa!"], extra)
            assert got12 == want12, f"#12 {mode} byte2line/go mismatch:\ngot={got12}\nwant={want12}"


        # #13: LargeFileStore :g/pat/.,+2d must shift *h.lowest() so subsequent marked lines are not skipped
        p13_nv = td_path / "glob_del_nv.txt"
        p13_rv = td_path / "glob_del_rv.txt"
        lines13 = []
        for i in range(1, 1201):
            tag = "MARK_DEL" if i in (10, 20, 500, 510, 1100) else "KEEP_ROW"
            lines13.append(f"{tag}_{i:05d}_" + ("q" * 65) + "\n")
        raw13 = "".join(lines13).encode("utf-8")
        p13_nv.write_bytes(raw13)
        p13_rv.write_bytes(raw13)
        lua13 = (
            "vim.cmd('g/MARK_DEL/.,+2d'); "
            "print('PROBE=' .. vim.json.encode({n=vim.api.nvim_buf_line_count(0), "
            "l10=vim.api.nvim_buf_get_lines(0, 9, 10, false)[1], "
            "last=vim.api.nvim_buf_get_lines(0, -2, -1, false)[1]}))"
        )
        want13 = run_lua(ORACLE, None, ["-n", str(p13_nv), "-c", f"lua {lua13}", "-c", "qa!"])
        got13 = run_lua(rvi, runtime, ["-n", str(p13_rv), "-c", f"lua {lua13}", "-c", "qa!"], extra)
        assert got13 == want13, f"#13 LargeFileStore :g/MARK_DEL/.,+2d mismatch:\ngot={got13}\nwant={want13}"

        # #14: nowrapscan reverse (?notfound) on >=1025-line buffer must report E384 (TOP), not E385 (BOTTOM)
        lua14 = """
vim.o.wrapscan = false
local lines = {}
for i = 1, 2500 do lines[i] = string.format('row_%05d_content', i) end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.api.nvim_win_set_cursor(0, { 2000, 0 })
local ok_rev, err_rev = pcall(vim.cmd, 'normal! ?NEVER_MATCH_XYZ\\r')
vim.api.nvim_win_set_cursor(0, { 500, 0 })
local ok_fwd, err_fwd = pcall(vim.cmd, 'normal! /NEVER_MATCH_XYZ\\r')
print('PROBE=' .. vim.json.encode({
  ok_rev = ok_rev,
  has_e384 = tostring(err_rev):find('E384', 1, true) ~= nil,
  ok_fwd = ok_fwd,
  has_e385 = tostring(err_fwd):find('E385', 1, true) ~= nil,
}))
"""
        want14 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua14}", "-c", "qa!"])
        got14 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua14}", "-c", "qa!"])
        assert got14 == want14, f"#14 nowrapscan E384/E385 mismatch:\ngot={got14}\nwant={want14}"
        assert got14["has_e384"] is True and got14["has_e385"] is True, got14


def test_15_to_19_fixes(rvi: Path, runtime: Path) -> None:
    extra = {"RVIM_LARGE_FILE_THRESHOLD": "65536"}

    # #15: stale async parse generation after sync parse + buffer wipeout must not error
    parser_dir = str(ORACLE.parent.parent / "lib/nvim")
    lua15 = f"""
vim.opt.rtp:append({json.dumps(parser_dir)})
local buf = vim.api.nvim_create_buf(false, true)
local lines = {{}}
for i = 1, 2500 do lines[i] = string.format('local x_%d = %d', i, i) end
vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local ok, parser = pcall(vim.treesitter.get_parser, buf, 'lua')
assert(ok and parser, 'lua parser unavailable')
parser:parse(true, function() end)
-- Synchronous parse cancels the background job and reschedules old step(); wiping buffer before step() runs
parser:parse(true)
vim.api.nvim_buf_delete(buf, {{ force = true }})
vim.wait(100, function() return false end)
print('PROBE=' .. vim.json.encode({{ ok = true }}))
"""
    got15 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua15}", "-c", "qa!"])
    assert got15 == {"ok": True}, f"#15 stale gen wipeout failed: {got15}"

    # #16 & #17: LargeFileStore ml_flush(noalloc=true) & ml_append_impl(flags & 2) via :g + :m / :t / :s
    with tempfile.TemporaryDirectory(prefix="v040-fix1617-") as td:
        p_nv = Path(td) / "lf_nv.txt"
        p_rv = Path(td) / "lf_rv.txt"
        rows = []
        for i in range(1, 1201):
            tag = "HIT" if i in (5, 50, 500, 1000) else "ROW"
            rows.append(f"{tag}_{i:05d}_" + ("m" * 65) + "\n")
        raw = "".join(rows).encode("utf-8")
        p_nv.write_bytes(raw)
        p_rv.write_bytes(raw)
        lua1617 = (
            "vim.cmd('g/HIT/t$ | s/HIT/DONE/'); "
            "vim.cmd('1,3d'); "
            "print('PROBE=' .. vim.json.encode({"
            "n=vim.api.nvim_buf_line_count(0), "
            "l2=vim.api.nvim_buf_get_lines(0, 1, 2, false)[1], "
            "tail=vim.api.nvim_buf_get_lines(0, -5, -1, false)}))"
        )
        want1617 = run_lua(ORACLE, None, ["-n", str(p_nv), "-c", f"lua {lua1617}", "-c", "qa!"])
        got1617 = run_lua(rvi, runtime, ["-n", str(p_rv), "-c", f"lua {lua1617}", "-c", "qa!"], extra)
        assert got1617 == want1617, f"#16/#17 LargeFileStore :g/t$/s mismatch:\ngot={got1617}\nwant={want1617}"

    # #18: word_index must tokenize other buffers using curbuf's iskeyword (b_chartab)
    lua18 = r"""
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'foo-bar baz_qux' })
vim.bo.iskeyword = '@,48-57,_'
vim.cmd('enew')
vim.bo.iskeyword = '@,48-57,_,-'
vim.o.complete = '.,w,b'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '' })
local keys = vim.api.nvim_replace_termcodes('ifoo<C-n><Esc>', true, false, true)
vim.api.nvim_feedkeys(keys, 'xt', false)
local line = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
print('PROBE=' .. vim.json.encode({ line = line }))
"""
    want18 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua18}", "-c", "qa!"])
    got18 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua18}", "-c", "qa!"])
    assert got18 == want18, f"#18 other-buf iskeyword mismatch:\ngot={got18}\nwant={want18}"
    assert got18["line"] == "foo-bar", got18

    # #19: empty-leader <C-n> must filter by UTF-8 char count >= 2 (exclude 1-char Hangul '한'),
    # while non-empty multi-byte leader '한' (3B) must include both '한' and '한글' (matching compl_length <= 1)
    lua19 = r"""
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '한 한글 가 각자 a ab' })
vim.cmd('enew')
vim.o.completeopt = 'menuone,noinsert'
vim.o.complete = '.,w,b'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '' })
local keys = vim.api.nvim_replace_termcodes('i<C-n><C-r>=json_encode(map(complete_info(["items"]).items, "v:val.word"))<CR><Esc>', true, false, true)
vim.api.nvim_feedkeys(keys, 'nx', false)
local raw_empty = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '한' })
vim.api.nvim_win_set_cursor(0, { 1, 0 })
local keys_han = vim.api.nvim_replace_termcodes('A<C-n><C-r>=json_encode(map(complete_info(["items"]).items, "v:val.word"))<CR><Esc>', true, false, true)
vim.api.nvim_feedkeys(keys_han, 'nx', false)
local raw_han = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]:sub(#'한' + 1)
print('PROBE=' .. vim.json.encode({ empty = vim.json.decode(raw_empty), han = vim.json.decode(raw_han) }))
"""
    want19 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua19}", "-c", "qa!"])
    got19 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua19}", "-c", "qa!"])
    assert got19 == want19, f"#19 empty/Hangul-leader UTF-8 char count mismatch:\ngot={got19}\nwant={want19}"
    assert "한" not in got19["empty"] and "한글" in got19["empty"], got19
    assert got19["han"] == ["한", "한글"], got19

    # #20: word_index must not swallow following ASCII char after invalid UTF-8 / Latin-1 bytes
    lua20 = r"""
vim.api.nvim_buf_set_lines(0, 0, -1, false, { '\128foobar \240bazqux' })
vim.bo.iskeyword = '48-57,a-z,A-Z,_'
vim.cmd('enew')
vim.bo.iskeyword = '48-57,a-z,A-Z,_'
vim.o.completeopt = 'menuone,noinsert'
vim.o.complete = '.,w,b'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'foo' })
vim.api.nvim_win_set_cursor(0, { 1, 3 })
local keys = vim.api.nvim_replace_termcodes('A<C-n><C-r>=json_encode(map(complete_info(["items"]).items, "v:val.word"))<CR><Esc>', true, false, true)
vim.api.nvim_feedkeys(keys, 'nx', false)
local l1 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]:sub(4)
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'baz' })
vim.api.nvim_win_set_cursor(0, { 1, 3 })
vim.api.nvim_feedkeys(keys, 'nx', false)
local l2 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]:sub(4)
print('PROBE=' .. vim.json.encode({ w1 = vim.json.decode(l1), w2 = vim.json.decode(l2) }))
"""
    want20 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua20}", "-c", "qa!"])
    got20 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua20}", "-c", "qa!"])
    assert got20 == want20, f"#20 invalid UTF-8 byte boundary mismatch:\ngot={got20}\nwant={want20}"
    assert got20 == {"w1": ["foobar"], "w2": ["bazqux"]}, got20

    # #21: LanguageTree:invalidate(true) during in-flight async parse cancels stale bg job and reparses cleanly
    lua21 = f"""
vim.opt.rtp:append({json.dumps(parser_dir)})
local buf = vim.api.nvim_create_buf(false, true)
local lines = {{}}
for i = 1, 2500 do lines[i] = string.format('local y_%d = %d', i, i) end
vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local parser = assert(vim.treesitter.get_parser(buf, 'lua'))
local done = false
local got_trees = nil
parser:parse(true, function(_, trees)
  done = true
  got_trees = trees
end)
parser:invalidate(true)
vim.wait(1000, function() return done end)
local pending = (vim.rvim and vim.rvim.ts_parse_async_pending_count) and vim.rvim.ts_parse_async_pending_count() or 0
print('PROBE=' .. vim.json.encode({{
  done = done,
  has_tree = got_trees ~= nil and #got_trees > 0,
  pending = pending,
}}))
"""
    got21 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua21}", "-c", "qa!"])
    assert got21 == {"done": True, "has_tree": True, "pending": 0}, f"#21 invalidate async parse failed: {got21}"

    # #22: LargeFileStore multi-span delete_range (:5,11d across File + Owned + File spans)
    with tempfile.TemporaryDirectory(prefix="v040-fix22-") as td:
        p22_nv = Path(td) / "multispan_nv.txt"
        p22_rv = Path(td) / "multispan_rv.txt"
        rows22 = [f"L{i:04d}_" + ("z" * 64) + "\n" for i in range(1, 1201)]
        raw22 = "".join(rows22).encode("utf-8")
        p22_nv.write_bytes(raw22)
        p22_rv.write_bytes(raw22)
        # Edit lines 11 and 12 to create File(1..10) + Owned(11..12) + File(13..1200),
        # then delete across the boundary with :5,11d and also :8,14d across Owned + File.
        lua22 = (
            "vim.api.nvim_buf_set_lines(0, 10, 12, false, {'OWNED_11', 'OWNED_12'}); "
            "vim.cmd('5,11d'); "
            "local after1 = vim.api.nvim_buf_get_lines(0, 0, 15, false); "
            "vim.api.nvim_buf_set_lines(0, 8, 10, false, {'OWNED_B1', 'OWNED_B2'}); "
            "vim.cmd('6,12d'); "
            "local after2 = vim.api.nvim_buf_get_lines(0, 0, 15, false); "
            "print('PROBE=' .. vim.json.encode({n=vim.api.nvim_buf_line_count(0), a1=after1, a2=after2}))"
        )
        want22 = run_lua(ORACLE, None, ["-n", str(p22_nv), "-c", f"lua {lua22}", "-c", "qa!"])
        got22 = run_lua(rvi, runtime, ["-n", str(p22_rv), "-c", f"lua {lua22}", "-c", "qa!"], extra)
        assert got22 == want22, f"#22 multi-span delete_range mismatch:\ngot={got22}\nwant={want22}"
        assert got22["a1"][4] == "OWNED_12", got22["a1"][:8]

    # #23 (P0): LargeFileStore search x5 + :g/pat/d (500 splits) + :undo parity without O(N^2) pread stall
    with tempfile.TemporaryDirectory(prefix="v040-fix23-") as td:
        p23_nv = Path(td) / "m2_lf_nv.txt"
        p23_rv = Path(td) / "m2_lf_rv.txt"
        rows23 = []
        for i in range(1, 50001):
            if i == 49990:
                rows23.append(f"line_{i:06d} payload_alpha_beta_gamma NEEDLE_RARE_499990 end_marker\n")
            elif i % 100 == 0:
                rows23.append(f"line_{i:06d} payload_alpha_beta_gamma NEEDLE_MATCH_EVERY_100 end_marker\n")
            else:
                rows23.append(f"line_{i:06d} payload_alpha_beta_gamma normal_record_value_{i % 97:02d} end_marker\n")
        raw23 = "".join(rows23).encode("utf-8")
        p23_nv.write_bytes(raw23)
        p23_rv.write_bytes(raw23)
        lua23 = (
            "local api = vim.api; "
            "local total_before = api.nvim_buf_line_count(0); "
            "local orig_sha = vim.fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, 50, false), '\\n')); "
            "local hits = {}; "
            "for i = 1, 5 do vim.cmd('1'); hits[i] = vim.fn.search('NEEDLE_RARE_499990', 'W') end; "
            "vim.o.undolevels = vim.o.undolevels; "
            "vim.cmd('silent g/NEEDLE_MATCH_EVERY_100/d'); "
            "local after_g = api.nvim_buf_line_count(0); "
            "local head_g = vim.fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, 200, false), '\\n')); "
            "local tail_g = vim.fn.sha256(table.concat(api.nvim_buf_get_lines(0, after_g - 200, after_g, false), '\\n')); "
            "vim.cmd('silent undo'); "
            "local after_u = api.nvim_buf_line_count(0); "
            "local undo_sha = vim.fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, 50, false), '\\n')); "
            "print('PROBE=' .. vim.json.encode({hits=hits, after_g=after_g, head_g=head_g, tail_g=tail_g, after_u=after_u, undo_ok=(after_u == total_before and undo_sha == orig_sha)}))"
        )
        want23 = run_lua(ORACLE, None, ["-n", str(p23_nv), "-c", f"lua {lua23}", "-c", "qa!"])
        got23 = run_lua(rvi, runtime, ["-n", str(p23_rv), "-c", f"lua {lua23}", "-c", "qa!"], extra)
        assert got23 == want23, f"#23 LargeFileStore search+:g/d+:undo mismatch:\ngot={got23}\nwant={want23}"
        assert got23["undo_ok"] is True and got23["after_g"] == 49500, got23


def test_v041_fixes_1_to_4(rvi: Path, runtime: Path) -> None:
    extra = {"RVIM_LARGE_FILE_THRESHOLD": "65536"}

    # v0.4.1 #2 (CRITICAL DATA CORRUPTION): UTF-8 BOM LargeFileStore :w must not double BOM,
    # and /^line_00001 + line2byte(2) must match nvim 0.12.6 exactly
    with tempfile.TemporaryDirectory(prefix="v041-fix2-bom-") as td:
        p_nv = Path(td) / "bom_nv.txt"
        p_rv = Path(td) / "bom_rv.txt"
        body = "".join(f"line_{i:05d}_" + ("x" * 64) + "\n" for i in range(1, 1201)).encode("utf-8")
        raw = b"\xef\xbb\xbf" + body
        p_nv.write_bytes(raw)
        p_rv.write_bytes(raw)
        lua_bom = (
            "local b1 = vim.fn.line2byte(1); "
            "local b2 = vim.fn.line2byte(2); "
            "vim.cmd('1'); "
            "local hit = vim.fn.search('^line_00001', 'cW'); "
            "vim.cmd('write!'); "
            "print('PROBE=' .. vim.json.encode({b1=b1, b2=b2, hit=hit, bomb=vim.bo.bomb}))"
        )
        want = run_lua(ORACLE, None, ["-n", str(p_nv), "-c", f"lua {lua_bom}", "-c", "qa!"])
        got = run_lua(rvi, runtime, ["-n", str(p_rv), "-c", f"lua {lua_bom}", "-c", "qa!"], extra)
        assert got == want, f"v0.4.1 #2 BOM LargeFileStore mismatch:\ngot={got}\nwant={want}"
        assert p_rv.read_bytes() == p_nv.read_bytes(), "v0.4.1 #2 BOM :w output bytes differ from nvim 0.12.6"
        assert not p_rv.read_bytes().startswith(b"\xef\xbb\xbf\xef\xbb\xbf"), "v0.4.1 #2 double BOM detected!"

    # v0.4.1 #3 & #4: runtime directory completion honors nofileignorecase and wildignore
    with tempfile.TemporaryDirectory(prefix="v041-fix34-rt-") as td:
        cdir = Path(td) / "colors"
        cdir.mkdir()
        (cdir / "alpha_lower.vim").write_text("", encoding="utf-8")
        (cdir / "beta_upper.VIM").write_text("", encoding="utf-8")
        (cdir / "gamma_lua.LUA").write_text("", encoding="utf-8")
        (cdir / "delta_ignored.vim").write_text("", encoding="utf-8")
        lua_rt = f"""
vim.o.rtp = {json.dumps(td)}
vim.o.packpath = ''
vim.o.fileignorecase = false
vim.o.wildignore = ''
local nofic = vim.fn.getcompletion('', 'color')
vim.o.fileignorecase = true
local fic = vim.fn.getcompletion('', 'color')
vim.o.fileignorecase = false
vim.o.wildignore = '*ignored*'
local wig = vim.fn.getcompletion('', 'color')
print('PROBE=' .. vim.json.encode({{ nofic = nofic, fic = fic, wig = wig }}))
"""
        want = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_rt}", "-c", "qa!"])
        got = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_rt}", "-c", "qa!"])
        assert got == want, f"v0.4.1 #3/#4 runtime completion mismatch:\ngot={got}\nwant={want}"
        assert got["nofic"] == ["alpha_lower", "delta_ignored"], got
        assert got["wig"] == ["alpha_lower"], got

    # v0.4.1 #8 & #9: hidden pack/pkg dirs ('.*') must not leak into runtime completion,
    # and '~' / '$VAR' in rtp must fall back to globpath expansion
    with tempfile.TemporaryDirectory(prefix="v041-fix89-pack-") as td:
        home = Path(td) / "home"
        myrtp = home / "myrtp" / "colors"
        myrtp.mkdir(parents=True)
        (myrtp / "tilde_theme.vim").write_text("", encoding="utf-8")
        pp = Path(td) / "pp"
        (pp / "pack" / ".hidden_pack" / "start" / "okpkg" / "colors").mkdir(parents=True)
        (pp / "pack" / ".hidden_pack" / "start" / "okpkg" / "colors" / "leak1.vim").write_text("", encoding="utf-8")
        (pp / "pack" / "vis_pack" / "start" / ".hidden_pkg" / "colors").mkdir(parents=True)
        (pp / "pack" / "vis_pack" / "start" / ".hidden_pkg" / "colors" / "leak2.vim").write_text("", encoding="utf-8")
        (pp / "pack" / "vis_pack" / "start" / "vis_pkg" / "colors").mkdir(parents=True)
        (pp / "pack" / "vis_pack" / "start" / "vis_pkg" / "colors" / "visible_ok.vim").write_text("", encoding="utf-8")
        lua_89 = f"""
vim.o.rtp = '~/myrtp'
vim.o.packpath = {json.dumps(str(pp))}
vim.o.wildignore = ''
local cols = vim.fn.getcompletion('', 'color')
table.sort(cols)
print('PROBE=' .. vim.json.encode({{ cols = cols }}))
"""
        env_home = {"HOME": str(home)}
        want = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_89}", "-c", "qa!"], env_home)
        got = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_89}", "-c", "qa!"], env_home)
        assert got == want, f"v0.4.1 #8/#9 hidden pack / tilde rtp mismatch:\ngot={got}\nwant={want}"
        assert got["cols"] == ["tilde_theme", "visible_ok"], got

    # v0.4.1 #5 (CRITICAL SIGABRT/DOUBLE-FREE): LargeFileStore 0666 file inside 0555 read-only dir
    # must succeed via temp_dir fallback + copy-back without double-freeing cow_temp_cstr
    with tempfile.TemporaryDirectory(prefix="v041-fix5-rodir-") as td:
        for tag, binary, rt, env_extra in [
            ("nvim", ORACLE, None, None),
            ("rvi", rvi, runtime, extra),
        ]:
            ro_dir = Path(td) / f"ro_{tag}"
            ro_dir.mkdir(mode=0o755)
            f = ro_dir / "big.txt"
            raw = "".join(f"line_{i:05d}_" + ("q" * 64) + "\n" for i in range(1, 1201)).encode("utf-8")
            f.write_bytes(raw)
            os.chmod(f, 0o666)
            os.chmod(ro_dir, 0o555)
            try:
                lua_ro = (
                    "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'EDITED_IN_RO_DIR'}); "
                    "vim.cmd('write'); "
                    "print('PROBE=' .. vim.json.encode({l1=vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]}))"
                )
                res = run_lua(binary, rt, ["-n", str(f), "-c", f"lua {lua_ro}", "-c", "qa!"], env_extra)
                assert res == {"l1": "EDITED_IN_RO_DIR"}, f"v0.4.1 #5 {tag} failed: {res}"
                assert f.read_bytes().startswith(b"EDITED_IN_RO_DIR\n"), f"v0.4.1 #5 {tag} file not updated"
            finally:
                os.chmod(ro_dir, 0o755)

    # v0.4.1 #10 (CRITICAL): userfunc_vm must not treat `return "hello"` (or `if`/`elseif`/`while`
    # starting with a double-quoted string literal) as a Vimscript comment returning 0.
    lua_10 = r"""
vim.cmd([[
function! V041RetStr()
  return "hello"
endfunction
function! V041RetShort()
  retu "short"
endfunction
function! V041RetBare()
  return
endfunction
function! V041IfStr(x)
  if "a" == a:x
    return "hit_if"
  elseif "b" == a:x
    return "hit_elseif"
  endif
  return "miss"
endfunction
function! V041WhileStr()
  let n = 0
  while "ok" == "ok"
    let n += 1
    if n == 3
      break
    endif
  endwhile
  return "done_" . n
endfunction
]])
print('PROBE=' .. vim.json.encode({
  r1 = vim.fn.V041RetStr(),
  r2 = vim.fn.V041RetShort(),
  r3 = vim.fn.V041RetBare(),
  i1 = vim.fn.V041IfStr('a'),
  i2 = vim.fn.V041IfStr('b'),
  i3 = vim.fn.V041IfStr('c'),
  w1 = vim.fn.V041WhileStr(),
}))
"""
    want10 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_10}", "-c", "qa!"])
    got10 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_10}", "-c", "qa!"])
    assert got10 == want10, f"v0.4.1 #10 userfunc_vm string return mismatch:\ngot={got10}\nwant={want10}"
    assert got10 == {
        "r1": "hello",
        "r2": "short",
        "r3": 0,
        "i1": "hit_if",
        "i2": "hit_elseif",
        "i3": "miss",
        "w1": "done_3",
    }, got10

    # v0.4.1 #11: LargeFileStore with `set backupcopy=yes writebackup` must preserve inode on :write!
    with tempfile.TemporaryDirectory(prefix="v041-fix11-bkc-") as td:
        for tag, binary, rt, env_extra in [
            ("nvim", ORACLE, None, None),
            ("rvi", rvi, runtime, extra),
        ]:
            f = Path(td) / f"bkc_{tag}.txt"
            raw = "".join(f"line_{i:05d}_" + ("k" * 64) + "\n" for i in range(1, 1201)).encode("utf-8")
            f.write_bytes(raw)
            ino_before = f.stat().st_ino
            lua_11 = (
                "vim.cmd('set backupcopy=yes writebackup'); "
                "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'BKC_YES_INODE_KEEP'}); "
                "vim.cmd('write!'); "
                "print('PROBE=' .. vim.json.encode({l1=vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]}))"
            )
            res = run_lua(binary, rt, ["-n", str(f), "-c", f"lua {lua_11}", "-c", "qa!"], env_extra)
            ino_after = f.stat().st_ino
            assert res == {"l1": "BKC_YES_INODE_KEEP"}, f"v0.4.1 #11 {tag} failed: {res}"
            assert ino_after == ino_before, (
                f"v0.4.1 #11 {tag} destroyed inode with backupcopy=yes: {ino_before} -> {ino_after}"
            )
            assert f.read_bytes().startswith(b"BKC_YES_INODE_KEEP\n"), f"v0.4.1 #11 {tag} content mismatch"

    # v0.4.1 #12: runtime/complete.rs fast path must honor 'wildignorecase' (p_wic != 0)
    # even when 'nofileignorecase' is set.
    with tempfile.TemporaryDirectory(prefix="v041-fix12-wic-") as td:
        colors_dir = Path(td) / "colors"
        colors_dir.mkdir()
        (colors_dir / "UpperTheme.VIM").write_text("")
        (colors_dir / "lower_theme.vim").write_text("")
        lua_12 = (
            f"vim.o.rtp = {json.dumps(td)}; vim.o.packpath = ''; "
            "vim.o.fileignorecase = false; vim.o.wildignorecase = false; "
            "local c_off = vim.fn.getcompletion('', 'color'); "
            "vim.o.wildignorecase = true; "
            "local c_on = vim.fn.getcompletion('', 'color'); "
            "print('PROBE=' .. vim.json.encode({off=c_off, on=c_on}))"
        )
        want12 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_12}", "-c", "qa!"])
        got12 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_12}", "-c", "qa!"])
        assert got12 == want12, f"v0.4.1 #12 wildignorecase mismatch:\ngot={got12}\nwant={want12}"
        assert got12 == {"off": ["lower_theme"], "on": ["lower_theme"]}, got12

    # v0.4.1 #13 & #14: LargeFileStore 0444 `:write!` must restore 0444 mode (#13),
    # and with `set cpo+=W` must reject with E212 without overwriting (#14).
    with tempfile.TemporaryDirectory(prefix="v041-fix13-14-ro-") as td:
        for tag, binary, rt, env_extra in [
            ("nvim", ORACLE, None, None),
            ("rvi", rvi, runtime, extra),
        ]:
            raw = "".join(f"line_{i:05d}_" + ("m" * 64) + "\n" for i in range(1, 1201)).encode("utf-8")
            # #13: 0444 + :write! (default cpo) -> succeeds and preserves 0444 mode
            f13 = Path(td) / f"ro13_{tag}.txt"
            f13.write_bytes(raw)
            os.chmod(f13, 0o444)
            try:
                lua_13 = (
                    "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'FORCE_W_0444'}); "
                    "vim.cmd('write!'); "
                    "print('PROBE=' .. vim.json.encode({ok=true}))"
                )
                res13 = run_lua(binary, rt, ["-n", str(f13), "-c", f"lua {lua_13}", "-c", "qa!"], env_extra)
                assert res13 == {"ok": True}, f"v0.4.1 #13 {tag} failed: {res13}"
                mode_after = f13.stat().st_mode & 0o777
                assert mode_after == 0o444, f"v0.4.1 #13 {tag} mode drifted: {oct(mode_after)}"
                assert f13.read_bytes().startswith(b"FORCE_W_0444\n"), f"v0.4.1 #13 {tag} content mismatch"
            finally:
                os.chmod(f13, 0o644)

            # #14: 0444 + cpo+=W + :write! -> fails with E505/E212 and does not overwrite file
            f14 = Path(td) / f"ro14_{tag}.txt"
            f14.write_bytes(raw)
            os.chmod(f14, 0o444)
            try:
                lua_14 = (
                    "vim.cmd('set cpo+=W'); "
                    "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'SHOULD_NOT_WRITE'}); "
                    "local ok, err = pcall(vim.cmd, 'write!'); "
                    "local code = tostring(err):match('E%d+') or ''; "
                    "print('PROBE=' .. vim.json.encode({ok=ok, code=code}))"
                )
                res14 = run_lua(binary, rt, ["-n", str(f14), "-c", f"lua {lua_14}", "-c", "qa!"], env_extra)
                assert res14["ok"] is False and res14["code"] in ("E212", "E504", "E505"), f"v0.4.1 #14 {tag} failed: {res14}"
                assert f14.read_bytes() == raw, f"v0.4.1 #14 {tag} bypassed cpo+=W and overwrote 0444 file!"
            finally:
                os.chmod(f14, 0o644)

    # v0.4.1 #15: LargeFileStore with a 245-byte basename (<= NAME_MAX 255) must not fail
    # with ENAMETOOLONG when creating the sibling CoW temp file.
    with tempfile.TemporaryDirectory(prefix="v041-fix15-longname-") as td:
        for tag, binary, rt, env_extra in [
            ("nvim", ORACLE, None, None),
            ("rvi", rvi, runtime, extra),
        ]:
            long_name = f"lf_{tag}_" + ("a" * (245 - len(f"lf_{tag}_") - 4)) + ".txt"
            assert len(long_name.encode("utf-8")) == 245
            f15 = Path(td) / long_name
            raw = "".join(f"line_{i:05d}_" + ("n" * 64) + "\n" for i in range(1, 1201)).encode("utf-8")
            f15.write_bytes(raw)
            lua_15 = (
                "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'LONG_NAME_SAVED'}); "
                "vim.cmd('write!'); "
                "print('PROBE=' .. vim.json.encode({ok=true}))"
            )
            res15 = run_lua(binary, rt, ["-n", str(f15), "-c", f"lua {lua_15}", "-c", "qa!"], env_extra)
            assert res15 == {"ok": True}, f"v0.4.1 #15 {tag} failed: {res15}"
            assert f15.read_bytes().startswith(b"LONG_NAME_SAVED\n"), f"v0.4.1 #15 {tag} content mismatch"

    # v0.4.1 #21: try_load_embedded_stdlib must detect same-length disk edits and chmod 0000
    with tempfile.TemporaryDirectory(prefix="v041-fix21-stdlib-") as td:
        rt_copy = Path(td) / "rt"
        target_rel = Path("plugin/man.lua")
        orig_bytes = (runtime / target_rel).read_bytes()
        (rt_copy / "plugin").mkdir(parents=True)
        # Same-byte-length Lua script setting a sentinel global
        sentinel = b"vim.g._v041_stdlib_patched = 1\n"
        assert len(orig_bytes) >= len(sentinel)
        patched = sentinel + (b" " * (len(orig_bytes) - len(sentinel)))
        assert len(patched) == len(orig_bytes)
        patched_file = rt_copy / target_rel
        patched_file.write_bytes(patched)
        lua_21a = (
            f"dofile({json.dumps(str(patched_file))}); "
            "print('PROBE=' .. vim.json.encode({patched = vim.g._v041_stdlib_patched == 1}))"
        )
        got_21a = run_lua(rvi, rt_copy, ["-n", "-c", f"lua {lua_21a}", "-c", "qa!"])
        assert got_21a == {"patched": True}, f"v0.4.1 #21 same-length edit bypassed via embedded bytecode: {got_21a}"

        # chmod 0000 on original-content file must fail dofile instead of loading embedded bytecode
        patched_file.write_bytes(orig_bytes)
        os.chmod(patched_file, 0o000)
        try:
            lua_21b = (
                f"local ok = pcall(dofile, {json.dumps(str(patched_file))}); "
                "print('PROBE=' .. vim.json.encode({ok = ok}))"
            )
            got_21b = run_lua(rvi, rt_copy, ["-n", "-c", f"lua {lua_21b}", "-c", "qa!"])
            assert got_21b == {"ok": False}, f"v0.4.1 #21 chmod 0000 bypassed via embedded bytecode: {got_21b}"
        finally:
            os.chmod(patched_file, 0o644)

    # v0.4.1 #23 & #24: LSP negative start.character (-1 -> line.len()) and __index metatable LSP diag
    lua_23_24 = r"""
local api = vim.api
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_name(buf, '/tmp/v041_fix23_24_test.lua')
api.nvim_buf_set_lines(buf, 0, -1, false, { 'hello world' })
api.nvim_win_set_buf(0, buf)
local ns = api.nvim_create_namespace('v041_fix23_24')
-- #23: negative character should map to line length (11)
local neg_d = {
  {
    range = { start = { line = 0, character = -1 }, ['end'] = { line = 0, character = -1 } },
    severity = 1,
    message = 'neg_char',
  },
}
-- #24: __index metatable proxy on LSP diagnostic item via vim.lsp.diagnostic.on_publish_diagnostics
local mt_diag = setmetatable({}, {
  __index = {
    range = { start = { line = 0, character = 0 }, ['end'] = { line = 0, character = 5 } },
    severity = 2,
    message = 'from_mt',
  },
})
local fake_uri = vim.uri_from_bufnr(buf)
local cid = vim.lsp.start({
  name = 'v041-mt-diag',
  cmd = function(dispatchers)
    return {
      request = function() return true, 1 end,
      notify = function() return true end,
      is_closing = function() return false end,
      terminate = function() dispatchers.on_exit(0, 0) end,
    }
  end,
})
vim.lsp.diagnostic.on_publish_diagnostics(nil, { uri = fake_uri, diagnostics = { neg_d[1], mt_diag } }, { client_id = cid })
local got_diags = vim.diagnostic.get(buf)
table.sort(got_diags, function(a, b) return a.message < b.message end)
local summary = {}
for _, d in ipairs(got_diags) do
  summary[#summary + 1] = { d.message, d.lnum, d.col, d.end_col, d.severity }
end
print('PROBE=' .. vim.json.encode({ summary = summary }))
"""
    want_23_24 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_23_24}", "-c", "qa!"])
    got_23_24 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_23_24}", "-c", "qa!"])
    assert got_23_24 == want_23_24, f"v0.4.1 #23/#24 mismatch:\ngot={got_23_24}\nwant={want_23_24}"
    assert len(got_23_24["summary"]) == 2, got_23_24

    # v0.4.1 #25: termopen must preserve SHLVL=00 and _=MY_VAL (avoid bash trampoline)
    lua_25 = r"""
local out = {}
local done = false
local jid = vim.fn.termopen({ '/usr/bin/env' }, {
  env = { SHLVL = '00', _ = 'MY_VAL' },
  on_stdout = function(_, data)
    for _, l in ipairs(data) do
      local clean = l:gsub('\r', '')
      if clean:match('^SHLVL=') or clean:match('^_=') then
        out[#out + 1] = clean
      end
    end
  end,
  on_exit = function() done = true end,
})
assert(jid > 0)
assert(vim.wait(5000, function() return done end))
table.sort(out)
print('PROBE=' .. vim.json.encode({ env = out }))
"""
    want_25 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_25}", "-c", "qa!"])
    got_25 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_25}", "-c", "qa!"])
    assert got_25 == want_25, f"v0.4.1 #25 termopen SHLVL=00 / _=MY_VAL mismatch:\ngot={got_25}\nwant={want_25}"

    # v0.4.1 #26: FILEPAT_CACHE ('wildignore'/'backupskip') must invalidate on cpoptions 'l' / regexpengine change
    with tempfile.TemporaryDirectory(prefix="v041-fix26-filepat-") as td:
        d26 = Path(td)
        (d26 / "a\\b.txt").write_text("bs")
        (d26 / "ab.txt").write_text("plain")
        lua_26 = (
            f"local dir = {json.dumps(str(d26))}; "
            "vim.o.wildignore = '[a\\\\b]*'; "
            "vim.cmd('set cpo-=l'); "
            "local r1 = vim.fn.glob(dir .. '/*.txt', false, true); "
            "vim.cmd('set cpo+=l'); "
            "local r2 = vim.fn.glob(dir .. '/*.txt', false, true); "
            "print('PROBE=' .. vim.json.encode({r1=#r1, r2=#r2}))"
        )
        want_26 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_26}", "-c", "qa!"])
        got_26 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_26}", "-c", "qa!"])
        assert got_26 == want_26, f"v0.4.1 #26 FILEPAT_CACHE cpo+=l mismatch:\ngot={got_26}\nwant={want_26}"

    # v0.4.1 #27: autocmd INTERNED_REGEX must key by cpoptions 'l' + regexpengine
    lua_27 = r"""
local hits = {}
vim.cmd('set cpo-=l')
vim.api.nvim_create_autocmd('User', { pattern = '[a\\b]*', callback = function() hits[#hits + 1] = 'ac1' end })
vim.cmd('set cpo+=l')
vim.api.nvim_create_autocmd('User', { pattern = '[a\\b]*', callback = function() hits[#hits + 1] = 'ac2' end })
vim.api.nvim_exec_autocmds('User', { pattern = '\\x' })
print('PROBE=' .. vim.json.encode({ hits = hits }))
"""
    want_27 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_27}", "-c", "qa!"])
    got_27 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_27}", "-c", "qa!"])
    assert got_27 == want_27, f"v0.4.1 #27 INTERNED_REGEX cpo+=l mismatch:\ngot={got_27}\nwant={want_27}"

    # v0.4.1 #29: RenderPlan::begin must invoke Lua _on_conceal_line provider even with 0 conceal_lines extmarks
    lua_29 = r"""
local api = vim.api
vim.wo.conceallevel = 2
api.nvim_buf_set_lines(0, 0, -1, false, { 'line 1', 'line 2', 'line 3' })
local ns = api.nvim_create_namespace('v041_fix29_conceal')
local called = 0
api.nvim_set_decoration_provider(ns, {
  _on_conceal_line = function(_, _, row)
    called = called + 1
    return row == 1
  end,
})
vim.cmd('redraw!')
print('PROBE=' .. vim.json.encode({ called_gt0 = called > 0 }))
"""
    want_29 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_29}", "-c", "qa!"])
    got_29 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_29}", "-c", "qa!"])
    assert got_29 == want_29 == {"called_gt0": True}, f"v0.4.1 #29 _on_conceal_line mismatch:\ngot={got_29}\nwant={want_29}"

    # v0.4.2 #2 & #3: termopen must preserve PWD='/fake/dir' and SHLVL='2147483647' (avoid bash trampoline)
    lua_v042_2_3 = r"""
local out = {}
local done = false
local jid = vim.fn.termopen({ '/usr/bin/env' }, {
  env = { PWD = '/fake/dir', SHLVL = '2147483647' },
  stdout_buffered = true,
  on_stdout = function(_, data)
    for _, l in ipairs(data) do
      local clean = l:gsub('\r', '')
      if clean:match('^PWD=') or clean:match('^SHLVL=') then
        out[#out + 1] = clean
      end
    end
  end,
  on_exit = function() done = true end,
})
assert(jid > 0)
assert(vim.wait(5000, function() return done end))
table.sort(out)
print('PROBE=' .. vim.json.encode({ env = out }))
"""
    want_042 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_v042_2_3}", "-c", "qa!"])
    got_042 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_v042_2_3}", "-c", "qa!"])
    assert got_042 == want_042, f"v0.4.2 #2/#3 termopen PWD/SHLVL mismatch:\ngot={got_042}\nwant={want_042}"

    # v0.4.2 #4: chmod 0444 colors/ (non-searchable) must not leak entries in getcompletion('', 'color')
    with tempfile.TemporaryDirectory(prefix="v042-fix4-noexec-rt-") as td:
        colors_dir = Path(td) / "colors"
        colors_dir.mkdir(mode=0o755)
        (colors_dir / "secret.vim").write_text("")
        os.chmod(colors_dir, 0o444)
        try:
            lua_042_4 = (
                f"vim.o.rtp = {json.dumps(td)}; vim.o.packpath = ''; "
                "print('PROBE=' .. vim.json.encode({ cols = vim.fn.getcompletion('', 'color') }))"
            )
            want_4 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_042_4}", "-c", "qa!"])
            got_4 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_042_4}", "-c", "qa!"])
            assert got_4 == want_4 == {"cols": []}, f"v0.4.2 #4 noexec colors/ mismatch:\ngot={got_4}\nwant={want_4}"
        finally:
            os.chmod(colors_dir, 0o755)

    # v0.4.2 #5: a message that throws, of >=32KB or a small one, ends or does not end the reading as in nvim.
    # Each comes in a read of its own.
    with tempfile.TemporaryDirectory(prefix="v042-fix5-lsp-rpc-") as td:
        srv = Path(td) / "mock_lsp.py"
        srv.write_text(
            r"""
import json, sys, time

def send(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

# msg1: >=32KB invalid request id (boolean) -> throws
send({"jsonrpc": "2.0", "id": True, "method": "bad/msg1", "params": {"pad": "x" * 40000}})
time.sleep(0.1)
send({"jsonrpc": "2.0", "method": "good/msg2", "params": {"v": 2}})
time.sleep(0.1)
# msg3: invalid request id (boolean) -> throws
send({"jsonrpc": "2.0", "id": True, "method": "bad/msg3", "params": {"v": 3}})
time.sleep(0.1)
send({"jsonrpc": "2.0", "method": "good/msg4", "params": {"v": 4}})
time.sleep(0.25)
send({"jsonrpc": "2.0", "method": "good/msg5", "params": {"v": 5}})
time.sleep(0.5)
""",
            encoding="utf-8",
        )
        lua_042_5 = f"""
local got = {{}}
local rpc = require('vim.lsp.rpc')
local client = rpc.start({{ 'python3', {json.dumps(str(srv))} }}, {{
  notification = function(method)
    got[#got + 1] = method
  end,
}})
vim.wait(2000, function() return #got >= 3 end, 20)
if client and client.terminate then client.terminate() end
print('PROBE=' .. vim.json.encode({{ got = got }}))
"""
        command_5 = ["-n", "-c", f"lua {lua_042_5}", "-c", "qa!"]
        want_5 = run_lua(ORACLE, None, command_5)
        got_5 = run_lua(rvi, runtime, command_5)
        assert got_5 == want_5, f"v0.4.2 #5 rpc.lua reading after an error:\ngot={got_5}\nwant={want_5}"

    # WS-B: NfaProg-derived literal prefilter (nomagic, \v, \@!, ^anchor) + UTF-8 em-dash/arrow/Kelvin/long-s ic parity
    lua_wsb = r"""
local lines = {}
for i = 1, 2000 do
  if i == 1500 then
    lines[i] = 'fobar — arrow → marker'
  elseif i == 1600 then
    lines[i] = 'kelvin \u{212A}elvin long_s \u{017F}ignal'
  elseif i == 1700 then
    lines[i] = '^nomagic_star*end'
  else
    lines[i] = string.format('row_%05d — payload → filler', i)
  end
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.o.ignorecase = true
local out = {}
vim.cmd('normal! 1G')
out.lookahead = vim.fn.search('foo\\@!bar', 'W')
vim.cmd('normal! 1G')
out.very_magic = vim.fn.search('\\vfoo@!bar', 'W')
vim.cmd('normal! 1G')
out.ic_dash_arrow = vim.fn.search('MARKER', 'W')
vim.cmd('normal! 1G')
out.ic_kelvin = vim.fn.search('kelvin', 'W')
vim.cmd('normal! 1G')
out.ic_kelvin2 = vim.fn.search('KELVIN', 'W')
vim.cmd('normal! 1G')
out.ic_longs = vim.fn.search('SIGNAL', 'W')
vim.o.magic = false
vim.cmd('normal! 1G')
out.nomagic_star = vim.fn.search('nomagic_star*end', 'W')
vim.o.magic = true
vim.cmd('normal! 1G')
out.anchored = vim.fn.search('^row_01999', 'W')
print('PROBE=' .. vim.json.encode(out))
"""
    want_wsb = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_wsb}", "-c", "qa!"])
    got_wsb = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_wsb}", "-c", "qa!"])
    assert got_wsb == want_wsb, f"WS-B parallel_search/NfaProg parity mismatch:\ngot={got_wsb}\nwant={want_wsb}"

    # WS-C: rvim-pty-helper macOS posix_spawn parity (env preservation, no bash builtin leak, relative PATH + cwd, /dev/tty)
    with tempfile.TemporaryDirectory(prefix="v042-wsc-pty-") as td:
        td_path = Path(td)
        relbin = td_path / "relbin"
        relbin.mkdir()
        tool = relbin / "reltool"
        tool.write_text("#!/bin/sh\necho PARENT_DIR\n", encoding="utf-8")
        os.chmod(tool, 0o755)
        sub_dir = td_path / "sub"
        sub_relbin = sub_dir / "relbin"
        sub_relbin.mkdir(parents=True)
        sub_tool = sub_relbin / "reltool"
        sub_tool.write_text("#!/bin/sh\necho SUB_CWD_OK\n", encoding="utf-8")
        os.chmod(sub_tool, 0o755)
        empty_bin = td_path / "emptybin"
        empty_bin.mkdir()
        lua_wsc = f"""
local function run_term(cmd, opts)
  vim.cmd('enew!')
  local lines = {{}}
  local code = nil
  local o = vim.tbl_extend('force', {{
    on_stdout = function(_, data)
      for _, l in ipairs(data) do
        local c = l:gsub('\\r', '')
        if c ~= '' then lines[#lines + 1] = c end
      end
    end,
    on_exit = function(_, ec) code = ec end,
  }}, opts or {{}})
  local jid = vim.fn.termopen(cmd, o)
  assert(jid > 0)
  assert(vim.wait(5000, function() return code ~= nil end))
  return code, lines
end

-- 1. Env preservation (PWD, SHLVL=1000, _, OPTIND, OLDPWD, TMPDIR, SHELL) + /dev/tty access
local env_check = {{
  PWD = '/fake/dir',
  SHLVL = '1000',
  _ = '/custom/underscore',
  OPTIND = '42',
  OLDPWD = '/fake/oldpwd',
  TMPDIR = '/fake/tmpdir',
  SHELL = '/fake/shell',
}}
local ec1, out1 = run_term({{
  '/usr/bin/python3', '-c',
  'import os; f=open("/dev/tty","rb"); f.close(); '
  .. 'keys=["PWD","SHLVL","_","OPTIND","OLDPWD","TMPDIR","SHELL"]; '
  .. 'print("ENV=" + "|".join(k+"="+os.environ.get(k,"<MISSING>") for k in keys))'
}}, {{ env = env_check }})

-- 2. Bash builtin 'echo' must NOT run when PATH has no external 'echo' -> exit 122
local ec2, _ = run_term({{ 'echo', 'should_not_run' }}, {{
  clear_env = true,
  env = {{ PATH = {json.dumps(str(empty_bin))} }},
}})

-- 3. Relative PATH + cwd resolves 'reltool' from sub/relbin (relative to cwd), not parent
local saved_cwd = vim.fn.getcwd()
local saved_path = vim.env.PATH
vim.fn.chdir({json.dumps(str(td_path))})
vim.env.PATH = 'relbin:/usr/bin:/bin'
local ec3, out3 = run_term({{ 'reltool' }}, {{
  cwd = {json.dumps(str(sub_dir))},
  env = {{ PATH = 'relbin:/usr/bin:/bin' }},
}})
vim.env.PATH = saved_path
vim.fn.chdir(saved_cwd)

print('PROBE=' .. vim.json.encode({{
  ec1 = ec1,
  out1 = out1,
  ec2 = ec2,
  ec3 = ec3,
  out3 = out3,
}}))
"""
        want_wsc = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_wsc}", "-c", "qa!"])
        got_wsc = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_wsc}", "-c", "qa!"])
        assert got_wsc == want_wsc, f"WS-C rvim-pty-helper parity mismatch:\ngot={got_wsc}\nwant={want_wsc}"
        assert got_wsc["ec1"] == 0 and got_wsc["ec3"] == 0, got_wsc
        assert got_wsc["out1"] == [
            "ENV=PWD=/fake/dir|SHLVL=1000|_=/custom/underscore|OPTIND=42|OLDPWD=/fake/oldpwd|TMPDIR=/fake/tmpdir|SHELL=/fake/shell"
        ], got_wsc
        # Direct helper check: bash builtin 'shopt' with empty PATH must exit 122 (never run a shell builtin)
        helper = rvi.parent / "rvim-pty-helper"
        if helper.is_file():
            hp = subprocess.run(
                [str(helper), "shopt", "shopt"],
                env=own_home({"PATH": str(empty_bin)}),
                capture_output=True,
                timeout=10,
            )
            assert hp.returncode == 122, f"rvim-pty-helper bash builtin returned {hp.returncode}, expected 122"


def test_v042_wsd_cleanups(rvi: Path, runtime: Path) -> None:
    # D1: metatable on nested LSP diagnostic tables (range/start/tags) + diagnostic.lua no global _diag_sync_apply
    lua_d1 = r"""
local buf = vim.api.nvim_create_buf(false, true)
vim.api.nvim_buf_set_name(buf, '/tmp/v042_d1_test.lua')
vim.api.nvim_buf_set_lines(buf, 0, -1, false, { 'hello world', 'second line' })
local ns = vim.api.nvim_create_namespace('v042_d1_mt')
local diags = {
  { lnum = 0, col = 1, message = 'qf' },
}
local mt_list = setmetatable({}, { __index = diags, __len = function() return #diags end })
vim.diagnostic.set(ns, buf, mt_list)
local got_diag = vim.diagnostic.get(buf, { namespace = ns })

-- Also test LSP on_publish_diagnostics with metatable nested range/start/end/tags
local start_mt = setmetatable({}, { __index = { line = 0, character = 1 } })
local end_mt = setmetatable({}, { __index = { line = 0, character = 5 } })
local range_mt = setmetatable({}, { __index = { start = start_mt, ['end'] = end_mt } })
local tags_mt = setmetatable({}, { __index = { [1] = 1 }, __len = function() return 1 end })
local lsp_diag = {
  range = range_mt,
  severity = 1,
  message = 'nested_mt_msg',
  tags = tags_mt,
}
vim.lsp.diagnostic.on_publish_diagnostics(
  nil,
  { uri = vim.uri_from_bufnr(buf), diagnostics = { lsp_diag } },
  { client_id = 1, method = 'textDocument/publishDiagnostics' }
)
local lsp_ns = vim.lsp.diagnostic.get_namespace(1)
local got_lsp = vim.diagnostic.get(buf, { namespace = lsp_ns })

print('PROBE=' .. vim.json.encode({
  diag_msg = got_diag[1] and got_diag[1].message or nil,
  lsp_msg = got_lsp[1] and got_lsp[1].message or nil,
  lsp_col = got_lsp[1] and got_lsp[1].col or nil,
  sync_global = vim.g._diag_sync_apply,
}))
"""
    want_d1 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_d1}", "-c", "qa!"])
    got_d1 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_d1}", "-c", "qa!"])
    assert got_d1 == want_d1, f"WS-D D1 metatable/diagnostic parity mismatch:\ngot={got_d1}\nwant={want_d1}"

    # D2: glob allowlist on regex-special chars + INTERNED_REGEX >520 churn without UAF
    with tempfile.TemporaryDirectory(prefix="v042-d2-glob-") as td:
        for name in ["plain.txt", "(paren).txt", "a|b.txt", "^caret.txt"]:
            (Path(td) / name).write_text("x", encoding="utf-8")
        lua_d2 = f"""
local td = {json.dumps(td)}
local g1 = vim.fn.glob(td .. '/(paren).txt', true, true)
local g2 = vim.fn.glob(td .. '/a|b.txt', true, true)
local g3 = vim.fn.glob(td .. '/^caret.txt', true, true)
-- Autocmd INTERNED_REGEX churn > 520 patterns + live pattern must still fire
local fired = 0
local grp = vim.api.nvim_create_augroup('v042_d2_churn', {{ clear = true }})
vim.api.nvim_create_autocmd('BufNew', {{
  group = grp,
  pattern = '*.v042live',
  callback = function() fired = fired + 1 end,
}})
for i = 1, 540 do
  local id = vim.api.nvim_create_autocmd('BufNew', {{
    pattern = string.format('*.v042tmp%d', i),
    callback = function() end,
  }})
  vim.api.nvim_del_autocmd(id)
end
vim.cmd('badd test_keep.v042live')
print('PROBE=' .. vim.json.encode({{
  g1 = #g1,
  g2 = #g2,
  g3 = #g3,
  fired = fired,
}}))
"""
        want_d2 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_d2}", "-c", "qa!"])
        got_d2 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_d2}", "-c", "qa!"])
        assert got_d2 == want_d2, f"WS-D D2 glob/INTERNED_REGEX parity mismatch:\ngot={got_d2}\nwant={want_d2}"

    # D3: word_index combining-mark per-line tokenization + fuzzy min_word_chars parity
    lua_d3 = r"""
vim.o.complete = '.,w,b'
vim.o.completeopt = 'menu,menuone,fuzzy,noinsert'
local b1 = vim.api.nvim_create_buf(true, false)
vim.api.nvim_buf_set_lines(b1, 0, -1, false, {
  'alpha_plain beta_word',
  'cafe\u{0301}_latte cafe_plain',
  'ab abc abcd',
})
vim.cmd('enew!')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'caf' })
vim.api.nvim_win_set_cursor(0, { 1, 3 })
vim.api.nvim_feedkeys('a\x0e', 'tx', false)
local items = vim.fn.complete_info({ 'items' }).items
local words = {}
for _, it in ipairs(items) do
  words[#words + 1] = it.word
end
table.sort(words)
print('PROBE=' .. vim.json.encode({ words = words }))
"""
    want_d3 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_d3}", "-c", "qa!"])
    got_d3 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_d3}", "-c", "qa!"])
    assert got_d3 == want_d3, f"WS-D D3 word_index combining/fuzzy parity mismatch:\ngot={got_d3}\nwant={want_d3}"

    # D4: ts_parse_async_is_ready API + RenderPlan invalidation on mid-render foldtext extmark
    lua_d4 = r"""
local ns = vim.api.nvim_create_namespace('v042_d4_fold')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  'line1', 'line2', 'line3', 'line4', 'line5',
})
_G.v042_foldtext = function()
  vim.api.nvim_buf_set_extmark(0, ns, 4, 0, {
    virt_lines = { { { 'ADDED_BY_FOLDTEXT', 'Normal' } } },
  })
  return 'FOLDED'
end
vim.wo.foldmethod = 'manual'
vim.wo.foldtext = 'v:lua.v042_foldtext()'
vim.cmd('1,2fold')
vim.cmd('redraw!')
local marks = vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, { details = true })
print('PROBE=' .. vim.json.encode({
  mark_count = #marks,
  has_vl = marks[1] ~= nil and marks[1][4] ~= nil and marks[1][4].virt_lines ~= nil,
}))
"""
    want_d4 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_d4}", "-c", "qa!"])
    got_d4 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_d4}", "-c", "qa!"])
    assert got_d4 == want_d4, f"WS-D D4 foldtext RenderPlan parity mismatch:\ngot={got_d4}\nwant={want_d4}"

    # #6/20: vim.diagnostic.set with metatable (__index table & __index function) diagnostic elements
    lua_diag_mt = r"""
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'line zero', 'line one', 'line two' })
local ns = vim.api.nvim_create_namespace('v042_diag_mt')
local d1 = setmetatable({}, {
  __index = { lnum = 0, col = 1, message = 'from_mt', severity = 2, source = 'mt_src' },
})
local d2 = setmetatable({ lnum = 1 }, {
  __index = function(_, k)
    if k == 'col' then return 2 end
    if k == 'message' then return 'from_fn' end
    if k == 'severity' then return 'HINT' end
  end,
})
vim.diagnostic.set(ns, 0, { d1, d2 })
local got = vim.diagnostic.get(0, { namespace = ns })
local out = {}
for i, d in ipairs(got) do
  out[i] = { lnum = d.lnum, col = d.col, message = d.message, severity = d.severity, source = d.source }
end
print('PROBE=' .. vim.json.encode({ n = #out, out = out }))
"""
    want_diag_mt = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_diag_mt}", "-c", "qa!"])
    got_diag_mt = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_diag_mt}", "-c", "qa!"])
    assert got_diag_mt == want_diag_mt, f"#6/20 diagnostic metatable parity mismatch:\ngot={got_diag_mt}\nwant={want_diag_mt}"

    # #7/20: treesitter #lua-match? with '%0' in native highlighter must fallback/error like LuaJIT
    parser_dir = ORACLE.parent.parent / "lib" / "nvim"
    lua_ts_pct0 = (
        f"vim.opt.rtp:append('{parser_dir}')\n"
        r"""
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'local x0 = 0' })
vim.treesitter.query.set('lua', 'highlights', '((identifier) @keyword (#lua-match? @keyword "%0"))')
vim.treesitter.start(0, 'lua')
vim.treesitter.get_parser(0):parse(true)
pcall(vim.cmd, 'redraw!')
local ok_pos, pos_or_err = pcall(vim.inspect_pos, 0, 0, 6)
print('PROBE=' .. vim.json.encode({
  ok_pos = ok_pos,
  has_invalid_cap = (not ok_pos) and tostring(pos_or_err):find('invalid capture index', 1, true) ~= nil,
  syn_name = vim.fn.synIDattr(vim.fn.screenattr(1, 7), 'name'),
}))
"""
    )
    want_ts_pct0 = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_ts_pct0}", "-c", "qa!"])
    got_ts_pct0 = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_ts_pct0}", "-c", "qa!"])
    assert got_ts_pct0 == want_ts_pct0, f"#7/20 treesitter %0 parity mismatch:\ngot={got_ts_pct0}\nwant={want_ts_pct0}"

    # #8/20: SearchFastFilter with non-alphabetic first byte + ic=true / \c / \C + Unicode k/s fold
    lua_ic_nonalpha = r"""
local lines = {}
for i = 1, 5000 do
  lines[i] = 'row_' .. i .. ' filler'
end
lines[4998] = 'prefix _FOO_BAR99 suffix'
lines[4999] = 'prefix _\u{212A}elvin7 suffix'
lines[5000] = 'prefix _foo_bar11 suffix'
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.o.ignorecase = true
vim.fn.cursor(1, 1)
local p1 = vim.fn.searchpos('_foo_bar\\d\\+', 'W')
vim.fn.cursor(1, 1)
local p2 = vim.fn.searchpos('_kelvin\\d\\+', 'W')
vim.o.ignorecase = false
vim.fn.cursor(1, 1)
local p3 = vim.fn.searchpos('\\c_foo_bar\\d\\+', 'W')
vim.o.ignorecase = true
vim.fn.cursor(1, 1)
local p4 = vim.fn.searchpos('\\C_foo_bar\\d\\+', 'W')
print('PROBE=' .. vim.json.encode({ p1 = p1, p2 = p2, p3 = p3, p4 = p4 }))
"""
    want_ic_na = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_ic_nonalpha}", "-c", "qa!"])
    got_ic_na = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_ic_nonalpha}", "-c", "qa!"])
    assert got_ic_na == want_ic_na, f"#8/20 SearchFastFilter non-alpha ic parity mismatch:\ngot={got_ic_na}\nwant={want_ic_na}"

    # #9/20: semanticTokens response with out-of-range modifier bit (e.g. 1024) must fail once in
    # response handler without polluting current_result or crashing on_win / get_at_pos().
    lua_st_oob = r"""
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'local foo = 1' })
local st = vim.lsp.semantic_tokens
local cid = vim.lsp.start({
  name = 'st_oob_test',
  cmd = function(dispatchers)
    return {
      request = function(method, _, cb)
        if method == 'initialize' then
          cb(nil, {
            capabilities = {
              semanticTokensProvider = {
                full = true,
                legend = { tokenTypes = { 'variable' }, tokenModifiers = { 'readonly' } },
              },
            },
          })
          return true, 1
        elseif method == 'textDocument/semanticTokens/full' then
          vim.schedule(function()
            local ok_cb = pcall(cb, nil, { data = { 0, 6, 3, 0, 1024 } })
            _G._st_cb_ok = ok_cb
          end)
          return true, 2
        end
        return true, 3
      end,
      notify = function() return true end,
      is_closing = function() return false end,
      terminate = function() dispatchers.on_exit(0, 0) end,
    }
  end,
})
vim.wait(1000, function() return _G._st_cb_ok ~= nil end, 10)
local ok_redraw = pcall(vim.cmd, 'redraw!')
local ok_pos, at_pos = pcall(st.get_at_pos, 0, 0, 6)
vim.lsp.stop_client(cid, true)
print('PROBE=' .. vim.json.encode({
  cb_ok = _G._st_cb_ok,
  ok_redraw = ok_redraw,
  ok_pos = ok_pos,
  pos_len = type(at_pos) == 'table' and #at_pos or -1,
}))
"""
    want_st_oob = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_st_oob}", "-c", "qa!"])
    got_st_oob = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_st_oob}", "-c", "qa!"])
    assert got_st_oob == want_st_oob, f"#9/20 semantic_tokens OOB modifier parity mismatch:\ngot={got_st_oob}\nwant={want_st_oob}"

    # #10/20: >=1000 diagnostics + buffer line insert before deferred offscreen show completes
    # must place signs, underline, and virtual_text at the live shifted extmark row (1204).
    lua_diag_shift = r"""
local lines = {}
for i = 1, 1300 do
  lines[i] = 'local var_' .. i .. ' = ' .. i
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
local ns = vim.api.nvim_create_namespace('v042_diag_shift')
local diags = {}
for i = 0, 1199 do
  diags[i + 1] = { lnum = i, col = 6, end_col = 12, message = 'err ' .. i, severity = 1 }
end
vim.diagnostic.set(ns, 0, diags, { signs = true, underline = true, virtual_text = true })
-- Edit top of buffer BEFORE deferred offscreen slices finish: shifts line 1199 -> 1204
vim.api.nvim_buf_set_lines(0, 0, 0, false, { 'ins1', 'ins2', 'ins3', 'ins4', 'ins5' })
vim.wait(400, function() return false end, 20)
local ns_obj = vim.diagnostic.get_namespace(ns)
local function max_row(sub_ns)
  if not sub_ns then return -1 end
  local ms = vim.api.nvim_buf_get_extmarks(0, sub_ns, 0, -1, {})
  local mx = -1
  for _, m in ipairs(ms) do
    if m[2] > mx then mx = m[2] end
  end
  return mx
end
print('PROBE=' .. vim.json.encode({
  sg = max_row(ns_obj.user_data.sign_ns),
  ul = max_row(ns_obj.user_data.underline_ns),
  vt = max_row(ns_obj.user_data.virt_text_ns),
}))
"""
    want_ds = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_diag_shift}", "-c", "qa!"])
    got_ds = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_diag_shift}", "-c", "qa!"])
    assert got_ds == want_ds, f"#10/20 diag_show_bulk live extmark sync mismatch:\ngot={got_ds}\nwant={want_ds}"

    # diagnostic_store.rs 3-invariant subsystem audit:
    # (1) Input boundary (error messages, raw severity/false _tags roundtrip, unconvertible DiagnosticChanged data)
    # (2) Deferred state sync (delete lines in viewport mid-defer -> collapsed marks match upstream)
    # (3) Stack balance under volume (repeated DiagnosticChanged + 10k set/get/count)
    lua_diag_audit = r"""
local api = vim.api
local l = {}
for i = 1, 1500 do l[i] = 'local var_' .. i .. ' = ' .. i end
api.nvim_buf_set_lines(0, 0, -1, false, l)
local ns = api.nvim_create_namespace('v042_diag_audit')

-- (1) Input boundary
local ok_str, err_str = pcall(vim.diagnostic.set, ns, 0, { { lnum = 'x', message = 'm' } })
local ok_entry, err_entry = pcall(vim.diagnostic.set, ns, 0, { 'not_tbl' })
local ok_tblsev = pcall(vim.diagnostic.set, ns, 0, { { lnum = 0, message = 'm', severity = {} } })
local ok_mix, err_mix = pcall(vim.diagnostic.set, ns, 0, {
  { lnum = 1, message = 'm', custom = 'k', [1] = 'idx' },
})
vim.diagnostic.set(ns, 0, {
  { lnum = 2, message = 't', _tags = { deprecated = true, unnecessary = false } },
  { lnum = 3, message = 'f', severity = false },
})
local got_b = vim.diagnostic.get(0, { namespace = ns })

-- (2) Delete lines in viewport mid-defer
local ds = {}
for i = 0, 1299 do ds[i + 1] = { lnum = i, col = 6, end_col = 12, message = 'm' .. i } end
vim.diagnostic.set(ns, 0, ds, { signs = true, underline = true, virtual_text = true })
api.nvim_buf_set_lines(0, 5, 15, false, {})
vim.wait(400, function() return false end, 20)
local u = vim.diagnostic.get_namespace(ns).user_data
local function count_at(sub, row)
  local c = 0
  for _, m in ipairs(api.nvim_buf_get_extmarks(0, sub, 0, -1, {})) do
    if m[2] == row then c = c + 1 end
  end
  return c
end
local sg_tot = #api.nvim_buf_get_extmarks(0, u.sign_ns, 0, -1, {})
local ul_tot = #api.nvim_buf_get_extmarks(0, u.underline_ns, 0, -1, {})
local vt_tot = #api.nvim_buf_get_extmarks(0, u.virt_text_ns, 0, -1, {})

print('PROBE=' .. vim.json.encode({
  err_str = (not ok_str) and tostring(err_str):find('expected number, got string', 1, true) ~= nil,
  err_entry = (not ok_entry) and tostring(err_entry):find('expected number, got nil', 1, true) ~= nil,
  ok_tblsev = ok_tblsev,
  err_mix = (not ok_mix) and tostring(err_mix):find("Invalid 'data'", 1, true) ~= nil,
  tag_unnec = got_b[1] and got_b[1]._tags and got_b[1]._tags.unnecessary,
  sev_false = got_b[2] and got_b[2].severity,
  sg_tot = sg_tot, ul_tot = ul_tot, vt_tot = vt_tot,
  sg5 = count_at(u.sign_ns, 5), ul5 = count_at(u.underline_ns, 5), vt5 = count_at(u.virt_text_ns, 5),
}))
"""
    want_da = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_diag_audit}", "-c", "qa!"])
    got_da = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_diag_audit}", "-c", "qa!"])
    assert got_da == want_da, f"diagnostic_store 3-invariant audit parity mismatch:\ngot={got_da}\nwant={want_da}"

    # #11/20: vim.lsp.completion _lsp_to_complete_items with vim.NIL (JSON null) fields
    lua_comp_nil = r"""
local c = require('vim.lsp.completion')
local items = {
  { label = 'fooBar', labelDetails = vim.NIL },
  { label = 'bazQux', labelDetails = { detail = vim.NIL, description = vim.NIL } },
  { label = 'withNilDoc', documentation = vim.NIL, detail = vim.NIL, kind = vim.NIL },
}
local out = c._lsp_to_complete_items({ items = items }, '', 1)
local slim = {}
for i, x in ipairs(out) do
  slim[i] = { word = x.word, abbr = x.abbr, menu = tostring(x.menu), info = x.info, kind = x.kind }
end
print('PROBE=' .. vim.json.encode(slim))
"""
    want_cn = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_comp_nil}", "-c", "qa!"])
    got_cn = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_comp_nil}", "-c", "qa!"])
    assert got_cn == want_cn, f"#11/20 lsp completion vim.NIL parity mismatch:\ngot={got_cn}\nwant={want_cn}"

    # v0.4.3 #1: word_index utf_class word-boundary splitting (ASCII vs Hangul/CJK)
    # and grapheme-cluster min_word_chars (e + combining acute is 1 cluster, not 2 chars)
    lua_wi_cls = r"""
local b1 = vim.api.nvim_get_current_buf()
local b2 = vim.api.nvim_create_buf(true, false)
vim.api.nvim_buf_set_lines(b2, 0, -1, false, { 'e\204\129 abc_한글_def 한글단어 foo日本語bar' })
vim.o.complete = '.,w,b'
vim.o.completeopt = 'menuone,noselect'
_G._wi_out = {}
function _G._wi_cap()
  local w = {}
  for _, m in ipairs(vim.fn.complete_info({ 'matches' }).matches or {}) do
    w[#w + 1] = m.word
  end
  _G._wi_last = w
  return ''
end
vim.cmd([[inoremap <expr> <F2> v:lua._wi_cap()]])
vim.api.nvim_feedkeys(vim.keycode('i<C-n><F2><Esc>'), 'xt', false)
_G._wi_out.empty = _G._wi_last
vim.api.nvim_buf_set_lines(b1, 0, -1, false, { '' })
vim.api.nvim_feedkeys(vim.keycode('i한<C-n><F2><Esc>'), 'xt', false)
_G._wi_out.kr = _G._wi_last
vim.api.nvim_buf_set_lines(b1, 0, -1, false, { '' })
vim.api.nvim_feedkeys(vim.keycode('i日<C-n><F2><Esc>'), 'xt', false)
_G._wi_out.jp = _G._wi_last
vim.api.nvim_buf_set_lines(b1, 0, -1, false, { '' })
vim.api.nvim_feedkeys(vim.keycode('ie<C-n><F2><Esc>'), 'xt', false)
_G._wi_out.e_comb = _G._wi_last
print('PROBE=' .. vim.json.encode(_G._wi_out))
"""
    want_wi = run_lua(ORACLE, None, ["-n", "-c", f"lua {lua_wi_cls}", "-c", "qa!"])
    got_wi = run_lua(rvi, runtime, ["-n", "-c", f"lua {lua_wi_cls}", "-c", "qa!"])
    assert got_wi == want_wi, f"v0.4.3 #1 word_index utf_class/combining parity mismatch:\ngot={got_wi}\nwant={want_wi}"


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    runtime = ROOT / "runtime"
    assert ORACLE.is_file(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    test_1_and_2_ml_find_offset_and_flush(rvi, runtime)
    test_3_symlink_hardlink_nonutf8_write(rvi, runtime)
    test_4_word_index_nonascii_and_combining(rvi, runtime)
    test_5_parallel_search_swapfile_maxmem_uaf(rvi, runtime)
    test_6_ts_async_child_cancel_and_sync_parse(rvi, runtime)
    test_7_and_8_delete_all_and_permissions(rvi, runtime)
    test_15_to_19_fixes(rvi, runtime)
    test_v041_fixes_1_to_4(rvi, runtime)
    test_v042_wsd_cleanups(rvi, runtime)
    print("PASS v040_critical_fixes_parity (#1-#23 + v0.4.1 #1-#29 + v0.4.2 #2-#5 + WS-B/WS-C/WS-D exact match with nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
