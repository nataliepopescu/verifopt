#!/usr/bin/env python3
"""Oracle store from recorder dumps (the performance oracle, rung 6p).

Usage: resolve.py RESULTS_DIR BINARY OUT_DIR DUMP.json...

RESULTS_DIR: the instrumented build's results dir (oracle_sites/*.tsv - the
dispatch sites, oracle_symbols/*.tsv - every compiled instance by symbol,
instance_manifests/*.json - argument shapes). BINARY: the instrumented
binary the dumps came from (its symbol table maps addresses to symbols).
DUMPs: oracle_run.sh's tables, one per workload run.

Writes OUT_DIR/verifopt_store.json: per site that ran, the instances it
called, most frequent first, all exact (the rewrite applies a list of up to
K of them: one -> `single exact`, 2..=K -> `pointers exact`, no fallback); a
site with a target that can't be named as an instance (a shim, unhashable
args) is left out (stays the dyn call). And OUT_DIR/oracle_sites.tsv: per
site its key, method, hits, targets with counts, and whether it was stored.
"""
import collections
import glob
import json
import os
import re
import subprocess
import sys

results, binary, out_dir = sys.argv[1:4]
dumps = sys.argv[4:]
# ORACLE_EXCLUDE: site ids (hex, comma-separated) left out of the store (stay
# the dyn call) - for sites a build can't take (ripgrep's error-path sites:
# --canonical then leaves `std::error::Error` default methods unemitted).
exclude = {int(x, 16) for x in os.environ.get("ORACLE_EXCLUDE", "").split(",") if x}
# ORACLE_EXCLUDE_FILE: the same by caller and method ("<caller>\t<method>" per
# line, as oracle_sites.tsv prints them) - stable across build configs, whose
# crate ids (and so site ids) may differ.
exclude_by_name = set()
if os.environ.get("ORACLE_EXCLUDE_FILE"):
    for line in open(os.environ["ORACLE_EXCLUDE_FILE"]):
        if line.strip():
            exclude_by_name.add(tuple(line.rstrip("\n").split("\t")[:2]))


def fp_bytes(a, b):
    """A DefPathHash (Fingerprint(a, b)) as the store's 16 bytes."""
    return list(int(a).to_bytes(8, "little") + int(b).to_bytes(8, "little"))


def hex_bytes(h):
    return list(bytes.fromhex(h))


FP = re.compile(r"Fingerprint\((\d+), (\d+)\)")

# Sites: id -> (key, method, span).
sites = {}
for path in glob.glob(f"{results}/oracle_sites/*.tsv"):
    for line in open(path):
        f = line.rstrip("\n").split("\t")
        if len(f) < 8:
            continue
        sid = int(f[0], 16)
        caller = fp_bytes(*FP.search(f[1]).groups())
        args = [fp_bytes(a, b) for a, b in FP.findall(f[3])] if f[3] != "-" else []
        sites[sid] = ([caller, int(f[2]), args], f[6], f[7], f[5])

# Instances by symbol: symbol -> (def hash bytes, args bytes list) or None.
symbols = {}
for path in glob.glob(f"{results}/oracle_symbols/*.tsv"):
    for line in open(path):
        f = line.rstrip("\n").split("\t")
        if len(f) < 4:
            continue
        sym, dh, args, text = f[0], f[1], f[2], f[3]
        if dh == "-":
            symbols.setdefault(sym, None)
            continue
        symbols[sym] = (hex_bytes(dh), [] if args == "-" else [hex_bytes(a) for a in args.split(",")], text)

# Shapes of every argument hash the manifests know (the store needs those of
# the hashes it names).
shapes = {}
for path in glob.glob(f"{results}/instance_manifests/*.json"):
    m = json.load(open(path))
    for h, s in m.get("shapes", []):
        shapes[tuple(h)] = s

