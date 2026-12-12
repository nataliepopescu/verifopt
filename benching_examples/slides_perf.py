"""Run-time data for the FPO deck's performance slides (thesis_stuff/fpo-pres/perf_data.typ), from
perf_summary.py's summary.csv (results/perf_dec6) and the raw runs beside it (micro_*.csv,
rg/hf_*.json).

The slides reuse the code-size chart (imix-chart): a "size" is a run time, as a ratio to the
chart's baseline times 1000 (so the chart's "saved" is time saved; a slower build grows).
- summary: per program and K setting (k1: K = 1, baseline plain fat LTO; c2 / c3 / c4: canonical
  K = 2..4, baseline canonical plain fat LTO), rows per rung (plain, CI, RTA, rupta Andersen,
  rupta call-site, FSA) with one value per profile (fat LTO, + elim, + VFE patched + elim): the
  geometric mean over the program's workloads of (row median / baseline median).
- detail: per program and K setting, rows per workload with one value per analysis (CI, RTA,
  rupta Andersen, rupta call-site, FSA), fat LTO profile: row median / baseline median.
- <key>-ci / <key>-detail-ci: the same shape, each value's 95% confidence interval (lo, hi), same
  units: percentile bootstrap (B resamples) of the value, resampling the row's and the baseline's
  runs independently per workload (jointly when they are the same binary, i.e. the same rep, so a
  deduplicated build's ratio stays exactly 1). none for the baseline itself. A saving is
  significant (95%) when hi < 1000. Each binary's runs are resampled once (B medians per binary and
  workload) and those draws are shared by every value that uses the binary, so values that share a
  baseline (or a binary) are resampled together.
- <key>-vs-<earlier key>-sig (summaries, for each earlier K setting): the same shape, whether the
  value differs significantly (95%) from that K's (the chart's mark for it): the bootstrap CI of
  their difference excludes 0.
Dec 8: several results dirs (each program's data from the last dir that has it: ripgrep perf_dec6,
twovariant / visitor perf_dec7_tv, sqlparser / lsmtree perf_dec7); a 4th profile (+ VFE patched,
lto_vfe; ripgrep's none: not timed); an oracle rung; the rewrite-back cases sqlparser / lsmtree,
whose baseline is the hand-written version (generic / enum, row "baseline", fat LTO) at every K.
Dec 9: ripgrep from perf_dec8_rg (4 profiles, oracle, 19 workloads incl. Linux 6.6, K = 11 rows ->
c11 keys, ripgrep only).
Usage: python3 slides_perf.py OUT.typ RESULTS_DIR..."""
import csv, glob, json, math, os, sys, zlib
import numpy as np
out, dirs = sys.argv[1], sys.argv[2:]
B = 4000
by_prog = {}   # program -> (results dir, its summary rows): the last dir with the program wins
for d in dirs:
    rs = list(csv.DictReader(open(f"{d}/summary.csv")))
    for prog in {r["program"] for r in rs}:
        by_prog[prog] = (d, [r for r in rs if r["program"] == prog])
rows = [r for _, rs in by_prog.values() for r in rs]
med = {(r["program"], r["config"], r["row"], r["workload"]): float(r["median"]) for r in rows}
rep = {(r["program"], r["config"], r["row"], r["workload"]): r["rep"] for r in rows}
# The raw runs, as perf_summary.py reads them: (program, rep, workload) -> runs.
times = {}
for prog, (d, _) in by_prog.items():
    if os.path.exists(f"{d}/micro_{prog}.csv"):
        for r in csv.DictReader(open(f"{d}/micro_{prog}.csv")):
            times.setdefault((prog, r["rep"], r["workload"]), []).append(float(r["ns_per_dispatch"]))
    if prog == "ripgrep" and os.path.exists(f"{d}/rg_times.csv"):
        for r in csv.DictReader(open(f"{d}/rg_times.csv")):
            times.setdefault(("ripgrep", r["rep"], r["workload"]), []).append(float(r["seconds"]))
    elif prog == "ripgrep":
        for p in sorted(glob.glob(f"{d}/rg/hf_*.json")):
            wl = os.path.basename(p)[3:-5]
            for r in json.load(open(p))["results"]:
                times[("ripgrep", r["command"], wl)] = r["times"]
