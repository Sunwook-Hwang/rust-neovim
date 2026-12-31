#!/usr/bin/env python3
"""Finding #91: startup must migrate a legacy remote-plugin manifest (~/.config/<app>/.init.vim-rplugin~)
to stdpath('data')/rplugin.vim and source it, as upstream plugin/rplugin.vim does in nvim 0.12.6.

Usage: rplugin_legacy_manifest_parity.py [RVIM_BIN] [NVIM_BIN]  (NVIM_BIN optional oracle)
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

EXPECTED = "[1, 1, 0]"


def probe(binary: str) -> str:
    with tempfile.TemporaryDirectory(prefix="rplugin-legacy-") as tmp:
        root = Path(tmp)
        config = root / "config" / "app"
        config.mkdir(parents=True)
        (config / "init.vim").write_text("set loadplugins\n")
        (config / ".init.vim-rplugin~").write_text("let g:legacy_manifest_loaded = 1\n")
        out = root / "out.txt"
        env = editor_env(binary, NVIM_APPNAME="app", XDG_CONFIG_HOME=str(root / "config"), XDG_DATA_HOME=str(root / "data"),
                         XDG_STATE_HOME=str(root / "state"))
        expr = ("[get(g:,'legacy_manifest_loaded',0),filereadable(stdpath('data').'/rplugin.vim'),"
                "filereadable(stdpath('config').'/.init.vim-rplugin~')]")
        subprocess.run([binary, "--headless", "-i", "NONE", "-n",
                        "+call writefile([string(" + expr + ")], '" + str(out) + "')", "+qa!"],
                       env=env, cwd=tmp, timeout=20, check=False, stdin=subprocess.DEVNULL)
        return out.read_text().strip() if out.exists() else "<no output>"


def probe_bad_entry(binary: str) -> str:
    """#92: a bad line in the current manifest reports E117 and later lines still run (as nvim)."""
    with tempfile.TemporaryDirectory(prefix="rplugin-bad-") as tmp:
        root = Path(tmp)
        config = root / "config" / "app"
        config.mkdir(parents=True)
        (config / "init.vim").write_text("set loadplugins\n")
        manifest = root / "manifest.vim"
        manifest.write_text("call NoSuchRpluginRegistration()\nlet g:after_bad_entry = 1\n")
        out = root / "out.txt"
        env = editor_env(binary, NVIM_APPNAME="app", XDG_CONFIG_HOME=str(root / "config"), XDG_DATA_HOME=str(root / "data"),
                         XDG_STATE_HOME=str(root / "state"), NVIM_RPLUGIN_MANIFEST=str(manifest))
        expr = "[get(g:,'after_bad_entry',0),v:errmsg=~#'^E117:']"
        subprocess.run([binary, "--headless", "-i", "NONE", "-n",
                        "+call writefile([string(" + expr + ")], '" + str(out) + "')", "+qa!"],
                       env=env, cwd=tmp, timeout=20, check=False, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return out.read_text().strip() if out.exists() else "<no output>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = probe(rvim)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim legacy rplugin manifest: {got} (want {EXPECTED})")
    bad = probe_bad_entry(rvim)
    print(f"[{'OK' if bad == '[1, 1]' else 'FAIL'}] rvim bad manifest entry (#92): {bad} (want [1, 1])")
    ok = ok and bad == "[1, 1]"
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        print(f"[info] nvim oracle bad entry: {probe_bad_entry(sys.argv[2])}")
        ref = probe(sys.argv[2])
        print(f"[{'OK' if ref == EXPECTED else 'FAIL'}] nvim oracle: {ref}")
        ok = ok and ref == EXPECTED
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
