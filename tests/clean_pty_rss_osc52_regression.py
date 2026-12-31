#!/usr/bin/env python3
"""Regression contract for RS-016: `--clean` PTY idle footprint & native `nvim.osc52` parity.

Verifies:
1. Interactive PTY `rvi --clean` emits the DA1 query on `UIEnter`.
2. On macOS, the embedded server child process stays within the `--clean` physical footprint
   budget (<= 5.0 MiB) and mimalloc `IOAccelerator` dirty heap stays <= 1.25 MiB. The budget
   was set when bare `--clean` started in Steel mode (broken: ~7.5 MiB footprint / ~5.5 MiB
   dirty); it has not been re-measured for Lua-mode `--clean`.
3. `nvim.osc52` preserves upstream `plugin/osc52.lua` behavior:
   - `UIEnter` on a TTY UI sends DA1 (`\x1b[c`) and registers a `TermResponse` listener.
   - A DA1 response advertising `;52` sets `g:termfeatures.osc52 = v:true`.
   - A DA1 response without `;52` leaves `g:termfeatures.osc52` unset.
   - A TermResponse `Ms` after startup leaves `g:termfeatures` alone, as in Neovim.
   - Pre-setting `g:termfeatures = {'osc52': v:false}` opts out and keeps `osc52 = v:false`.
   - `UILeave` autocmd is registered under `nvim.osc52`.
"""

from __future__ import annotations

import json
import os
import platform
import pty
import re
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

MAX_CLEAN_PTY_FOOTPRINT_KIB = 5120  # 5.0 MiB (official nvim ~4.1 MiB; broken rvi ~7.5-8.2 MiB)
# 1.25 MiB. Measured on 2026-12-28: 992 to 1008 KiB on 935eaa7f, 1024 to 1040 on 4794aefa, 1104 to 1136 on 29a9c0a8, 64 of them from
# the table of autocommands (83e0ac28). Less under memory pressure, where macOS compresses what is idle.
MAX_CLEAN_PTY_MIMALLOC_DIRTY_KIB = 1280


def parse_vmmap_size_kib(token: str) -> float:
    m = re.match(r"^([0-9]+(?:\.[0-9]+)?)([KMGT]?)$", token.strip())
    if not m:
        raise ValueError(f"unexpected vmmap size token: {token!r}")
    val = float(m.group(1))
    unit = m.group(2)
    scale = {"": 1.0 / 1024.0, "K": 1.0, "M": 1024.0, "G": 1024.0 * 1024.0, "T": 1024.0**3}[unit]
    return val * scale


def sample_macos_vmmap(pid: int) -> tuple[float, float]:
    out = subprocess.check_output(["vmmap", "-summary", str(pid)], text=True, stderr=subprocess.STDOUT)
    footprint_kib = None
    mimalloc_dirty_kib = 0.0
    for line in out.splitlines():
        if line.startswith("Physical footprint:"):
            footprint_kib = parse_vmmap_size_kib(line.split(":", 1)[1].strip())
        elif line.startswith("IOAccelerator ") and "(reserved)" not in line:
            parts = line.split()
            # Columns: IOAccelerator VIRTUAL RESIDENT DIRTY SWAPPED ...
            if len(parts) >= 4:
                mimalloc_dirty_kib += parse_vmmap_size_kib(parts[3])
    if footprint_kib is None:
        raise RuntimeError(f"vmmap output missing Physical footprint for pid {pid}")
    return footprint_kib, mimalloc_dirty_kib


def run_pty_clean(
    binary: Path,
    env: dict[str, str],
    extra_args: list[str],
    startuptime: Path,
    *,
    da1_reply: bytes | None = None,
    measure_vmmap: bool = False,
    vim_cmd: str | None = None,
) -> tuple[str, bytes, tuple[float, float] | None]:
    if startuptime.exists():
        startuptime.unlink()
    master, slave = pty.openpty()
    cmd = [str(binary), "--clean", "--startuptime", str(startuptime), *extra_args]
    proc = subprocess.Popen(
        cmd,
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env=env,
        close_fds=True,
    )
    os.close(slave)

    captured = bytearray()
    measured: tuple[float, float] | None = None
    sent_cmd = False
    t0 = time.monotonic()

    try:
        while time.monotonic() - t0 < 8.0:
            r, _, _ = select.select([master], [], [], 0.05)
            if r:
                try:
                    chunk = os.read(master, 65536)
                    if chunk:
                        captured.extend(chunk)
                        if da1_reply is not None and b"\x1b[c" in chunk:
                            os.write(master, da1_reply)
                except OSError:
                    break

            elapsed = time.monotonic() - t0
            if measure_vmmap and measured is None and elapsed > 0.65:
                kids = subprocess.check_output(["pgrep", "-P", str(proc.pid)], text=True).split()
                if kids:
                    measured = sample_macos_vmmap(int(kids[0]))
            if not sent_cmd and elapsed > (0.75 if measure_vmmap else 0.55):
                if vim_cmd:
                    os.write(master, f":{vim_cmd}\r".encode("utf-8"))
                    time.sleep(0.15)
                os.write(master, b":qa!\r")
                sent_cmd = True
            if proc.poll() is not None:
                break
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=3)
        os.close(master)

    su_text = startuptime.read_text(encoding="utf-8", errors="replace") if startuptime.exists() else ""
    return su_text, bytes(captured), measured


