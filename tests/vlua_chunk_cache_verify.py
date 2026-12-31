"""Check that the luaeval()/v:lua compiled-chunk cache keeps the C editor's observable behaviour.

Runs tests/vlua_chunk_cache_probe.lua headless in build/reovim and compares its records with
tests/vlua_chunk_cache_expected.txt, which was produced by the pinned C editor
(build/baseline). Records named "identity:*" differ by design: the C editor compiles a new chunk
function per call, rvi reuses one.

Usage:
  python3 tests/vlua_chunk_cache_verify.py                  # check build/reovim
  python3 tests/vlua_chunk_cache_verify.py --write-expected PATH_TO_C_NVIM
"""

from pathlib import Path
import os
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / "tests/vlua_chunk_cache_probe.lua"
EXPECTED = ROOT / "tests/vlua_chunk_cache_expected.txt"
RVI = ROOT / "build/reovim/bin/nvim"
C_NVIM = ROOT / "build/baseline/bin/nvim"


def normalize(text: str) -> str:
    text = re.sub(r"[^\s<]*vlua_chunk_cache_probe\.lua", "<probe>", text)
    return re.sub(r"0x[0-9a-fA-F]+", "<address>", text)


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
            [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--noplugin", "-c", code, "-c", "qa"],
            env=env,
            cwd=directory,
            capture_output=True,
            text=True,
            timeout=60,
        )
        assert result.returncode == 0, (binary, result.returncode, result.stderr)
        lines = normalize(report.read_text()).splitlines()
    records = {}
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
    assert list(actual) == list(expected), (list(expected), list(actual))
    diffs = [
        (name, expected[name], actual[name])
        for name in expected
        if not name.startswith("identity:") and expected[name] != actual[name]
    ]
    assert not diffs, "\n".join(f"{n}\n  C:   {e}\n  rvi: {a}" for n, e, a in diffs)
    # Both the C editor and rvi instantiate a fresh chunk function on each of the 3 calls (#118).
    assert expected["identity:vlua_distinct_chunk_functions"] == "3", expected
    assert actual["identity:vlua_distinct_chunk_functions"] == "3", actual
    if C_NVIM.exists():
        live = run(C_NVIM)
        assert live == expected, "tests/vlua_chunk_cache_expected.txt is stale vs build/baseline"
    print(f"{len(expected)} luaeval()/v:lua records match the C editor (incl. fresh chunk identity)")


if __name__ == "__main__":
    main()
