#![feature(rustc_private)]
#![feature(maybe_uninit_fill)]
#![feature(box_patterns)]

extern crate rustc_data_structures;
extern crate rustc_index;
extern crate rustc_public;
extern crate rustc_public_bridge;

use rustc_public::CrateDef;
use rustc_public::DefId;
use rustc_public::mir::mono::Instance;
use rustc_public::ty::{GenericArgs, Span};
/// Deterministic hash maps and sets: the Fx hasher instead of std's / im's
/// per-process random seed. Iteration order feeds the analysis (which values
/// and stores merge first, so where the widening thresholds trigger): with
/// random seeds two runs of the same build diverged (Dec 8: sqlparser's
/// largest value 1.7 M vs 48 M nodes, ripgrep / cranelift times one sample of
/// many). Every module uses these instead of std::collections / im's.
pub mod det {
    pub type Build = std::hash::BuildHasherDefault<rustc_data_structures::fx::FxHasher>;
    pub type HashMap<K, V, S = Build> = std::collections::HashMap<K, V, S>;
    pub type HashSet<K, S = Build> = std::collections::HashSet<K, S>;
    pub type ImHashMap<K, V> = im::HashMap<K, V, Build>;
    pub type ImHashSet<K> = im::HashSet<K, Build>;
}
use det::{HashMap, HashSet};
use std::fs;

use log::debug;

/// An analysis threshold, overridable for experiments (the widening audit):
/// the environment variable's value if set and numeric, else `default` -
/// read once per use site.
#[macro_export]
macro_rules! knob {
    ($var:literal, $default:expr) => {{
        static K: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *K.get_or_init(|| std::env::var($var).ok().and_then(|v| v.parse().ok()).unwrap_or($default))
    }};
}

pub mod assumptions;
pub mod chamax;
pub mod common;
pub mod constraints;
pub mod convert;
pub mod error;
pub mod interp;
pub mod logger;
pub mod merge;
pub mod missed;
//pub mod projection;
pub mod rewrite;
pub mod rta;
pub mod sig_collect;
pub mod stdlib_stubs;
pub mod timing;
pub mod trait_collect;
pub mod util;
pub mod wto;
pub mod write_log;

use crate::constraints::Context;
use crate::interp::{InterpPass, TagPlan};
use crate::sig_collect::{SigCollectPass, SigStore};
use crate::trait_collect::{TraitCollectPass, TraitStore};
use crate::util::options::AnalysisOptions;

/// Where each dispatch site's targets came from (the stats' `Provenance:`
/// line): candidates an unknown receiver gave (any value of `dyn T`: CHA's
/// impls), whether the set was ever empty (fallback to CHA), and the targets
/// the escape rule added after the analysis.
#[derive(Default, Clone)]
pub struct SiteProvenance {
    pub unknown_receiver: Vec<DefId>,
    pub empty_fallback: bool,
    pub escaped: Vec<DefId>,
}
thread_local! {
    pub static SITE_PROVENANCE: std::cell::RefCell<HashMap<(DefId, usize, GenericArgs), SiteProvenance>> =
        std::cell::RefCell::new(HashMap::default());
}

