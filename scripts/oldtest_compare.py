"""Run upstream old tests with the C baseline and the Rust build; fail on Rust-only failures."""
from pathlib import Path
import argparse, json, re, subprocess, sys
root = Path(__file__).resolve().parents[1]
testdir = root / 'upstream/neovim/test/old/testdir'
binaries = {'baseline': root / 'build/baseline/bin/nvim', 'reovim': root / 'build/reovim/bin/nvim'}
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('tests', nargs='+')
names = parser.parse_args().tests
(root / 'results').mkdir(exist_ok=True)
bad = False
for name in names:
    failed = {}
    inconclusive = {}
    for label, binary in binaries.items():
        subprocess.run(['make', '-C', str(testdir), 'clean'], capture_output=True)
        run = subprocess.run(['make', '-C', str(testdir), f'NVIM_PRG={binary}', 'SCRIPTS=', name],
                             capture_output=True, text=True, timeout=1800)
        log = testdir / 'test.log'
        text = log.read_text(errors='replace') if log.exists() else ''
        failed[label] = sorted(set(re.findall(r'Found errors in (\S+?)\(\)', run.stdout + text)))
        if run.returncode and not failed[label]:
            inconclusive[label] = 'run failed without a per-test report'
        elif 'Executed' not in run.stdout + text and not failed[label]:
            inconclusive[label] = 'no tests executed'
    subprocess.run(['make', '-C', str(testdir), 'clean'], capture_output=True)
    only = sorted(set(failed['reovim']) - set(failed['baseline']))
    (root / 'results' / f'oldtest-{name}.json').write_text(json.dumps(failed | {'reovim_only': only, 'inconclusive': inconclusive}, indent=1))
    print(f"{name}: baseline {len(failed['baseline'])} failed, reovim {len(failed['reovim'])} failed, reovim-only {len(only)}")
    for item in only:
        print('  ', item)
    for label, reason in inconclusive.items():
        print(f'  {label}: {reason}', file=sys.stderr)
    bad |= bool(only or inconclusive)
sys.exit(1 if bad else 0)
