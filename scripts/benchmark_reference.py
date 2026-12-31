"""Shared CLI for benchmark drivers with a frozen reference executable."""
import argparse
from pathlib import Path


def parse_reference(default_binary, default_revision):
    parser = argparse.ArgumentParser()
    parser.add_argument('--samples', type=int, default=11)
    parser.add_argument('--baseline-binary', type=Path, default=default_binary)
    parser.add_argument('--reference-commit')
    args = parser.parse_args()
    if args.samples < 3:
        parser.error('at least three paired samples are required')
    if args.reference_commit is None and args.baseline_binary.resolve() == default_binary.resolve():
        args.reference_commit = default_revision
    return args