# The binary's symbols by static address.
by_addr = collections.defaultdict(list)
NM = os.environ.get("NM", os.path.expanduser("~/.rustup/toolchains/rust-mono-rewrite/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-nm"))
nm = subprocess.run([NM, "--defined-only", binary], capture_output=True, text=True).stdout
for line in nm.splitlines():
    parts = line.split(maxsplit=2)
    if len(parts) == 3 and parts[1] in "tTwW":
        # LLVM renames a local function it promotes across codegen units
        # (`<symbol>.llvm.<number>`); the compiler's symbol is the part before.
        by_addr[int(parts[0], 16)].append(re.sub(r"\.llvm\.\d+$", "", parts[2]))

# Observed (site, address) counts, summed over the dumps.
hits = collections.Counter()
overflow = 0
for path in dumps:
    d = json.load(open(path))
    overflow += d.get("overflow", 0)
    for site, count, target in d["entries"]:
        hits[(site, target - d["base"])] += count
if overflow:
    print(f"WARNING: {overflow} records dropped (recorder table full)", file=sys.stderr)

per_site = collections.defaultdict(list)
for (site, addr), n in hits.items():
    per_site[site].append((n, addr))

targets_out, exact_out, used_shapes = [], [], set()
report = []
stats = collections.Counter()
for site, obs in sorted(per_site.items()):
    obs.sort(reverse=True)
    info = sites.get(site)
    # LLVM merges functions with identical code (MergeFunctions: aliases), so
    # one address can stand for several instances - and which ones it merges
    # depends on the codegen unit, so another build may not merge them the
    # same way. An observed address stands for every instance there that
    # implements the dispatched method (closures for Fn* calls); the oracle's
    # candidates are all of them, in the address's frequency order.
    method = info[2].split("::")[-1] if info else ""
    fn_call = method in ("call", "call_mut", "call_once")
    def implements(i):
        last = i[2].split("::")[-1]
        return last.startswith(method) or (fn_call and "closure" in i[2])
    names, inst, unresolved = [], [], False
    for n, addr in obs:
        syms = by_addr.get(addr, [])
        found = [symbols[s] for s in syms if symbols.get(s)]
        matching = [i for i in found if implements(i)] or found
        if not matching:
            unresolved = True
            names.append(f"{syms[0] if syms else hex(addr)} x{n}")
            continue
        names.append(f"{matching[0][2]}{f' (+{len(matching) - 1} merged)' if len(matching) > 1 else ''} x{n}")
        for i in matching:
            if all(i[:2] != j[:2] for j in inst):
                inst.append(i)
    if info is None:
        stats["site not in the site tables"] += 1
        why = "unknown site"
    elif site in exclude or (info[3], info[1]) in exclude_by_name:
        stats["excluded (ORACLE_EXCLUDE)"] += 1
        why = "excluded"
    elif unresolved:
        stats["a target isn't a nameable instance"] += 1
        why = "unresolved target"
    else:
        key = info[0]
        targets_out.append([key, [[i[0], i[1]] for i in inst]])
        exact_out.append(key)
        for i in inst:
            for a in i[1]:
                used_shapes.add(tuple(a))
        stats[f"stored, {min(len(inst), 5) if len(inst) < 5 else '5+'} target(s)"] += 1
        why = "stored"
    report.append("\t".join([f"{site:08x}", info[3] if info else "-", info[1] if info else "-",
                             str(sum(n for n, _ in obs)), why, "; ".join(names)]))

store = {"targets": targets_out, "tags": [], "exact": exact_out, "crates": [],
         "shapes": [[list(h), s] for h, s in shapes.items() if h in used_shapes]}
os.makedirs(out_dir, exist_ok=True)
json.dump(store, open(f"{out_dir}/verifopt_store.json", "w"))
open(f"{out_dir}/oracle_sites.tsv", "w").write(
    "site\tcaller\tmethod\thits\tresult\ttargets\n" + "\n".join(report) + "\n")
print(f"{len(per_site)} sites ran ({sum(hits.values())} dispatches); " +
      ", ".join(f"{k}: {v}" for k, v in sorted(stats.items())))
