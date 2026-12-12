#!/usr/bin/env bash
# atuin_support.sh - the sync server for atuin's workload (examples 4-6: register/login/sync
# against a local server, rule U). Since 18.1x `atuin server start` runs a separate
# `atuin-server` executable from PATH (Gentoo builds it with USE=server); this builds it plainly
# (nightly-2026-11-18: atuin needs rustc >= 1.95; it is a helper, not the program under study)
# into ~/hack/verifopt-builds/vortex/atuin/support/bin, which run_wl.sh puts on PATH.
set -eu
B=$HOME/hack/verifopt-builds/vortex/atuin
SRC=$HOME/hack/verifopt-examples/vortex-apps/atuin/src
export PATH="$HOME/.rustup/toolchains/nightly-2026-11-18-x86_64-unknown-linux-gnu/bin:$PATH"
cd "$SRC"
cargo build --release --target-dir "$B/support/target" --bin atuin-server >"$B/support.log" 2>&1
mkdir -p "$B/support/bin"; cp "$B/support/target/release/atuin-server" "$B/support/bin/"
rm -rf "$B/support/target"
ls -l "$B/support/bin"
