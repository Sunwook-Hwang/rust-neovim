#!/usr/bin/env python3
"""Every place that reports the emulated Neovim version agrees with nvim 0.12.6 (#179).

spec/version.txt is the only definition of the version; `--version`, `:version`,
vim.version(), nvim_get_api_info(), api_info(), has('nvim-X.Y.Z') and the ShaDa header
are derived from it. Red before the fix: rvim said v0.12.5 with a null `build`, and
has('nvim-0.12.6') was 0. The version must also be the pinned upstream tag, and
tests/fixtures/nvim_api_info.mpack, which the reovim-core unit test compares the generated
API metadata with, must be what the pinned nvim prints for --api-info.

Only for people: the first line of the version names rvim and its own version, and the help and
the hint name the command `rvim`; the health report has its version too. The rest of these texts is nvim's.

Usage: nvim_version_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
local out = {}
local function put(key, value) out[#out + 1] = { key, value } end
local function plain(v)
  return { v.major, v.minor, v.patch, tostring(v.prerelease), tostring(v.build),
    v.api_level, v.api_compatible, tostring(v.api_prerelease) }
end
put('vim.version', plain(vim.version()))
put('tostring', tostring(vim.version()))
put('api_info()', plain(vim.fn.api_info().version))
local child = vim.fn.jobstart({ vim.v.progpath, '--embed', '--headless', '--clean', '-n' }, { rpc = true })
put('nvim_get_api_info', plain(vim.rpcrequest(child, 'nvim_get_api_info')[2].version))
vim.fn.jobstop(child)
put('v:version', { vim.v.version, vim.v.versionlong })
put(':version', (vim.api.nvim_exec2('version', { output = true }).output:gsub('LuaJIT [^\n]*', 'LuaJIT')))
put('verbose version', (vim.api.nvim_exec2('1verbose version', { output = true }).output:gsub('LuaJIT [^\n]*', 'LuaJIT')))
for _, v in ipairs({ '', '0', '0.', '0.12', '0.12.', '0.12.0', '0.12.5', '0.12.6', '0.12.7', '0.13',
  '0.13.0', '1', '1.0.0', '-1', 'x', '0.x', '0.12.x', '0.12.6-dev', '0.12.6x', 'v0.12.6', ' 0.12.6', '00.12.6' }) do
  put('has nvim-' .. v, vim.fn.has('nvim-' .. v))
end
for _, v in ipairs({ '0.12.5', '0.12.6', '0.12.7' }) do
  put('vim.version.cmp ' .. v, vim.version.cmp(vim.version(), v))
end
local shada = vim.env.PROBE_OUT .. '.shada'
vim.cmd.wshada({ shada, bang = true })
put('shada', vim.fn.msgpackparse(vim.fn.readfile(shada, 'b'))[4].version)
vim.env.PATH = '' -- without git the report does not ask the network for a newer version
vim.cmd('checkhealth vim.health')
put('checkhealth', table.concat(vim.tbl_filter(function(line)
  return line:lower():find('vim version:', 1, true)
end, vim.api.nvim_buf_get_lines(0, 0, -1, false)), '\n') .. '\n')
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PROBE_OUT)
"""


def run(binary: Path, runtime: Path | None) -> list[tuple[str, object]]:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    rows: list[tuple[str, object]] = []
    for args in (["--version"], ["-v"], ["-V1", "-v"], ["--help"], ["-h"]):
        text = subprocess.run([str(binary), *args], env=env, capture_output=True, text=True, timeout=60).stdout
        rows.append((" ".join(args), re.sub(r"LuaJIT .*", "LuaJIT", text)))
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.lua"
        probe.write_text(PROBE)
        out = Path(tmp) / "out"
        proc = subprocess.run([str(binary), "-n", "--clean", "--headless", "-S", str(probe), "+qa!"],
                              env=dict(env, PROBE_OUT=str(out)), capture_output=True, text=True, timeout=60)
        if not out.is_file():
            raise SystemExit(f"nvim_version_parity: {binary} exit {proc.returncode}: {proc.stderr[-300:]}")
        rows += [(key, value) for key, value in json.loads(out.read_text())]
    return rows


def as_nvim(rows: list[tuple[str, object]], failures: list[str]) -> list[tuple[str, object]]:
    """The rows without what names rvim, which has to be there."""
    plain = []
    for key, value in rows:
        if key in ("--help", "-h"):
            changes = [(r"\AUsage:\n  rvim ", "Usage:\n  nvim ")]
        elif key in ("--version", "-v", "-V1 -v", ":version", "verbose version"):
            changes = [(r"\A(\n*)RVIM \S+ \(rust-neovim\)\n(?=NVIM v)", r"\1")]
            if key in ("--version", "-v", ":version"):
                changes.append((r'(?<=\nRun ")rvim(?= -V1 -v")', "nvim"))
        elif key == "checkhealth":
            changes = [(r"(?m)^- RVIM version: `(?!unknown)\S+` \(rust-neovim\)\n", "")]
        else:
            changes = []
        for pattern, text in changes:
            value, count = re.subn(pattern, text, value)
            if count != 1:
                failures.append(f"{key}: no {pattern!r} in {value!r}")
        plain.append((key, value))
    return plain


def decoded(oracle: Path, metadata: bytes) -> dict:
    code = "io.write(vim.json.encode(vim.mpack.decode(io.read('*a'))))"
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "decode.lua"
        script.write_text(code)
        done = subprocess.run([str(oracle), "--clean", "-l", str(script)], input=metadata, env=editor_env(oracle),
                              capture_output=True, timeout=60, check=True)
    return json.loads(done.stdout)


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    failures: list[str] = []
    got = as_nvim(run(rvi, ROOT / "runtime"), failures)

    spec = dict(re.findall(r"^set\((NVIM_\w+) ([^)]*)\)", (ROOT / "spec/version.txt").read_text(), re.M))
    version = "v{NVIM_VERSION_MAJOR}.{NVIM_VERSION_MINOR}.{NVIM_VERSION_PATCH}".format(**spec)
    tag = re.search(r'^tag = "(.*)"', (ROOT / "third_party/neovim/UPSTREAM.toml").read_text(), re.M).group(1)
    if version != tag:
        failures.append(f"spec/version.txt is {version}, the pinned upstream tag is {tag}")
    if dict(got)["shada"] != f"NVIM {version}":
        failures.append(f"the binary reports {dict(got)['shada']!r}, spec/version.txt is {version}")

    oracle = pinned_nvim()
    if oracle.is_file():
        api_info = subprocess.run([str(oracle), "--api-info"], capture_output=True, timeout=60).stdout
        fixture = ROOT / "tests/fixtures/nvim_api_info.mpack"
        # The keys of each function come out of a Lua table of the build: every release has an order of its own.
        if sys.platform == "darwin":
            same = api_info == fixture.read_bytes()
        else:
            same = decoded(oracle, api_info) == decoded(oracle, fixture.read_bytes())
        if not same:
            failures.append(f"tests/fixtures/nvim_api_info.mpack is not the --api-info output of {oracle}")
        want = run(oracle, None)
        if [key for key, _ in want] != [key for key, _ in got]:
            failures.append("the probes reported different rows")
        failures += [f"{key}: nvim {w!r}, rvim {g!r}" for (key, w), (_, g) in zip(want, got) if w != g]
    for failure in failures:
        print(f"nvim_version_parity: FAIL {failure}")
    if not failures:
        print(f"nvim_version_parity: ok ({len(got)} rows)")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