def main() -> int:
    binary = resolve_binary(sys.argv)

    with tempfile.TemporaryDirectory(prefix="rvi-clean-pty-osc52-") as tmp:
        base = Path(tmp).resolve()
        runtime = merged_runtime(base)
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("VIMRUNTIME", "NVIM_APPNAME")
        }
        env["NVIM_APPNAME"] = "rvim"
        env["VIMRUNTIME"] = str(runtime)
        env["XDG_CACHE_HOME"] = str(base / "cache")
        env["XDG_CONFIG_HOME"] = str(base / "cfg")
        env["XDG_DATA_HOME"] = str(base / "data")
        env["XDG_STATE_HOME"] = str(base / "state")

        # 1. Idle PTY `--clean`: DA1 query + macOS physical footprint / mimalloc dirty cap.
        _, out1, vm1 = run_pty_clean(
            binary,
            env,
            [],
            base / "su1.log",
            measure_vmmap=(platform.system() == "Darwin"),
        )
        assert b"\x1b[c" in out1, "UIEnter in PTY --clean did not emit DA1 query (\\x1b[c)"
        if platform.system() == "Darwin":
            assert vm1 is not None, "failed to find embedded server child process for vmmap"
            fp_kib, mi_dirty_kib = vm1
            assert fp_kib <= MAX_CLEAN_PTY_FOOTPRINT_KIB, (
                f"PTY --clean physical footprint {fp_kib:.1f} KiB exceeds "
                f"{MAX_CLEAN_PTY_FOOTPRINT_KIB} KiB (mimalloc dirty={mi_dirty_kib:.1f} KiB)"
            )
            assert mi_dirty_kib <= MAX_CLEAN_PTY_MIMALLOC_DIRTY_KIB, (
                f"PTY --clean mimalloc dirty {mi_dirty_kib:.1f} KiB exceeds "
                f"{MAX_CLEAN_PTY_MIMALLOC_DIRTY_KIB} KiB"
            )

        # 2. DA1 response with ;52 enables g:termfeatures.osc52 = v:true.
        out_da1_yes = base / "da1_yes.json"
        _, _, _ = run_pty_clean(
            binary,
            env,
            [],
            base / "su2.log",
            da1_reply=b"\x1b[?62;4;52c",
            vim_cmd=(
                f"call writefile([json_encode({{'tf': get(g:, 'termfeatures', {{}}), "
                f"'has_leave': !empty(nvim_get_autocmds({{'group': 'nvim.osc52', 'event': 'UILeave'}}))}})], "
                f"'{out_da1_yes}')"
            ),
        )
        res2 = json.loads(out_da1_yes.read_text(encoding="utf-8"))
        assert res2["tf"].get("osc52") is True, f"DA1 ;52 did not enable osc52: {res2}"
        assert bool(res2["has_leave"]), f"nvim.osc52 UILeave autocmd missing: {res2}"

        # 3. DA1 response without ;52 does not enable g:termfeatures.osc52.
        out_da1_no = base / "da1_no.json"
        _, _, _ = run_pty_clean(
            binary,
            env,
            [],
            base / "su3.log",
            da1_reply=b"\x1b[?62;4c",
            vim_cmd=f"call writefile([json_encode(get(g:, 'termfeatures', {{}}))], '{out_da1_no}')",
        )
        res3 = json.loads(out_da1_no.read_text(encoding="utf-8"))
        # An empty `g:termfeatures` set from Lua encodes as `[]`, in Neovim as well.
        res3 = res3 or {}
        assert res3.get("osc52") is not True, f"DA1 without ;52 unexpectedly enabled osc52: {res3}"

        # 4. Pre-set g:termfeatures = {'osc52': v:false} opt-out is preserved.
        out_optout = base / "optout.json"
        _, _, _ = run_pty_clean(
            binary,
            env,
            ["--cmd", "let g:termfeatures = {'osc52': v:false}"],
            base / "su4.log",
            da1_reply=b"\x1b[?62;4;52c",
            vim_cmd=f"call writefile([json_encode(get(g:, 'termfeatures', {{}}))], '{out_optout}')",
        )
        res4 = json.loads(out_optout.read_text(encoding="utf-8"))
        assert res4.get("osc52") is False, f"opt-out termfeatures.osc52 was overwritten: {res4}"

        # 5. XTGETTCAP Ms response enables g:termfeatures.osc52 = v:true.
        out_ms = base / "ms.json"
        ms_hex = b"\x1b]52;%p1%s;%p2%s\x07".hex()
        ms_seq = f"\\x1bP1+r4d73={ms_hex}\\x1b\\\\"
        _, _, _ = run_pty_clean(
            binary,
            env,
            [],
            base / "su5.log",
            vim_cmd=(
                f"call nvim_exec_autocmds('TermResponse', {{'data': {{'sequence': \"{ms_seq}\"}}}}) | "
                f"call writefile([json_encode(get(g:, 'termfeatures', {{}}))], '{out_ms}')"
            ),
        )
        # Neovim 0.12 enables osc52 from `Ms` only inside its own startup XTGETTCAP query; a later
        # TermResponse leaves termfeatures untouched there too (the old check was Steel-only).
        res5 = json.loads(out_ms.read_text(encoding="utf-8")) or {}
        assert res5.get("osc52") is not True, f"late XTGETTCAP Ms differs from Neovim: {res5}"

        print(
            "PASS: clean_pty_rss_osc52_regression"
            + (
                f" (footprint={vm1[0]:.1f} KiB, mimalloc_dirty={vm1[1]:.1f} KiB)"
                if vm1 is not None
                else ""
            )
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
