#!/usr/bin/env python3
"""Crate-split visibility lever: widen core items named by the compiler error list.

usage: crate_split_widen_visibility.py <cargo-check-log> <repo-root>
Run `cargo check --offline --locked --all-targets > log 2>&1`, then this script, repeat until clean.
Handles E0603/E0624/E0616 (defined-here sites, use-lists, struct/union fields), private types and
E0451 field lists. Never edits generated files under target/; prints MANUAL lines for the rest."""
import re, sys, os, subprocess
log = open(sys.argv[1]).read(); root = sys.argv[2]

def fix(p):
    return os.path.join(root,'crates',p[len('crates/state/../'):]) if p.startswith('crates/state/../') else (p if p.startswith('/') else os.path.join(root,p))
edits={}; manual=[]; fields=set()
for b in re.split(r'\n(?=error)',log):
    if not re.match(r'error\[E06(03|24|16)\]',b): continue
    m=re.search(r'defined here\n\s*(?:-->|:::) ([^:\n]+):(\d+):\d+',b) or re.search(r'(?:-->|:::) ([^:\n]+):(\d+):\d+\n(?:[^\n]*\n){1,3}[^\n]*defined here',b)
    if m: edits.setdefault(fix(m.group(1)),set()).add(int(m.group(2))); continue
    f=re.match(r'error\[E0616\]: field `(\w+)` of struct `([\w:]+)`',b)
    if f: fields.add((f.group(2).split('::')[-1],f.group(1))); continue
    manual.append(b.splitlines()[0])
for st,fl in fields:
    r=subprocess.run(['grep','-rlE',rf'struct {st}\b',os.path.join(root,'crates/core/src'),os.path.join(root,'crates/state/src')],capture_output=True,text=True).stdout.split()
    done=False
    for path in r:
        L=open(path).read().split('\n')
        for i,l in enumerate(L):
            if re.search(rf'struct {st}\b',l):
                for j in range(i,min(i+200,len(L))):
                    if re.match(rf'\s*(pub\([^)]*\) )?{fl}\s*:',L[j]):
                        edits.setdefault(path,set()).add(j+1); done=True; break
                    if L[j].startswith('}'): break
    if not done: manual.append(f'field {st}.{fl}')
n=0
for path,lines in edits.items():
    if '/target/' in path: manual.append('generated '+path); continue
    L=open(path).read().split('\n')
    for ln in sorted(lines):
        s=L[ln-1]
        k=ln-1
        if not re.match(r'\s*(pub(\([^)]*\) )?)?(use|const|static|fn|unsafe|struct|type|enum|mod|trait|extern|[a-z_][a-z0-9_]*\s*:)',s) or re.match(r'\s*(pub(\([^)]*\) )?)?use ',s):
            while k>0 and not re.match(r'\s*(pub(\([^)]*\) )?)?use ',L[k]): k-=1
            if re.match(r'\s*pub use .*::\*;',L[k]): manual.append(f'GLOB {path}:{ln}'); continue
            t=re.sub(r'^(\s*)(pub\([^)]*\) |)use ',r'\1pub use ',L[k])
            if t!=L[k]: L[k]=t; n+=1
            continue
        t=re.sub(r'pub\((crate|super|in [^)]+)\) ','pub ',s,count=1)
        if t==s and not re.match(r'\s*pub ',s):
            t=re.sub(r'^(\s*)',r'\1pub ',s,count=1)
        if t!=s: L[ln-1]=t; n+=1
    open(path,'w').write('\n'.join(L))
print('edited',n)
for x in sorted(set(manual))[:25]: print('MANUAL',x)

# ---- pass 2: private types, E0451 field lists, private items by name

src=[os.path.join(root,'crates/core/src'),os.path.join(root,'crates/state/src')]
def files(): 
    return subprocess.run(['grep','-rlE','.',*src,'--include=*.rs'],capture_output=True,text=True).stdout.split()
ALL=files(); n=0; manual=[]
def widen_def(kind_re,name):
    global n; hit=False
    for p in ALL:
        L=open(p).read().split('\n'); ch=False
        for i,l in enumerate(L):
            if re.match(rf'\s*pub\((crate|super)\) ({kind_re}) {name}\b',l):
                L[i]=re.sub(r'pub\((crate|super)\) ','pub ',l,1); ch=hit=True; n+=1
        if ch: open(p,'w').write('\n'.join(L))
    return hit
def widen_fields(struct,fields):
    global n; hit=False
    for p in ALL:
        L=open(p).read().split('\n'); ch=False
        for i,l in enumerate(L):
            if re.search(rf'\b(struct|union) {struct}\b',l):
                for j in range(i,min(i+300,len(L))):
                    for f in fields:
                        if re.match(rf'\s*pub\((crate|super)\) {f}\s*:',L[j]) or re.match(rf'\s+{f}\s*:',L[j]) and not L[j].lstrip().startswith('pub'):
                            L[j]=re.sub(r'^(\s*)(pub\((crate|super)\) )?',r'\1pub ',L[j],1); ch=hit=True; n+=1
                    if L[j].startswith('}'): break
        if ch: open(p,'w').write('\n'.join(L))
    return hit
for m in re.finditer(r'error: type `([\w:]+)` is private',log):
    nm=m.group(1).split('::')[-1]
    if not widen_def('struct|enum|type|union',nm): manual.append('type '+m.group(1))
for m in re.finditer(r'error\[E0451\]: fields? (.*?) of (?:struct|union) `(\w+)` (?:is|are) private',log):
    fs=re.findall(r'`(\w+)`',m.group(1))
    if not widen_fields(m.group(2),fs): manual.append(f'fields {m.group(2)} {fs}')
for m in re.finditer(r'error\[E0603\]: (?:module|struct|enum|function|type alias|constant|static|trait) `(\w+)` is private',log):
    if not widen_def('mod|struct|enum|fn|unsafe fn|type|const|static|trait',m.group(1)): manual.append('item '+m.group(1))
print('edited',n)
for x in sorted(set(manual)): print('MANUAL',x)
