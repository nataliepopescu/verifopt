# Rewrite numbers per (rung, K, canonical) for one benchmark, one config
# (RW_CONFIG, default "default"; with RW_PREFIX for its results dirs):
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
# RW_ROWDIR: a row's results dir as a pattern with {row} (bench_matrix.sh's
# BUILD_ROOT layout, e.g. BUILD_ROOT/<app>/<config>/{row}/results), instead of
# EXAMPLE_DIR/<RW_PREFIX><row>_target.
rowdir_pat = os.environ.get("RW_ROWDIR")
def rowdir(row):
    return rowdir_pat.format(row=row) if rowdir_pat else f"{ex}/{prefix}{row}_target"
def stats_of(row):
    """A row's stats; a rewrite-only K > 1 row (K_FROM=1) has none: its K = 1
    row's (same analysis and roots - the sets don't depend on K)."""
    try:
        return open(f"{rowdir(row)}/stats").read()
    except FileNotFoundError:
        k1 = re.sub(r"_k\d+", "_k1", row).replace("_canon", "")
        return open(f"{rowdir(k1)}/stats").read()
texts = {}
if os.environ.get("RW_TEXT"):
    for line in open(os.environ["RW_TEXT"]):
        m = re.search(r"\| (\S+) \| rc 0 \|.*\| text (\d+) \|", line)
        if m: texts[m.group(1)] = m.group(2)
# "verifopt" rows are core-verifopt (the RTA fallback, the default since Nov
# 23), labelled as the dashboard's other tabs do; vofb rows (the fallback
# named explicitly, before Nov 23) are the same analysis.
rungs = [("rung3", "Rung 3 (CHAmax everywhere)"), ("verifopt", "verifopt, RTA fallback"),
         ("vocha", "verifopt, CHA fallback"),
         ("voco", "verifopt, compiled instances only"),
         ("rta", "RTA as published"), ("rtax", "RTA, verifopt's additions"),
         ("ander", "rupta Andersen"), ("cs1", "rupta call-site sensitive, k=1")]
checks = {}
for line in (open(check_txt) if check_txt != "-" else []):
    m = re.match(os.environ.get("RW_CONFIG", "default") + r" (\S+) checksums\+exit (ok|BAD)", line)
    if m: checks[m.group(1)] = m.group(2)
    # rg_matrix.sh's check: the full workload output and rg_cmp.sh (whose
    # unsorted "rg fn core" may differ between plain runs too)
    m = re.match(os.environ.get("RW_CONFIG", "default") + r" (\S+) \| 34 workloads (= plain|DIFFER).*rg_cmp.sh: \d+ commands, (\d+) differ", line)
    if m: checks[m.group(1)] = "ok" if m.group(2) == "= plain" and int(m.group(3)) <= 1 else "BAD"
