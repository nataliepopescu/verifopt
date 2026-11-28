#!/usr/bin/env bash
# Oracle builds of one program (the performance oracle, rung 6p): rewrite-only
# builds from an oracle store (resolve.py), one per K, --canonical, std built
# from source. Each gets a copy of the store in its own results dir
# (<store dir>.k<K>), so dumps and edit kinds don't mix.
#
# Usage: oracle_build.sh EXAMPLE_DIR BIN STORE_DIR TARGET_PREFIX K...
#   builds EXAMPLE_DIR/<TARGET_PREFIX>k<K>_target; run inside the examples'
#   nix-shell (for rustup). Env: PLUGIN_ROOT (default /tmp/vo_or); profile
#   settings (CARGO_PROFILE_RELEASE_LTO, RUSTFLAGS) pass through.
set -u
dir=$1 bin=$2 store=$(realpath "$3") pre=$4; shift 4
TC=$HOME/.rustup/toolchains/rust-mono-rewrite
export PATH="$TC/bin:${PLUGIN_ROOT:-/tmp/vo_or}/bin:$HOME/.rustup/toolchains/nightly-2026-01-13-x86_64-unknown-linux-gnu/bin:$HOME/.cargo/bin:$PATH"
export LD_LIBRARY_PATH="$TC/lib:${LD_LIBRARY_PATH:-}"
export VERIFOPT_BUILD_STD=1 VERIFOPT_LOG=monomorph=warn
cd "$dir"
for k in "$@"; do
  d=${pre}k${k}_target; res=$store.k$k
  rm -rf "$d" "$res"; mkdir -p "$res"; cp "$store/verifopt_store.json" "$res/"
  VERIFOPT_STORE_DIR=$res cargo verifopt --release --target-dir "$d" --target x86_64-unknown-linux-gnu \
    --bin "$bin" --skip-analysis --max-candidates "$k" --canonical > "$res/build.log" 2>&1
  rc=$?
  [ -x "$d/x86_64-unknown-linux-gnu/release/$bin" ] || { rc="$rc, NO BINARY (see $res/build.log)"; }
  echo "$bin k$k rc=$rc $(sort "$res/verifopt_edit_kind_stats.txt" 2>/dev/null | sed -E 's/ n=[0-9]+//' | uniq -c | awk '{c=$1;$1="";printf "%s%s;",c,$0}')"
done
