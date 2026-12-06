//! Integration tests that run the `verifopt` tool against the fixture crates in
//! `../testing_examples/<name>` and check the results.
//!
//! This turns the manual checklist that used to live only in
//! `testing_examples/README.md` into something `cargo test` enforces:
//!
//! - `Passing` examples must (a) compile under `cargo verifopt --release` and
//!   (b) produce dispatch-analysis results matching a checked-in golden file
//!   in `tests/golden/<name>.json`. This is asserted for every fixture below,
//!   including the ones that don't currently work — if a fixture doesn't
//!   compile or analyze correctly yet, its test is *supposed* to fail (red),
//!   rather than being special-cased to pass.
//! - `Unclassified` examples just run and print their normalized output; nothing
//!   is asserted. Use this only while you're first characterizing a brand new
//!   fixture and don't yet know what "correct" looks like.
//!
//! ## Running
//!
//! Requires the pinned nightly toolchain from `rust-toolchain.toml` (with the
//! `rustc-dev`/`llvm-tools` components) to be active, since this builds and
//! runs the real `cargo-verifopt`/`verifopt` binaries.
//!
//! ```sh
//! cargo test --test dispatch_examples
//! ```
//!
//! Each fixture is a separate #[test] fn, so `cargo test --test
//! dispatch_examples -- casting_traitobj --exact` runs just one, and
//! `--nocapture` will show the tool's stdout/stderr on failure.
//!
//! ## Adding / promoting a fixture
//!
//! 1. Add a new `testing_examples/<name>` crate (or point at an existing one).
//! 2. Add an `example_test!(fn_name, "<name>", Unclassified);` line below and
//!    run it once to see what the tool currently produces.
//! 3. Once the behavior looks right, change it to `Passing` and generate its
//!    golden file:
//!
//!    ```sh
//!    BLESS_GOLDEN=1 cargo test --test dispatch_examples -- <fn_name> --exact
//!    ```
//!
//!    Then diff the resulting `tests/golden/<name>.json` and commit it
//!    deliberately — don't run BLESS_GOLDEN across the whole suite blindly,
//!    since that would silently paper over regressions.

mod support;

use support::Expectation::{Passing, Unclassified};

macro_rules! example_test {
    ($fn_name:ident, $dir:literal, Passing) => {
        #[test]
        fn $fn_name() {
            support::run_example($dir, Passing);
        }
    };
    ($fn_name:ident, $dir:literal, Unclassified) => {
        #[test]
        fn $fn_name() {
            support::run_example($dir, Unclassified);
        }
    };
}

// Every fixture below is expected to compile and match its golden file.
// Several currently don't (see testing_examples/README.md's TODOs: unconverted
// MIR constructs, unhandled inline asm) — that's fine, their tests are
// expected to fail (red) until the underlying tool issue is fixed. That's a
// truer signal than pretending they pass.
example_test!(btreemap, "btreemap", Passing);
example_test!(casting_traitobj, "casting_traitobj", Passing);
example_test!(closures, "closures", Passing);
example_test!(constraint_hierarchy, "constraint_hierarchy", Passing);
example_test!(default, "default", Passing);
example_test!(dep_rewrite, "dep_rewrite", Passing);
example_test!(diff_sites, "diff_sites", Passing);
example_test!(fields, "fields", Passing);
example_test!(fnptrs, "fnptrs", Passing);
example_test!(generic, "generic", Passing);
example_test!(generic_traitobj, "generic_traitobj", Passing);
example_test!(list_fields, "list_fields", Passing);
example_test!(nested_struct, "nested_struct", Passing);
example_test!(recursive, "recursive", Passing);
example_test!(shims, "shims", Passing);
example_test!(switchint, "switchint", Passing);
example_test!(one_variant, "one_variant", Passing);
example_test!(two_variants, "two_variants", Passing);
example_test!(two_variants_static, "two_variants_static", Passing);
example_test!(
    two_variants_static_nonzst,
    "two_variants_static_nonzst",
    Passing
);

