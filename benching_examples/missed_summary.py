# Aggregates the missed-site attribution (missed_sites.csv of the
# VERIFOPT_MISSED=1 analysis-only builds, at_<config>_<bench>_<row>_target)
# into one table for the dashboard:
# bench,config,rung,roots,port,category,category_name,subcategory,sites.
# rung: verifopt (core-verifopt, the RTA fallback), vocha (the analysis
# before it), voco, rta, rtax, ander, cs1, rung3; roots: own / shared (a
# _roots row) / both (rtax and rung3 always use the shared roots or none).
# Usage: missed_summary.py OUT_CSV  (run from benching_examples/)
import csv, sys, os, collections

ROWS = ["verifopt", "vocha", "voco", "rta", "ander", "cs1", "rtax", "rung3"]
PORTS = "primes primes_iter primes_sieve quicksort parse_json calc unify words_trie text_stats lisp cfold deriv nqueens rbtree sudoku".split()
IMIX = os.path.expanduser("~/hack/verifopt-examples/tock/boards/imix")

runs = []
for rung in ROWS:
    for roots in (["both"] if rung in ("rtax", "rung3") else ["own", "shared"]):
        row = rung + ("_roots" if roots == "shared" else "")
        for cfg in ("default", "lto"):
            runs.append(("twovariant", cfg, rung, roots, "-", f"twovariant-ex/verifopt_results_at_{cfg}_twovariant_{row}_target"))
            runs.append(("visitor", cfg, rung, roots, "-", f"visitor-ex/visitor-use/verifopt_results_at_{cfg}_visitor_{row}_target"))
        for port in PORTS:
            runs.append(("morphic", "default", rung, roots, port, f"morphic-ex/verifopt_results_at_default_{port}_{row}_target"))
        runs.append(("imix", "default", rung, roots, "-", f"{IMIX}/verifopt_results_at_default_imix_{row}_target"))

c = collections.Counter()
names = {}
missing = []
for bench, cfg, rung, roots, port, d in runs:
    p = os.path.join(d, "missed_sites.csv")
    if not os.path.exists(p):
        missing.append(f"{bench} {cfg} {rung} {roots} {port}")
        continue
    for r in csv.DictReader(open(p)):
        c[(bench, cfg, rung, roots, port, r["category"], r["subcategory"])] += 1
        names[r["category"]] = r["category_name"]
w = csv.writer(open(sys.argv[1], "w", newline=""))
w.writerow(["bench", "config", "rung", "roots", "port", "category", "category_name", "subcategory", "sites"])
for (bench, cfg, rung, roots, port, cat, sub), n in sorted(c.items()):
    w.writerow([bench, cfg, rung, roots, port, cat, names[cat], sub, n])
for m in missing: print("missing:", m)
print(len(c), "rows;", len(runs) - len(missing), "runs present,", len(missing), "missing")
