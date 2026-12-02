#!/usr/bin/env python3
"""Download the survey's crate sources (.crate tarballs) from static.crates.io.

Usage: fetch.py CORPUS.csv OUT_DIR [--top N] [--extra-no-std-within M] [--dry-run]

Selects the top N crates by downloads (default 10,000), plus every crate
whose default version depends on a dispatch workaround crate
(corpus.csv's workaround_deps) and the no_std / embedded crates within the
top M (default 50,000). Downloads each crate's default version into
OUT_DIR/<name>-<version>.crate, checks it against the dump's sha256, and
skips files already there (resumable). Writes OUT_DIR/selection.csv (the
selected rows and why). Politeness: 2 requests in flight, a pause between
requests, a descriptive User-Agent without contact info (the user's choice).
"""
import argparse
import concurrent.futures
import csv
import hashlib
import os
import sys
import time
import subprocess

UA = "verifopt-dispatch-survey (research; low request rate)"
ap = argparse.ArgumentParser()
ap.add_argument("corpus")
ap.add_argument("out")
ap.add_argument("--top", type=int, default=10_000)
ap.add_argument("--extra-no-std-within", type=int, default=50_000)
ap.add_argument("--dry-run", action="store_true")
args = ap.parse_args()
os.makedirs(args.out, exist_ok=True)

selected = []
with open(args.corpus, newline="") as f:
    for r in csv.DictReader(f):
        rank = int(r["rank"])
        why = []
        if rank <= args.top:
            why.append("top")
        if r["workaround_deps"]:
            why.append("workaround-dep")
        if r["no_std"] == "1" and rank <= args.extra_no_std_within:
            why.append("no_std")
        if why and r["yanked"] != "t":
            r["why"] = "+".join(why)
            selected.append(r)
with open(f"{args.out}/selection.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(selected[0].keys()))
    w.writeheader()
    w.writerows(selected)
size = sum(int(r["crate_size"] or 0) for r in selected)
print(f"{len(selected)} crates selected, {size / 1e9:.1f} GB compressed", file=sys.stderr)
if args.dry_run:
    sys.exit(0)


def fetch(r):
    name, ver = r["crate"], r["version"]
    path = f"{args.out}/{name}-{ver}.crate"
    if os.path.exists(path):
        return "cached"
    url = f"https://static.crates.io/crates/{name}/{name}-{ver}.crate"
    # curl, not urllib: the Python here may be built without SSL
    for attempt in range(3):
        res = subprocess.run(["curl", "-sfL", "--max-time", "60", "-A", UA, url], capture_output=True)
        if res.returncode == 0:
            body = res.stdout
            break
        if attempt == 2:
            return f"error curl exit {res.returncode}"
        time.sleep(5 * (attempt + 1))
    want = r["tar_sha256"].removeprefix("\\x").lower()
    if want and hashlib.sha256(body).hexdigest() != want:
        return "sha256 mismatch"
    tmp = path + ".part"
    with open(tmp, "wb") as f:
        f.write(body)
    os.replace(tmp, path)
    time.sleep(0.25)
    return "ok"


counts = {}
with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
    for i, (r, res) in enumerate(zip(selected, pool.map(fetch, selected)), 1):
        key = res.split()[0]
        counts[key] = counts.get(key, 0) + 1
        if res not in ("ok", "cached"):
            print(f"{r['crate']}-{r['version']}: {res}", file=sys.stderr)
        if i % 500 == 0:
            print(f"{i}/{len(selected)} {counts}", file=sys.stderr)
print(f"done: {counts}", file=sys.stderr)
