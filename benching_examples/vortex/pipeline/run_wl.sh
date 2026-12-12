#!/usr/bin/env bash
# run_wl.sh APP PORT - the app's tldr workload under the oracle recorder (Dec 10), inside
# pipeline/shell.nix: workloads/run_app.sh with BIN = the instrumented binary and
# WRAP = pipeline/oracle_run_tty.sh DUMPS (one table dump per process the workload starts), then
# oracle/resolve.py -> ORACLE/oracle_sites.tsv.  PORT: this app's local HTTP server port
# (apps run concurrently).  Layout: ~/hack/verifopt-builds/vortex/APP/{instr,dumps,oracle},
# WORK = ~/hack/verifopt-builds/vortex/work (fixtures.sh ran there).
set -u
app=$1 port=${2:-18080}
P=$(cd "$(dirname "$0")" && pwd); V=$(dirname "$P"); OR=$(dirname "$V")/oracle
B=$HOME/hack/verifopt-builds/vortex/$app
export WORK=$HOME/hack/verifopt-builds/vortex/work
export BIN=$B/instr/$app VORTEX_HTTP_PORT=$port
# bear: the instrumented bear-driver inside its install tree (bear_support.sh)
[ "$app" = bear ] && BIN=$B/install/bin/bear
# atuin: `atuin server start` runs atuin-server from PATH (atuin_support.sh)
[ "$app" = atuin ] && export PATH=$B/support/bin:$PATH
export GDB=$(command -v gdb)
[ -x "$BIN" ] || { echo "$app: no instrumented binary"; exit 2; }
rm -rf "$B/dumps" "$B/oracle"; mkdir -p "$B/dumps" "$B/oracle"
export WRAP="$P/oracle_run_tty.sh $B/dumps"
start=$(date +%s)
bash "$V/workloads/run_app.sh" "$app" >"$B/oracle/workload.log" 2>&1
cp "$WORK/$app.status" "$B/oracle/status" 2>/dev/null
rm -rf "$B/oracle/logs"; cp -r "$WORK/$app/logs" "$B/oracle/logs" 2>/dev/null
nd=$(ls "$B/dumps"/*.json 2>/dev/null | wc -l)
nogdb=$(grep -c 'no table dumped' "$B/oracle/workload.log")
echo "$app workload $(( $(date +%s) - start ))s, status: $(tr '\n' ' ' <"$B/oracle/status" 2>/dev/null)| dumps $nd, runs without a dump $nogdb"
if [ "$nd" -gt 0 ]; then
  python3 "$OR/resolve.py" "$B/instr/results" "$BIN" "$B/oracle" "$B/dumps"/*.json 2>&1 | sed "s/^/$app resolve: /"
fi
