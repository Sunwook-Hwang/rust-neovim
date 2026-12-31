#!/usr/bin/env python3
"""Differential parity verification for the standalone pure-Rust `rvi` binary.

Compares `target/release/rvi` (built with 0 Neovim core `.c` files and 0 CMake
`REOVIM_*` codegen env vars) against `build/baseline/bin/nvim` across:
1. Standalone smoke checks (`tests/rvi_standalone_smoke.py`)
2. Headless differential probe (options, Ex commands, eval/printf, marks,
   search, windows, tabpages, user functions, Lua API)
3. Upstream Neovim oldtest suites (with per-suite timeouts and zero rvi-only
   failures)
4. Upstream Neovim functional specs (`options/defaults_spec.lua`,
   `vimscript/printf_spec.lua`, `ui/popupmenu_spec.lua`) when cmakeconfig
   paths are available.
"""
from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RVI = ROOT / "target" / "release" / "rvi"
DEFAULT_BASELINE = ROOT / "build" / "baseline" / "bin" / "nvim"

DEFAULT_OLDTESTS = [
    "test_options",
    "test_excmd",
    "test_eval_stuff",
    "test_marks",
    "test_getvar",
]

FULL_OLDTESTS = [
    "test_options",
    "test_excmd",
    "test_eval_stuff",
    "test_marks",
    "test_search",
    "test_messages",
    "test_expr",
    "test_functions",
    "test_window_cmd",
    "test_tabpage",
    "test_cmdline",
    "test_user_func",
    "test_getvar",
]

DEFAULT_FUNCTIONAL_SPECS = [
    "test/functional/options/defaults_spec.lua",
    "test/functional/vimscript/printf_spec.lua",
    "test/functional/ui/popupmenu_spec.lua",
]

DIFFERENTIAL_PROBE_LUA = r"""
local out = {}
local function emit(k, v)
  table.insert(out, k .. "=" .. tostring(v))
end

-- Options
vim.cmd("set tabstop=4 shiftwidth=2 expandtab")
emit("opt_ts", vim.bo.tabstop)
emit("opt_sw", vim.bo.shiftwidth)
emit("opt_et", vim.bo.expandtab)

-- Buffer + Ex + Search + Marks
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "alpha one", "beta two", "gamma three" })
vim.cmd("normal! 2Gma")
emit("mark_a", table.concat(vim.api.nvim_buf_get_mark(0, "a"), ":"))
vim.cmd("/gamma")
emit("search_line", vim.api.nvim_win_get_cursor(0)[1])
vim.cmd("%s/beta/BETA/g")
emit("sub_line2", vim.api.nvim_buf_get_lines(0, 1, 2, false)[1])

-- Eval + printf + user functions + getvar
vim.cmd([[
  function! RviParityAdd(a, b)
    return printf('%04d:%s', a:a + a:b, toupper('rvi'))
  endfunction
  let g:rvi_parity_val = RviParityAdd(19, 23)
]])
emit("user_func", vim.g.rvi_parity_val)
emit("eval_printf", vim.fn.printf("%b|%x|%.2f", 13, 255, 3.14159))

-- Windows + Tabpages
vim.cmd("split")
emit("win_count", #vim.api.nvim_tabpage_list_wins(0))
vim.cmd("tabnew")
emit("tab_count", #vim.api.nvim_list_tabpages())
vim.cmd("tabclose")
vim.cmd("only")

-- Vendored C libs (cjson, mpack, xdiff)
local j = vim.json.decode(vim.json.encode({ a = 1, b = "ok" }))
emit("cjson", j.a .. ":" .. j.b)
local m = vim.mpack.decode(vim.mpack.encode({ "x", 9 }))
emit("mpack", m[1] .. ":" .. m[2])
emit("xdiff", vim.diff("a\nb\n", "a\nc\n"):gsub("\n", "|"))

io.stdout:write(table.concat(out, "\n") .. "\n")
"""


