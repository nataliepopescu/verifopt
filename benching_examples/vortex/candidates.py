"""Vortex-style dispatch statistics: the candidate apps (Dec 8). No builds - the list to review.

Population: the Rust packages of the Gentoo tree (cargo eclass ebuilds), as scanned in July
(~/hack/verifopt-examples/get_gentoo_rust_bins: report/report.tsv, the tree at gentoo commit
da447f4f0, upstream sources in .upstream-cache). Filters, in order (each one's count is reported):
  1. one row per package (its newest version; live 9999 ebuilds only if nothing else);
  2. installs an executable (the scan's is_binary - every package the July scan kept does);
  3. some dyn dispatch in its own source or its dependencies (total_dyn_hits > 0);
  4. not in a category of graphical / desktop / game programs (EXCLUDED_CATEGORIES: not drivable
     from a script);
  5. one of its commands has a tldr page (tldr-pages, pages/common + pages/linux, commit
     be92b292): the workload source - every example on the page. Commands: the package name and
     the [[bin]] names in its own Cargo.toml files (vendored dependency directories skipped).
  6. runnable by a script: NOT_DRIVABLE lists each package dropped, with the reason - only what
     can't be run here: needs a human at the keyboard (no non-interactive mode), an account or a
     private server, hardware we don't have, or isn't mainly Rust; plus, for now, the two that
     need root. Network access is allowed (public indexes, local servers), so are daemons
     (scripted). Decided from the tldr page and the program's purpose, before sampling (Dec 8;
     a first, stricter rule also dropped network programs - a bias against async code).
Then a seeded random sample (SEED), stratified by category: categories in random order, one
package each, round-robin, until N.
Output: vortex/candidates.tsv (every package left after filter 5, sampled ones marked),
vortex/funnel.txt. The tldr page's first line (its description) is in the table, for the manual
review of programs a script can't drive (daemons, TUIs, network-only)."""
import csv, glob, os, random, re, sys
G = os.path.expanduser("~/hack/verifopt-examples/get_gentoo_rust_bins")
TLDR = os.path.expanduser("~/hack/verifopt-examples/tldr-pages/pages")
OUT = os.path.dirname(os.path.abspath(__file__))
SEED, N = 20261208, 1000   # N: every candidate (Dec 8: all 34 taken)
EXCLUDED_CATEGORIES = ("gui-", "x11-", "kde-", "gnome-", "games-", "media-gfx", "xfce-", "lxde-", "mate-")
NOT_DRIVABLE = {
    # needs a human at the keyboard (no non-interactive mode the tldr examples use)
    "app-editors/helix": "interactive editor",
    "dev-vcs/gitui": "interactive TUI",
    "sys-process/bottom": "interactive TUI",
    "app-misc/zellij": "terminal multiplexer (interactive)",
    "app-misc/broot": "interactive TUI",
    "app-misc/presenterm": "interactive TUI",
    # needs an account or a private server
    "app-misc/jf": "needs a JFrog account / server",
    "dev-util/fj-cli": "needs a Forgejo instance",
    "media-sound/ncspot": "needs a Spotify Premium account",
    # needs hardware we don't have
    "sys-apps/amdgpu_top": "needs an AMD GPU",
    "net-wireless/bluetui": "needs Bluetooth hardware",
    # not mainly a Rust program
    "dev-vcs/mercurial": "mostly Python (Rust: rhg / extensions)",
    "app-misc/anki": "GUI program, Python / Qt front end",
    "dev-util/watchman": "the watchman command is the C++ daemon / client: almost no Rust dispatch (Dec 10)",
    # needs root (left out for now, Dec 8)
    "net-analyzer/bandwhich": "needs root (packet capture); left out for now",
    "net-analyzer/trippy": "needs root (raw sockets); left out for now",
}
rows = list(csv.DictReader(open(f"{G}/report/report.tsv"), delimiter="\t"))
funnel = [("package versions in the scan", len(rows))]

def split(pv):
    cat, rest = pv.split("/", 1)
    m = re.match(r"(.+?)-(\d[^-]*)(-r\d+)?$", rest)
    return cat, (m.group(1) if m else rest), (m.group(2) if m else "")
def vkey(v):
    return (v != "9999", [int(x) if x.isdigit() else 0 for x in re.split(r"[._]", v)])
