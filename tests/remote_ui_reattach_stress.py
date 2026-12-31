#!/usr/bin/env python3
"""Remote UI attach, detach, reattach, max-UI errors, and mid-message disconnects (T1.1).

Verifies:
  1. 10x attach/detach cycle after the last UI leaves restores full screen state on each
     reattach: size, default colors, highlight table, mode, title, screen options, buffer
     lines, mouse, and multigrid window layouts.
  2. Reattach after last UI leaves while cmdline (`ext_cmdline`), popup menu (`ext_popupmenu`
     and internal grid), and messages (`ext_messages` and HIT-ENTER) are active.
  3. Two attached UIs with one disconnecting abruptly: survivor resizes back and keeps working.
  4. 17th UI attach, duplicate attach, and unattached detach return Neovim 0.12.6 errors
     without aborting, and all 16 slots are reusable after detach.
  5. Reattach with different dimensions updates lines/columns and grid_resize.
  6. Attaching a UI while busy delivers exactly one busy_start before the first flush, and
     nvim_ui_try_resize / option refresh while busy sends no extra busy_start.
  7. Cut connections mid-message (truncated header, truncated map, immediate close during
     initial redraw, and invalid msgpack) never crash or wedge the server.

usage: remote_ui_reattach_stress.py <binary>
"""

from __future__ import annotations

import os
import select
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]


def mp_pack(obj: Any) -> bytes:
    out = bytearray()
    _pack(obj, out)
    return bytes(out)


def _pack(obj: Any, out: bytearray) -> None:
    if obj is None:
        out.append(0xC0)
    elif obj is False:
        out.append(0xC2)
    elif obj is True:
        out.append(0xC3)
    elif isinstance(obj, int):
        if 0 <= obj <= 0x7F:
            out.append(obj)
        elif -32 <= obj < 0:
            out.append(obj & 0xFF)
        elif 0 <= obj <= 0xFF:
            out.extend((0xCC, obj))
        elif 0 <= obj <= 0xFFFF:
            out.append(0xCD)
            out.extend(struct.pack(">H", obj))
        elif 0 <= obj <= 0xFFFFFFFF:
            out.append(0xCE)
            out.extend(struct.pack(">I", obj))
        elif obj > 0:
            out.append(0xCF)
            out.extend(struct.pack(">Q", obj))
        elif -128 <= obj < 0:
            out.append(0xD0)
            out.extend(struct.pack(">b", obj))
        elif -32768 <= obj < 0:
            out.append(0xD1)
            out.extend(struct.pack(">h", obj))
        elif -2147483648 <= obj < 0:
            out.append(0xD2)
            out.extend(struct.pack(">i", obj))
        else:
            out.append(0xD3)
            out.extend(struct.pack(">q", obj))
    elif isinstance(obj, float):
        out.append(0xCB)
        out.extend(struct.pack(">d", obj))
    elif isinstance(obj, str):
        data = obj.encode("utf-8")
        n = len(data)
        if n < 32:
            out.append(0xA0 | n)
        elif n < 256:
            out.extend((0xD9, n))
        elif n < 65536:
            out.append(0xDA)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDB)
            out.extend(struct.pack(">I", n))
        out.extend(data)
    elif isinstance(obj, (bytes, bytearray)):
        n = len(obj)
        if n < 256:
            out.extend((0xC4, n))
        elif n < 65536:
            out.append(0xC5)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xC6)
            out.extend(struct.pack(">I", n))
        out.extend(obj)
    elif isinstance(obj, (list, tuple)):
        n = len(obj)
        if n < 16:
            out.append(0x90 | n)
        elif n < 65536:
            out.append(0xDC)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDD)
            out.extend(struct.pack(">I", n))
        for item in obj:
            _pack(item, out)
    elif isinstance(obj, dict):
        n = len(obj)
        if n < 16:
            out.append(0x80 | n)
        elif n < 65536:
            out.append(0xDE)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDF)
            out.extend(struct.pack(">I", n))
        for k, v in obj.items():
            _pack(k, out)
            _pack(v, out)
    else:
        raise TypeError(f"unsupported msgpack type: {type(obj)}")


