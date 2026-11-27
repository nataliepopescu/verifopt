#!/usr/bin/env python3
"""CHA audit: per site, CHA and CHAmax before / after the fix that lists impls
whose Self type isn't an ADT (Nov 27).

Usage: cha_audit.py NAME BEFORE_STATS AFTER_STATS [NAME BEFORE AFTER ...]
Sites are matched by their "Caller: ..." line. Per program: sites whose CHA
or CHAmax grew, and the ones that matter for the binaries - CHAmax exactly 1
before (a `single exact` rewrite at K=1) but more after, or 2..4 before (a
K=4 `pointers exact` candidate list) and grown: those rewrites called a
wrong function if an added instance's vtable reached the site.
"""
import re, sys


def sites(path):
    out = {}
    for b in open(path).read().split("\nCaller: ")[1:]:
        key = b.split("\n")[0]
        cha = re.search(r"^CHA \((\d+)\): (.*)$", b, re.M)
        cm = re.search(r"^CHAmax \((n/a|\d+)([^)]*)\): (.*)$", b, re.M)
        if not cha:
            continue
        if cm and cm.group(1) != "n/a":
            parts = re.split(r" x(\d+)(?:, |\]$)", cm.group(3).lstrip("["))
            fns = [(parts[j], parts[j + 1]) for j in range(0, len(parts) - 1, 2) if parts[j + 1] != "0"]
            n = sum(int(x) for _, x in fns)
            inc = "incomplete" in cm.group(2)
        else:
            fns, n, inc = [], None, False
        names = set(re.findall(r"name: \"([^\"]+)\"", cha.group(2)))
        out[key] = dict(cha=int(cha.group(1)), cha_names=names, cm=n, cm_fns=dict(fns), inc=inc)
    return out


args = sys.argv[1:]
for i in range(0, len(args), 3):
    name, before, after = args[i:i + 3]
    a, b = sites(before), sites(after)
    common = a.keys() & b.keys()
    grew_cha = [k for k in common if b[k]["cha"] > a[k]["cha"]]
    grew_cm = [k for k in common if a[k]["cm"] is not None and b[k]["cm"] is not None and b[k]["cm"] > a[k]["cm"]]
    single = [k for k in grew_cm if a[k]["cm"] == 1 and not a[k]["inc"]]
    multi = [k for k in grew_cm if 2 <= a[k]["cm"] <= 4 and not a[k]["inc"]]
    zero = [k for k in grew_cm if a[k]["cm"] == 0]
    print(f"== {name}: {len(common)} sites in both ({len(a)} before, {len(b)} after); "
          f"CHA grew at {len(grew_cha)}, CHAmax grew at {len(grew_cm)} "
          f"(was 0: {len(zero)}, was 1 - single exact: {len(single)}, was 2-4 - K=4 list: {len(multi)})")
    added = {}
    for k in grew_cha:
        for n in b[k]["cha_names"] - a[k]["cha_names"]:
            added[n] = added.get(n, 0) + 1
    for n, c in sorted(added.items(), key=lambda x: -x[1])[:12]:
        print(f"   added to CHA at {c} sites: {n}")
    for tag, ks in (("single exact before", single), ("K=4 list before", multi), ("was 0", zero)):
        for k in ks[:20]:
            new = {f: x for f, x in b[k]["cm_fns"].items() if a[k]["cm_fns"].get(f) != x}
            print(f"   [{tag}] CHAmax {a[k]['cm']} -> {b[k]['cm']}: {k[:110]}")
            print(f"       new instances: {', '.join(f'{f} x{x}' for f, x in new.items())[:300]}")
