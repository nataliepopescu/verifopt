#!/usr/bin/env python3
"""Vortex-style dispatch statistics (Dec 10): per-app and pooled tables from the pipeline's
outputs (build.sh / run_wl.sh under ~/hack/verifopt-builds/vortex/<app>/). Oracle and RTA are
reported separately (no per-site join).

Oracle (instrumented build + tldr workload): per site that ran, its dynamic hits (summed over
every process's recorder dump) and its observed target count = distinct target addresses (the
build has -Zmerge-functions=disabled, so an address is one compiled instance). Shares of the
dynamic calls at sites with 1 / 2 / 3-9 / 10+ observed targets, and at <= 4 (weighted by calls).

RTA (analysis build, VERIFOPT_RTA=1, static, per site, unweighted): every compiled dispatch site
of the `stats` file. RTA's count per site, two units:
  - instances (headline; the oracle's unit): the store's exact instance list (RTA-complete sites;
    VERIFOPT_EXACT_LIST_MAX makes every list exact); a stats site without a store entry is
    "not reached / incomplete" (RTA didn't reach it, or reached it without a complete list);
  - functions (per-site CSV): the stats FSA list (impl methods / closures, args not counted).
Store and stats are keyed differently (hashes vs names), so the instance counts are aggregates.

Writes results/vortex/oracle_sites_<app>.csv, rta_sites_<app>.csv, summary.csv, examples.csv.
Usage: analyze.py APP...  (apps without outputs are reported as missing)."""
import collections, csv, glob, json, os, re, sys

BR = os.path.expanduser("~/hack/verifopt-builds/vortex")
OUT = os.path.expanduser("~/hack/verifopt/benching_examples/results/vortex")
WL = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "workloads")
BUCKETS = ("1", "2", "3-9", "10+")


def bucket(n):
    return "1" if n == 1 else "2" if n == 2 else "3-9" if n < 10 else "10+"


