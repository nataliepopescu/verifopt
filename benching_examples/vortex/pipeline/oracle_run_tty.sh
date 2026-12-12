#!/usr/bin/env bash
# oracle_run_tty.sh OUT_DIR BIN [ARGS...] - oracle/oracle_run.sh for the vortex workloads
# (Dec 10): the same recorder dump (OUT_DIR/<bin>-<ns>-<pid>.json, oracle/oracle_dump.py), but
#  - the program keeps the caller's stdin, stdout and stderr (oracle_run.sh sent them to
#    /dev/null and the gdb log, so the workloads' pty rule T didn't hold and logs were empty):
#    gdb's own stdin is /dev/null, its output goes to <dump>.gdb.log, the program's fds are
#    the originals (passed to gdb as fds 3-5, redirected in the `run` command);
#  - signals sent to this script (timeout's SIGINT / SIGTERM, SIGHUP) are forwarded to the
#    program (not to gdb); gdb stops on them, the table is dumped at that stop too and the
#    signal passed on (oracle_drive.py), so rule-L examples leave a dump;
#  - exit status: the program's (128+N if a signal killed it);
#  - the program keeps the caller's LD_LIBRARY_PATH / NIX_LD_LIBRARY_PATH (gdb runs without).
set -u
out_dir=$1; bin=$(realpath "$2"); shift 2
mkdir -p "$out_dir"
here=$(cd "$(dirname "$0")" && pwd); OR=$(cd "$here/../../oracle" && pwd)
GDB=${GDB:-$(command -v gdb)}
NM=${NM:-$HOME/.rustup/toolchains/rust-mono-rewrite/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-nm}
nm_out=$("$NM" -S --defined-only "$bin" 2>/dev/null)
table=$(awk '/VERIFOPT_ORACLE_TABLE/ {print $1; exit}' <<< "$nm_out")
table_size=$(awk '/VERIFOPT_ORACLE_TABLE/ {print $2; exit}' <<< "$nm_out")
overflow=$(awk '/VERIFOPT_ORACLE_OVERFLOW/ {print $1; exit}' <<< "$nm_out")
[ -n "$table" ] || { echo "oracle_run_tty.sh: $bin has no VERIFOPT_ORACLE_TABLE" >&2; exit 2; }
dump="$out_dir/$(basename "$bin")-$(date +%s%N)-$$.json"
args=""
for a in "$@"; do args+=" $(printf '%q' "$a")"; done
exec 6<&0  # stdin, kept (an async command's stdin is /dev/null)
run="$args <&3 >&4 2>&5 3<&- 4>&- 5>&-"
# gdb itself runs without the library path, the program gets the caller's back (rustup's
# downloaded toolchains need the host's nix-ld path, as in the validation runs)
envcmds=()
for v in LD_LIBRARY_PATH NIX_LD_LIBRARY_PATH; do
  [ -n "${!v+x}" ] && envcmds+=(-ex "set environment $v=${!v}")
done
(trap - INT TERM HUP; exec env -u LD_LIBRARY_PATH -u NIX_LD_LIBRARY_PATH "$GDB" -q -batch -nx \
  "${envcmds[@]}" \
  -ex "set pagination off" -ex "set confirm off" -ex "set startup-with-shell on" \
  -ex "handle SIGINT stop print pass" -ex "handle SIGTERM stop print pass" \
  -ex "handle SIGHUP stop print pass" -ex "handle SIGPIPE stop print pass" \
  -ex "catch syscall exit_group" \
  -ex "python vortex_args = ['$dump', '$bin', '0x$table', '0x${overflow:-0}', '0x$table_size']; vortex_dumper = '$OR/oracle_dump.py'; vortex_run = r'''$run'''" \
  -ex "source $here/oracle_drive.py" \
  "$bin" 3<&6 4>&1 5>&2 6<&- </dev/null >"$dump.gdb.log" 2>&1) &
gdb_pid=$!
# a signal for the program (timeout's) goes to the program, not to gdb: gdb sees it as the
# inferior's signal stop, dumps, and passes it on (oracle_drive.py)
fwd() { local c; for c in $(pgrep -P "$gdb_pid"); do kill -s "$1" "$c" 2>/dev/null; done; }
trap 'fwd INT' INT; trap 'fwd TERM' TERM; trap 'fwd HUP' HUP
while :; do wait "$gdb_pid"; rc=$?; kill -0 "$gdb_pid" 2>/dev/null || break; done
[ -s "$dump" ] || echo "oracle_run_tty.sh: no table dumped (see $dump.gdb.log)" >&2
[ -s "$dump" ] && [ -z "${KEEP_GDB_LOG:-}" ] && rm -f "$dump.gdb.log"
exit $rc
