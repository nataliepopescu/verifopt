//! Missed-site attribution (`VERIFOPT_MISSED=1`): for every compiled dispatch
//! site, whether the analysis reached it and, if not, why. Reachability
//! itself is approximated with extended RTA from the shared roots (rta.rs):
//! a site RTA doesn't reach either is taken to be dead code. For the rest,
//! RTA's reach graph is followed from the functions the analysis walked: each
//! edge out of the walk into a function the analysis never walked is
//! classified by why the analysis didn't follow it (an unknown closure
//! receiver, a call answered from its signature, a `Drop`, a root it doesn't
//! have, a block it pruned), and every function only reachable beyond such an
//! edge inherits that cause (the nearest edge; ties go to the lower category).
//! Results: a `Missed:` line per site in the stats and `missed_sites.csv`.
extern crate rustc_interface;
extern crate rustc_middle;

use std::cell::RefCell;
use std::collections::VecDeque;
use crate::det::{HashMap, HashSet};
use std::io::Write;

use rustc_interface::interface::Compiler;
use rustc_middle::ty::{Instance as RInstance, TyCtxt};
use rustc_public::mir::mono::Instance;
use rustc_public::ty::{GenericArgs, Span};
use rustc_public::{CrateDef, DefId, rustc_internal};

use crate::assumptions::Reason;

pub type SiteKey = (DefId, usize, GenericArgs);
type FnKey = (DefId, GenericArgs);

/// The categories, as numbered on the dashboard (0: reached).
pub const CATEGORIES: [&str; 8] = [
    "Reached",
    "RTA-approx dead code",
    "Unknown closure receivers",
    "Signature fallback",
    "Missing analysis (BUG)",
    "Other entry points",
    "Incorrect branch pruning (BUG)",
    "Bookkeeping issues (BUG)",
];

pub fn enabled() -> bool {
    std::env::var_os("VERIFOPT_MISSED").is_some_and(|v| !v.is_empty())
}

/// Whether the interpreter records walked blocks (note_block): for the
/// attribution, and for caller completeness (`incomplete_callers`), which the
/// RTA fallback uses.
pub fn recording() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| enabled() || crate::rta::fallback_rta())
}

thread_local! {
    /// Per walked instance, the blocks its walks visited (interp.rs
    /// visit_body).
    static WALKED: RefCell<HashMap<FnKey, HashSet<usize>>> = RefCell::new(HashMap::default());
    /// Per site: (category, sub-category), for the stats' `Missed:` lines.
    pub static MISSED: RefCell<HashMap<SiteKey, (usize, String)>> = RefCell::new(HashMap::default());
    /// Sites whose set the caller-completeness rule replaced (rewrite.rs),
    /// with the cause of the unanalyzed path into their function, for the
    /// stats' `Callers:` lines.
    pub static INCOMPLETE: RefCell<HashMap<SiteKey, String>> = RefCell::new(HashMap::default());
}

/// A block of `inst` was walked.
pub fn note_block(inst: &Instance, bb: usize) {
    WALKED.with(|w| {
        w.borrow_mut().entry((inst.def.def_id(), inst.args())).or_default().insert(bb);
    });
}

/// Why the analysis didn't follow an edge of RTA's graph out of its walk.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cause(usize, String);

/// The edges of RTA's reach graph out of the analysis's walk, each with why
/// the analysis didn't follow it (`frontier`), and what attribution and
/// caller completeness need besides.
struct Frontier {
    funcs: Vec<Option<FnKey>>,
    index: HashMap<FnKey, usize>,
    walked: HashMap<FnKey, HashSet<usize>>,
    walked_defs: HashSet<DefId>,
    /// (unwalked function the edge enters, cause)
    frontier: Vec<(usize, Cause)>,
    /// The call edges out of the walk, for missed_edges.csv.
    edges: Vec<(String, usize, String, Cause)>,
    /// Successors in the reach graph (calls and other edges).
    succ: HashMap<usize, Vec<usize>>,
}

