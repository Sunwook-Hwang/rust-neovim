"""Verify menu classifications, modes and path parsers directly via Rust unit tests."""
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
subprocess.run(
    ["cargo", "test", "--offline", "--locked", "--lib", "menu::pure_tests"],
    cwd=root,
    check=True,
)
