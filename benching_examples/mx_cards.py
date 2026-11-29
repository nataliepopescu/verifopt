# Data for the dashboard's Morphic cards, summed over the 15 ports:
#   mx_candidates.csv  target functions per dispatch site, per analysis and
#                      roots (rewrites_table.py's candidates format), from the
#                      attribution builds (at_default_<port>_<row>_target);
#   mx_rewrites.csv    rewrites at K=1 / K=4 (canonical) per analysis, own
#                      entry, from the rung builds (bm_<port>_<v><K>_target);
#   mx_extra.csv       verifopt's extra targets against rupta Andersen at the
#                      sites both reach (shared roots, K=1), per port
#                      (extra_targets.py), span prefixed with the port.
# Usage (from benching_examples/): mx_cards.py OUT_DIR
import collections, csv, os, re, subprocess, sys

out = sys.argv[1]
PORTS = "primes primes_iter primes_sieve quicksort parse_json calc unify words_trie text_stats lisp cfold deriv nqueens rbtree sudoku".split()
M = "morphic-ex"
# Attribution rows -> the labels the other tabs use (vocha is the analysis
# labelled "verifopt" before Nov 23; core-verifopt is the RTA fallback).
ROWS = [("vocha", "verifopt"), ("voco", "verifopt, compiled instances only"), ("verifopt", "verifopt, RTA fallback"),
        ("rta", "RTA as published"), ("rtax", "RTA, verifopt's additions"), ("ander", "rupta Andersen"),
        ("cs1", "rupta call-site sensitive, k=1")]
FIXED = {"rtax"}

def blocks(path):
    try:
        return open(path).read().split("\nCaller: ")[1:]
    except FileNotFoundError:
        return None

fns = lambda block, tag: set(re.findall(r"(?:\[|, )\(DefId \{ id: (\d+)", re.search(rf"^{tag} \(\d+\): (.*)$", block, re.M).group(1)))
buckets = ["0", "1", "2", "3", "4", "5-8", "9-16", "17+"]
bucket = lambda n: str(n) if n <= 4 else "5-8" if n <= 8 else "9-16" if n <= 16 else "17+"
cand_rows = []

def add(order, label, counts, roots, final, ports):
    def bucketed(c):
        o = collections.Counter()
        for k, v in c.items():
            o[bucket(k) if isinstance(k, int) else k] += v
        return o
    dist = lambda c: ";".join(f"{k}:{c[k]}" for k in sorted(k for k in c if isinstance(k, int)))
    bc, bf = bucketed(counts), bucketed(final)
    cand_rows.append(dict(order=order, analysis=label, roots=roots, ports=ports, sites=sum(counts.values()),
                          **{f"n_{b}": bc[b] for b in buckets + ["na", "unreached"]},
                          **{f"f_{b}": bf[b] for b in buckets + ["na", "dynamic"]},
                          n_dist=dist(counts), f_dist=dist(final)))

# Reference rows from rung 3's stats: CHA and CHAmax.
cha, chamax, n = collections.Counter(), collections.Counter(), 0
for p in PORTS:
    # CHA / CHAmax reference rows: the Nov 27 rung-3 rebuild (fixed CHA).
    bl = blocks(f"{M}/verifopt_results_mf_{p}_rung31_target/stats")
    if bl is None:
        continue
    n += 1
    for b in bl:
        m = re.search(r"^CHAmax \((n/a|\d+)[^)]*\): (.*)$", b, re.M)
        # n/a where CHAmax is (builtin impls / closure dispatch: CHA lists
        # only the explicit impls, not the closures).
        cha["na" if m.group(1) == "n/a" else len(fns(b, "CHA"))] += 1
        chamax["na" if m.group(1) == "n/a" else len(re.findall(r" x[1-9]\d*(?:,|\]|$)", m.group(2)))] += 1
