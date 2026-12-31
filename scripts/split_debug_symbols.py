"""Move a release binary's debug info into a separate archive."""
from pathlib import Path
import subprocess
import tarfile
import tempfile


def split_debug_symbols(platform: str, binary: Path, archive: Path) -> None:
    """Strip debug info from `binary` in place and write it to the `archive` tarball."""
    with tempfile.TemporaryDirectory() as tmp:
        if platform.startswith("linux"):
            debug = Path(tmp) / f"{binary.name}.debug"
            subprocess.run(["objcopy", "--only-keep-debug", str(binary), str(debug)], check=True)
            subprocess.run(["objcopy", "--strip-debug", f"--add-gnu-debuglink={debug}", str(binary)], check=True)
        else:
            debug = Path(tmp) / f"{binary.name}.dSYM"
            subprocess.run(["dsymutil", str(binary), "-o", str(debug)], check=True)
            subprocess.run(["strip", "-S", str(binary)], check=True)
        archive.parent.mkdir(parents=True, exist_ok=True)
        with tarfile.open(archive, "w:gz") as tar:
            tar.add(debug, arcname=debug.name)
