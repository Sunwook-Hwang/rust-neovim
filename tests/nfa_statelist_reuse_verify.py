r"""Check NFA regex results after nfa_regmatch reuses its state-list buffers between calls.

Runs tests/nfa_statelist_reuse_probe.lua headless in build/reovim and compares every record with
tests/nfa_statelist_reuse_expected.txt, produced by the pinned C editor (build/baseline):
matchlist/searchcount for lookbehind, negative lookbehind, lookahead, \@> and \z() patterns
under 'regexpengine' 0 and 2, a pattern above the kept-buffer cap alternated with a small one,
synID with lookbehind/\z() syntax items, :substitute with lookbehind and backrefs, and searchpos.

Usage:
  python3 tests/nfa_statelist_reuse_verify.py
  python3 tests/nfa_statelist_reuse_verify.py --write-expected PATH_TO_C_NVIM
"""

from pathlib import Path
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / "tests/nfa_statelist_reuse_probe.lua"
EXPECTED = ROOT / "tests/nfa_statelist_reuse_expected.txt"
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
    diffs = [
        (name, expected[name], actual[name])
        for name in expected
        if expected[name] != actual[name]
    ]
    assert not diffs, "\n".join(f"{n}\n  C:   {e}\n  rvi: {a}" for n, e, a in diffs[:40])
    if C_NVIM.exists():
        live = run(C_NVIM)
        assert live == expected, "tests/nfa_statelist_reuse_expected.txt is stale vs build/baseline"
    print(f"{len(expected)} NFA regex records match the C editor")


if __name__ == "__main__":
    main()
