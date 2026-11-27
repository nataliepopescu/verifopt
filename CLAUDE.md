# verifopt — handoff notes

Compact version (Nov 27 2026). The full history - every run, table, bisection
and decision up to Nov 24 - is in `notes/HANDOFF_ARCHIVE.md` (§ numbers below
match it). Verify against `git log` in each repo before assuming anything here
is applied. `~/hack/verifopt-examples/ripgrep/CLAUDE.md` is a symlink to this
file.

## 0. Standing rules (from the user)

- **Rewrites are unguarded (Nov 6).** The analysis is assumed sound: one
  target -> direct call; a multi-target `pointers` rewrite compares against
  n-1 candidates and calls the last directly. `--guarded`
  (`VERIFOPT_GUARDED`) only on explicit request (comparisons with older
  results). Soundness bugs are fixed in the analysis, not hedged in the
  binary. Results before Nov 6 are guarded unless they say otherwise.
- **No new lossy widening** to buy speed (bounded unions, context-free
  candidates were reverted for this). Lossless ideas are fine.
- **Baselines (RTA, rupta) get no CHA fallback** and no CHAmax override: a
  site they don't reach / can't list completely stays a dyn call. Only
  verifopt falls back; rung 3 is CHAmax by definition.
- **Timing runs need CPU boost off** (`echo 0 | sudo tee
  /sys/devices/system/cpu/cpufreq/boost` - the user runs it); never time
  while builds run; final numbers = serial pass, one build at a time.
- Don't reinstall the plugin while a long analysis runs from that install
  root; each concurrent experiment gets its own `--root` (run scripts kill
  every `verifopt` of their root).
- Commit/push only when asked.

## 1. What verifopt is

Devirtualization for Rust: a whole-program abstract interpretation ("FSA")
finds which concrete functions each `dyn Trait` call can reach; a modified
rustc rewrites those MIR call sites into direct calls.

- **Plugin** — `~/hack/verifopt/monomorph` (repo `nataliepopescu/verifopt`,
  branch `ripgrep`; `main` locally). rustc driver `verifopt` run via the
  `cargo-verifopt` subcommand, on rustc_public / stable MIR. Key files:
  `src/interp.rs`, `constraints.rs`, `convert.rs`, `merge.rs`,
  `stdlib_stubs.rs`, `rewrite.rs` (after_analysis: store, CHAmax, stats),
  `chamax.rs`, `rta.rs`, `missed.rs`, `write_log.rs`, `assumptions.rs`,
  `logger.rs`, `bin/cargo-verifopt.rs`.
- **Compiler fork** — `~/hack/rust` (repo `nataliepopescu/rust`, branch
  `verifopt-monomorph-rewrite-pinned`; vtable-elim work on
  `verifopt-vtable-elim`). Rewrite: `compiler/rustc_codegen_ssa/src/mir/verifopt_rewrite.rs`;
  shared crate `compiler/rustc_verifopt/` (store, shapes, hashing, manifests,
  `canonical`); partitioning hook in `rustc_monomorphize/src/partitioning.rs`;
  LTO vtable shrinking `rustc_llvm/llvm-wrapper/VerifoptVtableShrink.cpp`.
- **rupta port** — `~/hack/rupta-port` (branch `port-fork-nightly`), a path
  dependency of the plugin (RTA + pointer analyses as baselines).
- **Examples**: `~/hack/verifopt-examples/ripgrep`, `.../tock` (branch
  `verifopt`, merged board `boards/imix`), `.../tock-minsize` (minimal
  nRF52840DK boards), `.../tock-dyndefcall`; benches in
  `benching_examples/` (twovariant-ex, visitor-ex, morphic-ex - 15 Morphic
  ports; `bench_matrix.sh`, results in `benching_examples/results/`,
  dashboard datasets). Fixtures: `testing_examples/*`,
  `monomorph/tests/dispatch_examples.rs`, goldens `monomorph/tests/golden/`.

## 2. Build & run

**Compiler** (toolchain `rust-mono-rewrite` -> `build_cp/.../stage2`):

