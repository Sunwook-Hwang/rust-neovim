"""The environment a test gives every editor it starts: rvim and the nvim oracle alike.

A test must not depend on what the machine or the build tree happens to hold. The gate's build
tree has only doc/ and lua/ in its runtime, so an editor started without VIMRUNTIME falls back to
/usr/local/share/nvim there; the clipboard provider depends on tmux, SSH and the display.
`check_test_registration.py` fails a test that starts an editor without this module.
"""
# make-test: skip import-only helper exercised by the parity tests

from __future__ import annotations

import atexit
import os
import re
import shutil
import tempfile
import threading
from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from pathlib import Path

from _nvim_oracle import oracle_path, pinned_nvim

__all__ = ["editor_env", "oracle_path", "own_home", "pinned_nvim", "runtime_for", "same_directory"]
ROOT = Path(__file__).resolve().parents[1]


def _to_one_process(send):
    """`send` (os.kill, os.killpg) for one named process only: -1 is every process of the user."""

    def checked(target: int, number: int) -> None:
        if target <= 1:
            raise ValueError(f"{send.__name__}({target}) would signal more than one process")
        send(target, number)

    checked.__name__ = send.__name__
    return checked


os.kill, os.killpg = _to_one_process(os.kill), _to_one_process(os.killpg)


def runtime_for(binary: str | Path) -> Path:
    """The runtime installed with `binary` when it is a complete one, else the repository's."""
    own = Path(binary).resolve().parent.parent / "share/nvim/runtime"
    complete = all((own / name).is_dir() for name in ("autoload", "lua", "plugin"))
    return own if complete else ROOT / "runtime"


def _scratch() -> Path:
    path = Path(tempfile.mkdtemp(prefix="editor-env-")).resolve()
    atexit.register(shutil.rmtree, path, True)
    return path


_ONE_EDITOR = threading.Lock()
_shared: Path | None = None


@contextmanager
def same_directory() -> Iterator[Path]:
    """An empty directory with the same path every time, for the runs of rvim and nvim whose results
    are compared: a home, a working directory or a file name in a result is then the same text. The
    runs take turns, so no editor sees what another one left."""
    global _shared
    with _ONE_EDITOR:
        _shared = _shared or _scratch()
        directory = _shared / "run"
        directory.mkdir()
        try:
            yield directory
        finally:
            shutil.rmtree(directory)


def _private_clipboard() -> Path:
    """A directory whose pbcopy/pbpaste keep their text in it, not in the user's clipboard."""
    directory = _scratch()
    for name, command in (("pbcopy", "cat > {}"), ("pbpaste", "cat {}")):
        tool = directory / name
        tool.write_text(f"#!/bin/sh\nexec {command.format(directory / 'text')}\n", encoding="utf-8")
        tool.chmod(0o755)
    (directory / "text").touch()
    return directory


def own_home(env: Mapping[str, str]) -> dict[str, str]:
    """`env` with a fresh HOME that also holds the config, data, state and cache directories."""
    kept = {k: v for k, v in env.items() if not k.startswith("XDG_") and k not in ("NVIM", "NVIM_LOG_FILE")}
    return kept | {"HOME": str(_scratch())}


def editor_env(binary: str | Path, home: str | Path | None = None, **extra: str) -> dict[str, str]:
    """The whole environment for one run of `binary`; nothing else is inherited.

    HOME (a fresh directory unless `home` is given) holds the config, data, state and cache
    directories. `extra` adds what the test itself needs and may replace any default.
    """
    clipboard = _private_clipboard()
    return {
        "PATH": f"{clipboard}:/usr/bin:/bin",
        "__RVIM_TEST_CLIPBOARD": str(clipboard / "screen"),
        "HOME": str(home if home is not None else _scratch()),
        "NVIM_APPNAME": "nvim",
        "VIMRUNTIME": str(runtime_for(binary)),
    } | extra


def without_time(text: str) -> str:
    """`text` with each undo time replaced: `:undo`, `:undolist` and `u` print how long ago a change
    was, or the clock time of an older one, and two editors never run at the same moment."""
    return re.sub(r"\b\d+ seconds? ago|\b\d\d:\d\d:\d\d", "<time>", text)