pub fn start_verifopt(
    options: AnalysisOptions,
    compiled: Vec<Instance>,
    cha_only: bool,
    assoc_ok: &dyn Fn(&rustc_public::ty::Ty, &rustc_public::ty::Ty) -> bool,
    // std's runtime entry (`lang_start::<T>`) and the program's `main`, when
    // the crate has a `main` and links std (rewrite.rs): the analysis starts
    // there instead of at `main`, so the runtime's setup and cleanup around
    // `main` are analyzed too. `--entry-func` still starts where it says.
    runtime_entry: Option<(Instance, rustc_public::ty::FnDef)>,
    // Roots interpreted after the entry on the same context
    // (VERIFOPT_ROOTS=shared: the panic handler; rta.rs `shared_roots`).
    extra_roots: Vec<Instance>,
    // VERIFOPT_COMPILED_ONLY / VERIFOPT_FALLBACK=rta (rewrite.rs): whether an
    // instance is compiled, and RTA's candidates for an unknown receiver
    // (InterpPass::is_compiled / rta_lookup).
    is_compiled: Option<&dyn Fn(&Instance) -> Option<bool>>,
    rta_lookup: Option<&dyn Fn(&DefId, &GenericArgs) -> Option<Vec<(DefId, Option<GenericArgs>, bool)>>>,
) -> (
    HashMap<(DefId, usize, GenericArgs), (Span, Vec<(DefId, Option<GenericArgs>)>)>,
    HashMap<(DefId, usize, GenericArgs), TagPlan>,
    HashMap<(DefId, usize, GenericArgs), (Span, Vec<(DefId, Option<GenericArgs>)>)>,
    String,
    // The sites the analysis didn't reach (their targets are CHA's, from the
    // site enumeration) - every site in CHAmax-only mode.
    HashSet<(DefId, usize, GenericArgs)>,
) {
    // `stats` (opened in append mode by VOLogger::new below) and
    // `mir_dump.txt` (opened in append mode by the modified compiler's
    // own codegen_mir hook - see the rust fork's own
    // verifopt_rewrite.rs, not this crate) both accumulate across runs
    // instead of being overwritten. Clear them here, at the very start
    // of the whole verifopt pipeline, so each invocation starts from a
    // clean slate - including the two-pass dependency-rewrite flow's
    // own artifacts (see rewrite.rs's dep_rewrite_store_path/
    // needs_rewrite_pass_marker_path docs): a stale marker file left
    // over from an earlier run could otherwise be mistaken for this
    // run's own signal that a rewrite pass is needed.
    let _ = fs::remove_file(crate::rewrite::stats_path());
    // The MIR dumps (verifopt_mir_dumps/) and verifopt_edit_kind_stats.txt
    // are *not* cleared here: this runs at the start of a primary crate's
    // analysis, after its dependencies have already been compiled - and
    // rewritten - in this same build. cargo-verifopt clears them at the start
    // of the build instead (see rewrite::clear_rewrite_outputs).
    let _ = fs::remove_file(crate::rewrite::dep_rewrite_store_path());

    // TODO make log filename a cmdline option

    // `rustc_public::entry_fn()` only resolves rustc's own notion of "the
    // crate's designated entry point" — tied to the ordinary Rust runtime
    // bootstrap (`lang_start`/`fn main`). `#![no_main]` crates (e.g. Tock's
    // board crates, which boot via their own reset handler + linker script)
    // never register anything there, regardless of what a function is
    // named or `#[no_mangle]`'d as — so this always returned `None` for
    // such crates and `--entry-func`/`--entry-id` were silently ignored
    // (note: `options` used to be named `_options` here). Resolve those
    // explicitly first, and only fall back to `rustc_public::entry_fn()`
    // when neither was supplied.
    let mut runtime_main = None;
    let entry_instance = if let Some(def_id) = options.entry_def_id {
        // `rustc_public::DefId` carries crate context beyond a bare index,
        // so it can't be reconstructed from just the `u32` a user would
        // pass on the command line — there's no `From<u32>` impl, and
        // building one correctly would need a real crate-context lookup
        // (e.g. matching against a specific CrateNum) that this function
        // doesn't have inputs for yet. Left unimplemented rather than
        // guessing at a conversion; use --entry-func for now.
        let _ = def_id;
        todo!(
            "--entry-id is not yet wired up (DefId needs crate context, \
             not just a raw u32) — use --entry-func instead"
        );
    } else if !options.entry_func.is_empty() {
        let suffix = format!("::{}", options.entry_func);
        let candidates: Vec<_> = rustc_public::all_local_items()
            .into_iter()
            .filter(|item| {
                let name = item.name();
                name == options.entry_func || name.ends_with(&suffix)
            })
            .collect();

        match candidates.len() {
            0 => {
                // Nothing matched exactly or by qualified suffix. Dump any
                // item whose name merely *contains* the requested string,
                // so the actual name format (mangled? crate-qualified
                // differently? case differences?) is visible instead of
                // guessing again.
                let near_misses: Vec<String> = rustc_public::all_local_items()
                    .into_iter()
                    .map(|item| item.name())
                    .filter(|name| name.contains(&options.entry_func))
                    .collect();
                panic!(
                    "no local item named {:?} found (checked {} local items). \
                     Items containing {:?} as a substring: {:?}",
                    options.entry_func,
                    rustc_public::all_local_items().len(),
                    options.entry_func,
                    near_misses
                );
            }
            1 => Instance::try_from(candidates.into_iter().next().unwrap()).unwrap_or_else(|_| {
                panic!(
                    "could not build an Instance for {:?}",
                    options.entry_func
                )
            }),
            n => panic!(
                "{n} local items named {:?} found — disambiguate with --entry-id instead \
                 (this can happen with e.g. inherent vs. trait methods sharing a name)",
                options.entry_func
            ),
        }
    } else if let Some((lang_start, main)) = runtime_entry {
        runtime_main = Some(main);
        lang_start
    } else {
        let entry_fn_opt = rustc_public::entry_fn();
        if entry_fn_opt.is_none() {
            panic!("no entry function");
        }
        Instance::try_from(entry_fn_opt.unwrap()).unwrap()
    };

    // Collect trait metadata
    debug!("\n\nTRAIT PASS");
    let mut tstore = TraitStore::new();
    let trait_collect = TraitCollectPass::new();
    trait_collect.run(&mut tstore);

    // Collect function signatures for indirect calls
    debug!("\n\nSIG PASS");
    let mut sigstore = SigStore::new();
    let sig_collect = SigCollectPass::new(&tstore);
    sig_collect.run(&mut sigstore);

    // Abstractly Interpret MIR
    debug!("\n\nINTERP PASS");
    let mut ctxt = Context::empty();
    crate::assumptions::reset();
    let mut interp = InterpPass::new(&sigstore, &tstore, options.context_depth);
    interp.is_compiled = is_compiled;
    interp.rta_lookup = rta_lookup;

    // CHAmax-only mode (the evaluation's "CHAmax everywhere" rung): no
    // interpretation; every compiled dispatch site gets its CHA candidates
    // as its targets, so CHAmax alone decides what is rewritten.
    if cha_only {
        let sites = interp.enumerate_sites(&compiled);
        eprintln!(
            "verifopt: CHAmax-only mode: {} dispatch sites in {} compiled instances",
            sites.len(),
            compiled.len()
        );
        let unreached = sites.keys().cloned().collect();
        return (sites.clone(), HashMap::default(), sites, String::new(), unreached);
    }
    interp.set_compiled_instances(&compiled);
    // An error that unwinds all the way here means the interpreter stopped
    // early: whatever it found is a partial picture (FSA sets of the sites it
    // did reach may be missing targets it never got to). So no site's FSA
    // result is trusted - every reached site falls back to its CHA set (a
    // sound bound), exactly as for a site depending on an incomplete scope.
    let aborted = interp.run(&mut ctxt, entry_instance, runtime_main, &extra_roots).err();
    if let Some(e) = &aborted {
        eprintln!(
            "warning: verifopt: the analysis stopped early ({e}); only the dispatch sites it \
             reached are recorded, all of them with their CHA targets instead of FSA's"
        );
        crate::assumptions::record(crate::assumptions::Reason::AnalysisAborted, e.to_string(), Vec::new);
    }

    {
        let (c, i) = *interp.cha_expansions.borrow();
        eprintln!("verifopt: compiled-instance fallback: {c} candidate expansions into {i} instances");
        if interp.is_compiled.is_some() {
            let d = interp.uncompiled_dropped.borrow();
            let show = |s: &HashSet<String>| s.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
            eprintln!(
                "verifopt: compiled-instances filter: {} uncompiled candidates not simulated [{}], {} sites in uncompiled instances not recorded [{}]",
                d.0.len(),
                show(&d.0),
                d.1.len(),
                show(&d.1)
            );
        }
        if interp.rta_lookup.is_some() {
            let (s, c) = *interp.rta_fallbacks.borrow();
            eprintln!("verifopt: fallback RTA in the analysis: {s} dispatches given RTA's set ({c} candidates)");
        }
    }
    let incomplete = &interp.incomplete.borrow();
    let confirmed: HashMap<Span, bool> = interp
        .dependencies
        .borrow()
        .iter()
        .map(|(&s, ds)| (s, aborted.is_none() && !ds.iter().any(|d| incomplete.contains(d))))
        .collect();

    let cha = &interp.dispatch_cha.borrow();

    let mut fsa: HashMap<(DefId, usize, GenericArgs), (Span, Vec<(DefId, Option<GenericArgs>)>)> = interp
        .dispatch_targets
        .borrow()
        .iter()
        .filter_map(|(key, (span, impls))| {
            if *confirmed.get(span).unwrap_or(&false) {
                Some((key.clone(), (span.clone(), impls.clone())))
            } else {
                cha.get(key)
                    .map(|c| (key.clone(), (span.clone(), c.clone().1)))
            }
        })
        .collect();

    // Objects that escaped into code the analysis doesn't interpret (calls
    // without MIR, fn pointers it can't follow) may reach any site of a
    // trait they implement: add their targets (InterpPass::escaped_targets).
    // Applied here, after the analysis, so the order in which a site and an
    // escape were seen doesn't matter.
    {
        let mut widened = 0usize;
        for (key, (_, targets)) in fsa.iter_mut() {
            let mut added = false;
            for t in interp.escaped_targets(key, assoc_ok) {
                if !targets.contains(&t) {
                    SITE_PROVENANCE.with(|p| {
                        let mut p = p.borrow_mut();
                        let e = &mut p.entry(key.clone()).or_default().escaped;
                        if !e.contains(&t.0) {
                            e.push(t.0);
                        }
                    });
                    targets.push(t);
                    added = true;
                }
            }
            widened += added as usize;
        }
        if widened > 0 {
            eprintln!("verifopt: {widened} dispatch sites gained targets from objects escaping into uninterpreted code");
            crate::assumptions::record(
                crate::assumptions::Reason::FnPtrCall,
                format!("{widened} dispatch sites gained the targets of objects escaping into uninterpreted code"),
                Vec::new,
            );
        }
    }

    let tags: HashMap<(DefId, usize, GenericArgs), TagPlan> = interp
        .dispatch_tags
        .borrow()
        .iter()
        .map(|(k, p)| {
            let ok = interp
                .dispatch_targets
                .borrow()
                .get(k)
                .map_or(false, |(s, _)| *confirmed.get(s).unwrap_or(&false));
            (k.clone(), if ok { p.clone() } else { TagPlan::Poisoned })
        })
        .collect();

    // log_stats' signature is pinned to std::HashMap (a purely diagnostic,
    // one-time-at-the-very-end call, unlike the InterpPass fields above -
    // no need to touch its signature just for this). interp.dispatch_cha
    // is `im::HashMap` now (see interp.rs's ImHashMap import) so build_
    // param_summary's per-attempt snapshot/restore stays O(1) instead of
    // O(program size so far) - this one conversion back to std::HashMap
    // happens exactly once for the whole run, not per summary-build
    // attempt, so it isn't the cost that migration was about avoiding.
    let mut cha_std: HashMap<(DefId, usize, GenericArgs), (Span, Vec<(DefId, Option<GenericArgs>)>)> =
        cha.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

    // Dispatch sites the analysis never reached - code it doesn't interpret
    // (another entry point, a call through a lost fn pointer, drop glue) or
    // dead code - get what CHAmax-only mode gives every site: their CHA
    // candidates as their targets, so CHAmax (or VTmax) decides the rewrite
    // there as in rung 3, instead of the site being left alone. Sound: those
    // bounds don't depend on the analysis having seen the site.
    // VERIFOPT_NO_UNREACHED_FALLBACK=1 turns it off, to measure it.
    let mut unreached: HashSet<_> = HashSet::default();
    if std::env::var_os("VERIFOPT_NO_UNREACHED_FALLBACK").is_none() {
        let sites = interp.enumerate_sites(&compiled);
        let total = sites.len();
        for (key, site) in sites {
            if !fsa.contains_key(&key) {
                cha_std.entry(key.clone()).or_insert_with(|| site.clone());
                fsa.insert(key.clone(), site);
                unreached.insert(key);
            }
        }
        eprintln!(
            "verifopt: {} of {total} compiled dispatch sites weren't reached by the analysis; they \
             get their CHA candidates (CHAmax decides them, as in CHAmax-only mode)",
            unreached.len()
        );
    }
    // `stats` is written by the caller (rewrite.rs's after_analysis), after
    // the store: CHAmax needs this crate's monomorphization, which must only
    // happen once the store exists (see chamax::compute).
    let assumptions = crate::assumptions::report();
    (fsa, tags, cha_std, assumptions, unreached)
}