```
cd ~/hack/rust
./x.py build --stage 2 && ./x.py dist rustc-dev --stage 2 && ./cp.sh && rm -rf build_cp && cp -r build/ build_cp
mkdir -p build_cp/x86_64-unknown-linux-gnu/stage2/lib/rustlib/src && \
  ln -sfn ~/hack/rust build_cp/x86_64-unknown-linux-gnu/stage2/lib/rustlib/src/rust   # for build-std
```

`cp.sh` prunes stale builds of compiler-workspace crates only - never prune
others (broke the sysroot once). "multiple candidates for rustc_driver" ->
rerun cp.sh; missing `liblibc-*.rlib` -> `rm -rf build/.../stage2`, rebuild.
After a compiler rebuild, `cargo clean` in monomorph before reinstalling
(stale binaries link the pruned `librustc_driver`).

**Plugin**: `cd ~/hack/verifopt/monomorph && cargo --locked install --path .`
(after every compiler rebuild). Experiments: `cargo install --path . --root
/tmp/vo_x` and put `/tmp/vo_x/bin` first on PATH.

**Environment**: `cargo`/`python3` aren't on the base PATH. Plugin
build/test: `nix-shell ~/hack/rust/shell.nix --run 'export
PATH=$HOME/.cargo/bin:$PATH; …'`; `cargo verifopt` runs:
`~/hack/verifopt-examples/shell.nix`; tock: `nix-shell ../../shell-local.nix`
from `boards/imix`. With `-Zverifopt-*` in RUSTFLAGS put
`~/.rustup/toolchains/rust-mono-rewrite/bin` first on PATH.

**Running** (from the example's dir):

```
cargo clean --target-dir verifopt_target
VERIFOPT_LOG=monomorph=warn RUSTC_LOG=rustc_codegen_ssa::mir::verifopt_rewrite=debug,rustc_monomorphize::partitioning=debug \
  cargo verifopt --release --target-dir verifopt_target --bin rg &> out
```

- Flags: `--skip-analysis` (rewrite-only from an existing store),
  `--skip-rewrite`, `--rewrite-only` (no clean), `--max-candidates N` /
  `VERIFOPT_MAX_CANDIDATES` (default 4), `--guarded` (rule §0),
  `--no-guarded` (only `single exact`), `--canonical` / `VERIFOPT_CANONICAL`
  (one program-wide copy of every target and vtable; needed for correct
  unguarded K>1 `pointers` - see §5). Baseline build: `--target-dir
  plain_target --skip-analysis --skip-rewrite`.
- `VERIFOPT_BUILD_STD=1`: build std from source (pass `--target
  x86_64-unknown-linux-gnu`); output under `<target-dir>/<triple>/release/`.
- Analysis modes: default = core-verifopt (RTA fallback);
  `VERIFOPT_FALLBACK=cha` (pre-Nov-23 analysis); `VERIFOPT_COMPILED_ONLY=1`;
  `VERIFOPT_CHA_ONLY=1` (rung 3); `VERIFOPT_RTA=1|ext`;
  `VERIFOPT_RUPTA=ander|cs|cs:K`; `VERIFOPT_ROOTS=shared|own`;
  `VERIFOPT_EXACT_FROM=chamax|vtables` (VTmax is the default exact bound);
  `VERIFOPT_TRUST_CALLERS=1`; `VERIFOPT_ENTRY_MAIN=1`.
- ripgrep: always `--bin rg` (every analyzed target overwrites the shared
  results).
- Results dir: `verifopt_results/` or `verifopt_results_<target dir>/`
  (`verifopt_store.json`, `stats`, `verifopt_edit_kind_stats.txt`,
  `verifopt_mir_dumps/`, `instance_manifests/`, two-pass marker);
  `VERIFOPT_STORE_DIR` overrides.
- **A store is valid only for its exact build config** (profile, features,
  flags, toolchain, codegen-units -> crate ids); a mismatch silently matches
  nothing (newer stores warn). `-Z` VFE/elim flags don't change ripgrep's
  crate ids.
- **CHAmax needs a clean build** (manifests are written only when a crate is
  compiled) - always `cargo clean --target-dir …` before an analysis.
- Costs (latest known): ripgrep build-std uncapped ~2 h 12 min / ~7 GB
  (Nov 8, `ca70b20`); imix ~65 min, much less with the RTA fallback.

**Diagnostics** (warn level; details in the archive §2): `[verifopt
progress]` (always), `VERIFOPT_CACHE_SIZES=N` (memory; slow),
`VERIFOPT_TIMING=1`, `VERIFOPT_TRACE_DISPATCH=<method>`,
`VERIFOPT_MERGE_STATS=<s>`, `VERIFOPT_CHECK_DROPPED=1|<file>`,
`VERIFOPT_TRACE_DROP=`, `VERIFOPT_KEEP_TEMPORARIES=1`,
`VERIFOPT_TRACE_SCOPE=<name>`, `VERIFOPT_TRACE_STATICS`,
`VERIFOPT_LOOP_PASSES=N` (10), `VERIFOPT_LOOP_PRUNE=log|keep`,
`VERIFOPT_TRACE_ESCAPE=1`, `VERIFOPT_MISSED=1` (+ `_TRACE_MISSED_ARGS`;
`benching_examples/missed_summary.py`), `VERIFOPT_TRACE_RTA_LOOKUP=1`,
`VERIFOPT_SIZE_HISTOGRAM=1`. Widening thresholds (audits only):
`VERIFOPT_MERGE_WIDEN` 50, `_VALUE_WIDEN` 5000, `_WRITE_WIDEN` 50,
`_MEMO_WIDEN` 50, `_MAX_DEPTH` 50, `_LOOP_WIDEN_ROUNDS` 3. Stats files start
with `Plugin: verifopt <commit>[+dirty.<hash>]`; dashboard stamps from
`benching_examples/results/versions.csv`. Visit counts don't compare across
plugin versions - compare wall time. `STACK DESYNC` panics print the last 64
stack ops. Profiling: `perf record -F 49 --call-graph dwarf,16384 -p <pid>
-- sleep 8`; heaptrack via `nix-build '<nixpkgs>' -A heaptrack`.

**Tests**: `cd monomorph && cargo test --test dispatch_examples`
(`BLESS_GOLDEN=1` re-blesses but skips the call-trace check - run once more
without it). Harness uses monomorph's own `cargo-verifopt` (safe during long
runs) and runs with `VERIFOPT_FALLBACK=cha` unless set; core-verifopt calls:
`VERIFOPT_FALLBACK=rta VERIFOPT_TEST_CALLS_ONLY=1`. Known red (cha): 
`memo_widened_reuse`, `raw_ptr_static_write`, `slice_iter_flatten`,
`write_interior_mut`, `write_ref_in_field`.

