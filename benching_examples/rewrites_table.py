# Rewrite numbers per (rung, K, canonical) for one benchmark, default config:
# sites (per site from stats: not reached, or the analysis's set of impl
# functions narrower than / same as / wider than CHA's), edit kinds
# (verifopt_edit_kind_stats.txt),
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
        # A reached site is narrower / same / wider by its set of impl functions
        # against CHA's ("wider": not a subset).
        sites = collections.Counter()
        for block in stats.split("\nCaller: ")[1:]:
            if re.search(r"^Source: not reached", block, re.M):
                sites["unreached"] += 1
                continue
            # each target's own function: the DefId opening its (function, args)
            # tuple, not the types' DefIds inside the args (`AdtDef(DefId ..`)
            ids = lambda tag: set(re.findall(r"(?:\[|, )\(DefId \{ id: (\d+)", re.search(rf"^{tag} \(\d+\): (.*)$", block, re.M).group(1)))
            cha_set, an_set = ids("CHA"), ids("FSA")
            sites["same" if an_set == cha_set else "narrower" if an_set < cha_set else "wider"] += 1
        cnt = lambda p: sum(v for kk, v in kinds.items() if re.fullmatch(p, kk))
        rows.append(dict(order=order, rung=label, k=k, canonical="yes" if canon else "no",
            sites=sum(sites.values()), sites_narrower=sites["narrower"], sites_same=sites["same"],
            sites_wider=sites["wider"], sites_unreached=sites["unreached"],
            single_exact=cnt(r"single exact"), single=cnt(r"single"),
            pointers_exact=cnt(r"pointers n=\d+ exact"), pointers=cnt(r"pointers n=\d+"),
            rewrites=cnt(r"single exact|single|pointers n=\d+ exact|pointers n=\d+"),
            skipped_too_many=cnt(r"skipped too_many_targets n=\d+"), skipped_incomplete=cnt(r"skipped incomplete .*"),
            check={"ok": "ok", "BAD": "fails"}.get(checks.get(row, ""), "not checked")))
w = csv.DictWriter(open(out, "w", newline=""), fieldnames=list(rows[0].keys()))
w.writeheader(); w.writerows(rows)
print(len(rows), "rows")
