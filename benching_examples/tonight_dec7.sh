#!/usr/bin/env bash
# Dec 7 night: analysis-overhead builds (overhead_build.sh, serial), then timing of the rewrite-back
# cases and ripgrep on the perf_cc matrix (twovariant / visitor on another night: PROGS).
# Timing waits for CPU boost to be off (echo 0 | sudo tee /sys/devices/system/cpu/cpufreq/boost).
# Run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples P=$HOME/hack/verifopt-builds/perf_cc
# the day's builds first (perf_build_rewriteback.sh, perf_build_vfe_oracle.sh, ripgrep's Linux oracle,
# perf_build_sql_split.sh)
until grep -q RB-ALL-DONE $P/rb_rewriteback.log && grep -q VO-ALL-DONE $P/vo.log \
  && grep -q -E "RG-ORACLE-LX-DONE|no oracle store" $P/rg_oracle_lx.log && grep -q SQL-SPLIT-ALL-DONE $P/sql_split.log; do sleep 60; done 2>/dev/null
# perf_build_rewriteback.sh's cap stops only bench_matrix.sh: an over-time sqlparser analysis
# would keep running
pkill -f "$P/sqlparser-dyn/lto/verifopt_k1/target"
mkdir -p $HOME/hack/verifopt-builds/overhead
bash $B/overhead_build.sh > $HOME/hack/verifopt-builds/overhead/overhead.log 2>&1
echo "overhead done $(date -Is)"
until [ "$(cat /sys/devices/system/cpu/cpufreq/boost)" = 0 ]; do sleep 60; done
BUILD_ROOT=$HOME/hack/verifopt-builds/perf_cc OUT=$B/results/perf_dec7 MARKER= PROGS="sqlparser lsmtree ripgrep" \
  bash $B/perf_time.sh > $B/results/perf_dec7.log 2>&1
echo "timing done $(date -Is)"
