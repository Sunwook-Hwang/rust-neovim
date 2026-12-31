#!/usr/bin/env python3
"""Verify the manual-only Linux x86_64 GitHub Actions workflow contract.

# mode: ci-workflow-contract (static workflow YAML check; no editor binary invoked)
"""
from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = ROOT / ".github/workflows/linux-package-manual.yml"


def main() -> None:
    assert WORKFLOW.is_file(), f"missing manual Linux workflow: {WORKFLOW}"
    text = WORKFLOW.read_text(encoding="utf-8")

    # Manual-only trigger: workflow_dispatch only, never push/pull_request/schedule.
    on_match = re.search(r"^on:\s*\n((?:[ \t]+.*\n)*)", text, re.MULTILINE)
    assert on_match, "workflow missing `on:` block"
    on_block = on_match.group(1)
    assert re.search(r"^\s+workflow_dispatch:", on_block, re.MULTILINE), "missing workflow_dispatch"
    for forbidden in ("push:", "pull_request:", "pull_request_target:", "schedule:"):
        assert forbidden not in on_block, f"manual workflow must not trigger on {forbidden}"
    assert re.search(r"^\s+ref:\s*$", on_block, re.MULTILINE), "missing workflow_dispatch input `ref`"

    # Concurrency + timeout + caching + 1-day artifact retention.
    assert re.search(r"^concurrency:\s*$", text, re.MULTILINE), "missing concurrency block"
    assert "cancel-in-progress: true" in text, "missing cancel-in-progress: true"
    assert re.search(r"timeout-minutes:\s*\d+", text), "missing timeout-minutes"
    assert "actions/cache@" in text or "Swatinem/rust-cache@" in text, "missing build cache"
    assert "build/portable-deps" in text, "missing C-deps prefix cache"
    assert "retention-days: 1" in text, "artifact retention-days must be 1"

    # Linux x86_64 only: no macOS runner or job.
    assert "macos-" not in text, "manual Linux workflow must not run macOS jobs"
    assert "linux-x86_64" in text, "missing linux-x86_64 build target"
    assert "scripts/build-portable.sh linux-x86_64" in text, "must reuse build-portable.sh linux-x86_64"
    assert "almalinux:8" in text, "must verify tarball on almalinux:8 (glibc 2.28)"

    print("linux_manual_workflow_verify: ok")


if __name__ == "__main__":
    main()
