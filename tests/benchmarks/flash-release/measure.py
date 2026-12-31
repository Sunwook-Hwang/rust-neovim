"""Reproduce dotfiles' paired FLASH E2E protocol against a portable release."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--config', type=Path, required=True, help='FLASH config directory containing init.lua')
parser.add_argument('--neovim', type=Path, required=True)
parser.add_argument('--ruvi', type=Path, required=True, help='Portable package launcher')
parser.add_argument('--binary', type=Path, required=True, help='Actual portable usr/bin/nvim')
parser.add_argument('--output', type=Path, required=True)
parser.add_argument('--runs', type=int, default=7)
args = parser.parse_args()
import editor_performance as bench
import editor_lsp_performance as lsp

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def config_manifest(root):
    return {str(p.relative_to(root)): sha(p) for p in sorted(root.rglob('*')) if p.is_file()}

base = Path(tempfile.mkdtemp(prefix='flash-release-e2e-'))
config = base/'flash-config'
original_manifest = config_manifest(args.config)
shutil.copytree(args.config, config)
assert config_manifest(config) == original_manifest
project = base/'project'
project.mkdir()
subprocess.run(['git', 'init', '-q', str(project)], check=True)
bench.ROOT = project
bench.PROFILES['flash'] = config/'init.lua'
lsp.run.__globals__['ROOT'] = project
bench.DRIVER = bench.DRIVER.replace('redraw!', 'redraw')
lsp.LUA = lsp.LUA.replace('redraw!', 'redraw')
normal_which = shutil.which
executables = {'neovim': str(args.neovim.resolve()), 'ruvi': str(args.ruvi.absolute())}
binaries = {'neovim': args.neovim.resolve(), 'ruvi': args.binary.resolve()}
binary_hashes = {k: sha(p) for k, p in binaries.items()}
package = args.binary.resolve().parents[2]
report = {
    'started_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
    'release': json.loads((package/'RELEASE.json').read_text()),
    'platform': platform.platform(),
    'hardware': {name: subprocess.check_output(['sysctl', '-n', name], text=True).strip()
                 for name in ('hw.model', 'hw.memsize', 'hw.ncpu', 'machdep.cpu.brand_string')},
    'macos': subprocess.check_output(['sw_vers'], text=True),
    'executables': executables, 'binary_sha256': binary_hashes,
    'versions': {k: subprocess.check_output([v, '--version'], text=True) for k, v in executables.items()},
    'config_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=args.config, text=True).strip(),
    'config_status': subprocess.check_output(['git', 'status', '--porcelain', '--', '.'], cwd=args.config, text=True),
    'config_manifest': original_manifest,
    'harness_manifest': {p.name: sha(p) for p in Path(__file__).parent.glob('*.py')},
    'conditions': {'runs_per_case': args.runs, 'alternating_order': True, 'tty_rows': 40,
                   'tty_columns': 120, 'redraw': 'incremental', 'state': 'isolated per process',
                   'startup': 'internal marker; polling and launcher included; warm filesystem cache',
                   'event_loop': '100 steps with a 1 ms timer requested for each step'},
    'driver_sha256': hashlib.sha256(bench.DRIVER.encode()).hexdigest(),
    'ty': subprocess.check_output([lsp.TY, '--version'], text=True).strip(),
    'python': subprocess.check_output([lsp.PYTHON, '--version'], text=True).strip(),
    'runs': {}, 'summary': {}, 'order': [], 'fixtures': {}, 'temporary_directory': str(base)
}
args.output.parent.mkdir(parents=True, exist_ok=True)
def persist():
    for case, profiles in report['runs'].items():
        report['summary'][case] = {profile: {
            key: {'median': statistics.median([r[key] for r in runs]),
                  'min': min(r[key] for r in runs), 'max': max(r[key] for r in runs)}
            for key, value in runs[0].items()
            if isinstance(value, (int, float)) and (key.endswith('_ms') or key.endswith('_mib'))
        } for profile, runs in profiles.items() if runs}
    args.output.write_text(json.dumps(report, ensure_ascii=False, indent=2)+'\n')

serial = 0
def measure(case, fixture, lsp_mode=False):
    global serial
    report['fixtures'][case] = {'sha256': sha(fixture), 'bytes': fixture.stat().st_size,
                                'lines': len(fixture.read_text().splitlines())}
    report['runs'][case] = {'neovim': [], 'ruvi': []}
    for repetition in range(args.runs):
        for profile in (['neovim', 'ruvi'] if repetition % 2 == 0 else ['ruvi', 'neovim']):
            serial += 1
            bench.shutil.which = lambda name: executables[profile] if name == 'nvim' else normal_which(name)
            try:
                data = (lsp.run if lsp_mode else bench.run)('flash', fixture, base, serial)
            finally:
                bench.shutil.which = normal_which
            report['runs'][case][profile].append(data)
            report['order'].append({'case': case, 'profile': profile, 'repetition': repetition + 1})
            persist()
            print(case, profile, repetition+1, 'cursor', round(data['cursor_600_ms'], 2),
                  'edit', round(data['edits_100_ms'], 2), 'peak', round(data['peak_rss_mib'], 2), flush=True)

(base/'driver.vim').write_text(bench.DRIVER)
for case, lines, unicode in [('python_2k', 2000, False), ('unicode_2k', 2000, True), ('large_60k', 60000, False)]:
    fixture = project/(case+'.py')
    fixture.write_text(''.join(f'value_{i} = '+(repr('한글🙂é '*20) if unicode else str(i))+'\n' for i in range(lines)))
    measure(case, fixture)

(base/'lsp.lua').write_text(lsp.LUA)
driver = bench.DRIVER.replace("timer_start(500, function('BenchRun'))", "timer_start(500, function('BenchLsp'))")
driver += '\nfunction! BenchLsp(timer) abort\nlua dofile('+json.dumps(str(base/'lsp.lua'))+')\nendfunction\n'
(base/'driver.vim').write_text(driver)
(project/'pyproject.toml').write_text('[project]\nname = "benchmark"\nversion = "0.0.0"\nrequires-python = ">=3.14"\n')
for i in range(100):
    (project/f'module_{i:03}.py').write_text(''.join(f'def function_{i:03}_{j:03}(value: int = 0) -> int:\n    return value + {j}\n\n' for j in range(10)))
fixture = project/'main.py'
fixture.write_text('from module_099 import function_099_009\nanswer = function_099_009(3)\n'+''.join(f'value_{i} = {i}\n' for i in range(2, 2000)))
os.environ.update(BENCH_TY=lsp.TY, BENCH_PYTHON=lsp.PYTHON)
os.environ.pop('CONDA_PREFIX', None)
os.environ.pop('VIRTUAL_ENV', None)
measure('ty_lsp', fixture, True)
reference = report['runs']['ty_lsp']['neovim'][0]
for field in ('client_capabilities', 'server_capabilities', 'settings', 'sync_kind', 'python', 'ty_command'):
    assert all(r[field] == reference[field] for runs in report['runs']['ty_lsp'].values() for r in runs), field
assert all(sha(p) == binary_hashes[k] for k, p in binaries.items()), 'binary changed during measurement'
assert config_manifest(config) == original_manifest, 'frozen config changed'
report['matched_lsp_conditions_verified'] = True
report['binary_and_frozen_config_unchanged'] = True
report['completed_at'] = datetime.datetime.now(datetime.timezone.utc).isoformat()
persist()
print('RESULT', args.output, flush=True)
