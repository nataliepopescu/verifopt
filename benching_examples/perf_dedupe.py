"""Distinct binaries of the performance matrix (perf_build.sh): rows whose .text sections are
byte-identical run the same code, so each distinct .text is timed once and its numbers serve every
row that shares it. Only rows that passed their check (plain rows always) are listed.

Usage: perf_dedupe.py BUILD_ROOT OUT.csv
OUT: program,config,row,binary,text_sha256,rep  (rep: "config/row" of the first row with that .text,
in the order profiles lto, lto_elim, lto_vfe_elim, lto_vfe and rows as built)."""
import csv, hashlib, os, re, subprocess, sys, tempfile
root, out = sys.argv[1:3]
B = os.path.dirname(os.path.abspath(__file__))
OBJCOPY = os.path.expanduser("~/.rustup/toolchains/rust-mono-rewrite/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-objcopy")
CONFIGS = ["lto", "lto_elim", "lto_vfe_elim", "lto_vfe"]
RUNGS = ["rung3", "rta", "ander", "cs1", "verifopt"]
# Oracle rows (Dec 7) and ripgrep's K=11 rows; a row without a binary is just reported.
ROWS = (["plain"] + [f"{r}_k1" for r in RUNGS] + ["oracle_k1", "plain_canon"]
        + [f"{r}_k{k}_canon" for k in (2, 3, 4) for r in RUNGS + ["oracle"]]
        + [f"{r}_k11_canon" for r in RUNGS + ["oracle"]])
PROGS = [("twovariant", "twovariant-ex", "bench_twovariant", f"{B}/results/twovariant-ex/check.txt"),
         ("visitor", "visitor-use", "bench_visitor", f"{B}/results/visitor-use/check.txt"),
         ("ripgrep", "ripgrep", "rg", f"{B}/results/ripgrep/check.txt"),
         ("sqlparser", "sqlparser-dyn", "bench_sqlparser", f"{B}/results/sqlparser-dyn/check.txt"),
         ("lsmtree", "lsmtree-filter-dyn", "bench_lsmtree", f"{B}/results/lsmtree-filter-dyn/check.txt")]
# The rewrite-back cases' baselines (perf_build_rewriteback.sh): the generic / enum build's plain
# row, listed as row "baseline" of the dyn program (its checksums are checked against the dyn
# plain build by perf_time.sh, check_baselines.log).
BASELINES = {"sqlparser": "sqlparser-generic", "lsmtree": "lsmtree-filter-enum"}
def passed(prog, check, cfg, row):
    if row in ("plain", "baseline"): return True
    txt = open(check).read()
    if prog == "ripgrep":
        return re.search(rf"^{cfg} {row} \| \d+ workloads = plain \| rg_cmp.sh: .*\b[0-2] differ", txt, re.M) is not None
    return re.search(rf"^{cfg} {row} checksums\+exit ok", txt, re.M) is not None
def text_hash(binary):
    with tempfile.NamedTemporaryFile() as t:
        subprocess.run([OBJCOPY, "-O", "binary", "--only-section=.text", binary, t.name], check=True)
        return hashlib.sha256(open(t.name, "rb").read()).hexdigest()
rows = []
for prog, app, binname, check in PROGS:
    first = {}
    for cfg in CONFIGS:
        for row in ROWS + (["baseline"] if prog in BASELINES else []):
            if row == "baseline":
                b = f"{root}/{BASELINES[prog]}/{cfg}/plain/target/x86_64-unknown-linux-gnu/release/{binname}"
            else:
                b = f"{root}/{app}/{cfg}/{row}/target/x86_64-unknown-linux-gnu/release/{binname}"
            if not os.path.exists(b):
                print(f"{prog} {cfg} {row}: no binary"); continue
            if not passed(prog, check, cfg, row):
                print(f"{prog} {cfg} {row}: check failed - not timed"); continue
            h = text_hash(b)
            rep = first.setdefault(h, f"{cfg}/{row}")
            rows.append(dict(program=prog, config=cfg, row=row, binary=b, text_sha256=h, rep=rep))
    n = sum(1 for r in rows if r["program"] == prog)
    print(f"{prog}: {n} rows, {len(first)} distinct binaries")
w = csv.DictWriter(open(out, "w", newline=""), fieldnames=list(rows[0].keys())); w.writeheader(); w.writerows(rows)
