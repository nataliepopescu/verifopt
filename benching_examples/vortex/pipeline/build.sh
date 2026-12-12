#!/usr/bin/env bash
# build.sh APP MODE - one build of a vortex app (Dec 10), run inside pipeline/shell.nix.
#   MODE instr: the instrumented build (oracle recorder; VERIFOPT_INSTRUMENT=1,
#               -Zmerge-functions=disabled, --skip-analysis --skip-rewrite --canonical)
#   MODE rta:   the RTA analysis build (VERIFOPT_RTA=1, --skip-rewrite); stopped once pass 1
#               is done (the stats / store are written then; pass 2 would only rebuild),
#               or after RTA_LIMIT seconds (default 1800) -> "RTA TIMEOUT". VERIFOPT_EXACT_LIST_MAX:
#               every RTA-complete site's exact instance list goes into the store (not only <= 8).
# Both: the package's own release profile and default features, std built from source
# (VERIFOPT_BUILD_STD=1, --target x86_64-unknown-linux-gnu), --bin APP; one override for both:
# CARGO_PROFILE_RELEASE_STRIP=false (the recorder's table and resolve.py need the symbols).
# Source: ~/hack/verifopt-examples/vortex-apps/APP/src; build dir
# ~/hack/verifopt-builds/vortex/APP/MODE/{target,results,build.log}.
set -u
app=$1 mode=$2
SRC=$HOME/hack/verifopt-examples/vortex-apps/$app/src
O=$HOME/hack/verifopt-builds/vortex/$app/$mode
T=x86_64-unknown-linux-gnu
TC=$HOME/.rustup/toolchains/rust-mono-rewrite
export PATH="$TC/bin:/tmp/vo_fix/bin:$HOME/.rustup/toolchains/nightly-2026-01-13-x86_64-unknown-linux-gnu/bin:$HOME/.cargo/bin:$PATH"
# only the toolchain's libs: the host's nix-ld dir (in LD_LIBRARY_PATH) has an old libssl.so.3 that ld
# picks for libcurl's DT_NEEDED (hurl: undefined SSL_*@OPENSSL_3.x at link time)
export LD_LIBRARY_PATH="$TC/lib"
export VERIFOPT_BUILD_STD=1 VERIFOPT_LOG=monomorph=warn CARGO_PROFILE_RELEASE_STRIP=false
export VERIFOPT_STORE_DIR=$O/results
# 4 rustc jobs: with 8, sq's instrumented build (debug = true) hit the 20 GB cap
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
# panic = "abort" profiles (rustscan, eza, hurl): cargo-verifopt passes a bare -Zbuild-std, which
# doesn't build panic_abort (rustc then loads the sysroot's: duplicate lang items)
export CARGO_UNSTABLE_BUILD_STD=${CARGO_UNSTABLE_BUILD_STD:-std,panic_abort}
# ... and listing panic_abort there (above) builds it but cargo still doesn't pass it to the bin
# crate: the same error. Those apps get panic = "unwind" (a profile override, noted in REPORT.md).
case $app in rustscan|eza|hurl) export CARGO_PROFILE_RELEASE_PANIC=unwind ;; esac
# The cargo bin target, when it isn't the command: bear = a shell script exec'ing bear-driver
# (Gentoo installs scripts/install.sh's layout); rustup = rustup-init under the name rustup (one
# multi-call binary; Gentoo symlinks it), built with the ebuild's features.
cbin=$app feats=(${EXTRA_CARGO_ARGS:-})
case $app in
  bear) cbin=bear-driver ;;
  rustup) cbin=rustup-init feats=(--no-default-features --features no-self-update,curl-backend,reqwest-native-tls)
          export OPENSSL_NO_VENDOR=true ZSTD_SYS_USE_PKG_CONFIG=1 ;;
esac
rm -rf "$O"; mkdir -p "$O/results"
cd "$SRC" || exit 2
start=$(date +%s)
case $mode in
  instr)
    RUSTFLAGS="-Zmerge-functions=disabled" VERIFOPT_INSTRUMENT=1 \
      cargo verifopt --release --target-dir "$O/target" --target $T --bin "$cbin" "${feats[@]}" \
      --skip-analysis --skip-rewrite --canonical >"$O/build.log" 2>&1
    rc=$? ;;
  rta)
    VERIFOPT_RTA=1 VERIFOPT_EXACT_LIST_MAX=100000 setsid cargo verifopt --release --target-dir "$O/target" --target $T --bin "$cbin" "${feats[@]}" \
      --skip-rewrite >"$O/build.log" 2>&1 &
    pid=$!
    limit=${RTA_LIMIT:-1800} rc=running
    while kill -0 $pid 2>/dev/null; do
      sleep 10
      # pass 2 starts with cargo clean ("Removed N files"): pass 1 (analysis, stats) is done
      if grep -q '^ *Removed [0-9]* files' "$O/build.log" 2>/dev/null; then
        kill -- -$pid 2>/dev/null; sleep 2; kill -9 -- -$pid 2>/dev/null; rc="pass1 done"; break
      fi
      # the time limit counts the analysis only: from the bin crate's verifopt start
      if [ -z "${astart:-}" ] && grep -qE -- "--crate-name ${cbin//-/_} .*--crate-type bin" "$O/build.log"; then astart=$(date +%s); fi
      if [ -n "${astart:-}" ] && [ $(( $(date +%s) - astart )) -gt "$limit" ]; then
        kill -- -$pid 2>/dev/null; sleep 2; kill -9 -- -$pid 2>/dev/null; rc="RTA TIMEOUT"; break
      fi
    done
    [ "$rc" = running ] && { wait $pid; rc=$?; } ;;
esac
end=$(date +%s)
bin=$O/target/$T/release/$cbin
echo "$app $mode rc=$rc $((end - start))s binary=$([ -x "$bin" ] && echo yes || echo no) stats=$([ -s "$O/results/stats" ] && echo yes || echo no)" | tee "$O/done"
if [ -x "$bin" ]; then cp "$bin" "$O/$app"; fi
# keep the binary, results, log; drop the target dir (disk)
rm -rf "$O/target"