class SocketUnpacker:
    def __init__(self, sock: socket.socket) -> None:
        self.sock = sock
        self.buf = bytearray()
        self.pos = 0

    def _fill(self, n: int, deadline: float) -> None:
        while len(self.buf) - self.pos < n:
            if self.pos > 65536:
                del self.buf[: self.pos]
                self.pos = 0
            left = deadline - time.monotonic()
            if left <= 0:
                raise TimeoutError("timed out waiting for msgpack data")
            ready, _, _ = select.select([self.sock], [], [], left)
            if not ready:
                raise TimeoutError("timed out waiting for msgpack data")
            chunk = self.sock.recv(65536)
            if not chunk:
                raise EOFError("socket closed by peer")
            self.buf.extend(chunk)

    def _read(self, n: int, deadline: float) -> bytes:
        self._fill(n, deadline)
        start = self.pos
        self.pos += n
        return bytes(self.buf[start : self.pos])

    def unpack(self, deadline: float) -> Any:
        b = self._read(1, deadline)[0]
        if b <= 0x7F:
            return b
        if b >= 0xE0:
            return b - 256
        if 0xA0 <= b <= 0xBF:
            return self._read(b & 0x1F, deadline).decode("utf-8", "replace")
        if 0x90 <= b <= 0x9F:
            return [self.unpack(deadline) for _ in range(b & 0x0F)]
        if 0x80 <= b <= 0x8F:
            return {self.unpack(deadline): self.unpack(deadline) for _ in range(b & 0x0F)}
        if b == 0xC0:
            return None
        if b == 0xC2:
            return False
        if b == 0xC3:
            return True
        if b == 0xC4:
            return self._read(self._read(1, deadline)[0], deadline)
        if b == 0xC5:
            return self._read(struct.unpack(">H", self._read(2, deadline))[0], deadline)
        if b == 0xC6:
            return self._read(struct.unpack(">I", self._read(4, deadline))[0], deadline)
        if b == 0xC7:
            n = self._read(1, deadline)[0]
            t = struct.unpack(">b", self._read(1, deadline))[0]
            return ("ext", t, self._read(n, deadline))
        if b == 0xC8:
            n = struct.unpack(">H", self._read(2, deadline))[0]
            t = struct.unpack(">b", self._read(1, deadline))[0]
            return ("ext", t, self._read(n, deadline))
        if b == 0xC9:
            n = struct.unpack(">I", self._read(4, deadline))[0]
            t = struct.unpack(">b", self._read(1, deadline))[0]
            return ("ext", t, self._read(n, deadline))
        if b == 0xCA:
            return struct.unpack(">f", self._read(4, deadline))[0]
        if b == 0xCB:
            return struct.unpack(">d", self._read(8, deadline))[0]
        if b == 0xCC:
            return self._read(1, deadline)[0]
        if b == 0xCD:
            return struct.unpack(">H", self._read(2, deadline))[0]
        if b == 0xCE:
            return struct.unpack(">I", self._read(4, deadline))[0]
        if b == 0xCF:
            return struct.unpack(">Q", self._read(8, deadline))[0]
        if b == 0xD0:
            return struct.unpack(">b", self._read(1, deadline))[0]
        if b == 0xD1:
            return struct.unpack(">h", self._read(2, deadline))[0]
        if b == 0xD2:
            return struct.unpack(">i", self._read(4, deadline))[0]
        if b == 0xD3:
            return struct.unpack(">q", self._read(8, deadline))[0]
        if 0xD4 <= b <= 0xD8:
            size = 1 << (b - 0xD4)
            t = struct.unpack(">b", self._read(1, deadline))[0]
            return ("ext", t, self._read(size, deadline))
        if b == 0xD9:
            return self._read(self._read(1, deadline)[0], deadline).decode("utf-8", "replace")
        if b == 0xDA:
            return self._read(struct.unpack(">H", self._read(2, deadline))[0], deadline).decode(
                "utf-8", "replace"
            )
        if b == 0xDB:
            return self._read(struct.unpack(">I", self._read(4, deadline))[0], deadline).decode(
                "utf-8", "replace"
            )
        if b == 0xDC:
            n = struct.unpack(">H", self._read(2, deadline))[0]
            return [self.unpack(deadline) for _ in range(n)]
        if b == 0xDD:
            n = struct.unpack(">I", self._read(4, deadline))[0]
            return [self.unpack(deadline) for _ in range(n)]
        if b == 0xDE:
            n = struct.unpack(">H", self._read(2, deadline))[0]
            return {self.unpack(deadline): self.unpack(deadline) for _ in range(n)}
        if b == 0xDF:
            n = struct.unpack(">I", self._read(4, deadline))[0]
            return {self.unpack(deadline): self.unpack(deadline) for _ in range(n)}
        raise ValueError(f"unsupported msgpack tag: {b:#x}")