add(0, "CHA (every impl)", cha, "both", cha, n)
add(1, "CHAmax (impls with a compiled instance)", chamax, "both", chamax, n)
for order, (row, label) in enumerate(ROWS):
    for shared in (False, True):
        if shared and row in FIXED:
            continue
        c, f, n = collections.Counter(), collections.Counter(), 0
        falls_back = row in ("verifopt", "vocha", "voco")
        for p in PORTS:
            # core-verifopt: the fat-LTO builds of Nov 24 (ml_*), others the
            # default-profile attribution builds
            r = f"{row}{'_roots' if shared else ''}"
            bl = blocks(f"{M}/verifopt_results_ml_{p}_{r}1_target/stats" if row == "verifopt" else f"{M}/verifopt_results_at_default_{p}_{r}_target/stats")
            if bl is None:
                continue
            n += 1
            for b in bl:
                own = fns(b, "FSA")
                unreached = bool(re.search(r"^Source: not reached", b, re.M))
                c["unreached" if unreached else len(own)] += 1
                if not falls_back:
                    f["dynamic" if unreached else len(own)] += 1
                    continue
                final = len(own)
                at_cha = own == fns(b, "CHA")
                m = re.search(r"^CHAmax \((n/a|\d+)([^)]*)\): (.*)$", b, re.M)
                if m and m.group(1) == "n/a" and (unreached or at_cha):
                    f["na"] += 1
                    continue
                if m and m.group(1) != "n/a" and "incomplete" not in m.group(2):
                    bound = len(re.findall(r" x[1-9]\d*(?:,|\]|$)", m.group(3)))
                    final = bound if (unreached or at_cha) else min(final, bound)
                f[final] += 1
        if n:
            add(order + 2, label, c, "both" if row in FIXED else "shared" if shared else "own", f, n)
w = csv.DictWriter(open(f"{out}/mx_candidates.csv", "w", newline=""), fieldnames=list(cand_rows[0].keys()))
w.writeheader(); w.writerows(cand_rows)
print(len(cand_rows), "candidate rows")

# Rewrites from the rung builds (own entry, --canonical), summed over ports.
# Rewrites per rung: core-verifopt from the Nov 24 fat-LTO builds (ml:),
# the other rungs from the Nov 24 default-profile builds (mf:, after the
# rule that baselines get no CHA fallback; the Nov 20 bm_ builds predate it).
RUNG_BUILDS = [("mf:rung3", "Rung 3 (CHAmax everywhere)"), ("mf:vocha", "verifopt"), ("ml:verifopt", "verifopt, RTA fallback"),
               ("mf:voco", "verifopt, compiled instances only"), ("mf:rta", "RTA as published"),
               ("mf:rtax", "RTA, verifopt's additions"), ("mf:ander", "rupta Andersen"),
               ("mf:cs1", "rupta call-site sensitive, k=1")]
rw_rows = []
for order, (v, label) in enumerate(RUNG_BUILDS):
    for k in ("1", "4"):
        kinds, n = collections.Counter(), 0
        for p in PORTS:
            # "<ml|mf>:<row>": Nov 24 builds, canonical at K=1 and 4
            d = f"{M}/verifopt_results_{v[:2]}_{p}_{v[3:]}{k}_target"
            if not os.path.exists(f"{d}/stats"):
                continue
            n += 1
            # (no edit-kind file: the build rewrote nothing)
            if os.path.exists(f"{d}/verifopt_edit_kind_stats.txt"):
                kinds.update(l.strip() for l in open(f"{d}/verifopt_edit_kind_stats.txt"))
        cnt = lambda pat: sum(x for kk, x in kinds.items() if re.fullmatch(pat, kk))
        rw_rows.append(dict(order=order, rung=label, k=k, canonical="yes", roots="own", ports=n,
                            rewrites=cnt(r"single exact|single|pointers n=\d+ exact|pointers n=\d+")))
w = csv.DictWriter(open(f"{out}/mx_rewrites.csv", "w", newline=""), fieldnames=list(rw_rows[0].keys()))
w.writeheader(); w.writerows(rw_rows)
print(len(rw_rows), "rewrite rows")

# verifopt (core) against rupta Andersen, shared roots, per port.
all_rows, fields = [], None
for p in PORTS:
    a = f"{M}/verifopt_results_ml_{p}_verifopt_roots1_target/stats"
    b = f"{M}/verifopt_results_at_default_{p}_ander_roots_target/stats"
    if not (os.path.exists(a) and os.path.exists(b)):
        continue
    tmp = f"{out}/.mx_extra_{p}.csv"
    rx = f"{M}/verifopt_results_at_default_{p}_rtax_target/stats"
    subprocess.run([sys.executable, "extra_targets.py", a, b, tmp] + ([rx] if os.path.exists(rx) else []), check=True, capture_output=True)
    for r in csv.DictReader(open(tmp)):
        r["span"] = f"{p}: {r['span']}"
        fields = fields or list(r.keys())
        all_rows.append(r)
    os.remove(tmp)
if fields:
    w = csv.DictWriter(open(f"{out}/mx_extra.csv", "w", newline=""), fieldnames=fields)
    w.writeheader(); w.writerows(all_rows)
print(len(all_rows), "extra-target rows")
