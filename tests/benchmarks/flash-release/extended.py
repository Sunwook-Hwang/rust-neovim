"""Additional dotfiles protocols: Git, ctags, answered startup and render variants."""
import argparse, hashlib, inspect, json, os, shutil, statistics, subprocess, tempfile
from pathlib import Path
import editor_performance as bench
from editor_ctags_performance import EXTRA

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--core-result', type=Path, required=True)
parser.add_argument('--config', type=Path, required=True)
parser.add_argument('--output', type=Path, required=True)
args = parser.parse_args()
core = json.loads(args.core_result.read_text())
base = Path(tempfile.mkdtemp(prefix='flash-release-extended-'))
config = base/'config'
shutil.copytree(args.config, config)
manifest = {str(p.relative_to(config)): hashlib.sha256(p.read_bytes()).hexdigest() for p in config.rglob('*') if p.is_file()}
assert manifest == core['config_manifest'], 'FLASH config differs from core study'
project = base/'project'; project.mkdir()
subprocess.run(['git', 'init', '-q', str(project)], check=True)
bench.ROOT = project; bench.PROFILES['flash'] = config/'init.lua'
bench.DRIVER = bench.DRIVER.replace('redraw!', 'redraw')
normal_which = shutil.which
report = {k: core[k] for k in ('release', 'platform', 'hardware', 'macos', 'binary_sha256', 'versions', 'config_commit', 'config_manifest')}
report.update(runs={}, summary={}, fixtures={}, order=[], temporary_directory=str(base), core_driver_sha256=core['driver_sha256'])
report['harness_manifest'] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in Path(__file__).parent.glob('*.py')}

def persist():
    for case, profiles in report['runs'].items():
        report['summary'][case] = {profile: {k: {'median': statistics.median(r[k] for r in runs), 'min': min(r[k] for r in runs), 'max': max(r[k] for r in runs)} for k, v in runs[0].items() if isinstance(v, (int, float)) and (k.endswith('_ms') or k.endswith('_mib'))} for profile, runs in profiles.items() if runs}
    args.output.write_text(json.dumps(report, ensure_ascii=False, indent=2)+'\n')
serial = 0
def measure(case, fixture, driver, runner=bench.run):
    global serial
    (base/'driver.vim').write_text(driver)
    report['fixtures'][case] = {'sha256': hashlib.sha256(fixture.read_bytes()).hexdigest(), 'bytes': fixture.stat().st_size, 'lines': len(fixture.read_text().splitlines()), 'driver_sha256': hashlib.sha256(driver.encode()).hexdigest()}
    report['runs'][case] = {'neovim': [], 'ruvi': []}
    for rep in range(7):
        for profile in (['neovim', 'ruvi'] if rep % 2 == 0 else ['ruvi', 'neovim']):
            serial += 1
            bench.shutil.which = lambda name: core['executables'][profile] if name == 'nvim' else normal_which(name)
            try: data = runner('flash', fixture, base, serial)
            finally: bench.shutil.which = normal_which
            report['runs'][case][profile].append(data)
            report['order'].append({'case': case, 'profile': profile, 'repetition': rep+1})
            persist()
            print(case, profile, rep+1, 'cursor', round(data['cursor_600_ms'], 2), flush=True)

# Real current FLASH git.lua bytes, tracked in an isolated project; never edit dotfiles.
fixture = project/'git.lua'; shutil.copyfile(config/'lua/git.lua', fixture)
subprocess.run(['git', '-C', str(project), 'add', 'git.lua'], check=True)
subprocess.run(['git', '-C', str(project), '-c', 'user.name=Benchmark', '-c', 'user.email=benchmark@localhost', 'commit', '-qm', 'Fixture'], check=True)
measure('tracked_git', fixture, bench.DRIVER)
# Actual mapped gd: first index and 20 validated warm jumps.
for i in range(100):
    (project/f'module_{i:03}.py').write_text(''.join(f'def function_{i:03}_{j:03}(value=0):\n    return value + {j}\n\n' for j in range(10)))
fixture = project/'ctags_main.py'; fixture.write_text('function_099_009()\n'+''.join(f'value_{i} = {i}\n' for i in range(1, 2000)))
report['ctags'] = subprocess.check_output(['ctags', '--version'], text=True)
measure('ctags', fixture, bench.DRIVER.replace("timer_start(500, function('BenchRun'))", "timer_start(500, function('BenchTags'))")+EXTRA.replace('redraw!', 'redraw'))
# Terminal-query startup comparison is separate from unanswered PTY startup markers.
def respond(output, master, counts):
    replies = {b'\x1b]11;?': b'\x1b]11;rgb:0000/0000/0000\x1b\\',
               b'\x1b]10;?': b'\x1b]10;rgb:ffff/ffff/ffff\x1b\\',
               b'\x1b[c': b'\x1b[?1;2c', b'\x1b[0c': b'\x1b[?1;2c',
               b'\x1b[?2026$p': b'\x1b[?2026;2$y', b'\x1b[6n': b'\x1b[1;1R'}
    for query, reply in replies.items():
        key = query.hex(); seen = output.count(query)
        for _ in range(seen-counts.get(key, 0)): os.write(master, reply)
        counts[key] = seen
source = inspect.getsource(bench.run)
source = source.replace('output=bytearray(); startup=None;', 'output=bytearray(); response_counts={}; startup=None;')
source = source.replace('try: output.extend(os.read(master,65536))', 'try:\n                    output.extend(os.read(master,65536))\n                    if startup is None: respond(output, master, response_counts)')
source = source.replace('data=json.loads(result.read_text())', "data=json.loads(result.read_text()); data['terminal_response_counts']=response_counts")
context = dict(bench.__dict__, respond=respond)
exec(source, context)
fixture = project/'startup.py'; fixture.write_text(''.join(f'value_{i} = {i}\n' for i in range(2000)))
measure('answered_startup', fixture, bench.DRIVER, context['run'])
# Union of the separate render-cost and lag probes, seven fresh pairs per variant.
fixture = project/'render.py'
fixture.write_text(''.join(f'def func_{i}(value: int):\n    # comment\n    if value > 0:\n        return str(value)\n\n' for i in range(400)))
variants = {'default': '', 'syntax_off': 'syntax off', 'cursorline_off': 'set nocursorline',
            'indent_off': r'set listchars-=leadmultispace:┊\ \ \ ', 'cursorcolumn_off': 'set nocursorcolumn',
            'syntax_and_column_off': 'set nocursorcolumn\nsyntax off'}
report['render_variants'] = variants
for variant, command in variants.items():
    measure('render_'+variant, fixture, bench.DRIVER.replace('  try\n', '  try\n'+command+'\n', 1))
for profile, binary in [('neovim', Path(core['executables']['neovim'])), ('ruvi', Path(core['executables']['ruvi']).resolve().parent/'usr/bin/nvim')]:
    assert hashlib.sha256(binary.read_bytes()).hexdigest() == core['binary_sha256'][profile]
assert {str(p.relative_to(config)): hashlib.sha256(p.read_bytes()).hexdigest() for p in config.rglob('*') if p.is_file()} == manifest
report['binary_and_config_unchanged'] = True
persist()
print('RESULT', args.output, flush=True)
