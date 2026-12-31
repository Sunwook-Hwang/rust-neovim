"""Check syn_name2id short-buffer lookups and the 'foldexpr'/'foldtext' option index constants.

Runs tests/t2_small_bundle_probe.lua headless in build/reovim and compares every record with
tests/t2_small_bundle_expected.txt, produced by the pinned C editor (build/baseline):
highlight-group ids for names of 1..250 bytes in any case (around the 32-byte short buffer and
the 200-byte limit), extmark hl_group/virt_text names, and fold levels, fold text and sandbox
decisions for 'foldexpr'/'foldtext' set normally and from the sandbox.

Usage:
  python3 tests/t2_small_bundle_verify.py
  python3 tests/t2_small_bundle_verify.py --write-expected PATH_TO_C_NVIM
"""

from pathlib import Path
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / "tests/t2_small_bundle_probe.lua"
EXPECTED = ROOT / "tests/t2_small_bundle_expected.txt"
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
            "TMPDIR": directory,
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


def main() -> None:
    if len(sys.argv) == 3 and sys.argv[1] == "--write-expected":
        records = run(Path(sys.argv[2]))
        EXPECTED.write_text("".join(f"{k}\t{v}\n" for k, v in records.items()))
        print(f"wrote {len(records)} records to {EXPECTED.relative_to(ROOT)}")
        return
    expected: dict[str, str] = {}
    for line in EXPECTED.read_text().splitlines():
        name, _, value = line.partition("\t")
        expected[name] = value
    actual = run(RVI)
    assert list(actual) == list(expected), "record names differ from the C editor"
    diffs = [(n, expected[n], actual[n]) for n in expected if expected[n] != actual[n]]
    assert not diffs, "\n".join(f"{n}\n  C:   {e}\n  rvi: {a}" for n, e, a in diffs[:40])
    # The probe must actually exercise both sandbox outcomes.
    assert actual["secure.fe"] == '"free"' and actual["insecure.fe"] == '"sandbox"', actual
    assert actual["secure.ft"] == '"free"' and actual["insecure.ft"] == '"sandbox"', actual
    if C_NVIM.exists():
        live = run(C_NVIM)
        assert live == expected, "tests/t2_small_bundle_expected.txt is stale vs build/baseline"
    print(f"{len(expected)} highlight-name and fold-option records match the C editor")


if __name__ == "__main__":
    main()
