#!/usr/bin/env python3
"""Repositories for the commit-history tier of the dispatch survey.

Usage: repos.py SELECTION.csv INTENT_REASONS.jsonl OUT.csv

Picks the repositories of the scanned crates that are most likely to show
dispatch decisions in their history: the top 1,000 crates by downloads,
every crate with an enum-dispatch / delegation dependency, and every crate
with a comment that gives a reason about dispatch (reasons.py). Repository
URLs normalized to https://<host>/<owner>/<repo> (GitHub, GitLab, Codeberg,
sourcehut, Bitbucket; others left out); one row per repository with its
crates and why it was picked.
"""
import collections
import csv
import json
import re
import sys

sel_path, reasons_path, out = sys.argv[1:4]
reason_crates = {json.loads(l)["crate"] for l in open(reasons_path)}


def norm(u):
    u = re.sub(r"\.git$", "", u.strip().rstrip("/"))
    m = re.match(r"https?://(www\.)?(github\.com|gitlab\.com|codeberg\.org|git\.sr\.ht|bitbucket\.org)/([^/]+)/([^/#?]+)", u)
    return f"https://{m[2]}/{m[3]}/{m[4]}" if m else None


repos = collections.defaultdict(lambda: {"crates": set(), "why": set(), "best_rank": 10**9})
for r in csv.DictReader(open(sel_path, newline="")):
    stem = f"{r['crate']}-{r['version']}"
    why = []
    if int(r["rank"]) <= 1000:
        why.append("top1k")
    if r["workaround_deps"]:
        why.append("workaround-dep")
    if stem in reason_crates:
        why.append("reason-comment")
    if not why:
        continue
    u = norm(r["repository"])
    if not u:
        continue
    e = repos[u]
    e["crates"].add(r["crate"])
    e["why"].update(why)
    e["best_rank"] = min(e["best_rank"], int(r["rank"]))
with open(out, "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["repo", "best_rank", "why", "crates"])
    for u, e in sorted(repos.items(), key=lambda x: x[1]["best_rank"]):
        w.writerow([u, e["best_rank"], "+".join(sorted(e["why"])), ";".join(sorted(e["crates"]))])
print(f"{len(repos)} repositories", file=sys.stderr)
