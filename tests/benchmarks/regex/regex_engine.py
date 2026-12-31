"""Isolated regex-engine benchmark: Neovim vs Rvi, --clean and FLASH config.

Each case runs inside one headless process on a generated 20K-line Unicode
buffer; per-case results must be identical between the two editors.
"""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
LINE = 'local value_{i} = "한글🙂 {i} café ÉCOLE é payload_text"\n'


def run_once(binary, mode, config, project, tmp, tag, reps):
    out = tmp / f"{tag}.json"
    env = {**os.environ, "REGEX_BENCH_OUT": str(out), "REGEX_BENCH_REPS": str(reps)}
    cmd = [str(binary), "--headless", "-i", "NONE", "-n"]
    if mode == "clean":
        cmd.append("--clean")
    else:
        home = tmp / f"home-{tag}"
        for key in ("CONFIG", "CACHE", "DATA", "STATE"):
            env[f"XDG_{key}_HOME"] = str(home / key.lower())
        (home / "config").mkdir(parents=True)
        (home / "config" / "nvim").symlink_to(config)
        env["HOME"] = str(home)
        cmd += ["--cmd", "lua vim.lsp.enable=function() end"]
    cmd += ["unicode20k.lua", "-c", f"luafile {HERE / 'regex_engine.lua'}"]
    subprocess.run(cmd, cwd=project, env=env, check=True, timeout=600,
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    return json.loads(out.read_text())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--nvim", type=Path, required=True)
    p.add_argument("--rvi", type=Path, required=True)
    p.add_argument("--config", type=Path)
    p.add_argument("--modes", default="clean,flash")
    p.add_argument("--pairs", type=int, default=3)
    p.add_argument("--reps", type=int, default=7)
    p.add_argument("--output", type=Path)
    a = p.parse_args()
    modes = a.modes.split(",")
    if "flash" in modes and a.config is None:
        p.error("--config is required for the flash mode")

    report = {}
    with tempfile.TemporaryDirectory(prefix="regex-bench-") as t:
        tmp = Path(t)
        project = tmp / "project"
        project.mkdir()
        (project / "unicode20k.lua").write_text("".join(LINE.format(i=i) for i in range(20000)))
        for mode in modes:
            samples = {"nvim": {}, "rvi": {}}
            results = {}
            for pair in range(a.pairs):
                order = ["nvim", "rvi"] if pair % 2 == 0 else ["rvi", "nvim"]
                for ed in order:
                    binary = a.nvim if ed == "nvim" else a.rvi
                    data = run_once(binary, mode, a.config, project, tmp, f"{mode}-{pair}-{ed}", a.reps)
                    for case, v in data.items():
                        samples[ed].setdefault(case, []).extend(v["ms"])
                        prev = results.setdefault(case, v["result"])
                        assert prev == v["result"], f"{mode}/{case}: {ed} result {v['result']!r} != {prev!r}"
            rows = {}
            for case in samples["nvim"]:
                n = statistics.median(samples["nvim"][case])
                r = statistics.median(samples["rvi"][case])
                rows[case] = {"nvim_ms": n, "rvi_ms": r, "delta_pct": (r - n) / n * 100.0}
                print(f"{mode:5} {case:24} nvim={n:8.3f}ms rvi={r:8.3f}ms {rows[case]['delta_pct']:+6.1f}%", flush=True)
            report[mode] = {"cases": rows, "results": results}
    if a.output:
        a.output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
