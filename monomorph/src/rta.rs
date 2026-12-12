//! RTA baseline (`VERIFOPT_RTA=1`): rupta's Rapid Type Analysis
//! (`~/hack/rupta-port`, `pre_analysis::rta`) in place of the interpreter.
//!
//! RTA walks the program from its roots; a `dyn Trait` call reaches the
//! impls of the types whose vtable for that trait is created (an unsize cast,
//! or a vtable in a constant / static) in reachable code. Its targets are
//! instances, so every usable site goes into the store as exact instances
//! (`single exact` / `pointers exact`). Sites RTA doesn't reach, or can't
//! give a complete instance list for, keep their CHA candidates - CHAmax
//! decides them, as in CHAmax-only mode.
//!
//! Two modes, to tell rupta's RTA apart from what verifopt adds to it:
//! - `VERIFOPT_RTA=1` (any value but `ext`): rupta's RTA as published, from
//!   `main` (rupta's entry): vtables only from unsize casts in reachable
//!   bodies; constants, statics, drops and escaping functions not followed.
//! - `VERIFOPT_RTA=ext`: verifopt's extensions (`RapidTypeAnalysis::extended`)
//!   - the roots verifopt's analysis uses (`lang_start::<T>` around `main`)
//!   plus the panic handler, vtables / functions / statics in evaluated
//!   constants and statics, `Drop` terminators reaching drop glue (a `dyn`
//!   drop: every type cast to it), address-taken functions as roots.
//! The per-site bookkeeping (exact instances, unusable sites) is the same in
//! both.
//!
//! `VERIFOPT_RUPTA=ander` / `cs` / `cs:K`: rupta's pointer analyses as
//! published (Andersen; call-site sensitive, k = K, default 1 - contexts
//! unioned per site) instead, from rupta's entry. Same export and store path;
//! like the analysis, assumed sound.
//!
//! `VERIFOPT_ROOTS=shared` gives RTA, rupta and verifopt's own analysis the
//! same roots (`shared_roots`); unset, each starts where it does by itself.

extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_public;
extern crate rustc_span;
extern crate rustc_verifopt;

use crate::det::HashMap;

use rustc_interface::interface::Compiler;
use rustc_middle::ty::{Instance, TyCtxt, TypingEnv};
use rustc_public::{DefId, rustc_internal, ty::GenericArgs};
use rustc_span::def_id::DefPathHash;
use rustc_verifopt::{ShapeRegistry, hash_args};

pub type SiteKey = (DefId, usize, GenericArgs);
pub type ExactTargets = Vec<(DefPathHash, Option<Vec<DefPathHash>>)>;

pub struct RtaResult {
    /// Usable sites: the impl functions RTA's instances belong to (for the
    /// stats, in place of FSA's set) and the instances themselves (store).
    pub sites: HashMap<SiteKey, (Vec<(DefId, Option<GenericArgs>)>, ExactTargets)>,
    /// Reached sites without a complete instance list, with the reason.
    pub poisoned: HashMap<SiteKey, String>,
    /// The functions the analysis reached (missed.rs, VERIFOPT_MISSED).
    pub reached: Vec<(DefId, GenericArgs)>,
}

pub fn enabled() -> bool {
    std::env::var_os("VERIFOPT_RTA").is_some_and(|v| !v.is_empty()) || rupta_mode().is_some()
}

/// `VERIFOPT_RUPTA`: None (off), Some(None) = Andersen, Some(Some(k)) =
/// call-site sensitive with depth k.
fn rupta_mode() -> Option<Option<u32>> {
    let v = std::env::var("VERIFOPT_RUPTA").ok()?;
    match v.as_str() {
        "" => None,
        "ander" | "andersen" => Some(None),
        "cs" => Some(Some(1)),
        _ => match v.strip_prefix("cs:").and_then(|k| k.parse().ok()) {
            Some(k) => Some(Some(k)),
            None => panic!("VERIFOPT_RUPTA={v:?}: expected ander, cs or cs:K"),
        },
    }
}

/// `VERIFOPT_ROOTS=shared`: every analysis (verifopt, RTA, rupta) starts from
/// the same roots (`shared_roots`) instead of its own default - an even
/// baseline. Unset / `own`: each its published default (RTA and rupta: `main`
/// or --entry-func; verifopt: std's runtime entry). `VERIFOPT_RTA=ext` implies
/// the shared roots.
pub fn roots_shared() -> bool {
    match std::env::var("VERIFOPT_ROOTS").as_deref() {
        Ok("shared") => true,
        Ok("") | Ok("own") | Err(_) => false,
        Ok(v) => panic!("VERIFOPT_ROOTS={v:?}: expected shared or own"),
    }
}

