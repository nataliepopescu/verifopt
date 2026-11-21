# Rewrite numbers per (rung, K, canonical) for one benchmark, default config:
# site sources (stats "Sources:"), edit kinds (verifopt_edit_kind_stats.txt),
# output check (check.txt lines). Usage: rewrites_table.py EXAMPLE_DIR CHECK_TXT OUT_CSV
import csv, re, sys, collections
ex, check_txt, out = sys.argv[1:4]
rungs = [("rung3", "Rung 3 (CHAmax everywhere)"), ("verifopt", "verifopt"),
         ("rta", "RTA as published"), ("rtax", "RTA, verifopt's additions"),
         ("ander", "rupta Andersen"), ("cs1", "rupta call-site sensitive, k=1")]
checks = {}
for line in open(check_txt):
    m = re.match(r"default (\S+) checksums\+exit (ok|BAD)", line)
    if m: checks[m.group(1)] = m.group(2)
rows = []
for order, (key, label) in enumerate(rungs):
    for k, canon in (("1", False), ("4", False), ("4", True)):
        row = f"{key}_k{k}" + ("_canon" if canon else "")
        d = f"{ex}/verifopt_results_bm_default_{row}_target"
        try:
            stats = open(f"{d}/stats").read()
            kinds = collections.Counter(l.strip() for l in open(f"{d}/verifopt_edit_kind_stats.txt"))
        except FileNotFoundError:
            continue
        m = re.search(r"Sources: (\d+) sites: analysis (\d+), analysis fell back to CHA (\d+), not reached[^\d]*(\d+)", stats)
        tot, an, cha, unr = map(int, m.groups())
        cnt = lambda p: sum(v for kk, v in kinds.items() if re.fullmatch(p, kk))
        rows.append(dict(order=order, rung=label, k=k, canonical="yes" if canon else "no",
            sites=tot, sites_analysis=an, sites_cha=cha, sites_unreached=unr,
            single_exact=cnt(r"single exact"), single=cnt(r"single"),
            pointers_exact=cnt(r"pointers n=\d+ exact"), pointers=cnt(r"pointers n=\d+"),
            rewrites=cnt(r"single exact|single|pointers n=\d+ exact|pointers n=\d+"),
            skipped_too_many=cnt(r"skipped too_many_targets n=\d+"), skipped_incomplete=cnt(r"skipped incomplete .*"),
            check={"ok": "ok", "BAD": "fails"}.get(checks.get(row, ""), "not checked")))
w = csv.DictWriter(open(out, "w", newline=""), fieldnames=list(rows[0].keys()))
w.writeheader(); w.writerows(rows)
print(len(rows), "rows")
