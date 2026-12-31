#!/usr/bin/env python3
"""TUI: the colour of the truecolor probe is not left on the text.

In a terminal not known to have truecolor the server sets the background colour 1,2,3 with
`nvim_ui_send()` and asks the terminal for it. After `:restart` that comes before the first and only
paint, whose text then kept the colour: the TUI has to forget which attributes are set when raw text
goes out. nvim 0.12.6 paints a second time.

Usage: tui_probe_colour_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import re
import select
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path
from ui_client_reconnect_parity import Tui

ROOT = Path(__file__).resolve().parents[1]
PROBE = b"\x1b[48;2;1;2;3m"


class Recorded(Tui):
    def __init__(self, binary: Path, env: dict[str, str]) -> None:
        super().__init__(binary, env)
        self.seen = b""

    def pump(self, seconds: float) -> None:
        deadline = time.time() + seconds
        while (left := deadline - time.time()) > 0:
            if select.select([self.fd], [], [], left)[0]:
                try:
                    self.seen += os.read(self.fd, 65536)
                except OSError:
                    time.sleep(max(0.0, deadline - time.time()))
                    return

    def painted_after_probe(self, text: bytes) -> bytes:
        """What went out between the probe and the last `text`."""
        for _ in range(200):
            self.pump(0.1)
            after = self.seen.rpartition(PROBE)
            if after[1] and text in after[2]:
                self.pump(0.5)
                return self.seen.rpartition(PROBE)[2].rpartition(text)[0]
        raise AssertionError(f"no {text!r} after the probe: {self.seen[-600:]!r}")


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    for editor in (Path(oracle_path()), binary):
        with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
            env = editor_env(editor, Path(tmp).resolve(), TERM="xterm-256color")
            env.pop("COLORTERM", None)
            tui = Recorded(editor, env)
            try:
                tui.pump(1.0)
                os.write(tui.fd, b":restart lua vim.api.nvim_buf_set_lines(0, 0, -1, false, {'Zebra'})\r")
                before = tui.painted_after_probe(b"Zebra")
                assert re.search(rb"\x1b\[0?m", before), f"{editor}: the text has the colour of the probe: {before!r}"
                assert tui.quit() == 0
            finally:
                tui.program.close()
    print("tui_probe_colour_parity: ok")


if __name__ == "__main__":
    main()
