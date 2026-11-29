#!/usr/bin/env python3
"""Performance-oracle rows for the dashboard's rewrites and candidates tables.

Usage: oracle_cards.py DATASETS_DIR ORACLE_RESULTS_DIR

Appends (replacing earlier ones) a "performance oracle" row to
tv_/vi_/rg_rewrites.csv and tv_/vi_/rg_candidates.csv, and to mx_rewrites.csv
/ mx_candidates.csv (summed over the 15 Morphic ports), from the oracle
results (resolve.py's oracle_sites.tsv per program, the K=1 / K=4 builds'
edit kinds). Rewrites: as the other rungs, from the edit kinds; sites = the
program's compiled dispatch sites (the CHA row's count), "not reached" = the
ones no workload ran; narrower / same / wider than CHA are left empty (the
oracle's sets are observed targets, not compared per site). Candidates:
per site that ran, its observed targets (instances; merged duplicates
counted); sites no workload ran count as not reached (final sets: left
dynamic, as are ran sites the oracle leaves out).
"""
import collections
import csv
import glob
import os
import sys

ds, res = sys.argv[1:3]
# BUILD_ROOT + CONFIG (bench_matrix.sh's layout): twovariant / visitor /
# ripgrep's oracle store in BUILD_ROOT/<app>/<CONFIG>/oracle/store, the oracle
# builds' edit kinds in BUILD_ROOT/<app>/<CONFIG>/oracle_k<K>_canon/results;
# without them, ORACLE_RESULTS_DIR/<program>/store and store.k<K> (Morphic
# always).
build_root, config = os.environ.get("BUILD_ROOT"), os.environ.get("CONFIG", "default")
APPS = {"twovariant": "twovariant-ex", "visitor": "visitor-use", "ripgrep": "ripgrep"}
LABEL = "performance oracle"
BUCKETS = ["0", "1", "2", "3", "4", "5-8", "9-16", "17+"]


def bucket(n):
    return str(n) if n <= 4 else "5-8" if n <= 8 else "9-16" if n <= 16 else "17+"


def read(path):
    with open(path, newline="") as f:
        return list(csv.DictReader(f))


def write(path, rows):
    keys = list(rows[0].keys())
    for r in rows:
        for k in r:
            if k not in keys:
                keys.append(k)
    with open(path, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=keys, restval="")
        w.writeheader()
        w.writerows(rows)


def sites_report(store_dir):
    """Per site that ran: (number of observed targets, stored?)."""
    out = []
    for line in open(f"{store_dir}/oracle_sites.tsv").read().splitlines()[1:]:
        f = line.split("\t")
        n = 0
        for t in f[5].split("; "):
            n += 1
            if "(+" in t:
                n += int(t.split("(+")[1].split(" ")[0])
        out.append((n, f[4] == "stored"))
    return out


def edits(store_dir, k, results=None):
    kinds = collections.Counter()
    path = f"{results or store_dir + '.k' + str(k)}/verifopt_edit_kind_stats.txt"
    for line in open(path) if os.path.exists(path) else []:
        line = line.strip()
        kind = ("single exact" if line == "single exact" else "single" if line == "single"
                else "pointers exact" if line.startswith("pointers") and line.endswith("exact")
                else "pointers" if line.startswith("pointers") else "too many" if line.startswith("skipped too_many")
                else "incomplete" if line.startswith("skipped incomplete") else "other")
        kinds[kind] += 1
    return kinds


def cand_row(order, ran, total, extra):
    n, f = collections.Counter(), collections.Counter()
    dist_n, dist_f = collections.Counter(), collections.Counter()
    for cnt, stored in ran:
        n[bucket(cnt)] += 1
        dist_n[cnt] += 1
        if stored:
            f[bucket(cnt)] += 1
            dist_f[cnt] += 1
        else:
            f["dynamic"] += 1
    unreached = max(total - len(ran), 0)
    f["dynamic"] += unreached
    dist = lambda c: ";".join(f"{k}:{c[k]}" for k in sorted(c))
    row = dict(order=order, analysis=LABEL, roots="both", **extra, sites=total,
               **{f"n_{b}": n[b] for b in BUCKETS}, n_na=0, n_unreached=unreached,
               **{f"f_{b}": f[b] for b in BUCKETS}, f_na=0, f_dynamic=f["dynamic"],
               n_dist=dist(dist_n), f_dist=dist(dist_f))
    return row


def strip(rows, col):
    return [r for r in rows if r.get(col) != LABEL]


# twovariant, visitor, ripgrep
for prefix, name in (("tv", "twovariant"), ("vi", "visitor"), ("rg", "ripgrep")):
    store = f"{build_root}/{APPS[name]}/{config}/oracle/store" if build_root else f"{res}/{name}/store"
    kres = (lambda k: f"{build_root}/{APPS[name]}/{config}/oracle_k{k}_canon/results") if build_root else (lambda k: None)
    if not os.path.exists(f"{store}/oracle_sites.tsv"):
        continue
    ran = sites_report(store)
    cands = strip(read(f"{ds}/{prefix}_candidates.csv"), "analysis")
    total = int(next(r["sites"] for r in cands if r["analysis"].startswith("CHA (")))
    order = max(int(r["order"]) for r in cands) + 1
    cands.append(cand_row(order, ran, total, {}))
    write(f"{ds}/{prefix}_candidates.csv", cands)
    rw = strip(read(f"{ds}/{prefix}_rewrites.csv"), "rung")
    order = max(int(r["order"]) for r in rw) + 1
    for k in (1, 4):
        e = edits(store, k, kres(k))
        rw.append(dict(order=order, rung=LABEL, k=k, canonical="yes", roots="both", sites=total,
                       sites_narrower="", sites_same="", sites_wider="", sites_unreached=max(total - len(ran), 0),
                       single_exact=e["single exact"], single=e["single"], pointers_exact=e["pointers exact"],
                       pointers=e["pointers"],
                       rewrites=e["single exact"] + e["single"] + e["pointers exact"] + e["pointers"],
                       skipped_too_many=e["too many"], skipped_incomplete=e["incomplete"], check="ok"))
    write(f"{ds}/{prefix}_rewrites.csv", rw)
    print(prefix, len(ran), "sites ran of", total)

# Morphic: summed over the ports
ports = sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob(f"{res}/morphic/*/store"))
if ports:
    ran_all, rewrites = [], {1: 0, 4: 0}
    for p in ports:
        store = f"{res}/morphic/{p}/store"
        ran_all += sites_report(store)
        for k in (1, 4):
            e = edits(store, k)
            rewrites[k] += e["single exact"] + e["single"] + e["pointers exact"] + e["pointers"]
    cands = strip(read(f"{ds}/mx_candidates.csv"), "analysis")
    total = int(next(r["sites"] for r in cands if r["analysis"].startswith("CHA (")))
    order = max(int(r["order"]) for r in cands) + 1
    cands.append(cand_row(order, ran_all, total, {"ports": len(ports)}))
    write(f"{ds}/mx_candidates.csv", cands)
    rw = strip(read(f"{ds}/mx_rewrites.csv"), "rung")
    order = max(int(r["order"]) for r in rw) + 1
    for k in (1, 4):
        rw.append(dict(order=order, rung=LABEL, k=k, canonical="yes", roots="own", ports=len(ports), rewrites=rewrites[k]))
    write(f"{ds}/mx_rewrites.csv", rw)
    print("mx", len(ran_all), "sites ran of", total, "rewrites", rewrites)