/// The panic handler (`panic_impl` lang item - the crate's `#[panic_handler]`
/// or std's `begin_panic_handler`), when it has MIR: core reaches it only
/// through a foreign declaration, so no analysis sees it from `main`.
pub fn panic_root(tcx: TyCtxt<'_>) -> Option<rustc_span::def_id::DefId> {
    tcx.lang_items().panic_impl().filter(|d| tcx.is_mir_available(*d))
}

/// `VERIFOPT_FALLBACK=rta`: verifopt's analysis falls back to (extended,
/// shared-roots) RTA's sets before CHA (rewrite.rs; implies
/// VERIFOPT_COMPILED_ONLY). Unset / `cha`: CHA, as before.
/// On by default since Nov 23 (core-verifopt); `VERIFOPT_FALLBACK=cha` is the
/// earlier analysis (unknown receivers and sites left at CHA keep CHA's
/// candidates), for comparisons.
pub fn fallback_rta() -> bool {
    match std::env::var("VERIFOPT_FALLBACK").as_deref() {
        Ok("rta") | Ok("") | Err(_) => true,
        Ok("cha") => false,
        Ok(v) => panic!("VERIFOPT_FALLBACK={v:?}: expected rta or cha"),
    }
}

/// `VERIFOPT_RTA=ext`: verifopt's extensions on (see the module docs).
pub fn extended() -> bool {
    std::env::var_os("VERIFOPT_RTA").is_some_and(|v| v == "ext")
}

/// The shared roots: with --entry-func that function, else std's
/// `lang_start::<T>` and `main` (a root of its own: `lang_start` gets `main`
/// as an `fn() -> T` parameter, which RTA and rupta give no value), else the
/// analysis context's entry; plus the panic handler (`panic_root`).
fn shared_roots<'tcx>(
    tcx: TyCtxt<'tcx>,
    entry_func: &str,
    entry_point: rustc_span::def_id::DefId,
) -> Vec<(rustc_span::def_id::DefId, rustc_middle::ty::GenericArgsRef<'tcx>)> {
    let mut roots = Vec::new();
    let env = TypingEnv::fully_monomorphized();
    if !entry_func.is_empty() {
        roots.push((entry_point, tcx.mk_args(&[])));
    } else if let Some((main_def, _)) = tcx.entry_fn(()) {
        roots.push((main_def, tcx.mk_args(&[])));
        if let Some(start) = tcx.lang_items().start_fn() {
            let ret = tcx.instantiate_bound_regions_with_erased(tcx.fn_sig(main_def).instantiate_identity().output());
            if let Ok(Some(inst)) = Instance::try_resolve(tcx, env, start, tcx.mk_args(&[ret.into()])) {
                roots.push((inst.def_id(), inst.args));
            }
        }
    } else {
        roots.push((entry_point, tcx.mk_args(&[])));
    }
    if let Some(panic_impl) = panic_root(tcx) {
        roots.push((panic_impl, tcx.mk_args(&[])));
    }
    roots
}

pub fn run<'tcx>(compiler: &Compiler, tcx: TyCtxt<'tcx>, entry_func: &str, shapes: &ShapeRegistry) -> RtaResult {
    let options = rupta::util::options::AnalysisOptions { entry_func: entry_func.to_string(), ..Default::default() };
    let mut result = RtaResult { sites: HashMap::default(), poisoned: HashMap::default(), reached: Vec::new() };
    let Some(mut acx) = rupta::mir::analysis_context::AnalysisContext::new(&compiler.sess, tcx, options) else {
        eprintln!("verifopt: RTA: no entry point; every site keeps its CHA candidates");
        return result;
    };
    let shared = roots_shared() || extended();
    // Own roots: where RTA / rupta start by themselves - their entry (`main`,
    // or --entry-func).
    let roots = if shared {
        shared_roots(tcx, entry_func, acx.entry_point)
    } else {
        vec![(acx.entry_point, tcx.mk_args(&[]))]
    };
    let roots_name = if shared { "shared roots" } else { "own entry" };
    if let Some(mode) = rupta_mode() {
        use rupta::pta::PointerAnalysis;
        acx.roots = roots;
        use rupta::pta::strategies::context_strategy::KCallSiteSensitive;
        let now = std::time::Instant::now();
        let (name, sites, reached) = match mode {
            None => {
                let mut pta = rupta::pta::andersen::AndersenPTA::new(&mut acx);
                pta.analyze();
                ("Andersen".to_string(), pta.dyn_sites(), pta.reached_funcs())
            }
            Some(k) => {
                let mut pta = rupta::pta::context_sensitive::ContextSensitivePTA::new(
                    &mut acx,
                    KCallSiteSensitive::new(k as usize),
                );
                pta.analyze();
                (format!("call-site sensitive, k={k}"), pta.dyn_sites(), pta.reached_funcs())
            }
        };
        result.reached = stable_funcs(reached);
        eprintln!("verifopt: rupta ({name}, {roots_name}): {} dyn call sites, {:?}", sites.len(), now.elapsed());
        export(tcx, sites, shapes, &mut result);
        return result;
    }
    let extended = extended();
    let mut rta = rupta::pre_analysis::rta::rta::RapidTypeAnalysis::new(&mut acx);
    rta.extended = extended;
    rta.analyze_from(&roots);
    let sites = rta.dyn_sites();
    result.reached = stable_funcs(rta.reached_funcs());
    eprintln!(
        "verifopt: RTA ({}, {roots_name}): {} reachable functions, {} dyn call sites, {:?}",
        if extended { "extended" } else { "plain" },
        rta.visited_functions.len(),
        sites.len(),
        rta.analysis_time
    );
    export(tcx, sites, shapes, &mut result);
    result
}

