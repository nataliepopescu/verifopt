#!/usr/bin/env python3
"""Mine repositories' commit history for dispatch decisions (dispatch survey, tier 3).

Usage: mine.py REPOS.csv WORK_DIR OUT.jsonl [--jobs N]

Per repository (REPOS.csv from repos.py): a commit-only clone into
WORK_DIR/<host>/<owner>/<repo>.git (`git clone --bare --filter=tree:0`:
commits without trees or file contents), then every commit on the default
branch whose message matches a dispatch keyword (dyn, trait object, vtable,
dynamic / static / enum dispatch, monomorphization, devirtualization). For
those commits only, the Rust diff (`git show -- '*.rs'`; git fetches the
needed contents on demand) is classified:
  to_static - removes dyn types and adds enums / generic bounds / impl Trait /
              enum-dispatch or delegation macros (fewer dyn after than before)
  to_dyn    - adds dyn types and removes generic bounds / impl Trait
              (more dyn after)
  to_handrolled - introduces vtable-like code (a new `struct ...VTable`, or
              at least 5 more lines with `vtable` identifiers / fns taking
              `*const ()` / `*mut ()` added than removed) without adding dyn
  dyn_compat - the message is about making a trait object safe / dyn
              compatible / usable as a trait object
  mixed     - dyn types added and removed, no clear direction
  no_dyn    - the diff doesn't touch dyn types
One JSON line per matching commit (repo, sha, date, subject, body excerpt,
keywords, diff counts, class); a {"repo": ..., "done": true} line per
repository mined (so a rerun skips it). Clones that fail are recorded too.
Network: the repositories' hosts, N clones / fetches in parallel (default 2).
"""
import argparse
import concurrent.futures
import csv
import json
import os
import re
import subprocess
import threading

ap = argparse.ArgumentParser()
ap.add_argument("repos")
ap.add_argument("work")
ap.add_argument("out")
ap.add_argument("--jobs", type=int, default=2)
ap.add_argument("--max-diff-lines", type=int, default=20000)
args = ap.parse_args()

KEYWORDS = re.compile(
    r"(?i)\b(dyn\b|trait[ -]objects?|v-?tables?|dynamic(ally)?[ -]dispatch\w*|static(ally)?[ -]dispatch\w*|"
    r"enum[ -_]dispatch|monomorphi[sz]\w*|devirtuali[sz]\w*|box<dyn|&dyn|indirect call)")
ENV = dict(os.environ, GIT_TERMINAL_PROMPT="0")


def git(*a, cwd=None, timeout=600):
    return subprocess.run(["git", *a], cwd=cwd, capture_output=True, text=True, errors="replace", timeout=timeout, env=ENV)


DYN_COMPAT = re.compile(r"(?i)object[ -]safe|dyn[ -]compatib|usable as (a )?trait objects?|make .{0,40}trait objects?")