/// Classifies every site of `targets` (every compiled dispatch site; the
/// analysis's sets, CHA's for the sites in `unreached`) and records the
/// result (MISSED, missed_sites.csv next to the stats).
pub fn attribute<'tcx>(
    compiler: &Compiler,
    tcx: TyCtxt<'tcx>,
    entry_func: &str,
    targets: &HashMap<SiteKey, (Span, Vec<(DefId, Option<GenericArgs>)>)>,
    unreached: &HashSet<SiteKey>,
    // A baseline (RTA / rupta, rta.rs): the functions it reached - its
    // "walked" set, every block of them - in place of the interpreter's.
    baseline: Option<&[(DefId, GenericArgs)]>,
) {
    let Some(graph) = crate::rta::reach_graph(compiler, tcx, entry_func) else {
        eprintln!("verifopt: missed sites: no RTA graph (no entry point)");
        return;
    };
    let graph_len = graph.funcs.len();
    let Frontier { funcs, index, walked, walked_defs, frontier, edges, succ } = frontier(graph, targets, unreached, baseline);
    let is_walked = |i: usize| funcs[i].as_ref().is_some_and(|k| walked.contains_key(k));
    // Propagate: nearest frontier edge first, then the lower category.
    let mut frontier = frontier;
    frontier.sort_by(|a, b| a.1.cmp(&b.1));
    let mut label: HashMap<usize, Cause> = HashMap::default();
    let mut queue: VecDeque<usize> = VecDeque::new();
    for (n, c) in frontier {
        if !label.contains_key(&n) {
            label.insert(n, c);
            queue.push_back(n);
        }
    }
    while let Some(n) = queue.pop_front() {
        let c = label[&n].clone();
        for &m in succ.get(&n).into_iter().flatten() {
            if is_walked(m) || label.contains_key(&m) {
                continue;
            }
            label.insert(m, c.clone());
            queue.push_back(m);
        }
    }
    let baseline_mode = baseline.is_some();
    // Classify the sites.
    let mut out: HashMap<SiteKey, (usize, String)> = HashMap::default();
    for key in targets.keys() {
        let caller: FnKey = (key.0, key.2.clone());
        let c = if !unreached.contains(key) {
            Cause(0, "reached".into())
        } else if baseline_mode && walked.contains_key(&caller) {
            Cause(2, "reached, no usable target set (empty points-to or incomplete list)".into())
        } else if let Some(blocks) = walked.get(&caller) {
            if blocks.contains(&key.1) {
                Cause(7, "site's block walked, site not recorded".into())
            } else {
                Cause(6, "site's block never walked in a walked function".into())
            }
        } else if let Some(&i) = index.get(&caller) {
            match label.get(&i) {
                Some(c) => c.clone(),
                None => Cause(7, "reached by RTA, no path explained".into()),
            }
        } else if walked_defs.contains(&key.0) {
            // Another instance of the function was walked, but RTA doesn't
            // reach this one either: dead for this program (e.g. a library's
            // generic instance only its other users need).
            Cause(1, "not reached by RTA (another instance of the function was walked)".into())
        } else {
            Cause(1, "not reached by RTA".into())
        };
        out.insert(key.clone(), (c.0, c.1));
    }
    // CSV next to the stats.
    let path = crate::rewrite::stats_path().with_file_name("missed_sites.csv");
    if let Ok(mut f) = std::fs::File::create(&path) {
        let _ = writeln!(f, "caller,bb,span,category,category_name,subcategory");
        let mut rows: Vec<_> = out.iter().collect();
        rows.sort_by_key(|(k, (c, s))| (*c, s.clone(), k.0.name(), k.1));
        for (k, (c, s)) in rows {
            let span = targets.get(k).map(|(sp, _)| sp.diagnostic()).unwrap_or_default();
            let _ = writeln!(f, "{},{},{},{},{},{}", csv(&k.0.name()), k.1, csv(&span), c, csv(CATEGORIES[*c]), csv(s));
        }
    }
    if let Ok(mut f) = std::fs::File::create(path.with_file_name("missed_edges.csv")) {
        let _ = writeln!(f, "caller,bb,callee,category,subcategory");
        for (a, bb, b, c) in &edges {
            let _ = writeln!(f, "{},{bb},{},{},{}", csv(a), csv(b), c.0, csv(&c.1));
        }
    }
    let mut counts = [0usize; 8];
    for (c, _) in out.values() {
        counts[*c] += 1;
    }
    eprintln!(
        "verifopt: missed sites ({} sites, RTA reaches {} functions, the analysis walked {}): {}",
        out.len(),
        graph_len,
        walked.len(),
        CATEGORIES.iter().zip(counts).map(|(n, c)| format!("{n} {c}")).collect::<Vec<_>>().join(", ")
    );
    MISSED.with(|m| *m.borrow_mut() = out);
}

