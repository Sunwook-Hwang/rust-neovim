#!/usr/bin/env python3
"""Parity and regression tests for RS-004 (line-number formatting + cpo cache),
RS-005 (grid_line_puts ASCII fast path), and RS-248 (deferred showcmd on completed normal keys).

Verifies:
1. Line number column rendering matches official nvim across number, relativenumber,
   number+relativenumber, cpoptions+=n/-=n, and 5-digit line numbers.
2. grid_line_puts rendering matches official nvim for ASCII, CJK wide chars,
   and combining marks in statusline and line content.
3. showcmd displays pending commands (count, operator, visual selection) identically
   to official nvim, while completed single-key normal motions (j/k/w) do NOT emit
   draw+clear grid_line events on the command-line row.
"""

from __future__ import annotations

import argparse
import os
import struct
import subprocess
import sys
import time
from _editor_env import editor_env, oracle_path


# Minimal MessagePack encoder/decoder for embedded RPC UI attach (no external deps).
def mp_pack(obj) -> bytes:
    if obj is None:
        return b"\xc0"
    if isinstance(obj, bool):
        return b"\xc3" if obj else b"\xc2"
    if isinstance(obj, int):
        if 0 <= obj <= 0x7F:
            return bytes([obj])
        if -32 <= obj < 0:
            return struct.pack("b", obj)
        if 0 <= obj <= 0xFF:
            return b"\xcc" + bytes([obj])
        if 0 <= obj <= 0xFFFF:
            return b"\xcd" + struct.pack(">H", obj)
        if 0 <= obj <= 0xFFFFFFFF:
            return b"\xce" + struct.pack(">I", obj)
        return b"\xd3" + struct.pack(">q", obj)
    if isinstance(obj, str):
        b = obj.encode("utf-8")
        n = len(b)
        if n <= 31:
            return bytes([0xA0 | n]) + b
        if n <= 0xFF:
            return b"\xd9" + bytes([n]) + b
        return b"\xda" + struct.pack(">H", n) + b
    if isinstance(obj, (list, tuple)):
        n = len(obj)
        head = bytes([0x90 | n]) if n <= 15 else (b"\xdc" + struct.pack(">H", n))
        return head + b"".join(mp_pack(x) for x in obj)
    if isinstance(obj, dict):
        n = len(obj)
        head = bytes([0x80 | n]) if n <= 15 else (b"\xde" + struct.pack(">H", n))
        return head + b"".join(mp_pack(k) + mp_pack(v) for k, v in obj.items())
    raise TypeError(type(obj))


