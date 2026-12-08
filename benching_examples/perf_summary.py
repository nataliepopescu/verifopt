"""Performance matrix summary (perf_time.sh's output, results/perf_dec6):
one row per program, config, row, workload: median, q1, q3, runs (twovariant / visitor: ns per
dispatch / iteration over INVOCATIONS runs; ripgrep: seconds over 20 runs), the distinct binary it
was timed as (rep), and the speedup vs plain of the same config (canonical rows vs canonical
plain): plain median / row median.
Usage: perf_summary.py RESULTS_DIR   -> RESULTS_DIR/summary.csv (+ printed tables)"""
import csv, glob, json, os, statistics, sys
d = sys.argv[1]
man = list(csv.DictReader(open(f"{d}/manifest.csv")))
def quart(xs):
    xs = sorted(xs); q = statistics.quantiles(xs, n=4) if len(xs) > 1 else [xs[0]] * 3
    return statistics.median(xs), q[0], q[2]
times = {}   # (program, rep, workload) -> [values]
for prog in ("twovariant", "visitor", "sqlparser", "lsmtree"):
    p = f"{d}/micro_{prog}.csv"
    if not os.path.exists(p): continue
    for r in csv.DictReader(open(p)):
        times.setdefault((prog, r["rep"], r["workload"]), []).append(float(r["ns_per_dispatch"]))
# ripgrep: rg_interleaved.py's rg_times.csv (Dec 7), else hyperfine sessions (perf_dec6)
if os.path.exists(f"{d}/rg_times.csv"):
    for r in csv.DictReader(open(f"{d}/rg_times.csv")):
        times.setdefault(("ripgrep", r["rep"], r["workload"]), []).append(float(r["seconds"]))
for p in sorted(glob.glob(f"{d}/rg/hf_*.json")):
    wl = os.path.basename(p)[3:-5]
    for r in json.load(open(p))["results"]:
        times[("ripgrep", r["command"], wl)] = r["times"]
workloads = {}
for (prog, _, wl) in times: workloads.setdefault(prog, [])
for (prog, _, wl) in times:
    if wl not in workloads[prog]: workloads[prog].append(wl)
rows = []
for m in man:
    prog = m["program"]
    for wl in workloads.get(prog, []):
        xs = times.get((prog, m["rep"], wl))
        if not xs: continue
        med, q1, q3 = quart(xs)
        rows.append(dict(program=prog, config=m["config"], row=m["row"], workload=wl, rep=m["rep"],
                         median=med, q1=q1, q3=q3, runs=len(xs),
                         unit="ns/dispatch" if prog != "ripgrep" else "s"))
base = {(r["program"], r["config"], r["workload"], r["row"]): r["median"] for r in rows if r["row"] in ("plain", "plain_canon")}
for r in rows:
    b = base.get((r["program"], r["config"], r["workload"], "plain_canon" if r["row"].endswith("_canon") else "plain"))
    r["speedup"] = round(b / r["median"], 4) if b else ""
# Rewrite-back cases: also vs the generic / enum build (row "baseline", perf_dedupe.py): 1.0 = as
# fast as the hand-written workaround.
bl = {(r["program"], r["config"], r["workload"]): r["median"] for r in rows if r["row"] == "baseline"}
for r in rows:
    b = bl.get((r["program"], r["config"], r["workload"]))
    r["vs_baseline"] = round(b / r["median"], 4) if b else ""
w = csv.DictWriter(open(f"{d}/summary.csv", "w", newline=""), fieldnames=list(rows[0].keys())); w.writeheader(); w.writerows(rows)
for prog in workloads:
    print(f"\n## {prog} (speedup vs plain of the config; canonical rows vs canonical plain)")
    wls = workloads[prog]
    print(f"{'config/row':34}" + "".join(f"{w[:11]:>12}" for w in wls))
    for cfg in ("lto", "lto_elim", "lto_vfe_elim", "lto_vfe"):
        for r0 in [r for r in rows if r["program"] == prog and r["config"] == cfg and r["workload"] == wls[0]]:
            vals = {r["workload"]: r["speedup"] for r in rows if r["program"] == prog and r["config"] == cfg and r["row"] == r0["row"]}
            print(f"{cfg + '/' + r0['row']:34}" + "".join(f"{vals.get(w, ''):>12}" for w in wls))
