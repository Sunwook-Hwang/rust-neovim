"""A failing probe must name the differing cases instead of crashing while printing them."""
from pathlib import Path
import subprocess, sys
root = Path(__file__).resolve().parents[1]
run = subprocess.run([sys.executable, str(root/'scripts/regex_probe_verify.py'), '--probe',
                      str(root/'tests/probe_mismatch_fixture.lua')], capture_output=True, text=True)
output = run.stdout + run.stderr
assert run.returncode != 0, 'the fixture differs between the editors and must fail'
assert 'Traceback' not in output, output
assert 'Regex mismatch: 7 cases' in output, output
for expected in ('trailing row', '<missing>', 'labelled record', 'face', 'build/baseline/bin/nvim', 'build/reovim/bin/nvim'):
    assert expected in output, (expected, output)
assert 'same in both' not in output, output
print('probe mismatch report: 7 differing records are listed, the matching record is not')
