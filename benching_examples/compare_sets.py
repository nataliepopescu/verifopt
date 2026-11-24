# Precision check: per dispatch site, compare two analyses' target sets
# (stats files). Sites are matched by caller, basic block and generic args,
# targets by function name (DefIds differ between runs). A site is
#   same       - same set, reached in both
#   narrower   - B's set is a strict subset of A's (B more precise)
#   wider      - B's set is a strict superset of A's (B less precise)
#   different  - neither a subset nor a superset
#   gained / lost - reached only by B / only by A
# Usage: compare_sets.py A_STATS B_STATS [--list]
import re, sys, collections

NAME = r'(?:\[|, )\(DefId \{ id: \d+, name: "([^"]*)"'

def sites(path):
    out = {}
    for b in open(path).read().split("\nCaller: ")[1:]:
        head = b.split("\n")[0]
        key = re.sub(r"(DefId|Ty) \{ id: \d+, ", r"\1{", head)
        reached = not re.search(r"^Source: not reached", b, re.M)
        fsa = frozenset(re.findall(NAME, re.search(r"^FSA \(\d+\): (.*)$", b, re.M).group(1)))
        out[key] = (reached, fsa)
    return out

def compare(a_path, b_path):
    A, B = sites(a_path), sites(b_path)
    c, detail = collections.Counter(), []
    for k in sorted(set(A) | set(B)):
        ra, sa = A.get(k, (False, frozenset()))
        rb, sb = B.get(k, (False, frozenset()))
        if not ra and not rb:
            continue
        if ra and not rb:
            kind = "lost"
        elif rb and not ra:
            kind = "gained"
        elif sa == sb:
            kind = "same"
        elif sb < sa:
            kind = "narrower"
        elif sb > sa:
            kind = "wider"
        else:
            kind = "different"
        c[kind] += 1
        if kind != "same":
            detail.append((kind, k.split(" (bb")[0][:90], len(sa), len(sb)))
    return c, detail

if __name__ == "__main__":
    c, detail = compare(sys.argv[1], sys.argv[2])
    print(" ".join(f"{k} {c[k]}" for k in ["same", "narrower", "wider", "different", "gained", "lost"]))
    if "--list" in sys.argv:
        for kind, k, na, nb in detail:
            print(f"  {kind:9} {na:4} -> {nb:4}  {k}")
