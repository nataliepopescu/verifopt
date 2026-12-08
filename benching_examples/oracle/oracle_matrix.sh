#!/usr/bin/env bash
# Performance oracle (rung 6p) for one program and build config: the
# instrumented build, the workloads under the recorder, and the oracle store.
# The oracle rewrite builds themselves are bench_matrix.sh rows
# (oracle_k1_canon, oracle_k4_canon), which read the store from here.
#
# Usage: oracle_matrix.sh PROGRAM CONFIG
#   PROGRAM: twovariant | visitor | ripgrep | sqlparser | lsmtree; CONFIG: default | lto
#   (sqlparser, lsmtree: the dyn builds of the rewrite-back cases, Dec 7)
#   writes BUILD_ROOT/<app>/<config>/oracle/{instr/target, instr/results,
#   dumps, store} (app: twovariant-ex, visitor-use, ripgrep - bench_matrix's
#   names). Env: BUILD_ROOT (required), PLUGIN_ROOT (default /tmp/vo_or).
#
# Instrumented builds turn LLVM's function merging off
# (-Zmerge-functions=disabled), so a recorded address names one instance; the
# flag doesn't change crate ids (checked: the store's keys must match the
# rewrite builds'). Workloads (the union of observed targets is the oracle):
#   twovariant / visitor: every workload at the timed seed 7, the random ones
#     also at seeds 1-3;
#   ripgrep: the 12 timed searches + rg_cmp.sh's 22 commands (rg_workloads.sh);
#     the error-path sites in oracle/rg_exclude.tsv are left out (--canonical
#     leaves `std::error::Error` default methods unemitted at K=4: link error).
set -u
prog=$1 cfg=$2
HERE=$(cd "$(dirname "$0")" && pwd); B=$(dirname "$HERE")
: "${BUILD_ROOT:?BUILD_ROOT not set}"
T=x86_64-unknown-linux-gnu
TC=$HOME/.rustup/toolchains/rust-mono-rewrite
export PATH="$TC/bin:${PLUGIN_ROOT:-/tmp/vo_or}/bin:$HOME/.rustup/toolchains/nightly-2026-01-13-x86_64-unknown-linux-gnu/bin:$HOME/.cargo/bin:$PATH"
export LD_LIBRARY_PATH="$TC/lib:${LD_LIBRARY_PATH:-}"
export VERIFOPT_BUILD_STD=1 VERIFOPT_LOG=monomorph=warn
command -v python3 >/dev/null || export PATH="$(nix-build "<nixpkgs>" -A python3 --no-out-link 2>/dev/null)/bin:$PATH"
case $prog in
  twovariant) ex=$B/twovariant-ex app=twovariant-ex bin=bench_twovariant ;;
  visitor) ex=$B/visitor-ex/visitor-use app=visitor-use bin=bench_visitor ;;
  ripgrep) ex=$HOME/hack/verifopt-examples/ripgrep app=ripgrep bin=rg ;;
  sqlparser) ex=$HOME/hack/verifopt-examples/sqlparser-bench/sqlparser-dyn app=sqlparser-dyn bin=bench_sqlparser ;;
  lsmtree) ex=$HOME/hack/verifopt-examples/lsmtree-bench/lsmtree-filter-dyn app=lsmtree-filter-dyn bin=bench_lsmtree ;;
  *) echo "unknown program $prog"; exit 2 ;;
esac
case $cfg in
  default) flags="" lto=false ;;
  lto) flags="-C lto=fat" lto=fat ;;
  *) echo "unknown config $cfg"; exit 2 ;;
esac
O=$BUILD_ROOT/$app/$cfg/oracle
rm -rf "$O"; mkdir -p "$O/instr/results"
(cd "$ex" && CARGO_PROFILE_RELEASE_LTO=$lto RUSTFLAGS="$flags -Zmerge-functions=disabled" VERIFOPT_INSTRUMENT=1 \
  VERIFOPT_STORE_DIR=$O/instr/results cargo verifopt --release --target-dir "$O/instr/target" --target $T \
  --bin $bin --skip-analysis --skip-rewrite --canonical) > "$O/instr/build.log" 2>&1
rc=$?
R=$O/instr/target/$T/release/$bin
[ -x "$R" ] || { echo "$prog $cfg: instrumented build failed (rc=$rc, $O/instr/build.log)"; exit 1; }
echo "$prog $cfg: instrumented rc=$rc, $(cat "$O"/instr/results/oracle_sites/*.tsv | wc -l) site copies, crate id $(ls "$O/instr/results/instance_manifests" | grep "^${bin}-" | head -1)"
D=$O/dumps
case $prog in
  twovariant|visitor)
    for wl in $("$R" --list); do
      for s in 7 $(case $wl in *rand*) echo 1 2 3 ;; esac); do
        "$HERE/oracle_run.sh" "$D" "$R" "$wl" 100000000 $s > /dev/null 2>&1
      done
    done ;;
  ripgrep)
    . "$B/rg_workloads.sh"
    rgw "$HERE/oracle_run.sh" "$D" "$R" > /dev/null 2>&1
    export ORACLE_EXCLUDE_FILE=$HERE/rg_exclude.tsv ;;
  # every workload at the timed seed 7, sqlparser's (seeded corpus) also at seeds 1-3; lsmtree's
  # data is generated for seed 7 only (lsmtree-bench/data_filter/seed7)
  sqlparser)
    for wl in $("$R" --list); do for s in 7 1 2 3; do
      "$HERE/oracle_run.sh" "$D" "$R" "$wl" 200 $s > /dev/null 2>&1
    done; done ;;
  lsmtree)
    for wl in $("$R" --list); do
      "$HERE/oracle_run.sh" "$D" "$R" "$wl" 20000 7 > /dev/null 2>&1
    done ;;
esac
echo "$prog $cfg: $(ls "$D" | wc -l) dumps"
python3 "$HERE/resolve.py" "$O/instr/results" "$R" "$O/store" "$D"/*.json | sed "s/^/$prog $cfg: /"
# keep the binary and the results; drop the rest of the instrumented target dir
mv "$R" "$O/instr/$bin" && rm -rf "$O/instr/target" && mkdir -p "$(dirname "$R")" && mv "$O/instr/$bin" "$R"
