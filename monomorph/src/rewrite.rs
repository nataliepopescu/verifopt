extern crate rustc_data_structures;
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_public;
extern crate rustc_session;
extern crate rustc_span;
extern crate rustc_verifopt;

use rustc_span::def_id::{DefPathHash, LOCAL_CRATE};

use rustc_driver::{Callbacks, Compilation};
use rustc_interface::interface::Compiler;
use rustc_middle::ty::TyCtxt;
use rustc_public::{DefId, rustc_internal};
use rustc_verifopt::{ShapeRegistry, Store, explain_unhashable, hash_args};

use crate::det::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;

use crate::interp::TagPlan;
use crate::start_verifopt;
use crate::util::options::AnalysisOptions;

use log::{debug, warn};

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

/// Directory (in results_dir()) where the modified compiler writes one MIR
/// dump per rustc process - must match `MIR_DUMP_DIR` in the compiler's
/// rustc_codegen_ssa/src/mir/verifopt_rewrite.rs. Read the files in sorted
/// name order for a deterministic combined dump (see the test harness).
pub const MIR_DUMP_DIR: &str = "verifopt_mir_dumps";

/// The per-build rewrite outputs the modified compiler appends to - the MIR
/// dump directory and verifopt_edit_kind_stats.txt - in results_dir(), where
/// the compiler writes them too. cargo-verifopt clears them at the start of a
/// run and before its second pass.
pub fn clear_rewrite_outputs() {
    let dir = results_dir();
    let _ = std::fs::remove_dir_all(dir.join(MIR_DUMP_DIR));
    let _ = std::fs::remove_file(dir.join("verifopt_edit_kind_stats.txt"));
}

pub fn dep_rewrite_store_path() -> PathBuf {
    resolve_store_path("verifopt_store.json")
}

pub fn needs_rewrite_pass_marker_path() -> PathBuf {
    resolve_store_path("verifopt_needs_rewrite_pass")
}

/// The analysis's `stats` output, in results_dir() with everything else -
/// not a plain relative path: cargo runs a workspace member's rustc from the
/// *workspace root*, so for e.g. tock's `boards/imix` a relative `stats`
/// landed in the repo root while verifopt_store.json landed in boards/imix.
pub fn stats_path() -> PathBuf {
    resolve_store_path("stats")
}

/// Name of the directory every verifopt output of a run goes in, created
/// inside the directory cargo-verifopt is run from: verifopt_store.json, the
/// two-pass marker, `stats`, the MIR dumps (MIR_DUMP_DIR) and
/// verifopt_edit_kind_stats.txt. With --target-dir (or CARGO_TARGET_DIR),
/// cargo-verifopt appends `_<target dir name>`, so each target dir keeps its
/// own results (see cargo-verifopt's set_results_dir_env).
pub const RESULTS_DIR: &str = "verifopt_results";

/// Where every verifopt output goes. cargo-verifopt sets VERIFOPT_STORE_DIR to
/// `<run dir>/verifopt_results` on every rustc it spawns (dependencies
/// included - cargo runs each from its own CWD, so a relative path would
/// scatter them), and the modified compiler reads the same variable. Without
/// it - cargo-verifopt's own process, whose CWD *is* the run dir, or a
/// hand-run rustc - it's `./verifopt_results`.
pub fn results_dir() -> PathBuf {
    match std::env::var_os("VERIFOPT_STORE_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(RESULTS_DIR),
    }
}

/// A file in results_dir(), creating the directory if needed so writers
/// never fail for lack of it.
fn resolve_store_path(filename: &str) -> PathBuf {
    let dir = results_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join(filename)
}

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| Mutex::new(Store::default()))
}

/// Sentinel hash -> shape for every type hashed during this run; written
/// into the store so the rewrite side can rebuild those types. The hashing
/// scheme itself lives in rustc_verifopt, shared with the compiler.
static SHAPES: ShapeRegistry = ShapeRegistry::new();

pub struct FsaCallbacks {
    pub options: AnalysisOptions,
}

