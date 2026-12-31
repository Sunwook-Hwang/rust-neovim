"""FLASH --embed input latency and 60k-line open/edit/undo/close memory (harness v2).

Changes from v1:
- sampling starts only after the editor went quiet (--settle seconds minimum plus
  a quiet redraw window), so deferred startup work is not counted as input tail;
- every sample keeps its offset from attach (t_ms) and spike bursts are reported;
- the summary pools all runs per editor and also lists every run's p99, and a
  regression is only flagged when rvi is worse by >20% and >1 ms;
- default 6 pairs; provenance (binary, __TEXT incl. dylibs, config rev) recorded.
"""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import time

from harness import (UI, finish, paired_order, provenance, spawn, spike_bursts,  # noqa: F401 (UI re-exported)
                     summarize_samples, tail_regression)


def latency(ui, count, warmup=10):
    ui.lua("vim.api.nvim_buf_set_lines(0, 4, 5, false, {'local sample = 5'}); "
           "vim.api.nvim_win_set_cursor(0, {5, 2}); vim.cmd('normal! zt'); vim.cmd('redraw!')")
    ui.call('nvim_eval', '1')
    screen = ui.lua('return vim.fn.screenpos(vim.api.nvim_get_current_win(), 5, 3)')
    grid, row, col = 1, screen['row'] - 1, screen['col'] - 1
    samples = {'cursor': [], 'replace': []}
    offsets = {'cursor': [], 'replace': []}
    for i in range(count + warmup):
        right = i % 2 == 0
        pos = (grid, row, col + int(right))
        char = 'X' if (i // 2) % 2 == 0 else 'Y'
        move, move_t = ui.input('l' if right else 'h', 'cursor', pos)
        edit, edit_t = ui.input('r' + char, 'cell', pos, char)
        if i >= warmup:
            samples['cursor'].append(move)
            offsets['cursor'].append(move_t)
            samples['replace'].append(edit)
            offsets['replace'].append(edit_t)
    result = {}
    for name, values in samples.items():
        result[name] = summarize_samples(values)
        result[name]['samples_ms'] = values
        result[name]['t_ms'] = offsets[name]
        result[name]['bursts'] = spike_bursts(values)
    return result


OPEN = """
vim.cmd('split large.lua')
assert(vim.b.nopack_large_file and vim.api.nvim_buf_line_count(0) == 60000)
vim.api.nvim_win_set_cursor(0, {30000, 0})
vim.cmd('normal! rx')
assert(vim.api.nvim_get_current_line():sub(1,1) == 'x')
vim.cmd('silent undo')
assert(vim.api.nvim_get_current_line():sub(1,1) == 'l')
vim.cmd('redraw')
return vim.uv.resident_set_memory()
"""

CLOSE = """
local buf = vim.api.nvim_get_current_buf()
vim.cmd('close!')
vim.api.nvim_buf_delete(buf, {force=true})
vim.cmd('redraw')
assert(vim.fn.expand('%:t') == 'normal.lua' and #vim.api.nvim_list_wins() == 1)
assert(#vim.api.nvim_list_bufs() == 1)
"""


def trial(binary, config, project, cycles, count, directory, settle_s):
    with spawn(binary, config, project, directory, 'normal.lua') as process:
        try:
            ui = UI(process)
            ui.call('nvim_ui_attach', 120, 40, {'rgb': True, 'ext_linegrid': True})
            ui.lua("assert(require('state').config_root == vim.uv.fs_realpath(vim.fn.stdpath('config'))); "
                   "assert(vim.bo.filetype == 'lua' and not vim.b.nopack_large_file)")
            waited = ui.settle(settle_s)
            result = {'settled_s': waited, 'startup_rss_bytes': ui.rss(), 'latency': {}, 'cycles': []}
            result['latency']['normal_before'] = latency(ui, count)
            for cycle in range(1, cycles + 1):
                loaded = ui.lua(OPEN)
                if cycle in (1, cycles):
                    key = 'large_before' if cycle == 1 else 'large_after'
                    ui.settle(1.0, quiet_ms=300)
                    result['latency'][key] = latency(ui, count)
                ui.lua(CLOSE)
                time.sleep(.05)
                result['cycles'].append([loaded, ui.rss()])
            ui.settle(1.0, quiet_ms=300)
            result['latency']['normal_after'] = latency(ui, count)
            time.sleep(2)
            result['idle_rss_bytes'] = ui.rss()
            ui.lua("assert(#vim.lsp.get_clients() == 0)")
            result['peak_rss_bytes_macos'] = finish(process, ui)
            return result
        finally:
            if process.returncode is None:
                process.kill()


def summarize(runs):
    """Pooled and per-run statistics per (phase, op), plus RSS medians."""
    by = {'nvim': [r for r in runs if r['editor'] == 'nvim'], 'rvi': [r for r in runs if r['editor'] == 'rvi']}
    out = {'latency': {}, 'rss_mib': {}}
    phases = sorted({k for r in runs for k in r['latency']})
    for phase in phases:
        for op in ('cursor', 'replace'):
            row = {}
            for editor, rs in by.items():
                pooled = [v for r in rs for v in r['latency'][phase][op]['samples_ms']]
                row[editor] = {
                    'pooled': summarize_samples(pooled),
                    'run_p99_ms': [r['latency'][phase][op]['p99_ms'] for r in rs],
                    'runs_with_bursts': sum(1 for r in rs if r['latency'][phase][op]['bursts']),
                }
            row['p99_rule'] = tail_regression(row['nvim']['run_p99_ms'], row['rvi']['run_p99_ms'])
            row['p50_rule'] = tail_regression([r['latency'][phase][op]['p50_ms'] for r in by['nvim']],
                                              [r['latency'][phase][op]['p50_ms'] for r in by['rvi']],
                                              rel=0.05, abs_ms=0.05)
            out['latency'][f'{phase}/{op}'] = row
    mib = 2 ** 20
    for key, get in {'startup': lambda r: r['startup_rss_bytes'],
                     'idle': lambda r: r['idle_rss_bytes'],
                     'peak_maxrss': lambda r: r['peak_rss_bytes_macos']}.items():
        out['rss_mib'][key] = {e: sorted(get(r) / mib for r in rs) for e, rs in by.items()}
    return out


def print_summary(summary):
    print('phase/op                 nvim p99 (pooled)  rvi p99 (pooled)  run-median diff  regression')
    for key, row in summary['latency'].items():
        rule = row['p99_rule']
        print(f"{key:24} {row['nvim']['pooled']['p99_ms']:>10.2f} {row['rvi']['pooled']['p99_ms']:>17.2f} "
              f"{rule['diff']:>+12.2f} ms  {'YES' if rule['regression'] else 'no'}"
              f"  (burst runs nvim {row['nvim']['runs_with_bursts']} / rvi {row['rvi']['runs_with_bursts']})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ('nvim', 'rvi', 'config', 'output'):
        parser.add_argument('--' + flag, type=Path, required=True)
    parser.add_argument('--pairs', type=int, default=6)
    parser.add_argument('--cycles', type=int, default=100,
                        help='large-file cycles, or zero for the normal-file control')
    parser.add_argument('--samples', type=int, default=200)
    parser.add_argument('--settle', type=float, default=3.0,
                        help='minimum seconds after attach before sampling (then waits for quiet)')
    args = parser.parse_args()
    if args.pairs < 1 or args.cycles < 0 or args.cycles == 1 or args.samples < 4 or args.samples % 4:
        parser.error('use positive pairs, zero or at least two cycles, and a positive multiple of four samples')
    if sys.platform != 'darwin':
        parser.error('peak RSS reporting assumes macOS wait4 units')
    report = {'harness': 'v2', 'samples_per_operation': args.samples, 'cycles': args.cycles,
              'settle_s': args.settle, 'provenance': provenance(args.nvim, args.rvi, args.config), 'runs': []}
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp) / 'project'
        project.mkdir()
        for name, lines in [('normal', 2000), ('large', 60000)]:
            (project / (name + '.lua')).write_text(''.join(
                f'local value_{i} = "한글🙂 {i}"\n' for i in range(lines)))
        for pair in range(args.pairs):
            for name in paired_order(pair):
                directory = Path(tmp) / f'{pair}-{name}'
                directory.mkdir()
                result = trial(getattr(args, name), args.config.resolve(), project,
                               args.cycles, args.samples, directory, args.settle)
                report['runs'].append(dict(editor=name, pair=pair + 1, **result))
                args.output.write_text(json.dumps(report) + '\n')
                print(name, pair + 1, 'idle MiB', round(result['idle_rss_bytes'] / 2 ** 20, 2),
                      'settled', round(result['settled_s'], 2), 's', flush=True)
    report['summary'] = summarize(report['runs'])
    args.output.write_text(json.dumps(report) + '\n')
    print_summary(report['summary'])


if __name__ == '__main__':
    main()