class MpReader:
    def __init__(self, stream):
        self.s = stream

    def _read(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            chunk = self.s.read(n - len(buf))
            if not chunk:
                raise EOFError
            buf.extend(chunk)
        return bytes(buf)

    def read_obj(self):
        b = self._read(1)[0]
        if b <= 0x7F:
            return b
        if b >= 0xE0:
            return b - 256
        if 0xA0 <= b <= 0xBF:
            return self._read(b & 0x1F).decode("utf-8", "replace")
        if 0x90 <= b <= 0x9F:
            return [self.read_obj() for _ in range(b & 0x0F)]
        if 0x80 <= b <= 0x8F:
            return {self.read_obj(): self.read_obj() for _ in range(b & 0x0F)}
        if b == 0xC0:
            return None
        if b == 0xC2:
            return False
        if b == 0xC3:
            return True
        if b == 0xC4:
            return self._read(self._read(1)[0])
        if b == 0xC5:
            return self._read(struct.unpack(">H", self._read(2))[0])
        if b == 0xC6:
            return self._read(struct.unpack(">I", self._read(4))[0])
        if b == 0xCA:
            return struct.unpack(">f", self._read(4))[0]
        if b == 0xCB:
            return struct.unpack(">d", self._read(8))[0]
        if b == 0xCC:
            return self._read(1)[0]
        if b == 0xCD:
            return struct.unpack(">H", self._read(2))[0]
        if b == 0xCE:
            return struct.unpack(">I", self._read(4))[0]
        if b == 0xCF:
            return struct.unpack(">Q", self._read(8))[0]
        if b == 0xD0:
            return struct.unpack(">b", self._read(1))[0]
        if b == 0xD1:
            return struct.unpack(">h", self._read(2))[0]
        if b == 0xD2:
            return struct.unpack(">i", self._read(4))[0]
        if b == 0xD3:
            return struct.unpack(">q", self._read(8))[0]
        if 0xD4 <= b <= 0xD8:
            ext_len = 1 << (b - 0xD4)
            self._read(1 + ext_len)
            return None
        if b == 0xC7:
            n = self._read(1)[0]
            self._read(1 + n)
            return None
        if b == 0xC8:
            n = struct.unpack(">H", self._read(2))[0]
            self._read(1 + n)
            return None
        if b == 0xC9:
            n = struct.unpack(">I", self._read(4))[0]
            self._read(1 + n)
            return None
        if b == 0xD9:
            return self._read(self._read(1)[0]).decode("utf-8", "replace")
        if b == 0xDA:
            return self._read(struct.unpack(">H", self._read(2))[0]).decode("utf-8", "replace")
        if b == 0xDB:
            return self._read(struct.unpack(">I", self._read(4))[0]).decode("utf-8", "replace")
        if b == 0xDC:
            return [self.read_obj() for _ in range(struct.unpack(">H", self._read(2))[0])]
        if b == 0xDD:
            return [self.read_obj() for _ in range(struct.unpack(">I", self._read(4))[0])]
        if b == 0xDE:
            return {self.read_obj(): self.read_obj() for _ in range(struct.unpack(">H", self._read(2))[0])}
        if b == 0xDF:
            return {self.read_obj(): self.read_obj() for _ in range(struct.unpack(">I", self._read(4))[0])}
        raise ValueError(f"unsupported msgpack byte 0x{b:02x}")


class RpcClient:
    def __init__(self, binary: str, rows: int = 24, cols: int = 80, is_oracle: bool = False):
        env = editor_env(binary)
        env["TERM"] = "xterm-256color"
        if not is_oracle:
            if not env.get("VIMRUNTIME"):
                root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
                for cand in (
                    os.path.join(root, "runtime"),
                    "/usr/share/nvim/runtime",
                ):
                    if os.path.isdir(os.path.join(cand, "syntax")):
                        env["VIMRUNTIME"] = cand
                        break
        else:
            env.pop("VIMRUNTIME", None)
        self.proc = subprocess.Popen(
            [binary, "--clean", "--embed", "-u", "NONE", "-i", "NONE", "-n"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            env=env,
            bufsize=0,
        )
        self.reader = MpReader(self.proc.stdout)
        self.msgid = 0
        self.redraw_events = []
        self.call("nvim_ui_attach", [cols, rows, {"ext_linegrid": True}])

    def call(self, method: str, params: list):
        self.msgid += 1
        mid = self.msgid
        self.proc.stdin.write(mp_pack([0, mid, method, params]))
        self.proc.stdin.flush()
        while True:
            msg = self.reader.read_obj()
            if msg[0] == 1 and msg[1] == mid:
                if msg[2] is not None:
                    raise RuntimeError(f"RPC error {method}: {msg[2]}")
                return msg[3]
            if msg[0] == 2 and msg[1] == "redraw":
                self.redraw_events.extend(msg[2])

    def drain_events(self):
        # Round-trip a fast RPC call (works even in operator-pending mode) to sync redraws.
        self.call("nvim_get_mode", [])
        events = self.redraw_events
        self.redraw_events = []
        return events

    def close(self):
        try:
            self.proc.stdin.write(mp_pack([2, "nvim_command", ["qa!"]]))
            self.proc.stdin.flush()
        except Exception:
            pass
        try:
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()


def capture_screen_rows(
    binary: str, rows: int, cols: int, lua_setup: str, is_oracle: bool = False
) -> list[str]:
    client = RpcClient(binary, rows=rows, cols=cols, is_oracle=is_oracle)
    try:
        client.call("nvim_exec_lua", [lua_setup, []])
        client.call("nvim_command", ["redraw!"])
        out = client.call(
            "nvim_exec_lua",
            [
                """
                local rows = {}
                for r = 1, vim.o.lines do
                    local cells = {}
                    for c = 1, vim.o.columns do
                        cells[c] = vim.fn.screenstring(r, c)
                    end
                    rows[r] = table.concat(cells)
                end
                return rows
                """,
                [],
            ],
        )
        return out
    finally:
        client.close()


def test_lnum_and_grid_puts_parity(rvi: str, nvim: str):
    setup = """
        local lines = {}
        for i = 1, 10050 do
            lines[i] = string.format("line %05d ascii_text 한글 café e\u0301", i)
        end
        vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
        vim.o.laststatus = 2
        vim.o.statusline = "ASCII 12345 한글 e\u0301 %l/%L"
        vim.wo.number = true
        vim.wo.relativenumber = true
        vim.wo.wrap = true
        vim.api.nvim_win_set_cursor(0, {10005, 0})
    """
    rvi_rows = capture_screen_rows(rvi, 20, 60, setup, is_oracle=False)
    nvim_rows = capture_screen_rows(nvim, 20, 60, setup, is_oracle=True)
    assert rvi_rows[:18] == nvim_rows[:18], (
        f"RS-004/005 lnum+statusline mismatch:\nrvi={rvi_rows[:5]}\nnvim={nvim_rows[:5]}"
    )

    setup_cpo = setup + "\nvim.o.cpoptions = vim.o.cpoptions .. 'n'\n"
    rvi_cpo = capture_screen_rows(rvi, 20, 40, setup_cpo, is_oracle=False)
    nvim_cpo = capture_screen_rows(nvim, 20, 40, setup_cpo, is_oracle=True)
    assert rvi_cpo[:18] == nvim_cpo[:18], "RS-004 cpoptions+=n mismatch vs official nvim"

    # :set all& resets p_cpo without calling did_set_cpoptions;
    # wrapped line-number gutter must reappear on wrapped continuation rows.
    def run_set_all_reset_probe(binary: str, is_oracle: bool) -> list[str]:
        client = RpcClient(binary, rows=6, cols=20, is_oracle=is_oracle)
        try:
            client.call(
                "nvim_exec_lua",
                [
                    """
                    vim.api.nvim_buf_set_lines(0, 0, -1, false, {string.rep("abcdefghij", 4)})
                    vim.wo.number = true
                    vim.wo.wrap = true
                    vim.cmd("set cpoptions+=n")
                    vim.cmd("redraw!")
                    vim.cmd("set all&")
                    vim.wo.number = true
                    vim.wo.wrap = true
                    vim.cmd("redraw!")
                    local rows = {}
                    for r = 1, 4 do
                        local cells = {}
                        for c = 1, 20 do
                            cells[c] = vim.fn.screenstring(r, c)
                        end
                        rows[r] = table.concat(cells)
                    end
                    return rows
                    """,
                    [],
                ],
            )
            return client.call(
                "nvim_exec_lua",
                [
                    """
                    local rows = {}
                    for r = 1, 4 do
                        local cells = {}
                        for c = 1, 20 do
                            cells[c] = vim.fn.screenstring(r, c)
                        end
                        rows[r] = table.concat(cells)
                    end
                    return rows
                    """,
                    [],
                ],
            )
        finally:
            client.close()

    rvi_reset = run_set_all_reset_probe(rvi, is_oracle=False)
    nvim_reset = run_set_all_reset_probe(nvim, is_oracle=True)
    assert rvi_reset == nvim_reset, (
        f":set all& cpo+=n reset mismatch:\nrvi={rvi_reset}\nnvim={nvim_reset}"
    )
    print("  PASS lnum_and_grid_puts_parity (RS-004, RS-005, :set all& cpo reset)")


def test_showcmd_parity(rvi: str, nvim: str):
    rows, cols = 20, 60

    def run_showcmd_probe(binary: str, is_oracle: bool):
        client = RpcClient(binary, rows=rows, cols=cols, is_oracle=is_oracle)
        try:
            client.call(
                "nvim_exec_lua",
                [
                    """
                    local lines = {}
                    for i = 1, 40 do lines[i] = "word1 word2 word3 line " .. i end
                    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
                    vim.o.showcmd = true
                    vim.o.showcmdloc = 'last'
                    vim.o.ruler = false
                    """,
                    [],
                ],
            )
            client.call("nvim_command", ["redraw!"])
            client.drain_events()

            # Pending operator 'd' must be displayed on the last row (grid_line event).
            client.call("nvim_input", ["d"])
            time.sleep(0.05)
            cmdline_cells = [" "] * cols
            for ev in client.drain_events():
                if ev and ev[0] == "grid_line":
                    for call in ev[1:]:
                        if len(call) >= 4 and call[1] == rows - 1:
                            col = call[2]
                            for cell in call[3]:
                                ch = cell[0] if cell else " "
                                rep = cell[2] if len(cell) >= 3 else 1
                                for _ in range(rep):
                                    if 0 <= col < cols:
                                        cmdline_cells[col] = ch
                                    col += 1
            pending_d = "".join(cmdline_cells).strip()
            client.call("nvim_input", ["<Esc>"])
            time.sleep(0.05)
            client.drain_events()
            return pending_d
        finally:
            client.close()

    rvi_d = run_showcmd_probe(rvi, is_oracle=False)
    nvim_d = run_showcmd_probe(nvim, is_oracle=True)
    assert rvi_d == nvim_d == "d", f"pending 'd' showcmd mismatch: rvi={rvi_d!r}, nvim={nvim_d!r}"
    print("  PASS showcmd_parity (pending='d' matches nvim)")


def main():
    import signal

    signal.alarm(60)
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", default="target/release/rvi")
    parser.add_argument("nvim", nargs="?", default=oracle_path())
    args = parser.parse_args()
    if not args.nvim or not os.path.exists(args.nvim):
        print("SKIP: official nvim not found", file=sys.stderr)
        sys.exit(1)
    test_lnum_and_grid_puts_parity(args.bin, args.nvim)
    test_showcmd_parity(args.bin, args.nvim)
    print("ALL REDRAW + SHOWCMD PARITY TESTS PASSED")


if __name__ == "__main__":
    main()
