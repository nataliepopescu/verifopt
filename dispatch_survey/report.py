#!/usr/bin/env python3
"""Dispatch survey report: aggregates dispatch-scan findings per crate.

Usage: report.py SELECTION.csv FINDINGS_DIR OUT_DIR [--all-sections]

SELECTION.csv: fetch.py's selection (corpus rows of the scanned crates).
FINDINGS_DIR: dispatch-scan's <crate>-<version>.jsonl files.
Counts library and binary code only (tests, examples, benches and build
scripts left out) unless --all-sections. Writes OUT_DIR/crates.csv (one row
per crate: corpus fields + finding counts), OUT_DIR/summary.txt (prevalence by
group, dyn by wrapper / position / trait, workarounds, traits used both
dynamically and statically), OUT_DIR/samples/<kind>.txt (findings to read by
hand, for validating the detectors) and OUT_DIR/dashboard/*.csv (the same
tables, machine-readable: groups, dyn_traits, dyn_shape, enum_traits,
vtables, dispatch_macros, intent_keywords).
"""
import collections
import csv
import glob
import json
import os
import random
import re
import statistics
import sys

args = [a for a in sys.argv[1:] if not a.startswith("--")]
all_sections = "--all-sections" in sys.argv
sel_path, findings_dir, out_dir = args
os.makedirs(f"{out_dir}/samples", exist_ok=True)
os.makedirs(f"{out_dir}/dashboard", exist_ok=True)


