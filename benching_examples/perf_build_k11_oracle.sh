#!/usr/bin/env bash
# Performance matrix additions (Dec 7), same BUILD_ROOT / plugin / stores as perf_build.sh:
# - ripgrep <rung>_k11_canon for every rung, rewrite-only from the <rung>_k9 seeds (K=11 covers
#   regex-automata's Strategy sites: 21 sites bounded at exactly 11 compiled instances);
# - oracle rows (rung 6p, frequency-ordered rewrite from the Nov 28 oracle stores, built under
#   lto; their crate ids match the perf builds', and the VFE / elim flags don't change them) for
#   all three programs: oracle_k1, oracle_k{2,3,4}_canon, and for ripgrep oracle_k11_canon.
# ONLY=ripgrep: just the ripgrep chains (Dec 7: they were restarted at K=11 after a K=12 start).
# Five chains in parallel; run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples
export BUILD_ROOT=$HOME/hack/verifopt-builds/perf PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
RUNGS="rung3 rta ander cs1 verifopt"
OROWS="oracle_k1 oracle_k2_canon oracle_k3_canon oracle_k4_canon"
RG_ROWS="$(for r in $RUNGS; do echo -n "${r}_k11_canon "; done)$OROWS oracle_k11_canon"
O=$HOME/hack/verifopt-builds
if [ "${ONLY:-}" != ripgrep ]; then
(
  ORACLE_STORE=$O/twovariant-ex/lto/oracle/store CONFIGS="lto lto_elim lto_vfe_elim" ROWS="$OROWS" \
    bash $B/bench_matrix.sh build twovariant-ex bench_twovariant
  echo PERF-K11-DONE twovariant
) > $BUILD_ROOT/build_oracle_twovariant.log 2>&1 &
(
  ORACLE_STORE=$O/visitor-use/lto/oracle/store CONFIGS="lto lto_elim lto_vfe_elim" ROWS="$OROWS" APP=visitor-use \
    bash $B/bench_matrix.sh build visitor-ex/visitor-use bench_visitor
  echo PERF-K11-DONE visitor
) > $BUILD_ROOT/build_oracle_visitor.log 2>&1 &
fi
for cfg in lto lto_elim lto_vfe_elim; do
  (
    ORACLE_STORE=$O/ripgrep/lto/oracle/store CONFIGS=$cfg K_FROM=9 ROWS="$RG_ROWS" APP=ripgrep \
      bash $B/bench_matrix.sh build $HOME/hack/verifopt-examples/ripgrep rg
    echo PERF-K11-DONE ripgrep $cfg
  ) > $BUILD_ROOT/build_k11_ripgrep_$cfg.log 2>&1 &
done
wait
echo PERF-K11-ALL-DONE
