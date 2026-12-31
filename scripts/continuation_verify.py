"""Compare evaluator behavior and diagnostics through the actual C and Rust editors."""
from pathlib import Path
from probe_differences import report_differences
import argparse, json, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root/'build/baseline/bin/nvim')
args = parser.parse_args()
reports = {}
for name, binary in {'baseline': args.baseline_binary.resolve(), 'reovim': root/'build/reovim/bin/nvim'}.items():
    with tempfile.TemporaryDirectory(dir=root/'build') as directory:
        env = os.environ | {'VIMRUNTIME': str(root/'runtime'),
                            'REOVIM_REPORT': directory+'/report',
                            'REOVIM_EVAL_EMPTY': '', 'XDG_STATE_HOME': directory+'/state',
                            'XDG_CACHE_HOME': directory+'/cache'}
        env.pop('REOVIM_EVAL_MISSING', None)
        result = subprocess.run([str(binary), '--headless', '-u', 'NONE', '-i', 'NONE', '-c',
            'lua local ok, err = xpcall(function() dofile('+json.dumps(str(root/'tests/continuation_probe.lua'), ensure_ascii=False)
            +') end, debug.traceback); if not ok then io.stderr:write(tostring(err)); vim.cmd("cquit 1") end'],
            env=env, cwd=directory, capture_output=True, text=True, timeout=120)
        if result.returncode:
            raise RuntimeError(f'{name} exited {result.returncode}: {result.stderr}')
        reports[name] = json.loads(Path(directory+'/report').read_text())
        (root/'results').mkdir(exist_ok=True)
        (root/'results'/f'{name}-continuation.json').write_text(json.dumps(reports[name]))
if reports['baseline'] != reports['reovim']:
    count = report_differences(reports['baseline'], reports['reovim'], lambda row: [row[0], bytes.fromhex(row[1]).decode(errors="replace")])
    raise SystemExit(f'Continuation mismatch: {count} cases; lengths {len(reports["baseline"])} / {len(reports["reovim"])}')
print(f'{len(reports["baseline"])} continuation cases matched: names, escapes, text slices, option parsing, ownership, variable controllers, folds and codecs.')
