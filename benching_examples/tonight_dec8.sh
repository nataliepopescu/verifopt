#!/usr/bin/env bash
# Dec 8 night: ripgrep. All four profiles (fat LTO, + vtable elim, + VFE patched, + VFE patched
# + elim), rungs plain / CI / RTA / rupta Andersen / rupta call-site k=1 / FSA / oracle, K = 1,
# canonical K = 2, 3, 4 and 11; timed on the Rust and Linux 6.6 corpora (rg_workloads.sh: 19
# timed workloads, -j1 pinned, interleaved - perf_time.sh). Builds in perf_cc (compiler with
# canonical candidate copies, plugin /tmp/vo_fix as the rest of the matrix):
#   1. the missing rewrite-only rows (stores: the Dec 5 K=1 analyses via the <rung>_k9 seeds for
#      K <= 4, the Dec 7 K=11 analyses under lto for K=11) and every oracle row again from the
#      oracle with the Linux workloads (oracle_lx store); 3 chains, 12 GB each;
#   2. analysis overhead: overhead_build.sh APPS=ripgrep (serial, fat LTO, K=1; 45 GB);
#   3. checks + timing: perf_time.sh PROGS=ripgrep -> results/perf_dec8_rg (CPU boost off).
# Run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples O=$HOME/hack/verifopt-builds
export BUILD_ROOT=$O/perf_cc PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
T=x86_64-unknown-linux-gnu L=$BUILD_ROOT/n8
scope() { local m=$1; shift; systemd-run --user --scope -q -p MemoryMax=$m -p MemorySwapMax=0 "$@"; }
RUNGS="rung3 rta ander cs1 verifopt"
missing() { local cfg=$1 r; shift
  for r in "$@"; do [ -x $BUILD_ROOT/ripgrep/$cfg/$r/target/$T/release/rg ] || echo -n "$r "; done; }
KROWS="plain plain_canon $(for r in $RUNGS; do echo -n "${r}_k1 "; done)$(for k in 2 3 4; do for r in $RUNGS; do echo -n "${r}_k${k}_canon "; done; done)"
K11="$(for r in $RUNGS; do echo -n "${r}_k11_canon "; done)"
OR="oracle_k1 oracle_k2_canon oracle_k3_canon oracle_k4_canon oracle_k11_canon"
build() {  # CFG...
  for cfg in "$@"; do
    [ -d $BUILD_ROOT/ripgrep/$cfg/rung3_k9 ] || for r in $RUNGS; do mkdir -p $BUILD_ROOT/ripgrep/$cfg/${r}_k9/results
      cp $BUILD_ROOT/ripgrep/lto/${r}_k9/results/verifopt_store.json $BUILD_ROOT/ripgrep/$cfg/${r}_k9/results/; done
    rows=$(missing $cfg $KROWS)
    [ -n "$rows" ] && CONFIGS=$cfg K_FROM=9 APP=ripgrep ROWS="$rows" bash $B/bench_matrix.sh build $E/ripgrep rg
    rows=$(missing $cfg $K11)
    [ -n "$rows" ] && CONFIGS=$cfg STORE_FROM=lto APP=ripgrep ROWS="$rows" bash $B/bench_matrix.sh build $E/ripgrep rg
    ORACLE_STORE=$O/oracle_lx/ripgrep/lto/oracle/store CONFIGS=$cfg APP=ripgrep ROWS="$OR" \
      bash $B/bench_matrix.sh build $E/ripgrep rg
  done; }
echo "phase 1 $(date -Is)"
for pair in "lto lto_elim" "lto_vfe" "lto_vfe_elim"; do
  ( scope 12G bash -c "$(declare -f missing build); $(declare -p B E O T RUNGS KROWS K11 OR BUILD_ROOT PLUGIN_ROOT PRUNE); build $pair" ) \
    > ${L}_${pair// /_}.log 2>&1 &
done
wait
grep -h "rc=" ${L}_*.log | grep -v "rc=0"
echo "phase 2 (overhead) $(date -Is)"
mkdir -p $O/overhead
APPS=ripgrep scope 45G bash $B/overhead_build.sh > $O/overhead/overhead_rg.log 2>&1
echo "phase 3 (timing) $(date -Is)"
until [ "$(cat /sys/devices/system/cpu/cpufreq/boost)" = 0 ]; do sleep 60; done
MARKER= OUT=$B/results/perf_dec8_rg PROGS=ripgrep bash $B/perf_time.sh > $B/results/perf_dec8_rg.log 2>&1
echo "done $(date -Is)"
