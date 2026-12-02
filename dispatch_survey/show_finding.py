#!/usr/bin/env python3
"""Print source around findings: show_finding.py CRATES_DIR N_BEFORE N_AFTER < findings.jsonl"""
import json, sys, tarfile
crates, before, after = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
cache = {}
for line in sys.stdin:
    o = json.loads(line)
    o.setdefault("crate", o["file"].split("/", 1)[0])
    path = f"{crates}/{o['crate']}.crate"
    try:
        if path not in cache:
            cache.clear(); cache[path] = tarfile.open(path)
        src = cache[path].extractfile(o["file"]).read().decode("utf-8", "replace").splitlines()
    except Exception as e:
        print(f"## {o['crate']} {o['file']}:{o['line']} - unreadable ({e})"); continue
    l = o["line"]
    extra = {k: v for k, v in o.items() if k not in ("crate", "file", "line", "section", "kind", "text")}
    print(f"## {o['crate']} {o['file'].split('/',1)[1]}:{l} {extra}")
    for i in range(max(0, l - 1 - before), min(len(src), l - 1 + after)):
        print(f"   {i+1:5} {src[i][:150]}")
