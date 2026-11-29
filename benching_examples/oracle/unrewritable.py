#!/usr/bin/env python3
"""Why the performance oracle leaves sites dynamic, per store site.

Usage: unrewritable.py ORACLE_RESULTS_DIR OUT.csv

Counts per store site (a dispatch site with its caller's generic args - the
unit of the candidates card), for each program and K: the program's compiled
sites (from the site tables of the instrumented build), those no workload ran,
those resolve.py left out of the store (a target that isn't a nameable
instance; ripgrep's excluded error-path sites), and for stored sites what the
rewrite did with their compiled copies, from the oracle builds' `[verifopt
skip]` lines (oracle_skips.sh: RUSTC_LOG=...verifopt_rewrite=debug):
rewritten in every copy, in some copies only, or in none - then by the skip
reason (too many targets for K; incomplete candidate list; target
unresolvable; target unlinkable from that codegen unit). A skip line names
the site by caller path and bb, without generic args: store sites sharing
both in one crate share its skips. Morphic: summed over the 15 ports (each
port's own bin crate plus the library crates).
"""
import collections
import csv
import glob
import os
import re
import sys

res, out = sys.argv[1:3]
# BUILD_ROOT + CONFIG (bench_matrix.sh's layout) for twovariant / visitor /
# ripgrep: store BUILD_ROOT/<app>/<CONFIG>/oracle/store, site tables in
# .../oracle/instr/results, skip lines in results/<app>/build_<CONFIG>_oracle_k<K>_canon.log.
build_root, config = os.environ.get("BUILD_ROOT"), os.environ.get("CONFIG", "default")
APPS = {"twovariant": "twovariant-ex", "visitor": "visitor-use", "ripgrep": "ripgrep"}
BENCH = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HOME = os.path.expanduser("~")
PROGRAMS = [
    ("twovariant", f"{HOME}/hack/verifopt/benching_examples/twovariant-ex", "twovariant", None),
    ("visitor", f"{HOME}/hack/verifopt/benching_examples/visitor-ex/visitor-use", "visitor", None),
    ("ripgrep", f"{HOME}/hack/verifopt-examples/ripgrep", "ripgrep", None),
]
PORTS = "primes primes_iter primes_sieve quicksort parse_json calc unify words_trie text_stats lisp cfold deriv nqueens rbtree sudoku".split()
MX = f"{HOME}/hack/verifopt/benching_examples/morphic-ex"
SKIP = re.compile(r"\[verifopt skip\] crate=(\S+) reason=(\S+) site=(.*?) bb(\d+):")
REASONS = ["too_many_targets", "incomplete", "unresolved", "unlinkable"]


def site_tables(instr_dir, bin_crate):
    """id -> (caller text, bb); (id, crate) -> compiled copies."""
    info, copies = {}, collections.Counter()
    for path in glob.glob(f"{instr_dir}/oracle_sites/*.tsv"):
        crate = os.path.basename(path).rsplit("-", 1)[0]
        if bin_crate and crate.startswith("bench_") and crate != bin_crate:
            continue
        for line in open(path):
            f = line.rstrip("\n").split("\t")
            if len(f) < 8:
                continue
            sid = int(f[0], 16)
            info[sid] = (f[5], f[2])
            copies[(sid, crate)] += 1
    return info, copies


def count(store_dir, info, copies, log_of=None):
    ran = {}
    for line in open(f"{store_dir}/oracle_sites.tsv").read().splitlines()[1:]:
        f = line.split("\t")
        ran[int(f[0], 16)] = f[4]
    rows = []
    for k in (1, 4):
        skips = collections.defaultdict(collections.Counter)  # (crate, caller, bb) -> reasons
        log = log_of(k) if log_of else f"{store_dir}.k{k}/build.log"
        for line in open(log, errors="replace") if os.path.exists(log) else []:
            m = SKIP.search(line)
            if m:
                skips[(m[1], m[3], m[4])][m[2]] += 1
        # copies per (crate, caller, bb) over the stored sites sharing it
        stored = [s for s, r in ran.items() if r == "stored" and s in info]
        group = collections.Counter()
        for (sid, crate), n in copies.items():
            if sid in stored:
                group[(crate, *info[sid])] += n
        c = collections.Counter(sites=len(info), didnt_run=len([s for s in info if s not in ran]))
        for s, r in ran.items():
            if r == "unresolved target":
                c["unnameable"] += 1
            elif r == "excluded":
                c["excluded"] += 1
        for sid in stored:
            done = skipped = 0
            why = collections.Counter()
            for (s, crate), n in copies.items():
                if s != sid:
                    continue
                g = (crate, *info[sid])
                sk = skips.get(g, collections.Counter())
                share = min(sum(sk.values()), group[g]) * n / group[g]
                skipped += share
                done += n - share
                why.update(sk)
            if skipped == 0:
                c["rewritten"] += 1
            elif done > 0.5:
                c["partly"] += 1
            else:
                r = max(REASONS, key=lambda x: why[x])
                c[r] += 1
        rows.append((k, c))
    return rows


FIELDS = ["program", "k", "sites", "didnt_run", "unnameable", "excluded", "rewritten", "partly"] + REASONS
table = []
for name, d, sub, _ in PROGRAMS:
    if build_root:
        o = f"{build_root}/{APPS[name]}/{config}/oracle"
        store, instr = f"{o}/store", f"{o}/instr/results"
        log_of = lambda k, a=APPS[name]: f"{BENCH}/results/{a}/build_{config}_oracle_k{k}_canon.log"
    else:
        store, instr, log_of = f"{res}/{sub}/store", f"{d}/verifopt_results_or_instr_target", None
    if not os.path.exists(f"{store}/oracle_sites.tsv"):
        continue
    info, copies = site_tables(instr, None)
    for k, c in count(store, info, copies, log_of):
        table.append(dict(program=name, k=k, **{f: c[f] for f in FIELDS[2:]}))
tot = {1: collections.Counter(), 4: collections.Counter()}
for p in PORTS:
    store = f"{res}/morphic/{p}/store"
    if not os.path.exists(f"{store}/oracle_sites.tsv"):
        continue
    info, copies = site_tables(f"{MX}/verifopt_results_or_instr_target", f"bench_{p}")
    for k, c in count(store, info, copies):
        tot[k].update(c)
for k in (1, 4):
    if tot[k]:
        table.append(dict(program="Morphic (15 ports)", k=k, **{f: tot[k][f] for f in FIELDS[2:]}))
with open(out, "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=FIELDS)
    w.writeheader()
    w.writerows(table)
for r in table:
    print(r)
