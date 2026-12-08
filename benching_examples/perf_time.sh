#!/usr/bin/env bash
# Performance matrix, after perf_build.sh: checks, distinct binaries (perf_dedupe.py), timing,
# summary. Run inside ~/hack/verifopt-examples/shell.nix with CPU boost off.
# - micro-style programs (twovariant, visitor, sqlparser, lsmtree): INVOCATIONS (40) shuffled runs
#   of every (distinct binary, workload), pinned to core 3 (bench_matrix.sh's method); iterations
#   per run: twovariant / visitor ITERS (1e8 dispatches), sqlparser SQL_ITERS (5000 corpus walks),
#   lsmtree LSM_ITERS (200000 lookups).
# - ripgrep: rg_interleaved.py - every (distinct binary, workload, run) one process, all in one
#   shuffled order (3 warm-up + 20 timed runs each); all 19 workloads (12 on the Rust tree, 7 on
#   Linux 6.6) -j1 and pinned to core 3
#   (the 3 walks ran on all threads until Dec 7: 2-3% run-to-run spread from scheduling).
# Results: OUT (manifest.csv, micro_<prog>.csv, rg_times.csv, meta, check logs, summary.txt).
# Dec 7: BUILD_ROOT / OUT overridable (the canonical-candidate rebuild: BUILD_ROOT=.../perf_cc,
# OUT=results/perf_dec7, MARKER= to skip the wait); oracle rows, ripgrep's K=11 rows, the
# rewrite-back cases (perf_build_rewriteback.sh: sqlparser generic -> dyn, lsm-tree filter
# enum -> dyn), ripgrep interleaved (was: one hyperfine session per workload, results/perf_dec6).
set -u
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples
export BUILD_ROOT=${BUILD_ROOT:-$HOME/hack/verifopt-builds/perf}
OUT=${OUT:-$B/results/perf_dec6}; mkdir -p $OUT
PY="$(nix-build '<nixpkgs>' -A python3 --no-out-link 2>/dev/null)/bin/python3"
INVOCATIONS=${INVOCATIONS:-40} ITERS=${ITERS:-100000000} SEED=${SEED:-7} CORE=${CORE:-3}
SQL_ITERS=${SQL_ITERS:-5000} LSM_ITERS=${LSM_ITERS:-200000}
BOOST=/sys/devices/system/cpu/cpufreq/boost
RUNGS="rung3 rta ander cs1 verifopt"
ROWS="plain $(for r in $RUNGS; do echo -n "${r}_k1 "; done)oracle_k1 plain_canon $(for k in 2 3 4; do for r in $RUNGS oracle; do echo -n "${r}_k${k}_canon "; done; done)"
RG_ROWS="$ROWS $(for r in $RUNGS oracle; do echo -n "${r}_k11_canon "; done)"
RB_ROWS="plain plain_canon $(for r in $RUNGS; do echo -n "${r}_k1 "; done)oracle_k1 $(for k in 2 3 4; do for r in $RUNGS oracle; do echo -n "${r}_k${k}_canon "; done; done)"
# profiles: fat LTO, + vtable elim, + VFE (patched) + vtable elim, + VFE (patched) (Dec 7)
CFGS="lto lto_elim lto_vfe_elim lto_vfe"
# PROGS: the programs to check and time (Dec 7: twovariant / visitor on another night)
PROGS=${PROGS:-twovariant visitor sqlparser lsmtree ripgrep}
want() { [[ " $PROGS " == *" $1 "* ]]; }
MARKER=${MARKER-PERF-BUILD-ALL-DONE}
[ -z "$MARKER" ] || until grep -q "$MARKER" $BUILD_ROOT/driver.log 2>/dev/null; do sleep 60; done
echo "== checks $(date +%T)"
want twovariant && CONFIGS="$CFGS" ROWS="$ROWS" bash $B/bench_matrix.sh check twovariant-ex bench_twovariant > $OUT/check_twovariant.log 2>&1
want visitor && CONFIGS="$CFGS" ROWS="$ROWS" APP=visitor-use bash $B/bench_matrix.sh check visitor-ex/visitor-use bench_visitor > $OUT/check_visitor.log 2>&1
want ripgrep && CONFIGS="$CFGS" ROWS="$RG_ROWS" bash $B/rg_matrix.sh check > $OUT/check_ripgrep.log 2>&1
want sqlparser && CHECK_ITERS=23 CONFIGS="$CFGS" ROWS="$RB_ROWS" APP=sqlparser-dyn \
  bash $B/bench_matrix.sh check $E/sqlparser-bench/sqlparser-dyn bench_sqlparser > $OUT/check_sqlparser.log 2>&1
want lsmtree && CHECK_ITERS=2000 CONFIGS="$CFGS" ROWS="$RB_ROWS" APP=lsmtree-filter-dyn \
  bash $B/bench_matrix.sh check $E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree > $OUT/check_lsmtree.log 2>&1
# The rewrite-back baselines (generic / enum) against the dyn plain build: same checksums.
for pair in "sqlparser sqlparser-generic sqlparser-dyn bench_sqlparser 23" "lsmtree lsmtree-filter-enum lsmtree-filter-dyn bench_lsmtree 2000"; do
  set -- $pair; want $1 || continue; shift
  for cfg in $CFGS; do
    a=$BUILD_ROOT/$1/$cfg/plain/target/x86_64-unknown-linux-gnu/release/$3
    b=$BUILD_ROOT/$2/$cfg/plain/target/x86_64-unknown-linux-gnu/release/$3
    for wl in $($b --list); do
      [ "$($a $wl $4 $SEED | cut -d, -f4)" = "$($b $wl $4 $SEED | cut -d, -f4)" ] \
        && echo "$cfg $1 = $2 $wl" || echo "$cfg $1 != $2 $wl MISMATCH"
    done
  done
