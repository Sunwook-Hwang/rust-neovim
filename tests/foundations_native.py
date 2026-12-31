"""Pinned native function fixtures for the foundations C/Rust comparisons."""
import re
from pathlib import Path

def functions(path):
 s=Path(path).read_text();found={}
 pattern=r'^([A-Za-z_][^\n;{}]*?\b([A-Za-z_]\w*)\([^;{}]*?\))(?:[ \t]+FUNC_ATTR_[^\n;{}]*)?\n(?:  [^\n;{}]*\n)*\{'
 for m in re.finditer(pattern,s,re.M):
  pos=m.end();depth=1
  while depth:
   c=s[pos]
   if s.startswith('//',pos):pos=s.index('\n',pos);continue
   if s.startswith('/*',pos):pos=s.index('*/',pos+2)+2;continue
   if c in '\"\'':
    quote=c;pos+=1
    while pos<len(s):
     if s[pos]=='\\':pos+=2;continue
     if s[pos]==quote:pos+=1;break
     pos+=1
    continue
   if c=='{':depth+=1
   elif c=='}':depth-=1
   pos+=1
  found[m[2]]=(m.start(),pos,m[1],s[m.end():pos-1],s[m.start():pos])
 return found


def original_source():
    """Reverse the checked-in patch in an isolated, disposable source copy."""
    import fcntl
    import os
    import shutil
    import subprocess
    root = Path(__file__).resolve().parents[1]
    target = root / 'build/foundations-reference'
    marker = target / '.patch-sha256'
    import hashlib
    patch = root / 'patches/rust-core.patch'
    digest = hashlib.sha256(patch.read_bytes()).hexdigest()
    target.parent.mkdir(parents=True, exist_ok=True)
    with (target.parent / '.foundations-reference.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not marker.exists() or marker.read_text().strip() != digest:
            if target.exists():
                shutil.rmtree(target)
            target.mkdir(parents=True)
            shutil.copytree(root / 'upstream/neovim/src/nvim', target / 'src/nvim')
            subprocess.run(['git', 'apply', '--no-index', '--reverse',
                            '--include=src/nvim/*', str(patch)], cwd=target,
                           env=os.environ | {'GIT_CEILING_DIRECTORIES': str(target.parent)},
                           check=True)
            marker.write_text(digest + '\n')
    return target / 'src/nvim'
