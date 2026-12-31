#!/usr/bin/env python3
"""The first `:e` / `:terminal` under a directory with `.editorconfig` costs no extra latency in `--clean`.

v0.3.3 moved the builtin plugins behind lazy stubs (#1075). The `nvim.editorconfig` stub booted every
builtin plugin on the first BufRead/BufFilePost under any `.editorconfig`, so the first command after
startup took about 13 ms longer with a UI attached (`:terminal` too: Neovim applies `.editorconfig` to
the new `term://` buffer at BufFilePost, before its `buftype` is set).

Checks, all in `--clean`:
1. First-command cost: `:e` / `:terminal` with `.editorconfig` cost no more than without it
   (retired instructions around the command, macOS).
2. Applied options and `b:editorconfig` match official `nvim --clean` (when `nvim` is installed),
   including `trim_trailing_whitespace` / `insert_final_newline` on `:w`, a `[*.md]` section,
   `unset`, an invalid value, `b:`/`g:editorconfig = v:false`, and a terminal buffer.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402
from _editor_env import oracle_path
from _work_meter import LUA_WORK, available

EDITORCONFIG = """root = true

[*]
indent_style = space
indent_size = 3
max_line_length = 90
trim_trailing_whitespace = true
insert_final_newline = true
end_of_line = lf
charset = utf-8

[*.md]
indent_style = tab
tab_width = 5
max_line_length = off
spelling_language = en-US
insert_final_newline = unset

[bad.txt]
indent_size = nope
"""
OPTS = ["expandtab", "shiftwidth", "softtabstop", "tabstop", "textwidth", "fixendofline",
        "fileformat", "fileencoding", "bomb", "spelllang"]


def run(binary: Path, cwd: Path, env: dict[str, str], cmds: list[str]) -> str:
    args = [str(binary), "--clean", "--headless", "-i", "NONE"]
    for c in cmds:
        args += ["-c", c]
    proc = subprocess.run([*args, "-c", "qa!"], cwd=cwd, env=env, capture_output=True, text=True,
                          timeout=60, stdin=subprocess.DEVNULL)
    assert proc.returncode == 0, f"{args}: rc={proc.returncode}\n{proc.stderr}"
    return proc.stderr


def dump(out: Path) -> str:
    fields = ", ".join(f"'{o}': &l:{o}" for o in OPTS)
    return (f"call writefile([json_encode({{{fields}, 'bt': &buftype, "
            f"'ec': get(b:, 'editorconfig', 'NONE')}})], '{out}')")


def state(binary: Path, cwd: Path, env: dict[str, str], open_cmd: str, out: Path, pre=()) -> dict:
    run(binary, cwd, env, [*pre, open_cmd, dump(out)])
    return json.loads(out.read_text())


def first_cmd_work(binary: Path, cwd: Path, env: dict[str, str], cmd: str, out: Path, n: int = 3) -> float:
    """Millions of instructions of the first `cmd`, the least of `n` new editors."""
    meter = out.with_suffix(".lua")
    meter.write_text(LUA_WORK, encoding="utf-8")
    samples = []
    for _ in range(n):
        run(binary, cwd, env, [
            f"luafile {meter}",
            f"let g:t = v:lua.work() | {cmd} | let g:work = v:lua.work() - g:t",
            f"call writefile([string(g:work)], '{out}')",
        ])
        samples.append(float(out.read_text()))
    return min(samples)


def main() -> int:
    binary = resolve_binary(sys.argv)
    official = oracle_path()
    with tempfile.TemporaryDirectory(prefix="rvi-ec-first-") as td:
        base = Path(td)
        runtime = merged_runtime(base)
        env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "NVIM_APPNAME", "VIMRUNTIME")}
        env.update(XDG_CONFIG_HOME=str(base / "cfg"), XDG_DATA_HOME=str(base / "data"),
                   XDG_STATE_HOME=str(base / "state"), XDG_CACHE_HOME=str(base / "cache"),
                   SHELL="/bin/sh")
        env_rvi = {**env, "VIMRUNTIME": str(runtime)}
        ec, plain = base / "ec", base / "plain"
        for d in (ec, plain):
            d.mkdir()
            (d / "sample.lua").write_text("local x = 1  \nreturn x", encoding="utf-8")
        (ec / ".editorconfig").write_text(EDITORCONFIG, encoding="utf-8")
        (ec / "notes.md").write_text("# T\n", encoding="utf-8")
        (ec / "bad.txt").write_text("x\n", encoding="utf-8")
        out = base / "out.json"

        # 1. First-command cost: .editorconfig present vs absent, same binary.
        for cmd in ("e sample.lua", "terminal") if available() else ():
            with_ec = first_cmd_work(binary, ec, env_rvi, cmd, base / "work.txt")
            without = first_cmd_work(binary, plain, env_rvi, cmd, base / "work.txt")
            assert with_ec <= without * 1.15, (
                f"first `{cmd}` with .editorconfig {with_ec:.1f}M vs without {without:.1f}M")
            print(f"first `{cmd}`: with .editorconfig {with_ec:.1f}M, without {without:.1f}M")

        # 2. Behaviour parity with official nvim --clean.
        cases = [
            ("lua", "e sample.lua", ()),
            ("md", "e notes.md", ()),
            ("bad", "e bad.txt", ()),
            ("b_off", "e sample.lua", ("autocmd BufReadPre * let b:editorconfig = v:false",)),
            ("g_off", "e sample.lua", ("let g:editorconfig = v:false",)),
            ("term", "terminal", ()),
        ]
        got = {name: state(binary, ec, env_rvi, cmd, out, pre) for name, cmd, pre in cases}
        assert got["lua"]["expandtab"] and got["lua"]["shiftwidth"] == 3 and got["lua"]["textwidth"] == 90, got
        run(binary, ec, env_rvi, ["e sample.lua", "w"])
        written = (ec / "sample.lua").read_bytes()
        assert written == b"local x = 1\nreturn x\n", written
        if official:
            (ec / "sample.lua").write_text("local x = 1  \nreturn x", encoding="utf-8")
            want = {name: state(Path(official), ec, env, cmd, out, pre) for name, cmd, pre in cases}
            for name in want:
                assert got[name] == want[name], f"{name}: rvi {got[name]} != nvim {want[name]}"
            run(Path(official), ec, env, ["e sample.lua", "w"])
            assert (ec / "sample.lua").read_bytes() == written, (ec / "sample.lua").read_bytes()
    print("editorconfig first command: no extra latency, nvim parity")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