done > $OUT/check_baselines.log 2>&1
grep MISMATCH $OUT/check_baselines.log
echo "== dedupe $(date +%T)"
$PY -I $B/perf_dedupe.py $BUILD_ROOT $OUT/manifest.csv $OUT | tee $OUT/dedupe.log
# timing preconditions (as bench_matrix.sh / rg_matrix.sh)
[ "$(cat $BOOST)" = 0 ] || { echo "boost is on: not timing"; exit 1; }
exec 9>"$B/results/.timing.lock"; flock 9
while pgrep -x 'rustc|verifopt|cargo-verifopt' >/dev/null; do sleep 30; done
{ echo "started $(date -Is)"; echo "boost $(cat $BOOST)"; echo "governor $(cat /sys/devices/system/cpu/cpu$CORE/cpufreq/scaling_governor)"
  echo "core $CORE invocations $INVOCATIONS iters $ITERS sql_iters $SQL_ITERS lsm_iters $LSM_ITERS seed $SEED"; echo "programs $PROGS"; } > $OUT/meta
# distinct binaries per program: rep,binary
reps() { $PY -I -c "
import csv,sys
for r in csv.DictReader(open('$OUT/manifest.csv')):
    if r['program']=='$1' and r['rep']==f\"{r['config']}/{r['row']}\": print(r['rep'], r['binary'])"; }
for prog in twovariant visitor sqlparser lsmtree; do
  want $prog || continue
  case $prog in sqlparser) it=$SQL_ITERS ;; lsmtree) it=$LSM_ITERS ;; *) it=$ITERS ;; esac
  echo "== time $prog $(date +%T)"
  csv=$OUT/micro_$prog.csv; echo "rep,workload,iters,ns_per_dispatch,checksum" > $csv
  plan=$(mktemp)
  reps $prog | while read -r rep b; do for wl in $($b --list); do for _ in $(seq $INVOCATIONS); do echo "$rep $b $wl"; done; done; done | shuf > $plan
  n=0; total=$(wc -l < $plan)
  while read -r rep b wl; do
    echo "$rep,$(taskset -c $CORE $b $wl $it $SEED)" >> $csv
    n=$((n+1)); [ $((n % 500)) = 0 ] && echo "$prog $n / $total $(date +%T)"
    [ $((n % 100)) = 0 ] && [ "$(cat $BOOST)" != 0 ] && { echo "boost came back on: stopping" | tee -a $OUT/meta; exit 1; }
  done < $plan
  rm -f $plan
done
if want ripgrep; then
echo "== time ripgrep $(date +%T)"
. $B/rg_workloads.sh
reps ripgrep | tr ' ' '\t' > $OUT/rg_reps.tsv
F=$RG_CORPUS C=$RG_WALK
{ # name, pin, rg args (tab-separated)
  printf '%s\t' ident 1 -j1 -c '\w+_\w+\(' $F; echo
  printf '%s\t' camel 1 -j1 -c '[A-Z][a-z]+[A-Z][a-z]+' $F; echo
  printf '%s\t' alt_ci 1 -j1 -c -i 'unwrap|expect|panic|todo|unimplemented' $F; echo
  printf '%s\t' words 1 -j1 -n -w -e fn -e impl -e struct -e enum -e trait $F; echo
  printf '%s\t' context 1 -j1 -C2 'fn new' $F; echo
  printf '%s\t' replace 1 -j1 -r X 'let mut' $F; echo
  printf '%s\t' json1 1 -j1 --json 'unsafe' $F; echo
  printf '%s\t' invert 1 -j1 -c -v 'e' $F; echo
  printf '%s\t' unicode 1 -j1 -c '\p{Lu}\p{Ll}+\s+\p{Ll}+' $F; echo
  printf '%s\t' regex 1 -j1 -n 'fn \w+\(' $C; echo
  printf '%s\t' icount 1 -j1 -i -c unsafe $C; echo
  printf '%s\t' files 1 -j1 --files $C; echo
  # Linux 6.6 (Dec 7): C searches over kernel/ mm/ fs/, walks over the release tree
  printf '%s\t' lx_ident 1 -j1 -c '\w+_\w+\(' $RG_LINUX_CORPUS; echo
  printf '%s\t' lx_struct 1 -j1 -c 'struct \w+ \{' $RG_LINUX_CORPUS; echo
  printf '%s\t' lx_alt_ci 1 -j1 -c -i 'kmalloc|kfree|spin_lock|mutex_lock|printk' $RG_LINUX_CORPUS; echo
  printf '%s\t' lx_words 1 -j1 -n -w -e static -e return -e struct -e goto $RG_LINUX_CORPUS; echo
  printf '%s\t' lx_regex 1 -j1 -n 'static \w+ \w+\(' $RG_LINUX_WALK; echo
  printf '%s\t' lx_icount 1 -j1 -i -c error $RG_LINUX_WALK; echo
  printf '%s\t' lx_files 1 -j1 --files $RG_LINUX_WALK; echo
} | sed 's/\t$//' > $OUT/rg_workloads.tsv
CORE=$CORE SEED=$SEED $PY -I $B/rg_interleaved.py $OUT/rg_reps.tsv $OUT/rg_workloads.tsv $OUT/rg_times.csv || exit 1
fi
echo "finished $(date -Is) boost $(cat $BOOST)" >> $OUT/meta
$PY -I $B/perf_summary.py $OUT > $OUT/summary.txt
echo PERF-TIME-DONE