**Greps**:

```
grep -F '[verifopt skip]' out | sed -E 's/.*crate=([^ ]*) reason=([^ ]*).*/\1 \2/' | sort | uniq -c | sort -rn
grep -F '[fn_op] FAILED' out | sed -E 's/.*\[fn_op\] (FAILED[^,:=]*).*/\1/' | sort | uniq -c
sort verifopt_results_*/verifopt_edit_kind_stats.txt | uniq -c
```

ripgrep output check: `bash rg_cmp.sh PLAIN NEW` in the ripgrep checkout (22
commands; `rg fn core` is unsorted and differs between plain runs too).

## 3. Pipeline (current design)

- **Two passes**: pass 1 builds everything, the final crate's analysis
  writes the store (+ marker); pass 2 cleans and rebuilds with
  `--skip-analysis` so dependency crates get rewritten.
- **Store keys**: (caller DefPathHash, bb, caller instance arg hashes) ->
  targets (fn DefPathHash, Option<arg hashes>); `Store::exact` = targets are
  exact instances. Shapes (`ArgShape`) decode structural hashes.
- **Edit kinds**: `single exact` (bound-proven), `single` (analysis' one
  target), `pointers n=K [exact]` (n-1 compares + direct last call),
  `skipped incomplete <cut|dropped|expanded>` (candidate list isn't exactly
  the target set - left dyn), `skipped too_many_targets`. Guarded-only:
  `pointers … guarded`, `tagged`.
- **Safety checks**: call at the bb is `InstanceKind::Virtual`; each target
  implements the method; targets linkable from the CGU; expanded instances
  must match the call's trait args; recorded args must fit param kinds.
