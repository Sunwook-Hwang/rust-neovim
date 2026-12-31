#!/usr/bin/env python3
"""Parity and durability tests for v0.5.1 off-main-thread disk flushes.

Checks:
1. Undo files and typing/idle swap files match Neovim 0.12.6 byte-for-byte after the editor ends
   (masking only timestamps and PIDs).
2. 200 rapid `:w` calls leave the final undo file matching the final buffer text and full history.
3. `kill -9` right after `:w` leaves both the target file and undo file intact and openable.
4. Edge cases: `'nofsync'`, `'noundofile'`, `:!` and `:bwipeout` during flushes, and ShaDa at exit.

usage: async_flush_parity.py <rvim>
"""

from __future__ import annotations

import json
import select
import struct
import subprocess
import sys
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path, runtime_for, same_directory

UNDO_MAGIC = b"Vim\x9fUnDo\xe5"
UNDO_VERSION = 3
HEADER_MAGIC = 0x5FD0
ENTRY_MAGIC = 0xF518
ENTRY_END_MAGIC = 0x3581
END_MAGIC = 0xE7AA
# ExtmarkSplice and ExtmarkMove of nvim: six `int` and three byte counts each.
EXTMARK_BYTES = 6 * 4 + 3 * 8

SWAP_PID_OFFSET = 24
SWAP_PID_LEN = 4


def normalize_undo_bytes(raw: bytes) -> bytes:
    """Parse an undo file strictly and zero only its 8-byte timestamps (`time_cur`, `uh_time`)."""
    buf = bytearray(raw)
    pos = 0

    def take(n: int) -> bytes:
        nonlocal pos
        if pos + n > len(buf):
            raise AssertionError(f"undo file truncated at {pos}, need {n} (len={len(buf)})")
        chunk = bytes(buf[pos : pos + n])
        pos += n
        return chunk

    def u8() -> int:
        return take(1)[0]

    def u16() -> int:
        return struct.unpack(">H", take(2))[0]

    def u32() -> int:
        return struct.unpack(">I", take(4))[0]

    def skip_tlv() -> None:
        while True:
            length = u8()
            if length == 0:
                break
            _kind = u8()
            take(length)

    magic = take(len(UNDO_MAGIC))
    assert magic == UNDO_MAGIC, f"bad undo magic: {magic!r}"
    version = u16()
    assert version == UNDO_VERSION, f"unexpected undo version: {version}"
    take(32)  # sha256 hash
    _line_count = u32()
    saved_line_len = u32()
    take(saved_line_len)
    take(4 * 2)  # u_line_lnum, u_line_colnr
    take(4 * 6)  # oldhead, newhead, curhead, numhead, seq_last, seq_cur
    # Zero 8-byte `time_cur`.
    assert pos + 8 <= len(buf)
    buf[pos : pos + 8] = b"\x00" * 8
    pos += 8
    skip_tlv()

    marker = u16()
    while marker == HEADER_MAGIC:
        take(4 * 5)  # next, prev, alt, alt_prev, seq
        take(12)  # cursor pos
        take(4)  # cursor_column
        take(2)  # flags
        take(26 * 12)  # marks a..z
        take(32)  # visual area
        # Zero 8-byte `uh_time`.
        assert pos + 8 <= len(buf)
        buf[pos : pos + 8] = b"\x00" * 8
        pos += 8
        skip_tlv()

        entry_marker = u16()
        while entry_marker == ENTRY_MAGIC:
            _top, _bot, _lcount, size = struct.unpack(">IIII", take(16))
            for _ in range(size):
                line_len = u32()
                take(line_len)
            entry_marker = u16()
        assert entry_marker == ENTRY_END_MAGIC, f"bad entry end marker: {entry_marker:#x}"

        ext_marker = u16()
        while ext_marker == ENTRY_MAGIC:
            assert u32() in (0, 1), "neither a splice nor a move of extmarks"
            take(EXTMARK_BYTES)
            ext_marker = u16()
        assert ext_marker == ENTRY_END_MAGIC, f"unexpected extmark marker: {ext_marker:#x}"
        marker = u16()

    assert marker == END_MAGIC, f"bad undo end marker: {marker:#x}"
    assert pos == len(buf), f"trailing bytes in undo file: {len(buf) - pos}"
    return bytes(buf)