def write_csv(name, header, rows_):
    with open(f"{out_dir}/dashboard/{name}.csv", "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(header)
        w.writerows(rows_)
KEEP = None if all_sections else {"lib", "bin"}

corpus = {}
with open(sel_path, newline="") as f:
    for r in csv.DictReader(f):
        corpus[f"{r['crate']}-{r['version']}"] = r

# Manual enum dispatch over these traits is mostly boilerplate forwarding on a
# sum type (formatting, comparison, conversion, syntax-tree spans) rather than
# a stand-in for a trait object; the other traits are counted separately.
BOILERPLATE_TRAITS = {
    "Display", "Debug", "LowerHex", "UpperHex", "Octal", "Binary", "Pointer", "LowerExp", "UpperExp",
    "PartialEq", "Eq", "PartialOrd", "Ord", "Hash", "Clone", "Default", "AsRef", "AsMut", "Borrow",
    "BorrowMut", "Deref", "DerefMut", "From", "Into", "TryFrom", "ToString", "Serialize", "Deserialize",
    "Error", "ToTokens", "Spanned", "Ranged", "GetSpan", "HasSpan", "SourceRanged", "Parse", "ToSql",
}


def is_generated_file(path):
    return "generated" in path.lower() or "/gen/" in path


KINDS = ["dyn", "dyn_fn", "dyn_any", "vtable_rust", "vtable_ffi", "enum_dispatch_behav", "enum_dispatch_boiler", "trait_def", "impl", "bound", "enum_dispatch_manual", "enum_dispatch_partial",
         "dispatch_macro", "handrolled_vtable", "fnptr_table", "downcast", "intent_comment"]
rows = []
dyn_wrapper = collections.Counter()
dyn_pos = collections.Counter()
dyn_wrapper_ng = collections.Counter()   # non-generated crates only
dyn_pos_ng = collections.Counter()
dyn_trait = collections.Counter()      # trait name -> crates using it as dyn
dyn_trait_uses = collections.Counter()
own_dyn = collections.Counter()        # dyn of a trait the crate defines vs not
intent_kw = collections.Counter()
behav_traits = collections.Counter()
vtable_variant = collections.Counter()
vtable_crates = collections.Counter()   # (variant, ffi) -> crates
macro_kind = collections.Counter()
both_crates = 0                        # crates with a trait used both dyn and statically
both_examples = []
samples = collections.defaultdict(list)

for path in sorted(glob.glob(f"{findings_dir}/*.jsonl")):
    stem = os.path.basename(path)[:-len(".jsonl")]
    c = corpus.get(stem)
    if c is None:
        continue
    counts = collections.Counter()
    summary = {}
    dyn_traits, static_traits, defined = set(), set(), set()
    vt_kinds = set()
    name = stem.rsplit("-", 1)[0]
    by_name = name.endswith("-sys") or name.startswith("aws-sdk-") or name.startswith("windows")
    lines_buf = [json.loads(l) for l in open(path)]
    summ = next((o for o in lines_buf if o["kind"] == "summary"), {})
    generated = by_name or (summ.get("lines", 0) > 0 and summ.get("generated_lines", 0) > summ.get("lines", 0) / 2)
    for o in lines_buf:
        k = o["kind"]
        if k == "summary":
            summary = o
            continue
        if KEEP and o.get("section") not in KEEP:
            continue
        if k != "summary" and is_generated_file(o.get("file", "")):
            counts["in_generated_files"] += 1
            continue
        counts[k] += 1
        o["crate"] = stem
        if k == "dyn":
            last = [t.rsplit("::", 1)[-1] for t in o["traits"]]
            if o["fn_trait"]:
                counts["dyn_fn"] += 1
            if o["any"]:
                counts["dyn_any"] += 1
            dyn_wrapper[o["wrapper"]] += 1
            dyn_pos[o["pos"]] += 1
            if not generated:
                dyn_wrapper_ng[o["wrapper"]] += 1
                dyn_pos_ng[o["pos"]] += 1
            for t in set(last):
                dyn_trait_uses[t] += 1
                dyn_traits.add(t)
        elif k == "bound":
            static_traits.add(o["trait"].rsplit("::", 1)[-1])
        elif k == "trait_def":
            defined.add(o["trait"])
        elif k == "enum_dispatch_manual":
            boiler = o["trait"].rsplit("::", 1)[-1] in BOILERPLATE_TRAITS
            counts["enum_dispatch_boiler" if boiler else "enum_dispatch_behav"] += 1
            if not boiler:
                samples["enum_dispatch_behav"].append(o)
                behav_traits[o["trait"].rsplit("::", 1)[-1]] += 1
        elif k == "intent_comment":
            intent_kw[o["match"]] += 1
        elif k == "handrolled_vtable":
            kind = f'{o["variant"]}/{"ffi" if o.get("ffi") else "rust"}'
            vtable_variant[kind] += 1
            vt_kinds.add(kind)
            counts["vtable_rust" if not o.get("ffi") else "vtable_ffi"] += 1
        elif k == "dispatch_macro":
            macro_kind[o["macro"]] += 1
        if k in ("enum_dispatch_manual", "handrolled_vtable", "dispatch_macro", "intent_comment", "fnptr_table", "enum_dispatch_partial"):
            samples[k].append(o)
    for v in vt_kinds:
        vtable_crates[v] += 1
    for t in dyn_traits:
        dyn_trait[t] += 1
        own_dyn["own" if t in defined else "foreign"] += 1
    both = sorted(t for t in dyn_traits & static_traits if t in defined)
    if both:
        both_crates += 1
        if len(both_examples) < 40:
            both_examples.append(f"{stem}: {', '.join(both[:5])}")
    rank = int(c["rank"])
    row = {"crate": stem, "rank": rank, "downloads": c["downloads"], "why": c["why"],
           "no_std_cat": c["no_std"], "no_std_attr": int(bool(summary.get("no_std_attr"))),
           "workaround_deps": c["workaround_deps"], "dispatch_deps": c["dispatch_deps"],
           "files": summary.get("files", 0), "lines": summary.get("lines", 0),
           "parse_errors": summary.get("parse_errors", 0), "panic": int(bool(summary.get("panic"))),
           "traits_defined": len(defined), "traits_dyn_and_static": len(both), "generated": int(generated)}
    row.update({k: counts[k] for k in KINDS})
    rows.append(row)

with open(f"{out_dir}/crates.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader()
    w.writerows(rows)

GROUPS = [
    ("all scanned", lambda r: True),
    ("non-generated", lambda r: not r["generated"]),
    ("top 1k", lambda r: r["rank"] <= 1000),
    ("top 10k", lambda r: r["rank"] <= 10000),
    ("no_std (category)", lambda r: r["no_std_cat"] == "1"),
    ("no_std (#![no_std])", lambda r: r["no_std_attr"] == 1),
    ("std (no #![no_std]), top 10k", lambda r: r["no_std_attr"] == 0 and r["rank"] <= 10000),
    ("workaround dependency", lambda r: bool(r["workaround_deps"])),
]


def pct(n, d):
    return f"{100 * n / d:5.1f}%" if d else "    -"


out = []
p = out.append
p(f"Dispatch survey - {len(rows)} crates scanned ({'all sections' if all_sections else 'lib + bin code only'})")
p(f"parse errors in {sum(1 for r in rows if r['parse_errors'])} crates, scanner panics in {sum(r['panic'] for r in rows)}")
p("")
p("== Prevalence by group (share of crates with at least one finding; per 1k lines over the group)")
hdr = f"{'group':32} {'crates':>7} {'kLOC':>8} {'dyn':>7} {'dyn/kL':>7} {'med/kL':>7} {'dyn Fn':>7} {'Any':>6} {'enum-d':>7} {'enum-b':>7} {'macro':>6} {'vt rust':>7} {'vt ffi':>7} {'fntab':>6} {'intent':>7}"
p(hdr)
group_rows = []
for order, (name, pred) in enumerate(GROUPS):
    g = [r for r in rows if pred(r)]
    if not g:
        continue
    n = len(g)
    kloc = sum(r["lines"] for r in g) / 1000
    has = lambda k: sum(1 for r in g if r[k] > 0)
    med = statistics.median([1000 * r["dyn"] / r["lines"] for r in g if r["lines"]] or [0])
    share = lambda k: round(100 * has(k) / n, 2)
    group_rows.append([order, name, n, round(kloc), share("dyn"), round(sum(r["dyn"] for r in g) / kloc, 3) if kloc else 0,
                       round(med, 3), share("dyn_fn"), share("dyn_any"), share("enum_dispatch_behav"),
                       share("enum_dispatch_boiler"), share("dispatch_macro"), share("vtable_rust"), share("vtable_ffi"),
                       share("fnptr_table"), share("intent_comment")])
    p(f"{name:32} {n:7} {kloc:8.0f} {pct(has('dyn'), n):>7} {sum(r['dyn'] for r in g) / kloc if kloc else 0:7.2f} {med:7.2f} "
      f"{pct(has('dyn_fn'), n):>7} {pct(has('dyn_any'), n):>6} {pct(has('enum_dispatch_behav'), n):>7} {pct(has('enum_dispatch_boiler'), n):>7} "
      f"{pct(has('dispatch_macro'), n):>6} {pct(has('vtable_rust'), n):>7} {pct(has('vtable_ffi'), n):>7} {pct(has('fnptr_table'), n):>6} {pct(has('intent_comment'), n):>7}")
p("")
tot_dyn = sum(dyn_wrapper.values())
p(f"== dyn uses ({tot_dyn}) by wrapper: " + ", ".join(f"{k} {pct(v, tot_dyn).strip()}" for k, v in dyn_wrapper.most_common(10)))
p(f"== dyn uses by position: " + ", ".join(f"{k} {pct(v, tot_dyn).strip()}" for k, v in dyn_pos.most_common()))
ng = sum(dyn_wrapper_ng.values())
p(f"== dyn uses in non-generated crates ({ng}) by wrapper: " + ", ".join(f"{k} {pct(v, ng).strip()}" for k, v in dyn_wrapper_ng.most_common(8)))
p(f"== ... by position: " + ", ".join(f"{k} {pct(v, ng).strip()}" for k, v in dyn_pos_ng.most_common()))
p(f"== dyn traits: own (defined in the crate) {own_dyn['own']}, foreign {own_dyn['foreign']} (crate x trait pairs)")
p("== traits most often used as dyn (crates using them as dyn):")
for t, n in dyn_trait.most_common(30):
    p(f"   {n:6}  {t}")
p("")
p(f"== crates with an own trait used both as dyn and statically (bound / impl Trait): {both_crates} of {len(rows)}")
for e in both_examples[:20]:
    p(f"   {e}")
p("")
p("   (enum-d: manual enum dispatch over other traits - closer to a dyn replacement; enum-b: over formatting /")
p("    comparison / conversion / syntax-tree traits - mostly boilerplate forwarding; generated files left out)")
p(f"== manual enum dispatch (non-boilerplate) by trait: {dict(behav_traits.most_common(25))}")
p(f"== hand-rolled vtables by variant (findings): {dict(vtable_variant)}; crates: {dict(vtable_crates)}")
p(f"== dispatch macros: {dict(macro_kind.most_common(15))}")
p(f"== intent comments by keyword: {dict(intent_kw.most_common(20))}")
open(f"{out_dir}/summary.txt", "w").write("\n".join(out) + "\n")
write_csv("groups", ["order", "group", "crates", "kloc", "dyn_pct", "dyn_per_kloc", "dyn_per_kloc_median", "dyn_fn_pct",
                     "dyn_any_pct", "enum_dispatch_pct", "enum_forwarding_pct", "dispatch_macro_pct", "vtable_rust_pct",
                     "vtable_ffi_pct", "fnptr_table_pct", "intent_comment_pct"], group_rows)
write_csv("dyn_traits", ["trait", "crates", "uses"], [[t, n, dyn_trait_uses[t]] for t, n in dyn_trait.most_common(40)])
write_csv("dyn_shape", ["what", "value", "uses_all", "uses_non_generated"],
          [["wrapper", k, dyn_wrapper[k], dyn_wrapper_ng[k]] for k, _ in dyn_wrapper_ng.most_common(8)]
          + [["position", k, dyn_pos[k], dyn_pos_ng[k]] for k, _ in dyn_pos_ng.most_common()])
write_csv("enum_traits", ["trait", "impls"], behav_traits.most_common(30))
write_csv("vtables", ["variant", "findings", "crates"], [[k, v, vtable_crates[k]] for k, v in vtable_variant.most_common()])
write_csv("dispatch_macros", ["macro", "uses"], macro_kind.most_common())
write_csv("intent_keywords", ["keyword", "comments"], intent_kw.most_common(25))
print("\n".join(out))

random.seed(7)
for k, xs in samples.items():
    pick = random.sample(xs, min(200, len(xs)))
    with open(f"{out_dir}/samples/{k}.txt", "w") as f:
        for o in pick:
            f.write(json.dumps(o) + "\n")
