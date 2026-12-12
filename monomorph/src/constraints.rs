use crate::interp::InterpPass;
use crate::timing::TimingCat;
use crate::rustc_public::CrateDef;
use rustc_public::mir::mono::Instance;

use rustc_public::DefId;
use rustc_public::mir::{Body, Local, LocalDecl, Mutability, Operand, Place, ProjectionElem};
use rustc_public::ty::{
    AdtDef, Binder, ClosureDef, ExistentialPredicate, FnDef, GenericArgs, Span, TraitDef,
    VariantIdx,
};

use crate::merge::merge_mapvals;
use crate::sig_collect::SigVal;

use log::{debug, warn};
use std::io::Write;

use crate::det::ImHashMap;
use crate::det::ImHashSet;
use indexmap::IndexSet;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use crate::det::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::hash::BuildHasherDefault;
use std::rc::{Rc, Weak};

/// Hasher for keys that are already a well-mixed 64-bit hash (an interned
/// node's: Constraint::hash writes it with write_u64): passes it through
/// instead of running SipHash over it again.
#[derive(Default, Clone, Copy)]
pub struct PassHasher(u64);
impl Hasher for PassHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = self.0.rotate_left(5) ^ n;
    }
    fn write(&mut self, bytes: &[u8]) {
        // not expected (the keys write one u64); FNV-1a as a fallback
        for b in bytes {
            self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
}
pub type PassBuild = BuildHasherDefault<PassHasher>;
/// A value's disjuncts.
pub type NodeSet = IndexSet<Constraint, PassBuild>;

// Once a base's own disjunct count has already proven itself this large,
// write_field's per-disjunct loop (clone one, insert the new field into
// it) costs O(base size) per call regardless of how cheap each individual
// clone is - and that cost compounds across every subsequent write to the
// same place. Matches the 50-entry convention used for the exact_memo/
// summaries caps elsewhere in this codebase.
const WRITE_FIELD_WIDEN_THRESHOLD: usize = 50;

// Separate, much higher threshold for checking the *incoming* value's own
// recursive size (constraints_size, not just top-level disjunct count).
// Ordinary, non-pathological values legitimately reach into the low
// thousands here (e.g. a struct's own field values observed up to ~3,330);
// this only needs to catch cases orders of magnitude beyond that.
const NEW_VALUE_WIDEN_THRESHOLD: usize = 5_000;

/// Diagnostics for the hash-consing question (VERIFOPT_HC_STATS=1): how much
/// value work is on sub-values equal by content but held in separate
/// allocations - what interning (one allocation per distinct value) would turn
/// into pointer compares. Counted in the value operations below, printed with
/// the `[verifopt progress]` samples (merge.rs).
pub mod hc_stats {
    use std::cell::Cell;
    thread_local! {
        static ON: bool = std::env::var_os("VERIFOPT_HC_STATS").is_some();
    }
    macro_rules! counters {
        ($($name:ident),*) => {
            thread_local! { $(pub static $name: Cell<u64> = const { Cell::new(0) };)* }
            pub fn report() -> String {
                let mut s = String::new();
                $( s.push_str(&format!("{}={} ", stringify!($name).to_lowercase(), $name.with(|c| c.get()))); )*
                s
            }
        };
    }
    counters!(
        EQ_CALLS, EQ_PTR, EQ_SHALLOW_NE, EQ_DEEP, EQ_PAIR_HIT, EQ_DEEP_TRUE, EQ_DEEP_FALSE,
        APPEND_CALLS, APPEND_PTR, APPEND_SAME_CONTENT, APPEND_DISJUNCTS, APPEND_SAME_CONTENT_DISJUNCTS,
        PUSH_CALLS, PUSH_PRESENT, PUSH_PRESENT_PROV_DIFF, PUSH_FIELD_MERGES, FIELD_MERGE_TRIES, MERGE_NOTHING_NEW,
        EQ_TRUE_PROV_DIFF, APPEND_SAME_CONTENT_PROV_DIFF,
        HASH_COMPUTED, HASH_ELEMS, INTERN_HITS, INTERN_NEW,
        FLATTEN_CALLS, FLATTEN_REPEAT, FLATTEN_OUT_EMPTY, FLATTEN_REPEAT_EMPTY,
        FLATTEN_PUSHES, FLATTEN_PUSHES_NEW, FLATTEN_REPEAT_PUSHES, FLATTEN_REPEAT_PUSHES_NEW,
        PROJECT_CALLS, PROJECT_COMPUTED
    );
    #[inline]
    pub fn on() -> bool {
        ON.with(|o| *o)
    }
    #[inline]
    pub fn bump(c: &'static std::thread::LocalKey<Cell<u64>>, n: u64) {
        if on() {
            c.with(|x| x.set(x.get() + n));
        }
    }
}

/// The fields `a` and `b` disagree on (a key only one has counts):
/// `Some(None)` if none, `Some(Some(k))` if only `k`, `None` if two or more.
/// Runs for every same-shape pair a merge compares, so it allocates nothing.
fn differing_field(a: &ADTFields, b: &ADTFields) -> Option<Option<usize>> {
    let mut found = None;
    for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(k))) {
        if a.get(k) != b.get(k) {
            if found.is_some() {
                return None;
            }
            found = Some(*k);
        }
    }
    Some(found)
}

fn cfc_fields(c: &Option<RunningConstraint>) -> Option<&ADTFields> {
    match c {
        Some(RunningConstraint::Adt(_, _, _, f)) | Some(RunningConstraint::Closure(_, _, f)) => Some(f),
        _ => None,
    }
}

fn toc_fields(t: &TraitObjConstraint) -> &ADTFields {
    match t {
        TraitObjConstraint::Adt(_, _, _, f) | TraitObjConstraint::Closure(_, _, f) => f,
    }
}

/// Whether `a` and `b` are the same ADT (def, generic args, variant) or
/// closure (def, generic args) with the same trait-object type and kind if
/// any - everything a one-field merge requires equal besides the fields
/// (NodeData::shape is its hash).
fn same_merge_shape(a: &Constraint, b: &Constraint) -> bool {
    let same_cfc_shape = match (&a.cfc, &b.cfc) {
        (Some(RunningConstraint::Adt(d1, g1, v1, _)), Some(RunningConstraint::Adt(d2, g2, v2, _))) => {
            d1 == d2 && v1 == v2 && g1 == g2
        }
        (Some(RunningConstraint::Closure(d1, g1, _)), Some(RunningConstraint::Closure(d2, g2, _))) => {
            d1 == d2 && g1 == g2
        }
        _ => false,
    };
    same_cfc_shape
        && match (&a.toc, &b.toc) {
            (None, None) => true,
            (Some((t1, c1)), Some((t2, c2))) => {
                t1 == t2
                    && match (c1, c2) {
                        (TraitObjConstraint::Adt(d1, g1, v1, _), TraitObjConstraint::Adt(d2, g2, v2, _)) => {
                            d1 == d2 && v1 == v2 && g1 == g2
                        }
                        (TraitObjConstraint::Closure(d1, g1, _), TraitObjConstraint::Closure(d2, g2, _)) => {
                            d1 == d2 && g1 == g2
                        }
                        _ => false,
                    }
            }
            _ => false,
        }
}

/// If `a` and `b` are the same ADT (def, generic args, variant) or closure
/// (def, generic args), with the same trait-object type if any, and differ
/// in at most one field / capture position (counting cfc and toc fields
/// together), the single disjunct equal to both: that position's value is
/// their union. Lossless - with every other field equal, no combination of
/// field values is added - unlike merging disjuncts that differ in two
/// fields, which would lose which values go together. Provenance is joined.
fn merge_if_one_field_differs(a: &Constraint, b: &Constraint) -> Option<Constraint> {
    hc_stats::bump(&hc_stats::FIELD_MERGE_TRIES, 1);
    // different shapes (or a kind that never merges) - the full test below
    // would say no; this one is a compare of two cached u64s
    if a.shape == 0 || a.shape != b.shape {
        return None;
    }
    if !same_merge_shape(a, b) {
        return None;
    }
    let cfc_diff = differing_field(cfc_fields(&a.cfc)?, cfc_fields(&b.cfc)?)?;
    let toc_diff = match (&a.toc, &b.toc) {
        (Some((_, c1)), Some((_, c2))) => differing_field(toc_fields(c1), toc_fields(c2))?,
        _ => None,
    };
    if cfc_diff.is_some() && toc_diff.is_some() {
        return None;
    }
    // A field one side lacks is unknown there (see step_field_one): the
    // union would replace "unknown" with the other side's value, so those
    // stay separate disjuncts.
    let present_on_both = |fa: Option<&ADTFields>, fb: Option<&ADTFields>, k: usize| {
        fa.is_some_and(|f| f.contains_key(&k)) && fb.is_some_and(|f| f.contains_key(&k))
    };
    if let Some(k) = cfc_diff
        && !present_on_both(cfc_fields(&a.cfc), cfc_fields(&b.cfc), k)
    {
        return None;
    }
    if let Some(k) = toc_diff
        && !present_on_both(
            a.toc.as_ref().map(|(_, c)| toc_fields(c)),
            b.toc.as_ref().map(|(_, c)| toc_fields(c)),
            k,
        )
    {
        return None;
    }
    let union_at = |into: &mut ADTFields, from: &ADTFields, k: usize| {
        if let Some(v) = from.get(&k) {
            into.entry(k).or_insert_with(Constraints::new).append(v.clone());
        }
    };
    // `b`'s fields are only read: borrowed, not copied (they were cloned
    // whole per merge level, a large share of ripgrep's merge time).
    let mut merged = a.rebuild(|toc, cfc| {
        if let Some(k) = cfc_diff {
            let from = cfc_fields(&b.cfc).expect("same shape");
            if let Some(RunningConstraint::Adt(_, _, _, f)) | Some(RunningConstraint::Closure(_, _, f)) = cfc {
                union_at(f, from, k);
            }
        }
        if let Some(k) = toc_diff {
            let from = toc_fields(&b.toc.as_ref().expect("same shape").1);
            if let Some((_, TraitObjConstraint::Adt(_, _, _, f) | TraitObjConstraint::Closure(_, _, f))) = toc {
                union_at(f, from, k);
            }
        }
    });
    merged.prov.join(&b.prov);
    Some(merged)
}

/// A field position of a disjunct, for batch merging: a field / capture of
/// its value (cfc) or of its trait-object part (toc).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum FieldPos {
    Cfc(usize),
    Toc(usize),
}

fn field_at(c: &Constraint, p: FieldPos) -> Option<&Constraints> {
    match p {
        FieldPos::Cfc(k) => cfc_fields(&c.cfc)?.get(&k),
        FieldPos::Toc(k) => toc_fields(&c.toc.as_ref()?.1).get(&k),
    }
}

fn field_positions(c: &Constraint) -> impl Iterator<Item = FieldPos> + '_ {
    let cfc = cfc_fields(&c.cfc).into_iter().flat_map(|f| f.keys().map(|k| FieldPos::Cfc(*k)));
    let toc = c.toc.iter().flat_map(|(_, t)| toc_fields(t).keys().map(|k| FieldPos::Toc(*k)));
    cfc.chain(toc)
}

/// A disjunct's field positions with a hash of each position and its value
/// (cached content hashes), and their combination with the shape: the hash
/// of everything a merge at `p` requires equal is the total minus `p`'s
/// part (a commutative combination, so every position's in O(fields)).
fn field_hashes(c: &Constraint) -> (u64, Vec<(FieldPos, u64)>) {
    let parts: Vec<(FieldPos, u64)> = field_positions(c)
        .map(|q| {
            let code = match q {
                FieldPos::Cfc(k) => 2 * k as u64,
                FieldPos::Toc(k) => 2 * k as u64 + 1,
            };
            let h = field_at(c, q).expect("listed position").content_hash();
            // a cheap mix: the content hashes are hashes already
            (q, (h ^ code.wrapping_mul(0x9e37_79b9_7f4a_7c15)).wrapping_mul(0xbf58_476d_1ce4_e5b9).rotate_left(27))
        })
        .collect();
    let total = parts.iter().fold(c.shape, |acc, (_, h)| acc.wrapping_add(*h));
    (total, parts)
}

/// Whether `a` and `b` may merge at `p` (both have it): the same shape and
/// the same other positions, with equal values. A position only one side
/// has is unknown on the other, so it differs (as in merge_if_one_field_differs).
fn same_except(a: &Constraint, b: &Constraint, p: FieldPos) -> bool {
    same_merge_shape(a, b)
        && field_positions(a).filter(|q| *q != p).eq(field_positions(b).filter(|q| *q != p))
        && field_positions(a).filter(|q| *q != p).all(|q| field_at(a, q) == field_at(b, q))
}

/// `members` (all present at `p`, the same elsewhere) as one disjunct whose
/// value at `p` is the union of theirs; provenance joined.
fn merge_group_at(members: &[&Constraint], p: FieldPos) -> Constraint {
    let union = Constraints::union_of(members.iter().map(|c| field_at(c, p).expect("member has p")));
    let mut merged = members[0].rebuild(|toc, cfc| {
        let fields = match p {
            FieldPos::Cfc(_) => match cfc {
                Some(RunningConstraint::Adt(_, _, _, f)) | Some(RunningConstraint::Closure(_, _, f)) => f,
                _ => unreachable!("cfc position on a value without fields"),
            },
            FieldPos::Toc(_) => match toc {
                Some((_, TraitObjConstraint::Adt(_, _, _, f) | TraitObjConstraint::Closure(_, _, f))) => f,
                None => unreachable!("toc position without a trait-object part"),
            },
        };
        let (FieldPos::Cfc(k) | FieldPos::Toc(k)) = p;
        fields.insert(k, union);
    });
    for m in &members[1..] {
        merged.prov.join(&m.prov);
    }
    merged
}

/// Disjuncts of one shape, merged until no two differ in at most one field
/// position - the state push keeps a set in, reached in one pass per
/// position instead of one merge at a time: per position, the disjuncts
/// equal everywhere else are merged into one, their values there unioned
/// once (Constraints::union_of). Merging pairwise, n disjuncts that differ in
/// one field took n-1 merges, each copying the growing field set and
/// interning an intermediate disjunct, recursively in the field values -
/// quadratic and worse; ripgrep's largest values (regex-automata's DFA
/// states) merged for hours. Positions are tried in order, so the result
/// doesn't depend on the order the disjuncts arrived in. `None` if nothing
/// merges.
///
/// `origin` says which set each member came from (absorb: 0 the target, i
/// the i-th absorbed set). The sets are compact themselves, so a first-pass
/// merge needs members of two origins: other classes are skipped without
/// merging. After a merge every member counts as its own origin.
// The group is borrowed until something merges (most calls merge nothing and
// used to clone every member first, Dec 8: sqlparser's FSA spent ~35% of its
// time in malloc / free); a merge then builds the next set by moving the
// members it keeps instead of cloning them all again.
fn compact_group(members: &[Constraint], origin: &[u32]) -> Option<Vec<Constraint>> {
    let mut owned: Option<Vec<Constraint>> = None;
    let mut origin: Vec<u32> = origin.to_vec();
    let mut changed_any = false;
    let mixed = |cl: &[usize], origin: &[u32]| cl.iter().any(|&i| origin[i] != origin[cl[0]]);
    loop {
        let mut changed = false;
        let positions: std::collections::BTreeSet<FieldPos> =
            owned.as_deref().unwrap_or(members).iter().flat_map(field_positions).collect();
        let mut hashes: Vec<(u64, Vec<(FieldPos, u64)>)> =
            owned.as_deref().unwrap_or(members).iter().map(field_hashes).collect();
        for p in positions {
            let cur: &[Constraint] = owned.as_deref().unwrap_or(members);
            // candidates by everything but p, then exact classes within a bucket
            let mut buckets: HashMap<u64, Vec<usize>, PassBuild> = HashMap::default();
            let mut order: Vec<u64> = Vec::new();
            for (i, (total, parts)) in hashes.iter().enumerate() {
                let Some((_, hp)) = parts.iter().find(|(q, _)| *q == p) else {
                    continue;
                };
                let h = total.wrapping_sub(*hp);
                buckets.entry(h).or_insert_with(|| {
                    order.push(h);
                    Vec::new()
                }).push(i);
            }
            // merged groups' leader -> the merged disjunct; the other members of
            // a merged group are dropped
            let mut merged_into: HashMap<usize, Constraint, PassBuild> = HashMap::default();
            let mut dropped: Vec<bool> = Vec::new();
            for h in order {
                let bucket = &buckets[&h];
                if bucket.len() < 2 || !mixed(bucket, &origin) {
                    continue;
                }
                let mut classes: Vec<Vec<usize>> = Vec::new();
                for &i in bucket {
                    match classes.iter_mut().find(|cl| same_except(&cur[cl[0]], &cur[i], p)) {
                        Some(cl) => cl.push(i),
                        None => classes.push(vec![i]),
                    }
                }
                for cl in classes.into_iter().filter(|cl| cl.len() > 1 && mixed(cl, &origin)) {
                    if dropped.is_empty() {
                        dropped = vec![false; cur.len()];
                    }
                    hc_stats::bump(&hc_stats::PUSH_FIELD_MERGES, cl.len() as u64 - 1);
                    let group: Vec<&Constraint> = cl.iter().map(|&i| &cur[i]).collect();
                    merged_into.insert(cl[0], merge_group_at(&group, p));
                    for &i in &cl[1..] {
                        dropped[i] = true;
                    }
                }
            }
            if !dropped.is_empty() {
                let keep = |(i, c): (usize, Constraint)| {
                    if dropped[i] { None } else { Some(merged_into.remove(&i).unwrap_or(c)) }
                };
                let next: Vec<Constraint> = match owned.take() {
                    Some(v) => v.into_iter().enumerate().filter_map(keep).collect(),
                    None => members.iter().cloned().enumerate().filter_map(keep).collect(),
                };
                hashes = next.iter().map(field_hashes).collect();
                owned = Some(next);
                let cur: &[Constraint] = owned.as_deref().unwrap();
                origin = (0..cur.len() as u32).collect();
                changed = true;
            }
        }
        if !changed {
            break;
        }
        changed_any = true;
    }
    changed_any.then(|| owned.expect("a merge made the set owned"))
}

/// `value`, widened (ADT fields / captures dropped, recorded under `cause`)
/// if its recursive size exceeds NEW_VALUE_WIDEN_THRESHOLD - the bound
/// write_field applies to written values, for values built elsewhere.
pub fn bound_value_size(value: Constraints, cause: crate::assumptions::Reason) -> Constraints {
    if constraints_size(&value) > crate::knob!("VERIFOPT_VALUE_WIDEN", NEW_VALUE_WIDEN_THRESHOLD) {
        crate::assumptions::with_widen_cause(cause, || widen_constraints(&value))
    } else {
        value
    }
}

pub fn unique_push<T: PartialEq>(vec: &mut Vec<T>, elem: T) -> Option<T> {
    if vec.contains(&elem) {
        Some(elem)
    } else {
        vec.push(elem);
        None
    }
}

pub fn unique_append<T: PartialEq>(vec: &mut Vec<T>, to_append: Vec<T>) {
    for elem in to_append {
        unique_push(vec, elem);
    }
}

