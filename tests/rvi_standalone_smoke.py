#!/usr/bin/env python3
"""Smoke test for the standalone pure-Rust `rvi` binary (`crates/rvi`)."""
import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BIN = ROOT / "target" / "release" / "rvi"


def run_rvi(binary: Path, args: list[str], env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(binary), *args],
        capture_output=True,
        text=True,
        env=env,
        timeout=30,
        check=False,
    )


FORBIDDEN_RVI_BIN_ENV_VARS = (
    "REOVIM_EX_CMDS_DEFS",
    "REOVIM_API_DISPATCH_WRAPPERS",
    "REOVIM_LUA_API_BINDINGS",
    "REOVIM_OPTIONS",
    "REOVIM_EVAL_FUNCS",
    "REOVIM_API_METADATA",
    "REOVIM_LUA_MODULES",
    "REOVIM_KEYSETS_DEFS",
)


def verify_build_rs_vendored_allowlist() -> None:
    build_rs = (ROOT / "crates" / "rvi" / "build.rs").read_text()
    entries = re.findall(r'"([^"]+\.c\.o)"', build_rs)
    assert not entries, f"crates/rvi/build.rs must link no C objects, found {entries}"


def verify_makefile_no_cmake_codegen_env_vars() -> None:
    makefile = (ROOT / "Makefile").read_text()
    m = re.search(r"^rvi-bin:.*\n((?:\t.*\n)+)", makefile, re.MULTILINE)
    assert m, "rvi-bin target not found in Makefile"
    recipe = m.group(1)
    for var in FORBIDDEN_RVI_BIN_ENV_VARS:
        assert var not in recipe, (
            f"Makefile rvi-bin target must not pass CMake-generated env var {var}"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=DEFAULT_BIN, help="Path to standalone rvi binary")
    args = parser.parse_args()

    verify_build_rs_vendored_allowlist()
    verify_makefile_no_cmake_codegen_env_vars()

    binary = args.bin.resolve()
    assert binary.is_file(), f"Standalone rvi binary not found at {binary} (run `make rvi-bin` first)"

    env = os.environ.copy()
    runtime_dir = ROOT / "upstream" / "neovim" / "runtime"
    if runtime_dir.is_dir():
        env["VIMRUNTIME"] = str(runtime_dir)

    # 1. --version check
    ver = run_rvi(binary, ["--version"], env)
    assert ver.returncode == 0, f"--version failed ({ver.returncode}): {ver.stderr}"
    assert "NVIM v" in ver.stdout, f"Unexpected --version output:\n{ver.stdout}"
    print(f"[ok] --version: {ver.stdout.splitlines()[0]}")

    # 2. Headless Lua + vim.fn + vim.api check
    lua_smoke = run_rvi(
        binary,
        [
            "--headless",
            "-u",
            "NONE",
            "-i",
            "NONE",
            "-c",
            'lua print("RVI_STANDALONE_OK", vim.fn.has("nvim"), vim.api.nvim_get_mode().mode)',
            "-c",
            "q!",
        ],
        env,
    )
    combined = lua_smoke.stdout + lua_smoke.stderr
    assert lua_smoke.returncode == 0, f"headless lua smoke failed ({lua_smoke.returncode}): {combined}"
    assert "RVI_STANDALONE_OK 1 n" in combined, f"Expected 'RVI_STANDALONE_OK 1 n', got:\n{combined}"
    print("[ok] headless Lua: RVI_STANDALONE_OK 1 n")

    # 3. Buffer API + vendored C libraries (cjson, mpack, xdiff) check
    api_check = (
        'lua '
        'vim.api.nvim_buf_set_lines(0, 0, -1, false, {"alpha", "beta"}); '
        'local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false); '
        'assert(#lines == 2 and lines[1] == "alpha" and lines[2] == "beta"); '
        'local j = vim.json.decode(vim.json.encode({ok = true, n = 42})); '
        'assert(j.ok == true and j.n == 42); '
        'local m = vim.mpack.decode(vim.mpack.encode({"rvi", 5})); '
        'assert(m[1] == "rvi" and m[2] == 5); '
        'local d = vim.diff("a\\nb\\n", "a\\nc\\n"); '
        'assert(d:find("-b") and d:find("+c")); '
        'print("RVI_API_AND_VENDORED_OK")'
    )
    api_res = run_rvi(
        binary,
        ["--headless", "-u", "NONE", "-i", "NONE", "-c", api_check, "-c", "q!"],
        env,
    )
    api_combined = api_res.stdout + api_res.stderr
    assert api_res.returncode == 0, f"API/vendored check failed ({api_res.returncode}): {api_combined}"
    assert "RVI_API_AND_VENDORED_OK" in api_combined, f"Missing marker:\n{api_combined}"
    print("[ok] buffer API + cjson + mpack + xdiff: RVI_API_AND_VENDORED_OK")

    # 4. Ex commands (:echo, :set), Vimscript builtins (strlen, json_encode/json_decode),
    #    options (&tabstop, &shiftwidth), and Lua API (nvim_buf_set_lines, nvim_get_commands)
    #    generated via pure-Rust build_codegen/ (zero CMake REOVIM_* env vars).
    ex_res = run_rvi(
        binary,
        [
            "--headless",
            "-u",
            "NONE",
            "-i",
            "NONE",
            "-c",
            "set tabstop=4 shiftwidth=2",
            "-c",
            'echo "RVI_EX_ECHO:" . &tabstop . ":" . &shiftwidth . ":" . strlen("reovim")',
            "-c",
            'let s = json_encode({"k": "v", "n": 7}) | let d = json_decode(s) | echo "RVI_VIM_JSON:" . d["k"] . ":" . d["n"]',
            "-c",
            (
                'lua '
                'vim.api.nvim_buf_set_lines(0, 0, -1, false, {"pure", "rust", "codegen"}); '
                'local bl = vim.api.nvim_buf_get_lines(0, 0, -1, false); '
                'assert(#bl == 3 and bl[1] == "pure" and bl[3] == "codegen"); '
                'vim.api.nvim_create_user_command("RviSmokeCmd", function() end, {}); '
                'local cmds = vim.api.nvim_get_commands({}); '
                'assert(type(cmds) == "table" and cmds.RviSmokeCmd ~= nil); '
                'assert(vim.bo.tabstop == 4 and vim.bo.shiftwidth == 2); '
                'print("RVI_PURE_CODEGEN_OK")'
            ),
            "-c",
            "q!",
        ],
        env,
    )
    ex_combined = ex_res.stdout + ex_res.stderr
    assert ex_res.returncode == 0, f"Ex/Vimscript/options/Lua API check failed ({ex_res.returncode}): {ex_combined}"
    assert "RVI_EX_ECHO:4:2:6" in ex_combined, f"Missing Ex echo/options/strlen marker:\n{ex_combined}"
    assert "RVI_VIM_JSON:v:7" in ex_combined, f"Missing Vimscript json_encode/json_decode marker:\n{ex_combined}"
    assert "RVI_PURE_CODEGEN_OK" in ex_combined, f"Missing pure-Rust codegen Lua API marker:\n{ex_combined}"
    print("[ok] Ex commands + options + Vimscript builtins + nvim_get_commands: RVI_PURE_CODEGEN_OK")

    print("rvi_standalone_smoke: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
