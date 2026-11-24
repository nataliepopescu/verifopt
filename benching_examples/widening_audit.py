# Widening audit, phase 1: per benchmark, how often each approximation fires
# (the --ASSUMPTIONS-- summary of an analysis build's stats: distinct
# functions / calls per reason). Usage: widening_audit.py OUT_CSV ROW
# (ROW: the attribution row, e.g. verifopt = core-verifopt, own entry).
import csv, os, re, sys
out, row = sys.argv[1], sys.argv[2]
IMIX = os.path.expanduser("~/hack/verifopt-examples/tock/boards/imix")
PORTS = "primes primes_iter primes_sieve quicksort parse_json calc unify words_trie text_stats lisp cfold deriv nqueens rbtree sudoku".split()
runs = [("twovariant", f"twovariant-ex/verifopt_results_at_default_twovariant_{row}_target"),
        ("visitor", f"visitor-ex/visitor-use/verifopt_results_at_default_visitor_{row}_target")]
runs += [(f"morphic/{p}", f"morphic-ex/verifopt_results_at_default_{p}_{row}_target") for p in PORTS]
runs += [("imix", f"{IMIX}/verifopt_results_at_default_imix_{row}_target")]
rows = []
for bench, d in runs:
    p = f"{d}/stats"
    if not os.path.exists(p):
        continue
    t = open(p).read()
    m = re.search(r"Summary \(distinct functions / calls\):\n((?:  .*\n)+)", t)
    if not m:
        continue
    for line in m.group(1).splitlines():
        mm = re.match(r"  (.*): (\d+) / (\d+)$", line)
        if mm:
            rows.append(dict(bench=bench, reason=mm.group(1), functions=int(mm.group(2)), calls=int(mm.group(3))))
w = csv.DictWriter(open(out, "w", newline=""), fieldnames=["bench", "reason", "functions", "calls"])
w.writeheader(); w.writerows(rows)
benches = sorted({r["bench"] for r in rows}, key=lambda b: (b.startswith("morphic"), b))
reasons = sorted({r["reason"] for r in rows})
get = {(r["bench"], r["reason"]): r["calls"] for r in rows}
print(f"{'reason':95}" + "".join(f"{b.split('/')[-1][:9]:>10}" for b in benches))
for rs in reasons:
    print(f"{rs[:94]:95}" + "".join(f"{get.get((b, rs), 0):>10}" for b in benches))
