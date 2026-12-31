"""Resolve the Neovim version used for release parity tests."""
# make-test: skip import-only oracle helper exercised by the parity tests

from collections.abc import Collection
import hashlib
import os
from pathlib import Path
import subprocess
import sys


def pinned_nvim(override: str | Path | None = None) -> Path:
    """Return the 0.12.6 path, rejecting a different version if installed."""
    named = override or os.environ.get("ORACLE_NVIM") or os.environ.get("NVIM_0126")
    oracle = Path(named or Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")
    if oracle.is_file():
        version = subprocess.check_output([str(oracle), "--version"], text=True, timeout=10).splitlines()[0]
        if version != "NVIM v0.12.6":
            raise SystemExit(f"Expected Neovim 0.12.6 at {oracle}, got {version!r}")
    return oracle


ENDED = ("ENDED", "exit status -")
NO_ANSWER = (*ENDED, "NO RESULT", "NOT ASKED")


def wrong_rows(test: str, want: list[str], got: list[str], why: str, chance: Collection[int] | None = ()) -> list[int]:
    """The rows in which rvim (`got`) does not answer as nvim (`want`).

    nvim may end in a row, or was not asked, or looks at memory that is freed or was never set, so that the allocator
    decides about its answer: glibc each time, macOS anew for each boot and each signature of the program. There rvim
    must give the answer in tests/fixtures/macos_answers, which has a digest of what nvim says on a Mac whose allocator
    leaves zeros and old values in place; RECORD_ANSWERS=1 writes it there. On macOS these are the rows in which nvim
    does not say what is recorded, on Linux those of `chance` (None for any row). `why` says what nvim does."""

    def digest(row: str) -> str:
        return "------" if row.startswith(NO_ANSWER) else hashlib.sha256(row.encode("utf-8", "surrogatepass")).hexdigest()[:6]

    file = Path(__file__).parent / f"fixtures/macos_answers/{test.replace(' ', '-')}.txt"
    mac = sys.platform == "darwin"
    if mac and os.environ.get("RECORD_ANSWERS"):
        digests = [digest(row) for row in want]
        file.write_text("".join(" ".join(digests[at : at + 16]) + "\n" for at in range(0, len(digests), 16)))
    recorded = file.read_text().split() if mac or sys.platform == "linux" else []
    differ = [row for row, (ours, theirs) in enumerate(zip(got, want, strict=True)) if ours != theirs]
    silent = {row for row in differ if want[row].startswith(NO_ANSWER)}
    if recorded:
        assert len(recorded) == len(want), f"{file} has {len(recorded)} of {len(want)} answers: run the test with RECORD_ANSWERS=1"
        other = [row for row, theirs in enumerate(want) if mac and digest(theirs) != recorded[row]]
        if other:
            print(f"{test}: nvim says something else than recorded in {len(other)} of {len(want)} rows: {why}")
        silent |= {row for row in differ if (row in other if mac else chance is None or row in chance)}
        right = {row for row in silent if recorded[row] in ("------", digest(got[row]))}
        if silent:
            print(f"{test}: rvim is compared with the recorded nvim in {len(silent)} of {len(want)} rows: {why}")
    else:
        right = silent
    return [row for row in differ if row not in right or got[row].startswith(ENDED)]


def oracle_path() -> str | None:
    """The oracle for a test that skips its comparison without one; never whatever `nvim` is on PATH."""
    oracle = pinned_nvim()
    return str(oracle) if oracle.is_file() else None
