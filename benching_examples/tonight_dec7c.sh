#!/usr/bin/env bash
# Dec 7 night, after tonight_dec7b.sh: if it finished by DEADLINE (08:00 Dec 8), twovariant and
# visitor's analysis-overhead builds (serial, MemoryMax 45G), then their timing on the perf_cc
# matrix (already built: 4 profiles, oracle rows) into results/perf_dec7_tv. Otherwise nothing.
# Run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples O=$HOME/hack/verifopt-builds
DEADLINE=${DEADLINE:-2026-12-08T08:00:00}
until grep -q "^done " $B/results/tonight_dec7b.log 2>/dev/null; do
  [ "$(date +%s)" -gt "$(date -d "$DEADLINE" +%s)" ] && { echo "tonight_dec7b.sh not done by $DEADLINE: skipping"; exit 0; }
  sleep 60
done
echo "tonight_dec7b.sh done; overhead $(date -Is)"
APPS="twovariant visitor" systemd-run --user --scope -q -p MemoryMax=45G -p MemorySwapMax=0 \
  bash $B/overhead_build.sh > $O/overhead/overhead_tv.log 2>&1
echo "timing $(date -Is)"
until [ "$(cat /sys/devices/system/cpu/cpufreq/boost)" = 0 ]; do sleep 60; done
BUILD_ROOT=$O/perf_cc MARKER= OUT=$B/results/perf_dec7_tv PROGS="twovariant visitor" \
  bash $B/perf_time.sh > $B/results/perf_dec7_tv.log 2>&1
echo "done $(date -Is)"