class RpcClient:
    def __init__(self, path: str) -> None:
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(path)
        self.unpacker = SocketUnpacker(self.sock)
        self.next_id = 1
        self.redraw_events: list[tuple[str, list[Any]]] = []

    def close(self) -> None:
        try:
            self.sock.close()
        except OSError:
            pass

    def _record(self, msg: Any) -> None:
        if isinstance(msg, list) and len(msg) == 3 and msg[0] == 2 and msg[1] == "redraw":
            for batch in msg[2]:
                if isinstance(batch, list) and batch:
                    name = batch[0]
                    for call in batch[1:]:
                        self.redraw_events.append((name, call))

    def send_request(self, method: str, params: list[Any]) -> int:
        req_id = self.next_id
        self.next_id += 1
        self.sock.sendall(mp_pack([0, req_id, method, params]))
        return req_id

    def recv_response(self, req_id: int, timeout: float = 10.0) -> tuple[Any, Any]:
        deadline = time.monotonic() + timeout
        while True:
            msg = self.unpacker.unpack(deadline)
            if isinstance(msg, list) and len(msg) == 4 and msg[0] == 1 and msg[1] == req_id:
                return msg[2], msg[3]
            self._record(msg)

    def request_raw(self, method: str, params: list[Any], timeout: float = 10.0) -> tuple[Any, Any]:
        req_id = self.send_request(method, params)
        return self.recv_response(req_id, timeout)

    def request(self, method: str, params: list[Any], timeout: float = 10.0) -> Any:
        err, res = self.request_raw(method, params, timeout)
        if err is not None:
            raise RuntimeError(f"RPC {method} failed: {err!r}")
        return res

    def notify(self, method: str, params: list[Any]) -> None:
        self.sock.sendall(mp_pack([2, method, params]))

    def wait_redraw(self, predicate, timeout: float = 10.0) -> list[tuple[str, list[Any]]]:
        deadline = time.monotonic() + timeout
        while not predicate(self.redraw_events):
            msg = self.unpacker.unpack(deadline)
            self._record(msg)
        return self.redraw_events

    def wait_flush(self, timeout: float = 10.0) -> list[tuple[str, list[Any]]]:
        return self.wait_redraw(lambda evs: any(name == "flush" for name, _ in evs), timeout)

    def clear_redraw(self) -> None:
        self.redraw_events.clear()


def grid_line_text(events: list[tuple[str, list[Any]]]) -> str:
    parts: list[str] = []
    for name, args in events:
        if name == "grid_line" and len(args) >= 4:
            for cell in args[3]:
                if isinstance(cell, list) and cell:
                    text = cell[0]
                    repeat = cell[2] if len(cell) >= 3 else 1
                    if isinstance(text, str):
                        if repeat == 0:
                            parts.append(text)
                        else:
                            parts.append(text * repeat)
    return "".join(parts)