def run_smoke(rvi_bin: Path) -> None:
    res = subprocess.run(
        [sys.executable, str(ROOT / "tests" / "rvi_standalone_smoke.py"), "--bin", str(rvi_bin)],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    if res.returncode != 0:
        sys.stderr.write(res.stdout)
        sys.stderr.write(res.stderr)
        raise SystemExit(f"rvi_standalone_smoke failed with exit code {res.returncode}")
    print("[ok] standalone smoke suite passed")


def run_differential_probe(baseline: Path, rvi_bin: Path, env: dict[str, str]) -> None:
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(DIFFERENTIAL_PROBE_LUA)
        probe_path = Path(tf.name)
    try:
        outputs: dict[str, str] = {}
        for label, binary in (("baseline", baseline), ("rvi", rvi_bin)):
            res = subprocess.run(
                [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "-l", str(probe_path)],
                capture_output=True,
                text=True,
                env=env,
                timeout=30,
                check=False,
            )
            if res.returncode != 0:
                raise SystemExit(
                    f"differential probe failed on {label} ({res.returncode}):\n{res.stdout}\n{res.stderr}"
                )
            outputs[label] = res.stdout
        if outputs["baseline"] != outputs["rvi"]:
            raise SystemExit(
                "differential probe mismatch between baseline and rvi:\n"
                f"--- baseline ---\n{outputs['baseline']}"
                f"--- rvi ---\n{outputs['rvi']}"
            )
        print(f"[ok] headless differential probe: {len(outputs['rvi'].splitlines())} assertions identical")
    finally:
        probe_path.unlink(missing_ok=True)


def run_single_oldtest(
    testdir: Path, binary: Path, suite: str, env: dict[str, str], timeout_s: int
) -> tuple[int, int, list[str], bool]:
    subprocess.run(["make", "-C", str(testdir), "clean"], capture_output=True, env=env, check=False)
    try:
        res = subprocess.run(
            ["make", "-C", str(testdir), f"NVIM_PRG={binary}", "SCRIPTS=", suite],
            capture_output=True,
            text=True,
            env=env,
            timeout=timeout_s,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return 0, 0, ["TIMEOUT"], True
    log_file = testdir / "test.log"
    msg_file = testdir / "messages"
    log_txt = log_file.read_text(errors="replace") if log_file.exists() else ""
    msg_txt = msg_file.read_text(errors="replace") if msg_file.exists() else ""
    combined = res.stdout + "\n" + msg_txt + "\n" + log_txt
    failed = sorted(set(re.findall(r"Found errors in (\S+?)\(\)", combined)))
    m_exec = re.findall(r"Executed\s+(\d+)\s+tests?", combined)
    m_skip = re.findall(r"SKIPPED\s+\S+", combined)
    executed = int(m_exec[-1]) if m_exec else 0
    return executed, len(m_skip), failed, False


def run_oldtests(
    baseline: Path, rvi_bin: Path, suites: list[str], env: dict[str, str], timeout_s: int
) -> None:
    testdir = ROOT / "upstream" / "neovim" / "test" / "old" / "testdir"
    assert testdir.is_dir(), f"Upstream oldtest directory not found: {testdir}"

    baseline_runtime = baseline.parents[1] / "runtime"
    total_exec = 0
    failures: list[str] = []

    with tempfile.TemporaryDirectory(prefix="rvi-oldtest-", dir=ROOT / "build") as tmp:
        stage = Path(tmp)
        (stage / "bin").mkdir()
        staged_rvi = stage / "bin" / "rvi"
        staged_rvi.symlink_to(rvi_bin)
        if baseline_runtime.is_dir():
            (stage / "runtime").symlink_to(baseline_runtime)

        for suite in suites:
            b_exec, b_skip, b_fail, b_to = run_single_oldtest(testdir, baseline, suite, env, timeout_s)
            r_exec, r_skip, r_fail, r_to = run_single_oldtest(testdir, staged_rvi, suite, env, timeout_s)
            rvi_only = sorted(set(r_fail) - set(b_fail))
            total_exec += r_exec
            ok = (not rvi_only) and (not r_to) and (not b_to) and (r_exec > 0)
            status = "ok" if ok else "FAIL"
            print(
                f"[{status}] oldtest {suite:16s}: "
                f"baseline={b_exec} (skip {b_skip}, fail {len(b_fail)}) | "
                f"rvi={r_exec} (skip {r_skip}, fail {len(r_fail)})"
            )
            if not ok:
                failures.append(f"{suite}: rvi_only={rvi_only}, rvi_timeout={r_to}, rvi_exec={r_exec}")

    subprocess.run(["make", "-C", str(testdir), "clean"], capture_output=True, env=env, check=False)
    if failures:
        raise SystemExit("Oldtest parity failures:\n  " + "\n  ".join(failures))
    print(f"[ok] oldtest parity: {len(suites)} suites, {total_exec} tests executed, 0 rvi-only failures")


def find_cmakeconfig_root(baseline: Path) -> Path | None:
    for candidate in (ROOT / "build" / "reovim", baseline.parents[1]):
        if (candidate / "test" / "cmakeconfig" / "paths.lua").is_file():
            return candidate
    return None


def run_functional_specs(rvi_bin: Path, baseline: Path, specs: list[str], timeout_s: int) -> None:
    cmake_root = find_cmakeconfig_root(baseline)
    if cmake_root is None:
        print("[skip] functional specs: test/cmakeconfig/paths.lua not found in build/")
        return

    upstream = ROOT / "upstream" / "neovim"
    with tempfile.TemporaryDirectory(prefix="rvi-functional-", dir=ROOT / "build") as tmp:
        work = Path(tmp)
        for name in ("runtime", "src", "test", "README.md"):
            (work / name).symlink_to(upstream / name)
        (work / "tmp").mkdir()
        env = os.environ | {
            "REOVIM_UPSTREAM_ROOT": str(upstream),
            "NVIM_APPNAME": "nvim",
            "NVIM_TEST": "1",
            "NVIM_PRG": str(rvi_bin),
            "VIMRUNTIME": str(upstream / "runtime"),
            "LC_ALL": "en_US.UTF-8",
            "NVIM_LOG_FILE": str(work / "nvim.log"),
            "TMPDIR": str(work / "tmp"),
            "SHELL": "sh",
            "HISTFILE": "/dev/null",
            "XDG_CONFIG_HOME": str(work / "config"),
            "XDG_DATA_HOME": str(work / "share"),
            "XDG_STATE_HOME": str(work / "state"),
            "XDG_CACHE_HOME": str(work / "cache"),
            "NVIM_RPLUGIN_MANIFEST": str(work / "manifest"),
        }
        for name in ("NVIM", "TMUX", "XDG_DATA_DIRS"):
            env.pop(name, None)

        cmd = [
            str(rvi_bin),
            "-ll",
            str(upstream / "test" / "runner.lua"),
            "--summary-file=-",
            f"--helper={ROOT / 'tests' / 'functional_stdio_preload.lua'}",
            f"--lpath={cmake_root / '?.lua'}",
            f"--lpath={upstream / 'src' / '?.lua'}",
            f"--lpath={upstream / 'runtime' / 'lua' / '?.lua'}",
            "--lpath=?.lua",
            *specs,
        ]
        res = subprocess.run(cmd, cwd=work, env=env, capture_output=True, text=True, timeout=timeout_s, check=False)
        if res.returncode != 0:
            sys.stderr.write(res.stdout)
            sys.stderr.write(res.stderr)
            raise SystemExit(f"functional specs failed on standalone rvi ({res.returncode})")
        clean_out = re.sub(r"\x1b\[[0-9;]*m", "", res.stdout + "\n" + res.stderr)
        m_pass = re.search(r"PASSED\s+(\d+)\s+tests?\.", clean_out)
        passed = int(m_pass.group(1)) if m_pass else 0
        assert passed > 0, f"No functional tests reported as passed:\n{clean_out}"
        print(f"[ok] functional specs ({len(specs)} files): {passed} passed, 0 failed")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=DEFAULT_RVI, help="Path to standalone rvi binary")
    parser.add_argument("--baseline", type=Path, default=DEFAULT_BASELINE, help="Path to baseline nvim binary")
    parser.add_argument("--full", action="store_true", help="Run all 13 core oldtest suites")
    parser.add_argument("--oldtests", nargs="*", help="Explicit oldtest suite names to run")
    parser.add_argument("--skip-oldtests", action="store_true", help="Skip oldtest differential suites")
    parser.add_argument("--skip-functional", action="store_true", help="Skip functional specs")
    parser.add_argument("--timeout", type=int, default=120, help="Per-suite timeout in seconds")
    args = parser.parse_args()

    rvi_bin = args.bin.resolve()
    baseline = args.baseline.resolve()
    assert rvi_bin.is_file(), f"Standalone rvi binary not found: {rvi_bin} (run `make rvi-bin` first)"
    assert baseline.is_file(), f"Baseline nvim binary not found: {baseline}"

    env = os.environ.copy()
    env["NVIM_APPNAME"] = "nvim"
    runtime_dir = ROOT / "upstream" / "neovim" / "runtime"
    if runtime_dir.is_dir():
        env["VIMRUNTIME"] = str(runtime_dir)

    run_smoke(rvi_bin)
    run_differential_probe(baseline, rvi_bin, env)

    if not args.skip_oldtests:
        suites = args.oldtests if args.oldtests else (FULL_OLDTESTS if args.full else DEFAULT_OLDTESTS)
        run_oldtests(baseline, rvi_bin, suites, env, args.timeout)

    if not args.skip_functional:
        run_functional_specs(rvi_bin, baseline, DEFAULT_FUNCTIONAL_SPECS, max(args.timeout, 180))

    print("rvi_parity_verify: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
