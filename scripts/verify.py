"""Compare config smoke checks and paired headless benchmarks. No dependencies."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--config', type=Path, required=True)
parser.add_argument('--samples', type=int, default=11)
args = parser.parse_args()
config = args.config.expanduser().absolute()
if not config.is_file():
    parser.error(f'Config does not exist: {config}')
if args.samples < 3:
    parser.error('--samples must be at least 3')
binaries = {name: root / 'build' / name / 'bin/nvim' for name in ('baseline', 'reovim')}
for binary in binaries.values():
    if not binary.is_file():
        parser.error(f'Build first: {binary}')
results = root / 'results'
results.mkdir(exist_ok=True)

def run(name, init, script=None):
    with tempfile.TemporaryDirectory(dir=root / 'build') as directory:
        tmp = Path(directory)
        env = os.environ.copy()
        env.pop('REOVIM_WORKLOAD', None)
        env.pop('REOVIM_REPEATS', None)
        env.update(VIMRUNTIME=str(root / 'runtime'),
                   XDG_STATE_HOME=str(tmp / 'state'),
                   XDG_CACHE_HOME=str(tmp / 'cache'),
                   REOVIM_REPORT=str(tmp / 'report'))
        command = [str(binaries[name]), '--headless', '-i', 'NONE', '-u', str(init)]
        if script:
            script_path = json.dumps(str(root / 'tests' / script), ensure_ascii=False)
            command += ['-c', 'lua local ok, err = xpcall(function() dofile('
                        + script_path + ') end, debug.traceback); '
                        + "if not ok then io.stderr:write(err .. '\\n'); vim.cmd('cquit 1') end"]
        else:
            command += ['-c', "lua if vim.v.errmsg ~= '' then vim.cmd('cquit 1') end", '-c', 'qa!']
        start = time.perf_counter_ns()
        try:
            process = subprocess.run(command, env=env, cwd=tmp, capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired as error:
            raise RuntimeError(f'{name} timed out; stderr: {error.stderr!r}') from error
        elapsed = (time.perf_counter_ns() - start) / 1e6
        if process.returncode:
            raise RuntimeError(f'{name} failed ({process.returncode}):\n{process.stderr}')
        report = (tmp / 'report').read_text() if script else None
        return elapsed, report

def same_report(left, right):
    if isinstance(left, bool) or isinstance(right, bool):
        return left is right
    if isinstance(left, dict) and isinstance(right, dict):
        return left.keys() == right.keys() and all(same_report(left[k], right[k]) for k in left)
    if isinstance(left, list) and isinstance(right, list):
        return len(left) == len(right) and all(same_report(a, b) for a, b in zip(left, right))
    return left == right

snapshots = {}
for name in binaries:
    _, output = run(name, config, 'config_probe.lua')
    snapshots[name] = json.loads(output)
    (results / f'{name}-config.json').write_text(json.dumps(snapshots[name], ensure_ascii=False, indent=2))
if not same_report(snapshots['baseline'], snapshots['reovim']):
    baseline, candidate = snapshots['baseline'], snapshots['reovim']
    changed = sorted(key for key in baseline.keys() | candidate.keys()
                     if key not in baseline or key not in candidate or not same_report(baseline[key], candidate[key]))
    raise RuntimeError(f'Config behavior differs: {changed}; inspect results/*-config.json')
print('Config smoke check matched: options, mappings, commands, modules, edit/undo/search/split.')

runtime_reports = {}
for name in binaries:
    _, output = run(name, config, 'runtime_probe.lua')
    runtime_reports[name] = json.loads(output)
if not same_report(runtime_reports['baseline'], runtime_reports['reovim']):
    raise RuntimeError('File opening or Tree-sitter runtime behavior differs')
print('Runtime regression check passed: Lua file opening, parsing, highlighting and seven bundled parsers.')

unicode_reports = {}
for name in binaries:
    _, output = run(name, 'NONE', 'unicode_probe.lua')
    unicode_reports[name] = json.loads(output)
if not same_report(unicode_reports['baseline'], unicode_reports['reovim']):
    raise RuntimeError('Unicode widths/classes differ across options and custom cell widths')
print(f'Unicode pipeline check passed: {len(unicode_reports["baseline"])} option/class/width reports.')

text_reports = {}
for name in binaries:
    _, output = run(name, 'NONE', 'text_probe.lua')
    text_reports[name] = json.loads(output)
if not same_report(text_reports['baseline'], text_reports['reovim']):
    for index, (c, rust) in enumerate(zip(text_reports['baseline'], text_reports['reovim'])):
        if not same_report(c, rust):
            raise RuntimeError(f'Text core case {index} differs: C={c!r}, Rust={rust!r}')
    raise RuntimeError('Text core report lengths differ')
print(f'Text core check passed: {len(text_reports["baseline"])} numeric, Unicode, escape, key and path reports.')

dictionary_reports = {}
for name in binaries:
    _, output = run(name, config, 'dictionary_probe.lua')
    dictionary_reports[name] = json.loads(output)
if not same_report(dictionary_reports['baseline'], dictionary_reports['reovim']):
    raise RuntimeError('Dictionary behavior differs between C and Rust builds')
print('Dictionary regression check passed: growth, removal, reinsertion, collisions, map/filter, shrink.')

value_reports = {}
for name in binaries:
    _, output = run(name, 'NONE', 'value_probe.lua')
    value_reports[name] = json.loads(output)
if not same_report(value_reports['baseline'], value_reports['reovim']):
    for index, (c, rust) in enumerate(zip(value_reports['baseline'], value_reports['reovim'])):
        if not same_report(c, rust):
            raise RuntimeError(f'Value core case {index} differs: C={c!r}, Rust={rust!r}')
    raise RuntimeError('Value core report lengths differ')
print(f'Value core check passed: {len(value_reports["baseline"])} results including errors, aliases and cycles.')

expression_reports = {}
for name in binaries:
    _, output = run(name, 'NONE', 'expression_probe.lua')
    expression_reports[name] = json.loads(output)
if not same_report(expression_reports['baseline'], expression_reports['reovim']):
    for index, (c, rust) in enumerate(zip(expression_reports['baseline'], expression_reports['reovim'])):
        if not same_report(c, rust):
            raise RuntimeError(f'Expression core case {index} differs: C={c!r}, Rust={rust!r}')
    raise RuntimeError('Expression core report lengths differ')
print(f'Expression core check passed: {len(expression_reports["baseline"])} results including diagnostics, reentrant callbacks and watcher removal.')

search_reports = {}
for name in binaries:
    _, output = run(name, 'NONE', 'search_probe.lua')
    search_reports[name] = json.loads(output)
    (results / f'{name}-search.json').write_text(output)
if not same_report(search_reports['baseline'], search_reports['reovim']):
    for index, (baseline, rust) in enumerate(zip(search_reports['baseline'], search_reports['reovim'])):
        if not same_report(baseline, rust):
            raise RuntimeError(f'Search case {index} differs: C={baseline}, Rust={rust}')
    raise RuntimeError('Search report lengths differ')
print(f'Search regression check passed: {len(search_reports["baseline"])} reports across engines, '
      'case/magic flags, cursor positions, zero-width/multiline patterns, limits and cache.')

metrics = {workload: {name: [] for name in binaries} for workload in ('config_startup_ms', 'dictionary_ms')}
for workload in metrics:
    # Warm both executables once, then alternate order to reduce ordering bias.
    script = 'dictionary_bench.lua' if workload == 'dictionary_ms' else None
    init = 'NONE' if script else config
    for name in binaries:
        run(name, init, script)
    for index in range(args.samples):
        names = list(binaries) if index % 2 == 0 else list(reversed(binaries))
        for name in names:
            elapsed, output = run(name, init, script)
            metrics[workload][name].append(float(output) if script else elapsed)
core_names = ('buffer_load_ms', 'buffer_edit_ms', 'regex_search_ms', 'unicode_width_ms')
for workload in core_names:
    metrics[workload] = {name: [] for name in binaries}
for name in binaries:
    run(name, 'NONE', 'core_bench.lua')
for index in range(args.samples):
    names = list(binaries) if index % 2 == 0 else list(reversed(binaries))
    for name in names:
        _, output = run(name, 'NONE', 'core_bench.lua')
        sample = json.loads(output)
        if not sample or sample.keys() != set(core_names):
            raise ValueError(f"{name} benchmark metrics changed: {sorted(sample.keys() ^ set(core_names))}")
        for workload, value in sample.items():
            metrics[workload][name].append(value)
summary = {}
for workload, values in metrics.items():
    medians = {name: statistics.median(samples) for name, samples in values.items()}
    summary[workload] = {**medians, 'reovim_over_baseline': medians['reovim'] / medians['baseline']}
    print(f'{workload}: baseline={medians["baseline"]:.2f}, reovim={medians["reovim"]:.2f}')
(results / 'benchmark.json').write_text(json.dumps({
    'config': str(config), 'samples': args.samples, 'summary': summary, 'raw': metrics,
    'scope': 'Warm headless startup, dictionaries, 100k-line buffer load/edit/search and Unicode width; not interactive latency or full plugin compatibility.',
}, indent=2))