/// Caller completeness: an analysis site's set is the union over the calls
/// of its function the analysis walked, so it is complete only if every path
/// into that function was analyzed. Returns the function instances some path
/// from code the analysis didn't analyze reaches (RTA's reach graph), with
/// that path's cause: the edges out of the walk whose cause is a gap (unknown
/// receivers 2, calls answered from the signature 3, drops 4, other roots 5,
/// bookkeeping 7) - not the ones the analysis excluded (its target sets 1,
/// pruned blocks 6) - and everything reachable from their targets, walked
/// functions included (a walk saw only some of their arguments). None
/// without RTA's graph.
pub fn incomplete_callers<'tcx>(
    compiler: &Compiler,
    tcx: TyCtxt<'tcx>,
    entry_func: &str,
    targets: &HashMap<SiteKey, (Span, Vec<(DefId, Option<GenericArgs>)>)>,
    unreached: &HashSet<SiteKey>,
) -> Option<HashMap<FnKey, String>> {
    let graph = crate::rta::reach_graph(compiler, tcx, entry_func)?;
    let Frontier { funcs, mut frontier, succ, .. } = frontier(graph, targets, unreached, None);
    frontier.retain(|(_, c)| matches!(c.0, 2 | 3 | 4 | 5 | 7));
    frontier.sort_by(|a, b| a.1.cmp(&b.1));
    let mut label: HashMap<usize, String> = HashMap::default();
    let mut queue: VecDeque<usize> = VecDeque::new();
    for (n, c) in frontier {
        if !label.contains_key(&n) {
            label.insert(n, format!("{} {}; {}", c.0, CATEGORIES[c.0], c.1));
            queue.push_back(n);
        }
    }
    while let Some(n) = queue.pop_front() {
        let c = label[&n].clone();
        for &m in succ.get(&n).into_iter().flatten() {
            if !label.contains_key(&m) {
                label.insert(m, c.clone());
                queue.push_back(m);
            }
        }
    }
    Some(label.into_iter().filter_map(|(i, c)| Some((funcs[i].clone()?, c))).collect())
}