def classify(diff, message=""):
    c = {"dyn_removed": 0, "dyn_added": 0, "enum_added": 0, "generic_added": 0, "generic_removed": 0,
         "impl_trait_added": 0, "impl_trait_removed": 0, "dispatch_macro_added": 0, "vtable_added": 0,
         "vtable_removed": 0, "vtable_struct_added": 0, "lines": 0}
    dyn = re.compile(r"\bdyn\s+[A-Za-z_]")
    generic = re.compile(r"<[^<>]*\b[A-Z]\w*\s*:\s*\??[A-Z]|\bwhere\b")
    impl_trait = re.compile(r"\bimpl\s+[A-Z]\w*")
    for l in diff.splitlines():
        if l.startswith(("+++", "---")) or not l[:1] in "+-":
            continue
        c["lines"] += 1
        added, text = l[0] == "+", l[1:]
        if text.lstrip().startswith("//"):
            continue
        n = len(dyn.findall(text))
        c["dyn_added" if added else "dyn_removed"] += n
        if added and re.search(r"\benum\s+[A-Z]", text):
            c["enum_added"] += 1
        if generic.search(text):
            c["generic_added" if added else "generic_removed"] += 1
        if re.search(r"\bimpl\s+[A-Z]\w*\s*(for\b|<.*>\s*for\b)", text):
            pass  # an impl block, not `impl Trait` in a signature
        elif impl_trait.search(text):
            c["impl_trait_added" if added else "impl_trait_removed"] += 1
        if added and re.search(r"enum_dispatch|delegatable_trait|derive\(Delegate\)|\bdelegate!", text):
            c["dispatch_macro_added"] += 1
        if re.search(r"(?i)v_?table|fn\s*\([^)]*\*(const|mut)\s*\(\)", text):
            c["vtable_added" if added else "vtable_removed"] += 1
        if added and re.search(r"\bstruct\s+\w*V_?[Tt]able\b", text):
            c["vtable_struct_added"] += 1
    if DYN_COMPAT.search(message):
        cls = "dyn_compat"
    elif (c["vtable_struct_added"] or c["vtable_added"] - c["vtable_removed"] >= 5) and c["dyn_added"] <= c["dyn_removed"]:
        cls = "to_handrolled"
    elif c["dyn_removed"] == 0 and c["dyn_added"] == 0:
        cls = "no_dyn"
    elif c["dyn_removed"] > c["dyn_added"] and (c["enum_added"] or c["generic_added"] > c["generic_removed"]
                                                or c["impl_trait_added"] > c["impl_trait_removed"] or c["dispatch_macro_added"]):
        cls = "to_static"
    elif c["dyn_added"] > c["dyn_removed"] and (c["generic_removed"] > c["generic_added"] or c["impl_trait_removed"] > c["impl_trait_added"]):
        cls = "to_dyn"
    else:
        cls = "mixed"
    return cls, c


done = set()
if os.path.exists(args.out):
    for l in open(args.out):
        o = json.loads(l)
        if o.get("done"):
            done.add(o["repo"])
lock = threading.Lock()
outf = open(args.out, "a")


def emit(o):
    with lock:
        outf.write(json.dumps(o) + "\n")
        outf.flush()


def mine(row):
    url = row["repo"]
    if url in done:
        return "skip"
    path = os.path.join(args.work, *url.split("/")[2:]) + ".git"
    if not os.path.exists(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        r = git("clone", "--bare", "--quiet", "--filter=tree:0", url, path, timeout=1800)
        if r.returncode != 0:
            emit({"repo": url, "done": True, "error": "clone: " + r.stderr.strip()[-200:]})
            return "clone-error"
    log = git("log", "--format=%H%x00%aI%x00%s%x00%b%x1e", cwd=path, timeout=1800)
    if log.returncode != 0:
        emit({"repo": url, "done": True, "error": "log: " + log.stderr.strip()[-200:]})
        return "log-error"
    commits = matched = 0
    for rec in log.stdout.split("\x1e"):
        parts = rec.strip("\n").split("\x00")
        if len(parts) < 4:
            continue
        commits += 1
        sha, date, subj, body = parts[0], parts[1], parts[2], parts[3]
        kws = sorted({m.group(0).lower() for m in KEYWORDS.finditer(subj + "\n" + body)})
        if not kws:
            continue
        matched += 1
        d = git("show", "--format=", "--unified=0", "--no-renames", sha, "--", "*.rs", cwd=path, timeout=900)
        diff = d.stdout if d.returncode == 0 else ""
        if diff.count("\n") > args.max_diff_lines:
            cls, c = "too_big", {"lines": diff.count("\n")}
        else:
            cls, c = classify(diff, subj + "\n" + body)
        emit({"repo": url, "crates": row["crates"], "sha": sha, "date": date, "subject": subj[:300],
              "body": body.strip()[:600], "keywords": kws, "class": cls, **c,
              "diff_error": d.returncode != 0})
    emit({"repo": url, "done": True, "commits": commits, "matched": matched})
    return "ok"


rows = list(csv.DictReader(open(args.repos, newline="")))
counts = {}
with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
    for i, res in enumerate(pool.map(mine, rows), 1):
        counts[res] = counts.get(res, 0) + 1
        if i % 50 == 0:
            print(f"{i}/{len(rows)} {counts}", flush=True)
print(f"done {counts}", flush=True)
