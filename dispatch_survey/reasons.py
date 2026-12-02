#!/usr/bin/env python3
"""Intent comments that give a reason, grouped (dispatch survey).

Usage: reasons.py FINDINGS_DIR OUT_DIR

Reads dispatch-scan's intent_comment findings (library and binary code,
files with "generated" in their path left out), keeps those that also name a
reason (avoid, instead of, rather than, overhead, faster, slow, bloat, code /
binary size, inlining, allocation, no_std, cost, performance, expensive,
cheap, zero-cost) and puts each in the first matching group:
  avoid_dyn  - avoiding dyn / vtables / dynamic dispatch
  bloat      - monomorphization bloat / code size (often: dyn chosen to cut it)
  cost       - the cost of dispatch acknowledged (overhead, perf, inlining)
  instead_of - "instead of" / "rather than" a trait object or dynamic dispatch
  allocation - allocation alongside dispatch
  other      - a reason word, none of the above
Writes OUT_DIR/intent_reasons.jsonl (every such comment, with its group) and
OUT_DIR/dashboard/reasons.csv (group, crate, file, line, text) and
OUT_DIR/dashboard/reason_groups.csv (group, comments, crates).
"""
import collections
import csv
import glob
import json
import os
import re
import sys

findings, out_dir = sys.argv[1:3]
os.makedirs(f"{out_dir}/dashboard", exist_ok=True)
REASON = re.compile(r"(?i)\b(avoid\w*|instead of|rather than|overhead|faster|slow\w*|bloat\w*|code size|binary size|"
                    r"inlin\w*|allocat\w*|no_std|cost\w*|perf\w*|expensive|cheap\w*|zero[- ]cost)\b")
GROUPS = [
    ("avoid_dyn", r"(?i)avoid\w*.{0,60}(dyn|v-?table|dynamic|trait object|indirect|virtual)|(dyn|v-?table|dynamic dispatch|trait object).{0,60}avoid"),
    ("bloat", r"(?i)(bloat|code size|binary size)"),
    ("cost", r"(?i)(dynamic dispatch|v-?table|trait object|indirect call|virtual).{0,80}(overhead|cost|slow|perf|inlin|faster|expensive)"
             r"|(overhead|cost|slow|perf|inlin|faster|expensive).{0,80}(dynamic dispatch|v-?table|trait object|indirect call)"),
    ("instead_of", r"(?i)(instead of|rather than).{0,60}(dyn|trait object|dynamic|v-?table|box)|(dyn|trait object|dynamic dispatch|v-?table).{0,60}(instead of|rather than)"),
    ("allocation", r"(?i)allocat"),
]

rows = []
for path in sorted(glob.glob(f"{findings}/*.jsonl")):
    for line in open(path):
        o = json.loads(line)
        if o["kind"] != "intent_comment" or o["section"] not in ("lib", "bin") or "generated" in o["file"].lower():
            continue
        if not REASON.search(o["text"]):
            continue
        o["group"] = next((g for g, pat in GROUPS if re.search(pat, o["text"])), "other")
        o["crate"] = o["file"].split("/", 1)[0]
        rows.append(o)

with open(f"{out_dir}/intent_reasons.jsonl", "w") as f:
    for o in rows:
        f.write(json.dumps(o) + "\n")
with open(f"{out_dir}/dashboard/reasons.csv", "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["group", "crate", "file", "line", "text"])
    for o in rows:
        w.writerow([o["group"], o["crate"], o["file"].split("/", 1)[1], o["line"], o["text"]])
per = collections.defaultdict(lambda: [0, set()])
for o in rows:
    per[o["group"]][0] += 1
    per[o["group"]][1].add(o["crate"])
with open(f"{out_dir}/dashboard/reason_groups.csv", "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["group", "comments", "crates"])
    for g, _ in GROUPS + [("other", "")]:
        w.writerow([g, per[g][0], len(per[g][1])])
print(f"{len(rows)} reason-giving comments in {len({o['crate'] for o in rows})} crates: "
      + ", ".join(f"{g} {per[g][0]}" for g, _ in GROUPS + [("other", "")]), file=sys.stderr)
