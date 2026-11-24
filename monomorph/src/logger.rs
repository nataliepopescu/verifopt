use rustc_public::DefId;
use rustc_public::ty::{GenericArgs, Span};

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Error, Write};

pub struct VOLogger {
    stats_file: File,
}

impl VOLogger {
    pub fn new<'a>() -> VOLogger {
        let stats_file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(crate::rewrite::stats_path())
            .expect("should be able to open the stats file");

        Self { stats_file }
    }

    /// Appends `text` as is (e.g. the --ASSUMPTIONS-- section).
    pub fn log_text(&mut self, text: &str) -> Result<(), Error> {
        self.stats_file.write_all(text.as_bytes())
    }

    pub fn log_stats(
        &mut self,
        dispatch_targets: &HashMap<(DefId, usize, GenericArgs), (Span, Vec<(DefId, Option<GenericArgs>)>)>,
        dispatch_cha: &HashMap<(DefId, usize, GenericArgs), (Span, Vec<(DefId, Option<GenericArgs>)>)>,
        chamax: &HashMap<(DefId, usize, GenericArgs), crate::chamax::ChaMax>,
        unreached: &HashSet<(DefId, usize, GenericArgs)>,
    ) -> Result<(), Error> {
        // Which plugin produced these stats (build.rs).
        writeln!(&mut self.stats_file, "Plugin: verifopt {}; rupta {}", env!("VERIFOPT_VERSION"), env!("RUPTA_VERSION"))?;
        let mut diff = Vec::new();
        let mut same = Vec::new();

        for (key, (span, fsa)) in dispatch_targets {
            let cha = dispatch_cha.get(key).cloned().unwrap().1;

            if cha.len() == fsa.len() {
                same.push((key.clone(), *span, cha, fsa.clone()));
            } else {
                diff.push((key.clone(), *span, cha, fsa.clone()));
            }
        }

        write!(
            &mut self.stats_file,
            "STATS:\nNum maybe examples = {:?}\nNum non-examples = {:?}\n",
            diff.len(),
            same.len(),
        )?;

        // FSA vs CHAmax (the whole-program maximum set of instances behind each
        // site's CHA candidates - see chamax.rs). The maybe/non-example split
        // above stays FSA vs CHA; this is extra information. Where FSA found
        // nothing, the analysis records CHA's candidates as FSA's, so FSA == CHA
        // there - those "fallback" sites are counted separately, because their
        // FSA entries are impls (no generic args) while CHAmax counts instances:
        // comparing the two would compare different units.
        let (mut complete, mut incomplete, mut not_applicable, mut fallback) = (0, 0, 0, 0);
        let (mut eq, mut lt, mut gt) = (0, 0, 0);
        for (key, (_, fsa)) in dispatch_targets {
            let Some(c) = chamax.get(key) else {
                incomplete += 1;
                continue;
            };
            if c.not_applicable.is_some() {
                not_applicable += 1;
                continue;
            }
            if c.incomplete.is_some() {
                incomplete += 1;
                continue;
            }
            complete += 1;
            let cha = dispatch_cha.get(key).map(|(_, v)| v);
            if !fsa.is_empty() && cha == Some(fsa) {
                fallback += 1;
                continue;
            }
            match fsa.len().cmp(&c.total) {
                std::cmp::Ordering::Equal => eq += 1,
                std::cmp::Ordering::Less => lt += 1,
                std::cmp::Ordering::Greater => gt += 1,
            }
        }
        write!(
            &mut self.stats_file,
            "CHAmax summary: {} sites: complete {complete}, incomplete {incomplete}, \
             n/a (closure dispatch) {not_applicable}. Of the complete: FSA = CHA (FSA found \
             nothing, CHA fallback) at {fallback}; at the others FSA == CHAmax at {eq}, \
             FSA < CHAmax at {lt}, FSA > CHAmax at {gt}\n",
            dispatch_targets.len(),
        )?;

        // VTmax vs CHAmax at the complete sites: how many each proves single
        // (the `single exact` candidates), and where vtables cut the bound.
        let (mut cm_one, mut vt_one, mut vt_lower, mut vt_zero, mut vt_unknown) = (0, 0, 0, 0, 0);
        for key in dispatch_targets.keys() {
            let Some(c) = chamax.get(key) else { continue };
            if c.not_applicable.is_some() || c.incomplete.is_some() {
                continue;
            }
            let Some(vt) = c.vt_total else {
                vt_unknown += 1;
                continue;
            };
            cm_one += (c.total == 1) as usize;
            vt_one += (vt == 1) as usize;
            vt_lower += (vt < c.total) as usize;
            vt_zero += (vt == 0 && c.total > 0) as usize;
        }
        write!(
            &mut self.stats_file,
            "VTmax summary (complete sites): single target by CHAmax {cm_one}, by VTmax \
             {vt_one}; VTmax < CHAmax at {vt_lower} (to 0 at {vt_zero}); no vtable data at \
             {vt_unknown}; single exact taken from {:?}\n",
            crate::chamax::exact_from(),
        )?;

        // Where each site's targets come from.
        let (mut by_analysis, mut by_fallback) = (0, 0);
        for (key, (_, fsa)) in dispatch_targets {
            if unreached.contains(key) {
                continue;
            }
            if dispatch_cha.get(key).map(|(_, v)| v) == Some(fsa) {
                by_fallback += 1;
            } else {
                by_analysis += 1;
            }
        }
        write!(
            &mut self.stats_file,
            "Sources: {} sites: analysis {by_analysis}, analysis fell back to CHA {by_fallback}, \
             not reached by the analysis (CHA, as in CHAmax-only mode) {}\n",
            dispatch_targets.len(),
            unreached.len(),
        )?;

        write!(&mut self.stats_file, "--MAYBE EXAMPLES--\n")?;
        for (key, span, cha, fsa) in &diff {
            let (caller_def_id, bb_index, caller_genargs) = key;
            write!(
                &mut self.stats_file,
                "Caller: {:?} (bb {}), caller genargs: {:?}\nSpan: {:?}\nCHA ({}): {:?}\nFSA ({}): {:?}\n",
                caller_def_id,
                bb_index,
                caller_genargs,
                span,
                cha.len(),
                cha,
                fsa.len(),
                fsa
            )?;
            write_provenance_line(&mut self.stats_file, key)?;
            write_chamax_line(&mut self.stats_file, chamax.get(key))?;
            write_source_line(&mut self.stats_file, unreached.contains(key), cha, fsa)?;
            crate::missed::write_line(&mut self.stats_file, key)?;
            // (entries in this section end with a blank line)
            writeln!(&mut self.stats_file)?;
        }

        write!(&mut self.stats_file, "--NOT EXAMPLES--\n")?;
        for (key, span, cha, fsa) in &same {
            let (caller_def_id, bb_index, caller_genargs) = key;
            write!(
                &mut self.stats_file,
                "Caller: {:?} (bb {}), caller genargs: {:?}\nSpan: {:?}\nCHA ({}): {:?}\nFSA ({}): {:?}\n",
                caller_def_id,
                bb_index,
                caller_genargs,
                span,
                cha.len(),
                cha,
                fsa.len(),
                fsa
            )?;
            write_provenance_line(&mut self.stats_file, key)?;
            write_chamax_line(&mut self.stats_file, chamax.get(key))?;
            write_source_line(&mut self.stats_file, unreached.contains(key), cha, fsa)?;
            crate::missed::write_line(&mut self.stats_file, key)?;
        }

        Ok(())
    }
}