/// Using `Instance` as unique ID (internal objects are interned so this is apparently cheap)
///
/// The third field is a k-CFA-style bounded call context: the last `k`
/// immediate callers' own (Instance, GenericArgs, call-site Span)
/// identities, most recent first, where `k` is `--context-depth` (see
/// util/options.rs). The Span is which specific call site *within* that
/// caller produced this scope - without it, two structurally distinct
/// calls from the same caller function (e.g. `main`'s two separate
/// calls to `get_animal`, once for a Cat, once for a Dog) would still
/// collapse onto one identity, since the caller's own (Instance,
/// GenericArgs) alone doesn't distinguish "which of its call sites".
/// This is what lets two different call sites reaching the same callee
/// be distinguished as genuinely different scopes, rather than
/// silently merged - which is what caused the REFS/WTOS MERGE CONFLICT
/// panics (see interp.rs) to fire on cases like diff_sites, where
/// first_speak and second_speak both dynamically dispatch to the same
/// Cat::speak but with genuinely different receiver aliasing per call
/// site. k=0 reproduces the previous (unfixed) context-insensitive
/// behavior exactly - an empty context is indistinguishable from no
/// context tracking at all.
///
/// Constructed via `push_caller_context` below, never directly, so
/// direct/mutual recursion still terminates: each entry is the
/// caller's own *base* identity (plus this one call site) only, never
/// folding in the caller's own context recursively, which would
/// otherwise make the context grow unboundedly with recursion depth
/// and break the `call_stack.contains(...)`-based cycle detection that
/// recursive interpretation relies on. A recursive call's own call
/// site is the same source-level expression on every recursive step
/// (e.g. `sum`'s own `n + sum(next)`), so this doesn't fragment
/// recursion the way it correctly does fragment get_animal's two
/// distinct call sites.
pub type CallContext = Vec<(Instance, GenericArgs, Span)>;

/// A scope's content: its instance, generic args and call context.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct ScopeData(pub Instance, pub GenericArgs, pub CallContext);

/// A scope, interned: each distinct (instance, generic args, call context)
/// is allocated once and lives for the whole analysis, so a scope is a
/// pointer to it - Copy, hashed and compared by address. Scopes key most of
/// the analysis's maps (persistent ones copy their keys on every
/// copy-on-write), and with the full tuple as the key, cloning (2 + 2k
/// vectors), hashing and comparing them was most of ripgrep's time once
/// values were interned. Reads go through Deref (`scope.0`, `.1`, `.2` as
/// before); build one with `ScopeId::new`.
// Hashed by its interning sequence number, not its address (Dec 8): the
// address changes from run to run, and so did the iteration order of every
// map keyed by scopes - and with it the analysis (merge order, widening).
#[derive(Clone, Copy)]
pub struct ScopeId {
    data: &'static ScopeData,
    seq: u32,
}

thread_local! {
    static SCOPES: RefCell<HashMap<&'static ScopeData, ScopeId>> = RefCell::new(HashMap::default());
}

impl ScopeId {
    pub fn new(instance: Instance, args: GenericArgs, ctx: CallContext) -> ScopeId {
        let key = ScopeData(instance, args, ctx);
        SCOPES.with(|t| {
            if let Some(id) = t.borrow().get(&key) {
                return *id;
            }
            let data: &'static ScopeData = Box::leak(Box::new(key));
            let seq = t.borrow().len() as u32;
            let id = ScopeId { data, seq };
            t.borrow_mut().insert(data, id);
            id
        })
    }

    /// Distinct scopes interned so far (diagnostics).
    pub fn count() -> usize {
        SCOPES.with(|t| t.borrow().len())
    }
}

impl std::ops::Deref for ScopeId {
    type Target = ScopeData;
    fn deref(&self) -> &ScopeData {
        self.data
    }
}

impl PartialEq for ScopeId {
    fn eq(&self, o: &Self) -> bool {
        std::ptr::eq(self.data, o.data)
    }
}
impl Eq for ScopeId {}
impl Hash for ScopeId {
    fn hash<H: Hasher>(&self, s: &mut H) {
        s.write_u32(self.seq);
    }
}

impl std::fmt::Debug for ScopeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // as the tuple it replaced printed
        f.debug_tuple("").field(&self.0).field(&self.1).field(&self.2).finish()
    }
}

pub type VOID = ScopeId;

/// Builds the CallContext for a new scope being entered from
/// `caller_scope` via `call_site`, bounded to `k` entries. Prepends the
/// caller's own base (Instance, GenericArgs) plus this call site - not
/// `caller_scope.clone()` as a whole, which would fold in the caller's
/// own context and grow unboundedly across recursion depth - then
/// keeps only as much of the caller's own existing context as still
/// fits within the bound.
pub fn push_caller_context(caller_scope: &VOID, call_site: Span, k: usize) -> CallContext {
    if k == 0 {
        return Vec::new();
    }
    let mut ctx = Vec::with_capacity(k);
    ctx.push((caller_scope.0.clone(), caller_scope.1.clone(), call_site));
    ctx.extend(caller_scope.2.iter().take(k - 1).cloned());
    ctx
}

/// The scope-identity component used for `cmap` (the main
/// constraint-propagation store) and the "summary cache" family
/// (summaries, exact_memo, scope_epoch, scope_exact_memo_count,
/// scope_summaries_count). Currently uses the *same* full k-deep
/// CallContext as VOID itself - i.e. cmap is exactly as context-
/// sensitive as refs/wtos/call_stack are, not a coarser projection of
/// it. An *immediate-call-site-only* version was tried first (enough
/// to distinguish get_animal's two call sites from each other), but a
/// case one level of indirection deeper defeats it: if `wrapper()` is
/// called from two different places but itself has only one call site
/// to some `helper()`, an immediate-only projection gives every call
/// to `helper()` the same identity regardless of which `wrapper()`
/// invocation is running, since `helper()`'s own call site never
/// changes - only the *chain* leading up to it does. Using the full
/// k-deep context here closes that gap. This is a deliberate
/// correctness-first choice: full k-CFA sensitivity for cmap risks
/// fragmenting the sharing flatten_all's memoization (and friends)
/// rely on for tractable performance at scale, more so than the
/// immediate-only version did - if that turns out to matter in
/// practice, revisiting this (e.g. a separate, shallower depth just
/// for cmap, decoupled from --context-depth) is the place to look,
/// once there's a concrete performance case motivating it rather than
/// a theoretical one. Constructed only via `base_scope_id` below,
/// never directly.
/// The same content as the scope itself (an interned ScopeId).
pub type BaseScopeId = ScopeId;

pub fn base_scope_id(scope: &VOID) -> BaseScopeId {
    *scope
}

/// The summary-cache family's own key shape, mirroring SummaryKey's
/// (scope, args) structure but with the caller-tag projected down to
/// just the immediate call site via BaseScopeId - unlike SummaryKey
/// itself, which must keep the full VOID (see prepare_call:
/// `call_stack.push(key.0.clone())` needs the full caller-tag chain
/// for correct recursion detection).
pub type MemoKey = (BaseScopeId, ArgSet);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MapKey {
    Var(Place),
    ScopeId(BaseScopeId),
    Static(DefId),
}

/// The union of two stores' enclosing scopes - the same Rc back when the
/// union adds nothing, so identity (and merge::mapvals_identical) survives.
pub fn merge_enclosing_scopes(cur: &EnclosingScopes, new: &EnclosingScopes) -> EnclosingScopes {
    match (cur, new) {
        (Some(c), Some(n)) if Rc::ptr_eq(c, n) => Some(c.clone()),
        (Some(c), Some(n)) => {
            let mut v = (**c).clone();
            unique_append(&mut v, n.to_vec());
            if v.len() == c.len() { Some(c.clone()) } else { Some(Rc::new(v)) }
        }
        (Some(c), None) => Some(c.clone()),
        (None, Some(n)) => Some(n.clone()),
        (None, None) => None,
    }
}

/// Shared (Rc), so cloning a store - e.g. when a persistent map copies a node -
/// shares the list instead of copying it, and identity checks can use ptr_eq.
pub type EnclosingScopes = Option<Rc<Vec<VOID>>>;

#[derive(Debug, Clone, PartialEq)]
pub enum MapValue {
    Store(ConstraintStore, EnclosingScopes),
    Constraints(Constraints),
}

pub fn adt_field_idx(elem: &ProjectionElem) -> usize {
    match elem {
        ProjectionElem::Field(idx, _) => *idx,
        _ => panic!("expected Field projection: {:?}", elem),
    }
}

// Set of positive constraints; negative constraints are resolved immediately by removing them from the set
#[derive(Default, Clone)]
pub struct Constraints {
    pub inner: Rc<NodeSet>,
    /// Cached content hash (see content_hash). Values nest deeply (fields,
    /// captures), and every push into an IndexSet hashes the whole disjunct,
    /// so recomputing it each time made merges quadratic in value size.
    /// Reset by everything that changes `inner` (push, write_field) - code
    /// that replaces `inner` directly must call `invalidate_hash`.
    hash: Cell<Option<u64>>,
    /// push's merge partners by shape (NodeData::shape -> the disjuncts of
    /// that shape): built when push first needs it on a set of at least
    /// SHAPE_INDEX_MIN disjuncts, kept up to date by push, dropped by
    /// invalidate_hash (every other change of `inner`).
    shapes: Option<Rc<HashMap<u64, Vec<Constraint>, PassBuild>>>,
    /// pushes into this set that scanned without an index since it was last
    /// dropped: the index is (re)built only for sets that keep receiving
    /// pushes (SHAPE_INDEX_AFTER), not for every copy-on-write of a shared set
    scans: u32,
}

/// Index-less scans a large set gets before push builds its shape index.
const SHAPE_INDEX_AFTER: u32 = 4;

/// Sets smaller than this scan all their disjuncts for merge partners.
const SHAPE_INDEX_MIN: usize = 16;

/// append absorbs a set of at least this many disjuncts in one batch
/// (Constraints::absorb) instead of pushing them one at a time.
const APPEND_BATCH_MIN: usize = 4;

impl std::fmt::Debug for Constraints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Constraints").field("inner", &self.inner).finish()
    }
}

impl Constraints {
    /// Order-independent hash of the disjuncts, computed once per value.
    pub(crate) fn content_hash(&self) -> u64 {
        if let Some(h) = self.hash.get() {
            return h;
        }
        hc_stats::bump(&hc_stats::HASH_COMPUTED, 1);
        hc_stats::bump(&hc_stats::HASH_ELEMS, self.inner.len() as u64);
        // the nodes' own hashes (computed once, when interned), mixed so the
        // xor of related hashes doesn't cancel
        let mut combined: u64 = 0;
        for elem in self.inner.iter() {
            combined ^= elem.node_hash().wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
        }
        self.hash.set(Some(combined));
        combined
    }

    pub fn invalidate_hash(&mut self) {
        self.hash.set(None);
        self.shapes = None;
        self.scans = 0;
    }
}

impl Hash for Constraints {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.content_hash().hash(state);
    }
}

impl PartialEq for Constraints {
    fn eq(&self, other: &Self) -> bool {
        hc_stats::bump(&hc_stats::EQ_CALLS, 1);
        if Rc::ptr_eq(&self.inner, &other.inner) {
            hc_stats::bump(&hc_stats::EQ_PTR, 1);
            return true;
        }
        if self.inner.len() != other.inner.len() || self.content_hash() != other.content_hash() {
            hc_stats::bump(&hc_stats::EQ_SHALLOW_NE, 1);
            return false;
        }
        hc_stats::bump(&hc_stats::EQ_DEEP, 1);
        // Same size and hash: compare the disjuncts. Nodes are interned, so
        // this is a hash lookup and a pointer compare per disjunct - no
        // recursion into nested values.
        let equal = self.inner.iter().all(|c| other.inner.contains(c));
        hc_stats::bump(if equal { &hc_stats::EQ_DEEP_TRUE } else { &hc_stats::EQ_DEEP_FALSE }, 1);
        // equal by content but a disjunct's provenance differs
        if equal && hc_stats::on() && !same_prov(&self.inner, &other.inner) {
            hc_stats::bump(&hc_stats::EQ_TRUE_PROV_DIFF, 1);
        }
        equal
    }
}

/// Whether two content-equal sets carry the same provenance on every
/// disjunct (diagnostics only: hc_stats).
fn same_prov(a: &NodeSet, b: &NodeSet) -> bool {
    a.iter().all(|x| b.get(x).is_some_and(|y| x.prov == y.prov))
}

impl Eq for Constraints {}

impl Constraints {
    pub fn new() -> Constraints {
        Self { inner: Rc::new(NodeSet::default()), hash: Cell::new(None), shapes: None, scans: 0 }
    }

    pub fn from(constraint: Constraint) -> Constraints {
        let mut set = NodeSet::with_capacity_and_hasher(1, PassBuild::default());
        set.insert(constraint);
        Self { inner: Rc::new(set), hash: Cell::new(None), shapes: None, scans: 0 }
    }

    pub fn from_vec(inner: Vec<Constraint>) -> Constraints {
        Self { inner: Rc::new(inner.into_iter().collect()), hash: Cell::new(None), shapes: None, scans: 0 }
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn at(&self, idx: usize) -> &Constraint {
        self.inner
            .get_index(idx)
            .unwrap_or_else(|| panic!("Constraints::at: index {} out of bounds", idx))
    }

    pub fn push(&mut self, new_constraint: Constraint) {
        hc_stats::bump(&hc_stats::PUSH_CALLS, 1);
        // insert() dedups on (toc, cfc) via the custom Eq/Hash impl above,
        // but a plain insert() would silently drop the incoming prov when a
        // duplicate is already present. Merge provenance into the existing
        // entry (via replace(), which keeps insertion order) instead of
        // just discarding it.
        // An identical disjunct already there (one hash lookup - a value's
        // hash reuses its parts' cached ones): join the provenance and stop.
        // Nothing else can merge with it - push never keeps two disjuncts
        // that differ in at most one field - and nothing is written (so a
        // shared set isn't copied) unless the provenance changes; it isn't
        // part of the hash, so the cached hash stays valid. Merging into
        // existing values is mostly this case (ripgrep: ~70% of CPU in
        // merges, a deep comparison against every disjunct per push).
        if let Some(i) = self.inner.get_index_of(&new_constraint) {
            hc_stats::bump(&hc_stats::PUSH_PRESENT, 1);
            let existing = &self.inner[i];
            if hc_stats::on() && existing.prov != new_constraint.prov {
                hc_stats::bump(&hc_stats::PUSH_PRESENT_PROV_DIFF, 1);
            }
            if !existing.prov.covers(&new_constraint.prov) {
                let mut merged = existing.clone();
                merged.prov.join(&new_constraint.prov);
                Rc::make_mut(&mut self.inner).replace(merged);
            }
            return;
        }
        let mut new_constraint = new_constraint;
        // Lossless merging (see merge_if_one_field_differs): absorb, one at a
        // time, every existing disjunct that differs from the incoming one in
        // at most one field, so values differing only in e.g. a scalar
        // capacity don't multiply into separate disjuncts.
        //
        // The merge is computed once, for the disjunct it absorbs: it unions
        // the differing field, which pushes into that field's value, so
        // merging once to test and again to apply doubled the work at every
        // nesting level - 2^depth for deeply nested values (tock's
        // statically wired objects stalled for hours). The equality test runs
        // only on disjuncts the merge accepts (same shape, at most one field
        // apart), not on every one.
        //
        // Only disjuncts of the incoming one's shape can merge with it
        // (merge_if_one_field_differs), so a large set looks them up in its
        // shape index instead of scanning every disjunct - tried in set
        // order, as the scan does, so the same partner is found (ripgrep's
        // flattened reads push thousands of disjuncts into one set: the scan
        // made that quadratic).
        // A shared set is about to be copied (Rc::make_mut): don't copy its
        // index along with it - rebuild one only if this copy keeps
        // receiving pushes (most merges into a field push once or twice).
        if self.shapes.is_some() && Rc::strong_count(&self.inner) > 1 {
            self.shapes = None;
            self.scans = 0;
        }
        if new_constraint.shape != 0 {
            let use_index = self.inner.len() >= SHAPE_INDEX_MIN
                && (self.shapes.is_some() || self.scans >= SHAPE_INDEX_AFTER);
            if !use_index && self.inner.len() >= SHAPE_INDEX_MIN {
                self.scans += 1;
            }
            if use_index {
                self.ensure_shapes();
                loop {
                    let mut cands: Vec<usize> = self.shapes.as_ref().unwrap().get(&new_constraint.shape)
                        .map(|g| g.iter().filter_map(|c| self.inner.get_index_of(c)).collect())
                        .unwrap_or_default();
                    cands.sort_unstable();
                    let found = cands.into_iter().find_map(|i| {
                        let c = &self.inner[i];
                        let merged = merge_if_one_field_differs(c, &new_constraint)?;
                        if *c == new_constraint {
                            return None;
                        }
                        Some((i, merged))
                    });
                    let Some((i, merged)) = found else { break };
                    hc_stats::bump(&hc_stats::PUSH_FIELD_MERGES, 1);
                    let removed = Rc::make_mut(&mut self.inner).shift_remove_index(i).expect("index in range");
                    if let Some(g) = Rc::make_mut(self.shapes.as_mut().unwrap()).get_mut(&removed.shape) {
                        g.retain(|x| *x != removed);
                    }
                    new_constraint = merged;
                }
            } else {
                while let Some((i, merged)) = self.inner.iter().enumerate().find_map(|(i, c)| {
                    let merged = merge_if_one_field_differs(c, &new_constraint)?;
                    if *c == new_constraint {
                        return None;
                    }
                    Some((i, merged))
                }) {
                    hc_stats::bump(&hc_stats::PUSH_FIELD_MERGES, 1);
                    new_constraint = merged;
                    Rc::make_mut(&mut self.inner).shift_remove_index(i);
                }
                // removals made any index stale
                self.shapes = None;
            }
        }
        if let Some(existing) = self.inner.get(&new_constraint) {
            let mut merged = existing.clone();
            merged.prov.join(&new_constraint.prov);
            Rc::make_mut(&mut self.inner).replace(merged);
        } else {
            if new_constraint.shape != 0
                && let Some(idx) = self.shapes.as_mut()
            {
                Rc::make_mut(idx).entry(new_constraint.shape).or_default().push(new_constraint.clone());
            }
            Rc::make_mut(&mut self.inner).insert(new_constraint);
        }
        // the content changed: the cached hash goes, the shape index stays
        self.hash.set(None);
    }

    /// Builds push's shape index if the set doesn't have one.
    fn ensure_shapes(&mut self) {
        if self.shapes.is_none() {
            let mut idx: HashMap<u64, Vec<Constraint>, PassBuild> = HashMap::default();
            for c in self.inner.iter().filter(|c| c.shape != 0) {
                idx.entry(c.shape).or_default().push(c.clone());
            }
            self.shapes = Some(Rc::new(idx));
        }
    }

    /// `push` without the one-field merging: an identical disjunct joins the
    /// provenance, anything else goes in as is. For sets of every value
    /// nested in another (flatten_nested), where merging A(x) and A(y) into
    /// A({x, y}) says nothing the set doesn't already say with x and y as
    /// members, and costs a cascade of merges and set copies: one
    /// flattened read of a large value ran for hours in ripgrep.
    pub fn push_distinct(&mut self, new_constraint: Constraint) {
        if let Some(existing) = self.inner.get(&new_constraint) {
            if !existing.prov.covers(&new_constraint.prov) {
                let mut merged = existing.clone();
                merged.prov.join(&new_constraint.prov);
                Rc::make_mut(&mut self.inner).replace(merged);
            }
            return;
        }
        // as in push: don't copy a shared set's index along with it
        if self.shapes.is_some() && Rc::strong_count(&self.inner) > 1 {
            self.shapes = None;
            self.scans = 0;
        }
        if new_constraint.shape != 0
            && let Some(idx) = self.shapes.as_mut()
        {
            Rc::make_mut(idx).entry(new_constraint.shape).or_default().push(new_constraint.clone());
        }
        Rc::make_mut(&mut self.inner).insert(new_constraint);
        self.hash.set(None);
    }

    /// `append` through `push_distinct` (see there).
    pub fn append_distinct(&mut self, new_constraints: Constraints) {
        if Rc::ptr_eq(&self.inner, &new_constraints.inner) {
            return;
        }
        if self.inner.is_empty() {
            *self = new_constraints;
            return;
        }
        for c in new_constraints.inner.iter() {
            self.push_distinct(c.clone());
        }
    }

    /// The union of `sets`, compacted once (see absorb): the largest set is
    /// the base, the others are absorbed into it together.
    pub fn union_of<'a>(sets: impl Iterator<Item = &'a Constraints>) -> Constraints {
        let mut sets: Vec<&Constraints> = sets.collect();
        let Some(base_idx) = (0..sets.len()).max_by_key(|&i| sets[i].len()) else {
            return Constraints::new();
        };
        let mut out = sets.swap_remove(base_idx).clone();
        out.absorb(sets.into_iter());
        out
    }

