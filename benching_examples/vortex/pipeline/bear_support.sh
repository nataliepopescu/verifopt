#!/usr/bin/env bash
# bear_support.sh - bear's install tree for the workload (scripts/install.sh's layout, as Gentoo
# installs it): ROOT/bin/bear (the instrumented bear-driver), ROOT/bin/bear-wrapper and
# ROOT/lib/libexec.so (the interception helpers bear-driver finds next to itself; a plain
# release build with the nightly toolchain - they aren't the program under study).
# ROOT = ~/hack/verifopt-builds/vortex/bear/install. Run inside shell.nix after build.sh bear instr.
set -eu
B=$HOME/hack/verifopt-builds/vortex/bear
SRC=$HOME/hack/verifopt-examples/vortex-apps/bear/src
export PATH="$HOME/.rustup/toolchains/nightly-2026-01-13-x86_64-unknown-linux-gnu/bin:$PATH"
cd "$SRC"
cargo build --release --target-dir "$B/support/target" -p bear-wrapper -p intercept-preload >"$B/support.log" 2>&1
R=$B/install; rm -rf "$R"; mkdir -p "$R/bin" "$R/lib"
cp "$B/instr/bear" "$R/bin/bear"
cp "$B/support/target/release/bear-wrapper" "$R/bin/"
cp "$B/support/target/release/libexec.so" "$R/lib/"
rm -rf "$B/support/target"
ls -l "$R/bin" "$R/lib"
