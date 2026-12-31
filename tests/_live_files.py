"""An editor with a configuration, and files that others change. For the tests of `docs/notes/v051-live-files.md`."""
# make-test: skip import-only helper exercised by the live_files tests

from __future__ import annotations

import queue
import shutil
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env
from embed_input_flush_parity import EmbedSession

# What a case that fails can raise.
PROBLEMS = (AssertionError, TimeoutError, RuntimeError, ConnectionError, queue.Empty)

# Without a configuration (`-u NONE`, `--clean`) the editor leaves the files to :checktime, as nvim does.
CONFIG = "vim.g.mapleader = ' '\nvim.o.hidden = true\n"


class Editor:
    """One embedded editor with a screen, whose files and folders are in `home`."""

    running: list[Editor] = []

    def __init__(self, binary: Path, home: Path, *files: Path, config: str = CONFIG, options: tuple[str, ...] = ()):
        self.home = home
        init = home / "test-init.lua"
        init.write_text(config, encoding="utf-8")
        start = options or ("-u", str(init))
        command = [str(binary), *start, "-i", "NONE", "--embed", *map(str, files)]
        env = editor_env(binary, home, XDG_STATE_HOME=str(home / "state"), GIT_CONFIG_GLOBAL="/dev/null")
        self.session = EmbedSession(command, env)
        self.running.append(self)
        self.session.attach_ui(80, 24, {"rgb": True, "ext_linegrid": True})

    def lua(self, code: str, *args, timeout: float = 15.0):
        try:
            return self.session.request("nvim_exec_lua", [code, list(args)], timeout)
        except queue.Empty:
            mode = self.session.request("nvim_get_mode", [])
            raise TimeoutError(f"no answer to {code[:80]!r}, the editor is in {mode}") from None

    def input(self, keys: str) -> None:
        self.session.request("nvim_input", [keys])

    def wait(self, condition: str, *args, timeout: float = 5.0) -> float | None:
        """Milliseconds until the Lua expression is true, or None when it does not get so."""
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            if self.lua(f"return ({condition}) and true or false", *args):
                return (time.monotonic() - start) * 1000
            time.sleep(0.004)
        return None

    def text(self, buf: int = 0) -> list[str]:
        return self.lua("return vim.api.nvim_buf_get_lines(..., 0, -1, true)", buf)

    def screen(self) -> str:
        return self.lua(
            """vim.cmd('redraw')
            local rows = {}
            for row = 1, vim.o.lines do
              local cells = {}
              for col = 1, vim.o.columns do cells[col] = vim.fn.screenstring(row, col) end
              rows[row] = table.concat(cells)
            end
            return table.concat(rows, '\\n')"""
        )

    def close(self) -> None:
        if self in self.running:
            self.running.remove(self)
            self.session.close()

    @classmethod
    def close_all(cls) -> None:
        """Those that a case left when it failed."""
        for editor in cls.running[:]:
            editor.close()


class Folder:
    """A temporary folder that is gone at the end, with its true name."""

    def __enter__(self) -> Path:
        self.path = Path(tempfile.mkdtemp(prefix="live-files-")).resolve()
        return self.path

    def __exit__(self, *_) -> None:
        shutil.rmtree(self.path, ignore_errors=True)


def replace(path: Path, content: bytes) -> None:
    """As editors and agents do it: a new file takes the place of the old one."""
    other = path.with_name(path.name + ".new~")
    other.write_bytes(content)
    other.replace(path)