times = {k: np.array(v) for k, v in times.items()}
PROGS = [
    # The direct workloads, then the wrapped ones in the same order (the slides' left / right halves).
    ("twovariant", ["mono_direct", "alt_direct", "rand_direct", "mono_wrap", "alt_wrap", "rand_wrap"]),
    ("visitor", ["mono_direct", "dynanimal_direct", "dynvisitor_direct", "both_alt_direct", "both_rand_direct",
                 "mono_wrap", "dynanimal_wrap", "dynvisitor_wrap", "both_alt_wrap", "both_rand_wrap"]),
    # the Rust tree's 12 searches, then Linux 6.6's 7 (Dec 8: all -j1, pinned)
    ("ripgrep", ["ident", "camel", "alt_ci", "words", "context", "replace", "json1", "invert", "unicode",
                 "regex", "icount", "files",
                 "lx_ident", "lx_struct", "lx_alt_ci", "lx_words", "lx_regex", "lx_icount", "lx_files"]),
    # the rewrite-back cases (baseline: the hand-written version, REWRITE_BACK)
    ("sqlparser", ["count_idents", "relations", "rewrite", "mixed", "parse_visit"]),
    ("lsmtree", ["get_hit", "get_miss"]),
]
REWRITE_BACK = {"sqlparser", "lsmtree"}
# the slides' profile order (perf-profiles): fat LTO, + elim, + VFE (patched), + VFE (patched) + elim
CFGS = ["lto", "lto_elim", "lto_vfe", "lto_vfe_elim"]
RUNGS = [("rung3", "[*CI*]"), ("rta", "[RTA]"), ("ander", "[rupta\\ Andersen]"), ("cs1", "[rupta call-\\ site, k=1]"), ("verifopt", "[FSA]"),
         ("oracle", "[oracle]")]
KS = [("k1", None), ("c2", 2), ("c3", 3), ("c4", 4), ("c11", 11)]
# K = 11: ripgrep only (its regex strategy sites: 11 compiled instances)
K_PROGS = {"c11": {"ripgrep"}}
def rowname(rung, k):
    if rung == "plain": return "plain" if k is None else "plain_canon"
    return f"{rung}_k1" if k is None else f"{rung}_k{k}_canon"
def basekey(prog, wl, k):
    if prog in REWRITE_BACK: return (prog, "lto", "baseline", wl)
    return (prog, "lto", "plain" if k is None else "plain_canon", wl)
def ratio(prog, cfg, row, wl, k):
    base = med.get(basekey(prog, wl, k))
    v = med.get((prog, cfg, row, wl))
    return None if base is None or v is None else v / base
def geo(xs):
    xs = [x for x in xs if x is not None]
    return math.exp(sum(math.log(x) for x in xs) / len(xs)) if xs else None
draws = {}  # (program, rep, workload) -> B bootstrap medians of that binary's runs
def boot_median(prog, r, wl):
    if (prog, r, wl) not in draws:
        xs = times[(prog, r, wl)]
        # Seeded per binary and workload, so the draws don't depend on the order of the values.
        rng = np.random.default_rng([20261207, zlib.crc32(f"{prog}/{r}/{wl}".encode())])
        draws[(prog, r, wl)] = np.median(xs[rng.integers(0, len(xs), (B, len(xs)))], axis=1)
    return draws[(prog, r, wl)]
def boot_log_ratio(prog, cfg, row, wl, k):
    """B bootstrap samples of log(row median / baseline median) for one workload (None if missing)."""
    bk, rk = basekey(prog, wl, k), (prog, cfg, row, wl)
    if bk not in rep or rk not in rep: return None
    return np.log(boot_median(prog, rep[rk], wl) / boot_median(prog, rep[bk], wl))
