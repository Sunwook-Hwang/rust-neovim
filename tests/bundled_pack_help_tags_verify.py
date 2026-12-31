#!/usr/bin/env python3
""":help finds the help of the bundled pack plugins, netrw and matchit.

promote.py and package-portable.py build the shipped runtime with
scripts/install_rvim_help.py, which wrote tags for runtime/doc only. This stages a
runtime the same way and opens pack help topics in it; nvim 0.12.6 is the reference.
Usage: bundled_pack_help_tags_verify.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from install_rvim_help import stage  # noqa: E402

ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# topic -> help file that holds it
TOPICS = {
    "netrw": "netrw.txt",
    "netrw-quickmap": "netrw.txt",
    "netrw-browse-maps": "netrw.txt",
    "g:netrw_banner": "netrw.txt",
    "matchit": "matchit.txt",
    "v_a%": "matchit.txt",
    "b:match_words": "matchit.txt",
    "rvim": "rvim.txt",
    "help": "helphelp.txt",
    "quickfix": "quickfix.txt",
    "no-such-help-topic-509": "Vim(help):E149: No help for no-such-help-topic-509",
}

SCRIPT = r"""
let s:out = []
for s:topic in {topics}
  try
    " noautocmd: a bare debug binary has no treesitter parsers for ftplugin/help.lua.
    exe 'noautocmd help ' . s:topic
    call add(s:out, s:topic . ' => ' . expand('%:t') . ' ' . &buftype)
    helpclose
  catch
    call add(s:out, s:topic . ' => ' . v:exception)
  endtry
endfor
call writefile(s:out, '{out}')
qa!
"""


def run(binary: Path, tmp: Path, runtime: Path | None) -> dict[str, str]:
    out, script = tmp / "out.txt", tmp / "s.vim"
    out.unlink(missing_ok=True)
    script.write_text(SCRIPT.replace("{topics}", str(list(TOPICS))).replace("{out}", str(out)))
    env = dict(os.environ, XDG_STATE_HOME=str(tmp), XDG_DATA_HOME=str(tmp), XDG_CONFIG_HOME=str(tmp))
    env.pop("VIMRUNTIME", None)
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    subprocess.run([str(binary), "--clean", "-i", "NONE", "--headless", "-S", str(script)], env=env,
                   cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
    lines = out.read_text().splitlines() if out.exists() else []
    return dict(line.split(" => ", 1) for line in lines)


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    fails = []
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        runtime = stage(tmp, rvi)
        packs = {d.parent.name for d in runtime.glob("pack/*/*/*/doc")}
        if packs != {"netrw", "matchit"}:
            fails.append(f"bundled packs with help are {sorted(packs)}: add their topics here")
        got = run(rvi, tmp, runtime)
        for topic, want in TOPICS.items():
            want = want if want.startswith("Vim") else f"{want} help"
            if got.get(topic) != want:
                fails.append(f":help {topic}: rvi={got.get(topic)!r} want={want!r}")
        if ORACLE.is_file():
            for topic, value in run(ORACLE, tmp, None).items():
                if topic != "rvim" and got.get(topic) != value:
                    fails.append(f":help {topic}: rvi={got.get(topic)!r} nvim={value!r}")
    tracked = subprocess.run(["git", "status", "--porcelain", "--ignored", "--", "runtime/pack", "runtime/doc"],
                             cwd=ROOT, capture_output=True, text=True).stdout
    if "tags" in tracked:
        fails.append(f"staging wrote tags into the tracked runtime:\n{tracked}")
    for line in fails:
        print("FAIL", line)
    print(f"bundled_pack_help_tags_verify: {'FAIL' if fails else 'ok'} ({len(TOPICS)} topics)")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
