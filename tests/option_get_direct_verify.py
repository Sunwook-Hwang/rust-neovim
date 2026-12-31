"""Check that reading options of a non-current window/buffer without switching keeps C behaviour.

Runs tests/option_get_direct_probe.lua headless in build/reovim and compares every record with
tests/option_get_direct_expected.txt, produced by the pinned C editor (build/baseline): option
values and errors through nvim_get_option_value, vim.bo/vim.wo and the deprecated getters, for
loaded/hidden/modified/unloaded buffers and windows in this and another tab (with :ownsyntax),
plus side effects (autocmd events, current window/buffer/tab, window count, cursor, changedtick,
cwd) and the window handles given to windows created after the reads.

Usage:
  python3 tests/option_get_direct_verify.py
  python3 tests/option_get_direct_verify.py --write-expected PATH_TO_C_NVIM
"""

from pathlib import Path
import os
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / "tests/option_get_direct_probe.lua"
EXPECTED = ROOT / "tests/option_get_direct_expected.txt"
RVI = ROOT / "build/reovim/bin/nvim"
C_NVIM = ROOT / "build/baseline/bin/nvim"

def run(binary: Path) -> dict[str, str]:
    assert binary.exists(), f"missing binary: {binary}"
    with tempfile.TemporaryDirectory() as directory:
        report = Path(directory) / "report"
        env = os.environ | {
            "T2_REPORT": str(report),
            "VIMRUNTIME": str(ROOT / "runtime"),
            "XDG_CONFIG_HOME": directory + "/config",
            "XDG_DATA_HOME": directory + "/data",
            "XDG_STATE_HOME": directory + "/state",
            "XDG_CACHE_HOME": directory + "/cache",
            "LANG": "C",
        }
        code = (
            f"lua local ok,e=pcall(dofile,{str(PROBE)!r}) "
            "if not ok then io.stderr:write(tostring(e)) vim.cmd'cq' end"
        )
        result = subprocess.run(
            [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--noplugin", "-c", code, "-c", "qa!"],
            env=env,
            cwd=directory,
            capture_output=True,
            text=True,
            timeout=120,
        )
        assert result.returncode == 0, (binary, result.returncode, result.stderr)
        lines = report.read_text().replace(directory, "<fixture>").splitlines()
    records: dict[str, str] = {}
    for line in lines:
        name, _, value = line.partition("\t")
        assert name not in records, f"duplicate record {name}"
        records[name] = value
    return records


def strip_probe_path(value: str) -> str:
    """Error texts carry the probe's chunk name, which depends on the checkout path (and Lua
    truncates long ones to ".../..."), so compare them as <probe>."""
    return re.sub(r'"(?:\.\.\.)?[^"]*option_get_direct_probe\.lua:', '"<probe>:', value)


def main() -> None:
    if len(sys.argv) == 3 and sys.argv[1] == "--write-expected":
        records = run(Path(sys.argv[2]))
        EXPECTED.write_text("".join(f"{k}\t{v}\n" for k, v in records.items()))
        print(f"wrote {len(records)} records to {EXPECTED.relative_to(ROOT)}")
        return
    expected: dict[str, str] = {}
    for line in EXPECTED.read_text().splitlines():
        name, _, value = line.partition("\t")
        expected[name] = strip_probe_path(value)
    live = {name: strip_probe_path(value) for name, value in run(C_NVIM).items()} if C_NVIM.exists() else {}
    if os.geteuid() == 0 and live:
        print("option_get_direct_verify: compared with build/baseline alone: 'modeline' is off for root")
        expected = live
    actual = {name: strip_probe_path(value) for name, value in run(RVI).items()}
    assert list(actual) == list(expected), "record names differ from the C editor"
    diffs = [(name, expected[name], actual[name]) for name in expected if expected[name] != actual[name]]
    assert not diffs, "\n".join(f"{n}\n  C:   {e}\n  rvi: {a}" for n, e, a in diffs[:40])
    assert actual["state.unchanged"] == "true" and actual["state.events"] == "{}", actual
    if live:
        assert live == expected, "tests/option_get_direct_expected.txt is stale vs build/baseline"
    print(f"{len(expected)} option-read records match the C editor; window handles unchanged")


if __name__ == "__main__":
    main()
