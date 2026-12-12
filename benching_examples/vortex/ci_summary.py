"""CI (compiled instances, VTmax: rung 3's bound) per dispatch site, from the RTA runs' stats
(rta_sites_<app>.csv's vtmax column - computed in the same analysis builds). Static, per site.
Buckets: n/a (closure dispatch: Fn* traits, which CI can't bound), incomplete, 0, 1, 2, 3-9, 10+;
and 1..4. Per app, all sites pooled, and the mean over apps. -> ci_summary.csv, printed table."""
import csv, glob, os, statistics
B = ["n/a", "incomplete", "0", "1", "2", "3-9", "10+"]
def bucket(v):
    v = v.strip()
    if v in ("n/a", ""): return "n/a"
    if not v.isdigit(): return "incomplete"
    n = int(v)
    return "0" if n == 0 else "1" if n == 1 else "2" if n == 2 else "3-9" if n < 10 else "10+"
rows, pooled, total = [], {b: 0 for b in B + ["1..4"]}, 0
for p in sorted(glob.glob("rta_sites_*.csv")):
    app = os.path.basename(p)[10:-4]
    c = {b: 0 for b in B + ["1..4"]}; n = 0
    for r in csv.DictReader(open(p)):
        b = bucket(r["vtmax"]); c[b] += 1; n += 1
        if r["vtmax"].strip().isdigit() and 1 <= int(r["vtmax"]) <= 4: c["1..4"] += 1
    for k in c: pooled[k] += c[k]
    total += n
    rows.append(dict(app=app, sites=n, **{k: round(100 * v / n, 1) for k, v in c.items()}))
mean = {k: round(statistics.mean(r[k] for r in rows), 1) for k in B + ["1..4"]}
w = csv.DictWriter(open("ci_summary.csv", "w", newline=""), fieldnames=list(rows[0].keys()))
w.writeheader(); w.writerows(rows)
w.writerow(dict(app="ALL (pooled)", sites=total, **{k: round(100 * v / total, 1) for k, v in pooled.items()}))
w.writerow(dict(app="MEAN over apps", sites="", **mean))
print(f"{'app':14}{'sites':>7}" + "".join(f"{b:>11}" for b in B + ['1..4']))
for r in rows + [dict(app="ALL (pooled)", sites=total, **{k: round(100 * v / total, 1) for k, v in pooled.items()}), dict(app="MEAN", sites="", **mean)]:
    print(f"{r['app']:14}{r['sites']!s:>7}" + "".join(f"{r[b]:>11}" for b in B + ['1..4']))
