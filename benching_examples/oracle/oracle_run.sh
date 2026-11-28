#!/usr/bin/env bash
# Runs one workload of an instrumented (VERIFOPT_INSTRUMENT=1) binary under
# gdb and, when the process exits, saves the oracle recorder's table
# (core::verifopt_oracle: VERIFOPT_ORACLE_TABLE, VERIFOPT_ORACLE_OVERFLOW)
# with the binary's load address, as JSON: {binary, base, overflow, entries:
# [[site, count, target], ...]} (targets are runtime addresses; resolve.py
# subtracts base). stdin, stdout and stderr pass through to the program, and
# its exit status is returned, so it can stand in for the binary in a harness.
#
# Usage: oracle_run.sh OUT_DIR BIN [ARGS...]
#   one dump per run: OUT_DIR/<bin name>-<timestamp>-<pid>.json
set -u
out_dir=$1; bin=$(realpath "$2"); shift 2
mkdir -p "$out_dir"
here=$(cd "$(dirname "$0")" && pwd)
GDB=${GDB:-$(nix-build '<nixpkgs>' -A gdb --no-out-link 2>/dev/null)/bin/gdb}
# The recorder's statics, by their (mangled) names in the binary.
NM=${NM:-$HOME/.rustup/toolchains/rust-mono-rewrite/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-nm}
nm_out=$("$NM" -S --defined-only "$bin" 2>/dev/null)
table=$(awk '/VERIFOPT_ORACLE_TABLE/ {print $1; exit}' <<< "$nm_out")
table_size=$(awk '/VERIFOPT_ORACLE_TABLE/ {print $2; exit}' <<< "$nm_out")
overflow=$(awk '/VERIFOPT_ORACLE_OVERFLOW/ {print $1; exit}' <<< "$nm_out")
if [ -z "$table" ]; then
  echo "oracle_run.sh: $bin has no VERIFOPT_ORACLE_TABLE (not an instrumented build?)" >&2
  exit 2
fi
dump="$out_dir/$(basename "$bin")-$(date +%s%N)-$$.json"
args=""
for a in "$@"; do args+=" $(printf '%q' "$a")"; done
# gdb's own environment must not carry the toolchain's library path.
env -u LD_LIBRARY_PATH -u NIX_LD_LIBRARY_PATH "$GDB" -q -batch -nx \
  -ex "set pagination off" -ex "set confirm off" \
  -ex "set startup-with-shell on" \
  -ex "catch syscall exit_group" \
  -ex "run$args" \
  -ex "python import sys; sys.argv=['dump', '$dump', '$bin', '0x$table', '0x${overflow:-0}', '0x$table_size']" \
  -ex "source $here/oracle_dump.py" \
  -ex "continue" \
  -ex "quit \$_exitcode" "$bin" > /dev/null 2> "$dump.gdb.log"
rc=$?
[ -s "$dump" ] || { echo "oracle_run.sh: no table dumped (see $dump.gdb.log)" >&2; }
exit $rc
