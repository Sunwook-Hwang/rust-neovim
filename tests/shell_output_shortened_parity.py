#!/usr/bin/env python3
"""What `:!cmd` and `:w !cmd` show of a long output.

From 10 KB on nvim shows the first pieces, "..." and the last 5120 bytes. A piece is one read of at
most 4096 bytes: what is shown of it depends on that size, also for a character at its border. The
messages of a headless editor are compared, without the moving dots, whose number is a matter of time,
and the events that a UI with ext_messages gets for them: their kinds, how they go on, their texts.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SIZES = (1, 4095, 4096, 4097, 5000, 8191, 8192, 8193, 9999, 10239, 10240, 10241, 12287, 12288, 12289, 13500, 17000, 20000, 70000, 300000)
DOTS = re.compile(rb"\r[. ]{3}(?=\r)")


def numbered(size: int, step: str) -> bytes:
    """Text in which every place can be told from the others."""
    return "".join(step.format(i) for i in range(size // len(step.format(0).encode()) + 1)).encode()[:size]


def files() -> dict[str, bytes]:
    texts = {}
    for size in SIZES:
        texts[f"line{size}"] = numbered(size, "{:07d} ")
        texts[f"lines{size}"] = numbered(size, "{:07d} is a line\n")
    for shift in range(4):
        texts[f"wide{shift}"] = b"x" * shift + numbered(16002, "{:04d}가나") + b"\n"
        texts[f"four{shift}"] = b"x" * shift + numbered(12000, "{:04d}\U0001f600") + b"\n"
        texts[f"marks{shift}"] = b"x" * shift + numbered(9000, "{:03d}e\u0301") + b"\n"
        texts[f"broken{shift}"] = b"x" * shift + b"abc\xe0\xa4\xff\xc3" * 1800
        texts[f"zero{shift}"] = b"x" * shift + b"abc\0de\r\n\x1b" * 1500
    return texts


EVENTS = r"""
local out = assert(io.open('events', 'w'))
vim.ui_attach(vim.api.nvim_create_namespace('t'), { ext_messages = true }, function(event, kind, content, _, _, append)
  if event ~= 'msg_show' then return end
  local text = ''
  for _, part in ipairs(content) do text = text .. part[2] end
  if kind == 'echo' then out:write(text, '\n') elseif not text:find('^[%s.]+$') then
    out:write(('%s %s %d %s\n'):format(kind, append, #text, vim.fn.strtrans(text:sub(1, 9) .. '|' .. text:sub(-9)))) end
end)
"""


def shown(binary: str, commands: dict[str, str], events: bool = False) -> dict[str, bytes]:
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve()
        for name, text in files().items():
            (home / name).write_bytes(text)
        (home / "e.lua").write_text(EVENTS)
        script = ["set nomore shell=/bin/sh noswapfile", *(["luafile e.lua"] if events else [])]
        for name, command in commands.items():
            script += [f"echo '<{name}>'", command]
        (home / "s.vim").write_text("\n".join([*script, "echo '<end>'", "qa!"]) + "\n")
        run = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.vim"],
            env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=600,
        )
        got = (home / "events").read_bytes() if events else run.stdout + run.stderr
    parts = re.split(rb"<(\w+)>", got)
    return {name.decode(): DOTS.sub(b"", text) for name, text in zip(parts[1::2], parts[2::2])}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    binary = str(Path(parser.parse_args().binary).absolute())
    commands = {name: f"!cat {name}" for name in files()}
    commands |= {f"err_{name}": f"!cat {name} >&2" for name in ("line9999", "line12288", "line70000", "wide1", "lines13500")}
    for temp in ("", "no"):
        commands |= {f"{temp}temp_{name}": f"set {temp}shelltemp | silent edit {name} | %w !cat" for name in ("line12288", "lines20000", "wide2")}
        commands[f"{temp}temp_cat"] = f"set {temp}shelltemp | !cat line17000"
    commands["numbers"] = "!seq 1 100000"
    commands["pieces"] = "!head -c 5000 line70000; sleep 0.3; tail -c 5000 line70000; sleep 0.3; cat line20000"
    commands["both"] = "!cat line5000; sleep 0.3; cat line5000 >&2; sleep 0.3; cat lines12289"
    ours, theirs = shown(binary, commands), shown(str(oracle_path()), commands)
    # With ext_messages nvim itself waits for a key behind `:w !cmd`.
    told = {name: command for name, command in commands.items() if "%w" not in command}
    for of, editor in ((ours, binary), (theirs, str(oracle_path()))):
        of |= {f"events_{name}": text for name, text in shown(editor, told, events=True).items()}
    commands |= {f"events_{name}": command for name, command in told.items()}
    failed = [name for name in [*commands, "end"] if name not in theirs or ours.get(name) != theirs[name]]
    for name in failed[:10]:
        ends = [f"{len(x)} bytes, dots at {x.find(b'...')}: {x[:30]!r}" for x in (theirs.get(name, b""), ours.get(name, b""))]
        print(f"FAIL {name}\n  nvim {ends[0]}\n  rvim {ends[1]}")
    print(f"{len(commands)} commands, {len(failed)} differ")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
