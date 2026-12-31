# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare new render hosts and shared storage with actual native C layouts."""
from pathlib import Path
import argparse
import os
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument('--no-sanitize', action='store_true', help='Run ABI layout checks when the platform sanitizer runtime is unavailable')
parser.add_argument('--build-dir', default=os.environ.get('REOVIM_BUILD_DIR', ''), help='CMake build directory containing generated headers (default: build/reovim)')
args = parser.parse_args()
sanitizer_flags = [] if args.no_sanitize else ['-fsanitize=address,undefined']
linker_flags = ['-Wl,-dead_strip'] if sys.platform == 'darwin' else ['-Wl,--gc-sections', '-pthread']

root = Path(__file__).resolve().parents[1]
build_dir = Path(args.build_dir) if args.build_dir else root / 'build/reovim'
if not build_dir.is_absolute():
    build_dir = root / build_dir
output = root / 'build/abi'
output.mkdir(parents=True, exist_ok=True)
subprocess.run(['cargo', 'build', '--release', '--offline', '--locked'], cwd=root, check=True)
source = (root / 'tests/render_core_layout.c').read_text()
for name, filename, marker in [
    ('winlinevars_T', 'drawline.c', 'NATIVE_LINE_VARS'),
    ('HlGroup', 'highlight_group.c', 'NATIVE_HIGHLIGHT_GROUP'),
    ('UIEventCallback', 'ui.c', 'NATIVE_UI_CALLBACK'),
]:
    native = (root / 'upstream/neovim/src/nvim' / filename).read_text()
    end = native.index('} ' + name + ';') + len('} ' + name + ';')
    start = native.rfind('typedef struct {', 0, end)
    source = source.replace('/* ' + marker + ' */', native[start:end])
layout_source = output / 'render_core_layout.c'
layout_source.write_text(source)
subprocess.run([
    'cc', '-std=gnu11', '-O1', '-g', *sanitizer_flags,
    '-I/opt/homebrew/include', '-I' + str(build_dir / 'src/nvim/auto'),
    '-I' + str(root / 'upstream/neovim/src'), '-I' + str(root / 'tests/retired_headers'), '-I' + str(build_dir / 'include'),
    '-I' + str(build_dir / 'cmake.config'),
    str(layout_source), str(root / 'target/release/libreovim_core.a'), *linker_flags,
    '-o', str(output / 'render_core_layout'),
], check=True)
subprocess.run([str(output / 'render_core_layout')], check=True)
