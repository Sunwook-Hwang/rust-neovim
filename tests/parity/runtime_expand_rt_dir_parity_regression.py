#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""getcompletion("", "color"|"compiler"|"filetype"): rtp + pack/*/start + pack/*/opt
discovery, sorting, .vim/.lua dedup, dotfile and non-script exclusion, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
vim.opt.rtp:append(vim.env.EXTRA_RTP)
vim.opt.packpath:append(vim.env.EXTRA_PP)
vim.fn.writefile({ vim.json.encode({
  colors = vim.fn.getcompletion("", "color"),
  compilers = vim.fn.getcompletion("", "compiler"),
  filetypes = vim.fn.getcompletion("", "filetype"),
}) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    colors = got["colors"]
    bad = [f"missing {c}" for c in ("a_rtp_first", "z_start_theme", "z_opt_theme") if c not in colors]
    if colors.count("dup_theme") != 1:
        bad.append("dup_theme not deduplicated")
    bad += [f"unexpected {c}" for c in (".hidden_theme", "ignore_me", "ignore_me.txt", "ignore_me.vim",
                                         "ignore_me.vim.bak") if c in colors]
    if colors != sorted(set(colors)):
        bad.append("colors not sorted+deduped")
    return [f"rvim colors: {b}" for b in bad]


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="rvi-rtdir-") as td:
        tmp = Path(td).resolve()
        rtp = tmp / "rtp" / "colors"
        rtp.mkdir(parents=True)
        for name in ("a_rtp_first.vim", "dup_theme.vim", "dup_theme.lua", "ignore_me.txt", "ignore_me.vim.bak"):
            (rtp / name).write_text("", encoding="utf-8")
        start = tmp / "pp/pack/mygrp/start/p1/colors"
        start.mkdir(parents=True)
        for name in ("z_start_theme.vim", "dup_theme.vim", ".hidden_theme.vim"):
            (start / name).write_text("", encoding="utf-8")
        opt = tmp / "pp/pack/mygrp/opt/p2/colors"
        opt.mkdir(parents=True)
        for name in ("z_opt_theme.lua", "dup_theme.lua"):
            (opt / name).write_text("", encoding="utf-8")
        env = {"EXTRA_RTP": str(tmp / "rtp"), "EXTRA_PP": str(tmp / "pp")}
        return compare(Path(__file__).stem, PROBE, env=env, check=check)


if __name__ == "__main__":
    raise SystemExit(main())