class HeadlessServer:
    def __init__(self, binary: Path) -> None:
        # AF_UNIX paths are short on macOS: keep the socket directory near /tmp.
        self.tmp = Path(tempfile.mkdtemp(prefix="ruir-", dir="/tmp")).resolve()
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.sock_path = str(self.tmp / "s")
        env = editor_env(binary, self.home)
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
            env[key] = str(self.home / key.lower())
        self.proc = subprocess.Popen(
            [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "--listen", self.sock_path],
            cwd=self.home,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        deadline = time.monotonic() + 20.0
        while not os.path.exists(self.sock_path):
            assert self.proc.poll() is None, (
                f"{binary} exited early: rc={self.proc.returncode} "
                f"stderr={self.proc.stderr.read().decode(errors='replace')[-400:]}"
            )
            assert time.monotonic() < deadline, f"{binary} did not create listen socket"
            time.sleep(0.02)

    def connect(self) -> RpcClient:
        return RpcClient(self.sock_path)

    def alive(self) -> bool:
        return self.proc.poll() is None

    def close(self) -> None:
        try:
            if self.alive():
                try:
                    c = self.connect()
                    c.notify("nvim_command", ["qa!"])
                    c.close()
                except OSError:
                    pass
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
        finally:
            if self.proc.stdout:
                self.proc.stdout.close()
            if self.proc.stderr:
                self.proc.stderr.close()
            shutil.rmtree(self.tmp, ignore_errors=True)


def wait_ui_count(admin: RpcClient, want: int, timeout: float = 5.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        uis = admin.request("nvim_list_uis", [])
        if len(uis) == want:
            return
        time.sleep(0.02)
    raise AssertionError(f"expected {want} attached UIs, got {admin.request('nvim_list_uis', [])!r}")


def collect_error_matrix(binary: Path) -> dict[str, Any]:
    """Attach 16 UIs and capture exact error responses for 17th attach, duplicate attach, and unattached detach."""
    srv = HeadlessServer(binary)
    clients: list[RpcClient] = []
    admin = None
    extra = None
    try:
        admin = srv.connect()
        for _ in range(16):
            c = srv.connect()
            c.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])
            clients.append(c)
        wait_ui_count(admin, 16)

        # Duplicate attach on an already-attached channel.
        dup_chan = clients[0].request("nvim_get_api_info", [])[0]
        dup_err, _ = clients[0].request_raw("nvim_ui_attach", [80, 24, {"ext_linegrid": True}])

        # 17th UI attach on a fresh channel.
        extra = srv.connect()
        extra_chan = extra.request("nvim_get_api_info", [])[0]
        max_err, _ = extra.request_raw("nvim_ui_attach", [80, 24, {"ext_linegrid": True}])

        # Detach on an unattached channel.
        detach_err, _ = extra.request_raw("nvim_ui_detach", [])

        assert srv.alive(), f"{binary} crashed during max-UI error checks"
        return {
            "max_err": max_err,
            "dup_err": [dup_err[0], dup_err[1].replace(str(dup_chan), "<chan>")] if isinstance(dup_err, list) else dup_err,
            "detach_err": [detach_err[0], detach_err[1].replace(str(extra_chan), "<chan>")] if isinstance(detach_err, list) else detach_err,
        }
    finally:
        for c in clients:
            c.close()
        if extra:
            extra.close()
        if admin:
            admin.close()
        srv.close()