def normalize_swap_bytes(raw: bytes) -> bytes:
    """Zero only the 4-byte PID field in block 0 (`ZeroBlock::pid` at offset 24..28)."""
    assert len(raw) >= 4096, f"swap file too short: {len(raw)}"
    assert raw[:2] == b"b0", f"bad swap magic: {raw[:2]!r}"
    buf = bytearray(raw)
    buf[SWAP_PID_OFFSET : SWAP_PID_OFFSET + SWAP_PID_LEN] = b"\x00" * SWAP_PID_LEN
    return bytes(buf)


def run_editor(
    binary: str,
    cwd: Path,
    home: Path,
    lua_script: str,
    *,
    shada_arg: str = "NONE",
    timeout: float = 30.0,
    extra_env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    script = cwd / "script.lua"
    cwd.mkdir(parents=True, exist_ok=True)
    home.mkdir(parents=True, exist_ok=True)
    script.write_text(lua_script, encoding="utf-8")
    env = editor_env(binary, home=home, VIMRUNTIME=str(runtime_for(binary)))
    if extra_env:
        env.update(extra_env)
    return subprocess.run(
        [binary, "--clean", "--headless", "-i", shada_arg, "-S", str(script)],
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )


def test_undo_and_swap_byte_parity(rvim: str, oracle: str | None) -> None:
    """Undo file and idle-synced swap file match nvim 0.12.6 byte-for-byte (minus time & PID)."""
    with same_directory() as work:
        undo_target = work / "undo_target.txt"
        swap_target = work / "swap_target.txt"
        initial_undo = "alpha\nbeta\ngamma\ndelta\n"
        # Fits cleanly in one 4096-byte data block (blocks 0, 1, 2) so block numbering is
        # independent of hash-table iteration order in nvim's mf_sync.
        initial_swap = "".join(f"swap line {i:02d} payload\n" for i in range(20))
        swap_target.write_text(initial_swap, encoding="utf-8")

        def run_undo(binary: str, tag: str) -> bytes:
            undo_target.write_text(initial_undo, encoding="utf-8")
            udir = work / "udir"
            udir.mkdir(parents=True, exist_ok=True)
            for p in udir.iterdir():
                p.unlink()
            home = work / "home-undo"
            home.mkdir(parents=True, exist_ok=True)
            lua = f"""
vim.o.undofile = true
vim.o.undodir = {json.dumps(str(udir))}
vim.o.fsync = true
vim.o.swapfile = false
vim.cmd('silent edit ' .. {json.dumps(str(undo_target))})
vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'ALPHA-1'}})
vim.cmd('let &undolevels = &undolevels')
vim.api.nvim_buf_set_lines(0, 1, 2, false, {{'BETA-2', 'INSERTED-2'}})
vim.cmd('silent write')
vim.cmd('silent undo')
vim.api.nvim_buf_set_lines(0, 2, 3, false, {{'BRANCH-3'}})
vim.cmd('silent write')
assert(vim.v.errmsg == '', 'unexpected errmsg: ' .. vim.v.errmsg)
vim.cmd('qa!')
"""
            res = run_editor(binary, work, home, lua)
            assert res.returncode == 0, f"{tag} undo run failed ({res.returncode}): {res.stderr}"
            files = sorted(udir.iterdir())
            assert len(files) == 1, f"{tag} expected 1 undo file, got {files}"
            return files[0].read_bytes()

        def run_swap(binary: str, tag: str) -> bytes:
            sdir = work / "sdir"
            sdir.mkdir(parents=True, exist_ok=True)
            for p in sdir.iterdir():
                p.unlink()
            marker = work / f"swap-ready-{tag}"
            marker.unlink(missing_ok=True)
            home = work / "home-swap"
            if home.exists():
                for child in sorted(home.rglob("*"), reverse=True):
                    if child.is_dir():
                        child.rmdir()
                    else:
                        child.unlink()
            home.mkdir(parents=True, exist_ok=True)
            script = work / f"swap_{tag}.lua"
            script.write_text(
                f"""
vim.o.swapfile = true
vim.o.directory = {json.dumps(str(sdir) + '//')}
vim.o.fsync = true
vim.o.updatecount = 10
vim.o.updatetime = 50
vim.cmd('silent edit ' .. {json.dumps(str(swap_target))})
local before = vim.api.nvim__stats().fsync
vim.api.nvim_feedkeys(vim.keycode('gg0ityped-sync-test-12345<Esc>'), 'xt', false)
vim.api.nvim_buf_set_lines(0, 10, 11, false, {{'MODIFIED MID LINE'}})
local function wait_flushed()
  local swap = vim.fn.swapname(vim.api.nvim_get_current_buf())
  local blob = swap ~= '' and vim.uv.fs_stat(swap) and vim.fn.readblob(swap) or ''
  if vim.api.nvim__stats().fsync <= before or not blob:find('MODIFIED MID LINE', 1, true) then
    vim.defer_fn(wait_flushed, 50)
    return
  end
  vim.defer_fn(function()
    local f = assert(io.open({json.dumps(str(marker))}, 'wb'))
    f:write('ready')
    f:close()
  end, 100)
end
vim.defer_fn(wait_flushed, 100)
""",
                encoding="utf-8",
            )
            env = editor_env(binary, home=home, VIMRUNTIME=str(runtime_for(binary)))
            proc = subprocess.Popen(
                [binary, "--clean", "--headless", "-i", "NONE", "-S", str(script)],
                cwd=work,
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            try:
                deadline = time.monotonic() + 15.0
                while not marker.exists():
                    if proc.poll() is not None:
                        out, err = proc.communicate()
                        raise AssertionError(f"{tag} swap proc exited early: {out!r} {err!r}")
                    if time.monotonic() > deadline:
                        raise TimeoutError(f"{tag} swap proc timed out waiting for idle sync")
                    time.sleep(0.02)
                # End editor with SIGKILL so the idle-synced swap file remains on disk after exit.
                proc.kill()
                proc.wait(timeout=5)
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait(timeout=5)
            files = sorted(sdir.iterdir())
            assert len(files) == 1, f"{tag} expected 1 swap file, got {files}"
            return files[0].read_bytes()

        rvi_undo = normalize_undo_bytes(run_undo(rvim, "rvi"))
        rvi_swap = normalize_swap_bytes(run_swap(rvim, "rvi"))

        if oracle:
            nvim_undo = normalize_undo_bytes(run_undo(oracle, "nvim"))
            assert rvi_undo == nvim_undo, (
                f"undo file differs from nvim 0.12.6 (len rvi={len(rvi_undo)} nvim={len(nvim_undo)})"
            )
            nvim_swap = normalize_swap_bytes(run_swap(oracle, "nvim"))
            assert rvi_swap == nvim_swap, (
                f"swap file differs from nvim 0.12.6 (len rvi={len(rvi_swap)} nvim={len(nvim_swap)})"
            )


def test_200_quick_writes_leave_final_undo(rvim: str) -> None:
    """200 rapid `:w` calls leave a single final undo file matching the final text and history."""
    with same_directory() as work:
        target = work / "burst.txt"
        target.write_text("seed\n", encoding="utf-8")
        udir = work / "udir"
        udir.mkdir(parents=True, exist_ok=True)
        home = work / "home"
        home.mkdir(parents=True, exist_ok=True)

        lua_write = f"""
vim.o.undofile = true
vim.o.undodir = {json.dumps(str(udir))}
vim.o.fsync = true
vim.o.swapfile = false
vim.cmd('silent edit ' .. {json.dumps(str(target))})
for i = 1, 200 do
  vim.cmd('let &undolevels = &undolevels')
  vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'revision ' .. i}})
  vim.cmd('silent write')
end
assert(vim.v.errmsg == '', 'write errmsg: ' .. vim.v.errmsg)
vim.cmd('qa!')
"""
        res = run_editor(rvim, work, home, lua_write, timeout=60.0)
        assert res.returncode == 0, f"200-write run failed ({res.returncode}): {res.stderr}"
        assert target.read_text(encoding="utf-8") == "revision 200\n"
        undo_files = sorted(udir.iterdir())
        assert len(undo_files) == 1, f"expected 1 undo file after 200 writes, got {undo_files}"
        # Validate binary framing of the final undo file.
        normalize_undo_bytes(undo_files[0].read_bytes())

        # Reopen in a fresh rvim and verify the undo file loads cleanly and steps back from 200.
        out = work / "verify.json"
        lua_verify = f"""
vim.o.undofile = true
vim.o.undodir = {json.dumps(str(udir))}
vim.o.swapfile = false
vim.cmd('silent edit ' .. {json.dumps(str(target))})
local err = vim.v.errmsg
local tree = vim.fn.undotree()
local cur = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.cmd('silent undo')
local prev1 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.cmd('silent undo')
local prev2 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.fn.writefile({{vim.json.encode({{
  errmsg = err,
  seq_last = tree.seq_last,
  cur = cur,
  prev1 = prev1,
  prev2 = prev2,
}})}}, {json.dumps(str(out))})
vim.cmd('qa!')
"""
        res = run_editor(rvim, work, home, lua_verify)
        assert res.returncode == 0, f"verify run failed ({res.returncode}): {res.stderr}"
        got = json.loads(out.read_text(encoding="utf-8"))
        assert got["errmsg"] == "", f"undo load error: {got}"
        assert got["seq_last"] >= 200, f"missing undo steps: {got}"
        assert got["cur"] == "revision 200", got
        assert got["prev1"] == "revision 199", got
        assert got["prev2"] == "revision 198", got


def test_sigkill_right_after_write(rvim: str) -> None:
    """SIGKILL immediately after `:w` leaves both target file and undo file openable cleanly."""
    with same_directory() as work:
        target = work / "kill9.txt"
        target.write_text("before kill\n", encoding="utf-8")
        udir = work / "udir"
        udir.mkdir(parents=True, exist_ok=True)
        home = work / "home"
        home.mkdir(parents=True, exist_ok=True)
        script = work / "kill9.lua"
        script.write_text(
            f"""
vim.o.undofile = true
vim.o.undodir = {json.dumps(str(udir))}
vim.o.fsync = true
vim.o.swapfile = false
vim.cmd('silent edit ' .. {json.dumps(str(target))})
vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'step one'}})
vim.cmd('let &undolevels = &undolevels')
vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'step two final'}})
vim.cmd('silent write')
io.stdout:write('WROTE\\n')
io.stdout:flush()
vim.cmd('sleep 30')
""",
            encoding="utf-8",
        )
        env = editor_env(rvim, home=home, VIMRUNTIME=str(runtime_for(rvim)))
        proc = subprocess.Popen(
            [rvim, "--clean", "--headless", "-i", "NONE", "-S", str(script)],
            cwd=work,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            assert proc.stdout is not None
            deadline = time.monotonic() + 15.0
            saw_wrote = False
            while time.monotonic() < deadline:
                remaining = max(0.0, deadline - time.monotonic())
                ready, _, _ = select.select([proc.stdout], [], [], remaining)
                if not ready:
                    break
                line = proc.stdout.readline()
                if not line:
                    break
                if line.strip() == b"WROTE":
                    saw_wrote = True
                    break
            assert saw_wrote, f"did not receive WROTE marker before timeout (rc={proc.poll()})"
            proc.kill()
            proc.wait(timeout=5)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)

        assert target.read_text(encoding="utf-8") == "step two final\n"
        undo_files = sorted(udir.iterdir())
        assert len(undo_files) == 1, f"expected 1 undo file after kill -9, got {undo_files}"
        normalize_undo_bytes(undo_files[0].read_bytes())

        out = work / "reopen.json"
        lua_reopen = f"""
vim.o.undofile = true
vim.o.undodir = {json.dumps(str(udir))}
vim.o.swapfile = false
vim.cmd('silent edit ' .. {json.dumps(str(target))})
local err = vim.v.errmsg
local cur = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.cmd('silent undo')
local prev = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.fn.writefile({{vim.json.encode({{errmsg = err, cur = cur, prev = prev}})}}, {json.dumps(str(out))})
vim.cmd('qa!')
"""
        res = run_editor(rvim, work, home, lua_reopen)
        assert res.returncode == 0, f"reopen after kill -9 failed: {res.stderr}"
        got = json.loads(out.read_text(encoding="utf-8"))
        assert got == {"errmsg": "", "cur": "step two final", "prev": "step one"}, got


def test_edge_cases_and_shada(rvim: str) -> None:
    """`'nofsync'`, `'noundofile'`, `:!` + `:bwipeout` during flushes, and ShaDa at exit."""
    with same_directory() as work:
        udir = work / "udir"
        udir.mkdir(parents=True, exist_ok=True)
        sdir = work / "sdir"
        sdir.mkdir(parents=True, exist_ok=True)
        home = work / "home"
        home.mkdir(parents=True, exist_ok=True)
        f1 = work / "edge1.txt"
        f1.write_text("initial\n", encoding="utf-8")
        shada_file = work / "main.shada"

        # 1. 'nofsync' + 'noundofile': writes cleanly, creates no undo file.
        lua_off = f"""
vim.o.fsync = false
vim.o.undofile = false
vim.o.undodir = {json.dumps(str(udir))}
vim.cmd('silent edit ' .. {json.dumps(str(f1))})
vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'nofsync line'}})
vim.cmd('silent write')
assert(vim.v.errmsg == '', 'nofsync errmsg: ' .. vim.v.errmsg)
vim.cmd('qa!')
"""
        res = run_editor(rvim, work, home, lua_off)
        assert res.returncode == 0, res.stderr
        assert list(udir.iterdir()) == [], "noundofile must not create an undo file"
        assert f1.read_text(encoding="utf-8") == "nofsync line\n"

        # 2. :! and :bwipeout while undo & swap flushes are in flight, plus ShaDa write at exit.
        lua_bwipe = f"""
vim.o.fsync = true
vim.o.undofile = true
vim.o.undodir = {json.dumps(str(udir))}
vim.o.swapfile = true
vim.o.directory = {json.dumps(str(sdir) + '//')}
vim.o.updatecount = 1
vim.cmd('silent edit ' .. {json.dumps(str(f1))})
vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'before wipe'}})
vim.cmd('silent write')
vim.cmd('silent !true')
vim.cmd('silent bwipeout!')
-- Reopen immediately: no swapfile conflict (E325) after :bwipeout during flush.
vim.cmd('silent edit ' .. {json.dumps(str(f1))})
vim.fn.setreg('a', 'shada_persisted_value')
assert(vim.v.errmsg == '', 'bwipe/shell errmsg: ' .. vim.v.errmsg)
vim.cmd('qa!')
"""
        res = run_editor(rvim, work, home, lua_bwipe, shada_arg=str(shada_file))
        assert res.returncode == 0, res.stderr
        assert shada_file.is_file(), "ShaDa file was not written on exit"

        # Reopen with ShaDa and verify register persisted across barrier-synced exit.
        out = work / "shada.json"
        lua_shada_read = f"""
vim.fn.writefile({{vim.json.encode({{reg_a = vim.fn.getreg('a'), errmsg = vim.v.errmsg}})}}, {json.dumps(str(out))})
vim.cmd('qa!')
"""
        res = run_editor(rvim, work, home, lua_shada_read, shada_arg=str(shada_file))
        assert res.returncode == 0, res.stderr
        got = json.loads(out.read_text(encoding="utf-8"))
        assert got == {"reg_a": "shada_persisted_value", "errmsg": ""}, got


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: async_flush_parity.py <rvim>", file=sys.stderr)
        return 2
    rvim = str(Path(sys.argv[1]).resolve())
    oracle = oracle_path()
    test_undo_and_swap_byte_parity(rvim, oracle)
    test_200_quick_writes_leave_final_undo(rvim)
    test_sigkill_right_after_write(rvim)
    test_edge_cases_and_shada(rvim)
    print("async_flush_parity: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
