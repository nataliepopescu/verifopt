"""Interleaved ripgrep timing (Dec 7; replaces one hyperfine session per workload, which ran each
binary's runs back to back, so drift landed on whichever binaries ran at the time).

Every (binary, workload, run) is one process, all of them in one shuffled order: WARMUP untimed runs
of each (binary, workload) first (shuffled among themselves), then RUNS timed runs each (shuffled).
A run's time is the wall time from spawn to exit (as hyperfine -N measures it), output to /dev/null;
single-file searches pinned to CORE with taskset, walks on all threads. Stops if CPU boost comes
back on.

Usage: rg_interleaved.py REPS.tsv WORKLOADS.tsv OUT.csv
  REPS.tsv: rep<TAB>binary per line; WORKLOADS.tsv: name<TAB>pin(0|1)<TAB>arg<TAB>arg...
  OUT.csv: rep,workload,run,seconds  (run < 0: warm-up, not written)
Env: RUNS (20), WARMUP (3), CORE (3), SEED (7, the shuffle's)."""
import csv, os, random, subprocess, sys, time

reps_path, wls_path, out_path = sys.argv[1:4]
RUNS = int(os.environ.get("RUNS", 20))
WARMUP = int(os.environ.get("WARMUP", 3))
CORE = os.environ.get("CORE", "3")
BOOST = "/sys/devices/system/cpu/cpufreq/boost"
reps = [l.rstrip("\n").split("\t") for l in open(reps_path) if l.strip()]
wls = [l.rstrip("\n").split("\t") for l in open(wls_path) if l.strip()]
rng = random.Random(int(os.environ.get("SEED", 7)))

def plan(n_runs, first):
    p = [(rep, b, wl, i) for rep, b in reps for wl in wls for i in range(first, first + n_runs)]
    rng.shuffle(p)
    return p

def run_once(b, wl):
    name, pin, args = wl[0], wl[1], wl[2:]
    cmd = (["taskset", "-c", CORE] if pin == "1" else []) + [b] + args
    t0 = time.perf_counter_ns()
    rc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode
    return (time.perf_counter_ns() - t0) / 1e9, rc

with open(out_path, "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["rep", "workload", "run", "seconds"])
    todo = plan(WARMUP, -WARMUP) + plan(RUNS, 0)
    for n, (rep, b, wl, i) in enumerate(todo, 1):
        secs, rc = run_once(b, wl)
        # rg exits 1 when nothing matched (`-v e` on some inputs): only > 1 is an error
        if rc > 1:
            print(f"error: {rep} {wl[0]} exited {rc}", file=sys.stderr)
        if i >= 0:
            w.writerow([rep, wl[0], i, f"{secs:.6f}"])
        if n % 200 == 0:
            f.flush()
            print(f"ripgrep {n} / {len(todo)} {time.strftime('%H:%M:%S')}", flush=True)
            if open(BOOST).read().strip() != "0":
                sys.exit("boost came back on: stopping")
