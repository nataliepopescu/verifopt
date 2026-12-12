#!/usr/bin/env bash
# app.sh APP PORT: the whole pipeline for one app - instrumented build, workload under the
# recorder (+ resolve.py), RTA analysis build. Each step's one-line result -> LOG/APP.log.
P=$(cd "$(dirname "$0")" && pwd)
app=$1 port=$2 L=$HOME/hack/verifopt-builds/vortex/logs
mkdir -p "$L"
B=$HOME/hack/verifopt-builds/vortex/$app
{
  echo "== $app start $(date -Is)"
  [ -n "${SKIP_INSTR:-}" ] || "$P/b.sh" "$app" instr 2>&1 | tail -n 3
  [ "$app" = bear ] && [ -x "$B/instr/$app" ] && nix-shell "$P/shell.nix" --run "bash $P/bear_support.sh" 2>&1 | tail -n 4
  if [ -x "$B/instr/$app" ]; then
    systemd-run --user --scope -q -p MemoryMax=20G -p MemorySwapMax=0 \
      nix-shell "$P/shell.nix" --run "bash $P/run_wl.sh $app $port" 2>&1 | tail -n 5
  fi
  [ -n "${SKIP_RTA:-}" ] || "$P/b.sh" "$app" rta 2>&1 | tail -n 3
  echo "== $app end $(date -Is)"
} >>"$L/$app.log" 2>&1
