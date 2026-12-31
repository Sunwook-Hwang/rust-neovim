"""Compare evaluator behavior and diagnostics through the actual C and Rust editors."""
from pathlib import Path
from probe_differences import report_differences
from install_rvim_help import stage
import argparse, json, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root/'build/baseline/bin/nvim')
parser.add_argument("--probe", type=Path, default=root/"tests/regex_probe.lua")
parser.add_argument('--lua-script', action='store_true', help='Run the probe in standalone -l mode')
args = parser.parse_args()
reports = {}
runtime_dir = tempfile.TemporaryDirectory(dir=root/'build')
runtime = stage(Path(runtime_dir.name), args.baseline_binary.resolve())
for name, binary in {'baseline': args.baseline_binary.resolve(), 'reovim': root/'build/reovim/bin/nvim'}.items():
    with tempfile.TemporaryDirectory(dir=root/'build') as directory:
        env = os.environ | {'VIMRUNTIME': str(runtime),
                            'REOVIM_REPORT': directory+'/report',
                            'REOVIM_EVAL_EMPTY': '', 'XDG_STATE_HOME': directory+'/state',
                            'XDG_CACHE_HOME': directory+'/cache'}
        env.pop('REOVIM_EVAL_MISSING', None)
        command = [str(binary), '--headless', '-u', 'NONE', '-i', 'NONE']
        if args.lua_script:
            command += ['-l', str(args.probe.resolve())]
        else:
            command += ['-c', 'lua local ok, err = xpcall(function() dofile('+json.dumps(str(args.probe.resolve()), ensure_ascii=False)
                        +') end, debug.traceback); if not ok then io.stderr:write(tostring(err)); vim.cmd("cquit 1") end']
        result = subprocess.run(command, env=env, cwd=directory, capture_output=True, text=True, timeout=120)
        if result.returncode:
            raise RuntimeError(f'{name} exited {result.returncode}: {result.stderr}')
        reports[name] = json.loads(Path(directory+'/report').read_text())
        (root/'results').mkdir(exist_ok=True)
        (root/'results'/f'{name}-regex.json').write_text(json.dumps(reports[name]))
if reports['baseline'] != reports['reovim']:
    def show(record):
        # Probes record [ok, hex], [label, ok, hex] or plain values; decode only the hex text.
        if not isinstance(record, list):
            return [record]
        if len(record) in (2, 3) and isinstance(record[-2], bool) and isinstance(record[-1], str):
            try:
                return [*record[:-1], bytes.fromhex(record[-1]).decode(errors="replace")]
            except ValueError:
                pass
        return record
    count = report_differences(reports['baseline'], reports['reovim'], show)
    raise SystemExit(f'Regex mismatch: {count} cases; lengths {len(reports["baseline"])} / {len(reports["reovim"])}')
print(f'{len(reports["baseline"])} regex cases matched ({args.probe.name}).')
