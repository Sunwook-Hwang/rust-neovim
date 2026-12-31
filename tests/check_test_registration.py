#!/usr/bin/env python3
# mode: no-binary (Makefile test-registration lint)
"""Verify that every `tests/**/*.py` is registered in Makefile `test:`.

Every Python script under `tests/`, whatever its name, must either:
  1. Be invoked in `Makefile`'s `test:` target, or
  2. Carry an explicit `# make-test: skip (<reason>)` comment, or
  3. Be listed in `tests/data/unregistered_tests.txt`. These came before v0.3.0; the list only shrinks.

Every registered test that starts an editor must also take its environment from `_editor_env`
(or `_parity`, built on it), and none may take `nvim` from PATH or a Homebrew path as the oracle.
Tests listed in `tests/data/own_editor_env.txt` came before that module and handle VIMRUNTIME
themselves; the list only shrinks. Their editors must still stay out of the user's directories: an
environment written out in full needs a HOME of its own (without HOME the editor takes the user's
from the password database, and the XDG directories the test runner set are gone too).

Usage:
  python3 tests/check_test_registration.py [--makefile Makefile] [--self-test]
"""
from __future__ import annotations

import argparse
import ast
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKIP_COMMENT_RE = re.compile(r"^[ \t]*#[ \t]*make-test:[ \t]*skip[ \t]+\S+", re.MULTILINE)

OWN_ENV_LIST = ROOT / "tests/data/own_editor_env.txt"
UNREGISTERED_LIST = ROOT / "tests/data/unregistered_tests.txt"
SPAWN_NAMES = {"run", "Popen", "check_output", "check_call", "call", "execv", "execve", "execvpe", "fork", "spawn", "PtyProcess"}
EDITOR_FLAG_RE = re.compile(r"""["'](?:--headless|--embed|--clean|-u|-es|-l)\b""")
SHARED_ENV_RE = re.compile(r"^\s*from (?:_editor_env import .*\beditor_env\b|_parity import )", re.MULTILINE)
UNPINNED_ORACLE_RE = re.compile(r"""which\(["']nvim["']\)|/(?:opt/homebrew|usr/local)/bin/nvim""")


def extract_make_test_block(makefile_path: Path) -> str:
    text = makefile_path.read_text(encoding="utf-8")
    # Skip target-specific variable lines such as `test: export PATH := ...`.
    match = re.search(
        r"^test:(?!\s*(?:export|override)\b)(?![^\n#]*=).*?(?=^\S|\Z)",
        text,
        re.MULTILINE | re.DOTALL,
    )
    if not match:
        raise RuntimeError(f"missing `test:` target in {makefile_path}")
    return match.group(0)