    /// Adds every disjunct of `others` (an identical one joins provenance),
    /// then compacts the shape groups that gained disjuncts, each in one pass
    /// (compact_group) - the others were compact already, as push leaves
    /// them. The set is written back once, a merged group at the place of
    /// its first member.
    fn absorb<'a>(&mut self, others: impl Iterator<Item = &'a Constraints>) {
        let mut touched: HashSet<u64> = HashSet::default();
        // the absorbed set each new disjunct came from (1-based; 0: the target)
        let mut origin_of: HashMap<*const NodeData, u32, PassBuild> = HashMap::default();
        {
            let set = Rc::make_mut(&mut self.inner);
            for (oi, o) in others.enumerate() {
                for c in o.inner.iter() {
                    match set.get(c) {
                        Some(existing) => {
                            if !existing.prov.covers(&c.prov) {
                                let mut merged = existing.clone();
                                merged.prov.join(&c.prov);
                                set.replace(merged);
                            }
                        }
                        None => {
                            if c.shape != 0 {
                                touched.insert(c.shape);
                                origin_of.insert(&**c as *const NodeData, oi as u32 + 1);
                            }
                            set.insert(c.clone());
                        }
                    }
                }
            }
        }
        self.invalidate_hash();
        if touched.is_empty() {
            return;
        }
        let mut groups: HashMap<u64, (Vec<Constraint>, Vec<u32>)> = HashMap::default();
        for c in self.inner.iter().filter(|c| touched.contains(&c.shape)) {
            let g = groups.entry(c.shape).or_default();
            g.1.push(origin_of.get(&(&**c as *const NodeData)).copied().unwrap_or(0));
            g.0.push(c.clone());
        }
        let mut replacement: HashMap<u64, Vec<Constraint>> = HashMap::default();
        for (shape, (members, origin)) in groups {
            // all from one (compact) set: nothing merges
            if origin.iter().all(|o| *o == origin[0]) {
                continue;
            }
            if let Some(compacted) = compact_group(&members, &origin) {
                replacement.insert(shape, compacted);
            }
        }
        if replacement.is_empty() {
            return;
        }
        let mut out = NodeSet::with_capacity_and_hasher(self.inner.len(), PassBuild::default());
        let add = |out: &mut NodeSet, c: Constraint| match out.get(&c) {
            Some(existing) => {
                let mut merged = existing.clone();
                merged.prov.join(&c.prov);
                out.replace(merged);
            }
            None => {
                out.insert(c);
            }
        };
        for c in self.inner.iter() {
            match replacement.get_mut(&c.shape) {
                // the group's place: its first member's
                Some(group) => {
                    for m in std::mem::take(group) {
                        add(&mut out, m);
                    }
                }
                None => add(&mut out, c.clone()),
            }
        }
        self.inner = Rc::new(out);
        self.invalidate_hash();
    }

    pub fn append(&mut self, new_constraints: Constraints) {
        hc_stats::bump(&hc_stats::APPEND_CALLS, 1);
        // x ∪ x = x (e.g. merging a value both sides left unchanged).
        if Rc::ptr_eq(&self.inner, &new_constraints.inner) {
            hc_stats::bump(&hc_stats::APPEND_PTR, 1);
            return;
        }
        if hc_stats::on() {
            hc_stats::bump(&hc_stats::APPEND_DISJUNCTS, new_constraints.inner.len() as u64);
            // same content, different allocation (by the cached hashes): the
            // whole merge below is redundant - a pointer compare with interning
            if self.inner.len() == new_constraints.inner.len() && self.content_hash() == new_constraints.content_hash() {
                hc_stats::bump(&hc_stats::APPEND_SAME_CONTENT, 1);
                hc_stats::bump(&hc_stats::APPEND_SAME_CONTENT_DISJUNCTS, new_constraints.inner.len() as u64);
                if !same_prov(&self.inner, &new_constraints.inner) {
                    hc_stats::bump(&hc_stats::APPEND_SAME_CONTENT_PROV_DIFF, 1);
                }
            }
        }
        // A few disjuncts: one push each. More: absorbed together, each
        // touched shape group compacted once (pushing them one at a time
        // merged pairwise, see compact_group).
        if new_constraints.inner.len() < APPEND_BATCH_MIN {
            for c in new_constraints.inner.iter() {
                self.push(c.clone());
            }
        } else {
            self.absorb(std::iter::once(&new_constraints));
        }
    }

    // Write: strong-update the field within EVERY disjunct currently in scope.
    // This is what makes {A, B}.f = C become {A{f:C}, B} instead of touching a global table.
    pub fn write_field(&mut self, projection: Vec<ProjectionElem>, new: Constraints) {
        // An array's or slice's value is the union of its elements (index
        // projections are no-ops on values), so a write to one element is a
        // weak update: the strong one, joined with the old value - the other
        // elements keep theirs. (Done as a strong update, `t[0] = a; t[1] =
        // b` left only `b`.)
        let is_index = |e: &ProjectionElem| {
            matches!(
                e,
                ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } | ProjectionElem::Subslice { .. }
            )
        };
        if projection.iter().any(is_index) {
            let mut updated = self.clone();
            updated.write_field(projection.into_iter().filter(|e| !is_index(e)).collect(), new);
            self.append(updated);
            return;
        }
        // The base-size cap below only catches "many base disjuncts, each
        // getting a copy of new". It misses the other half: new itself
        // already being huge before it ever reaches here, in which case
        // even a single base disjunct ends up holding a multi-million-node
        // value. Recursive size (not just new.inner.len()) is what matters,
        // since new's own size could be hiding in nested fields rather
        // than at its own top level.
        let new = if constraints_size(&new) > crate::knob!("VERIFOPT_VALUE_WIDEN", NEW_VALUE_WIDEN_THRESHOLD) {
            crate::assumptions::with_widen_cause(crate::assumptions::Reason::WidenWriteValue, || {
                widen_constraints(&new)
            })
        } else {
            new
        };

        let target_variant = projection.iter().find_map(|e| match e {
            ProjectionElem::Downcast(v) => Some(*v),
            _ => None,
        });

        let field: Vec<ProjectionElem> = projection
            .into_iter()
            .filter(|e| matches!(e, ProjectionElem::Field(..)))
            .collect();

        match (field.len(), target_variant) {
            // *x = v - no field, no downcast: replace the whole pointee outright.
            (0, None) => {
                *self = new;
            }

            // (x as Variant) = v with no further Field: writing a variant's entire
            // payload as one unit rather than through a named field.
            (0, Some(_v)) => {
                todo!(
                    "whole-variant write without a Field projection: {:?}",
                    target_variant
                );
            }

            // The ordinary case: update one field, honoring the same variant-scoping
            // as filter_variant on the read side.
            (1, target_variant) => {
                let idx = adt_field_idx(&field[0]);
                if self.inner.len() > crate::knob!("VERIFOPT_WRITE_WIDEN", WRITE_FIELD_WIDEN_THRESHOLD) {
                    *self = crate::assumptions::with_widen_cause(
                        crate::assumptions::Reason::WidenWriteDisjuncts,
                        || widen_constraints(self),
                    );
                }
                let old = std::mem::take(&mut self.inner);
                let new_set: NodeSet = old
                    .iter()
                    .map(|c| {
                        let applies = match &c.cfc {
                            Some(RunningConstraint::Adt(_, _, variant, _)) => match target_variant {
                                Some(v) => variant.is_none() || *variant == Some(v),
                                None => true,
                            },
                            // a by-value capture written by an FnMut closure
                            Some(RunningConstraint::Closure(..)) => true,
                            _ => false,
                        };
                        if !applies {
                            return c.clone();
                        }
                        c.rebuild(|_, cfc| {
                            if let Some(RunningConstraint::Adt(_, _, _, fields) | RunningConstraint::Closure(_, _, fields)) = cfc {
                                fields.insert(idx, new.clone());
                            }
                        })
                    })
                    .collect();
                self.inner = Rc::new(new_set);
                self.invalidate_hash();
            }

            (_, _) => {
                let (first, rest) = field.split_first().expect("len >= 2 per match arm");
                let idx = adt_field_idx(first);
                let rest = rest.to_vec();

                if self.inner.len() > crate::knob!("VERIFOPT_WRITE_WIDEN", WRITE_FIELD_WIDEN_THRESHOLD) {
                    *self = crate::assumptions::with_widen_cause(
                        crate::assumptions::Reason::WidenWriteDisjuncts,
                        || widen_constraints(self),
                    );
                }
                let old = std::mem::take(&mut self.inner);
                let new_set: NodeSet = old
                    .iter()
                    .map(|c| {
                        let applies = match &c.cfc {
                            Some(RunningConstraint::Adt(_, _, variant, _)) => match target_variant {
                                Some(v) => variant.is_none() || *variant == Some(v),
                                None => true,
                            },
                            Some(RunningConstraint::Closure(..)) => true,
                            _ => false,
                        };
                        if !applies {
                            return c.clone();
                        }
                        c.rebuild(|_, cfc| {
                            if let Some(RunningConstraint::Adt(_, _, _, fields) | RunningConstraint::Closure(_, _, fields)) = cfc {
                                let mut nested =
                                    fields.get(&idx).cloned().unwrap_or_else(|| field_skeleton(first));
                                nested.write_field(rest.clone(), new.clone());
                                fields.insert(idx, nested);
                            }
                        })
                    })
                    .collect();
                self.inner = Rc::new(new_set);
                self.invalidate_hash();
            }
        }
    }

    pub fn filter_variant(
        &self,
        vidx: VariantIdx,
        scope: Option<&VOID>,
        timing: Option<&InterpPass>,
    ) -> Constraints {
        let mut out = Constraints::new();
        for c in self.inner.iter() {
            match &c.cfc {
                Some(RunningConstraint::Adt(_, _, variant, _)) => {
                    if variant.is_none() || *variant == Some(vidx) {
                        let cc = c.clone();
                        let _g = scope.zip(timing).map(|(s, p)| {
                            p.timing_span(TimingCat::GetConstraintsFilterVariantPush1, s)
                        });
                        out.push(cc);
                    }
                }
                // Unknown-yet placeholder from a parametric summary: we
                // can't know at summary-build time whether the real
                // argument's variant will match `vidx`, so conservatively
                // assume it might and record the downcast onto the path -
                // substitute_params replays it against the real value later.
                Some(RunningConstraint::Param(i, path)) => {
                    let mut new_path = path.clone();
                    new_path.push(ProjStep::Downcast(vidx));
                    let c = Constraint::new(None, Some(RunningConstraint::Param(*i, new_path)));
                    let _g = scope.zip(timing).map(|(s, p)| {
                        p.timing_span(TimingCat::GetConstraintsFilterVariantPush2, s)
                    });
                    out.push(c);
                }
                _ => {}
            }
        }
        out
    }
}

/// A disjunct's content - its trait-object part and its value - interned
/// (hash-consed): every node is built through `intern`, which returns the
/// existing node for equal content, so equal content is the same allocation.
/// Equality is then a pointer compare and the hash is computed once, when the
/// node is built (profiles of the analyses that don't finish - Morphic
/// parse_json, ripgrep - spent most of their time hashing, comparing and
/// cloning these nodes, generic args included, and every deep compare found
/// its two sides equal). Immutable: a changed value is a new node
/// (`Constraint::new`, `Constraint::rebuild`).
pub struct NodeData {
    pub toc: Option<(TraitObjTy, TraitObjConstraint)>,
    pub cfc: Option<RunningConstraint>,
    hash: u64,
    /// Hash of what merge_if_one_field_differs requires to be equal (ADT
    /// def, args, variant / closure def, args; the trait-object part's
    /// for values it never merges: a cheap first test.
    shape: u64,
    /// flatten_nested's result for this node (computed on first use; a node
    /// is immutable, so its flattened set never changes).
    flat: std::cell::OnceCell<Constraints>,
}

fn node_shape(toc: &Option<(TraitObjTy, TraitObjConstraint)>, cfc: &Option<RunningConstraint>) -> u64 {
    let mut h = DefaultHasher::new();
    match cfc {
        Some(RunningConstraint::Adt(d, g, v, _)) => (0u8, d, g, v).hash(&mut h),
        Some(RunningConstraint::Closure(d, g, _)) => (1u8, d, g).hash(&mut h),
        _ => return 0,
    }
    match toc {
        None => 0u8.hash(&mut h),
        Some((t, TraitObjConstraint::Adt(d, g, v, _))) => (1u8, t, d, g, v).hash(&mut h),
        Some((t, TraitObjConstraint::Closure(d, g, _))) => (2u8, t, d, g).hash(&mut h),
    }
    h.finish() | 1
}

thread_local! {
    /// Interned nodes by content hash. Weak: a node nothing holds goes away;
    /// dead entries are purged as the table grows.
    static NODES: RefCell<(HashMap<u64, Vec<Weak<NodeData>>, PassBuild>, usize)> = RefCell::new((HashMap::default(), 1 << 16));
}

fn intern(toc: Option<(TraitObjTy, TraitObjConstraint)>, cfc: Option<RunningConstraint>) -> Rc<NodeData> {
    // Children are interned already: hashing a nested Constraint writes its
    // cached hash, a nested Constraints its cached content hash.
    let mut h = DefaultHasher::new();
    toc.hash(&mut h);
    cfc.hash(&mut h);
    let hash = h.finish();
    NODES.with(|t| {
        let mut t = t.borrow_mut();
        let (table, purge_at) = &mut *t;
        let bucket = table.entry(hash).or_default();
        for w in bucket.iter() {
            if let Some(n) = w.upgrade()
                && n.toc == toc
                && n.cfc == cfc
            {
                hc_stats::bump(&hc_stats::INTERN_HITS, 1);
                return n;
            }
        }
        hc_stats::bump(&hc_stats::INTERN_NEW, 1);
        bucket.retain(|w| w.strong_count() > 0);
        let shape = node_shape(&toc, &cfc);
        let n = Rc::new(NodeData { toc, cfc, hash, shape, flat: std::cell::OnceCell::new() });
        bucket.push(Rc::downgrade(&n));
        if table.len() >= *purge_at {
            table.retain(|_, b| {
                b.retain(|w| w.strong_count() > 0);
                !b.is_empty()
            });
            *purge_at = (table.len() * 2).max(1 << 16);
        }
        n
    })
}

/// Interned nodes alive (diagnostics).
pub fn interned_nodes() -> usize {
    NODES.with(|t| t.borrow().0.values().map(|b| b.iter().filter(|w| w.strong_count() > 0).count()).sum())
}

// Maybe organize TraitObjConstraints by trait..? Like if we have two potentially obfuscating
// dynamic calls (one for Option and one for inner TraitObj)
#[derive(Clone)]
pub struct Constraint {
    node: Rc<NodeData>,
    pub prov: TagProv,
}

impl std::ops::Deref for Constraint {
    type Target = NodeData;
    fn deref(&self) -> &NodeData {
        &self.node
    }
}

impl std::fmt::Debug for Constraint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Constraint")
            .field("toc", &self.node.toc)
            .field("cfc", &self.node.cfc)
            .field("prov", &self.prov)
            .finish()
    }
}

// Provenance isn't part of a disjunct's identity (as before interning).
impl PartialEq for Constraint {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.node, &o.node)
    }
}
impl Eq for Constraint {}
impl Hash for Constraint {
    fn hash<H: Hasher>(&self, s: &mut H) {
        s.write_u64(self.node.hash);
    }
}

impl Constraint {
    pub fn new(
        toc: Option<(TraitObjTy, TraitObjConstraint)>,
        cfc: Option<RunningConstraint>,
    ) -> Constraint {
        Self {
            node: intern(toc, cfc),
            prov: TagProv::Unknown,
        }
    }

    /// The node's content hash (computed once, when it was interned).
    pub fn node_hash(&self) -> u64 {
        self.node.hash
    }

    /// The node's identity: equal content is the same node (interning).
    pub fn node_ptr(&self) -> *const NodeData {
        Rc::as_ptr(&self.node)
    }

    /// This disjunct with its content changed by `f` (a new interned node),
    /// provenance kept.
    pub fn rebuild(
        &self,
        f: impl FnOnce(&mut Option<(TraitObjTy, TraitObjConstraint)>, &mut Option<RunningConstraint>),
    ) -> Constraint {
        let (mut toc, mut cfc) = (self.node.toc.clone(), self.node.cfc.clone());
        f(&mut toc, &mut cfc);
        Constraint { node: intern(toc, cfc), prov: self.prov.clone() }
    }

    pub fn with_prov(mut self, prov: TagProv) -> Self {
        self.prov = prov;
        self
    }

    pub fn is_cfc_closure(&self) -> bool {
        if self.cfc.is_none() {
            return false;
        }

        match self.cfc.as_ref().unwrap() {
            RunningConstraint::Closure(..) => true,
            _ => false,
        }
    }
}

