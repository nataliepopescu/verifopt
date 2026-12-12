#!/usr/bin/env bash
# b.sh APP MODE: build.sh under a 20 GB memory cap, inside shell.nix
P=$(cd "$(dirname "$0")" && pwd)
exec systemd-run --user --scope -q -p MemoryMax=20G -p MemorySwapMax=0 \
  nix-shell "$P/shell.nix" --run "bash $P/build.sh $1 $2"
