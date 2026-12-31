"""Verify a released portable `rvim` loads user config through direct and symlink invocation."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

image = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory(prefix='rvi-config-') as directory:
    root = Path(directory).resolve()
    config = root / 'config'
    for appname in ('nvim', 'custom'):
        folder = config / appname
        folder.mkdir(parents=True)
        (folder / 'init.lua').write_text(f"vim.g.portable_config_marker = '{appname}'\n")
    if not os.access(image, os.X_OK):
        staged = root / 'download'
        staged.mkdir()
        executable_copy = staged / image.name
        shutil.copyfile(image, executable_copy)
        executable_copy.chmod(0o700)
        image = executable_copy.resolve()
    bindir = root / 'bin'
    bindir.mkdir()
    (bindir / 'rvim').symlink_to(image)
    spaced = root / 'directory with spaces'
    spaced.mkdir()
    (spaced / 'rvim').symlink_to(image)
    relative = root / 'relative-rvi'
    relative.symlink_to(os.path.relpath(image, root))
    env = os.environ.copy()
    env.pop('NVIM_APPNAME', None)
    env.pop('VIMINIT', None)
    env.pop('EXINIT', None)
    env.update(XDG_CONFIG_HOME=str(config),
               XDG_DATA_HOME=str(root / 'data'), XDG_STATE_HOME=str(root / 'state'),
               XDG_CACHE_HOME=str(root / 'cache'), NVIM_LOG_FILE=str(root / 'nvim.log'),
               PATH=str(bindir) + os.pathsep + env['PATH'])
    for name, executable in [('direct', str(image)), ('absolute-link', str(bindir / 'rvim')),
                             ('PATH-link', 'rvim'), ('relative-link', str(relative)),
                             ('space-directory-link', str(spaced / 'rvim'))]:
        for appname in ('nvim', 'custom'):
            current_env = env | ({'NVIM_APPNAME': appname} if appname == 'custom' else {})
            expression = f"if vim.g.portable_config_marker ~= '{appname}' then print(vim.inspect({{config=vim.fn.stdpath('config'), vimrc=vim.env.MYVIMRC, marker=vim.g.portable_config_marker}})); vim.cmd('cquit') end; print('config loaded: {name}/{appname}')"
            run = subprocess.run([executable, '--headless', '-i', 'NONE', '+lua ' + expression, '+qa'],
                                 env=current_env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                 text=True, timeout=60)
            marker = f'config loaded: {name}/{appname}'
            if run.returncode or marker not in run.stdout.splitlines():
                sys.exit(f'{name}/{appname} did not confirm config loading:\n{run.stdout}')
    print('All 10 direct/symlink default/custom config checks passed')