/// Instances (internal) as rustc_public (DefId, args); unconvertible ones left out.
fn stable_funcs<'tcx>(funcs: Vec<(rustc_span::def_id::DefId, rustc_middle::ty::GenericArgsRef<'tcx>)>) -> Vec<(DefId, GenericArgs)> {
    funcs
        .into_iter()
        .filter_map(|(d, a)| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let inst = rustc_internal::stable(Instance::new_raw(d, a));
                (rustc_public::CrateDef::def_id(&inst.def), inst.args())
            }))
            .ok()
        })
        .collect()
}

/// Extended RTA from the shared roots, as the reach graph missed.rs follows
/// (rupta's ReachGraph).
pub fn reach_graph<'tcx>(
    compiler: &Compiler,
    tcx: TyCtxt<'tcx>,
    entry_func: &str,
) -> Option<rupta::pre_analysis::rta::rta::ReachGraph<'tcx>> {
    let options = rupta::util::options::AnalysisOptions { entry_func: entry_func.to_string(), ..Default::default() };
    let mut acx = rupta::mir::analysis_context::AnalysisContext::new(&compiler.sess, tcx, options)?;
    let roots = shared_roots(tcx, entry_func, acx.entry_point);
    let mut rta = rupta::pre_analysis::rta::rta::RapidTypeAnalysis::new(&mut acx);
    rta.extended = true;
    rta.analyze_from(&roots);
    Some(rta.reach_graph())
}

/// RTA's concrete types per `dyn` type (auto traits stripped, regions
/// erased): the VERIFOPT_FALLBACK=rta lookup's table.
pub type DynTypes<'tcx> = HashMap<rustc_middle::ty::Ty<'tcx>, Vec<rustc_middle::ty::Ty<'tcx>>>;

/// The analysis's fallback RTA (VERIFOPT_FALLBACK=rta): extended RTA from the
/// shared roots, whatever VERIFOPT_RTA / VERIFOPT_ROOTS say - its per-site
/// exact instances (for sites the analysis leaves at CHA or never reaches)
/// and its concrete types per `dyn` type (for unknown receivers inside the
/// analysis, `lookup`).
pub fn run_fallback<'tcx>(
    compiler: &Compiler,
    tcx: TyCtxt<'tcx>,
    entry_func: &str,
    shapes: &ShapeRegistry,
) -> (RtaResult, DynTypes<'tcx>) {
    let options = rupta::util::options::AnalysisOptions { entry_func: entry_func.to_string(), ..Default::default() };
    let mut result = RtaResult { sites: HashMap::default(), poisoned: HashMap::default(), reached: Vec::new() };
    let Some(mut acx) = rupta::mir::analysis_context::AnalysisContext::new(&compiler.sess, tcx, options) else {
        eprintln!("verifopt: fallback RTA: no entry point; the fallback stays CHA");
        return (result, HashMap::default());
    };
    let roots = shared_roots(tcx, entry_func, acx.entry_point);
    let mut rta = rupta::pre_analysis::rta::rta::RapidTypeAnalysis::new(&mut acx);
    rta.extended = true;
    rta.analyze_from(&roots);
    let sites = rta.dyn_sites();
    let types: DynTypes<'tcx> = rta
        .dynamic_to_possible_concrete_types
        .iter()
        .map(|(d, cs)| (*d, cs.iter().copied().collect()))
        .collect();
    eprintln!(
        "verifopt: fallback RTA (extended, shared roots): {} reachable functions, {} dyn call sites, {} dyn types, {:?}",
        rta.visited_functions.len(),
        sites.len(),
        types.len(),
        rta.analysis_time
    );
    export(tcx, sites, shapes, &mut result);
    (result, types)
}

