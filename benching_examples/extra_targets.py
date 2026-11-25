# Where verifopt's extra targets come from, against another analysis (rupta):
# at every site both reached, each of verifopt's targets the other analysis
# doesn't have, classified by the stats' `Provenance:` line (needs a plugin
# with it, Nov 22):
#   escaped           added after the analysis by the escape rule
#   unknown receiver  an unknown receiver (any value of `dyn T`) gave CHA's impls
#   CHA fallback      the site's set was empty at some visit: CHA's impls
#   from values       from concrete values the analysis tracked (merged contexts,
#                     flow-insensitive joins)
# Sites are matched by caller, basic block and generic args, targets by
# function name (DefIds differ between runs).
#   RTA fallback      an unknown / empty receiver part got extended RTA's set
#                     (core-verifopt, Nov 24: #55 and the empty-set fallback);
#                     needs RTA_STATS (extended RTA's stats for the same build
#                     config): the target is in RTA's set at that site
# Usage: extra_targets.py VERIFOPT_STATS OTHER_STATS OUT_CSV [RTA_STATS]
import csv, re, sys, collections

NAME = r'(?:\[|, )\(DefId \{ id: \d+, name: "([^"]*)"'


def sites(path):
    out = {}
    for b in open(path).read().split("\nCaller: ")[1:]:
        head = b.split("\n")[0]
        key = re.sub(r"(DefId|Ty) \{ id: \d+, ", r"\1{", head)
        if re.search(r"^Source: not reached", b, re.M):
            continue
        fsa = set(re.findall(NAME, re.search(r"^FSA \(\d+\): (.*)$", b, re.M).group(1)))
        cha = set(re.findall(NAME, re.search(r"^CHA \(\d+\): (.*)$", b, re.M).group(1)))
        prov = re.search(r"^Provenance: unknown receiver \[(.*)\]; empty fallback (\w+); escaped \[(.*)\]$", b, re.M)
        names = lambda s: set(re.findall(r'name: "([^"]*)"', s))
        unknown, empty, escaped = (names(prov.group(1)), prov.group(2) == "true", names(prov.group(3))) if prov else (set(), False, set())
        span = re.search(r'repr: "([^"]*)"', b).group(1).split("/library/")[-1].split("/src/")[-1]
        caller = re.search(r'name: "([^"]*)"', head).group(1)
        out[key] = dict(fsa=fsa, cha=cha, unknown=unknown, empty=empty, escaped=escaped, span=span, caller=caller)
    return out


vo, other, out = sys.argv[1:4]
V, O = sites(vo), sites(other)
RX = sites(sys.argv[4]) if len(sys.argv) > 4 else {}
rows = []
totals = collections.Counter()
for k in sorted(set(V) & set(O), key=lambda k: V[k]["span"]):
    v, o = V[k], O[k]
    extra = v["fsa"] - o["fsa"]
    cat = collections.Counter()
    for t in extra:
        rta = RX.get(k, {}).get("fsa", set())
        c = ("escaped" if t in v["escaped"] else "unknown receiver" if t in v["unknown"]
             else "RTA fallback" if (v["unknown"] or v["empty"]) and t in rta
             else "CHA fallback" if v["empty"] and t in v["cha"] else "from values")
        cat[c] += 1
    totals["sites"] += 1
    totals["sites with extras"] += bool(extra)
    totals.update({f"targets {c}": n for c, n in cat.items()})
    if not extra and not (o["fsa"] - v["fsa"]):
        continue
    rows.append(dict(span=v["span"], caller=v["caller"], verifopt=len(v["fsa"]), other=len(o["fsa"]),
                     cha=len(v["cha"]), extra=len(extra), missing=len(o["fsa"] - v["fsa"]),
                     escaped=cat["escaped"], unknown_receiver=cat["unknown receiver"],
                     cha_fallback=cat["CHA fallback"], rta_fallback=cat["RTA fallback"], from_values=cat["from values"],
                     extra_targets="; ".join(sorted(extra)), missing_targets="; ".join(sorted(o["fsa"] - v["fsa"]))))
w = csv.DictWriter(open(out, "w", newline=""), fieldnames=list(rows[0].keys()) if rows else ["span"])
w.writeheader(); w.writerows(rows)
print(f"{totals['sites']} sites reached by both, {totals['sites with extras']} where verifopt has extra targets;",
      ", ".join(f"{k[8:]} {v}" for k, v in totals.items() if k.startswith("targets")))
