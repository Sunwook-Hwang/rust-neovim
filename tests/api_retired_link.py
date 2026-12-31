"""Link helper shared by the tests/api_retired_*_verify.py drivers.

The drivers link libreovim_core.a without the remaining Neovim C objects. The Rust
host tables reference each other and many C globals/functions, so the set of symbols
a driver pulls in depends on which hosts live in Rust. Retry the link and give every
still-undefined symbol a distinct dummy definition (the drivers only compare
addresses of those symbols, they never call into them).
"""
from pathlib import Path
import re
import subprocess


def undefined(stderr: str) -> set[str]:
    names = set(re.findall(r'^\s*"_(\w+)", referenced from', stderr, re.M))
    names |= set(re.findall(r"undefined reference to `(\w+)'", stderr))
    return names


def link(command: list[str], stubs: Path, rounds: int = 8) -> None:
    """Run `command` (a cc link line); on undefined symbols, define them in `stubs` and retry."""
    names: set[str] = set()
    stubs.write_text('')
    command = command + [str(stubs)]
    for _ in range(rounds):
        stubs.write_text(''.join(f'char {n}[4096] __attribute__((aligned(64)));\n'
                                 for n in sorted(names)))
        res = subprocess.run(command, capture_output=True, text=True)
        if res.returncode == 0:
            return
        missing = undefined(res.stderr) - names
        if not missing:
            raise RuntimeError(res.stderr)
        names |= missing
    raise RuntimeError('driver link did not converge')


def nm_tool() -> str:
    """An nm that can read libreovim_core.a.

    With the default thin-LTO release profile the archive members carry LLVM bitcode
    from rustc's LLVM, which the system (Apple) nm cannot parse. Prefer llvm-nm from
    PATH or Homebrew's LLVM; fall back to the system nm (fine for no-LTO builds).
    """
    import shutil
    for candidate in (shutil.which('llvm-nm'), '/opt/homebrew/opt/llvm/bin/llvm-nm',
                      '/usr/local/opt/llvm/bin/llvm-nm'):
        if candidate and Path(candidate).exists():
            return candidate
    return 'nm'