- **Bounds**: CHAmax = compiled instances of CHA candidates (manifests from
  every crate; "incomplete" if a crate lacks one, "n/a" for traits with
  builtin impls - `Fn*`, `Future`, ...). VTmax = CHAmax restricted to
  instances in some vtable (default). Bound == 1 -> `single exact`;
  2..=K -> exact multi-target. Every compiled site gets a decision: sites
  the analysis never reached get CHA candidates, decided by the bound.
- **CHA impl filter** uses `generic_arg_may_unify`, never `==`. `CHA missing
  impl:` in the log = analysis bug.
- **Partitioning hook** adds "caller uses target" edges only for sites the
  rewrite changes (`VERIFOPT_HOOK_ALL_SITES=1` for all); it moves `.text` by
  ~1-2.5 KB on its own - always compare against a hook-only baseline.
- **RTA fallback (default, "core-verifopt")**: extended RTA from the shared
  roots runs first; inside the analysis, empty/CHA-sized sets and unknown
  receiver parts (`Dynamic`, empty values) get RTA's exact instances
  simulated; after it, sites at CHA / not reached / equal to RTA take RTA's
  exact instances, a narrower verifopt set wins, RTA wins where verifopt is
  wider. **Caller completeness**: functions reachable in RTA's graph from a
  walk edge with a gap cause (missed categories 2,3,4,5,7) are incomplete;
  their sites take RTA's set (or union). Assumption: RTA saw every vtable
  creation (signal/interrupt handlers aren't modeled).

### Analysis internals (summary; details archive §3)

- Values: a pointer's value is its pointee's; arrays = union of elements;
  fn items / closures cast to fn pointers stay callable; closures carry
  captures; rust-call args untupled. `Constraints` caches hashes, merges
  same-shape disjuncts differing in one field (lossless), equality cache.
- Per-context state: scope = instance + args + call context; bodies/orderings
  cached per instance; context merges visit only written keys
  (`TrackedMap`), only the current simulation level's writes.
- Memo validity: per-static store fingerprints (`reads_fresh`), frozen
  statics untracked, scope epochs move only on real store changes. Memo hits
  replay the callee's writes through their operands (`write_log.rs`).
- Finished calls' temporaries are dropped from their scope store at the end
  of the walk (unborrowed locals after the args; not in closure/coroutine/asm
  bodies).
- Switch pruning by reachability from bb0; inside cycles only on stable
  branch counts.
- Loops: re-walk to fixpoint, after `VERIFOPT_LOOP_PASSES` walks widen
  changed locals to "any" (sound); up to 3 widening rounds, then "loop not
  converged" (unsound; not seen in current stats). Statics aren't widened.
- Calls with no result: destination gets `any_value` unless the callee
  can't return / recursion pending (`CallResultUnknown`).
- Escaping arguments: anything passed to a call answered from its signature
  escapes; its ADT/closure values (as types) add targets at every site they
  can reach (method resolves, assoc-type bindings, closure sig, vtable
  exists). >200k nodes -> overflow -> all CHA.
- Root: std's `lang_start::<T>` with build-std (`catch_unwind` and FnPtrShim
  modeled), else `main`; shared roots add the panic handler.
- Recursion: static recursion cut + one revisit (nested up to `MAX_DEPTH`);
  not a real fixpoint (pinned, archive §6).
- `InterpPass::run` errors -> warning + `ANALYSIS ABORTED` assumption, CHAmax
  incomplete everywhere. Watch for low site counts.
- `Drop` terminators are interpreted by RTA ext but **ignored by the
  interpreter** (open).

## 4. Where things stand (Nov 24-27)

- Core-verifopt (RTA fallback) is the analysis to improve; "verifopt" results
  before Nov 23 are the `cha` analysis.
- Nov 24: widening audit (`benching_examples/results/widening_audit/`) -
  only memo-key widening misses targets (8 wider sites); merge limit costs
  precision only; value-size limit is what buys speed. Unknown-receiver and
  caller-completeness fixes (`results/fix55/`) narrowed 3-12 sites per
  program and recovered the audit's missing closures; Morphic parse_json
  segfault (caller completeness) fixed.