def list_tests(repo_root: Path) -> list[Path]:
    """The Python files under tests/, with those that are not committed yet."""
    names = subprocess.run(
        ["git", "-C", str(repo_root), "ls-files", "--cached", "--others", "--exclude-standard", "--", "tests/*.py"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.splitlines()
    return [repo_root / name for name in sorted(set(names)) if (repo_root / name).is_file()]


def find_unregistered(
    candidates: list[Path],
    makefile_path: Path,
    repo_root: Path = ROOT,
) -> tuple[int, list[Path]]:
    test_block = extract_make_test_block(makefile_path)
    checked = 0
    missing: list[Path] = []
    for path in sorted(candidates):
        checked += 1
        rel = (
            path.relative_to(repo_root).as_posix()
            if path.is_relative_to(repo_root)
            else path.name
        )
        if rel in test_block:
            continue
        content = path.read_text(encoding="utf-8", errors="replace")
        if SKIP_COMMENT_RE.search(content):
            continue
        missing.append(path)
    return checked, missing


def starts_editor(source: str) -> bool:
    if not EDITOR_FLAG_RE.search(source):
        return False
    calls = (node.func for node in ast.walk(ast.parse(source)) if isinstance(node, ast.Call))
    return any(getattr(func, "attr", getattr(func, "id", None)) in SPAWN_NAMES for func in calls)


def reaches_user_home(source: str) -> list[int]:
    """Lines with an environment written out in full (`env = {...}`, `env={...}`) that leaves the
    editor the user's own HOME: no HOME and no XDG_STATE_HOME, or HOME copied from outside."""
    lines = []
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.keyword):
            name, value = node.arg, node.value
        elif isinstance(node, ast.Assign):
            name, value = getattr(node.targets[0], "id", None), node.value
        else:
            continue
        if name != "env" or not isinstance(value, ast.Dict):
            continue
        # `**other` has no key; what it brings is not known here
        entries = {getattr(key, "value", None): entry for key, entry in zip(value.keys, value.values)}
        if None in entries and "HOME" not in entries or "XDG_STATE_HOME" in entries:
            continue
        if not entries.keys() & {"PATH", "VIMRUNTIME"}:
            continue  # variables for a helper to add to an environment
        home = entries.get("HOME")
        if home is None or re.search(r"environ|getenv|expanduser|Path\.home", ast.unparse(home)):
            lines.append(value.lineno)
    return lines


def find_unhermetic(root: Path, makefile_path: Path, own_env: set[str]) -> list[str]:
    """Registered tests whose editors depend on the machine, and entries of `own_env` to delete."""
    test_block = extract_make_test_block(makefile_path)
    problems = []
    listed = set()
    for path in sorted((root / "tests").rglob("*.py")):
        rel = path.relative_to(root).as_posix()
        if rel not in test_block and path.parent.name != "parity":
            continue
        source = path.read_text(encoding="utf-8", errors="replace")
        if rel != "tests/check_test_registration.py" and UNPINNED_ORACLE_RE.search(source):
            problems.append(f"{rel}: the oracle is an unpinned nvim; use _editor_env.oracle_path()")
        if not starts_editor(source):
            continue
        problems += [f"{rel}:{line}: this environment leaves the editor the user's HOME" for line in reaches_user_home(source)]
        if SHARED_ENV_RE.search(source):
            continue
        if rel in own_env and "VIMRUNTIME" in source:
            listed.add(rel)
        else:
            problems.append(f"{rel}: starts an editor without _editor_env.editor_env()")
    problems += [f"{rel}: delete it from {OWN_ENV_LIST.name}" for rel in sorted(own_env - listed)]
    return problems


def run_hermetic_self_test() -> list[str]:
    spawn = 'import subprocess\nsubprocess.run([b, "--headless"])\n'
    shared = "from _editor_env import editor_env\n" + spawn
    sources = {
        "bare": spawn,
        "shared": shared,
        "listed": spawn + "# sets VIMRUNTIME\n",
        "oracle_only": "from _editor_env import oracle_path\n" + spawn,
        "path_oracle": 'ref = shutil.which("nvim")\n',
        "no_home": shared + 'env = {"VIMRUNTIME": "r", "PATH": "/bin"}\n',
        "real_home": shared + 'env = {"PATH": "/bin", "HOME": os.environ["HOME"]}\n',
        "own_home": shared + 'env = {"PATH": "/bin", "HOME": str(tmp)}\nenv = os.environ | {"PATH": "/bin"}\n',
        "no_editor": 'import subprocess\nsubprocess.run(["git"])\n',
    }
    with tempfile.TemporaryDirectory(prefix="check-test-env-") as td:
        root = Path(td)
        (root / "tests").mkdir()
        for name, source in sources.items():
            (root / f"tests/{name}.py").write_text(source, encoding="utf-8")
        makefile = root / "Makefile"
        makefile.write_text("test:\n" + "".join(f"\tpython3 tests/{name}.py\n" for name in sources), encoding="utf-8")
        found = find_unhermetic(root, makefile, {"tests/listed.py", "tests/gone.py"})
    return [line.split(":")[0].removeprefix("tests/") for line in found]


def run_self_test() -> int:
    found = run_hermetic_self_test()
    if found != ["bare.py", "no_home.py", "oracle_only.py", "path_oracle.py", "real_home.py", "gone.py"]:
        print(f"check_test_registration self-test FAIL: unhermetic tests found: {found}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="check-test-reg-") as td:
        root = Path(td)
        mk = root / "Makefile"
        mk.write_text(
            "test:\n\tpython3 tests/good_test.py\n\nother:\n\t@true\n",
            encoding="utf-8",
        )
        tdir = root / "tests"
        tdir.mkdir(parents=True)
        files = [
            tdir / "good_test.py",
            tdir / "exempt_bench.py",
            tdir / "bad_unregistered.py",
            tdir / "bad_empty_skip.py",
        ]
        files[0].write_text("# registered\n", encoding="utf-8")
        files[1].write_text(
            "# make-test: skip (requires manual fixture)\n", encoding="utf-8"
        )
        files[2].write_text("# missing from Makefile\n", encoding="utf-8")
        files[3].write_text("# make-test: skip\n", encoding="utf-8")
        _, missing = find_unregistered(files, mk, repo_root=root)
        got = [p.name for p in missing]
        expected = ["bad_empty_skip.py", "bad_unregistered.py"]
        if got != expected:
            print(
                f"check_test_registration self-test FAIL: expected {expected}, got {got}",
                file=sys.stderr,
            )
            return 1
        # A target-specific variable line (`test: export PATH := ...`) before the rule must
        # not be taken as the `test:` recipe.
        mk.write_text(
            "test: export PATH := /fake:$(PATH)\n# comment\n"
            "test:\n\tpython3 tests/good_test.py\n\nother:\n\t@true\n",
            encoding="utf-8",
        )
        _, missing = find_unregistered(files[:1], mk, repo_root=root)
        if missing:
            print(
                "check_test_registration self-test FAIL: `test: export ...` line was read "
                "as the test recipe",
                file=sys.stderr,
            )
            return 1
    print(
        "check_test_registration: self-test ok "
        "(6/6 negative controls caught: unregistered, empty-skip, no shared environment, user's HOME, "
        "unpinned oracle, stale list entry)"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--makefile", type=Path, default=ROOT / "Makefile")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return run_self_test()
    tests = list_tests(ROOT)
    listed = {line for line in UNREGISTERED_LIST.read_text(encoding="utf-8").splitlines() if not line.startswith("#")}
    if stale := sorted(listed - {path.relative_to(ROOT).as_posix() for path in tests}):
        print(f"check_test_registration: FAIL (not there any more, take out of {UNREGISTERED_LIST.name}): {stale}", file=sys.stderr)
        return 1
    candidates = [path for path in tests if path.relative_to(ROOT).as_posix() not in listed]
    checked, missing = find_unregistered(candidates, args.makefile, repo_root=ROOT)
    if missing:
        print(
            f"check_test_registration: FAIL ({len(missing)} unregistered test(s) not in Makefile `test:`):",
            file=sys.stderr,
        )
        for path in missing:
            rel = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
            print(f"  - {rel}", file=sys.stderr)
        return 1
    own_env = {line for line in OWN_ENV_LIST.read_text(encoding="utf-8").splitlines() if not line.startswith("#")}
    problems = find_unhermetic(ROOT, args.makefile, own_env)
    if problems:
        print(f"check_test_registration: FAIL ({len(problems)} test environment problem(s)):", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return 1
    print(f"check_test_registration: ok ({checked} tests verified, {len(listed)} older ones not registered)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
