"""Rewrite patches/rust-core.patch from the pristine and patched Neovim sources."""
from pathlib import Path
from tempfile import TemporaryDirectory
import difflib, io, os, subprocess, sys
from pristine import ensure, root
old, new = ensure(), root / 'upstream/neovim'
patch = root / 'patches/rust-core.patch'
def source_files(tree):
    return {p.relative_to(tree) for p in (tree / 'src').rglob('*')
            if p.is_file() and p.suffix in ('.c', '.h', '.txt', '.lua')}

out = []
count = 0
for rel in sorted(source_files(old) | source_files(new)):
    a, b = old / rel, new / rel
    before = a.read_bytes() if a.exists() else b''
    after = b.read_bytes() if b.exists() else b''
    if a.exists() and b.exists() and before == after:
        continue
    count += 1
    path = rel.as_posix()
    out.append(f'diff --git a/{path} b/{path}\n'.encode())
    if not a.exists():
        out.append(b'new file mode 100644\n')
    elif not b.exists():
        out.append(b'deleted file mode 100644\n')
    for line in difflib.diff_bytes(difflib.unified_diff,
                                   io.BytesIO(before).readlines(), io.BytesIO(after).readlines(),
                                   f'a/{path}'.encode() if a.exists() else b'/dev/null',
                                   f'b/{path}'.encode() if b.exists() else b'/dev/null'):
        out.append(line)
        if not line.endswith(b'\n'):
            out.append(b'\n\\ No newline at end of file\n')
with TemporaryDirectory(dir=patch.parent) as directory:
    candidate = Path(directory) / patch.name
    candidate.write_bytes(b''.join(out))
    env = os.environ | {'GIT_CEILING_DIRECTORIES': str(root)}
    def check(cwd, *options):
        return subprocess.run(['git', 'apply', '--no-index', '--check', *options, str(candidate)],
                              cwd=cwd, env=env, capture_output=True)
    for cwd, options in ((old, ()), (new, ('--reverse',))):
        result = check(cwd, *options)
        if result.returncode:
            sys.exit(f'Patch check failed in {cwd}: {result.stderr.decode()}')
    candidate.replace(patch)
print(f'Patch regenerated: {count} files.')