- Morphic full rebuild (Nov 24): core-verifopt passes its 15 cases; it
  still times out (>40 min / 2 h) on `parse_json`, `calc`, `unify`. Timing
  stopped after round 4 (`results/morphic-ex/full/timing_20261124_091209.csv`).
- Recent commits: `81bdcd8` VTmax default exact bound, `25d2428` CHA lists
  impls with non-ADT Self, `ed18c06` merges visit only current level's
  writes, `1461bab` RTA wins where analysis is wider.
- Headline numbers (archive §4, §8): ripgrep (K=1, default profile) 308
  sites, 12 `single exact` + 11 `single`, output = plain; best ripgrep
  verifopt + fat LTO + VFE + elim K=4 2,616,152 B `.text`. imix (K=1)
  smallest 153,708 B (`--unguarded-single` era, VFE + elim, -6.3% vs
  plain); rewrites mostly `Process` -> `ProcessStandard`; under VFE LLVM
  devirtualizes single-impl traits itself, so compare against plain + VFE.
  Rung 3 (CHAmax everywhere) ≈ verifopt on tock: the analysis mostly
  falls back; wins come from the bound.

## 5. Open work

- **Memo reuse under widened keys** (unsound): plan B decided Nov 24 - on a
  widened-key miss interpret with the widened arguments, cache, serve as hit
  (`~/.claude/plans/how-would-you-do-humming-twilight.md`).
- **Pointers stored in fields hold copies** (unsound): `write_ref_in_field`
  misses `A::put`.
- **Duplicate copies of rewrite targets**: unguarded `pointers` is only
  correct with `--canonical`; make it the default, check tock/ripgrep.
- **Analysis cost**: parse_json / calc / unify time out; ripgrep ~2 h.
  Lossless ideas untried: hash-consing, cyclic values for recursive
  closures, loop acceleration, memo keys on read projections, parametric /
  per-candidate summaries, one-pass multi-way merges.
- **`Drop` terminators ignored** by the interpreter (coverage + skipped
  writes, unreported).
- **`fmt::rt::Argument`'s `formatter` field lost** (fn-pointer calls not
  followed in `Argument::fmt`); fn-pointer calls in general -> model like
  RTA (address-taken functions with matching signature).
- **CHA candidates of generic impls** never interpreted (args mismatch;
  lifetimes count) - partly covered by compiled-instance expansion / RTA.
- **Nested supertrait vtables get no `!type`** (fork, latent VFE/elim
  miscompile; imix unaffected).
- Calls with unknown results (`Clone::clone`, `FromResidual`, ...): models
  or stubs. Constant-byte switch pruning, branch-aware refinement overlay
  (designed, archive §6). Recursion as a real fixpoint (pinned).
- Morphic `Rc` two-layout problem (`is_prime` unreached).
- Unify Single/SingleExact (record resolved args, drop
  `resolve_target_via_trait`); fn items as `dyn Fn` objects.
- Evaluation: serial timing pass; loop-carried and no-op bench workloads;
  missing missed-site runs (core-verifopt on parse_json/calc/unify, cha
  verifopt on imix); ripgrep hyperfine; tock boot test (no hardware; Renode
  works for nRF52840DK, archive §8).

## 6. Evaluation plan (archive §8 for detail)

Ladder per project, K = `--max-candidates`: 1 plain, 2 plain+VFE, 3 CHAmax
everywhere, 3a RTA, 4 verifopt, 4a rupta, 5 verifopt+VFE, 6s size oracle,
6p performance oracle. Metrics: file-backed size (ripgrep `.text + .rodata +
.data.rel.ro + unwind`; tock flash), RAM check, vtable bytes, indirect call
*sites* (IR, not `blx` counts - Thumb `blx rN` includes direct calls through
registers), ripgrep runtime. Rungs 1-5 must match plain on `rg_cmp.sh`.
Oracles: instrument every virtual call (`VERIFOPT_INSTRUMENT`, recorder in
the fork's `core`), union observed targets over several workloads; 6p =
frequency-ordered `pointers`; 6s = PointersExact + vtable elimination
(`-Zverifopt-vtable-elim`, with or without VFE; `-Zverifopt-vfe-fixes` fixes
upstream VFE bugs; VFE with prebuilt std is unsound - use build-std).

tock merged-crate recipe and gotchas: archive §5.
