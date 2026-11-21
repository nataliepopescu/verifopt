# Rewrite numbers per (rung, K, canonical) for one benchmark, default config:
# sites (per site from stats: not reached, or the analysis's set of impl
# functions narrower than / same as / wider than CHA's), edit kinds
# (verifopt_edit_kind_stats.txt),
# output check (check.txt lines). Usage: rewrites_table.py EXAMPLE_DIR CHECK_TXT OUT_CSV
# CHECK_TXT "-": no output check (imix: no hardware). Environment: RW_PREFIX,
# the results dirs' prefix before the row name (default bench_matrix.sh's
# "verifopt_results_bm_default_"); RW_TEXT, a file of "| row | ... | text N |"
# lines (imix_baselines.sh) - adds each row's .text and plain's.
import csv, os, re, sys, collections
ex, check_txt, out = sys.argv[1:4]
prefix = os.environ.get("RW_PREFIX", "verifopt_results_bm_default_")
texts = {}
if os.environ.get("RW_TEXT"):
    for line in open(os.environ["RW_TEXT"]):
        m = re.search(r"\| (\S+) \| rc 0 \|.*\| text (\d+) \|", line)
        if m: texts[m.group(1)] = m.group(2)
rungs = [("rung3", "Rung 3 (CHAmax everywhere)"), ("verifopt", "verifopt"),
         ("voco", "verifopt, compiled instances only"), ("vofb", "verifopt, RTA fallback"),
         ("rta", "RTA as published"), ("rtax", "RTA, verifopt's additions"),
         ("ander", "rupta Andersen"), ("cs1", "rupta call-site sensitive, k=1")]
checks = {}
for line in (open(check_txt) if check_txt != "-" else []):
    m = re.match(r"default (\S+) checksums\+exit (ok|BAD)", line)
    if m: checks[m.group(1)] = m.group(2)
# roots: "own" (each analysis's published entry) or "shared" (VERIFOPT_ROOTS=
# shared, row suffix _roots); "both" where the setting changes nothing: rung 3
# (no analysis) and extended RTA (always the shared roots).
roots_fixed = {"rung3", "rtax"}
rows = []
for order, (key, label) in enumerate(rungs):
    for k, canon, shared in (("1", False, False), ("4", False, False), ("4", True, False),
                             ("1", False, True), ("4", True, True)):
        if shared and key in roots_fixed:
            continue
        row = f"{key}_k{k}" + ("_roots" if shared else "") + ("_canon" if canon else "")
        d = f"{ex}/{prefix}{row}_target"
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
            roots="both" if key in roots_fixed else "shared" if shared else "own",
            sites=sum(sites.values()), sites_narrower=sites["narrower"], sites_same=sites["same"],
            sites_wider=sites["wider"], sites_unreached=sites["unreached"],
            single_exact=cnt(r"single exact"), single=cnt(r"single"),
            pointers_exact=cnt(r"pointers n=\d+ exact"), pointers=cnt(r"pointers n=\d+"),
            rewrites=cnt(r"single exact|single|pointers n=\d+ exact|pointers n=\d+"),
            skipped_too_many=cnt(r"skipped too_many_targets n=\d+"), skipped_incomplete=cnt(r"skipped incomplete .*"),
            check={"ok": "ok", "BAD": "fails"}.get(checks.get(row, ""), "not checked"),
            **({"text": texts.get(row, ""), "text_plain": texts.get("plain", "")} if texts else {})))
w = csv.DictWriter(open(out, "w", newline=""), fieldnames=list(rows[0].keys()))
w.writeheader(); w.writerows(rows)
print(len(rows), "rows")

# Second table (optional 4th argument, OUT_CANDIDATES_CSV): per analysis, how
# many sites ended up with N target functions (impls; distinct functions, so
# an impl reached for several receiver types counts once). The analyses' sets
# don't depend on K: read from the K=1 run. Reference rows from rung 3's stats:
# CHA (every impl of the method) and CHAmax (impls with a compiled instance;
# n/a at Fn* dispatch, where CHA can't list closures).
if len(sys.argv) > 4:
    buckets = ["0", "1", "2", "3", "4", "5-8", "9-16", "17+"]
    def bucket(n):
        return str(n) if n <= 4 else "5-8" if n <= 8 else "9-16" if n <= 16 else "17+"
    def blocks(row):
        try:
            return open(f"{ex}/{prefix}{row}_target/stats").read().split("\nCaller: ")[1:]
        except FileNotFoundError:
            return None
    fns = lambda block, tag: set(re.findall(r"(?:\[|, )\(DefId \{ id: (\d+)", re.search(rf"^{tag} \(\d+\): (.*)$", block, re.M).group(1)))
    out_rows = []
    def add(order, label, counts, roots="both"):
        out_rows.append(dict(order=order, analysis=label, roots=roots, sites=sum(counts.values()),
                             **{f"n_{b}": counts[b] for b in buckets + ["na", "unreached"]}))
    ref = blocks("rung3_k1")
    if ref:
        c = collections.Counter(bucket(len(fns(b, "CHA"))) for b in ref)
        add(0, "CHA (every impl)", c)
        c = collections.Counter()
        for b in ref:
            m = re.search(r"^CHAmax \((n/a|\d+)[^)]*\): (.*)$", b, re.M)
            c["na" if m.group(1) == "n/a" else bucket(len(re.findall(r" x[1-9]\d*(?:,|\]|$)", m.group(2))))] += 1
        add(1, "CHAmax (impls with a compiled instance)", c)
    for order, (key, label) in enumerate(rungs):
        if key == "rung3":
            continue
        for shared in (False, True):
            if shared and key in roots_fixed:
                continue
            bl = blocks(f"{key}_k1" + ("_roots" if shared else ""))
            if bl is None:
                continue
            c = collections.Counter()
            for b in bl:
                if re.search(r"^Source: not reached", b, re.M):
                    c["unreached"] += 1
                else:
                    c[bucket(len(fns(b, "FSA")))] += 1
            add(order + 2, label, c, "both" if key in roots_fixed else "shared" if shared else "own")
    w = csv.DictWriter(open(sys.argv[4], "w", newline=""), fieldnames=list(out_rows[0].keys()))
    w.writeheader(); w.writerows(out_rows)
    print(len(out_rows), "candidate rows")