# roots: "own" (each analysis's published entry) or "shared" (VERIFOPT_ROOTS=
# shared, row suffix _roots); "both" where the setting changes nothing: rung 3
# (no analysis) and extended RTA (always the shared roots).
roots_fixed = {"rung3", "rtax"}
rows = []
for order, (key, label) in enumerate(rungs):
    for k, canon, shared in (("1", False, False), ("1", True, False), ("2", True, False),
                             ("4", False, False), ("4", True, False),
                             ("1", False, True), ("4", True, True)):
        if shared and key in roots_fixed:
            continue
        row = f"{key}_k{k}" + ("_roots" if shared else "") + ("_canon" if canon else "")
        d = rowdir(row)
        try:
            stats = stats_of(row)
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
            return stats_of(row).split("\nCaller: ")[1:]
        except FileNotFoundError:
            return None
    fns = lambda block, tag: set(re.findall(r"(?:\[|, )\(DefId \{ id: (\d+)", re.search(rf"^{tag} \(\d+\): (.*)$", block, re.M).group(1)))
    # Instance-level counts (i_* columns): what the rewrite compares against - each concrete
    # instance is its own candidate. A set entry with generic args is one instance; an impl
    # without (a CHA-level candidate) counts its instances held in some vtable (the site's VTmax
    # line, "impl xN"; its CHAmax line without vtable data); one not listed counts 1 (closures).
    # Reference rows: CHA -> every compiled instance of its impls (CHAmax's total), CHAmax -> the
    # instances held in some vtable (VTmax's total, the bound the rewrite uses).
    def per_impl(block, tag):
        m = re.search(rf"^{tag} \((n/a|\d+)[^)]*\): \[(.*)\]$", block, re.M)
        if not m or m.group(1) == "n/a":
            return None
        parts = re.split(r" x(\d+)(?:, |$)", m.group(2))
        return {parts[i]: int(parts[i + 1]) for i in range(0, len(parts) - 1, 2)}
    def total(block, tag):
        m = re.search(rf"^{tag} \((n/a|\d+)", block, re.M)
        return None if not m or m.group(1) == "n/a" else int(m.group(1))
    def instances(block, tag):
        line = re.search(rf"^{tag} \(\d+\): (.*)$", block, re.M).group(1)
        vt = per_impl(block, "VTmax") or {}
        ch = per_impl(block, "CHAmax") or {}
        some = len(re.findall(r"\(DefId \{ id: \d+, name: \"[^\"]*\" \}, Some\(", line))
        nones = set(re.findall(r"\(DefId \{ id: \d+, name: \"([^\"]*)\" \}, None\)", line))
        return some + sum(vt.get(n, ch.get(n, 1)) for n in nones)
    out_rows = []
    # Final sets (f_*): every site at the set it ends up with. Verifopt's
    # rows: its own set where reached, else the CHA list it falls back to (the
    # stats' FSA line holds it). RTA / rupta: own set where reached; an
    # unreached site stays the dyn call ("dynamic"). CHA / CHAmax: as n_*.
    # Counters keyed by the exact number of target functions (ints) or by
    # "na" / "unreached" / "dynamic"; the CSV gets the buckets and, for the
    # charts, the exact distribution ("n:sites;..." in n_dist / f_dist).
    def add(order, label, counts, roots="both", final=None, icounts=None, ifinal=None):
        final = final if final is not None else counts
        icounts = icounts if icounts is not None else collections.Counter()
        ifinal = ifinal if ifinal is not None else icounts
        def bucketed(c):
            out = collections.Counter()
            for k, v in c.items():
                out[bucket(k) if isinstance(k, int) else k] += v
            return out
        dist = lambda c: ";".join(f"{k}:{c[k]}" for k in sorted(k for k in c if isinstance(k, int)))
        bc, bf = bucketed(counts), bucketed(final)
        out_rows.append(dict(order=order, analysis=label, roots=roots, sites=sum(counts.values()),
                             **{f"n_{b}": bc[b] for b in buckets + ["na", "unreached"]},
                             **{f"f_{b}": bf[b] for b in buckets + ["na", "dynamic"]},
                             n_dist=dist(counts), f_dist=dist(final),
                             **{f"i_n_{b}": bucketed(icounts)[b] for b in buckets + ["na", "unreached"]},
                             **{f"i_f_{b}": bucketed(ifinal)[b] for b in buckets + ["na", "dynamic"]},
                             i_n_dist=dist(icounts), i_f_dist=dist(ifinal)))
    ref = blocks("rung3_k1")
    if ref:
        # n/a where CHAmax is n/a: a trait with builtin impls (Fn*, Future, ...)
        # or closure dispatch, where CHA lists only the explicit impls - not
        # the closures - so its count would understate the candidates.
        c = collections.Counter("na" if re.search(r"^CHAmax \(n/a", b, re.M) else len(fns(b, "CHA")) for b in ref)
        ic = collections.Counter("na" if total(b, "CHAmax") is None else total(b, "CHAmax") for b in ref)
        add(0, "CHA (every impl)", c, icounts=ic)
        c = collections.Counter()
        for b in ref:
            m = re.search(r"^CHAmax \((n/a|\d+)[^)]*\): (.*)$", b, re.M)
            c["na" if m.group(1) == "n/a" else len(re.findall(r" x[1-9]\d*(?:,|\]|$)", m.group(2)))] += 1
        # instances held in some vtable (VTmax); CHAmax's total where there is no vtable data
        ic = collections.Counter("na" if total(b, "CHAmax") is None else
                                 (total(b, "VTmax") if total(b, "VTmax") is not None else total(b, "CHAmax")) for b in ref)
        add(1, "CHAmax (impls with a compiled instance)", c, icounts=ic)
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
            f = collections.Counter()
            ic = collections.Counter()
            fi = collections.Counter()
            falls_back = key in ("verifopt", "vocha", "voco")
            for b in bl:
                own = fns(b, "FSA")
                own_i = instances(b, "FSA")
                unreached = bool(re.search(r"^Source: not reached", b, re.M))
                c["unreached" if unreached else len(own)] += 1
                ic["unreached" if unreached else own_i] += 1
                if not falls_back:
                    f["dynamic" if unreached else len(own)] += 1
                    fi["dynamic" if unreached else own_i] += 1
                    continue
                # Verifopt's final set: the compiled-instance bound wherever it
                # applies (complete, not n/a) - at unreached / CHA-equal sites
                # the bound itself, elsewhere the smaller of the two (as the
                # store does); otherwise its own set (the CHA list if unreached).
                final = len(own)
                at_cha = own == fns(b, "CHA")
                m = re.search(r"^CHAmax \((n/a|\d+)([^)]*)\): (.*)$", b, re.M)
                if m and m.group(1) == "n/a" and (unreached or at_cha):
                    # CHA's list where CHA can't list the real targets (Fn*
                    # dispatch: closures) and nothing bounds it: undecided, as
                    # in the CHAmax row - not "2 targets".
                    f["na"] += 1
                    fi["na"] += 1
                    continue
                final_i = own_i
                if m and m.group(1) != "n/a" and "incomplete" not in m.group(2):
                    bound = len(re.findall(r" x[1-9]\d*(?:,|\]|$)", m.group(3)))
                    final = bound if (unreached or at_cha) else min(final, bound)
                    vt = total(b, "VTmax")
                    bound_i = vt if vt is not None else total(b, "CHAmax")
                    final_i = bound_i if (unreached or at_cha) else min(own_i, bound_i)
                f[final] += 1
                fi[final_i] += 1
            add(order + 2, label, c, "both" if key in roots_fixed else "shared" if shared else "own", f, ic, fi)
    w = csv.DictWriter(open(sys.argv[4], "w", newline=""), fieldnames=list(out_rows[0].keys()))
    w.writeheader(); w.writerows(out_rows)
    print(len(out_rows), "candidate rows")
