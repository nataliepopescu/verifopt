#!/usr/bin/env python3
"""Report for the commit-history tier of the dispatch survey.

Usage: history_report.py COMMITS.jsonl OUT_DIR

COMMITS.jsonl: mine.py's output. Writes OUT_DIR/summary.txt (repositories
mined, commits whose message mentions dispatch, per class: commits and
repositories; examples per class, those whose message gives a reason first)
and OUT_DIR/dashboard/history_classes.csv, history_commits.csv (the
classified commits other than no_dyn / too_big, with repo, date, subject,
counts) for the dashboard. A commit found in several repositories (forks,
mirrors, moved repositories) is counted once, under the first repository.
"""
import collections
import csv
import json
import os
import re
import sys

src, out_dir = sys.argv[1:3]
os.makedirs(f"{out_dir}/dashboard", exist_ok=True)
REASON = re.compile(r"(?i)\b(avoid\w*|instead of|rather than|overhead|faster|slow\w*|bloat\w*|code size|binary size|"
                    r"inlin\w*|allocat\w*|no_std|cost\w*|perf\w*|expensive|cheap\w*|compile[- ]time|monomorphi\w*)\b")
CLASSES = ["to_static", "to_dyn", "to_handrolled", "dyn_compat", "mixed", "no_dyn", "too_big"]
LABEL = {"to_static": "dyn -> enum / generic", "to_dyn": "generic -> dyn", "to_handrolled": "hand-rolled vtable introduced",
         "dyn_compat": "made a trait dyn compatible", "mixed": "dyn added and removed", "no_dyn": "message only (no dyn in the diff)",
         "too_big": "diff too big to classify"}

repos, errors, total_commits = 0, 0, 0
commits = []
seen_sha = set()
dup = 0
for l in open(src):
    o = json.loads(l)
    if o.get("done"):
        repos += 1
        errors += bool(o.get("error"))
        total_commits += o.get("commits", 0)
    elif o["sha"] in seen_sha:
        dup += 1
    else:
        seen_sha.add(o["sha"])
        commits.append(o)
by = collections.defaultdict(list)
for c in commits:
    by[c["class"]].append(c)

out = []
p = out.append
p(f"Commit history: {repos} repositories mined ({errors} failed to clone / read), {total_commits} commits;")
p(f"{len(commits)} distinct commits ({dup} more found again in forks / mirrors) whose message mentions dispatch (dyn, trait object, vtable, dynamic / static / enum dispatch, monomorphization)")
p("")
rows = []
for k in CLASSES:
    cs = by.get(k, [])
    nrepo = len({c["repo"] for c in cs})
    rows.append([k, LABEL[k], len(cs), nrepo])
    p(f"{LABEL[k]:40} {len(cs):6} commits {nrepo:5} repositories")
for k in ["to_static", "to_dyn", "to_handrolled", "dyn_compat"]:
    cs = sorted(by.get(k, []), key=lambda c: (not REASON.search(c["subject"] + " " + c.get("body", "")), c["date"]))
    p("")
    p(f"== {LABEL[k]}: examples (a reason in the message first)")
    seen = set()
    for c in cs:
        if c["repo"] in seen:
            continue
        seen.add(c["repo"])
        p(f"  {c['date'][:10]} {c['repo'].split('/', 3)[3]} {c['sha'][:10]}  {c['subject'][:120]}")
        if len(seen) >= 25:
            break
open(f"{out_dir}/summary.txt", "w").write("\n".join(out) + "\n")
print("\n".join(out))
with open(f"{out_dir}/dashboard/history_classes.csv", "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["class", "label", "commits", "repos"])
    w.writerows(rows)
with open(f"{out_dir}/dashboard/history_commits.csv", "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["class", "repo", "sha", "date", "subject", "reason_in_message", "dyn_removed", "dyn_added", "enum_added",
                "generic_added", "generic_removed", "dispatch_macro_added", "vtable_added"])
    for k in ["to_static", "to_dyn", "to_handrolled", "dyn_compat", "mixed"]:
        for c in sorted(by.get(k, []), key=lambda c: c["date"], reverse=True):
            w.writerow([k, c["repo"], c["sha"], c["date"][:10], c["subject"],
                        int(bool(REASON.search(c["subject"] + " " + c.get("body", "")))),
                        c.get("dyn_removed", 0), c.get("dyn_added", 0), c.get("enum_added", 0), c.get("generic_added", 0),
                        c.get("generic_removed", 0), c.get("dispatch_macro_added", 0), c.get("vtable_added", 0)])
