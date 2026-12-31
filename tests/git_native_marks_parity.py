#!/usr/bin/env python3
# mode: lua_only
"""Run one Git signs config through rvim's worker primitive and Neovim's fallback."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
from _mode_harness import assert_startup_mode, lua_env  # noqa: E402
from _editor_env import oracle_path


def run(binary, mode, work, trace=None):
    root = work / mode
    root.mkdir()
    env = lua_env({
        **os.environ,
        "XDG_STATE_HOME": str(root / "state"),
        "XDG_DATA_HOME": str(root / "data"),
        "XDG_CONFIG_HOME": str(root / "config"),
        "RVI_GIT_EXPECT_NATIVE": mode,
    }, trace_path=trace)
    env.pop("VIMRUNTIME", None)
    result = subprocess.run(
        [binary, "--headless", "-u", "NONE", "-i", "NONE", "-l",
         ROOT / "tests/features/git_s2/git_marks.lua"],
        cwd=root, env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0 and not result.stderr, result.stdout + result.stderr
    if trace is not None:
        assert_startup_mode(trace, "lua", context="Git native marks")
    return json.loads(result.stdout)


def main():
    rvi = Path(sys.argv[1]).resolve()
    nvim = oracle_path()
    assert nvim, "Neovim 0.12.6 is required on PATH"
    with tempfile.TemporaryDirectory(prefix="git-native-marks-") as directory:
        work = Path(directory)
        current = run(rvi, "1", work, work / "lua.jsonl")
        expected = run(nvim, "0", work)
        fallback = run(rvi, "fallback", work, work / "fallback.jsonl")
        assert len(expected["marks"]) == 6
        assert all(hunks and signs for hunks, signs in expected["marks"]), expected
        assert expected["status"] == "[HEAD@1234567 ??]", expected
        assert expected["blame"] == [["Auteur Ñ • Modify it", "Comment"]], expected
        assert current == fallback == expected, (current, fallback, expected)
    print("git_native_marks_parity: 6/6 hunks and signs, status and inline blame match")


if __name__ == "__main__":
    main()