/// The `Provenance: ...` line after a site's FSA line (lib.rs SITE_PROVENANCE):
/// the candidates an unknown receiver gave (CHA's impls), whether the set was
/// ever empty (fallback to CHA), and the targets escapes added. Absent when
/// none applies.
fn write_provenance_line(out: &mut File, key: &(DefId, usize, GenericArgs)) -> Result<(), Error> {
    let p = crate::SITE_PROVENANCE.with(|p| p.borrow().get(key).cloned());
    let Some(p) = p else { return Ok(()) };
    if p.unknown_receiver.is_empty() && !p.empty_fallback && p.escaped.is_empty() {
        return Ok(());
    }
    writeln!(
        out,
        "Provenance: unknown receiver {:?}; empty fallback {}; escaped {:?}",
        p.unknown_receiver, p.empty_fallback, p.escaped
    )
}

/// The `Source: ...` line after a site's CHAmax/VTmax lines: where its
/// targets come from.
fn write_source_line<T: PartialEq>(out: &mut File, unreached: bool, cha: &T, fsa: &T) -> Result<(), Error> {
    let source = if unreached {
        "not reached by the analysis (CHA candidates, as in CHAmax-only mode)"
    } else if cha == fsa {
        "analysis fell back to CHA"
    } else {
        "analysis"
    };
    writeln!(out, "Source: {source}")
}

/// The `CHAmax (n[, incomplete: why]): [candidate xN, ...]` line after a site's
/// FSA line. (parse_stats reads exactly the CHA and FSA lines after `Span:`,
/// so this extra line doesn't affect the test harness.)
fn write_chamax_line(out: &mut File, chamax: Option<&crate::chamax::ChaMax>) -> Result<(), Error> {
    match chamax {
        None => writeln!(out, "CHAmax (?): not computed"),
        Some(c) if c.not_applicable.is_some() => {
            writeln!(out, "CHAmax (n/a): {}", c.not_applicable.as_deref().unwrap_or_default())
        }
        Some(c) => {
            let incomplete = c.incomplete.as_ref().map_or(String::new(), |why| format!(", incomplete: {why}"));
            let parts: Vec<String> =
                c.per_candidate.iter().map(|(d, n)| format!("{} x{n}", d.name())).collect();
            writeln!(out, "CHAmax ({}{incomplete}): [{}]", c.total, parts.join(", "))?;
            // VTmax: CHAmax restricted to instances in some vtable (chamax.rs).
            match c.vt_total {
                None => writeln!(out, "VTmax (?): no vtable lists in the manifests"),
                Some(total) => {
                    let parts: Vec<String> = c
                        .vt_per_candidate
                        .iter()
                        .filter(|(_, n)| *n > 0)
                        .map(|(d, n)| format!("{} x{n}", d.name()))
                        .collect();
                    writeln!(out, "VTmax ({total}{incomplete}): [{}]", parts.join(", "))
                }
            }
        }
    }
}
