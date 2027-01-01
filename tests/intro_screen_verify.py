#!/usr/bin/env python3
"""rvim intro screen (`rvim` with no file): rvim's own text in the intro region, compared with an
explicit expectation (--clean and a user init.lua); the rest of the screen and the
narrow-window rule match official nvim; plugin-facing identity (has('nvim'), v:version, API
version, :version) is unchanged."""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import oracle_path

ROOT = Path(__file__).resolve().parents[1]
CAPTURE = ROOT / "tests/screen/intro_capture.lua"
EXPECTED = [
    re.compile(r"RVIM (v\d+\.\d+\.\d+\S*|[0-9a-f]{7,}|dev)"),
    "─" * 44,
    "Neovim 0.12 compatible, with a Rust core",
    "Config: init.lua, as in Neovim",
    "─" * 44,
    "type  :help rvim<Enter>     for rvim notes",
    "type  :help nvim<Enter>     if you are new!",
    "type  :q<Enter>             to exit",
    "type  :help<Enter>          for help",
    "─" * 44,
    "type  :help news<Enter>     for v0.12 notes",
    "─" * 44,
    "Help poor children in Uganda!",
    "type  :help Kuwasha<Enter>  for information",
]
NVIM_ONLY = ("NVIM v", "Nvim is open source", ":checkhealth<Enter>", "│ ╲ ││")


def fail(msg: str) -> None:
    print(f"FAIL: {msg}")
    sys.exit(1)


def binary() -> Path:
    for cand in [os.environ.get("RVIM_BIN"), "build/reovim/bin/nvim", "build/reovim-verify/bin/nvim"]:
        if cand and (ROOT / cand).is_file():
            return (ROOT / cand).resolve()
    fail("no rvi binary (set RVIM_BIN)")
    raise AssertionError


def official() -> Path:
    found = oracle_path()
    if not found:
        fail("official nvim not on PATH (needed for the non-intro screen comparison)")
    return Path(found).resolve()


def capture(host: Path, target: Path, cols: int, rows: int, mode: str, env: dict) -> list[str]:
    out = subprocess.run([str(host), "--clean", "--headless", "-l", str(CAPTURE), str(target),
                          str(cols), str(rows), mode],
                         env=env, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
    lines = out.stdout.splitlines()
    if len(lines) != rows:
        fail(f"capture of {target.name} {cols}x{rows} {mode}: {len(lines)} rows\n{out.stdout}{out.stderr}")
    return lines


def intro_rows(screen: list[str]) -> list[str]:
    return [l.lstrip("~").strip() for l in screen if l.lstrip("~").strip() and not l.startswith("[No Name]")]


def check_expected(screen: list[str], label: str) -> None:
    got = intro_rows(screen)
    if len(got) != len(EXPECTED):
        fail(f"{label}: intro has {len(got)} rows, want {len(EXPECTED)}:\n" + "\n".join(screen))
    for g, want in zip(got, EXPECTED):
        ok = want.fullmatch(g) if isinstance(want, re.Pattern) else g == want
        if not ok:
            fail(f"{label}: intro row {g!r} != {want if isinstance(want, str) else want.pattern!r}")
    for bad in NVIM_ONLY:
        if any(bad in l for l in screen):
            fail(f"{label}: Neovim intro text {bad!r} still shown")


def main() -> None:
    rvi, nvim = binary(), official()
    rt = ROOT / "runtime"
    with tempfile.TemporaryDirectory() as td:
        base = dict(os.environ)
        base["VIMRUNTIME"] = str(rt)
        cfg = Path(td) / "config"
        (cfg / "rvim").mkdir(parents=True)
        (cfg / "rvim/init.lua").write_text('vim.g.intro_config_ok = 1\n')
        config_env = base | {"XDG_CONFIG_HOME": str(cfg), "XDG_DATA_HOME": str(Path(td) / "data"),
                            "XDG_STATE_HOME": str(Path(td) / "state"), "XDG_CACHE_HOME": str(Path(td) / "cache")}
        lua = capture(rvi, rvi, 80, 24, "clean", base)
        check_expected(lua, "Lua --clean 80x24")
        config = capture(rvi, rvi, 80, 24, "config", config_env)
        check_expected(config, "init.lua 80x24")
        off_env = {k: v for k, v in os.environ.items() if k not in ("VIMRUNTIME", "NVIM_APPNAME")}
        ref = capture(nvim, nvim, 80, 24, "clean", off_env)
        if not any(l.strip("~ ").startswith("NVIM v") for l in ref):
            fail("harness: official nvim intro not captured")
        # Outside the intro text every row matches nvim (tildes, statusline, command line).
        for i, (a, b) in enumerate(zip(lua, ref)):
            if not intro_rows([a]) and not intro_rows([b]) and a != b:
                fail(f"non-intro row {i} differs: rvi {a!r} vs nvim {b!r}")
        # Narrow window: both hide the intro (columns < 50).
        for target, env in ((rvi, base), (nvim, off_env)):
            narrow = capture(target, target, 40, 24, "clean", env)
            if intro_rows(narrow):
                fail(f"{target}: intro shown at 40 columns:\n" + "\n".join(narrow))
        expr = "echo has('nvim') v:version api_info().version.major api_info().version.minor"
        def ident(target: Path, env: dict) -> list[str]:
            r = subprocess.run([str(target), "--clean", "--headless", "-c", expr, "-c",
                                "echo matchstr(execute('version'), 'NVIM v[0-9.]*')", "-c", "qa!"],
                               env=env, capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL)
            return (r.stdout + r.stderr).split()
        mine, theirs = ident(rvi, base), ident(nvim, off_env)
        if mine[:4] != theirs[:4] or mine[4:5] != ["NVIM"] or not mine[5].startswith("v0.12"):
            fail(f"plugin-facing identity changed: rvi {mine} vs nvim {theirs}")
    print("OK: rvim intro (--clean + init.lua 80x24), non-intro rows == nvim, narrow hides intro, identity unchanged")


if __name__ == "__main__":
    main()