def boot_geo(prog, cfg, row, wls, k):
    """B bootstrap samples of the geometric mean over `wls` of row / baseline (None if missing)."""
    ls = [s for s in (boot_log_ratio(prog, cfg, row, w, k) for w in wls) if s is not None]
    return np.exp(np.mean(ls, axis=0)) if ls else None
def ci(prog, cfg, row, wls, k):
    """95% CI of the geometric mean over `wls` of row / baseline; None for the baseline itself."""
    if (prog, cfg, row) == basekey(prog, wls[0], k)[:3]: return None
    g = boot_geo(prog, cfg, row, wls, k)
    return None if g is None else (np.percentile(g, 2.5), np.percentile(g, 97.5))
def diff_sig(prog, cfg, rung, wls, k, kp):
    """Whether the value at K setting k differs significantly from the one at kp (95% CI of the
    difference excludes 0)."""
    a, b = boot_geo(prog, cfg, rowname(rung, k), wls, k), boot_geo(prog, cfg, rowname(rung, kp), wls, kp)
    if a is None or b is None: return False
    lo, hi = np.percentile(a - b, [2.5, 97.5])
    return bool(lo > 0 or hi < 0)
fmt = lambda v: "none" if v is None else f"{v * 1000:.2f}"
fmt_ci = lambda c: "none" if c is None else f"({c[0] * 1000:.2f}, {c[1] * 1000:.2f})"
# The workload names without their _direct / _wrap suffix (the slides bracket the two halves).
label = lambda w: "[" + w.removesuffix("_direct").removesuffix("_wrap").replace("_", "\\_") + "]"
L = [f"// Generated by verifopt benching_examples/slides_perf.py from {', '.join(os.path.relpath(d, os.path.dirname(os.path.abspath(__file__))) for d in dirs)} (summary.csv and the raw",
     "// runs) - don't edit; rerun it. Values: run time as a ratio to the chart's baseline x 1000; *-ci: each",
     "// value's 95% bootstrap confidence interval (lo, hi), same units (see the script).",
     "#let perf-data = ("]
for prog, wls in PROGS:
    L.append(f"  {prog}: (")
    L.append(f"    workloads: {len(wls)},")
    for key, k in KS:
        if key in K_PROGS and prog not in K_PROGS[key]:
            continue
        summ = [("plain", "[plain]")] + RUNGS
        L.append(f"    {key}: (")
        for rung, lab in summ:
            vals = [geo([ratio(prog, c, rowname(rung, k), w, k) for w in wls]) for c in CFGS]
            L.append(f"      ({lab}, ({', '.join(fmt(v) for v in vals)}), {'true' if rung == 'verifopt' else 'false'}),")
        L.append("    ),")
        L.append(f"    {key}-ci: (")
        for rung, lab in summ:
            L.append(f"      ({', '.join(fmt_ci(ci(prog, c, rowname(rung, k), wls, k)) for c in CFGS)}),")
        L.append("    ),")
        for pkey, pk in [(kk, kv) for kk, kv in KS[:[kk for kk, _ in KS].index(key)] if kk not in K_PROGS or prog in K_PROGS[kk]]:
            L.append(f"    {key}-vs-{pkey}-sig: (")
            for rung, lab in summ:
                sig = [diff_sig(prog, c, rung, wls, k, pk) for c in CFGS]
                L.append(f"      ({', '.join('true' if x else 'false' for x in sig)}),")
            L.append("    ),")
        L.append(f"    {key}-detail: (")
        for w in wls:
            vals = [ratio(prog, "lto", rowname(r, k), w, k) for r, _ in RUNGS]
            L.append(f"      ({label(w)}, ({', '.join(fmt(v) for v in vals)}), false),")
        L.append("    ),")
        L.append(f"    {key}-detail-ci: (")
        for w in wls:
            L.append(f"      ({', '.join(fmt_ci(ci(prog, 'lto', rowname(r, k), [w], k)) for r, _ in RUNGS)}),")
        L.append("    ),")
    L.append("  ),")
L.append(")")
open(out, "w").write("\n".join(L) + "\n")
print("wrote", out)