pub type ADTFields = BTreeMap<usize, Constraints>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TraitObjConstraint {
    Adt(AdtDef, GenericArgs, Option<VariantIdx>, ADTFields),
    /// A closure value with its captured values (upvar index -> value), like
    /// an ADT's fields; a capture never written reads as empty.
    Closure(ClosureDef, GenericArgs, ADTFields),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Location {
    pub scope: Option<DefId>,
    pub bb: usize,
    pub stmt: usize,
}

impl Location {
    pub fn unknown() -> Self {
        Self {
            scope: None,
            bb: 0,
            stmt: 0,
        }
    }

    pub fn new_at(scope: DefId, bb: usize, stmt: usize) -> Self {
        Self {
            scope: Some(scope),
            bb,
            stmt,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagProv {
    Unknown,
    Tags(
        HashSet<(
            DefId, /* scope */
            usize, /* bb */
            usize, /* stmt */
        )>,
    ),
}

impl TagProv {
    pub fn join(&mut self, other: &TagProv) {
        match (&mut *self, other) {
            (TagProv::Unknown, _) => {}
            (_, TagProv::Unknown) => *self = TagProv::Unknown,
            (TagProv::Tags(a), TagProv::Tags(b)) => a.extend(b.iter().cloned()),
        }
    }

    /// Whether joining `other` into `self` would leave `self` unchanged.
    pub fn covers(&self, other: &TagProv) -> bool {
        match (self, other) {
            (TagProv::Unknown, _) => true,
            (_, TagProv::Unknown) => false,
            (TagProv::Tags(a), TagProv::Tags(b)) => b.is_subset(a),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RunningConstraint {
    Scalar(Option<i128>),
    Float,
    Adt(AdtDef, GenericArgs, Option<VariantIdx>, ADTFields),
    Ptr(Box<Constraint>),
    //Ref(Box<Constraint>),
    /// A closure value with its captured values (upvar index -> value), like
    /// an ADT's fields; a capture never written reads as empty.
    Closure(ClosureDef, GenericArgs, ADTFields),
    FnDef(FnDef, GenericArgs),
    FnPtr(SigVal),
    Dynamic(Vec<TraitObjTy>),
    List(Box<Constraint>),
    Tuple(Vec<Constraints>),
    Idk(Box<Constraints>),
    /// Symbolic placeholder used only while building a *parametric function
    /// summary*: "the value in argument position `usize`, with the given
    /// projection path already applied."
    Param(usize, Vec<ProjStep>),
}

impl RunningConstraint {
    /// The variant's name, for diagnostics (formatting the value itself can
    /// print whole types).
    pub fn kind_name(&self) -> &'static str {
        match self {
            RunningConstraint::Scalar(_) => "Scalar",
            RunningConstraint::Float => "Float",
            RunningConstraint::Adt(..) => "Adt",
            RunningConstraint::Ptr(_) => "Ptr",
            RunningConstraint::Closure(..) => "Closure",
            RunningConstraint::FnDef(..) => "FnDef",
            RunningConstraint::FnPtr(_) => "FnPtr",
            RunningConstraint::Dynamic(_) => "Dynamic",
            RunningConstraint::List(_) => "List",
            RunningConstraint::Tuple(_) => "Tuple",
            RunningConstraint::Idk(_) => "Idk",
            RunningConstraint::Param(..) => "Param",
        }
    }
}

/// One step of a projection path recorded onto a `Param` placeholder while
/// building a parametric summary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProjStep {
    Field(usize),
    Downcast(VariantIdx),
}

/// Replays a `Param` placeholder's recorded projection path against a real
/// argument's constraints. Deliberately duplicates (rather than reuses)
/// `Context::step_field_one`/`filter_variant`'s Adt/Tuple matching: those
/// take a `&ProjectionElem`/`VariantIdx` tied to real MIR type info, and
/// there's no legitimate `Ty` to fabricate for a placeholder step recorded
/// during summary-building - operating on a raw field index instead avoids
/// needing one.
fn apply_field_idx(base: &Constraints, idx: usize) -> Constraints {
    let mut out = Constraints::new();
    for c in base.inner.iter() {
        match &c.cfc {
            Some(RunningConstraint::Adt(_, _, _, fields))
            | Some(RunningConstraint::Closure(_, _, fields)) => {
                out.append(fields.get(&idx).cloned().unwrap_or_else(Constraints::new));
            }
            Some(RunningConstraint::Tuple(inner)) => {
                out.append(inner.get(idx).cloned().unwrap_or_else(Constraints::new));
            }
            Some(RunningConstraint::Ptr(box inner)) => {
                out.append(apply_field_idx(&Constraints::from(inner.clone()), idx));
            }
            Some(RunningConstraint::Idk(box inner_cs)) => {
                out.append(apply_field_idx(inner_cs, idx));
            }
            _ => {}
        }
    }
    out
}

fn apply_proj_path(base: &Constraints, path: &[ProjStep]) -> Constraints {
    let mut cur = base.clone();
    for step in path {
        cur = match step {
            ProjStep::Field(idx) => apply_field_idx(&cur, *idx),
            ProjStep::Downcast(vidx) => cur.filter_variant(*vidx, None, None),
        };
    }
    cur
}

fn substitute_toc(
    toc: &Option<(TraitObjTy, TraitObjConstraint)>,
    actual_args: &[Constraints],
) -> Option<(TraitObjTy, TraitObjConstraint)> {
    toc.as_ref().map(|(ty, tc)| {
        let new_tc = match tc {
            TraitObjConstraint::Adt(def, genargs, variant, fields) => {
                let mut new_fields = ADTFields::new();
                for (k, v) in fields {
                    new_fields.insert(*k, substitute_params(v, actual_args));
                }
                TraitObjConstraint::Adt(def.clone(), genargs.clone(), *variant, new_fields)
            }
            TraitObjConstraint::Closure(cdef, genargs, captures) => {
                let mut new_captures = ADTFields::new();
                for (k, v) in captures {
                    new_captures.insert(*k, substitute_params(v, actual_args));
                }
                TraitObjConstraint::Closure(*cdef, genargs.clone(), new_captures)
            }
        };
        (ty.clone(), new_tc)
    })
}

pub fn memoize_by_rc<K, T>(
    cache: &RefCell<HashMap<(usize, K), (Weak<NodeSet>, T)>>,
    cs: &Constraints,
    extra_key: K,
    compute: impl FnOnce() -> T,
) -> T
where
    K: Hash + Eq,
    T: Clone,
{
    let full_key = (Rc::as_ptr(&cs.inner) as usize, extra_key);
    if let Some((weak, cached)) = cache.borrow().get(&full_key) {
        if weak.upgrade().is_some() {
            return cached.clone();
        }
    }
    let result = compute();
    let mut cache = cache.borrow_mut();
    // Entries outlive their keys: the result is held strongly, and the Weak
    // keeps the key's allocation. Drop dead entries every PURGE_EVERY
    // insertions into this cache (amortized O(live entries / PURGE_EVERY)
    // per insert) - without it every value ever memoized stayed alive until
    // the end of the run. Purging only at power-of-two sizes (the first fix)
    // still let dead entries pile up between purges: in ripgrep ~200k dead
    // widen_constraints results (~100 KB each) held 20-30 GB, until the
    // memory guard stopped the run before the cache reached 2^20.
    // Also at power-of-two sizes, as before: early on, while the caches are
    // small, that purges more often than every PURGE_EVERY insertions.
    const PURGE_EVERY: u64 = 1 << 14;
    thread_local!(static INSERTS: RefCell<HashMap<usize, u64>> = RefCell::new(HashMap::default()));
    let purge = INSERTS.with(|m| {
        let mut m = m.borrow_mut();
        let n = m.entry(&*cache as *const HashMap<_, _> as usize).or_default();
        *n += 1;
        *n % PURGE_EVERY == 0
    });
    if purge || (cache.len() >= 4096 && cache.len().is_power_of_two()) {
        cache.retain(|_, (weak, _)| weak.strong_count() > 0);
    }
    cache.insert(full_key, (Rc::downgrade(&cs.inner), result.clone()));
    result
}

pub fn hash_val<T: Hash>(val: &T) -> u64 {
    let mut h = DefaultHasher::new();
    val.hash(&mut h);
    h.finish()
}

thread_local! {
    static CONSTRAINTS_SIZE_CACHE: RefCell<HashMap<(usize, ()), (Weak<NodeSet>, usize)>> = RefCell::new(HashMap::default());
    static CONTAINS_PARAM_CACHE: RefCell<HashMap<(usize, ()), (Weak<NodeSet>, bool)>> = RefCell::new(HashMap::default());
    static WIDEN_CONSTRAINTS_CACHE: RefCell<HashMap<(usize, ()), (Weak<NodeSet>, Constraints)>> = RefCell::new(HashMap::default());
    static WIDEN_SCALARS_CACHE: RefCell<HashMap<(usize, ()), (Weak<NodeSet>, Constraints)>> = RefCell::new(HashMap::default());
    // Real cache (not diagnostic) - flatten_all's own output, keyed on the
    // same Rc identity the diagnostic above confirmed is redundant ~99.96%
    // of the time. Separate from FLATTEN_ALL_SEEN, which stays purely as a
    // hit-rate counter so we can confirm this cache is actually paying off.
    static FLATTEN_ALL_CACHE: RefCell<HashMap<(usize, ()), (Weak<NodeSet>, Constraints)>> = RefCell::new(HashMap::default());
    // Diagnostic only (no caching/behavior change): tracks whether flatten_all
    // is repeatedly called on the *same* underlying Rc<NodeSet>
    // (same allocation, confirmed still alive via Weak::upgrade - not just a
    // reused address) - a high hit rate would mean flatten_all is a strong
    // candidate for the same memoize_by_rc treatment already used above.
    static FLATTEN_ALL_SEEN: RefCell<HashMap<usize, Weak<NodeSet>>> =
        RefCell::new(HashMap::default());
    static FLATTEN_ALL_HITS: Cell<u64> = Cell::new(0);
    static FLATTEN_ALL_MISSES: Cell<u64> = Cell::new(0);
    // project_value's result for a value (by Rc identity), a field path and
    // whether it's a static's value: a read of a field path recomputes the
    // union of the field's values over the base's disjuncts - with large
    // values, merges for minutes - though the base usually hasn't changed
    // since the last read of that path.
    static PROJECT_VALUE_CACHE: RefCell<HashMap<(usize, (Vec<ProjectionElem>, bool)), (Weak<NodeSet>, Option<Constraints>)>> =
        RefCell::new(HashMap::default());
}

/// Diagnostics (VERIFOPT_CACHE_SIZES): entries / dead entries (key dropped)
/// of a memoize_by_rc cache.
pub fn rc_cache_size<K, T>(cache: &RefCell<HashMap<(usize, K), (Weak<NodeSet>, T)>>) -> (usize, usize) {
    let cache = cache.borrow();
    (cache.len(), cache.values().filter(|(w, _)| w.strong_count() == 0).count())
}

/// Diagnostics: this module's memoize_by_rc caches, as "name=entries/dead ...".
pub fn rc_cache_sizes() -> String {
    let mut out = String::new();
    let mut add = |name: &str, (n, dead): (usize, usize)| out.push_str(&format!("{name}={n}/{dead} "));
    CONTAINS_PARAM_CACHE.with(|c| add("contains_param", rc_cache_size(c)));
    WIDEN_CONSTRAINTS_CACHE.with(|c| add("widen", rc_cache_size(c)));
    FLATTEN_ALL_CACHE.with(|c| add("flatten_all", rc_cache_size(c)));
    PROJECT_VALUE_CACHE.with(|c| add("project_value", rc_cache_size(c)));
    FLATTEN_ALL_SEEN.with(|c| {
        let c = c.borrow();
        add("flatten_seen", (c.len(), c.values().filter(|w| w.strong_count() == 0).count()))
    });
    out
}

/// Diagnostic only - records whether this exact `Constraints` allocation
/// (not just an equal one) has been seen by `flatten_all` before. Returns
/// nothing; updates thread-local hit/miss counters that `dump_flatten_all_cache_stats`
/// reports. Cheap: one hashmap probe + insert per call, no recursion, no
/// change to flatten_all's actual output.
fn record_flatten_all_rc_identity(constraints: &Constraints) {
    let ptr = Rc::as_ptr(&constraints.inner) as usize;
    let is_hit = FLATTEN_ALL_SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        // A hit only counts if the *same allocation* is still alive -
        // if the old Rc at this address was dropped and a new, unrelated
        // one happened to be allocated at the same freed address, upgrade()
        // fails and we correctly treat this as a miss, not a false hit.
        let hit = seen
            .get(&ptr)
            .map(|w| w.upgrade().is_some())
            .unwrap_or(false);
        // Same purge as memoize_by_rc: a Weak keeps its allocation alive.
        if seen.len() >= 4096 && seen.len().is_power_of_two() {
            seen.retain(|_, w| w.strong_count() > 0);
        }
        seen.insert(ptr, Rc::downgrade(&constraints.inner));
        hit
    });
    if is_hit {
        FLATTEN_ALL_HITS.with(|c| c.set(c.get() + 1));
    } else {
        FLATTEN_ALL_MISSES.with(|c| c.set(c.get() + 1));
    }
}

/// Diagnostic only - prints the running flatten_all Rc-identity hit rate.
/// Call this from the same periodic/final checkpoints that print
/// TOTAL WALL CLOCK, so partial data survives even if the run panics
/// before finishing.
pub fn dump_flatten_all_cache_stats(label: &str) {
    let hits = FLATTEN_ALL_HITS.with(|c| c.get());
    let misses = FLATTEN_ALL_MISSES.with(|c| c.get());
    let total = hits + misses;
    warn!(
        "FLATTEN_ALL RC IDENTITY STATS [{}]: hits={} misses={} total={} hit_rate={:.2}%",
        label,
        hits,
        misses,
        total,
        100.0 * hits as f64 / total.max(1) as f64
    );
}

pub fn constraints_size(cs: &Constraints) -> usize {
    CONSTRAINTS_SIZE_CACHE
        .with(|cache| memoize_by_rc(cache, cs, (), || cs.inner.iter().map(constraint_size).sum()))
}

fn constraint_size(c: &Constraint) -> usize {
    1 + c.cfc.as_ref().map(rc_size).unwrap_or(0)
        + c.toc.as_ref().map(|(_, tc)| toc_size(tc)).unwrap_or(0)
}

fn rc_size(rc: &RunningConstraint) -> usize {
    match rc {
        RunningConstraint::Adt(_, _, _, fields) | RunningConstraint::Closure(_, _, fields) => {
            fields.values().map(constraints_size).sum()
        }
        RunningConstraint::Ptr(inner) => constraint_size(inner),
        RunningConstraint::List(inner) => constraint_size(inner),
        RunningConstraint::Tuple(elems) => elems.iter().map(constraints_size).sum(),
        RunningConstraint::Idk(inner) => constraints_size(inner),
        _ => 0,
    }
}

fn toc_size(tc: &TraitObjConstraint) -> usize {
    match tc {
        TraitObjConstraint::Adt(_, _, _, fields) | TraitObjConstraint::Closure(_, _, fields) => {
            fields.values().map(constraints_size).sum()
        }
    }
}

pub fn widen_constraints(cs: &Constraints) -> Constraints {
    WIDEN_CONSTRAINTS_CACHE.with(|cache| {
        memoize_by_rc(cache, cs, (), || {
            let mut out = Constraints::new();
            for c in cs.inner.iter() {
                out.push(widen_constraint(c));
            }
            out
        })
    })
}

/// Diagnostics: node counts of `cs` by ADT (or node kind), counted as
/// constraints_size counts them (a shared value once per occurrence);
/// `memo` by value identity keeps the walk linear in distinct values.
pub fn adt_histogram(
    cs: &Constraints,
    memo: &mut HashMap<usize, Rc<HashMap<String, usize>>>,
) -> Rc<HashMap<String, usize>> {
    let key = Rc::as_ptr(&cs.inner) as usize;
    if let Some(h) = memo.get(&key) {
        return h.clone();
    }
    let mut h: HashMap<String, usize> = HashMap::default();
    let add = |h: &mut HashMap<String, usize>, sub: &HashMap<String, usize>| {
        for (k, v) in sub {
            *h.entry(k.clone()).or_default() += v;
        }
    };
    fn one(c: &Constraint, h: &mut HashMap<String, usize>, memo: &mut HashMap<usize, Rc<HashMap<String, usize>>>) {
        let fields = |f: &ADTFields, h: &mut HashMap<String, usize>, memo: &mut HashMap<usize, Rc<HashMap<String, usize>>>| {
            for v in f.values() {
                let sub = adt_histogram(v, memo);
                for (k, n) in sub.iter() {
                    *h.entry(k.clone()).or_default() += n;
                }
            }
        };
        if let Some((_, tc)) = &c.toc {
            match tc {
                TraitObjConstraint::Adt(def, _, _, f) => {
                    *h.entry(def.0.name()).or_default() += 1;
                    fields(f, h, memo);
                }
                TraitObjConstraint::Closure(_, _, f) => {
                    *h.entry("<closure>".to_string()).or_default() += 1;
                    fields(f, h, memo);
                }
            }
        }
        match &c.cfc {
            Some(RunningConstraint::Adt(def, _, _, f)) => {
                *h.entry(def.0.name()).or_default() += 1;
                fields(f, h, memo);
            }
            Some(RunningConstraint::Closure(_, _, f)) => {
                *h.entry("<closure>".to_string()).or_default() += 1;
                fields(f, h, memo);
            }
            Some(RunningConstraint::Ptr(i)) | Some(RunningConstraint::List(i)) => {
                *h.entry("<ptr/list>".to_string()).or_default() += 1;
                one(i, h, memo);
            }
            Some(RunningConstraint::Tuple(es)) => {
                *h.entry("<tuple>".to_string()).or_default() += 1;
                for e in es {
                    let sub = adt_histogram(e, memo);
                    for (k, n) in sub.iter() {
                        *h.entry(k.clone()).or_default() += n;
                    }
                }
            }
            Some(RunningConstraint::Idk(i)) => {
                *h.entry("<idk>".to_string()).or_default() += 1;
                let sub = adt_histogram(i, memo);
                for (k, n) in sub.iter() {
                    *h.entry(k.clone()).or_default() += n;
                }
            }
            Some(other) => {
                *h.entry(format!("<{}>", other.kind_name())).or_default() += 1;
            }
            None => {}
        }
    }
    for c in cs.inner.iter() {
        let mut sub: HashMap<_, _> = HashMap::default();
        one(c, &mut sub, memo);
        add(&mut h, &sub);
    }
    let r = Rc::new(h);
    memo.insert(key, r.clone());
    r
}

/// Forgets the scalars in `cs` (and enum variants, with their fields) but
/// keeps its structure: struct fields, the objects pointers lead to (a
/// pointer's value is its pointee's), trait objects' concrete types. For
/// values a skipped call could have written through a `&mut` whose type's
/// pointer fields aren't public (InterpPass::havoc_mut_args, `fmt::Formatter`):
/// the callee can change data, not which objects those fields point to -
/// unlike widen_constraints, which forgets the pointers too, so the writer
/// behind a Formatter became every `fmt::Write` impl.
pub fn widen_scalars(cs: &Constraints) -> Constraints {
    WIDEN_SCALARS_CACHE.with(|cache| {
        memoize_by_rc(cache, cs, (), || {
            let mut out = Constraints::new();
            for c in cs.inner.iter() {
                out.push(widen_scalars_one(c));
            }
            out
        })
    })
}

/// Diagnosis only (VERIFOPT_CUT_KEEP_ENUMS=1): widen_scalars keeps enum
/// variants and their fields, like a struct's.
fn keep_enums() -> bool {
    static KEEP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KEEP.get_or_init(|| std::env::var_os("VERIFOPT_CUT_KEEP_ENUMS").is_some())
}

fn widen_scalars_fields(fields: &ADTFields) -> ADTFields {
    fields.iter().map(|(k, v)| (*k, widen_scalars(v))).collect()
}

fn widen_scalars_one(c: &Constraint) -> Constraint {
    let toc = c.toc.as_ref().map(|(ty, tc)| {
        let tc = match tc {
            TraitObjConstraint::Adt(def, genargs, variant, fields) => {
                if def.kind().is_enum() && !keep_enums() {
                    TraitObjConstraint::Adt(def.clone(), genargs.clone(), None, ADTFields::new())
                } else {
                    TraitObjConstraint::Adt(def.clone(), genargs.clone(), *variant, widen_scalars_fields(fields))
                }
            }
            TraitObjConstraint::Closure(cdef, genargs, captures) => {
                TraitObjConstraint::Closure(*cdef, genargs.clone(), widen_scalars_fields(captures))
            }
        };
        (ty.clone(), tc)
    });
    let cfc = c.cfc.as_ref().map(|rc| match rc {
        RunningConstraint::Scalar(_) => RunningConstraint::Scalar(None),
        RunningConstraint::Adt(def, genargs, _, _) if def.kind().is_enum() && !keep_enums() => {
            RunningConstraint::Adt(def.clone(), genargs.clone(), None, ADTFields::new())
        }
        RunningConstraint::Adt(def, genargs, variant, fields) => {
            RunningConstraint::Adt(def.clone(), genargs.clone(), *variant, widen_scalars_fields(fields))
        }
        RunningConstraint::Ptr(inner) => RunningConstraint::Ptr(Box::new(widen_scalars_one(inner))),
        RunningConstraint::Closure(cdef, genargs, captures) => {
            RunningConstraint::Closure(*cdef, genargs.clone(), widen_scalars_fields(captures))
        }
        RunningConstraint::List(inner) => RunningConstraint::List(Box::new(widen_scalars_one(inner))),
        RunningConstraint::Tuple(elems) => RunningConstraint::Tuple(elems.iter().map(widen_scalars).collect()),
        RunningConstraint::Idk(inner) => RunningConstraint::Idk(Box::new(widen_scalars(inner))),
        other => other.clone(),
    });
    Constraint::new(toc, cfc)
}

fn widen_constraint(c: &Constraint) -> Constraint {
    let toc = c.toc.as_ref().map(|(ty, tc)| (ty.clone(), widen_toc(tc)));
    let cfc = c.cfc.as_ref().map(widen_rc);
    Constraint::new(toc, cfc)
}

fn widen_toc(tc: &TraitObjConstraint) -> TraitObjConstraint {
    match tc {
        TraitObjConstraint::Adt(def, genargs, _, fields) => {
            if !fields.is_empty() {
                crate::assumptions::note_dropped_fields(&def.0.name());
            }
            TraitObjConstraint::Adt(def.clone(), genargs.clone(), None, ADTFields::new())
        }
        TraitObjConstraint::Closure(cdef, genargs, captures) => {
            if !captures.is_empty() {
                crate::assumptions::note_dropped_fields(&cdef.0.name());
            }
            TraitObjConstraint::Closure(*cdef, genargs.clone(), ADTFields::new())
        }
    }
}

fn widen_rc(rc: &RunningConstraint) -> RunningConstraint {
    match rc {
        RunningConstraint::Scalar(_) => RunningConstraint::Scalar(None),
        RunningConstraint::Float => RunningConstraint::Float,
        RunningConstraint::Adt(def, genargs, _, fields) => {
            if !fields.is_empty() {
                crate::assumptions::note_dropped_fields(&def.0.name());
            }
            RunningConstraint::Adt(def.clone(), genargs.clone(), None, ADTFields::new())
        }
        RunningConstraint::Ptr(inner) => RunningConstraint::Ptr(Box::new(widen_constraint(inner))),
        RunningConstraint::Closure(cdef, genargs, captures) => {
            if !captures.is_empty() {
                crate::assumptions::note_dropped_fields(&cdef.0.name());
            }
            RunningConstraint::Closure(*cdef, genargs.clone(), ADTFields::new())
        }
        RunningConstraint::FnDef(fndef, genargs) => {
            RunningConstraint::FnDef(*fndef, genargs.clone())
        }
        RunningConstraint::FnPtr(sig) => RunningConstraint::FnPtr(sig.clone()),
        RunningConstraint::Dynamic(tys) => RunningConstraint::Dynamic(tys.clone()),
        RunningConstraint::List(inner) => {
            RunningConstraint::List(Box::new(widen_constraint(inner)))
        }
        RunningConstraint::Tuple(elems) => {
            RunningConstraint::Tuple(elems.iter().map(widen_constraints).collect())
        }
        RunningConstraint::Idk(inner) => RunningConstraint::Idk(Box::new(widen_constraints(inner))),
        // Drop the projection path entirely, not just its shape
        RunningConstraint::Param(i, _) => RunningConstraint::Param(*i, vec![]),
    }
}

pub fn contains_param(cs: &Constraints) -> bool {
    CONTAINS_PARAM_CACHE.with(|cache| {
        memoize_by_rc(cache, cs, (), || {
            cs.inner.iter().any(constraint_contains_param)
        })
    })
}

fn constraint_contains_param(c: &Constraint) -> bool {
    match &c.cfc {
        Some(RunningConstraint::Param(..)) => true,
        Some(RunningConstraint::Adt(_, _, _, fields))
        | Some(RunningConstraint::Closure(_, _, fields)) => fields.values().any(contains_param),
        Some(RunningConstraint::Tuple(inner)) => inner.iter().any(contains_param),
        Some(RunningConstraint::Ptr(box inner)) => constraint_contains_param(inner),
        Some(RunningConstraint::List(box inner)) => constraint_contains_param(inner),
        Some(RunningConstraint::Idk(box inner_cs)) => contains_param(inner_cs),
        _ => false,
    }
}

pub fn substitute_params(summary: &Constraints, actual_args: &[Constraints]) -> Constraints {
    let mut out = Constraints::new();
    for c in summary.inner.iter() {
        out.append(substitute_params_constraint(c, actual_args));
    }
    out
}

fn substitute_params_constraint(c: &Constraint, actual_args: &[Constraints]) -> Constraints {
    let toc = substitute_toc(&c.toc, actual_args);

    match &c.cfc {
        Some(RunningConstraint::Param(i, path)) => {
            // A bare Param can carry its own toc from resolve_arg (e.g. a
            // trait-object argument passed straight through), which the
            // caller-substituted toc above would double up on - the actual
            // argument's own toc (if any) is exactly what belongs here
            // instead, since this whole disjunct *is* that argument.
            let base = actual_args
                .get(*i)
                .cloned()
                .unwrap_or_else(Constraints::new);
            apply_proj_path(&base, path)
        }
        Some(RunningConstraint::Adt(def, genargs, variant, fields)) => {
            let mut new_fields = ADTFields::new();
            for (k, v) in fields {
                new_fields.insert(*k, substitute_params(v, actual_args));
            }
            Constraints::from(
                Constraint::new(
                    toc,
                    Some(RunningConstraint::Adt(
                        def.clone(),
                        genargs.clone(),
                        *variant,
                        new_fields,
                    )),
                )
                .with_prov(c.prov.clone()),
            )
        }
        Some(RunningConstraint::Tuple(inner)) => {
            let new_inner = inner
                .iter()
                .map(|cs| substitute_params(cs, actual_args))
                .collect();
            Constraints::from(
                Constraint::new(toc, Some(RunningConstraint::Tuple(new_inner)))
                    .with_prov(c.prov.clone()),
            )
        }
        Some(RunningConstraint::Ptr(inner)) => {
            let substituted = substitute_params(&Constraints::from((**inner).clone()), actual_args);
            let mut out = Constraints::new();
            for sc in substituted.inner.iter() {
                out.push(
                    Constraint::new(
                        toc.clone(),
                        Some(RunningConstraint::Ptr(Box::new(sc.clone()))),
                    )
                    .with_prov(c.prov.clone()),
                );
            }
            out
        }
        Some(RunningConstraint::List(inner)) => {
            let substituted = substitute_params(&Constraints::from((**inner).clone()), actual_args);
            let mut out = Constraints::new();
            for sc in substituted.inner.iter() {
                out.push(
                    Constraint::new(
                        toc.clone(),
                        Some(RunningConstraint::List(Box::new(sc.clone()))),
                    )
                    .with_prov(c.prov.clone()),
                );
            }
            out
        }
        Some(RunningConstraint::Idk(inner_cs)) => {
            let substituted = substitute_params(inner_cs, actual_args);
            Constraints::from(
                Constraint::new(toc, Some(RunningConstraint::Idk(Box::new(substituted))))
                    .with_prov(c.prov.clone()),
            )
        }
        Some(RunningConstraint::Closure(cdef, genargs, captures)) => {
            let mut new_captures = ADTFields::new();
            for (k, v) in captures {
                new_captures.insert(*k, substitute_params(v, actual_args));
            }
            Constraints::from(
                Constraint::new(
                    toc,
                    Some(RunningConstraint::Closure(*cdef, genargs.clone(), new_captures)),
                )
                .with_prov(c.prov.clone()),
            )
        }
        // Scalar/Float/Dynamic/FnDef/FnPtr/None: nothing nested that
        // summary-building could have planted a Param inside.
        _ => Constraints::from(Constraint::new(toc, c.cfc.clone()).with_prov(c.prov.clone())),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TraitObjTy {
    //pub bound_tys: Vec<(DefId, String)>,
    //pub bound_regions: Vec<(DefId, String)>,
    pub def: TraitDef,
    pub genargs: GenericArgs,
}

impl TraitObjTy {
    pub fn new_from_bound_existential(binder: &Binder<ExistentialPredicate>) -> Option<TraitObjTy> {
        //let mut bound_tys = Vec::new();
        //let mut bound_regions = Vec::new();
        if !binder.bound_vars.is_empty() {
            //debug!("handle bound vars");
            //    for bound_var in &binder.bound_vars {
            //        match bound_var {
            //            BoundVariableKind::Ty(ty) => match ty {
            //                BoundTyKind::Param(def, s) => bound_tys.push((def.0, s.clone())),
            //                _ => {}
            //            },
            //            BoundVariableKind::Region(region) => match region {
            //                BoundRegionKind::BrNamed(def, s) => bound_regions.push((def.0, s.clone())),
            //                _ => {}
            //            },
            //            _ => {}
            //        }
            //    }
        }

        match binder.clone().skip_binder() {
            ExistentialPredicate::Trait(trait_ref) => {
                return Some(Self {
                    def: trait_ref.def_id,
                    genargs: trait_ref.generic_args,
                });
            }
            ExistentialPredicate::Projection(proj) => {
                return Some(Self {
                    def: proj.def_id,
                    genargs: proj.generic_args,
                });
            }
            ExistentialPredicate::AutoTrait(_trait_def) => None,
        }
    }

    pub fn is_fn_trait(&self) -> bool {
        matches!(
            self.def.name().as_str(),
            "std::ops::Fn"
                | "std::ops::FnMut"
                | "std::ops::FnOnce"
                | "std::ops::Fn::Output"
                | "std::ops::FnMut::Output"
                | "std::ops::FnOnce::Output"
        )
    }

    pub fn is_universal_trait(&self) -> bool {
        matches!(self.def.name().as_str(), "core::error::Erased")
    }
}

/// Whether `trait_path` names one of the traits a closure (or fn item) can
/// be dispatched through: Fn/FnMut/FnOnce and their async counterparts.
/// Unlike TraitObjTy::is_fn_trait this takes a plain path, and accepts both
/// `std::` and `core::` spellings (no_std crates print the latter).
pub fn is_fn_family_trait_path(trait_path: &str) -> bool {
    let Some(name) = trait_path
        .strip_prefix("std::ops::")
        .or_else(|| trait_path.strip_prefix("core::ops::"))
    else {
        return false;
    };
    matches!(name, "Fn" | "FnMut" | "FnOnce" | "AsyncFn" | "AsyncFnMut" | "AsyncFnOnce")
}

/// Whether a closure is a valid dispatch target for a call through
/// `trait_defid`. A closure only implements the Fn-family traits (plus
/// auto/marker traits, which have no methods to dispatch), so it must
/// never be offered as a candidate for anything else - e.g. a closure
/// stored in `Map<I, F>`'s `f` field is not an implementation of
/// `Iterator`, even though it's reachable from a `dyn Iterator` value.
pub fn closure_can_implement(trait_defid: &DefId) -> bool {
    is_fn_family_trait_path(&trait_defid.name())
}

/// Same check as closure_can_implement, but from a trait *method*'s DefId
/// (e.g. `std::ops::FnMut::call_mut`), by stripping the method segment.
pub fn is_fn_family_method(method_defid: &DefId) -> bool {
    let name = method_defid.name();
    match name.rsplit_once("::") {
        Some((trait_path, _method)) => is_fn_family_trait_path(trait_path),
        None => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgSet {
    pub args: Vec<HashSet<Constraint>>,
}

impl ArgSet {
    pub fn new(constraints: &[Constraints]) -> Self {
        let args = constraints
            .iter()
            .map(|cs| cs.inner.iter().cloned().collect::<HashSet<Constraint>>())
            .collect();

        ArgSet { args }
    }
}

impl Hash for ArgSet {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for arg in &self.args {
            let mut acc: u64 = 0;

            for c in arg {
                let mut h = DefaultHasher::new();
                c.hash(&mut h);
                acc = acc.wrapping_add(h.finish());
            }

            acc.hash(state);
        }
    }
}

pub type SummaryKey = (VOID, ArgSet);

pub fn summary_key(
    ipass: &InterpPass,
    scope: VOID,
    ctxt: &Context,
    term_span: &Span,
    caller_scope: &VOID,
    body: &Body,
    local_decls: &[LocalDecl],
    args: &Vec<Operand>,
    is_closure: bool,
) -> SummaryKey {
    let cs: Vec<Constraints> = ipass.collect_resolved_args(
        ctxt,
        term_span,
        caller_scope,
        &body,
        local_decls,
        args,
        is_closure,
    );

    (scope, ArgSet::new(&cs))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    pub cstore: ConstraintStore,
    pub bb_written_places: HashMap<VOID, HashSet<Place>>,
}

impl Context {
    pub fn new(cstore: ConstraintStore) -> Context {
        Self {
            cstore,
            bb_written_places: HashMap::default(),
        }
    }

    pub fn empty() -> Context {
        Self {
            cstore: ConstraintStore::new(),
            bb_written_places: HashMap::default(),
        }
    }

    pub fn set_scoped_constraints(
        &mut self,
        scope: &VOID,
        place: &Place,
        constraints: Constraints,
        timing: Option<&InterpPass>,
    ) {
        self.set_constraints(scope, place, constraints, timing, true);
    }

    /// The write of an assignment to `written` (a statement's or a call's
    /// destination), stored at `target` (`written` itself, or its base local
    /// for a field write): through alias edges only if `written` goes
    /// through a Deref - otherwise it's an assignment to the place itself
    /// (see set_local_constraints).
    pub fn assign_constraints(
        &mut self,
        scope: &VOID,
        written: &Place,
        target: &Place,
        constraints: Constraints,
        timing: Option<&InterpPass>,
    ) {
        let through_pointer = written.projection.contains(&ProjectionElem::Deref);
        self.set_constraints(scope, target, constraints, timing, through_pointer);
    }

    /// set_scoped_constraints for an assignment *to* `place` rather than
    /// through it: `place` has no Deref (e.g. `_2 = copy _5`, a call's
    /// destination), so it's written itself, without following its alias
    /// edges - for a pointer-typed local that's a rebinding, not a write
    /// into its old pointee.
    pub fn set_local_constraints(
        &mut self,
        scope: &VOID,
        place: &Place,
        constraints: Constraints,
        timing: Option<&InterpPass>,
    ) {
        self.set_constraints(scope, place, constraints, timing, false);
    }

    fn set_constraints(
        &mut self,
        scope: &VOID,
        place: &Place,
        constraints: Constraints,
        timing: Option<&InterpPass>,
        follow_refs: bool,
    ) {
        let _g = timing.map(|p| p.timing_span(TimingCat::SetScopedConstraints, scope));
        let already_written = self
            .bb_written_places
            .get(scope)
            .map(|s| s.contains(place))
            .unwrap_or(false);
        if already_written {
            debug!("REPLACE value (already written)");
            let _g = timing.map(|p| p.timing_span(TimingCat::SetScopedConstraintsReplace, scope));
            let (key, value) = (MapKey::Var(place.clone()), Box::new(MapValue::Constraints(constraints)));
            if follow_refs {
                self.cstore.scoped_replace(scope, key, value);
            } else {
                self.cstore.scoped_replace_local(scope, key, value);
            }
        } else {
            debug!("UPDATE value");
            self.bb_written_places
                .entry(scope.clone())
                .or_default()
                .insert(place.clone());
            let _g = timing.map(|p| p.timing_span(TimingCat::SetScopedConstraintsUpdate, scope));
            let (key, value) = (MapKey::Var(place.clone()), Box::new(MapValue::Constraints(constraints)));
            if follow_refs {
                self.cstore.scoped_update(scope, key, value, timing);
            } else {
                self.cstore.scoped_update_local(scope, key, value, timing);
            }
        }
    }

    pub fn step_field(
        &self,
        scope: &VOID,
        constraints: &Constraints,
        elem: &ProjectionElem,
        timing: Option<&InterpPass>,
    ) -> Constraints {
        let mut out = Constraints::new();
        for constraint in constraints.inner.iter() {
            let res = self.step_field_one(scope, constraint, elem, timing);
            let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldAppend, scope));
            out.append(res);
        }
        out
    }

    /// What a read through a Box/Arc/Rc's own internals yields: the pointer
    /// to its contents - which, since references and raw pointers are
    /// represented by their pointee's constraint (see convert's Rvalue::Ref
    /// / AddressOf, and Deref being a no-op in get_constraints), is just the
    /// contents themselves.
    ///
    /// Previously every such read went through flatten_all, which returns
    /// the wrapper itself *and* everything nested anywhere inside it. For a
    /// `Box<dyn Iterator>` dispatch - whose receiver is read through
    /// `((*self).0: Unique).0: NonNull` after Box-deref lowering - that made
    /// the receiver a mix of the Box (with and without its trait-object
    /// constraint), the iterator, and the iterator's own scalar fields, so
    /// the Box's forwarding `<Box<I, A> as Iterator>::next` became a
    /// spurious dispatch target (ripgrep's search loop, `box_dyn_iter`).
    ///
    /// Only wrappers in the shape stub_wrapper_new builds - a single field 0
    /// holding the contents - are unwrapped; anything else (Idk, a wrapper
    /// converted from its type, ...) keeps the imprecise-but-sound flatten.
    /// Nested wrappers are unwrapped one level only: for `Box<Box<T>>` the
    /// result is the inner Box, the real object (see `box_box_dyn_iter`).
    fn wrapper_contents_or_flatten(
        &self,
        constraints: &Constraints,
        scope: &VOID,
        timing: Option<&InterpPass>,
    ) -> Constraints {
        let mut out = Constraints::new();
        for constraint in constraints.inner.iter() {
            match &constraint.cfc {
                Some(RunningConstraint::Adt(adtdef, _, _, fields))
                    if crate::convert::is_pointer_wrapper_defid(adtdef)
                        && fields.len() == 1
                        && fields.get(&0).is_some_and(|c| !c.inner.is_empty()) =>
                {
                    out.append(fields[&0].clone());
                }
                _ => out.append(self.flatten_one(constraint, scope, timing)),
            }
        }
        out
    }

    /// Recursively unions every constraint reachable inside `constraints`,
    /// discarding all field/variant/tuple structure. Used in place of
    /// `step_field`/`filter_variant` for reads through types we've decided
    /// not to model with precise field indices (see `is_opaque_internal`)
    /// - safe even though it's imprecise, since it can only ever surface
    /// *more* candidates than a precise lookup would, never fewer
    pub fn flatten_all(
        &self,
        constraints: &Constraints,
        scope: &VOID,
        timing: Option<&InterpPass>,
    ) -> Constraints {
        debug!("flatten_all: constraints_size={}", constraints.inner.len());
        record_flatten_all_rc_identity(constraints);
        let _g = timing.map(|p| p.timing_span(TimingCat::FlattenAll, scope));
        FLATTEN_ALL_CACHE.with(|cache| {
            memoize_by_rc(cache, constraints, (), || {
                let mut out = Constraints::new();
                for constraint in constraints.inner.iter() {
                    let _g1 = timing.map(|p| p.timing_span(TimingCat::FlattenOne, scope));
                    let flat = self.flatten_one(constraint, scope, timing);
                    drop(_g1);

                    let _g2 = timing.map(|p| p.timing_span(TimingCat::FlattenAllAppend, scope));
                    out.append_distinct(flat);
                    drop(_g2);
                }
                out
            })
        })
    }

    /// `constraint` and every value nested anywhere in it: flatten_nested,
    /// whose per-node cache (and DAG-aware walk) this shares. The recursive
    /// walk this replaced re-descended into every shared sub-value on every
    /// call - with scope ids, most of ripgrep's time was merging under it.
    fn flatten_one(
        &self,
        constraint: &Constraint,
        _scope: &VOID,
        _timing: Option<&InterpPass>,
    ) -> Constraints {
        let mut out = Constraints::new();
        flatten_nested(constraint, &mut out);
        out
    }

    fn step_field_one(
        &self,
        scope: &VOID,
        constraint: &Constraint,
        elem: &ProjectionElem,
        timing: Option<&InterpPass>,
    ) -> Constraints {
        match &constraint.cfc {
            // A field the value doesn't have - widened away, or of an "any
            // value of the type" value - is any value of the field's type,
            // not nothing: reading it as nothing lost trait objects and made
            // branches on it unreachable (plan A, merge_widened_field).
            Some(RunningConstraint::Adt(_, _, _, fields)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOneAdt, scope));
                fields
                    .get(&adt_field_idx(elem))
                    .cloned()
                    .unwrap_or_else(|| unknown_field_value(elem, scope, timing))
            }
            // An upvar read in a closure body: `(*_1).i` / `_1.i`.
            Some(RunningConstraint::Closure(_, _, captures)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOneAdt, scope));
                captures
                    .get(&adt_field_idx(elem))
                    .cloned()
                    .unwrap_or_else(|| unknown_field_value(elem, scope, timing))
            }
            Some(RunningConstraint::Tuple(inner)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOneTuple, scope));
                match elem {
                    ProjectionElem::Field(idx, _) => inner
                        .get(*idx)
                        .cloned()
                        .unwrap_or_else(|| unknown_field_value(elem, scope, timing)),
                    _ => Constraints::new(),
                }
            }
            Some(RunningConstraint::Ptr(box inner)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOnePtr, scope));
                self.step_field_one(scope, inner, elem, timing)
            }
            // A sequence's elements: like Idk below, a field of "an element"
            // (a pointer to a List is also a pointer to its elements).
            Some(RunningConstraint::List(box inner)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOneIdk, scope));
                self.step_field_one(scope, inner, elem, timing)
            }
            Some(RunningConstraint::Idk(box inner_cs)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOneIdk, scope));
                let mut out = Constraints::new();
                for ic in inner_cs.inner.iter() {
                    out.append(self.step_field_one(scope, ic, elem, timing));
                }
                out
            }
            // Unknown-yet placeholder from a parametric summary: don't
            // collapse to "no info" the moment code reads a field off a
            // parameter - extend the path instead, so substitute_params can
            // replay this exact field access against the real argument.
            Some(RunningConstraint::Param(i, path)) => {
                let _g = timing.map(|p| p.timing_span(TimingCat::StepFieldOneParam, scope));
                let mut new_path = path.clone();
                new_path.push(ProjStep::Field(adt_field_idx(elem)));
                Constraints::from(Constraint::new(
                    None,
                    Some(RunningConstraint::Param(*i, new_path)),
                ))
            }
            // Scalar/Float/Dynamic/Closure/etc: this disjunct has no field structure at all,
            // so it contributes no information to the projection - not an error.
            _ => Constraints::new(),
        }
    }

    pub fn get_constraints(
        &self,
        scope: &VOID,
        local_decls: &[LocalDecl],
        place: &Place,
        is_closure: bool,
        timing: Option<&InterpPass>,
    ) -> Option<Constraints> {
        if place.projection.is_empty() {
            let _g = timing.map(|p| p.timing_span(TimingCat::GetConstraintsIfBlock, scope));
            match self
                .cstore
                .scoped_get(scope, &MapKey::Var(place.clone()), is_closure)
            {
                Some(MapValue::Constraints(constraints)) => Some(constraints),
                None => None,
                _ => panic!("got store instead of constraints"),
            }
        } else {
            let _g = timing.map(|p| p.timing_span(TimingCat::GetConstraintsElseBlock, scope));
            let base = Place {
                local: place.local,
                projection: vec![],
            };
            match self.get_constraints(scope, local_decls, &base, is_closure, timing) {
                Some(base_constraints) => {
                    // Collect every matching projection in the set of constraints
                    let mut cur = base_constraints;
                    // Tracks everything accumulated *before* the current
                    // projection element
                    let mut prefix = base.clone();
                    // Once any step along this projection chain turns out
                    // to be opaque, every remaining step is skipped
                    let mut opaque_from_here = false;

                    let _g_loop =
                        timing.map(|p| p.timing_span(TimingCat::GetConstraintsProjLoop, scope));
                    for elem in &place.projection {
                        if !opaque_from_here {
                            // (is opaque, is a pointer wrapper)
                            let (is_opaque, is_wrapper) = {
                                let _g = timing.map(|p| {
                                    p.timing_span(TimingCat::GetConstraintsIsOpaqueInternal, scope)
                                });
                                if let Ok(prefix_ty) = prefix.ty(local_decls) {
                                    (
                                        crate::convert::is_opaque_internal(&prefix_ty),
                                        crate::convert::is_pointer_wrapper(&prefix_ty),
                                    )
                                } else {
                                    (false, false)
                                }
                            };
                            if is_opaque {
                                opaque_from_here = true;
                                let _g = timing.map(|p| {
                                    p.timing_span(TimingCat::GetConstraintsFlattenAll, scope)
                                });
                                cur = if is_wrapper {
                                    self.wrapper_contents_or_flatten(&cur, scope, timing)
                                } else {
                                    self.flatten_all(&cur, scope, timing)
                                };
                            }
                        }

                        if !opaque_from_here {
                            match elem {
                                ProjectionElem::Downcast(vidx) => {
                                    let _g = timing.map(|p| {
                                        p.timing_span(TimingCat::GetConstraintsFilterVariant, scope)
                                    });
                                    cur = cur.filter_variant(*vidx, Some(scope), timing);
                                }
                                ProjectionElem::Field(..) => {
                                    let _g = timing.map(|p| {
                                        p.timing_span(TimingCat::GetConstraintsStepField, scope)
                                    });
                                    cur = self.step_field(scope, &cur, elem, timing);
                                }
                                _ => {}
                            }
                        }

                        prefix.projection.push(elem.clone());
                    }
                    drop(_g_loop);

                    Some(cur)
                }
                None => None,
            }
        }
    }

    pub fn set_cstore_scope(
        &mut self,
        scope: &VOID,
        store: ConstraintStore,
        enclosing_scope: EnclosingScopes,
    ) {
        self.cstore.cmap.insert(
            MapKey::ScopeId(base_scope_id(scope)),
            Box::new(MapValue::Store(store, enclosing_scope)),
        );
    }

    pub fn get_cstore_scope(&self, scope: &VOID) -> Option<&Box<MapValue>> {
        self.cstore.cmap.get(&MapKey::ScopeId(base_scope_id(scope)))
    }

    pub fn get_static(&self, defid: DefId) -> Option<Constraints> {
        match self.cstore.cmap.get(&MapKey::Static(defid)) {
            Some(box MapValue::Constraints(cs)) => Some(cs.clone()),
            _ => None,
        }
    }

    pub fn set_static(&mut self, defid: DefId, constraints: Constraints) {
        self.cstore.cmap.insert(
            MapKey::Static(defid),
            Box::new(MapValue::Constraints(constraints)),
        );
    }
}

