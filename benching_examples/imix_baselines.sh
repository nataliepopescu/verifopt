# imix: analysis rungs x K (sizes only, no hardware). Run inside tock's shell-local.nix.
# Usage: [PLUGIN_ROOT=..] imix_baselines.sh ROW...
# ROW = plain | rung3_kK | verifopt_kK | voco_kK | vofb_kK | rta_kK | rtax_kK | ander_kK | cs1_kK, optionally + _roots.
# environment: the fork toolchain first on PATH, its lib on LD_LIBRARY_PATH, S=llvm-size
export PATH="$HOME/.rustup/toolchains/rust-mono-rewrite/bin:$HOME/.rustup/toolchains/nightly-2026-01-13-x86_64-unknown-linux-gnu/bin:$HOME/.cargo/bin:$PATH"
export LD_LIBRARY_PATH="$HOME/.rustup/toolchains/rust-mono-rewrite/lib:$LD_LIBRARY_PATH"
S=${S:-$HOME/.rustup/toolchains/rust-mono-rewrite/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-size}
export PATH="${PLUGIN_ROOT:-/tmp/vo_time}/bin:$PATH"
OUT=${OUT:-$(dirname "$(readlink -f "$0")")/results/imix/imix_baselines.txt}
I=$HOME/hack/verifopt-examples/tock/boards/imix
cd $I
for row in "$@"; do
  n=bl_$row
  # a _roots suffix: every analysis starts from the shared roots
  base=${row%_roots}; env=()
  [ "$base" != "$row" ] && env=(VERIFOPT_ROOTS=shared)
  k=${base##*_k}
  case $base in
    plain) args=(--skip-analysis --skip-rewrite) ;;
    rung3_k*) env+=(VERIFOPT_CHA_ONLY=1); args=(--max-candidates $k) ;;
    verifopt_k*) args=(--max-candidates $k) ;;
    voco_k*) env+=(VERIFOPT_FALLBACK=cha VERIFOPT_COMPILED_ONLY=1); args=(--max-candidates $k) ;;
    vocha_k*) env+=(VERIFOPT_FALLBACK=cha); args=(--max-candidates $k) ;;
    vofb_k*) env+=(VERIFOPT_FALLBACK=rta); args=(--max-candidates $k) ;;
    rta_k*) env+=(VERIFOPT_RTA=1); args=(--max-candidates $k) ;;
    rtax_k*) env+=(VERIFOPT_RTA=ext); args=(--max-candidates $k) ;;
    ander_k*) env+=(VERIFOPT_RUPTA=ander); args=(--max-candidates $k) ;;
    cs1_k*) env+=(VERIFOPT_RUPTA=cs:1); args=(--max-candidates $k) ;;
  esac
  cargo clean --target-dir ${n}_target >/dev/null 2>&1; rm -rf verifopt_results_${n}_target
  others=$(pgrep -fc "bin/cargo-verifopt verifopt" || true)
  s=$(date +%s)
  env "${env[@]}" VERIFOPT_LOG=monomorph=warn /run/current-system/sw/bin/time -f "maxrss_kb %M" \
    cargo verifopt --release --target-dir ${n}_target "${args[@]}" -- --entry-func main > out_${n}_target 2>&1
  rc=$?
  e=${n}_target/thumbv7em-none-eabi/release/imix
  rss=$(grep maxrss_kb out_${n}_target | tail -1 | awk '{printf "%.1f GB", $2/1048576}')
  edits=$(sort verifopt_results_${n}_target/verifopt_edit_kind_stats.txt 2>/dev/null | sed -E "s/ n=[0-9]+( of=[0-9]+)?//" | uniq -c | awk '{c=$1;$1="";printf "%s%s;",c,$0}')
  echo "imix | $row | rc $rc | others $others | $(( $(date +%s) - s ))s | analysis $(grep -ho 'verifopt: analysis phase [0-9.]*' out_${n}_target | awk '{s+=$4} END {print s+0}')s | $rss | text $($S -A $e 2>/dev/null | awk '/^\.text /{print $2}') | $(grep -h '^Sources:' verifopt_results_${n}_target/stats 2>/dev/null) | $edits | $(grep -h 'verifopt: rupta\|verifopt: RTA (\|verifopt: baseline' out_${n}_target | tr '\n' ' ' | cut -c1-400)" >> $OUT
done
