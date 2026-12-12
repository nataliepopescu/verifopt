#!/usr/bin/env python3
"""CI and RTA weighted by dynamic calls (Dec 10), next to the oracle (same weighting as Vortex:
share of dynamic calls by a site's target count, mean over apps).

Each executed site (oracle_sites_<app>.csv: site id, hits, observed targets) carries its hits into
the bucket of a static count for that site:
  - RTA: the RTA store's exact instance list, joined by the store key itself (caller DefPathHash,
    bb, caller instance args - the recorder's site table records the same key); no store entry =
    "not reached / incomplete".
  - CI: the stats file's VTmax (compiled instances in a vtable; rung 3's bound), joined by
    (span file:line:col, bb) - stats has no hashes; several generic instances of one site take the
    largest count. "n/a" = closure dispatch (no CI bound).
Unmatched hits are reported per app. Usage: weighted.py [APP...] (default: the 25 apps with both)."""
import collections, csv, glob, json, os, re, statistics, sys

BR = os.path.expanduser("~/hack/verifopt-builds/vortex")
RES = os.path.expanduser("~/hack/verifopt/benching_examples/results/vortex")
FP = re.compile(r"Fingerprint\((\d+), (\d+)\)")
B = ("1", "2", "3-9", "10+")


def bucket(n):
    return "0" if n == 0 else "1" if n == 1 else "2" if n == 2 else "3-9" if n < 10 else "10+"


def fpb(a, b):
    return tuple(int(a).to_bytes(8, "little") + int(b).to_bytes(8, "little"))


def span_key(s):
    m = re.search(r"([^/\s\"]+\.rs):(\d+):(\d+)", s)
    return f"{m.group(1)}:{m.group(2)}:{m.group(3)}" if m else None


def app_rows(app):
    instr = f"{BR}/{app}/instr/results/oracle_sites"
    sites = {}  # id -> (store key, span key, bb)
    for p in glob.glob(f"{instr}/*.tsv"):
        for line in open(p, errors="replace"):
            f = line.rstrip("\n").split("\t")
            if len(f) < 8:
                continue
            args = tuple(fpb(a, b) for a, b in FP.findall(f[3])) if f[3] != "-" else ()
            key = (fpb(*FP.search(f[1]).groups()), int(f[2]), args)
            sites[int(f[0], 16)] = (key, span_key(f[7]), int(f[2]))
    store = json.load(open(f"{BR}/{app}/rta/results/verifopt_store.json"))
    rta = {}
    for k, targets in store["targets"]:
        rta[(tuple(k[0]), k[1], tuple(tuple(a) for a in k[2]))] = len(targets)
    ci = {}  # (span, bb) -> vtmax ('n/a' or int)
    cur = None
    for line in open(f"{BR}/{app}/rta/results/stats", errors="replace"):
        m = re.match(r"Caller: .*\(bb (\d+)\)", line)
        if m:
            cur = {"bb": int(m.group(1))}
            continue
        if cur is None:
            continue
        if line.startswith("Span: "):
            cur["span"] = span_key(line)
        m = re.match(r"(CHAmax|VTmax) \(([^)]*)\)", line)
        if m and "span" in cur:
            k = (cur["span"], cur["bb"])
            v = m.group(2).split(",")[0].strip()
            if m.group(1) == "CHAmax" and not v.isdigit():
                ci[k] = "n/a"
            elif m.group(1) == "VTmax" and v.isdigit() and ci.get(k) != "n/a":
                ci[k] = max(int(v), ci.get(k, 0))
    out = {"oracle": collections.Counter(), "rta": collections.Counter(), "ci": collections.Counter()}
    total = 0
    for r in csv.DictReader(open(f"{RES}/oracle_sites_{app}.csv")):
        h = int(r["hits"])
        if h == 0:
            continue
        total += h
        n = int(r["observed_targets"])
        out["oracle"][bucket(n)] += h
        out["oracle"]["le4"] += h if n <= 4 else 0
        s = sites.get(int(r["site"], 16))
        if s is None:
            out["rta"]["unmatched"] += h; out["ci"]["unmatched"] += h
            continue
        key, sk, bb = s
        if key in rta:
            n = rta[key]; out["rta"][bucket(n)] += h; out["rta"]["le4"] += h if 1 <= n <= 4 else 0
        else:
            out["rta"]["not reached / incomplete"] += h
        v = ci.get((sk, bb))
        if v is None:
            out["ci"]["unmatched"] += h
        elif v == "n/a":
            out["ci"]["n/a (closures)"] += h
        else:
            out["ci"][bucket(v)] += h; out["ci"]["le4"] += h if 1 <= v <= 4 else 0
    return total, {m: {k: 100 * v / total for k, v in c.items()} for m, c in out.items()}


S = [r for r in csv.DictReader(open(f"{RES}/summary.csv")) if not r["app"].startswith("POOLED")]
apps = sys.argv[1:] or [r["app"] for r in S if r["app"] != "sq" and r["rta_sites"] not in ("", "0")
                        and r["dyn_calls"] not in ("", "0")]
cols = {"oracle": list(B) + ["le4"],
        "ci": ["n/a (closures)", "unmatched", "0"] + list(B) + ["le4"],
        "rta": ["not reached / incomplete", "unmatched", "0"] + list(B) + ["le4"]}
per = {}
with open(f"{RES}/weighted_sites.csv", "w", newline="") as fh:
    w = csv.writer(fh)
    w.writerow(["app", "dyn_calls"] + [f"{m}:{c}" for m in cols for c in cols[m]])
    for app in apps:
        total, res = app_rows(app)
        per[app] = res
        w.writerow([app, total] + [f"{res[m].get(c, 0):.1f}" for m in cols for c in cols[m]])
    mean = {m: {c: statistics.mean(per[a][m].get(c, 0) for a in apps) for c in cols[m]} for m in cols}
    w.writerow(["MEAN over apps", ""] + [f"{mean[m][c]:.1f}" for m in cols for c in cols[m]])
print(len(apps), "apps")
for m in cols:
    print(m.upper(), " | ".join(f"{c} {mean[m][c]:.1f}" for c in cols[m]))
for a in apps:
    um = per[a]["ci"].get("unmatched", 0)
    if um > 1:
        print(f"  {a}: CI unmatched {um:.1f}% of calls, RTA unmatched {per[a]['rta'].get('unmatched', 0):.1f}%")