/// A store's map, recording which keys it mutated (inserted, borrowed
/// mutably, removed) while tracking is on (track_writes) - so merging a
/// candidate's context back can visit just the scopes the candidates wrote
/// rather than every scope (InterpPass::merge_cstores_timed). The same
/// methods as the ImHashMap it wraps; equality and Debug ignore the record.
#[derive(Clone, Default)]
pub struct TrackedMap {
    map: ImHashMap<MapKey, Box<MapValue>>,
    dirty: Option<Dirty>,
}

/// The keys a tracked map mutated: `all` since the outermost simulation
/// began, `local` since the innermost one (`level`) began. Two maps at the
/// same level both descend from the context that level started from, so an
/// entry neither wrote since then is the same in both - merging them needs
/// to visit only their `local` keys.
#[derive(Clone)]
struct Dirty {
    level: u64,
    all: ImHashSet<MapKey>,
    local: ImHashSet<MapKey>,
}

/// A fresh simulation level id (TrackedMap::track_writes).
pub fn new_tracking_level() -> u64 {
    thread_local!(static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) });
    NEXT.with(|n| {
        let l = n.get();
        n.set(l + 1);
        l
    })
}

impl std::fmt::Debug for TrackedMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.map.fmt(f)
    }
}

impl PartialEq for TrackedMap {
    fn eq(&self, other: &Self) -> bool {
        self.map == other.map
    }
}