pkgs = {}
for r in rows:
    cat, name, ver = split(r["package"])
    k = f"{cat}/{name}"
    if k not in pkgs or vkey(ver) > vkey(pkgs[k][2]):
        pkgs[k] = (r, cat, ver)
funnel.append(("1. packages (newest version)", len(pkgs)))
pkgs = {k: v for k, v in pkgs.items() if v[0]["is_binary"] == "yes"}
funnel.append(("2. install an executable", len(pkgs)))
pkgs = {k: v for k, v in pkgs.items() if int(v[0]["total_dyn_hits"] or 0) > 0}
funnel.append(("3. dyn dispatch in own source or dependencies", len(pkgs)))
pkgs = {k: v for k, v in pkgs.items() if not v[1].startswith(EXCLUDED_CATEGORIES)}
funnel.append(("4. not a graphical / desktop / game category", len(pkgs)))

pages = {}
for sec in ("common", "linux"):
    for p in glob.glob(f"{TLDR}/{sec}/*.md"):
        pages.setdefault(os.path.basename(p)[:-3], p)
def bin_names(name, ver):
    src = f"{G}/.upstream-cache/{name}-{ver}"
    out = {name}
    for m in glob.glob(f"{src}/**/Cargo.toml", recursive=True):
        rel = os.path.relpath(m, src)
        if any(part in ("vendor", "vendored", "third_party", "tests", "examples", "fuzz", "benches")
               for part in rel.split(os.sep)):
            continue
        text = open(m, errors="replace").read()
        for block in re.findall(r"\[\[bin\]\](.*?)(?=\n\[|\Z)", text, re.S):
            mm = re.search(r'^\s*name\s*=\s*"([^"]+)"', block, re.M)
            if mm: out.add(mm.group(1))
    return out
# tldr pages named like a command of the package but documenting another program
WRONG_PAGES = {"git-delta": "git-extras' `git delta`, not dandavison's delta"}
def examples(path):
    t = open(path).read()
    return t, len(re.findall(r"^`.+`\s*$", t, re.M))
cands = []
for k, (r, cat, ver) in sorted(pkgs.items()):
    name = k.split("/", 1)[1]
    cmds = sorted(c for c in bin_names(name, ver) if c in pages and c not in WRONG_PAGES)
    if not cmds: continue
    t, n_ex = examples(pages[cmds[0]])
    desc = next((l[2:].strip() for l in t.splitlines() if l.startswith("> ")), "")
    cands.append(dict(package=k, category=cat, version=ver, commands=" ".join(cmds),
                      tldr_examples=sum(examples(pages[c])[1] for c in cmds),
                      own_rust_loc=r["own_source_loc_rust"], own_dyn_hits=r["own_dyn_hits"],
                      dep_dyn_hits=r["dep_dyn_hits"], dep_crates_using_dyn=r["dep_distinct_crates_using_dyn"],
                      tldr_description=desc))
funnel.append(("5. a command with a tldr page", len(cands)))
dropped = [c for c in cands if c["package"] in NOT_DRIVABLE]
for c in dropped: c["not_drivable"] = NOT_DRIVABLE[c["package"]]
cands = [c for c in cands if c["package"] not in NOT_DRIVABLE]
for c in cands: c["not_drivable"] = ""
funnel.append(("6. drivable from a script", len(cands)))

rng = random.Random(SEED)
by_cat = {}
for c in cands: by_cat.setdefault(c["category"], []).append(c)
cats = sorted(by_cat); rng.shuffle(cats)
for c in cats: rng.shuffle(by_cat[c])
picked, i = [], 0
while len(picked) < min(N, len(cands)):
    cat = cats[i % len(cats)]
    if by_cat[cat]: picked.append(by_cat[cat].pop())
    i += 1
for c in cands: c["sampled"] = "yes" if c in picked else ""
w = csv.DictWriter(open(f"{OUT}/candidates.tsv", "w", newline=""), fieldnames=list(cands[0].keys()), delimiter="\t")
for c in dropped: c["sampled"] = ""
w.writeheader(); w.writerows(sorted(cands, key=lambda c: (c["sampled"] != "yes", c["category"], c["package"]))
                             + sorted(dropped, key=lambda c: c["package"]))
with open(f"{OUT}/funnel.txt", "w") as f:
    for label, n in funnel: f.write(f"{n:5d}  {label}\n")
    f.write(f"{len(picked):5d}  sampled (seed {SEED}, stratified by category, {len(cats)} categories)\n")
print(open(f"{OUT}/funnel.txt").read())