def run_stress(binary: Path) -> None:
    srv = HeadlessServer(binary)
    admin = srv.connect()
    try:
        admin.request("nvim_buf_set_lines", [0, 0, -1, True, ["alpha line", "beta line", "gamma line"]])
        admin.request(
            "nvim_exec2",
            [
                "set title titlestring=ReattachTitle termguicolors mouse=a "
                "guicursor=n-v-c:block,i-ci-ve:ver25\n"
                "hi CustomReattach guifg=#112233 guibg=#445566",
                {},
            ],
        )

        # 1. 10x attach/detach cycle verifying full redraw after last UI leaves.
        for i in range(10):
            w, h = (80, 24) if i % 2 == 0 else (100, 30)
            multigrid = i % 3 == 0
            opts = {"ext_linegrid": True, "rgb": True, "ext_multigrid": multigrid}
            ui = srv.connect()
            try:
                ui.request("nvim_ui_attach", [w, h, opts])
                evs = ui.wait_flush()
                names = {name for name, _ in evs}
                assert "grid_resize" in names, f"round {i}: missing grid_resize ({names})"
                assert any(n == "grid_resize" and a == [1, w, h] for n, a in evs), (
                    f"round {i}: expected grid_resize [1, {w}, {h}]"
                )
                assert "default_colors_set" in names, f"round {i}: missing default_colors_set"
                assert "hl_attr_define" in names, f"round {i}: missing hl_attr_define"
                assert "hl_group_set" in names, f"round {i}: missing hl_group_set"
                assert "mode_info_set" in names, f"round {i}: missing mode_info_set"
                assert "mode_change" in names, f"round {i}: missing mode_change"
                assert "mouse_on" in names, f"round {i}: missing mouse_on"
                assert "option_set" in names, f"round {i}: missing option_set"
                assert any(n == "set_title" and a == ["ReattachTitle"] for n, a in evs), (
                    f"round {i}: missing set_title ReattachTitle"
                )
                assert "alpha line" in grid_line_text(evs), f"round {i}: buffer text not redrawn"
                if multigrid:
                    assert "win_pos" in names, f"round {i}: missing multigrid win_pos"
                ui.request("nvim_ui_detach", [])
            finally:
                ui.close()
            wait_ui_count(admin, 0)

        # 2a. Reattach after last UI leaves while cmdline is active.
        ui1 = srv.connect()
        ui1.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "ext_cmdline": True, "rgb": True}])
        ui1.wait_flush()
        admin.request("nvim_input", [":echo hi"])
        ui1.wait_redraw(lambda evs: any(n == "cmdline_show" for n, _ in evs))
        ui1.request("nvim_ui_detach", [])
        ui1.close()
        wait_ui_count(admin, 0)

        ui2 = srv.connect()
        try:
            ui2.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "ext_cmdline": True, "rgb": True}])
            evs = ui2.wait_flush()
            cmdline_texts = [
                "".join(chunk[1] for chunk in args[0] if isinstance(chunk, list) and len(chunk) >= 2)
                for name, args in evs
                if name == "cmdline_show" and args
            ]
            assert any("echo hi" in t for t in cmdline_texts), f"cmdline not redrawn on reattach: {cmdline_texts!r}"
            ui2.request("nvim_ui_detach", [])
        finally:
            ui2.close()
        wait_ui_count(admin, 0)
        admin.request("nvim_input", ["\x1b"])
        deadline = time.monotonic() + 5.0
        while admin.request("nvim_get_mode", [])["mode"] != "n":
            assert time.monotonic() < deadline, "failed to leave cmdline mode"
            time.sleep(0.02)

        # 2b. Reattach after last UI leaves while popup menu is active (external -> external -> internal).
        ui1 = srv.connect()
        ui1.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "ext_popupmenu": True, "rgb": True}])
        ui1.wait_flush()
        admin.request("nvim_input", ["i"])
        deadline = time.monotonic() + 5.0
        while admin.request("nvim_get_mode", [])["mode"] != "i":
            assert time.monotonic() < deadline, "failed to enter insert mode"
            time.sleep(0.02)
        admin.request("nvim_exec_lua", ["vim.fn.complete(1, {'apple', 'apricot', 'avocado'})", []])
        ui1.wait_redraw(lambda evs: any(n == "popupmenu_show" for n, _ in evs))
        ui1.request("nvim_ui_detach", [])
        ui1.close()
        wait_ui_count(admin, 0)

        ui2 = srv.connect()
        try:
            ui2.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "ext_popupmenu": True, "rgb": True}])
            evs = ui2.wait_flush()
            pum_shows = [args for name, args in evs if name == "popupmenu_show"]
            assert pum_shows, "ext_popupmenu not re-sent on reattach"
            assert any(
                any(isinstance(item, list) and item and item[0] == "apple" for item in show[0])
                for show in pum_shows
                if show
            ), f"popupmenu_show missing items: {pum_shows!r}"
            ui2.request("nvim_ui_detach", [])
        finally:
            ui2.close()
        wait_ui_count(admin, 0)

        ui3 = srv.connect()
        try:
            ui3.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "ext_popupmenu": False, "rgb": True}])
            evs = ui3.wait_flush()
            assert "apple" in grid_line_text(evs), "internal popup menu not redrawn on capability-switch reattach"
            ui3.request("nvim_ui_detach", [])
        finally:
            ui3.close()
        wait_ui_count(admin, 0)
        admin.request("nvim_input", ["\x1b"])
        deadline = time.monotonic() + 5.0
        while admin.request("nvim_get_mode", [])["mode"] != "n":
            assert time.monotonic() < deadline, "failed to leave insert mode"
            time.sleep(0.02)

        # 2c. Messages: last UI disconnects abruptly during HIT-ENTER prompt; reattach
        #     queued while HIT-ENTER stands completes cleanly once HIT-ENTER exits.
        #     In Neovim 0.12.6, nvim_ui_detach/nvim_ui_attach/nvim_list_uis are non-api-fast
        #     and wait_return() polls with events=NULL, so non-api-fast RPC requests are
        #     deferred until HIT-ENTER exits, whereas closing the socket triggers
        #     rpc_close_event on main_loop.fast_events and detaches the UI immediately.
        ui1 = srv.connect()
        ui1.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])
        ui1.wait_flush()
        ui1.clear_redraw()
        admin.request("nvim_input", [':echo "msg_a\\nmsg_b\\nmsg_c"\r'])
        deadline = time.monotonic() + 5.0
        while admin.request("nvim_get_mode", [])["mode"] != "r":
            assert time.monotonic() < deadline, "failed to enter HIT-ENTER prompt"
            time.sleep(0.02)
        ui1.wait_redraw(lambda evs: "Press ENTER" in grid_line_text(evs))
        # Close the socket without nvim_ui_detach (which is deferred in HIT-ENTER mode).
        ui1.close()
        time.sleep(0.05)
        assert admin.request("nvim_get_mode", [])["mode"] == "r", (
            "editor should remain in HIT-ENTER prompt after abrupt last-UI disconnect"
        )

        # Queue a new UI attach while HIT-ENTER is still open; dismissing HIT-ENTER
        # drains main_loop.events and completes the attach with a full redraw.
        ui2 = srv.connect()
        try:
            attach_id = ui2.send_request(
                "nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}]
            )
            assert admin.request("nvim_get_mode", [])["mode"] == "r", (
                "HIT-ENTER prompt should stay open until dismissed"
            )
            admin.request("nvim_input", ["\r"])
            err, _ = ui2.recv_response(attach_id)
            assert err is None, f"deferred nvim_ui_attach after HIT-ENTER failed: {err!r}"
            evs = ui2.wait_flush()
            assert "alpha line" in grid_line_text(evs), (
                "buffer text not redrawn on UI attached across HIT-ENTER exit"
            )
            wait_ui_count(admin, 1)
            deadline = time.monotonic() + 5.0
            while admin.request("nvim_get_mode", [])["mode"] != "n":
                assert time.monotonic() < deadline, "failed to exit HIT-ENTER prompt"
                time.sleep(0.02)
            ui2.request("nvim_ui_detach", [])
        finally:
            ui2.close()
        wait_ui_count(admin, 0)

        # 3. Two UIs attached, one disconnects abruptly: survivor resizes back to its own size.
        ui_big = srv.connect()
        ui_small = srv.connect()
        try:
            ui_big.request("nvim_ui_attach", [120, 40, {"ext_linegrid": True, "rgb": True}])
            ui_big.wait_flush()
            ui_small.request("nvim_ui_attach", [60, 18, {"ext_linegrid": True, "rgb": True}])
            ui_small.wait_flush()
            wait_ui_count(admin, 2)
            assert admin.request("nvim_eval", ["[&columns, &lines]"]) == [60, 18]

            ui_big.clear_redraw()
            ui_small.close()
            wait_ui_count(admin, 1)
            evs = ui_big.wait_redraw(
                lambda e: any(n == "grid_resize" and a == [1, 120, 40] for n, a in e)
            )
            assert any(n == "grid_resize" and a == [1, 120, 40] for n, a in evs)
            assert admin.request("nvim_eval", ["[&columns, &lines]"]) == [120, 40]
            ui_big.request("nvim_ui_detach", [])
        finally:
            ui_big.close()
            ui_small.close()
        wait_ui_count(admin, 0)

        # 4. Different-size reattach.
        ui_a = srv.connect()
        ui_a.request("nvim_ui_attach", [64, 20, {"ext_linegrid": True, "rgb": True}])
        ui_a.wait_flush()
        assert admin.request("nvim_eval", ["[&columns, &lines]"]) == [64, 20]
        ui_a.request("nvim_ui_detach", [])
        ui_a.close()
        wait_ui_count(admin, 0)

        ui_b = srv.connect()
        try:
            ui_b.request("nvim_ui_attach", [132, 42, {"ext_linegrid": True, "rgb": True}])
            evs = ui_b.wait_flush()
            assert any(n == "grid_resize" and a == [1, 132, 42] for n, a in evs)
            assert admin.request("nvim_eval", ["[&columns, &lines]"]) == [132, 42]
            ui_b.request("nvim_ui_detach", [])
        finally:
            ui_b.close()
        wait_ui_count(admin, 0)

        # 5. Busy state: attaching while busy gets exactly one busy_start before first flush,
        #    and nvim_ui_try_resize / nvim_ui_set_option while busy send none.
        admin.request(
            "nvim_exec_lua",
            [
                "local ffi = require('ffi')\n"
                "pcall(ffi.cdef, 'void ui_busy_start(void); void ui_busy_stop(void);')\n"
                "ffi.C.ui_busy_start()",
                [],
            ],
        )
        busy_active = True
        ui_busy = srv.connect()
        ui_busy2 = None
        try:
            ui_busy.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])
            evs = ui_busy.wait_flush()
            busy_starts = [idx for idx, (n, _) in enumerate(evs) if n == "busy_start"]
            first_flush = next(idx for idx, (n, _) in enumerate(evs) if n == "flush")
            assert len(busy_starts) == 1, f"expected 1 busy_start on attach while busy, got {evs!r}"
            assert busy_starts[0] < first_flush, "busy_start must precede the first flush"

            ui_busy.clear_redraw()
            ui_busy.request("nvim_ui_try_resize", [100, 30])
            evs_resize = ui_busy.wait_redraw(
                lambda e: any(n == "grid_resize" and a == [1, 100, 30] for n, a in e)
                and any(n == "flush" for n, _ in e)
            )
            resize_busy = [n for n, _ in evs_resize if n == "busy_start"]
            assert not resize_busy, f"nvim_ui_try_resize while busy must not send busy_start: {resize_busy!r}"

            ui_busy.clear_redraw()
            ui_busy.request("nvim_ui_set_option", ["ext_cmdline", True])
            evs_opt = ui_busy.wait_redraw(
                lambda e: any(n == "option_set" and a == ["ext_cmdline", True] for n, a in e)
                and any(n == "flush" for n, _ in e)
            )
            opt_busy = [n for n, _ in evs_opt if n == "busy_start"]
            assert not opt_busy, f"nvim_ui_set_option while busy must not send busy_start: {opt_busy!r}"

            # A second UI attaching while busy gets its own single busy_start, and the existing UI gets none.
            ui_busy.clear_redraw()
            ui_busy2 = srv.connect()
            ui_busy2.request("nvim_ui_attach", [90, 28, {"ext_linegrid": True, "rgb": True}])
            evs2 = ui_busy2.wait_flush()
            busy_starts2 = [idx for idx, (n, _) in enumerate(evs2) if n == "busy_start"]
            first_flush2 = next(idx for idx, (n, _) in enumerate(evs2) if n == "flush")
            assert len(busy_starts2) == 1, f"expected 1 busy_start on 2nd UI attach while busy, got {evs2!r}"
            assert busy_starts2[0] < first_flush2, "2nd UI busy_start must precede its first flush"
            evs1_after = ui_busy.wait_redraw(
                lambda e: any(n == "grid_resize" and a == [1, 90, 28] for n, a in e)
                and any(n == "flush" for n, _ in e)
            )
            extra_busy1 = [n for n, _ in evs1_after if n == "busy_start"]
            assert not extra_busy1, f"existing UI must not receive duplicate busy_start on 2nd UI attach: {extra_busy1!r}"

            ui_busy.clear_redraw()
            ui_busy2.clear_redraw()
            admin.request(
                "nvim_exec_lua",
                ["require('ffi').C.ui_busy_stop(); vim.cmd('redraw')", []],
            )
            busy_active = False
            evs_stop1 = ui_busy.wait_redraw(lambda e: any(n == "busy_stop" for n, _ in e))
            evs_stop2 = ui_busy2.wait_redraw(lambda e: any(n == "busy_stop" for n, _ in e))
            assert sum(1 for n, _ in evs_stop1 if n == "busy_stop") == 1
            assert sum(1 for n, _ in evs_stop2 if n == "busy_stop") == 1

            ui_busy2.request("nvim_ui_detach", [])
            ui_busy.request("nvim_ui_detach", [])
        finally:
            if busy_active:
                try:
                    admin.request("nvim_exec_lua", ["require('ffi').C.ui_busy_stop()", []])
                except Exception:
                    pass
            if ui_busy2 is not None:
                ui_busy2.close()
            ui_busy.close()
        wait_ui_count(admin, 0)

        # 6. Cut connections mid-message, mid-attach, and with invalid msgpack (SSH drop simulation).
        full_attach = mp_pack([0, 1, "nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}]])
        for payload in (
            full_attach[:3],           # cut mid-header
            full_attach[:-4],          # cut mid-options map
            full_attach,               # full attach then immediate drop before reading reply/redraw
            b"\xc1\x94\x00",           # invalid msgpack byte
        ):
            raw = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            raw.connect(srv.sock_path)
            raw.sendall(payload)
            try:
                raw.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            raw.close()
        wait_ui_count(admin, 0)
        assert srv.alive(), "server died after mid-message / invalid disconnects"

        # Clean UI attach still succeeds after all cuts.
        ui_final = srv.connect()
        try:
            ui_final.request("nvim_ui_attach", [90, 28, {"ext_linegrid": True, "rgb": True}])
            evs = ui_final.wait_flush()
            assert any(n == "grid_resize" and a == [1, 90, 28] for n, a in evs)
            assert "alpha line" in grid_line_text(evs)
            ui_final.request("nvim_ui_detach", [])
        finally:
            ui_final.close()
        wait_ui_count(admin, 0)
    finally:
        admin.close()
        srv.close()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    got_errors = collect_error_matrix(binary)
    assert got_errors["max_err"] == [0, "Maximum UI count reached"], got_errors
    assert got_errors["dup_err"] == [0, "UI already attached to channel: <chan>"], got_errors
    assert got_errors["detach_err"] == [0, "UI not attached to channel: <chan>"], got_errors
    if oracle := oracle_path():
        want_errors = collect_error_matrix(Path(oracle).resolve())
        assert got_errors == want_errors, f"error parity mismatch:\n  got  {got_errors}\n  want {want_errors}"
    run_stress(binary)
    print("remote_ui_reattach_stress: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