thread_local! {
    /// One set per loop fixpoint in progress (InterpPass::visit_body): the
    /// top-level keys - scope stores and statics - mutated during its current
    /// walk. Kept apart from `dirty`, which candidate simulations use and
    /// which only ever grows.
    static LOOP_WRITES: RefCell<Vec<HashSet<MapKey>>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    /// One set per loop fixpoint in progress: the variables (scope, local)
    /// widened to any value of their type (InterpPass::widen_loop_values).
    /// Writes to them are skipped until that fixpoint ends: "any value of
    /// the type" already covers whatever is written, and merging a concrete
    /// value into it would change it again on every walk (a fieldless ADT
    /// doesn't absorb the fields merged into it), so the loop never settled.
    static LOOP_WIDENED: RefCell<Vec<HashSet<(BaseScopeId, Local)>>> = const { RefCell::new(Vec::new()) };
}

/// A loop fixpoint begins: a new set of widened variables.
pub fn loop_widened_begin() {
    LOOP_WIDENED.with(|w| w.borrow_mut().push(HashSet::default()));
}

/// The loop fixpoint ends: its widened variables take writes again.
pub fn loop_widened_end() {
    LOOP_WIDENED.with(|w| {
        w.borrow_mut().pop();
    });
}

/// `local` of `scope` was widened by the innermost loop fixpoint.
pub fn loop_widened_insert(scope: BaseScopeId, local: Local) {
    LOOP_WIDENED.with(|w| {
        if let Some(top) = w.borrow_mut().last_mut() {
            top.insert((scope, local));
        }
    });
}

/// A write to `key` in `scope` goes to a variable (or a field of one) a
/// loop fixpoint in progress has widened: skip it.
fn loop_widened_write(scope: &VOID, key: &MapKey) -> bool {
    let MapKey::Var(place) = key else { return false };
    LOOP_WIDENED.with(|w| {
        let w = w.borrow();
        if w.iter().all(|s| s.is_empty()) {
            return false;
        }
        let k = (base_scope_id(scope), place.local);
        w.iter().any(|s| s.contains(&k))
    })
}

/// Starts recording the scope keys mutated until the matching
/// `loop_writes_end` (one walk of a loop fixpoint).
pub fn loop_writes_begin() {
    LOOP_WRITES.with(|w| w.borrow_mut().push(HashSet::default()));
}

/// The scope keys mutated since the matching `loop_writes_begin`; an
/// enclosing fixpoint's walk sees them too.
pub fn loop_writes_end() -> HashSet<MapKey> {
    LOOP_WRITES.with(|w| {
        let mut w = w.borrow_mut();
        let keys = w.pop().unwrap_or_default();
        if let Some(outer) = w.last_mut() {
            outer.extend(keys.iter().cloned());
        }
        keys
    })
}

impl TrackedMap {
    fn mark(&mut self, key: &MapKey) {
        if let Some(dirty) = &mut self.dirty {
            dirty.all.insert(key.clone());
            dirty.local.insert(key.clone());
        }
        if matches!(key, MapKey::ScopeId(_) | MapKey::Static(_)) {
            LOOP_WRITES.with(|w| {
                if let Some(top) = w.borrow_mut().last_mut() {
                    top.insert(key.clone());
                }
            });
        }
    }

    pub fn insert(&mut self, key: MapKey, value: Box<MapValue>) -> Option<Box<MapValue>> {
        self.mark(&key);
        self.map.insert(key, value)
    }

    pub fn get_mut(&mut self, key: &MapKey) -> Option<&mut Box<MapValue>> {
        self.mark(key);
        self.map.get_mut(key)
    }

    pub fn remove(&mut self, key: &MapKey) -> Option<Box<MapValue>> {
        self.mark(key);
        self.map.remove(key)
    }

    pub fn get(&self, key: &MapKey) -> Option<&Box<MapValue>> {
        self.map.get(key)
    }

