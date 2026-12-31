"""Run unmodified upstream assertions over stdio RPC without a test-ID logging listener."""
from pathlib import Path
import argparse, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('tests', nargs='+', help='Upstream test paths, relative to upstream/neovim')
parser.add_argument('--binary', type=Path, default=root/'build/reovim/bin/nvim')
args = parser.parse_args()
upstream = root/'upstream/neovim'
binary = args.binary.resolve()
with tempfile.TemporaryDirectory(prefix='functional-stdio-', dir=root/'build') as directory:
    work = Path(directory)
    for name in ('runtime', 'src', 'test', 'README.md'):
        (work/name).symlink_to(upstream/name)
    (work/'tmp').mkdir()
    env = os.environ | {'REOVIM_UPSTREAM_ROOT': str(upstream), 'NVIM_TEST': '1',
                        'NVIM_PRG': str(binary), 'VIMRUNTIME': str(upstream/'runtime'),
                        'LC_ALL': 'en_US.UTF-8', 'NVIM_LOG_FILE': str(work/'nvim.log'),
                        'TMPDIR': str(work/'tmp'), 'SHELL': 'sh', 'HISTFILE': '/dev/null',
                        'XDG_CONFIG_HOME': str(work/'config'), 'XDG_DATA_HOME': str(work/'share'),
                        'XDG_STATE_HOME': str(work/'state'), 'XDG_CACHE_HOME': str(work/'cache'),
                        'NVIM_RPLUGIN_MANIFEST': str(work/'manifest')}
    for name in ('NVIM', 'TMUX', 'XDG_DATA_DIRS'):
        env.pop(name, None)
    command = [str(binary), '-ll', str(upstream/'test/runner.lua'), '-v',
               '--summary-file=-', '--helper='+str(root/'tests/functional_stdio_preload.lua'),
               '--lpath='+str(binary.parents[1]/'?.lua'),
               '--lpath='+str(root/'build/reovim/?.lua'),
               '--lpath='+str(upstream/'src/?.lua'), '--lpath='+str(upstream/'runtime/lua/?.lua'),
               '--lpath=?.lua', *args.tests]
    process = subprocess.run(command, cwd=work, env=env, timeout=1200)
    raise SystemExit(process.returncode)
