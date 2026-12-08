"""Project-size measures for the code-size benchmarks, from the builds' dep-info (.d) files:
exactly the source files each target crate compiled (cfg'd-out modules and other chips' code are
not in them; host crates - build scripts, proc macros - are in another directory and not read).

Per benchmark, the crates' Rust files split into
  project      files under the project's own repository (its crates, path dependencies)
  third-party  files from crates.io / git (~/.cargo/registry, ~/.cargo/git)
  sysroot      core / alloc / compiler_builtins (build-std) - in neither count
  generated    build-script output (OUT_DIR) - counted separately
and the measures: project Rust LOC and third-party Rust LOC (cloc "code" lines over exactly
those files), project crates, third-party crates (dependencies; one per crate built).
Hubris: the union over the kernel and the 8 tasks (a crate several programs build counts once).
Usage: python3 project_size.py OUT.csv"""
import csv, glob, json, os, subprocess, sys, tempfile
H = os.path.expanduser("~")
B = f"{H}/hack/verifopt-builds"
E = f"{H}/hack/verifopt-examples"
BENCHES = [
    ("imix", "Tock on imix", f"{E}/tock", [f"{B}/imix/final/lto/plain/target/thumbv7em-none-eabi/release/deps"]),
    ("nrfk", "Tock on nRF52840DK (kernel only)", f"{E}/tock-minsize", [f"{B}/nrf/nrf52840dk-min-merged/lto/plain/target/thumbv7em-none-eabi/release/deps"]),
    ("nrfa", "Tock on nRF52840DK (kernel + simple app)", f"{E}/tock-minsize", [f"{B}/nrf/nrf52840dk-min-app-merged/lto/plain/target/thumbv7em-none-eabi/release/deps"]),
    ("hubris", "Hubris (kernel + 8 tasks)", f"{E}/hubris", sorted(glob.glob(f"{B}/hubris/size/progs/*/target/thumbv7em-none-eabihf/release/deps"))),
    ("hw", "Ariel OS hello-world", f"{E}/ariel-os", [f"{B}/ariel/size/hello-world/target/thumbv7em-none-eabihf/release/deps"]),
    ("ble", "Ariel OS ble-advertiser", f"{E}/ariel-os", [f"{B}/ariel/size/ble-advertiser/target/thumbv7em-none-eabihf/release/deps"]),
]
def dep_files(d):
    """The source files of a .d file's first rule (the crate's output)."""
    text = open(d).read().replace("\\\n", " ")
    first = text.split("\n", 1)[0]
    _, _, deps = first.partition(": ")
    out, cur = [], ""
    for tok in deps.split(" "):
        if tok.endswith("\\"):        # an escaped space inside a path
            cur += tok[:-1] + " "; continue
        cur += tok
        if cur: out.append(cur)
        cur = ""
    return [f for f in out if f.endswith(".rs")]
def absolute(f, root):
    """Workspace crates' files are listed relative to the workspace root (the repository's)."""
    return f if f.startswith("/") else os.path.normpath(os.path.join(root, f))
def kind(path, root):
    if "/library/" in path and ("rustlib/src" in path or "/hack/rust/" in path): return "sysroot"
    if "/out/" in path and "/build/" in path: return "generated"
    if path.startswith(root + "/"): return "project"
    if "/.cargo/registry/" in path or "/.cargo/git/" in path: return "third-party"
    return "other"
def cloc(files):
    if not files: return 0
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
        f.write("\n".join(sorted(files))); name = f.name
    r = subprocess.run(["cloc", "--json", "--quiet", f"--list-file={name}"], capture_output=True, text=True)
    os.unlink(name)
    j = json.loads(r.stdout or "{}")
    return j.get("Rust", {}).get("code", 0)
rows = []
for key, name, root, dirs in BENCHES:
    files = {"project": set(), "third-party": set(), "generated": set(), "other": set(), "sysroot": set()}
    crates = {"project": set(), "third-party": set(), "sysroot": set(), "generated": set(), "other": set()}
    for d in dirs:
        for dfile in glob.glob(f"{d}/*.d"):
            fs = [absolute(f, root) for f in dep_files(dfile)]
            if not fs: continue
            # the crate's kind: its root file's (the first .rs listed)
            ck = kind(fs[0], root)
            crate = os.path.basename(dfile).rsplit("-", 1)[0]
            crates[ck].add((crate, os.path.dirname(fs[0])))
            for f in fs: files[kind(f, root)].add(f)
    missing = [f for k in files.values() for f in k if not os.path.exists(f)]
    assert not missing, (key, missing[:3])
    row = dict(bench=key, name=name,
               project_loc=cloc(files["project"]), third_party_loc=cloc(files["third-party"]),
               generated_loc=cloc(files["generated"]),
               project_crates=len({c for c, _ in crates["project"]}), third_party_crates=len(crates["third-party"]),
               sysroot_crates=len({c for c, _ in crates["sysroot"]}), other_files=len(files["other"]))
    rows.append(row); print(row)
w = csv.DictWriter(open(sys.argv[1], "w", newline=""), fieldnames=list(rows[0].keys())); w.writeheader(); w.writerows(rows)
