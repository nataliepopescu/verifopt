#!/usr/bin/env python3
"""ripgrep hyperfine results -> the dashboard's rg_timing dataset.

Usage: rg_timing_csv.py OUT.csv HF_JSON... [--skip ROW,ROW]
One CSV row per run: row (build name as timed), case (workload, from the
file name hf_<workload>.json / base_hf_<workload>.json), iters (1), run,
seconds, ok (1). Builds named in --skip are left out (e.g. builds whose
analysis failed, which are plain builds under another name).
"""
import csv, json, os, re, sys

args = sys.argv[1:]
skip = set()
if '--skip' in args:
    i = args.index('--skip')
    skip = set(args[i + 1].split(','))
    del args[i:i + 2]
out, files = args[0], args[1:]
with open(out, 'w', newline='') as f:
    w = csv.writer(f)
    w.writerow(['row', 'case', 'iters', 'run', 'seconds', 'ok'])
    for p in files:
        case = re.sub(r'^(base_)?hf_', '', os.path.basename(p))[:-len('.json')]
        for r in json.load(open(p))['results']:
            if r['command'] in skip:
                continue
            for i, t in enumerate(r['times'], 1):
                w.writerow([r['command'], case, 1, i, f'{t:.6f}', 1])