example_test!(recursive_dyn, "recursive_dyn", Passing);
example_test!(recursive_dyn2, "recursive_dyn2", Passing);
example_test!(recursive_dyn3, "recursive_dyn3", Passing);
example_test!(refs_conflict, "refs_conflict", Passing);
example_test!(mut_refs, "mut_refs", Passing);
example_test!(mut_refs2, "mut_refs2", Passing);
example_test!(simple, "simple", Passing);
example_test!(simple_single, "simple_single", Passing);
// Loops (Nov 14): the real target depends on a value only a later iteration
// produces - the analysis used to walk a loop body once.
example_test!(loop_const_bound, "loop_const_bound", Passing);
example_test!(loop_accumulate, "loop_accumulate", Passing);
example_test!(loop_fill_array, "loop_fill_array", Passing);
example_test!(loop_nested, "loop_nested", Passing);
example_test!(loop_dyn_receiver, "loop_dyn_receiver", Passing);
example_test!(loop_while_let, "loop_while_let", Passing);
// Double dispatch: a candidate's `self` is only the receiver values of its own
// type (receiver filtering), so the visitor's `a.work()` sites are single.
example_test!(visitor_receiver, "visitor_receiver", Passing);
example_test!(r#static, "static", Passing);
// Same shape as `static`, but the selector is an `extern` static (no
// initializer, value unknown to Rust): evaluating it used to ICE the
// analysis. All three impls must stay possible targets.
example_test!(extern_static, "extern_static", Passing);
example_test!(sip_repro, "sip_repro", Passing);
example_test!(vec_growth, "vec_growth", Passing);
example_test!(wtos_conflict, "wtos_conflict", Passing);

// Not yet characterized at all — run and report, don't assert.
example_test!(rand_, "rand_", Unclassified);
example_test!(two_variants_rand, "two_variants_rand", Unclassified);

// ripgrep's `HiArgs::sort` -> `for haystack in haystacks` shape: a generic
// fn boxes one of several concrete iterators as `Box<dyn Iterator>`, and a
// `for` loop consumes it (after inlining, `<Box<dyn Iterator> as
// Iterator>::next` becomes a dyn call on the pointee). On ripgrep this
// site got a spurious `<Box<I, A> as Iterator>::next` candidate with
// unsubstituted args `[T/#0, Global]`, making it unrewritable. Expected
// targets: exactly `<Counter as Iterator>::next` and `<Countdown as
// Iterator>::next` - no Box.
example_test!(box_dyn_iter, "box_dyn_iter", Passing);

// The other side of box_dyn_iter's fix: `Box<Box<Countdown>>` unsized to
// `Box<dyn Iterator>` makes the *inner* Box the concrete type. Expected
// targets: `<Counter as Iterator>::next` and `<Box<Countdown, Global> as
// Iterator>::next` (the forwarding impl) - the outer Box must not appear, the
// inner one must. The runtime trace should show `<Countdown as
// Iterator>::next`, reached through the inner Box's forwarding `next`.
// `<Countdown as Iterator>::next` itself must *not* be a dispatch target:
// it's only ever called statically by the inner Box's `next`
// (resolve_adt_helper no longer searches inside an ADT that is the object).
example_test!(box_box_dyn_iter, "box_box_dyn_iter", Passing);

// The other half of ripgrep's `sort`: an iterator adapter boxed as `dyn
// Iterator`. Expected targets: `<Map<I, F> as Iterator>::next` (with args
// `[vec::IntoIter<u32, Global>, {closure}]`) and `<Counter as
// Iterator>::next` - not `<vec::IntoIter<T, A> as Iterator>::next` from
// Map's `iter` field, nor the closure from its `f` field.
example_test!(map_dyn_iter, "map_dyn_iter", Passing);

// A CHA-fallback site with exactly one compiled instance in the whole program
// (CHA: the generic `Driver<C>` impl plus an unused one; CHAmax: just
// `<Driver<Sam> as Device>::poll`). Expected: rewritten as "single exact" -
// a direct call to that instance - with `Sam::id` traced once.
example_test!(cha_single_instance, "cha_single_instance", Passing);

// CHA-fallback sites dispatching traits with their own lifetime / type params
// (`Client<'a>`, `Sink<F>` with a generic impl): CHA must still list their
// impls, and with one compiled instance each, both are rewritten as "single
// exact". Before the fix CHA was empty there and nothing was rewritten.
example_test!(cha_lifetime_trait, "cha_lifetime_trait", Passing);

// `Formatter::write_fmt`'s writer dispatch, reached directly from
// `to_string()` (a String) and, through `core::fmt::write`'s fn-pointer call
// to `Display::fmt`, with a custom `fmt::Write` type. FSA can miss the
// second writer: the traced byte/call counts are only right if the
// Counter's own write_str runs. Without build-std `core::fmt::write` has no
// MIR, so the analysis never interprets the `Display::fmt` it calls through
// a fn pointer; since rewrites are unguarded (Nov 6) that gave FSA {String}
// and a direct call that corrupted the Counter. Fixed by treating the
// arguments of calls the analysis doesn't interpret as escaping
// (InterpPass::note_escape): FSA {String, io Adapter, Counter}.
example_test!(fmt_fnptr_writer, "fmt_fnptr_writer", Passing);

// `core::fmt`'s argument-passing shape without std: a table of transmuted
// fn pointers walked with `NonNull::add`, each called with a wrapper around
// a `&mut dyn Sink`. FSA at `Fmt::emit` must see `Counter` (reached only
// through the fn pointers) as well as `Text` (reached directly).
example_test!(fnptr_args_table, "fnptr_args_table", Passing);

// Values captured by closures: `emit`'s dispatch is reached with a `B` only
// through a generic closure's capture, and with a `C` only through a closure
// called as `dyn FnMut`. FSA at `emit` must list A, B and C.
example_test!(closure_captures, "closure_captures", Passing);

// Values captured by coroutines (async blocks / async fn arguments): `emit`'s
// dispatch is reached with `B` from an async block polled by a generic
// executor, with `C` from one polled as `Pin<Box<dyn Future>>`, with `E` from
// an `async fn` argument - each across a suspension point. Coroutine values
// are opaque to the analysis, so this checks that the unknown-receiver
// fallback covers them: FSA at `emit` must list A, B, C and E.
example_test!(async_captures, "async_captures", Passing);
example_test!(unknown_fn_receiver, "unknown_fn_receiver", Passing);

// tock's deferred-call shape: a closure cast to a fn pointer, stored with a
// data pointer in a `Cell` array inside a static, read back and called by
// `run_all`. FSA at `Holder::handle`'s dispatch must list A and B, never D:
// it needs the static's written values to survive its initial "any" value
// (array-field writes, alias reads through field paths).
example_test!(fnptr_static_table, "fnptr_static_table", Passing);

// Memo reuse under a widened key: after 50 distinct argument sets, `take`'s
// memo keys drop ADT fields, so a `Holder` with a `C` must not reuse the
// result cached for a `Holder` with a `B`. FSA at `use_last` must list C.
// Red until the widened-key memo is fixed (plan B in CLAUDE.md §6): today
// the C call hits B's entry and FSA there is {A, B}. The JSON golden is
// hand-written (the correct FSA); re-bless the MIR dump once it passes.
example_test!(memo_widened_reuse, "memo_widened_reuse", Passing);

// Writes through `&mut` arguments of a memoized call: `set` is called on two
// slots holding equal values, so the second call is a memo hit - it must
// still store its A in `y`. FSA at `use_slot` (on `y`) must list A.
// Red until memo hits replay their side effects: today the hit only returns
// the cached value and FSA there is {B}. The JSON golden is hand-written
// ({A, B}: the same weak update `x` gets); re-bless the MIR dump once it
// passes.
example_test!(memo_side_effects, "memo_side_effects", Passing);

// Trait objects in a widened value's fields: `take`'s parameter collects more
// than 50 `Holder`s differing in two fields, so it's widened (fields dropped)
// and the last one's `B` must still reach `use_last`. Passes since a
// dropped field reads as "any value of its type" (plan A, 371af2f): FSA is
// {A, B, D} - the field read as any `Box<dyn Sink>` adds D.
example_test!(merge_widened_field, "merge_widened_field", Passing);

// Writes that reach the caller other than through a `&mut` parameter: a
// `*mut` parameter, a `&mut` inside a parameter's field, and `RefCell`
// through a shared reference. Each replaces the caller's B with an A, so
// FSA at `use_slot` must list A. JSON goldens are hand-written ({A, B}:
// writes through aliases merge). As of Nov 5 (fdac59f): write_raw_ptr_param
// passes; write_interior_mut is red but sound ({A, B, D}: the write reaches
// the caller, D comes from an "any value"); write_ref_in_field is red and
// unsound - FSA {B}: a pointer in a field holds a copy of its pointee, so the
// write through `s.slot` never reaches `x`. Re-bless the MIR dumps once they
// pass.
example_test!(write_raw_ptr_param, "write_raw_ptr_param", Passing);
example_test!(write_ref_in_field, "write_ref_in_field", Passing);
example_test!(write_interior_mut, "write_interior_mut", Passing);

// Memo hits replaying a call's writes (write_log): through nested calls and
// an alias chain, including writes that were themselves replays
// (memo_nested_replay), and on a virtual_call_memo hit (memo_virtual_replay).
example_test!(memo_nested_replay, "memo_nested_replay", Passing);
example_test!(memo_virtual_replay, "memo_virtual_replay", Passing);
// Recursion with writes through `&mut`, partly answered from recursion
// summaries (which replay their writes too - but see the fixture's comment).
example_test!(memo_recursive_replay, "memo_recursive_replay", Passing);

// tock's patterns: a `static mut` process table written through `&mut`
// (static_proc_table), static_init!-style MaybeUninit buffers handing out
// `&'static mut` (static_init_buf), clients wired through `&self` into a Cell
// (cell_client_wiring), and writes to statics through raw pointers - direct,
// from `as_mut_ptr`, and kept in a struct field (raw_ptr_static_write).
// Statics are written since 371af2f (pointer-to-static locations, writes
// through shared borrows); static_proc_table and cell_client_wiring pass.
// JSON goldens are hand-written. static_init_buf and raw_ptr_static_write's
// use_2 / use_3 are still red but sound: a mutable static starts as "any
// value" (soundness hedge), and writes through `as_mut_ptr` / a pointer in
// a field add to it rather than replace it, so FSA there also lists D.
// raw_ptr_static_write's use_1 golden is {A}: the write through
// `&raw mut SLOT1` has a single known target and runs before use_1, so it
// replaces the initial `&PB` (strong update). Re-bless the MIR dumps once
// they pass.
example_test!(static_proc_table, "static_proc_table", Passing);
example_test!(static_init_buf, "static_init_buf", Passing);
example_test!(cell_client_wiring, "cell_client_wiring", Passing);
example_test!(raw_ptr_static_write, "raw_ptr_static_write", Passing);

// Iterating a slice of `Option<&dyn T>` with `.iter().flatten()` loses the
// elements (FSA falls back to CHA) - with or without statics. Red; the JSON
// golden is hand-written.
example_test!(slice_iter_flatten, "slice_iter_flatten", Passing);

// The process table filled through a slice and walked with a closure
// (tock's `process_until`): the closure's dispatch must be reached.
example_test!(static_slice_table, "static_slice_table", Passing);

// A pointer into a static returned by a call, written through one result and
// read through another (static_init!'s `&'static mut T`).
example_test!(static_return_alias, "static_return_alias", Unclassified);
