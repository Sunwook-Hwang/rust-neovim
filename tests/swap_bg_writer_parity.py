#!/usr/bin/env python3
"""Parity and recovery tests for RS-180 (:w swap preserve): durability, SIGKILL recovery, :preserve."""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

from _editor_env import editor_env, oracle_path


def run_lua(bin_path: str, lua_expr: str, extra_args: list[str] | None = None) -> str:
    cmd = [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE"]
    if extra_args:
        cmd.extend(extra_args)
    cmd.extend(["-c", f"lua {lua_expr}", "+qa!"])
    res = subprocess.run(cmd, env=editor_env(bin_path), capture_output=True, text=True, timeout=30)
    if res.returncode != 0:
        raise RuntimeError(
            f"{bin_path} exited {res.returncode}\nstdout: {res.stdout}\nstderr: {res.stderr}"
        )
    return res.stdout + res.stderr


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(65536):
            h.update(chunk)
    return h.hexdigest()


def test_write_60k_durability_parity(rvi_bin: str, nvim_bin: str | None, tmp: str):
    """(2)(a) Verify :w target file is durable on disk at BufWritePost (completion)
    and matches official nvim under both set fsync and set nofsync."""
    src = os.path.join(tmp, "big60k_src.lua")
    with open(src, "wb") as f:
        for i in range(60000):
            f.write(f"local function f_{i}(x) return x + {i} end\n".encode())

    def do_edit_write(bin_path: str, dst: str, fsync_opt: bool) -> str:
        shutil.copyfile(src, dst)
        sdir = os.path.join(tmp, f"swp_{os.path.basename(dst)}")
        os.makedirs(sdir, exist_ok=True)
        lua = (
            f"vim.o.directory = {json.dumps(sdir + '//')} "
            "vim.o.swapfile = true "
            f"vim.o.fsync = {'true' if fsync_opt else 'false'} "
            "local post_ok = false "
            "vim.api.nvim_create_autocmd('BufWritePost', { callback = function(ev) "
            "  local f = assert(io.open(ev.match, 'rb')) "
            "  local data = f:read('*a') f:close() "
            "  assert(data:find('^%-%- edited top\\n'), 'top missing at BufWritePost') "
            "  assert(data:find('%-%- edited bot\\n$'), 'bot missing at BufWritePost') "
            "  post_ok = true "
            "end }) "
            f"vim.cmd('edit ' .. {json.dumps(dst)}) "
            "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'-- edited top'}) "
            "vim.api.nvim_buf_set_lines(0, 30000, 30001, false, {'-- edited mid'}) "
            "vim.api.nvim_buf_set_lines(0, 59999, 60000, false, {'-- edited bot'}) "
            "vim.cmd('write') "
            "assert(post_ok, 'BufWritePost did not observe durable target file')"
        )
        run_lua(bin_path, lua)
        return sha256_file(dst)

    h_rvi_fs = do_edit_write(rvi_bin, os.path.join(tmp, "rvi_fs.lua"), True)
    h_rvi_nofs = do_edit_write(rvi_bin, os.path.join(tmp, "rvi_nofs.lua"), False)
    assert h_rvi_fs == h_rvi_nofs, "fsync vs nofsync produced different file contents"
    if nvim_bin:
        h_nvim_fs = do_edit_write(nvim_bin, os.path.join(tmp, "nvim_fs.lua"), True)
        h_nvim_nofs = do_edit_write(nvim_bin, os.path.join(tmp, "nvim_nofs.lua"), False)
        assert h_rvi_fs == h_nvim_fs == h_nvim_nofs, (
            f":w 60k hash mismatch: rvi={h_rvi_fs} nvim={h_nvim_fs}"
        )
    print("  PASS write_60k_durability_parity (fsync + nofsync + BufWritePost)")


def _run_sigkill_and_recover(bin_path: str, tmp: str, tag: str, use_preserve: bool) -> tuple[str, str]:
    sdir = os.path.join(tmp, f"swp_{tag}")
    os.makedirs(sdir, exist_ok=True)
    target = os.path.join(tmp, f"target_{tag}.txt")
    marker = os.path.join(tmp, f"ready_{tag}.txt")
    with open(target, "w", encoding="utf-8") as f:
        for i in range(200):
            f.write(f"original line {i}\n")

    # Edit buffer, sync swap (either via :preserve or via async :w/updatetime path),
    # signal readiness, then wait until terminated with SIGKILL (simulating an abrupt exit).
    sync_step = (
        "vim.cmd('preserve') "
        if use_preserve
        else "vim.cmd('write') "
        "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'RECOVERED_LINE_0'}) "
        "vim.api.nvim_buf_set_lines(0, 100, 101, false, {'RECOVERED_LINE_100'}) "
        "vim.cmd('sleep 250m') "
    )
    if use_preserve:
        edit_step = (
            "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'RECOVERED_LINE_0'}) "
            "vim.api.nvim_buf_set_lines(0, 100, 101, false, {'RECOVERED_LINE_100'}) "
        )
    else:
        edit_step = "vim.api.nvim_buf_set_lines(0, 50, 51, false, {'WRITTEN_LINE_50'}) "

    lua_kill = (
        f"vim.o.directory = {json.dumps(sdir + '//')} "
        "vim.o.swapfile = true "
        "vim.o.updatetime = 50 "
        "vim.o.updatecount = 1 "
        f"vim.cmd('edit ' .. {json.dumps(target)}) "
        + edit_step
        + sync_step
        + f"local f = assert(io.open({json.dumps(marker)}, 'w')) f:write('ready') f:close() "
        "vim.cmd('sleep 30')"
    )
    proc = subprocess.Popen(
        [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua_kill}"],
        env=editor_env(bin_path), stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        deadline = time.monotonic() + 15.0
        while not os.path.exists(marker):
            if proc.poll() is not None:
                out, err = proc.communicate()
                raise RuntimeError(f"{bin_path} exited early ({proc.returncode}): {out!r} {err!r}")
            if time.monotonic() > deadline:
                raise TimeoutError(f"{bin_path} did not reach ready marker for {tag}")
            time.sleep(0.02)
        proc.kill()
        proc.wait(timeout=5)
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)

    # Recover using -r / :recover after SIGKILL and inspect lines 0 and 100.
    lua_recover = (
        f"vim.o.directory = {json.dumps(sdir + '//')} "
        f"vim.cmd('silent! recover ' .. {json.dumps(target)}) "
        "local l0 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] or '' "
        "local l100 = vim.api.nvim_buf_get_lines(0, 100, 101, false)[1] or '' "
        "io.write('REC:' .. l0 .. '|' .. l100 .. '\\n')"
    )
    rec_out = run_lua(bin_path, lua_recover)
    for line in rec_out.splitlines():
        if line.startswith("REC:"):
            parts = line[4:].split("|", 1)
            return parts[0], parts[1] if len(parts) > 1 else ""
    raise RuntimeError(f"Missing REC marker for {bin_path} ({tag}): {rec_out!r}")


def test_sigkill_recovery_parity(rvi_bin: str, nvim_bin: str | None, tmp: str):
    """(2)(b) Compare SIGKILL -> -r recovery after async swap sync between rvi and official nvim."""
    rvi_res = _run_sigkill_and_recover(rvi_bin, tmp, "sigkill_rvi", use_preserve=False)
    if nvim_bin:
        nvim_res = _run_sigkill_and_recover(nvim_bin, tmp, "sigkill_nvim", use_preserve=False)
        assert rvi_res == nvim_res, (
            f"SIGKILL recovery mismatch vs official nvim: rvi={rvi_res!r} nvim={nvim_res!r}"
        )
    print(f"  PASS sigkill_recovery_parity (rvi={rvi_res})")


def test_preserve_and_recovery_parity(rvi_bin: str, nvim_bin: str | None, tmp: str):
    """(2)(c) Compare :preserve -> SIGKILL -> -r recovery between rvi and official nvim."""
    rvi_res = _run_sigkill_and_recover(rvi_bin, tmp, "preserve_rvi", use_preserve=True)
    assert rvi_res == ("RECOVERED_LINE_0", "RECOVERED_LINE_100"), (
        f"rvi :preserve recovery mismatch: {rvi_res!r}"
    )
    if nvim_bin:
        nvim_res = _run_sigkill_and_recover(nvim_bin, tmp, "preserve_nvim", use_preserve=True)
        assert rvi_res == nvim_res, (
            f":preserve recovery mismatch vs official nvim: rvi={rvi_res!r} nvim={nvim_res!r}"
        )
    print("  PASS preserve_and_recovery_parity")


def main():
    # mode: Lua startup (NVIM_APPNAME=nvim); every probe drives :w through `lua` and compares with nvim.
    os.environ["NVIM_APPNAME"] = "nvim"
    args = [a for a in sys.argv[1:] if a != "--bin"]
    rvi_bin = args[0] if args else os.environ.get("RVIM_BIN") or "build/reovim/bin/nvim"
    if not os.path.exists(rvi_bin):
        print(f"Usage: {sys.argv[0]} [--bin] <rvi-binary> [nvim-binary]", file=sys.stderr)
        sys.exit(2)
    nvim_bin = args[1] if len(args) >= 2 else oracle_path()
    if not nvim_bin or not os.path.exists(nvim_bin):
        print("SKIP: official nvim not found", file=sys.stderr)
        sys.exit(1)
    with tempfile.TemporaryDirectory(prefix="rvi-swap-bg-") as tmp:
        test_write_60k_durability_parity(rvi_bin, nvim_bin, tmp)
        test_sigkill_recovery_parity(rvi_bin, nvim_bin, tmp)
        test_preserve_and_recovery_parity(rvi_bin, nvim_bin, tmp)
    print("ALL SWAP BG WRITER PARITY TESTS PASSED")


if __name__ == "__main__":
    main()
