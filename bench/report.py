#!/usr/bin/env python3
"""Embed benchmark results into docs/index.html.

Usage: bench/report.py [results_dir ...]      (default: results/final/pass*)

Averages every summary.csv given (one per pass) and rewrites the JSON block
between the BENCH-DATA markers in docs/index.html.
"""
import csv
import glob
import json
import pathlib
import re
import statistics
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGE = ROOT / "docs" / "index.html"
SERVICES = ["fastapi", "fastify", "axum", "spring", "go", "aspnet", "bun"]
ENDPOINTS = ["plaintext", "json", "db", "queries", "items", "compute"]

dirs = sys.argv[1:] or sorted(glob.glob(str(ROOT / "results/final/pass*")))
if not dirs:
    sys.exit("no result directories found")

rows: dict[tuple[str, str], list[dict]] = {}
for d in dirs:
    with open(pathlib.Path(d) / "summary.csv") as f:
        for r in csv.DictReader(f):
            rows.setdefault((r["service"], r["endpoint"]), []).append(r)


def mean(rs, key):
    return statistics.fmean(float(r[key]) for r in rs)


data = {"passes": len(dirs), "env": (pathlib.Path(dirs[0]) / "env.txt").read_text().strip(), "services": {}}
for s in SERVICES:
    eps = {}
    for e in ENDPOINTS:
        rs = rows[(s, e)]
        rps = [float(r["rps"]) for r in rs]
        eps[e] = {
            "rps": round(statistics.fmean(rps)),
            "spread": round((max(rps) - min(rps)) / statistics.fmean(rps) * 100, 1),
            "p50": round(mean(rs, "p50_ms"), 2),
            "p99": round(mean(rs, "p99_ms"), 2),
            "p999": round(mean(rs, "p999_ms"), 2),
            "cpu": round(mean(rs, "avg_cpu_pct"), 1),
            "peak": round(mean(rs, "peak_mem_mib"), 1),
            "errors": sum(int(r["non_2xx"]) for r in rs),
        }
    first = rows[(s, ENDPOINTS[0])]
    data["services"][s] = {
        "endpoints": eps,
        "idle_mem": round(mean(first, "idle_mem_mib"), 1),
        "peak_mem": round(max(float(r["peak_mem_mib"]) for e in ENDPOINTS for r in rows[(s, e)]), 1),
        "startup": round(mean(first, "startup_s"), 2),
    }

blob = json.dumps(data, indent=1)
html = PAGE.read_text()
new, n = re.subn(
    r"(<!-- BENCH-DATA:START -->\s*<script id=\"bench-data\" type=\"application/json\">).*?(</script>\s*<!-- BENCH-DATA:END -->)",
    lambda m: m.group(1) + "\n" + blob + "\n" + m.group(2),
    html,
    flags=re.S,
)
if n != 1:
    sys.exit("BENCH-DATA markers not found in docs/index.html")
PAGE.write_text(new)
print(f"wrote {PAGE.relative_to(ROOT)} from {len(dirs)} pass(es)")