/// For a dispatch (the trait method and the call's generic args, `Self` the
/// `dyn` type), RTA's exact instances as simulate_static_calls takes
/// candidates: (function, its instance args, is a closure). None when RTA
/// never saw that `dyn` type or one of its types' vtable slot isn't a plain
/// item (a fn item or fn pointer as `dyn Fn`, a shim) - the caller keeps CHA.
pub fn lookup<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &DynTypes<'tcx>,
    method: &DefId,
    genargs: &GenericArgs,
) -> Option<Vec<(DefId, Option<GenericArgs>, bool)>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let method = rustc_internal::internal(tcx, *method);
        let args = rustc_internal::internal(tcx, genargs);
        let self_ty = args.types().next()?;
        let dyn_ty =
            rupta::util::type_util::strip_auto_traits(tcx, tcx.erase_and_anonymize_regions(self_ty));
        if std::env::var_os("VERIFOPT_TRACE_RTA_LOOKUP").is_some() {
            eprintln!("[verifopt rta lookup] {method:?} self={dyn_ty:?} known={}: {:?}", types.contains_key(&dyn_ty), types.keys().collect::<Vec<_>>());
        }
        let concretes = types.get(&dyn_ty)?;
        let env = TypingEnv::fully_monomorphized();
        let mut out = Vec::new();
        for c in concretes {
            let mut replaced = args.to_vec();
            replaced[0] = (*c).into();
            // RTA's list can hold a type that doesn't implement the trait
            // (`NonNull<dyn Fn(..)>` beside the closures cast to `dyn Fn(..)`:
            // rupta records the pointer of `Box`'s inner unsize coercion).
            // It can't be behind the object - skipped; resolving it for the
            // vtable is a span_bug, which made the whole lookup fail.
            if !matches!(Instance::try_resolve(tcx, env, method, tcx.mk_args(&replaced)), Ok(Some(_))) {
                continue;
            }
            let inst = Instance::expect_resolve_for_vtable(tcx, env, method, tcx.mk_args(&replaced), rustc_span::DUMMY_SP);
            if !matches!(inst.def, rustc_middle::ty::InstanceKind::Item(_)) {
                if std::env::var_os("VERIFOPT_TRACE_RTA_LOOKUP").is_some() {
                    eprintln!("[verifopt rta lookup] not an item: {c:?} -> {:?}", inst.def);
                }
                return None;
            }
            let closure = tcx.is_closure_like(inst.def_id());
            let st = rustc_internal::stable(inst);
            let entry = (rustc_public::CrateDef::def_id(&st.def), Some(st.args()), closure);
            if !out.contains(&entry) {
                out.push(entry);
            }
        }
        Some(out)
    }))
    .ok()
    .flatten()
}

/// RTA's / rupta's sites into the store's terms.
fn export<'tcx>(
    tcx: TyCtxt<'tcx>,
    sites: Vec<rupta::pre_analysis::rta::rta::RtaDynSite<'tcx>>,
    shapes: &ShapeRegistry,
    result: &mut RtaResult,
) {
    let hash = |args| hash_args(tcx, args, shapes);
    // Through an Instance: rustc_public converts instances, not bare DefIds.
    let stable = |def, args| {
        let inst = rustc_internal::stable(Instance::new_raw(def, args));
        (rustc_public::CrateDef::def_id(&inst.def), inst.args())
    };
    let mut unhashable = 0usize;
    for site in sites {
        let (caller, caller_args) = stable(site.caller, site.caller_args);
        let key = (caller, site.bb, caller_args);
        if let Some(why) = site.poisoned {
            result.poisoned.insert(key, why);
            continue;
        }
        let mut impls: Vec<(DefId, Option<GenericArgs>)> = Vec::new();
        let mut exact: ExactTargets = Vec::new();
        let mut ok = true;
        for (def, args) in site.targets {
            let d = stable(def, args).0;
            if !impls.iter().any(|(i, _)| *i == d) {
                impls.push((d, None));
            }
            match hash(args) {
                Some(h) => exact.push((tcx.def_path_hash(def), Some(h))),
                None => ok = false,
            }
        }
        if !ok {
            unhashable += 1;
            result.poisoned.insert(key, "target args not hashable".to_string());
            continue;
        }
        result.sites.insert(key, (impls, exact));
    }
    if unhashable > 0 {
        eprintln!("verifopt: RTA: {unhashable} sites with unhashable target args keep their CHA candidates");
    }
}