fn frontier<'tcx>(
    graph: rupta::pre_analysis::rta::rta::ReachGraph<'tcx>,
    targets: &HashMap<SiteKey, (Span, Vec<(DefId, Option<GenericArgs>)>)>,
    unreached: &HashSet<SiteKey>,
    baseline: Option<&[(DefId, GenericArgs)]>,
) -> Frontier {
    let stable = |def, args| -> Option<FnKey> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let inst = rustc_internal::stable(RInstance::new_raw(def, args));
            (inst.def.def_id(), inst.args())
        }))
        .ok()
    };
    let funcs: Vec<Option<FnKey>> = graph.funcs.iter().map(|(d, a)| stable(*d, a)).collect();
    let index: HashMap<FnKey, usize> = funcs.iter().enumerate().filter_map(|(i, k)| Some((k.clone()?, i))).collect();
    let baseline_mode = baseline.is_some();
    let mut walked: HashMap<FnKey, HashSet<usize>> = match baseline {
        Some(reached) => reached.iter().map(|k| (k.clone(), HashSet::default())).collect(),
        None => WALKED.with(|w| w.borrow().clone()),
    };
    // A closure the interpreter reached through a dispatch is keyed with the
    // closure's own generic args followed by the dispatched method's (`Self`
    // the `dyn Fn` type, the argument tuple); RTA keys it by its own args
    // only. Same instance, same body: a walked key whose args start with
    // RTA's counts as RTA's instance walked. (Without this, every closure
    // reached by dispatch looked unwalked - "walked with other generic args"
    // - and its callees incomplete.)
    {
        let mut by_def: HashMap<DefId, Vec<(GenericArgs, HashSet<usize>)>> = HashMap::default();
        for ((d, a), b) in &walked {
            by_def.entry(*d).or_default().push((a.clone(), b.clone()));
        }
        for k in funcs.iter().flatten() {
            if walked.contains_key(k) || !k.0.name().contains("{closure") {
                continue;
            }
            let mut blocks: Option<HashSet<usize>> = None;
            for (wa, wb) in by_def.get(&k.0).into_iter().flatten() {
                if wa.0.len() > k.1.0.len() && wa.0[..k.1.0.len()] == k.1.0[..] {
                    blocks.get_or_insert_with(HashSet::default).extend(wb.iter().copied());
                }
            }
            if let Some(b) = blocks {
                walked.insert(k.clone(), b);
            }
        }
    }
    let walked_defs: HashSet<DefId> = walked.keys().map(|(d, _)| *d).collect();
    let is_walked = |i: usize| funcs[i].as_ref().is_some_and(|k| walked.contains_key(k));
    let name = |i: usize| funcs[i].as_ref().map_or_else(|| "?".to_string(), |(d, _)| d.name());
    let is_closure = |i: usize| name(i).contains("{closure");
    // Calls the analysis answered from the callee's signature, by callee name.
    let reasons = crate::assumptions::reasons_by_name();
    let signature_reason = |i: usize| -> Option<&'static str> {
        reasons.get(&name(i))?.iter().find(|r| {
            matches!(
                r,
                Reason::NoMir
                    | Reason::Intrinsic
                    | Reason::RecursionCut
                    | Reason::DepthLimit
                    | Reason::NonMonomorphicArgs
                    | Reason::ArgsMismatch
                    | Reason::UnresolvedInstance
                    | Reason::VirtualInstance
                    | Reason::CandidatePanicked
                    | Reason::Stub
                    | Reason::MegamorphicCut
            )
        }).map(|r| r.label())
    };
    // A dispatch site's set as the analysis recorded it (a function, with
    // its instance args where the analysis knew them - closures), and whether
    // an unknown receiver contributed to it.
    let site_set = |caller: &FnKey, bb: usize| -> Option<(Vec<(DefId, Option<GenericArgs>)>, bool)> {
        let key = (caller.0, bb, caller.1.clone());
        let (_, set) = targets.get(&key)?;
        // An empty receiver (a value the analysis lost: CHA fallback) is
        // unknown too - its set doesn't exclude what RTA has.
        let unknown = crate::SITE_PROVENANCE
            .with(|p| p.borrow().get(&key).is_some_and(|p| !p.unknown_receiver.is_empty() || p.empty_fallback));
        Some((set.clone(), unknown))
    };
    // The cause of each edge out of the walk.
    let mut frontier: Vec<(usize, Cause)> = Vec::new();
    // The call edges out of the walk, for missed_edges.csv.
    let mut edges: Vec<(String, usize, String, Cause)> = Vec::new();
    for (from, bb, to, kind) in &graph.calls {
        let (from, to) = (*from, *to);
        if !is_walked(from) || is_walked(to) {
            continue;
        }
        let caller = funcs[from].clone().unwrap();
        // A baseline doesn't prune: every block of a function it reached.
        let visited = baseline_mode || walked.get(&caller).is_some_and(|b| b.contains(bb));
        let cause = if !visited {
            Cause(6, "call's block never walked in a walked function".into())
        } else {
            use rupta::mir::call_site::CallType;
            match kind {
                CallType::DynamicDispatch | CallType::DynamicFnTrait => {
                    let callee_def = funcs[to].as_ref().map(|k| k.0);
                    // In the set: the function recorded without args (any
                    // instance), or with exactly this instance's args.
                    let in_set = |set: &[(DefId, Option<GenericArgs>)]| {
                        funcs[to].as_ref().is_some_and(|(d, a)| set.iter().any(|(sd, sa)| sd == d && sa.as_ref().is_none_or(|sa| sa == a)))
                    };
                    let other_instance = |set: &[(DefId, Option<GenericArgs>)]| callee_def.is_some_and(|d| set.iter().any(|(sd, _)| *sd == d));
                    let key = (caller.0, *bb, caller.1.clone());
                    if baseline_mode {
                        // A baseline's set: complete where it has one; a site
                        // without one (empty points-to, an incomplete list)
                        // stays unreached.
                        match site_set(&caller, *bb) {
                            _ if unreached.contains(&key) => {
                                Cause(2, "no usable target set at the dispatch (empty points-to or incomplete list)".into())
                            }
                            Some((set, _)) if in_set(&set) => Cause(7, "dispatch target not reached by the analysis".into()),
                            Some(_) => Cause(1, "excluded by the analysis's target set (RTA over-approximates)".into()),
                            None => Cause(7, "dispatch in a reached function, site not recorded".into()),
                        }
                    } else {
                    match site_set(&caller, *bb) {
                        Some((set, _)) if !in_set(&set) && other_instance(&set) => {
                            Cause(1, "excluded by the analysis's target set: only another instance of the target reaches the site".into())
                        }
                        Some((set, unknown)) if in_set(&set) => match signature_reason(to) {
                            Some(r) => Cause(3, format!("dispatch candidate answered from its signature: {r}")),
                            // An unknown receiver lists bare impls (CHA's, e.g.
                            // `<Box<F> as Fn>::call`): only the instances its
                            // values or the compiled-instance expansion gave
                            // were simulated, not this one.
                            None if unknown => Cause(2, "unknown receiver: the candidate simulated for other instances only".into()),
                            None if callee_def.is_some_and(|d| walked_defs.contains(&d)) => {
                                Cause(7, "dispatch candidate walked with other generic args".into())
                            }
                            None => Cause(7, if unknown { "unknown receiver: candidate not simulated" } else { "dispatch candidate not simulated" }.into()),
                        },
                        Some((_, true)) if is_closure(to) => Cause(2, "unknown dyn Fn receiver (closures never candidates)".into()),
                        Some((_, true)) => Cause(2, "unknown receiver".into()),
                        Some((_, false)) => Cause(1, "excluded by the analysis's target set (RTA over-approximates)".into()),
                        None => Cause(7, "dispatch in a walked block, site not recorded".into()),
                    }
                    }
                }
                CallType::FnPtr => Cause(3, "fn-pointer call (callee not followed)".into()),
                CallType::StaticDispatch if baseline_mode => Cause(7, "static call not followed by the analysis".into()),
                CallType::StaticDispatch => match signature_reason(to) {
                    Some(r) => Cause(3, r.to_string()),
                    None if funcs[to].as_ref().is_some_and(|k| walked_defs.contains(&k.0)) => {
                        Cause(7, "callee walked with other generic args".into())
                    }
                    None if is_closure(to) => Cause(2, "closure called through a shim or fn pointer, not followed".into()),
                    None => Cause(7, "static call not followed (unexplained)".into()),
                },
            }
        };
        if std::env::var_os("VERIFOPT_TRACE_MISSED_ARGS").is_some() && cause.0 == 7 {
            if let Some((d, a)) = &funcs[to] {
                let walked_args: Vec<_> = walked.keys().filter(|(wd, _)| wd == d).map(|(_, wa)| wa.clone()).collect();
                eprintln!("[verifopt missed args] {}: RTA {a:?}\n  walked {walked_args:?}", d.name());
            }
        }
        edges.push((name(from), *bb, name(to), cause.clone()));
        frontier.push((to, cause));
    }
    use rupta::pre_analysis::rta::rta::ReachKind;
    for (from, to, kind) in &graph.other {
        let to = *to;
        if is_walked(to) {
            continue;
        }
        let cause = match (kind, from) {
            (ReachKind::Root, _) => Cause(5, format!("root the analysis doesn't start from: {}", short(&name(to)))),
            (ReachKind::DropGlue, Some(f)) if is_walked(*f) => Cause(4, "drop glue (Drop terminators not interpreted)".into()),
            (ReachKind::DynDropGlue, _) => Cause(4, "drop glue of a dyn value (Drop terminators not interpreted)".into()),
            // Its address is taken in code the analysis walked, so the
            // analysis saw the fn pointer made but never followed a call
            // through it (e.g. fmt::Argument's formatter): a fn-pointer call
            // it answered from the signature. Only address-taken functions no
            // walked code mentions stay possible entry points (callbacks).
            (ReachKind::AddressTaken, Some(f)) if is_walked(*f) => {
                Cause(3, "fn pointer made in walked code, call through it not followed".into())
            }
            (ReachKind::AddressTaken, None) => Cause(5, "address-taken function in a constant or static".into()),
            _ => continue, // from an unwalked function: propagated below
        };
        frontier.push((to, cause));
    }
    // Successors, for the propagation.
    let mut succ: HashMap<usize, Vec<usize>> = HashMap::default();
    for (from, _, to, _) in &graph.calls {
        succ.entry(*from).or_default().push(*to);
    }
    for (from, to, _) in &graph.other {
        if let Some(f) = from {
            succ.entry(*f).or_default().push(*to);
        }
    }
    Frontier { funcs, index, walked, walked_defs, frontier, edges, succ }
}