impl Callbacks for FsaCallbacks {
    fn after_analysis<'tcx>(&mut self, compiler: &Compiler, tcx: TyCtxt<'tcx>) -> Compilation {
        debug!(
            "[verifopt debug][after_analysis entry] crate={:?} skip_analysis={:?}",
            tcx.crate_name(LOCAL_CRATE),
            self.options.skip_analysis,
        );
        if self.options.skip_analysis {
            return Compilation::Continue;
        }

        // Errors emitted before the analysis are the compilation's own.
        let errors_before = tcx.dcx().err_count();
        let _ = rustc_internal::run(tcx, || {
            let Ok((targets, tags, cha, assumptions, unreached, rta_exact)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // The program's compiled instances: the CHA fallback's
                // candidates (InterpPass::expand_cha_candidates), and every
                // site in CHAmax-only mode.
                // The analysis phase's own time (bench_matrix.sh's build_times.csv):
                // from collecting the compiled instances to the end of whichever
                // analysis runs (verifopt's, RTA's or rupta's) - not the build.
                let analysis_start = std::time::Instant::now();
                let compiled = crate::chamax::compiled_instances(tcx);
                let cha_only = std::env::var_os("VERIFOPT_CHA_ONLY").is_some();
                // Whether an object of type `self_ty`, escaping into code the
                // analysis doesn't interpret, can be the receiver of a call on
                // `dyn_ty` (InterpPass::escaped_targets). Three checks; anything
                // that can't be checked counts as reachable (sound):
                // - the dyn type's associated-type bindings hold
                //   (`dyn Iterator<Item = u32>`: `<T as Iterator>::Item == u32`);
                // - a closure's parameters are the Fn trait's argument tuple
                //   (resolving `FnOnce::call_once` for any closure succeeds);
                // - some crate builds a vtable of the site's trait (or a
                //   subtrait) for the type, or for a reference to it - the
                //   analysis models `&mut W` as W (instance manifests, RTA's
                //   criterion): an object never turned into a `dyn Trait`
                //   can't reach a call on one.
                let vtables: crate::det::HashSet<(DefPathHash, DefPathHash)> = std::fs::read_dir(rustc_verifopt::manifest_dir())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                    .filter_map(|j| rustc_verifopt::InstanceManifest::from_json(&j).ok())
                    .flat_map(|m| m.vtables)
                    .filter_map(|v| Some((v.ty?, v.trait_?)))
                    .collect();
                let mut vtable_traits: HashMap<DefPathHash, Vec<DefPathHash>> = HashMap::default();
                for (ty, tr) in &vtables {
                    vtable_traits.entry(*ty).or_default().push(*tr);
                }
                // `sub` is `sup` or has it among its supertraits (transitively).
                let is_subtrait = |sub: rustc_span::def_id::DefId, sup: rustc_span::def_id::DefId| -> bool {
                    let mut stack = vec![sub];
                    let mut seen: crate::det::HashSet<_> = crate::det::HashSet::default();
                    while let Some(t) = stack.pop() {
                        if t == sup {
                            return true;
                        }
                        if !seen.insert(t) {
                            continue;
                        }
                        for (clause, _) in tcx.explicit_super_predicates_of(t).iter_identity_copied() {
                            if let Some(tp) = clause.as_trait_clause() {
                                stack.push(tp.def_id());
                            }
                        }
                    }
                    false
                };
                let assoc_ok = |dyn_ty: &rustc_public::ty::Ty, self_ty: &rustc_public::ty::Ty| -> bool {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        use rustc_middle::ty::{self as mty, TypingEnv};
                        let dyn_ty = rustc_internal::internal(tcx, *dyn_ty);
                        let self_ty = rustc_internal::internal(tcx, *self_ty);
                        let mty::Dynamic(preds, ..) = dyn_ty.kind() else { return true };
                        let env = TypingEnv::fully_monomorphized();
                        let bindings_hold = preds.iter().all(|pred| {
                            let pred = tcx.instantiate_bound_regions_with_erased(pred);
                            let mty::ExistentialPredicate::Projection(p) = pred else { return true };
                            let proj = p.with_self_ty(tcx, self_ty);
                            let Some(expected) = proj.term.as_type() else { return true };
                            let alias = mty::Ty::new_projection_from_args(
                                tcx,
                                proj.projection_term.def_id,
                                proj.projection_term.args,
                            );
                            match tcx.try_normalize_erasing_regions(env, alias) {
                                Ok(actual) => actual == tcx.erase_and_anonymize_regions(expected),
                                Err(_) => true,
                            }
                        });
                        if !bindings_hold {
                            return false;
                        }
                        let Some(principal) = preds.principal() else { return true };
                        let principal = tcx.instantiate_bound_regions_with_erased(principal);
                        // Closures: parameters vs the Fn trait's argument tuple.
                        if let mty::Closure(_, cargs) = self_ty.kind()
                            && tcx.is_fn_trait(principal.def_id)
                            && let Some(expected) = principal.args.get(0).and_then(|a| a.as_type())
                        {
                            let sig = tcx.instantiate_bound_regions_with_erased(cargs.as_closure().sig());
                            let actual = mty::Ty::new_tup(tcx, sig.inputs());
                            if tcx.erase_and_anonymize_regions(actual) != tcx.erase_and_anonymize_regions(expected) {
                                return false;
                            }
                        }
                        // A vtable of the trait (or a subtrait) for the type or
                        // a reference to it. No vtable data at all: unchecked.
                        if vtables.is_empty() {
                            return true;
                        }
                        let site_trait = principal.def_id;
                        let candidates = [
                            self_ty,
                            mty::Ty::new_imm_ref(tcx, tcx.lifetimes.re_erased, self_ty),
                            mty::Ty::new_mut_ref(tcx, tcx.lifetimes.re_erased, self_ty),
                        ];
                        let candidates = candidates.into_iter().chain(candidates.into_iter().flat_map(|t| {
                            [
                                mty::Ty::new_imm_ref(tcx, tcx.lifetimes.re_erased, t),
                                mty::Ty::new_mut_ref(tcx, tcx.lifetimes.re_erased, t),
                            ]
                        }));
                        for ty in candidates {
                            let Some(h) = hash_args(tcx, tcx.mk_args(&[ty.into()]), &SHAPES).map(|h| h[0]) else {
                                return true; // unhashable: can't check
                            };
                            for tr in vtable_traits.get(&h).map(Vec::as_slice).unwrap_or(&[]) {
                                let Some(tr) = rustc_verifopt::def_id_from_hash(tcx, *tr) else { return true };
                                if is_subtrait(tr, site_trait) {
                                    return true;
                                }
                            }
                        }
                        false
                    }))
                    .unwrap_or(true)
                };
                // The analysis's root: std's runtime entry `lang_start::<T>`
                // (the `start` lang item) for `fn main() -> T`, which runs the
                // runtime's setup, `main` and its cleanup - not `main` alone,
                // which missed what the runtime does around it (rt::cleanup's
                // `Once::call` closure: an unguarded K>1 rewrite of that site
                // called the wrong closure at exit). None for `#![no_main]`
                // crates, without std or without std's MIR; VERIFOPT_ENTRY_MAIN=1 starts at `main`
                // as before.
                let runtime_entry = (|| {
                    if std::env::var_os("VERIFOPT_ENTRY_MAIN").is_some() {
                        return None;
                    }
                    let (main_def, _) = tcx.entry_fn(())?;
                    let start = tcx.lang_items().start_fn()?;
                    let ret = tcx.instantiate_bound_regions_with_erased(
                        tcx.fn_sig(main_def).instantiate_identity().output(),
                    );
                    let inst = rustc_middle::ty::Instance::try_resolve(
                        tcx,
                        rustc_middle::ty::TypingEnv::fully_monomorphized(),
                        start,
                        tcx.mk_args(&[ret.into()]),
                    )
                    .ok()??;
                    // Without std's MIR (a prebuilt std, no build-std) the
                    // runtime can't be interpreted - lang_start itself is
                    // generic and has MIR, but lang_start_internal, which it
                    // calls, doesn't: start at main.
                    let start_mir = tcx.instance_mir(inst.def);
                    let callees_have_mir = start_mir.basic_blocks.iter().all(|block| match &block.terminator().kind {
                        rustc_middle::mir::TerminatorKind::Call { func, .. } => {
                            func.const_fn_def().is_none_or(|(def, _)| tcx.is_mir_available(def))
                        }
                        _ => true,
                    });
                    let inst = rustc_internal::stable(inst);
                    if !inst.has_body() || !callees_have_mir {
                        return None;
                    }
                    Some((
                        inst,
                        rustc_public::ty::FnDef(
                            rustc_public::CrateDef::def_id(&rustc_internal::stable(rustc_middle::ty::Instance::mono(tcx, main_def)).def),
                        ),
                    ))
                })();
                // RTA baseline (VERIFOPT_RTA, rta.rs): the sites are enumerated as
                // in CHAmax-only mode, then every site RTA can give a complete
                // instance list for takes RTA's set instead of CHA's.
                let rta_mode = crate::rta::enabled();
                // VERIFOPT_ROOTS=shared: the same roots as RTA / rupta get
                // (rta.rs `shared_roots`): the analysis's own entry already is
                // std's runtime around `main` (or --entry-func); the panic
                // handler is added.
                let extra_roots: Vec<rustc_public::mir::mono::Instance> = if crate::rta::roots_shared() {
                    crate::rta::panic_root(tcx)
                        .map(|d| rustc_internal::stable(rustc_middle::ty::Instance::mono(tcx, d)))
                        .into_iter()
                        .collect()
                } else {
                    Vec::new()
                };
                // VERIFOPT_COMPILED_ONLY=1 (implied by VERIFOPT_FALLBACK=rta): the
                // analysis drops dispatch candidates and sites in instances
                // nothing compiles (chamax::compiled_instance_set; off when a
                // crate has no instance manifest).
                let analysis_runs = !cha_only && !rta_mode;
                let fallback_rta = crate::rta::fallback_rta();
                let compiled_set = if analysis_runs && (fallback_rta || std::env::var_os("VERIFOPT_COMPILED_ONLY").is_some()) {
                    crate::chamax::compiled_instance_set(tcx, &SHAPES)
                } else {
                    None
                };
                let is_compiled = |i: &rustc_public::mir::mono::Instance| -> Option<bool> {
                    let set = compiled_set.as_ref()?;
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let inst = rustc_internal::internal(tcx, i.clone());
                        let args = hash_args(tcx, inst.args, &SHAPES)?;
                        Some(set.contains(&(tcx.def_path_hash(inst.def_id()), Some(args))))
                    }))
                    .ok()
                    .flatten()
                };
                // VERIFOPT_FALLBACK=rta: extended RTA from the shared roots, run
                // first; inside the analysis it replaces CHA at unknown receivers
                // (rta::lookup), after it at sites left at CHA or not reached.
                let (fallback_sites, rta_types) = if analysis_runs && fallback_rta {
                    let (r, t) = crate::rta::run_fallback(compiler, tcx, &self.options.entry_func, &SHAPES);
                    (Some(r), t)
                } else {
                    (None, HashMap::default())
                };
                let lookup_cache: std::cell::RefCell<HashMap<(DefId, rustc_public::ty::GenericArgs), Option<Vec<(DefId, Option<rustc_public::ty::GenericArgs>, bool)>>>> =
                    Default::default();
                let rta_lookup = |m: &DefId, g: &rustc_public::ty::GenericArgs| {
                    if let Some(hit) = lookup_cache.borrow().get(&(*m, g.clone())) {
                        return hit.clone();
                    }
                    let r = crate::rta::lookup(tcx, &rta_types, m, g);
                    lookup_cache.borrow_mut().insert((*m, g.clone()), r.clone());
                    r
                };
                let (mut targets, tags, cha, assumptions, mut unreached) = start_verifopt(
                    self.options.clone(),
                    compiled,
                    cha_only || rta_mode,
                    &assoc_ok,
                    runtime_entry,
                    extra_roots,
                    compiled_set.is_some().then_some(&is_compiled as &dyn Fn(&rustc_public::mir::mono::Instance) -> Option<bool>),
                    fallback_sites.is_some().then_some(
                        &rta_lookup as &dyn Fn(&DefId, &rustc_public::ty::GenericArgs) -> Option<Vec<(DefId, Option<rustc_public::ty::GenericArgs>, bool)>>,
                    ),
                );
                // VERIFOPT_MISSED: why each site the analysis didn't reach wasn't
                // (before any fallback fills it in).
                if crate::missed::enabled() && analysis_runs {
                    crate::missed::attribute(compiler, tcx, &self.options.entry_func, &targets, &unreached, None);
                }
                let mut rta_exact: HashMap<_, _> = HashMap::default();
                // The baseline's reached functions (missed.rs).
                let mut baseline_reached = Vec::new();
                // After the analysis: a site it left at CHA (its functions are
                // CHA's), never reached, or gave RTA's functions or more (a
                // superset: the analysis wider than RTA) takes RTA's exact
                // instances - complete, so 1..=K of them are rewritten as
                // `single exact` / `pointers exact` (rta_exact below). A site
                // where the analysis is narrower (or knows targets RTA doesn't)
                // keeps the analysis's set.
                if let Some(fb) = fallback_sites {
                    let fns = |v: &[(DefId, Option<rustc_public::ty::GenericArgs>)]| -> crate::det::HashSet<DefId> {
                        v.iter().map(|(d, _)| *d).collect()
                    };
                    // Caller completeness (missed::incomplete_callers): a site
                    // in a function some unanalyzed path reaches may miss
                    // targets its walks never saw (Morphic parse_json: a
                    // shared `Option::map` instance, called from a closure
                    // only an unknown `dyn Fn` reaches, got one closure). Its
                    // set becomes RTA's (exact) where that covers the
                    // analysis's, else the analysis's plus RTA's or CHA's.
                    // `VERIFOPT_TRUST_CALLERS=1`: off (the earlier behaviour).
                    let incomplete = if std::env::var_os("VERIFOPT_TRUST_CALLERS").is_some() {
                        HashMap::default()
                    } else {
                        crate::missed::incomplete_callers(compiler, tcx, &self.options.entry_func, &targets, &unreached).unwrap_or_default()
                    };
                    let incomplete_why = |key: &(DefId, usize, rustc_public::ty::GenericArgs)| incomplete.get(&(key.0, key.2.clone())).cloned();
                    let mut changed: HashMap<(DefId, usize, rustc_public::ty::GenericArgs), String> = HashMap::default();
                    let (mut taken, mut by_callers) = (0usize, 0usize);
                    let mut fb_keys: crate::det::HashSet<_> = crate::det::HashSet::default();
                    for (key, (impls, exact)) in fb.sites {
                        fb_keys.insert(key.clone());
                        let Some((span, mine)) = targets.get(&key) else { continue };
                        let mine_v = mine.clone();
                        let mine = fns(mine);
                        let at_cha = cha.get(&key).is_some_and(|(_, c)| fns(c) == mine);
                        let span = span.clone();
                        // RTA's functions a subset of the analysis's: equal, or the
                        // analysis wider than RTA - RTA's (exact) set, as for CHA.
                        if unreached.contains(&key) || at_cha || fns(&impls).is_subset(&mine) {
                            targets.insert(key.clone(), (span, impls));
                            unreached.remove(&key);
                            rta_exact.insert(key, exact);
                            taken += 1;
                        } else if let Some(why) = incomplete_why(&key) {
                            by_callers += 1;
                            if mine.is_subset(&fns(&impls)) {
                                changed.insert(key.clone(), format!("RTA's set; {why}"));
                                targets.insert(key.clone(), (span, impls));
                                rta_exact.insert(key, exact);
                            } else {
                                // The analysis knows targets RTA doesn't: both.
                                let mut both = mine_v;
                                for t in impls {
                                    if !both.iter().any(|(d, _)| *d == t.0) {
                                        both.push(t);
                                    }
                                }
                                changed.insert(key.clone(), format!("analysis's set plus RTA's; {why}"));
                                targets.insert(key, (span, both));
                            }
                        }
                    }
                    // Incomplete sites RTA has no complete list for: CHA's
                    // candidates (the CHAmax bound below decides them).
                    let keys: Vec<_> = targets.keys().cloned().collect();
                    for key in keys {
                        if fb_keys.contains(&key) || unreached.contains(&key) {
                            continue;
                        }
                        let (Some(why), Some((_, c))) = (incomplete_why(&key), cha.get(&key)) else { continue };
                        let entry = targets.get_mut(&key).unwrap();
                        if fns(&entry.1) == fns(c) {
                            continue;
                        }
                        for t in c {
                            if !entry.1.iter().any(|(d, _)| *d == t.0) {
                                entry.1.push(t.clone());
                            }
                        }
                        by_callers += 1;
                        changed.insert(key, format!("analysis's set plus CHA's (no complete RTA list); {why}"));
                    }
                    crate::missed::INCOMPLETE.with(|m| *m.borrow_mut() = changed);
                    eprintln!(
                        "verifopt: fallback RTA: {taken} sites take RTA's exact instances (left at CHA, not reached, equal or wider); \
                         {by_callers} analysis sites widened for incomplete callers ({} functions reached by unanalyzed paths)",
                        incomplete.len()
                    );
                }
                if rta_mode {
                    let mut rta = crate::rta::run(compiler, tcx, &self.options.entry_func, &SHAPES);
                    baseline_reached = std::mem::take(&mut rta.reached);
                    let (mut used, mut not_compiled) = (0usize, 0usize);
                    for (key, (impls, exact)) in rta.sites {
                        let Some((span, _)) = targets.get(&key) else {
                            not_compiled += 1;
                            continue;
                        };
                        let span = span.clone();
                        targets.insert(key.clone(), (span, impls));
                        unreached.remove(&key);
                        rta_exact.insert(key, exact);
                        used += 1;
                    }
                    let poisoned = rta.poisoned.keys().filter(|k| targets.contains_key(*k)).count();
                    let mut reasons: HashMap<String, usize> = HashMap::default();
                    for why in rta.poisoned.values() {
                        let short = why.split([':', '(']).next().unwrap_or("").trim().to_string();
                        *reasons.entry(short).or_default() += 1;
                    }
                    eprintln!(
                        "verifopt: baseline (RTA / rupta): {used} of {} compiled dispatch sites get its targets; {poisoned} \
                         reached without a complete instance list ({reasons:?}) and {} not reached keep \
                         their CHA candidates; {not_compiled} RTA sites aren't compiled sites",
                        targets.len(),
                        unreached.len() - poisoned,
                    );
                }
                if crate::missed::enabled() && rta_mode {
                    crate::missed::attribute(compiler, tcx, &self.options.entry_func, &targets, &unreached, Some(&baseline_reached));
                } else if crate::missed::enabled() && cha_only {
                    crate::missed::all_reached(&targets);
                }
                eprintln!("verifopt: analysis phase {:.1} s (verifopt {}, rupta {})", analysis_start.elapsed().as_secs_f64(), env!("VERIFOPT_VERSION"), env!("RUPTA_VERSION"));
                (targets, tags, cha, assumptions, unreached, rta_exact)
            })) else {
                debug!(
                    "[verifopt debug] start_verifopt itself panicked - no store written this run"
                );
                return;
            };

            let mut store = store().lock().unwrap();

            // Records `did`'s crate (name -> stable crate id) in the store, so
            // the compiler can tell when a later build of that crate doesn't
            // match this analysis (Store::crate_id_mismatch): every key's
            // DefPathHash starts with the crate id, which depends on the
            // build profile, features and flags - a mismatch otherwise just
            // silently rewrites nothing.
            let record_crate = |store: &mut Store, did: DefId| {
                let info = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let krate = rustc_internal::internal(tcx, did).krate;
                    (tcx.crate_name(krate).to_string(), tcx.stable_crate_id(krate).as_u64())
                }));
                if let Ok((name, id)) = info {
                    store.crates.insert(name, id);
                }
            };

            let to_hash = |did| -> Option<DefPathHash> {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tcx.def_path_hash(rustc_internal::internal(tcx, did))
                }))
                .inspect_err(|_| debug!("to_hash panicked on {:?}, skipping", did))
                .ok()
            };

            // One generic arg list -> one hash per arg (lifetimes included),
            // via the scheme shared with the compiler (rustc_verifopt), which
            // operates on rustc-internal types. Shapes of any sentinel hashes
            // are recorded in SHAPES for the store.
            let to_genargs_hashes = |genargs: &rustc_public::ty::GenericArgs| -> Option<Vec<DefPathHash>> {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    hash_args(tcx, rustc_internal::internal(tcx, genargs), &SHAPES)
                }))
                .inspect_err(|_| debug!("hash_args panicked on {:?}, skipping", genargs))
                .ok()
                .flatten()
            };
            // For the skip warnings below: the smallest component of `genargs`
            // the hashing scheme doesn't cover yet (e.g. a closure nested in
            // `FilterMap<Walk, {closure}>`), so a run shows what to add next.
            let explain = |genargs: &rustc_public::ty::GenericArgs| -> String {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    explain_unhashable(tcx, rustc_internal::internal(tcx, genargs))
                }))
                .ok()
                .flatten()
                .unwrap_or_else(|| "<hash_args panicked or failed; see debug log>".to_string())
            };
            // Hashes one target/tag-site callee, or says why it can't.
            let hash_callee = |did: DefId, genargs: &Option<rustc_public::ty::GenericArgs>|
             -> Result<(DefPathHash, Option<Vec<DefPathHash>>), String> {
                let Some(method_hash) = to_hash(did) else {
                    return Err(format!("DefPathHash of {:?} unavailable", did));
                };
                match genargs {
                    None => Ok((method_hash, None)),
                    Some(g) => match to_genargs_hashes(g) {
                        Some(h) => Ok((method_hash, Some(h))),
                        None => Err(format!("{:?}: {}", did, explain(g))),
                    },
                }
            };

            let targets_for_stats = targets.clone();
            // Each analysis site's store key, for recording exact targets
            // after CHAmax (below).
            let mut site_keys: HashMap<(DefId, usize, rustc_public::ty::GenericArgs), rustc_verifopt::SiteKey> =
                HashMap::default();
            // A baseline (VERIFOPT_RTA / VERIFOPT_RUPTA) rewrites only from its
            // own complete sets: a site it didn't reach, or couldn't list
            // completely, isn't stored (stays the dyn call) - no CHA fallback,
            // and no CHAmax bound below. Only verifopt falls back.
            let baseline_mode = crate::rta::enabled();
            for ((defid, bb, caller_genargs), (_, ts)) in targets {
                if baseline_mode && !rta_exact.contains_key(&(defid, bb, caller_genargs.clone())) {
                    continue;
                }
                let Some(hash) = to_hash(defid) else {
                    continue;
                };

                // Unhashable caller args: record nothing for this site. The
                // rewrite side hashes the same (resolved) args with the same
                // function, fails identically, and leaves the call alone -
                // never falling back to a coarser key that could match a
                // different instantiation's entry.
                let Some(caller_genargs_hash) = to_genargs_hashes(&caller_genargs) else {
                    warn!(
                        "[verifopt][store] not rewriting {:?} bb{}: caller generic args not hashable: {}",
                        defid, bb, explain(&caller_genargs)
                    );
                    continue;
                };

                // All or nothing: silently dropping one unhashable target
                // (the old filter_map) could shrink a 2-target site to one,
                // which compute_edits turns into Edit::Single - a static call
                // to the wrong impl whenever the dropped one is the real
                // callee.
                let t_hashes: Result<Vec<(DefPathHash, Option<Vec<DefPathHash>>)>, String> = ts
                    .iter()
                    .map(|(did, genargs)| hash_callee(*did, genargs))
                    .collect();
                let t_hashes = match t_hashes {
                    Ok(t) => t,
                    Err(why) => {
                        warn!(
                            "[verifopt][store] not rewriting {:?} bb{}: target not hashable: {}",
                            defid, bb, why
                        );
                        continue;
                    }
                };

                record_crate(&mut store, defid);
                site_keys.insert((defid, bb, caller_genargs.clone()), (hash, bb, caller_genargs_hash.clone()));
                store.targets.insert((hash, bb, caller_genargs_hash), t_hashes);
            }

            for ((defid, bb, caller_genargs), plan) in tags {
                let TagPlan::Tagged(sites) = plan else {
                    continue;
                };
                if sites.is_empty() {
                    continue;
                }

                let Some(hash) = to_hash(defid) else {
                    continue;
                };

                let Some(caller_genargs_hash) = to_genargs_hashes(&caller_genargs) else {
                    // Already reported by the targets loop for the same site.
                    continue;
                };

                let mut next: u64 = 0;
                let mut assigned: HashMap<DefId, u64> = HashMap::default();

                // All or nothing, as for targets. Without a tags entry,
                // compute_edits falls back to Pointers (or leaves the call).
                let entry: Result<Vec<(usize, usize, u64, DefPathHash, Option<Vec<DefPathHash>>)>, String> =
                    sites
                        .iter()
                        .map(|(bb, stmt, did, genargs)| {
                            let tag = *assigned.entry(*did).or_insert_with(|| {
                                next += 1;
                                next - 1
                            });
                            let (hash, self_hashes) = hash_callee(*did, genargs)?;
                            Ok((*bb, *stmt, tag, hash, self_hashes))
                        })
                        .collect();
                let entry = match entry {
                    Ok(e) => e,
                    Err(why) => {
                        warn!(
                            "[verifopt][store] not tagging {:?} bb{} (falls back to pointer compares, if any): tag site not hashable: {}",
                            defid, bb, why
                        );
                        continue;
                    }
                };

                record_crate(&mut store, defid);
                store.tags.insert((hash, bb, caller_genargs_hash), entry);
            }

            store.shapes = SHAPES.snapshot();

            debug!(
                "[verifopt debug][store write check] CARGO_PRIMARY_PACKAGE={:?} store.targets.len()={} store.tags.len()={} store.shapes.len()={} crate={:?} path={:?}",
                std::env::var("CARGO_PRIMARY_PACKAGE"),
                store.targets.len(),
                store.tags.len(),
                store.shapes.len(),
                tcx.crate_name(LOCAL_CRATE),
                dep_rewrite_store_path(),
            );
            if std::env::var("CARGO_PRIMARY_PACKAGE").is_ok() {
                match store.to_json() {
                    Ok(json) => {
                        debug!(
                            "[verifopt debug][store write] serialized ok, {} bytes, writing to {:?}",
                            json.len(),
                            dep_rewrite_store_path(),
                        );
                        match std::fs::write(dep_rewrite_store_path(), json) {
                            Ok(()) => debug!("[verifopt debug][store write] fs::write succeeded"),
                            Err(e) => debug!("[verifopt debug][store write] fs::write FAILED: {:?}", e),
                        }
                    }
                    Err(e) => debug!("[verifopt debug][store write] Store::to_json FAILED: {:?}", e),
                }

                let primary_crate_id = tcx.stable_crate_id(LOCAL_CRATE);
                let needs_rewrite_pass = store
                    .targets
                    .keys()
                    .chain(store.tags.keys())
                    .any(|(hash, _bb, _caller_genargs)| hash.stable_crate_id() != primary_crate_id);

                // Always: compiled_instances ran this crate's partitioning
                // before the store existed, so this pass's partitioning has
                // none of the rewrite's edges; the second pass rebuilds it.
                let needs_rewrite_pass = needs_rewrite_pass || true;
                if needs_rewrite_pass {
                    let _ = std::fs::write(needs_rewrite_pass_marker_path(), "1");
                }
            }

            // `stats`, now with CHAmax per site. Last, because CHAmax makes rustc
            // monomorphize this crate, which must see the store just written
            // (the partitioning accounts for the rewrite's new calls from it).
            drop(store);
            let (chamax, manifest_shapes) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::chamax::compute(tcx, &targets_for_stats, &cha)
            }))
            .unwrap_or_default();

            // Provably single targets. Where CHAmax is complete and finds
            // exactly one instance in the whole program, that instance is the
            // only function the site can ever call - even where FSA lost the
            // receiver and fell back to CHA, whose impl-level candidates (no
            // generic args) the rewrite could otherwise only use as a guarded
            // `Pointers` with one candidate. Record it as an exact instance
            // (Store::exact: the function and its *own* generic args, from the
            // manifests, plus the shapes needed to decode them), which the
            // rewrite turns into a plain direct call ("single exact"). The
            // final crate's codegen reads the store after this point, and the
            // partitioning edges already cover the function (by DefPathHash).
            if std::env::var("CARGO_PRIMARY_PACKAGE").is_ok() {
                let mut store = crate::rewrite::store().lock().unwrap();
                let mut exact = 0usize;
                let mut exact_multi = 0usize;
                let max_candidates = crate::chamax::max_candidates();
                // Exact lists are recorded up to this many instances whatever
                // this build's K, so one store serves every K: a rewrite-only
                // build at a larger K (from a K=1 analysis's store) still finds
                // them, and the compiler skips a list longer than its own K.
                let exact_list_max = max_candidates.max(crate::knob!("VERIFOPT_EXACT_LIST_MAX", 8));
                for (key, c) in chamax.iter().filter(|_| !baseline_mode) {
                    // VTmax (CHAmax without vtable data, or under
                    // VERIFOPT_EXACT_FROM=chamax).
                    let Some((total, instances)) = c.exact_bound() else {
                        continue;
                    };
                    if c.not_applicable.is_some() || c.incomplete.is_some() {
                        continue;
                    }
                    let Some(site_key) = site_keys.get(key) else {
                        continue;
                    };
                    // The bound (complete CHAmax or VTmax) is sound on its own, so
                    // wherever it is smaller than the analysis's set it replaces it:
                    // a fallback site (the analysis's set is CHA's impls, or it never
                    // reached the site), or one where the analysis lists more -
                    // e.g. impls that are never compiled. With one instance the
                    // site is `single exact`; with 2..=K the instances become its
                    // targets, as exact instances (function + its own args), so the
                    // rewrite's K cap counts compiled instances, not impls.
                    let fsa_targets = targets_for_stats.get(key).map(|(_, t)| t);
                    let fallback = fsa_targets == cha.get(key).map(|(_, t)| t);
                    let fsa_len = fsa_targets.map_or(0, |t| t.len());
                    if instances.len() != total || total == 0 || (!fallback && total >= fsa_len && total > 1) {
                        continue;
                    }
                    // Both are bounds, so every function the bound names should be
                    // among the analysis's targets; one that isn't means the analysis
                    // missed a compiled target - a bug in it. The bound is used anyway.
                    if !fallback && let Some(fsa_targets) = fsa_targets {
                        let fsa_fns: crate::det::HashSet<Option<DefPathHash>> =
                            fsa_targets.iter().map(|(d, _)| to_hash(*d)).collect();
                        for (function, _) in instances {
                            if !fsa_fns.contains(&Some(*function)) {
                                warn!(
                                    "[verifopt][store] {:?} bb{}: analysis bug: the bound's instance \
                                     {:?} isn't among the analysis's targets {:?} - using the bound",
                                    key.0, key.1, function, fsa_targets
                                );
                            }
                        }
                    }
                    // 2..=K instances (not where the analysis planned tags: a tagged
                    // rewrite reads no vtable, which beats comparing slots).
                    // VERIFOPT_NO_EXACT_MULTI=1 turns this off, to measure it.
                    if total >= 2 {
                        if std::env::var_os("VERIFOPT_NO_EXACT_MULTI").is_none()
                            && !store.tags.contains_key(site_key)
                            && total <= exact_list_max
                            && instances.iter().all(|(_, args)| args.is_some())
                        {
                            store.targets.insert(site_key.clone(), instances.to_vec());
                            store.tags.remove(site_key);
                            store.exact.insert(site_key.clone());
                            exact_multi += 1;
                        }
                        continue;
                    }
                    let (function, Some(args)) = instances[0].clone() else {
                        continue;
                    };
                    store.targets.insert(site_key.clone(), vec![(function, Some(args))]);
                    store.tags.remove(site_key);
                    store.exact.insert(site_key.clone());
                    exact += 1;
                }
                // RTA's sets (VERIFOPT_RTA): exact instances, complete for the
                // site, so 1..=K of them are rewritten without a fallback - unless
                // the bound above already gave the site as few.
                let (mut rta_single, mut rta_multi) = (0usize, 0usize);
                for (key, instances) in &rta_exact {
                    let Some(site_key) = site_keys.get(key) else {
                        continue;
                    };
                    let n = instances.len();
                    if n == 0 || n > exact_list_max || store.tags.contains_key(site_key) {
                        continue;
                    }
                    if store.exact.contains(site_key) && store.targets.get(site_key).is_some_and(|t| t.len() <= n) {
                        continue;
                    }
                    store.targets.insert(site_key.clone(), instances.clone());
                    store.exact.insert(site_key.clone());
                    if n == 1 { rta_single += 1 } else { rta_multi += 1 }
                }
                if rta_single + rta_multi > 0 {
                    warn!("[verifopt][store] RTA: {rta_single} sites exact single, {rta_multi} with 2..={exact_list_max} exact instances");
                    eprintln!("verifopt: RTA: {rta_single} sites exact single, {rta_multi} with 2..={exact_list_max} exact instances (beyond the bound's)");
                }
                exact += rta_single;
                exact_multi += rta_multi;
                if exact + exact_multi > 0 {
                    for (hash, shape) in manifest_shapes {
                        store.shapes.entry(hash).or_insert(shape);
                    }
                    match store.to_json() {
                        Ok(json) => {
                            if let Err(e) = std::fs::write(dep_rewrite_store_path(), json) {
                                warn!("[verifopt][store] could not rewrite the store: {e:?}");
                            }
                        }
                        Err(e) => warn!("[verifopt][store] Store::to_json failed: {e:?}"),
                    }
                }
                warn!(
                    "[verifopt][store] {exact} sites recorded as exact single targets, {exact_multi} \
                     with 2..={exact_list_max} exact instances ({:?})",
                    crate::chamax::exact_from()
                );
            }

            let mut logger = crate::logger::VOLogger::new();
            let _ = logger.log_stats(&targets_for_stats, &cha, &chamax, &unreached);
            let _ = logger.log_text(&assumptions);
        });

        // Errors the analysis left behind: ICEs inside rustc queries it ran
        // (const eval, instance resolution) whose panics it caught and
        // survived - e.g. `expected type differs` in a stdarch const,
        // `failed to resolve drop_in_place::<..>` (erased-serde, Dec 7). They
        // say nothing about the program, but since the driver fails the build
        // on any error (bin/verifopt.rs), they would fail pass 1 after the
        // store is written. Discarded, with a warning; a real error before
        // the analysis is kept (the count is only reset if there was none).
        let errors_after = tcx.dcx().err_count();
        if errors_before == 0 && errors_after > 0 {
            warn!(
                "[verifopt] discarding {errors_after} error diagnostic(s) left by panics the analysis caught"
            );
            tcx.dcx().reset_err_count();
        }

        Compilation::Continue
    }
}

