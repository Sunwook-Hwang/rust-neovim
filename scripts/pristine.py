"""Locate (downloading once) an unpatched copy of the pinned Neovim sources."""
from pathlib import Path
import errno, shutil, tarfile, tempfile, urllib.request
root = Path(__file__).resolve().parents[1]
revision = '5885a30e1e1225349079e7a1c4a3848aa8e43e42'
pristine = root / 'build/pristine/neovim'

def ensure():
    if not pristine.exists():
        pristine.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=pristine.parent) as directory:
            archive = Path(directory) / 'neovim.tar.gz'
            url = f'https://github.com/neovim/neovim/archive/{revision}.tar.gz'
            with urllib.request.urlopen(url, timeout=60) as response, archive.open('wb') as output:
                shutil.copyfileobj(response, output)
            with tarfile.open(archive) as bundle:
                bundle.extractall(directory, filter='data')
            try:
                (Path(directory) / f'neovim-{revision}').rename(pristine)
            except OSError as error:
                # Another caller may have published its complete tree first.
                if error.errno not in (errno.EEXIST, errno.ENOTEMPTY) or not pristine.is_dir():
                    raise
    return pristine