fn short(name: &str) -> String {
    name.rsplit("::").take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("::")
}

fn csv(s: &str) -> String {
    if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// Rung 3 (CHAmax-only mode): every compiled site is reached by definition.
pub fn all_reached(targets: &HashMap<SiteKey, (Span, Vec<(DefId, Option<GenericArgs>)>)>) {
    let out: HashMap<SiteKey, (usize, String)> = targets.keys().map(|k| (k.clone(), (0, "reached (every compiled site)".to_string()))).collect();
    let path = crate::rewrite::stats_path().with_file_name("missed_sites.csv");
    if let Ok(mut f) = std::fs::File::create(&path) {
        let _ = writeln!(f, "caller,bb,span,category,category_name,subcategory");
        for (k, (sp, _)) in targets {
            let _ = writeln!(f, "{},{},{},0,Reached,reached (every compiled site)", csv(&k.0.name()), k.1, csv(&sp.diagnostic()));
        }
    }
    MISSED.with(|m| *m.borrow_mut() = out);
}

/// The stats' `Missed: <n> <category>; <sub-category>` line, and for a site
/// the caller-completeness rule changed, `Callers: incomplete; <set taken>;
/// <cause of the unanalyzed path>`.
pub fn write_line(out: &mut std::fs::File, key: &SiteKey) -> std::io::Result<()> {
    let m = MISSED.with(|m| m.borrow().get(key).cloned());
    if let Some((c, s)) = m {
        writeln!(out, "Missed: {c} {}; {s}", CATEGORIES[c])?;
    }
    match INCOMPLETE.with(|m| m.borrow().get(key).cloned()) {
        Some(why) => writeln!(out, "Callers: incomplete; {why}"),
        None => Ok(()),
    }
}