def oracle(app):
    b = f"{BR}/{app}"
    dumps = glob.glob(f"{b}/dumps/*.json")
    if not dumps:
        return None
    sites = {}
    for p in glob.glob(f"{b}/instr/results/oracle_sites/*.tsv"):
        for line in open(p):
            f = line.rstrip("\n").split("\t")
            if len(f) >= 8:
                sites[int(f[0], 16)] = (f[5], f[6], f[2])
    hits, addrs = collections.Counter(), collections.defaultdict(set)
    overflow = 0
    for p in dumps:
        d = json.load(open(p))
        overflow += d.get("overflow", 0)
        for s, n, t in d["entries"]:
            hits[s] += n
            addrs[s].add(t - d["base"])
    rows = []
    for s in sorted(hits, key=lambda s: -hits[s]):
        caller, method, bb = sites.get(s, ("?", "?", "?"))
        rows.append((f"{s:08x}", caller, method, bb, hits[s], len(addrs[s])))
    with open(f"{OUT}/oracle_sites_{app}.csv", "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["site", "caller", "method", "bb", "hits", "observed_targets"])
        w.writerows(rows)
    tot = sum(r[4] for r in rows)
    by = collections.Counter()
    sites_by = collections.Counter()
    for r in rows:
        by[bucket(r[5])] += r[4]
        sites_by[bucket(r[5])] += 1
    le4 = sum(r[4] for r in rows if r[5] <= 4)
    unknown = sum(1 for r in rows if r[1] == "?")
    return dict(calls=tot, sites_ran=len(rows), dumps=len(dumps), overflow=overflow,
                share={k: by[k] / tot if tot else 0 for k in BUCKETS}, le4=le4 / tot if tot else 0,
                site_share={k: sites_by[k] / len(rows) if rows else 0 for k in BUCKETS},
                unknown_sites=unknown, compiled_sites=len(sites))


STATS_CALLER = re.compile(r'^Caller: DefId \{ id: \d+, name: "(.*)" \} \(bb (\d+)\)')
COUNT = re.compile(r"^(\w+) \(([^)]*?)\)")


def method_of(cha_line):
    m = re.search(r'name: "([^"]*)"', cha_line)
    if not m:
        return "?"
    n = m.group(1)
    a = re.match(r"^<.* as (.*)>::([^:]+)$", n)
    if a:
        return re.sub(r"<.*>$", "", a.group(1)) + "::" + a.group(2)
    a = re.match(r"^.*<impl (.*?) for .*>::([^:]+)$", n)
    if a:
        return re.sub(r"<.*>$", "", a.group(1)) + "::" + a.group(2)
    return n


def rta(app):
    b = f"{BR}/{app}/rta"
    st = f"{b}/results/stats"
    if not os.path.exists(st):
        return None
    rows, cur = [], None
    for line in open(st, errors="replace"):
        line = line.rstrip("\n")
        m = STATS_CALLER.match(line)
        if m:
            cur = dict(caller=m.group(1), bb=m.group(2), method="?", fsa="?", cha="?", vtmax="n/a", source="?")
            rows.append(cur)
            continue
        if cur is None:
            continue
        c = COUNT.match(line)
        if c and c.group(1) in ("CHA", "FSA", "VTmax", "CHAmax"):
            k = c.group(1).lower()
            v = c.group(2).split(",")[0]
            if k == "cha":
                cur["method"] = method_of(line)
            if k == "chamax" and not v.isdigit():
                cur["vtmax"] = v  # n/a (closure dispatch) or ?
            if k in ("cha", "fsa", "vtmax"):
                cur[k] = v
                if k == "vtmax" and "incomplete" in c.group(2):
                    cur[k] = v + " (incomplete)"
        elif line.startswith("Source: "):
            cur["source"] = "not reached" if "not reached" in line else "rta"
    for r in rows:
        r["rta"] = r["fsa"] if r["source"] == "rta" else "not reached / incomplete"
    with open(f"{OUT}/rta_sites_{app}.csv", "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["caller", "bb", "method", "rta_target_functions", "cha", "vtmax"])
        for r in rows:
            w.writerow([r["caller"], r["bb"], r["method"], r["rta"], r["cha"], r["vtmax"]])
    total = len(rows)
    # instance-level counts from the store
    inst = collections.Counter()
    stored = 0
    sp = f"{b}/results/verifopt_store.json"
    if os.path.exists(sp):
        s = json.load(open(sp))
        for key, targets in s.get("targets", []):
            stored += 1
            n = len(targets)
            inst["0" if n == 0 else bucket(n)] += 1
            if 1 <= n <= 4:
                inst["le4"] += 1
    fun = collections.Counter()
    for r in rows:
        if r["source"] == "rta" and r["fsa"].isdigit():
            n = int(r["fsa"])
            fun["0" if n == 0 else bucket(n)] += 1
            if 1 <= n <= 4:
                fun["le4"] += 1
    log = open(f"{b}/build.log", errors="replace").read() if os.path.exists(f"{b}/build.log") else ""
    m = re.search(r"baseline \(RTA / rupta\): (\d+) of (\d+) compiled dispatch sites get its targets; (\d+) reached without", log)
    unhashable = len(re.findall(r"\[verifopt\]\[store\] not rewriting", log))
    done = open(f"{b}/done").read().strip() if os.path.exists(f"{b}/done") else ""
    t = re.search(r"analysis phase ([\d.]+) s", log)
    return dict(sites=total, stored=stored, not_reached=total - stored, inst=inst, fun=fun,
                rta_sites=int(m.group(1)) if m else None, poisoned=int(m.group(3)) if m else None,
                unhashable=unhashable, done=done, analysis_s=float(t.group(1)) if t else None)


def examples(app):
    st = f"{BR}/{app}/oracle/status"
    if not os.path.exists(st):
        return []
    runsh = open(f"{WL}/{app}/run.sh").read()
    long_running = {int(m.group(1)) for m in re.finditer(r"SIG=INT[^\n]*?\bex (\d+)", runsh)}
    out = []
    for line in open(st):
        n, rc = map(int, line.split())
        ok = rc == 0 or (rc == 124 and n in long_running) or (rc == 1 and app in ("delta", "ruff"))
        out.append((n, rc, ok))
    return out


def fmt(x):
    return f"{100 * x:.1f}"


def main(apps):
    os.makedirs(OUT, exist_ok=True)
    summ, ex_rows = [], []
    for app in apps:
        o, r, ex = oracle(app), rta(app), examples(app)
        for n, rc, ok in ex:
            ex_rows.append((app, n, rc, "ok" if ok else "FAIL"))
        row = {"app": app}
        if o:
            row.update({"dyn_calls": o["calls"], "sites_ran": o["sites_ran"], "processes": o["dumps"],
                        **{f"obs_{k}": fmt(o["share"][k]) for k in BUCKETS}, "obs_le4": fmt(o["le4"]),
                        **{f"obs_sites_{k}": fmt(o["site_share"][k]) for k in BUCKETS},
                        "recorder_overflow": o["overflow"]})
        if r:
            t = r["sites"] or 1
            row.update({"rta_sites": r["sites"], "rta_not_reached_or_incomplete": fmt(r["not_reached"] / t),
                        **{f"rta_inst_{k}": fmt(r["inst"][k] / t) for k in ("0",) + BUCKETS},
                        "rta_inst_le4": fmt(r["inst"]["le4"] / t),
                        **{f"rta_fn_{k}": fmt(r["fun"][k] / t) for k in BUCKETS}, "rta_fn_le4": fmt(r["fun"]["le4"] / t),
                        "rta_poisoned": r["poisoned"], "rta_unhashable": r["unhashable"],
                        "rta_analysis_s": r["analysis_s"]})
        row["examples_run"] = len(ex)
        row["examples_failed"] = " ".join(f"{n}:{rc}" for n, rc, ok in ex if not ok)
        row["_o"], row["_r"] = o, r
        summ.append(row)
    # pooled: weighted (sum over apps) and unweighted mean of the per-app shares
    os_ = [s["_o"] for s in summ if s["_o"] and s["_o"]["calls"]]
    rs_ = [s["_r"] for s in summ if s["_r"] and s["_r"]["sites"]]
    pooled_w, pooled_m = {"app": "POOLED (weighted)"}, {"app": "POOLED (mean over apps)"}
    if os_:
        C = sum(o["calls"] for o in os_)
        for k in BUCKETS:
            pooled_w[f"obs_{k}"] = fmt(sum(o["share"][k] * o["calls"] for o in os_) / C)
            pooled_m[f"obs_{k}"] = fmt(sum(o["share"][k] for o in os_) / len(os_))
            pooled_w[f"obs_sites_{k}"] = fmt(sum(o["site_share"][k] * o["sites_ran"] for o in os_) / sum(o["sites_ran"] for o in os_))
            pooled_m[f"obs_sites_{k}"] = fmt(sum(o["site_share"][k] for o in os_) / len(os_))
        pooled_w["obs_le4"] = fmt(sum(o["le4"] * o["calls"] for o in os_) / C)
        pooled_m["obs_le4"] = fmt(sum(o["le4"] for o in os_) / len(os_))
        pooled_w["dyn_calls"] = C
        pooled_w["sites_ran"] = sum(o["sites_ran"] for o in os_)
    if rs_:
        S = sum(r["sites"] for r in rs_)
        pooled_w["rta_sites"] = S
        pooled_w["rta_not_reached_or_incomplete"] = fmt(sum(r["not_reached"] for r in rs_) / S)
        pooled_m["rta_not_reached_or_incomplete"] = fmt(sum(r["not_reached"] / r["sites"] for r in rs_) / len(rs_))
        for k in ("0",) + BUCKETS + ("le4",):
            pooled_w[f"rta_inst_{k}"] = fmt(sum(r["inst"][k] for r in rs_) / S)
            pooled_m[f"rta_inst_{k}"] = fmt(sum(r["inst"][k] / r["sites"] for r in rs_) / len(rs_))
        for k in BUCKETS + ("le4",):
            pooled_w[f"rta_fn_{k}"] = fmt(sum(r["fun"][k] for r in rs_) / S)
            pooled_m[f"rta_fn_{k}"] = fmt(sum(r["fun"][k] / r["sites"] for r in rs_) / len(rs_))
    cols = ["app", "dyn_calls", "sites_ran", "processes"] + [f"obs_{k}" for k in BUCKETS] + ["obs_le4"] + \
           [f"obs_sites_{k}" for k in BUCKETS] + ["recorder_overflow", "rta_sites", "rta_not_reached_or_incomplete"] + \
           [f"rta_inst_{k}" for k in ("0",) + BUCKETS] + ["rta_inst_le4"] + [f"rta_fn_{k}" for k in BUCKETS] + \
           ["rta_fn_le4", "rta_poisoned", "rta_unhashable", "rta_analysis_s", "examples_run", "examples_failed"]
    with open(f"{OUT}/summary.csv", "w", newline="") as fh:
        w = csv.DictWriter(fh, cols, extrasaction="ignore")
        w.writeheader()
        for s in summ + [pooled_w, pooled_m]:
            w.writerow(s)
    with open(f"{OUT}/examples.csv", "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["app", "example", "rc", "result"])
        w.writerows(ex_rows)
    # markdown tables for REPORT.md
    md = ["### Oracle: share of dynamic calls (%) by observed targets per site", "",
          "| app | dyn calls | sites ran | 1 | 2 | 3-9 | 10+ | <=4 |", "|---|---:|---:|---:|---:|---:|---:|---:|"]
    for s in summ + [pooled_w, pooled_m]:
        if "obs_1" in s:
            md.append(f"| {s['app']} | {s.get('dyn_calls', '')} | {s.get('sites_ran', '')} | " +
                      " | ".join(s[f"obs_{k}"] for k in BUCKETS) + f" | {s['obs_le4']} |")
    md += ["", "### RTA (static): share of compiled dispatch sites (%) by RTA's instance count", "",
           "| app | sites | not reached / incomplete | 0 | 1 | 2 | 3-9 | 10+ | 1..4 | 1..4 (functions) |",
           "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"]
    for s in summ + [pooled_w, pooled_m]:
        if "rta_inst_1" in s:
            md.append(f"| {s['app']} | {s.get('rta_sites', '')} | {s['rta_not_reached_or_incomplete']} | " +
                      " | ".join(s[f"rta_inst_{k}"] for k in ("0",) + BUCKETS) +
                      f" | {s['rta_inst_le4']} | {s['rta_fn_le4']} |")
    open(f"{OUT}/tables.md", "w").write("\n".join(md) + "\n")
    print(f"{len(os_)} apps with oracle data, {len(rs_)} with RTA stats -> {OUT}/summary.csv")


if __name__ == "__main__":
    main(sys.argv[1:])