    pub fn iter(&self) -> im::hashmap::Iter<'_, MapKey, Box<MapValue>> {
        self.map.iter()
    }

    pub fn values(&self) -> im::hashmap::Values<'_, MapKey, Box<MapValue>> {
        self.map.values()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.map.ptr_eq(&other.map)
    }

    /// Whether both maps hold equal values under the same keys - ptr_eq,
    /// or else a comparison of the entries (values compare their cached
    /// hashes first).
    pub fn same_entries(&self, other: &Self) -> bool {
        self.ptr_eq(other)
            || (self.map.len() == other.map.len()
                && self.map.iter().all(|(k, v)| other.map.get(k).is_some_and(|o| o == v)))
    }

    /// Starts recording mutated keys for a simulation at `level` (one id per
    /// dispatch, shared by its candidates' contexts) - keeping the keys
    /// already recorded in `all`, so a context cloned inside an outer
    /// simulation stays a superset of what changed since the outermost one
    /// began; `local` starts empty.
    pub fn track_writes(&mut self, level: u64) {
        let all = self.dirty.as_ref().map(|d| d.all.clone()).unwrap_or_default();
        self.dirty = Some(Dirty { level, all, local: ImHashSet::default() });
    }

    /// Ends a nested simulation level: back to `origin`'s level, whose
    /// `local` record gains this level's writes.
    pub fn end_level(&mut self, origin: &TrackedMap) {
        if let (Some(d), Some(o)) = (&mut self.dirty, &origin.dirty) {
            d.level = o.level;
            d.local = o.local.clone().union(std::mem::take(&mut d.local));
        }
    }

    pub fn stop_tracking(&mut self) {
        self.dirty = None;
    }

    /// The keys mutated since tracking began; None when not tracking.
    pub fn dirty(&self) -> Option<&ImHashSet<MapKey>> {
        self.dirty.as_ref().map(|d| &d.all)
    }

    /// The keys that can differ between `self` and `other` when both record
    /// writes: their `local` keys at a shared level, else everything either
    /// recorded. None when either doesn't record (every key can differ).
    pub fn written_since_common(&self, other: &TrackedMap) -> Option<ImHashSet<MapKey>> {
        match (&self.dirty, &other.dirty) {
            (Some(a), Some(b)) if a.level == b.level => Some(a.local.clone().union(b.local.clone())),
            (Some(a), Some(b)) => Some(a.all.clone().union(b.all.clone())),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstraintStore {
    pub cmap: TrackedMap,
    /// Each place can alias *multiple* targets - e.g. the same shared,
    /// type-erased stdlib call chain (like RawVecInner's allocation
    /// machinery, generic over element size/align rather than the
    /// concrete element type) can be reached from genuinely unrelated
    /// parts of a program, each recording a different alias target for
    /// the same key. A single-valued map forces choosing one target and
    /// silently discarding the other on merge - a real soundness gap,
    /// not just an imprecision, since the discarded fact could still
    /// matter. Retaining the full set is the sound alternative: nothing
    /// gets discarded, readers consider every possible target, at the
    /// cost of resolving to potentially more than one place.
    ///
    /// Keyed by scope first (see Refs), so a finished scope's aliases can be
    /// dropped in one step (drop_scope_refs).
    pub refs: Refs,
}

/// Alias edges by the scope of the aliasing place, then the place itself:
/// (place, scope) -> its possible targets. Each scope - with its call
/// context - is stored once rather than in every entry's key.
pub type Refs = ImHashMap<VOID, ImHashMap<Place, ImHashSet<((Place, VOID), Mutability)>>>;

/// The union of two alias maps (every target either has).
pub fn union_refs(a: Refs, b: Refs) -> Refs {
    a.union_with(b, |m1, m2| m1.union_with(m2, |s1, s2| s1.union(s2)))
}

impl ConstraintStore {
    pub fn new() -> ConstraintStore {
        Self {
            cmap: TrackedMap::default(),
            refs: ImHashMap::default(),
        }
    }

    pub fn add_ref(&mut self, from: (Place, VOID), to: (Place, VOID), bk: Mutability) {
        let (place, scope) = from;
        self.refs
            .entry(scope)
            .or_default()
            .entry(place)
            .or_insert_with(ImHashSet::default)
            .insert((to, bk));
    }

    /// Forgets the alias edges out of `scope`'s places - for a scope that has
    /// finished (see InterpPass::finish_frame); a later call of it registers
    /// its own again (resolve_args, and its `&place` statements).
    pub fn drop_scope_refs(&mut self, scope: &VOID) {
        self.refs.remove(scope);
    }

    /// Removes the entries of `locals` (whole locals and field paths of
    /// them) from `scope`'s store - for a scope that has finished, its
    /// temporaries (see InterpPass::droppable_locals). Returns how many
    /// entries went.
    pub fn drop_scope_locals(&mut self, scope: &VOID, locals: &HashSet<usize>) -> usize {
        let scope_key = MapKey::ScopeId(base_scope_id(scope));
        let Some(MapValue::Store(store, es)) = self.cmap.get(&scope_key).map(|b| &**b) else {
            return 0;
        };
        let doomed: Vec<MapKey> = store
            .cmap
            .iter()
            .filter_map(|(k, _)| match k {
                MapKey::Var(place) if locals.contains(&place.local) => Some(k.clone()),
                _ => None,
            })
            .collect();
        if doomed.is_empty() {
            return 0;
        }
        let (mut store, es) = (store.clone(), es.clone());
        for k in &doomed {
            store.cmap.remove(k);
            if check_dropped_reads() {
                let MapKey::Var(place) = k else { unreachable!() };
                DROPPED_LOCALS.with(|d| d.borrow_mut().insert((base_scope_id(scope), place.local)));
            }
        }
        self.cmap.insert(scope_key, Box::new(MapValue::Store(store, es)));
        DROPPED_COUNT.with(|c| c.set(c.get() + doomed.len() as u64));
        doomed.len()
    }

    fn ref_targets(&self, cur: &(Place, VOID)) -> Option<&ImHashSet<((Place, VOID), Mutability)>> {
        self.refs.get(&cur.1).and_then(|m| m.get(&cur.0))
    }

    /// The places `place` in `scope` denotes once its alias edges are
    /// followed - including through a Deref *inside* an alias target: a
    /// target `(*_1).0.0` (e.g. `&raw const (*self).value`, or `&mut
    /// (*x).f`) is resolved further through `_1`'s edges, with `.0.0`
    /// appended to whatever `_1` reaches. Terminals can then carry a field
    /// path (`x.0.0`); scoped_get / the writes handle those as field reads /
    /// field writes of their base. A Deref whose base has no edge (a pointer
    /// read out of a value) stays as it is. Collects every visited place
    /// (for write_log's ports).
    fn canonical_places(
        &self,
        place: Place,
        scope: VOID,
        visited: &mut ImHashSet<(Place, VOID)>,
        out: &mut ImHashSet<(Place, VOID)>,
        depth: usize,
    ) {
        const MAX_DEPTH: usize = 16;
        if place.projection.first() == Some(&ProjectionElem::Deref) {
            let base = Place { local: place.local, projection: vec![] };
            let rest = place.projection[1..].to_vec();
            let (terms, vis) = self.resolve_mut_ref_visiting(base.clone(), scope.clone());
            visited.extend(vis);
            for (tplace, tscope) in terms {
                if tplace == base && tscope == scope {
                    out.insert((place.clone(), scope.clone()));
                } else {
                    let mut projection = tplace.projection.clone();
                    projection.extend(rest.iter().cloned());
                    let next = Place { local: tplace.local, projection };
                    if depth < MAX_DEPTH {
                        self.canonical_places(next, tscope, visited, out, depth + 1);
                    } else {
                        out.insert((next, tscope));
                    }
                }
            }
        } else {
            let (terms, vis) = self.resolve_mut_ref_visiting(place.clone(), scope.clone());
            visited.extend(vis);
            for t in terms {
                if t.0.projection.first() == Some(&ProjectionElem::Deref) && t != (place.clone(), scope.clone()) && depth < MAX_DEPTH {
                    self.canonical_places(t.0, t.1, visited, out, depth + 1);
                } else {
                    out.insert(t);
                }
            }
        }
    }

    /// Every place the alias walk from `place` in `scope` visits (itself
    /// included), and the places it denotes (canonical_places) - see
    /// InterpPass::interp_return.
    pub fn alias_walk(&self, place: Place, scope: VOID) -> (ImHashSet<(Place, VOID)>, ImHashSet<(Place, VOID)>) {
        let mut visited = ImHashSet::default();
        let mut targets = ImHashSet::default();
        self.canonical_places(place, scope, &mut visited, &mut targets, 0);
        (visited, targets)
    }

    /// The terminal places of `place`'s alias edges (reads and writes alike),
    /// and every place the walk visited (for write_log: which calls' ports a
    /// write passes through). It follows mutable *and* shared borrows: a
    /// write through a shared reference is interior mutability (Cell,
    /// RefCell, OptionalCell, Mutex, atomics - anything else is undefined
    /// behavior), and it reaches the borrowed place just the same; stopping
    /// at shared borrows, as the write walk used to, kept those writes in
    /// the callee's own local (`write_interior_mut`, `cell_client_wiring`).
    fn resolve_mut_ref_visiting(
        &self,
        place: Place,
        scope: VOID,
    ) -> (ImHashSet<(Place, VOID)>, ImHashSet<(Place, VOID)>) {
        let mut results = ImHashSet::default();
        let mut visited: ImHashSet<(Place, VOID)> = ImHashSet::default();
        let mut worklist = vec![(place, scope)];
        while let Some(cur) = worklist.pop() {
            if visited.contains(&cur) {
                continue;
            }
            visited.insert(cur.clone());
            match self.ref_targets(&cur) {
                Some(targets) if !targets.is_empty() => {
                    for (to, _bk) in targets.iter() {
                        worklist.push(to.clone());
                    }
                }
                _ => {
                    results.insert(cur);
                }
            }
        }
        (results, visited)
    }

    /// The places a write to `key` in `scope` goes to (resolve's mutable
    /// alias walk), after logging the write for write_log: a Var write by
    /// the places its walk visited, a Static write by its static.
    fn write_targets(&self, scope: &VOID, key: &MapKey, value: &MapValue) -> Vec<(VOID, MapKey)> {
        match key {
            MapKey::Var(place) => {
                let mut visited = ImHashSet::default();
                let mut targets = ImHashSet::default();
                self.canonical_places(place.clone(), scope.clone(), &mut visited, &mut targets, 0);
                crate::write_log::record_write(visited.iter(), value);
                targets.into_iter().map(|(p, s)| (s, MapKey::Var(p))).collect()
            }
            MapKey::Static(def) => {
                crate::write_log::record_static(*def, value);
                vec![(scope.clone(), key.clone())]
            }
            MapKey::ScopeId(_) => vec![(scope.clone(), key.clone())],
        }
    }

    pub fn scoped_get(&self, scope: &VOID, key: &MapKey, is_closure: bool) -> Option<MapValue> {
        let targets: Vec<(VOID, MapKey)> = match key {
            MapKey::Var(place) => {
                let mut visited = ImHashSet::default();
                let mut out = ImHashSet::default();
                self.canonical_places(place.clone(), scope.clone(), &mut visited, &mut out, 0);
                out.into_iter().map(|(p, s)| (s, MapKey::Var(p))).collect()
            }
            MapKey::ScopeId(_) => vec![(scope.clone(), key.clone())],
            MapKey::Static(_) => panic!("use get_static/set_static"),
        };

        // A Var lookup can now resolve to multiple possible places (see
        // `refs`'s own field doc) - merge every target's own result
        // rather than assuming there's exactly one. Constraints merge
        // by appending (disjuncts accumulate, nothing gets discarded);
        // Store/Static results shouldn't ever arise from resolving
        // multiple *Var* targets, so keeping the first rather than
        // trying to merge them is fine - that combination isn't
        // reachable by construction, not something being silently
        // papered over.
        let mut merged: Option<MapValue> = None;
        for (target_scope, target_key) in targets {
            let single = self.scoped_get_single(&target_scope, &target_key, is_closure);
            merged = match (merged, single) {
                (None, other) => other,
                (Some(existing), None) => Some(existing),
                (Some(MapValue::Constraints(mut cs)), Some(MapValue::Constraints(other_cs))) => {
                    cs.append(other_cs);
                    Some(MapValue::Constraints(cs))
                }
                (Some(existing), Some(_)) => Some(existing),
            };
        }
        merged
    }

    fn scoped_get_single(&self, scope: &VOID, key: &MapKey, is_closure: bool) -> Option<MapValue> {
        // A field path (an alias target like `x.0.0`, see canonical_places):
        // the base's value, projected.
        if let MapKey::Var(place) = key
            && !place.projection.is_empty()
            && !self.has_own_entry(scope, key)
        {
            let base = MapKey::Var(Place { local: place.local, projection: vec![] });
            return match self.scoped_get_single(scope, &base, is_closure)? {
                MapValue::Constraints(cs) => {
                    let of_static = static_of_scope(scope).is_some();
                    hc_stats::bump(&hc_stats::PROJECT_CALLS, 1);
                    PROJECT_VALUE_CACHE
                        .with(|cache| {
                            memoize_by_rc(cache, &cs, (place.projection.clone(), of_static), || {
                                hc_stats::bump(&hc_stats::PROJECT_COMPUTED, 1);
                                project_value(&cs, &place.projection, of_static)
                            })
                        })
                        .map(MapValue::Constraints)
                }
                other => Some(other),
            };
        }
        note_static_read(
            scope,
            match self.cmap.get(&MapKey::ScopeId(base_scope_id(scope))).map(|b| &**b) {
                Some(MapValue::Store(store, _)) => Some(store),
                _ => None,
            },
        );
        match self.cmap.get(&MapKey::ScopeId(base_scope_id(scope))) {
            Some(vartype) => match *vartype.clone() {
                MapValue::Store(store, enclosing_scopes) => {
                    // Is key in inner_cmap? if not:
                    // - Is nested func: return None
                    // - Is closure: follow backptr to enclosing scope
                    match store.cmap.get(key) {
                        Some(boxed) => Some(*boxed.clone()),
                        None => {
                            if check_dropped_reads()
                                && let MapKey::Var(place) = key
                            {
                                note_dropped_read(scope, place.local);
                            }
                            if is_closure && enclosing_scopes.is_some() {
                                // Check enclosing scopes for missing key(s)
                                let constraints =
                                    self.get_from_enclosing_scopes(&enclosing_scopes, key);
                                Some(MapValue::Constraints(constraints))
                            } else {
                                None
                            }
                        }
                    }
                }
                _ => panic!("not a scope: {:?}", scope),
            },
            None => None,
        }
    }

    fn get_from_enclosing_scopes(
        &self,
        enclosing_scopes: &EnclosingScopes,
        key: &MapKey,
    ) -> Constraints {
        let mut all_constraints = Constraints::new();
        for enclosing_scope in enclosing_scopes.as_ref().unwrap().iter() {
            match self.scoped_get(&enclosing_scope, key, false) {
                Some(val) => match val {
                    MapValue::Constraints(constraints) => {
                        all_constraints.append(constraints);
                    }
                    _ => panic!("got scope"),
                },
                None => {}
            }
        }
        all_constraints
    }

    pub fn scoped_update(
        &mut self,
        scope: &VOID,
        key: MapKey,
        value: Box<MapValue>,
        timing: Option<&InterpPass>,
    ) {
        let _resolve_guard = timing.map(|p| p.timing_span(TimingCat::ScopedUpdateResolve, scope));
        let targets = self.write_targets(scope, &key, &value);
        drop(_resolve_guard);

        // A write that can only reach one static's whole value overwrites it
        // (a strong update): a static is one location, and on this path it
        // definitely holds the new value now - which a field write also
        // computes from its current value. Without it a `static mut` that
        // starts as any value of its type (static_place) would stay "any"
        // after its first write - every static_init! buffer.
        if let [(target_scope, MapKey::Var(p))] = targets.as_slice()
            && p.projection.is_empty()
            && static_of_scope(target_scope).is_some()
        {
            self.replace_targets(targets, value);
            return;
        }

        // A Var write can now resolve to multiple possible places (see
        // `refs`'s own field doc) - apply the same write to every one
        // of them, since which one is "real" isn't known at analysis
        // time. Each target's own write still merges with whatever's
        // already there (via scoped_update_single), it just happens
        // once per target instead of once total.
        for (target_scope, target_key) in targets {
            self.scoped_update_single(&target_scope, target_key, value.clone(), timing);
        }
    }

    /// Whether `scope`'s store has an entry under exactly `key`.
    pub fn has_own_entry(&self, scope: &VOID, key: &MapKey) -> bool {
        match self.cmap.get(&MapKey::ScopeId(base_scope_id(scope))) {
            Some(b) => matches!(&**b, MapValue::Store(store, _) if store.cmap.get(key).is_some()),
            None => false,
        }
    }

    /// A write of `value` to the field path of `key` (an alias target like
    /// `x.0.0`, see canonical_places): the base's value with that field
    /// written - the base value to store instead, if `key` has a path and
    /// the base has a value.
    fn field_write(&self, scope: &VOID, key: &MapKey, value: &MapValue) -> Option<(MapKey, Box<MapValue>)> {
        let MapKey::Var(place) = key else { return None };
        if place.projection.is_empty() {
            return None;
        }
        let MapValue::Constraints(new) = value else { return None };
        let base = MapKey::Var(Place { local: place.local, projection: vec![] });
        let Some(MapValue::Constraints(mut cs)) = self.scoped_get_single(scope, &base, false) else {
            return None;
        };
        cs.write_field(place.projection.clone(), new.clone());
        Some((base, Box::new(MapValue::Constraints(cs))))
    }

    fn scoped_update_single(
        &mut self,
        scope: &VOID,
        key: MapKey,
        value: Box<MapValue>,
        timing: Option<&InterpPass>,
    ) {
        if loop_widened_write(scope, &key) {
            return;
        }
        let (key, value) = self.field_write(scope, &key, &value).unwrap_or((key, value));
        let _get_guard = timing.map(|p| p.timing_span(TimingCat::ScopedUpdateGetScope, scope));
        let mapres = self.cmap.get(&MapKey::ScopeId(base_scope_id(scope)));
        drop(_get_guard);

        match mapres {
            Some(vartype) => match *vartype.clone() {
                MapValue::Store(mut store, enclosing_scope) => {
                    let _g0 =
                        timing.map(|p| p.timing_span(TimingCat::ScopedUpdateStorePre, scope));
                    let mut new_val = value.clone();
                    let old_val = store.cmap.get(&key);
                    drop(_g0);

                    match old_val {
                        Some(old_val_) => {
                            let _g1 = timing
                                .map(|p| p.timing_span(TimingCat::ScopedUpdateStoreMerge, scope));
                            let merged =
                                merge_mapvals(old_val_, &value, timing.map(|p| (p, scope)));
                            drop(_g1);

                            match &merged {
                                MapValue::Constraints(constraints) => {
                                    debug!(
                                        "scoped_update: MERGE scope={:?} disjuncts={}",
                                        scope.0.name(),
                                        constraints_size(constraints),
                                    );
                                }
                                _ => {}
                            }
                            new_val = Box::new(merged);
                        }
                        None => {}
                    }

                    // modify scope w new key/val
                    let _g2 =
                        timing.map(|p| p.timing_span(TimingCat::ScopedUpdateStorePost, scope));
                    note_static_write(scope, &store, &key, &new_val);
                    store.cmap.insert(key, new_val);
                    self.cmap.insert(
                        MapKey::ScopeId(base_scope_id(scope)),
                        Box::new(MapValue::Store(store, enclosing_scope)),
                    );
                }
                MapValue::Constraints(..) => {
                    panic!("defid is not a scope: {:?}", scope);
                }
            },
            None => {
                // initialize new scope w key/val
                let _g = timing.map(|p| p.timing_span(TimingCat::ScopedUpdateInitScope, scope));
                let mut new_store = ConstraintStore::new();
                note_static_write(scope, &new_store, &key, &value);
                new_store.cmap.insert(key, value);
                self.cmap.insert(
                    MapKey::ScopeId(base_scope_id(scope)),
                    Box::new(MapValue::Store(new_store, Some(Rc::new(vec![scope.clone()])))),
                );
            }
        }
    }

    // Same as scoped_update, but never merges with whatever's already
    // there - always overwrites outright. Correct specifically for a
    // second (or later) write to a place already written during the
    // current basic-block visit: within one basic block there's no
    // branching by MIR's own definition, so there's no alternative
    // incoming path the prior value could represent.
    pub fn scoped_replace(&mut self, scope: &VOID, key: MapKey, value: Box<MapValue>) {
        let targets = self.write_targets(scope, &key, &value);
        self.replace_targets(targets, value);
    }

    /// A write to `key` itself, not through it: a plain assignment to a
    /// pointer-typed local (`_2 = copy _5`) rebinds the local, it doesn't
    /// write into what the local pointed at before - so no alias edges are
    /// followed (see Context::set_scoped_constraints).
    pub fn scoped_replace_local(&mut self, scope: &VOID, key: MapKey, value: Box<MapValue>) {
        self.replace_targets(vec![(scope.clone(), key)], value);
    }

    /// scoped_update's merge into `key` itself (see scoped_replace_local).
    pub fn scoped_update_local(
        &mut self,
        scope: &VOID,
        key: MapKey,
        value: Box<MapValue>,
        timing: Option<&InterpPass>,
    ) {
        self.scoped_update_single(scope, key, value, timing);
    }

    fn replace_targets(&mut self, targets: Vec<(VOID, MapKey)>, value: Box<MapValue>) {
        let targets: Vec<(VOID, MapKey)> = targets.into_iter().filter(|(s, k)| !loop_widened_write(s, k)).collect();
        if targets.is_empty() {
            return;
        }
        // A field-path target is a field write into its base: a merge with
        // the base's other fields' values, so through scoped_update_single.
        if targets.len() == 1
            && let MapKey::Var(p) = &targets[0].1
            && !p.projection.is_empty()
        {
            let (scope, key) = targets.into_iter().next().unwrap();
            self.scoped_update_single(&scope, key, value, None);
            return;
        }
        // The "always overwrites outright" contract only holds when
        // there's exactly one possible target - the original
        // rationale (no branching within a BB, so no alternative
        // incoming path the prior value could represent) doesn't
        // extend to "and we're certain which of several alias targets
        // is the real one." With more than one target, resolving to
        // multiple possible places itself means we're not certain,
        // so fall back to the same merge-based write scoped_update
        // uses - overwriting every possible target unconditionally
        // would risk discarding legitimate, unrelated information for
        // whichever targets weren't actually the one written to here.
        if targets.len() == 1 {
            let (scope, key) = targets.into_iter().next().unwrap();
            match self.cmap.get(&MapKey::ScopeId(base_scope_id(&scope))) {
                Some(vartype) => match *vartype.clone() {
                    MapValue::Store(mut store, enclosing_scope) => {
                        note_static_write(&scope, &store, &key, &value);
                        store.cmap.insert(key, value);
                        self.cmap.insert(
                            MapKey::ScopeId(base_scope_id(&scope)),
                            Box::new(MapValue::Store(store, enclosing_scope)),
                        );
                    }
                    MapValue::Constraints(..) => {
                        panic!("defid is not a scope: {:?}", scope);
                    }
                },
                None => {
                    // initialize new scope w key/val
                    let mut new_store = ConstraintStore::new();
                    new_store.cmap.insert(key, value);
                    self.cmap.insert(
                        MapKey::ScopeId(base_scope_id(&scope)),
                        Box::new(MapValue::Store(new_store, Some(Rc::new(vec![scope.clone()])))),
                    );
                }
            }
        } else {
            for (target_scope, target_key) in targets {
                self.scoped_update_single(&target_scope, target_key, value.clone(), None);
            }
        }
    }
}

/// Diagnostics: the `top` node kinds making up `cs` by (tree) node count,
/// e.g. "Adt(std::vec::Vec)=812345 Closure(..)=...", plus the maximum depth.
pub fn size_histogram(cs: &Constraints, top: usize) -> String {
    // Per depth: tree nodes, distinct node values (by hash), value sets, the
    // largest set, and pairs of disjuncts in one set with the same ADT /
    // closure def (they differ in more than one field, or push would have
    // merged them).
    #[derive(Default)]
    struct Level {
        nodes: usize,
        distinct: HashSet<u64>,
        sets: usize,
        max_set: usize,
        same_shape_pairs: usize,
    }
    thread_local!(static LEVELS: RefCell<Vec<Level>> = const { RefCell::new(Vec::new()) });
    fn walk_cs(cs: &Constraints, depth: usize, counts: &mut HashMap<String, usize>, max_depth: &mut usize) {
        LEVELS.with(|l| {
            let mut l = l.borrow_mut();
            while l.len() <= depth {
                l.push(Level::default());
            }
            let lv = &mut l[depth];
            lv.sets += 1;
            lv.max_set = lv.max_set.max(cs.inner.len());
            let mut defs: HashMap<String, usize> = HashMap::default();
            for c in cs.inner.iter() {
                let key = match &c.cfc {
                    Some(RunningConstraint::Adt(d, ..)) => d.0.name(),
                    Some(RunningConstraint::Closure(d, ..)) => d.0.name(),
                    _ => continue,
                };
                *defs.entry(key).or_default() += 1;
            }
            lv.same_shape_pairs += defs.values().map(|n| n * (n - 1) / 2).sum::<usize>();
        });
        for c in cs.inner.iter() {
            walk_c(c, depth, counts, max_depth);
        }
    }
    fn walk_c(c: &Constraint, depth: usize, counts: &mut HashMap<String, usize>, max_depth: &mut usize) {
        *max_depth = (*max_depth).max(depth);
        if let Some((_, tc)) = &c.toc {
            match tc {
                TraitObjConstraint::Adt(_, _, _, f) | TraitObjConstraint::Closure(_, _, f) => {
                    for v in f.values() {
                        walk_cs(v, depth + 1, counts, max_depth);
                    }
                }
            }
        }
        LEVELS.with(|l| {
            let mut l = l.borrow_mut();
            while l.len() <= depth {
                l.push(Level::default());
            }
            let mut h = std::collections::hash_map::DefaultHasher::new();
            c.hash(&mut h);
            l[depth].nodes += 1;
            l[depth].distinct.insert(h.finish());
        });
        let label = match &c.cfc {
            Some(RunningConstraint::Adt(d, ..)) => format!("Adt({})", d.0.name()),
            Some(RunningConstraint::Closure(d, ..)) => format!("Closure({})", d.0.name()),
            Some(other) => other.kind_name().to_string(),
            None => "None".to_string(),
        };
        *counts.entry(label).or_default() += 1;
        match &c.cfc {
            Some(RunningConstraint::Adt(_, _, _, f)) | Some(RunningConstraint::Closure(_, _, f)) => {
                for v in f.values() {
                    walk_cs(v, depth + 1, counts, max_depth);
                }
            }
            Some(RunningConstraint::Ptr(inner)) | Some(RunningConstraint::List(inner)) => {
                walk_c(inner, depth + 1, counts, max_depth)
            }
            Some(RunningConstraint::Tuple(elems)) => {
                for e in elems {
                    walk_cs(e, depth + 1, counts, max_depth);
                }
            }
            Some(RunningConstraint::Idk(inner)) => walk_cs(inner, depth + 1, counts, max_depth),
            _ => {}
        }
    }
    let mut counts: HashMap<_, _> = HashMap::default();
    let mut max_depth = 0;
    walk_cs(cs, 0, &mut counts, &mut max_depth);
    let mut v: Vec<(String, usize)> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    let parts: Vec<String> = v.iter().take(top).map(|(k, n)| format!("{k}={n}")).collect();
    let levels: Vec<String> = LEVELS.with(|l| {
        std::mem::take(&mut *l.borrow_mut())
            .iter()
            .enumerate()
            .map(|(d, lv)| {
                format!(
                    "d{d}:nodes={},distinct={},sets={},max_set={},same_shape_pairs={}",
                    lv.nodes,
                    lv.distinct.len(),
                    lv.sets,
                    lv.max_set,
                    lv.same_shape_pairs
                )
            })
            .collect()
    });
    format!("max depth {max_depth}; {}\n[verifopt progress] per depth: {}", parts.join(" "), levels.join(" "))
}

/// Diagnostics: total (tree) node count of a memo key's argument values.
pub fn argset_size(a: &ArgSet) -> usize {
    a.args.iter().flatten().map(constraint_size).sum()
}

/// Diagnostics: (variables, total node count) over a store and the stores
/// nested in it.
pub fn store_size(store: &ConstraintStore) -> (usize, usize) {
    let (mut vars, mut nodes) = (0, 0);
    for v in store.cmap.values() {
        match &**v {
            MapValue::Constraints(cs) => {
                vars += 1;
                nodes += constraints_size(cs);
            }
            MapValue::Store(inner, _) => {
                let (v2, n2) = store_size(inner);
                vars += v2;
                nodes += n2;
            }
        }
    }
    (vars, nodes)
}

/// `cs` projected along `projection` (the field path of an alias target, see
/// ConstraintStore::canonical_places): fields of ADTs, closures and tuples,
/// through pointers and sequence elements, downcasts filtering variants;
/// Deref and indexing are no-ops on values (a pointer's value is its
/// pointee's, an array's the union of its elements). None if some step
/// can't be followed (a type with no field structure, a parametric
/// placeholder) - "unknown", like a missing entry. `missing_field_as_any`
/// (reads of a static's value): a field some disjunct lacks reads as any
/// value of its type next to the others' values instead of making the whole
/// read unknown.
/// NonNull / Unique: wrappers around one pointer (project_value).
fn is_transparent_pointer(adtdef: &AdtDef) -> bool {
    let name = adtdef.0.name();
    name.ends_with("ptr::NonNull") || name.ends_with("ptr::Unique")
}

/// Every value nested anywhere in `c`, `c` included (project_value's opaque
/// reads; like Context::flatten_one, without the context).
fn flatten_nested(c: &Constraint, out: &mut Constraints) {
    // Every node's flattened set is computed once (the node is immutable)
    // and reused: nearly every call is on a node flattened before (Morphic
    // parse_json, ripgrep: 99.9% of calls), and the merging the walk triggers
    // was most of ripgrep's time. With an empty `out` (22-61% of calls) the
    // cached set is taken whole, otherwise appended. The node itself is then
    // pushed with the call's provenance: the cached root carries an empty tag
    // set, which that push replaces with the call's (Unknown stays Unknown).
    // The set is built, and added to `out`, without one-field merges
    // (push_distinct): every nested value is a member anyway.
    let hit = c.node.flat.get().is_some();
    let flat = c.node.flat.get_or_init(|| {
        let mut f = Constraints::new();
        let root = Constraint { node: c.node.clone(), prov: TagProv::Tags(HashSet::default()) };
        flatten_nested_seen(&root, &mut f, &mut HashSet::default());
        f
    });
    hc_stats::bump(&hc_stats::FLATTEN_CALLS, 1);
    if hit {
        hc_stats::bump(&hc_stats::FLATTEN_REPEAT, 1);
    }
    if out.is_empty() {
        hc_stats::bump(&hc_stats::FLATTEN_OUT_EMPTY, 1);
        *out = flat.clone();
    } else {
        out.append_distinct(flat.clone());
    }
    out.push_distinct(c.clone());
}

/// flatten_nested's walk. Values share interned nodes - a node reached on
/// several paths is one allocation with the same children (provenance
/// included) on each - so a node seen before is pushed again (a no-op that
/// keeps joining provenance as before) but its children aren't walked again:
/// the result is the same, the walk linear in distinct nodes instead of
/// exponential in the nesting depth (ripgrep spent hours here).
fn flatten_nested_seen(c: &Constraint, out: &mut Constraints, seen: &mut HashSet<*const NodeData>) {
    out.push_distinct(c.clone());
    if !seen.insert(&**c as *const NodeData) {
        return;
    }
    match &c.cfc {
        Some(RunningConstraint::Adt(_, _, _, fields)) | Some(RunningConstraint::Closure(_, _, fields)) => {
            for v in fields.values() {
                for inner in v.inner.iter() {
                    flatten_nested_seen(inner, out, seen);
                }
            }
        }
        Some(RunningConstraint::Tuple(elems)) => {
            for v in elems {
                for inner in v.inner.iter() {
                    flatten_nested_seen(inner, out, seen);
                }
            }
        }
        Some(RunningConstraint::Ptr(box inner)) | Some(RunningConstraint::List(box inner)) => flatten_nested_seen(inner, out, seen),
        Some(RunningConstraint::Idk(box inner)) => {
            for ic in inner.inner.iter() {
                flatten_nested_seen(ic, out, seen);
            }
        }
        _ => {}
    }
}

pub fn project_value(
    cs: &Constraints,
    projection: &[ProjectionElem],
    missing_field_as_any: bool,
) -> Option<Constraints> {
    fn field(c: &Constraint, idx: usize, out: &mut Constraints) -> bool {
        match &c.cfc {
            // A missing field is unknown (see Context::step_field_one), so
            // the whole projected read is - the caller falls back to any
            // value of the read place's type.
            // An opaque internal (NonNull, Unique, RcInner, Box, ...: see
            // is_opaque_internal_defid) isn't modelled field by field - a read
            // through one yields everything nested in it, as get_constraints'
            // opaque mode does. Giving up instead made a read of
            // `(*ptr).2` (RcInner's value, after MIR inlining of Rc's deref
            // through a transmuted NonNull) any value of `dyn Fn`: the
            // closure in a Morphic port's `Rc<dyn Fn>` was never called.
            // A NonNull / Unique is a transparent pointer: a value is
            // represented by its pointee, so its field 0 holds what it points
            // to - the field read continues there. Only when that doesn't
            // have the field either does the read flatten (below): flattening
            // first also yielded the pointee's nested values (a closure's
            // captured closures), i.e. closures of other signatures at a
            // `dyn Fn` call.
            Some(RunningConstraint::Adt(adtdef, _, _, fields))
                if !fields.contains_key(&idx) && is_transparent_pointer(adtdef) && fields.contains_key(&0) =>
            {
                let mut inner_out = Constraints::new();
                if fields[&0].inner.iter().all(|ic| field(ic, idx, &mut inner_out)) {
                    out.append(inner_out);
                } else {
                    flatten_nested(c, out);
                }
                true
            }
            Some(RunningConstraint::Adt(adtdef, _, _, fields))
                if !fields.contains_key(&idx) && crate::convert::is_opaque_internal_defid(adtdef) =>
            {
                flatten_nested(c, out);
                true
            }
            Some(RunningConstraint::Adt(_, _, _, fields)) | Some(RunningConstraint::Closure(_, _, fields)) => {
                match fields.get(&idx) {
                    Some(v) => {
                        out.append(v.clone());
                        true
                    }
                    None => false,
                }
            }
            Some(RunningConstraint::Tuple(inner)) => match inner.get(idx) {
                Some(v) => {
                    out.append(v.clone());
                    true
                }
                None => false,
            },
            Some(RunningConstraint::Ptr(box inner)) | Some(RunningConstraint::List(box inner)) => {
                field(inner, idx, out)
            }
            Some(RunningConstraint::Idk(box inner)) => inner.inner.iter().all(|ic| field(ic, idx, out)),
            // No field structure, and nothing unknown about that: contributes
            // nothing (e.g. a MaybeUninit's uninitialized `()` field).
            None
            | Some(RunningConstraint::Scalar(_))
            | Some(RunningConstraint::Float)
            | Some(RunningConstraint::FnDef(..))
            | Some(RunningConstraint::FnPtr(_)) => true,
            // A parametric placeholder or an unknown object: unknown.
            _ => false,
        }
    }
    let mut cur = cs.clone();
    for elem in projection {
        cur = match elem {
            ProjectionElem::Field(idx, _) => {
                let mut out = Constraints::new();
                // In a static's value, an ADT- or closure-typed field a
                // disjunct lacks is any value of that type - a fieldless value
                // of it, joined with the other disjuncts' values, as
                // step_field_one does. Giving up on the whole read instead let
                // an interior-mutable static's initial "any" disjunct hide
                // every value written into it (a fn pointer registered in a
                // `Cell` in a static: tock's deferred calls). Elsewhere the
                // read gives up (the caller uses any value of the read type):
                // joining kept ripgrep's formatting values (`Formatter`,
                // writers, `io::Error`) whole where they used to collapse, and
                // its analysis grew past 45 GB (Nov 5, run `fullmrg`).
                let skeleton = if missing_field_as_any { field_skeleton(elem) } else { Constraints::new() };
                for c in cur.inner.iter() {
                    if !field(c, *idx, &mut out) {
                        if skeleton.inner.is_empty() {
                            return None;
                        }
                        out.append(skeleton.clone());
                    }
                }
                out
            }
            ProjectionElem::Downcast(v) => cur.filter_variant(*v, None, None),
            _ => cur,
        };
    }
    Some(cur)
}

// Statics as places: each static's value lives at `_0` of a synthetic scope
// of its own (static_scope), and a pointer to a static is an alias edge to
// that place (InterpPass::static_place) - so writes through any pointer to it
// (`&mut STATIC`, `&raw mut`, a pointer passed down or stored) reach it, and
// every read sees its current value, through the same alias resolution as
// other places. The scope's store is part of the flow-sensitive context.
thread_local! {
    static STATIC_SCOPES: RefCell<HashMap<Instance, DefId>> = RefCell::new(HashMap::default());
    /// Each static's fingerprint (store_fingerprint) right after its
    /// starting value was materialized - the value a context without one
    /// would materialize (reads_fresh).
    static INITIAL_FINGERPRINTS: RefCell<HashMap<DefId, u64>> = RefCell::new(HashMap::default());
    /// Statics no execution can change (immutable allocation, no interior
    /// mutability - InterpPass::static_get_constraints' `frozen`): never
    /// recorded as read, so no memo entry depends on them.
    static FROZEN_STATICS: RefCell<HashSet<DefId>> = RefCell::new(HashSet::default());
    /// Set while a context's first value for a static is stored
    /// (materialize_static).
    static MATERIALIZING: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// (scope, local) pairs drop_scope_locals removed (only recorded with
    /// VERIFOPT_CHECK_DROPPED), and the pairs whose later read was reported.
    static DROPPED_LOCALS: RefCell<HashSet<(BaseScopeId, usize)>> = RefCell::new(HashSet::default());
    static DROPPED_READS_REPORTED: RefCell<HashSet<(BaseScopeId, usize)>> = RefCell::new(HashSet::default());
    /// Entries drop_scope_locals removed (diagnostics, `[verifopt memory extra]`).
    static DROPPED_COUNT: Cell<u64> = const { Cell::new(0) };
    /// Reports waiting for InterpPass::explain_dropped_reads (it has the body).
    static PENDING_DROPPED_READS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// The locals reported since the last call (see PENDING_DROPPED_READS).
pub fn take_pending_dropped_reads() -> Vec<usize> {
    PENDING_DROPPED_READS.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

pub fn dropped_temporaries() -> u64 {
    DROPPED_COUNT.with(|c| c.get())
}

/// Diagnostics: VERIFOPT_CHECK_DROPPED=1 records every temporary
/// drop_scope_locals removes and warns (`[verifopt dropped read]`, once per
/// scope and local) when a read then finds one missing - a temporary that
/// was still needed after its call finished, i.e. a case the
/// droppable_locals rules don't cover. Any other value than "1" is a file
/// the reports are appended to as well (fixture runs keep no log).
fn check_dropped_setting() -> &'static Option<String> {
    static ON: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ON.get_or_init(|| std::env::var("VERIFOPT_CHECK_DROPPED").ok().filter(|v| !v.is_empty()))
}

pub fn check_dropped_reads() -> bool {
    check_dropped_setting().is_some()
}

fn note_dropped_read(scope: &VOID, local: usize) {
    let key = (base_scope_id(scope), local);
    if DROPPED_LOCALS.with(|d| d.borrow().contains(&key))
        && DROPPED_READS_REPORTED.with(|r| r.borrow_mut().insert(key))
    {
        let line = format!("[verifopt dropped read] {} _{local} read after being dropped", scope.0.name());
        warn!("{line}");
        PENDING_DROPPED_READS.with(|p| p.borrow_mut().push(local));
        append_dropped_report(&line);
    }
}

/// Appends `line` to the VERIFOPT_CHECK_DROPPED file, if one was given.
pub fn append_dropped_report(line: &str) {
    if let Some(path) = check_dropped_setting()
        && path != "1"
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

/// Marks static `def` as one whose value never changes (see FROZEN_STATICS).
pub fn mark_static_frozen(def: DefId) {
    FROZEN_STATICS.with(|f| f.borrow_mut().insert(def));
}

fn is_frozen_static(def: DefId) -> bool {
    FROZEN_STATICS.with(|f| f.borrow().contains(&def))
}

/// Runs `f`, which stores a static's starting value (its initializer, or any
/// value of its type) in a context that has none yet. That's the value every
/// reader would have seen, not a change: it isn't logged as a write.
pub fn materialize_static<R>(f: impl FnOnce() -> R) -> R {
    let prev = MATERIALIZING.with(|m| m.replace(true));
    let r = f();
    MATERIALIZING.with(|m| m.set(prev));
    r
}

/// The synthetic scope holding static `def`'s value (at `_0`).
pub fn static_scope(def: DefId) -> VOID {
    let instance = Instance::from(rustc_public::mir::mono::StaticDef(def));
    STATIC_SCOPES.with(|s| s.borrow_mut().insert(instance, def));
    ScopeId::new(instance, GenericArgs(Vec::new()), Vec::new())
}

/// The static whose synthetic scope `scope` is, if it is one.
pub fn static_of_scope(scope: &VOID) -> Option<DefId> {
    if !scope.2.is_empty() {
        return None;
    }
    STATIC_SCOPES.with(|s| s.borrow().get(&scope.0).copied())
}

/// A fingerprint of a static's store (its synthetic scope's entries; a
/// static's value is at `_0`), independent of entry order. Memo entries record
/// the fingerprint of each static they read as they first saw it
/// (write_log::record_static_read), and a hit needs the current context's
/// value to have the same one (write_log::reads_fresh).
///
/// This replaced a global per-static version, bumped by every write that
/// changed the writing context's value. Values are per context, though:
/// candidate simulations and branches each write their own copy, so a static
/// written in several contexts got a new version on almost every write
/// without its value ever growing - ripgrep's backtrace MAPPINGS_CACHE
/// (`None` / `Some`, 1-3 nodes) passed 150 versions in 1M bb visits, and each
/// one invalidated the memoized formatting dispatches that read it, which
/// re-simulated 256 Display impls. Comparing values is exact: a hit is valid
/// iff the static has the value the result was computed from.
pub fn store_fingerprint(store: &ConstraintStore) -> u64 {
    let mut combined: u64 = 0;
    for (key, value) in store.cmap.iter() {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        value_fingerprint(value).hash(&mut h);
        combined ^= h.finish();
    }
    combined
}

pub fn value_fingerprint(value: &MapValue) -> u64 {
    match value {
        MapValue::Constraints(cs) => cs.content_hash(),
        MapValue::Store(store, _) => store_fingerprint(store),
    }
}

/// Static `def`'s fingerprint in `cstore` (a context's store), or the one its
/// materialized starting value has if the context holds none yet.
pub fn static_fingerprint(cstore: &ConstraintStore, def: DefId) -> u64 {
    match cstore.cmap.get(&MapKey::ScopeId(base_scope_id(&static_scope(def)))).map(|b| &**b) {
        Some(MapValue::Store(store, _)) => store_fingerprint(store),
        _ => INITIAL_FINGERPRINTS.with(|f| f.borrow().get(&def).copied().unwrap_or(0)),
    }
}

/// Records static `def`'s fingerprint right after its starting value was
/// materialized in `cstore` (see INITIAL_FINGERPRINTS).
pub fn note_static_materialized(cstore: &ConstraintStore, def: DefId) {
    let fp = static_fingerprint(cstore, def);
    INITIAL_FINGERPRINTS.with(|f| {
        f.borrow_mut().entry(def).or_insert(fp);
    });
}

/// A read of `scope`'s store `store` (in a context's store): if it is a
/// static's, its fingerprint noted in the write-log frames
/// (write_log::record_static_read).
fn note_static_read(scope: &VOID, store: Option<&ConstraintStore>) {
    if let Some(def) = static_of_scope(scope)
        && !is_frozen_static(def)
    {
        let fp = match store {
            Some(store) => store_fingerprint(store),
            None => INITIAL_FINGERPRINTS.with(|f| f.borrow().get(&def).copied().unwrap_or(0)),
        };
        crate::write_log::record_static_read(def, fp);
    }
}

/// Before a write of `new` at `key` into `scope`'s store `store` (its entries
/// before the write): if `scope` is a static's and its value changes, the
/// store's fingerprint before the write noted as read (a field write computes
/// from the old value) and the write logged for memo replay
/// (write_log::record_static - the static's whole new value).
fn note_static_write(scope: &VOID, store: &ConstraintStore, key: &MapKey, new: &MapValue) {
    let Some(def) = static_of_scope(scope) else { return };
    // Diagnostics: VERIFOPT_TRACE_STATICS=<name part> logs each write to a
    // matching static, old and new value.
    if let Ok(filter) = std::env::var("VERIFOPT_TRACE_STATICS")
        && def.name().contains(filter.as_str())
    {
        let short = |v: &MapValue| match v {
            MapValue::Constraints(cs) => shape(cs, 6),
            other => format!("{other:?}").chars().take(200).collect(),
        };
        log::warn!(
            "[verifopt static trace] {} old={} new={}",
            def.name(),
            store.cmap.get(key).map(|o| short(o)).unwrap_or_else(|| "-".into()),
            short(new)
        );
    }
    if is_frozen_static(def) || MATERIALIZING.with(|m| m.get()) {
        return;
    }
    if store.cmap.get(key).is_some_and(|o| **o == *new) {
        return;
    }
    crate::write_log::record_static_read(def, store_fingerprint(store));
    crate::write_log::record_static(def, new);
}

// Each disjunct as its known field indices, recursively, e.g.
// `{0:{0:{0:Some{0:..}}},1:..}`.
pub fn shape(cs: &Constraints, depth: usize) -> String {
    let one = |c: &Constraint| -> String {
        match &c.cfc {
            Some(RunningConstraint::Adt(def, _, v, f)) => {
                let name = def.0.name().rsplit("::").next().unwrap_or("").to_string();
                let var = v.map(|v| format!("#{v:?}")).unwrap_or_default();
                if depth == 0 || f.is_empty() {
                    format!("{name}{var}{{{}}}", f.keys().map(|k| k.to_string()).collect::<Vec<_>>().join(","))
                } else {
                    format!(
                        "{name}{var}{{{}}}",
                        f.iter().map(|(k, v)| format!("{k}:{}", shape(v, depth - 1))).collect::<Vec<_>>().join(",")
                    )
                }
            }
            Some(RunningConstraint::Closure(cd, ..)) => format!("closure({})", cd.0.name().rsplit("::").next().unwrap_or("")),
            Some(RunningConstraint::FnPtr(_)) => "fnptr".into(),
            Some(RunningConstraint::FnDef(fd, _)) => format!("fndef({})", fd.0.name()),
            Some(other) => other.kind_name().to_string(),
            None => "-".into(),
        }
    };
    format!("[{}]", cs.inner.iter().map(one).collect::<Vec<_>>().join(" | "))
}

/// A missing field's value as something a nested write can go into: "any
/// value" of the field's type with no fields known (an ADT or closure of
/// that type - its other fields then read as unknown, see step_field_one).
/// Writing a nested path into a missing field used to write into nothing, so
/// the write was lost (e.g. `set_client` on a `static mut` capsule that
/// starts as any value of its type).
fn field_skeleton(elem: &ProjectionElem) -> Constraints {
    let ProjectionElem::Field(_, ty) = elem else { return Constraints::new() };
    type_skeleton(ty)
}

fn type_skeleton(ty: &rustc_public::ty::Ty) -> Constraints {
    use rustc_public::ty::{RigidTy, TyKind};
    match ty.kind() {
        TyKind::RigidTy(RigidTy::Adt(def, args)) => {
            Constraints::from(Constraint::new(None, Some(RunningConstraint::Adt(def, args, None, ADTFields::new()))))
        }
        TyKind::RigidTy(RigidTy::Closure(def, args)) => {
            Constraints::from(Constraint::new(None, Some(RunningConstraint::Closure(def, args, ADTFields::new()))))
        }
        // An array's value is the union of its elements (index projections
        // are no-ops on values): any element. Without this, a write into an
        // element of a missing array field (`STATIC.slots[i].set(..)` on a
        // static's initial "any" value) went into nothing.
        TyKind::RigidTy(RigidTy::Array(elem, _) | RigidTy::Slice(elem)) => type_skeleton(&elem),
        _ => Constraints::new(),
    }
}

/// Any value of the type of the field `elem` projects to (see
/// step_field_one).
fn unknown_field_value(elem: &ProjectionElem, scope: &VOID, timing: Option<&InterpPass>) -> Constraints {
    let ProjectionElem::Field(_, ty) = elem else { return Constraints::new() };
    match timing {
        Some(p) => Constraints::from(p.converter.convert_ty(&Location::unknown(), ty, Some(scope), timing).1),
        None => field_skeleton(elem),
    }
}
