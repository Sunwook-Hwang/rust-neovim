"""Publish a verified development snapshot only when explicitly invoked."""
import argparse
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
build = root / 'build'

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument(
    '--pgo',
    action='store_true',
    help='Promote the PGO build directory (build/reovim-pgo) instead of build/reovim.',
)
parser.add_argument(
    '--source-dir',
    type=Path,
    default=None,
    help='Explicit CMake build directory to promote (overrides --pgo and REOVIM_USE_PGO).',
)
args = parser.parse_args()

env_pgo = os.environ.get('REOVIM_USE_PGO', '').strip().lower() in ('1', 'true', 'yes', 'on')
use_pgo = args.pgo or env_pgo
if args.source_dir is not None:
    source_build = args.source_dir if args.source_dir.is_absolute() else (root / args.source_dir)
else:
    source_build = build / ('reovim-pgo' if use_pgo else 'reovim')

sources = {'bin/nvim': source_build / 'bin/nvim',
           'runtime': root / 'runtime',
           'lib': source_build / 'lib'}
# The release packages have the terminal helper beside the editor, so the promoted build has it too.
helper = source_build / 'bin/rvim-pty-helper'
if helper.is_file():
    sources['bin/rvim-pty-helper'] = helper
binary = sources['bin/nvim']
if not binary.is_file() or not os.access(binary, os.X_OK):
    raise SystemExit(f'Missing executable development editor: {binary}')
for source in sources.values():
    if not source.exists():
        raise SystemExit(f'Missing development build component: {source}')

# vmdef.lua describes the linked LuaJIT build. Never use a different
# installation found through PATH or LUA_PATH.
jit = source_build / 'runtime/lua/jit'
cache = source_build / 'CMakeCache.txt'
if cache.is_file():
    library = next((line.partition('=')[2] for line in cache.read_text().splitlines()
                    if line.startswith('LUAJIT_LIBRARY:FILEPATH=')), None)
    if not library or not Path(library).is_file():
        raise SystemExit(f'Missing linked LuaJIT library in {cache}')
    # Resolve Homebrew's symlink and allow Linux multiarch library directories.
    linked = Path(library).resolve()
    libdir = next((p for p in linked.parents[:2] if p.name in ('lib', 'lib64')), None)
    if libdir is None:
        raise SystemExit(f'Cannot locate the runtime for linked LuaJIT library: {linked}')
    jit = libdir.parent / 'share/luajit-2.1/jit'
if not all((jit / name).is_file() for name in ('bc.lua', 'p.lua', 'v.lua', 'vmdef.lua')):
    raise SystemExit(f'LuaJIT modules missing in {jit}')

with tempfile.TemporaryDirectory(dir=build) as directory:
    stage = Path(directory) / 'stable'
    stage.mkdir()
    for relative, source in sources.items():
        dest = stage / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        if source.is_dir():
            shutil.copytree(source, dest)
        else:
            shutil.copy2(source, dest)
    generated_runtime = source_build / 'runtime'
    generated_files = [generated_runtime / 'doc/tags',
                       *generated_runtime.glob('pack/dist/opt/*/doc/tags')]
    for source in generated_files:
        dest = stage / 'runtime' / source.relative_to(generated_runtime)
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, dest)
    shutil.copytree(jit, stage / 'runtime/lua/jit', dirs_exist_ok=True)
    # rvim help (`runtime/doc/rvim*.txt`) + rebuilt `doc/tags`.
    subprocess.run([sys.executable, str(root / 'scripts/install_rvim_help.py'),
                    str(stage / 'runtime'), str(stage / 'bin/nvim')], cwd=root, check=True)
    revision = subprocess.check_output(['git', 'describe', '--always', '--dirty'],
                                       cwd=root, text=True)
    (stage / 'REVISION').write_text(revision)
    if use_pgo and args.source_dir is None:
        (stage / 'BUILD_MODE').write_text('pgo\n')
    stable = build / 'stable'
    backup = Path(directory) / 'previous'
    if stable.exists():
        stable.rename(backup)
    try:
        os.replace(stage, stable)
    except OSError:
        if backup.exists():
            backup.rename(stable)
        raise
def warm_published_binary(binary: Path) -> None:
    """Run the newly copied binary once so macOS first-exec policy and pages are warm."""
    env = {k: v for k, v in os.environ.items() if k != 'VIMRUNTIME'}
    try:
        subprocess.run(
            [str(binary), '--clean', '-u', 'NONE', '-i', 'NONE', '--headless', '+qa'],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=10,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        pass


# `rvim` is the launch command.
for name, target in (('rvim', 'build/stable/bin/nvim'), ('rvi', 'rvim')):  # rvi: deprecated alias, one release
    link = root / name
    if link.is_symlink() and os.readlink(link) == target:
        continue
    if link.exists() or link.is_symlink():
        link.unlink()
    link.symlink_to(target)
warm_published_binary(stable / 'bin/nvim')
mode_label = 'PGO development snapshot' if (use_pgo and args.source_dir is None) else 'development snapshot'
print(f'Verified {mode_label} published to rvim.')
