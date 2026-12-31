"""Compare new call/builtin contracts, without editor E2E workloads."""
from pathlib import Path
import json, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
reports = {}
for name, binary in {'c': root/'build/baseline/bin/nvim', 'rust': root/'build/reovim/bin/nvim'}.items():
    with tempfile.TemporaryDirectory(dir=root/'build') as directory:
        env = os.environ | {'VIMRUNTIME': str(root/'upstream/neovim/runtime'),
                            'REOVIM_REPORT': directory+'/report',
                            'REOVIM_FUNCTION_BACKEND': name,
                            'XDG_STATE_HOME': directory+'/state',
                            'XDG_CACHE_HOME': directory+'/cache'}
        command = 'lua local ok,err=pcall(dofile,'+json.dumps(str(root/'tests/user_function_probe.lua'), ensure_ascii=False)+'); if not ok then io.stderr:write(tostring(err)); vim.cmd("cquit 1") end'
        result = subprocess.run([str(binary), '--headless', '-u', 'NONE', '-i', 'NONE', '-c', command], env=env, cwd=directory, capture_output=True, text=True, timeout=60)
        if result.returncode:
            raise RuntimeError(f'{name}: {result.returncode}: {result.stderr}')
        reports[name] = json.loads(Path(directory+'/report').read_text())
out = root/'build/user-function-contracts'; out.mkdir(exist_ok=True)
(out/'results.json').write_text(json.dumps(reports, ensure_ascii=False, indent=2))
if reports['c'] != reports['rust']:
    for c, r in zip(reports['c'], reports['rust']):
        if c != r:
            print('C:', c, 'Rust:', r)
    raise SystemExit('Function contract mismatch')
print(f'{len(reports["c"])} user-call/builtin contracts matched')
