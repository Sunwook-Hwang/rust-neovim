#!/usr/bin/env python3
"""TUI: `:restart` and `:connect` move the running TUI to another server.

Both crashed the TUI process (SIGSEGV): it connected to the new server without a
libuv connect request. After either one the TUI must still draw, name its terminal
to the new server and exit with status 0, as nvim 0.12.6 does; also after CTRL-Z.

Usage: ui_client_reconnect_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import select
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _pty_process import PtyProcess

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
TERM = "xterm-256color"


class Tui:
    def __init__(self, binary: Path, env: dict[str, str]) -> None:
        self.program = PtyProcess([binary, "--clean", "-n"], env)
        self.fd = self.program.fd

    def pump(self, seconds: float) -> None:
        """Read output for `seconds`, answering the terminal attribute queries."""
        deadline = time.time() + seconds
        while (left := deadline - time.time()) > 0:
            if select.select([self.fd], [], [], left)[0]:
                try:
                    data = os.read(self.fd, 65536)
                except OSError:
                    # Linux: no program has the terminal any more. The one that had it may still be ending.
                    time.sleep(max(0.0, deadline - time.time()))
                    return
                for _ in range(data.count(b"\x1b[c")):
                    os.write(self.fd, b"\x1b[?62;22c")

    def ask(self, expr: str, out: Path) -> str:
        """The value of `expr` in the server the TUI is attached to."""
        out.unlink(missing_ok=True)
        for _ in range(20):
            os.write(self.fd, f":call writefile([{expr}], '{out}')\r".encode())
            self.pump(0.5)
            if out.exists() and (text := out.read_text()):
                return text.strip()
        raise AssertionError(f"no answer for {expr}")

    def suspend(self) -> None:
        os.write(self.fd, b"\x1a")
        for _ in range(100):
            self.pump(0.1)
            pid, status = os.waitpid(self.program.proc.pid, os.WNOHANG | os.WUNTRACED)
            if pid:
                assert os.WIFSTOPPED(status), f"CTRL-Z ended the TUI: {status}"
                self.program.proc.send_signal(signal.SIGCONT)
                self.pump(1.0)
                return
        raise AssertionError("CTRL-Z did not stop the TUI")

    def quit(self) -> int:
        os.write(self.fd, b":qa!\r")
        for _ in range(200):
            self.pump(0.05)
            if (status := self.program.proc.poll()) is not None:
                return status
        raise AssertionError("the TUI did not exit")


def run(binary: Path, runtime: Path | None, case: str) -> tuple[bool, str, int]:
    """Whether the server changed, the terminal name it was told, and the exit status."""
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        base = Path(tmp).resolve()
        env = dict(os.environ, TERM=TERM, XDG_STATE_HOME=tmp)
        for name in ("VIMRUNTIME", "NVIM", "NVIM_LISTEN_ADDRESS"):
            env.pop(name, None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        server = first_server = None
        tui = Tui(binary, env)
        try:
            server_pid = tui.ask("getpid()", base / "pid")
            if case == "suspend-restart":
                tui.suspend()
            if case == "connect":
                first_server = tui.ask("v:servername", base / "name")
                address = base / "s"
                server = subprocess.Popen(
                    [str(binary), "--clean", "-n", "--headless", "--listen", str(address)], env=env
                )
                deadline = time.time() + 30
                while not address.exists():
                    assert time.time() < deadline and server.poll() is None, f"{binary}: no server at {address}"
                    time.sleep(0.05)
                os.write(tui.fd, f":connect {address}\r".encode())
            else:
                os.write(tui.fd, b":restart\r")
            tui.pump(1.0)
            moved = tui.ask("getpid()", base / "pid") != server_pid
            term = tui.ask("nvim_list_uis()[0].term_name", base / "term")
            return moved, term, tui.quit()
        except OSError as error:
            status = tui.program.proc.wait(timeout=30)
            raise AssertionError(f"{binary}: {case} ended the TUI: status {status}") from error
        finally:
            tui.program.close()
            if server is not None:
                server.kill()
                server.wait()
            if first_server and Path(first_server).exists():
                # `:connect` leaves the first server running. It is no child of this test: ask it to quit.
                subprocess.run([str(binary), "--server", first_server, "--remote-expr", "execute('qa!')"],
                               env=env, capture_output=True, timeout=30)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    for case in ("restart", "suspend-restart", "connect"):
        want = run(ORACLE, None, case)
        assert want == (True, TERM, 0), f"nvim 0.12.6 {case}: {want}"
        got = run(binary, ROOT / "runtime", case)
        assert got == want, f"{case}: {got}, nvim 0.12.6 gives {want}"
    print("ui_client_reconnect_parity: ok (matches nvim 0.12.6)")


if __name__ == "__main__":
    main()
