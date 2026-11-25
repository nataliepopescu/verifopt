# imix code size per analysis rung (every imix build is fat LTO, one codegen
# unit), for the dashboard's all-rungs size card: the latest line of each row
# in results/imix/imix_baselines.txt (imix_baselines.sh appends one per build).
# Columns: order, rung (label), kind (dashboard color key), k, roots, text,
# text_plain, delta, rewrites, single_exact, single, pointers_exact, pointers.
# Usage (from benching_examples/): imix_sizes.py OUT_CSV
import csv, re, sys

RUNGS = [("rung3", "Rung 3 (CHAmax everywhere)", "rung3"), ("verifopt", "verifopt, RTA fallback", "vofb"),
         ("voco", "verifopt, compiled instances only", "voco"), ("rta", "RTA as published", "rta"),
         ("rtax", "RTA, verifopt's additions", "rtax"), ("ander", "rupta Andersen", "ander"),
         ("cs1", "rupta call-site sensitive, k=1", "cs1")]
FIXED = {"rung3", "rtax"}  # no roots setting
latest = {}
for line in open("results/imix/imix_baselines.txt"):
    f = [x.strip() for x in line.split("|")]
    if len(f) < 3 or f[0] != "imix" or f[2] != "rc 0":
        continue
    text = next((x.split()[1] for x in f if x.startswith("text ") and len(x.split()) == 2), None)
    edits = next((x for x in f if re.search(r"single|pointers|skipped", x) and not x.startswith("Sources")), "")
    if text:
        latest[f[1]] = (int(text), edits)
plain = latest["plain"][0]
cnt = lambda edits, pat: sum(int(n) for n, k in re.findall(r"(\d+) ([^;]+);", edits) if re.fullmatch(pat, k.strip()))
rows = [dict(order=0, rung="plain", kind="plain", k="", roots="both", text=plain, text_plain=plain, delta=0,
             rewrites=0, single_exact=0, single=0, pointers_exact=0, pointers=0)]
for order, (key, label, kind) in enumerate(RUNGS, 1):
    for k in ("1", "4"):
        for shared in (False, True):
            if shared and key in FIXED:
                continue
            row = f"{key}_k{k}" + ("_roots" if shared else "")
            if row not in latest:
                continue
            text, edits = latest[row]
            rows.append(dict(order=order, rung=label, kind=kind, k=k,
                             roots="both" if key in FIXED else "shared" if shared else "own",
                             text=text, text_plain=plain, delta=text - plain,
                             rewrites=cnt(edits, r"single exact|single|pointers exact|pointers"),
                             single_exact=cnt(edits, r"single exact"), single=cnt(edits, r"single"),
                             pointers_exact=cnt(edits, r"pointers exact"), pointers=cnt(edits, r"pointers")))
w = csv.DictWriter(open(sys.argv[1], "w", newline=""), fieldnames=list(rows[0].keys()))
w.writeheader(); w.writerows(rows)
print(len(rows), "rows; missing:", [f"{k}_k{kk}{s}" for k, _, _ in RUNGS for kk in "14" for s in ("", "_roots")
                                     if not (s and k in FIXED) and f"{k}_k{kk}{s}" not in latest])
