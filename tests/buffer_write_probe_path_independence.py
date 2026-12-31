"""tests/buffer_write_probe.lua must report the same rows whatever its run directory is called.

scripts/regex_probe_verify.py runs each editor in its own randomly named
directory, so a row that depends on that name makes the comparison flaky.
The probe is run here in two directories with chosen names: one that the
fuzzy pattern `fzy` of the completion case matches and one that it does not.
"""
from pathlib import Path
import json, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
probe = root/'tests/buffer_write_probe.lua'
editors = {'baseline': root/'build/baseline/bin/nvim', 'reovim': root/'build/reovim/bin/nvim'}
reports = {}
with tempfile.TemporaryDirectory(dir=root/'build') as top:
    for name, binary in editors.items():
        # `fzy` matches "fz" in the directory plus a later "y" in a buffer name.
        for directory in ('plain', 'run-fz'):
            run = Path(top)/name/directory
            run.mkdir(parents=True)
            env = os.environ | {'VIMRUNTIME': str(root/'runtime'),
                                'REOVIM_REPORT': str(run/'report'), 'HOME': str(run/'home'),
                                'XDG_STATE_HOME': str(run/'state'), 'XDG_CACHE_HOME': str(run/'cache'),
                                'XDG_CONFIG_HOME': str(run/'config'), 'XDG_DATA_HOME': str(run/'data')}
            result = subprocess.run([str(binary), '--headless', '-u', 'NONE', '-i', 'NONE', '-c',
                'lua local ok, err = xpcall(function() dofile('+json.dumps(str(probe))
                +') end, debug.traceback); if not ok then io.stderr:write(tostring(err)); vim.cmd("cquit 1") end'],
                env=env, cwd=run, capture_output=True, text=True, timeout=120)
            assert result.returncode == 0, f'{name} in {directory} exited {result.returncode}: {result.stderr}'
            reports[name, directory] = json.loads((run/'report').read_text())
reference = reports['baseline', 'plain']
failures = []
for key, report in reports.items():
    assert len(report) == len(reference), (key, len(report), len(reference))
    for (label, value), (_, expected) in zip(report, reference):
        if value != expected:
            failures.append(f'{key[0]} in {key[1]}: {label}\n  got      {bytes.fromhex(value).decode(errors="replace")}'
                            f'\n  expected {bytes.fromhex(expected).decode(errors="replace")}')
assert not failures, '\n'.join(failures)
print(f'{len(reference)} buffer write cases are the same in {len(reports)} runs (two editors, two directory names).')
