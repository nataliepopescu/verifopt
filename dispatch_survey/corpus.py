#!/usr/bin/env python3
"""Corpus for the dispatch survey, from the crates.io database dump.

Usage: corpus.py DUMP_DATA_DIR OUT.csv

DUMP_DATA_DIR: the dump's data/ directory (https://static.crates.io/db-dump.tar.gz).
Writes one row per crate - its default version (the one crates.io shows) -
with downloads and their rank, edition, categories, whether a category
marks it no_std / embedded, lib / bins, repository, the tarball's sha256
and size, yanked, and which dispatch-related crates that version depends
on (enum_dispatch, ambassador, delegate, ...: DISPATCH_DEPS). Reads only the
public crate / version / dependency / category tables (not users or owners).
"""
import csv
import sys

csv.field_size_limit(sys.maxsize)
data, out = sys.argv[1:3]

# Crates whose use signals dispatch work (workarounds or dyn helpers).
DISPATCH_DEPS = {
    # enum dispatch / delegation instead of dyn
    "enum_dispatch": "workaround", "ambassador": "workaround", "delegate": "workaround",
    "auto_enums": "workaround", "enum_delegate": "workaround", "impl-enum": "workaround",
    "enum-dispatch": "workaround", "portrait": "workaround", "delegation": "workaround",
    # helpers for living with dyn
    "dyn-clone": "dyn", "downcast-rs": "dyn", "async-trait": "dyn", "dyn-hash": "dyn",
    "dyn-eq": "dyn", "erased-serde": "dyn", "typetag": "dyn", "mopa": "dyn",
    "trait-variant": "dyn", "dynosaur": "dyn",
}
NO_STD_CATEGORIES = {"no-std", "no-std::no-alloc", "embedded", "hardware-support"}


def rows(name):
    with open(f"{data}/{name}.csv", newline="") as f:
        yield from csv.DictReader(f)


print("crates", file=sys.stderr)
crates = {r["id"]: {"name": r["name"], "repository": r["repository"]} for r in rows("crates")}
for r in rows("crate_downloads"):
    if r["crate_id"] in crates:
        crates[r["crate_id"]]["downloads"] = int(r["downloads"])
default_version = {r["crate_id"]: r["version_id"] for r in rows("default_versions")}
version_crate = {v: c for c, v in default_version.items()}

print("categories", file=sys.stderr)
cat_slug = {r["id"]: r["slug"] for r in rows("categories")}
crate_cats = {}
for r in rows("crates_categories"):
    crate_cats.setdefault(r["crate_id"], []).append(cat_slug.get(r["category_id"], "?"))

print("versions", file=sys.stderr)
versions = {}
for r in rows("versions"):
    if r["id"] in version_crate:
        versions[r["id"]] = {k: r[k] for k in ("num", "edition", "crate_size", "tar_sha256", "has_lib",
                                               "bin_names", "yanked", "rust_version", "created_at")}

print("dependencies", file=sys.stderr)
by_name = {c["name"]: cid for cid, c in crates.items()}
watch = {by_name[n]: n for n in DISPATCH_DEPS if n in by_name}
deps = {}
for r in rows("dependencies"):
    if r["version_id"] in version_crate and r["crate_id"] in watch and r["kind"] == "0":
        deps.setdefault(r["version_id"], set()).add(watch[r["crate_id"]])

print("writing", file=sys.stderr)
table = []
for cid, c in crates.items():
    vid = default_version.get(cid)
    v = versions.get(vid)
    if v is None:
        continue
    cats = sorted(crate_cats.get(cid, []))
    d = sorted(deps.get(vid, ()))
    table.append({
        "crate": c["name"], "version": v["num"], "downloads": c.get("downloads", 0),
        "edition": v["edition"], "categories": ";".join(cats),
        "no_std": int(any(x in NO_STD_CATEGORIES for x in cats)),
        "has_lib": v["has_lib"], "bins": v["bin_names"], "yanked": v["yanked"],
        "rust_version": v["rust_version"], "created_at": v["created_at"],
        "crate_size": v["crate_size"], "tar_sha256": v["tar_sha256"], "repository": c["repository"],
        "dispatch_deps": ";".join(d),
        "workaround_deps": ";".join(x for x in d if DISPATCH_DEPS[x] == "workaround"),
    })
table.sort(key=lambda r: -r["downloads"])
for i, r in enumerate(table, 1):
    r["rank"] = i
with open(out, "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=["rank"] + [k for k in table[0] if k != "rank"])
    w.writeheader()
    w.writerows(table)
print(f"{len(table)} crates; {sum(1 for r in table if r['workaround_deps'])} with workaround deps, "
      f"{sum(1 for r in table if r['no_std'])} no_std/embedded by category", file=sys.stderr)
