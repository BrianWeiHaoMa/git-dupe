//! What `add` stages (G13, G14, `Holds/G13, G14`): the scope of its operands, the skipped
//! set, the refusal of a publicly tracked file operand, and which pathspecs each of its
//! one or two runs carries. Decided over the listings, the `lstat` facts, and the ignore
//! answers the handler took, by the ancestor test alone (R9): nothing is matched and
//! nothing is asked of Git here.
//!
//! What the code below cannot show:
//!
//! - A path that a form or the all-flag brought into the scope is the private
//!   repository's to stage through Git's own walk, and Git refuses a whole run over a
//!   pathspec beyond a symbolic link, one that matches nothing, and, without `-f`, one
//!   that names an ignored path (S4): such a pathspec is dropped, and an ignored path
//!   with a privately tracked file at or below it is staged by a second run with `-u`.
//! - A literal operand is the user's path: none of that applies to it, and Git decides
//!   about it, its refusals and its status included.

use std::collections::BTreeSet;

use super::operand;
use super::scope;

/// An operand of `add`, after locating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// The directory form, `.` or `./`, at the user's directory; the root form, `:/` or
    /// an operand resolving to the root, at the root, the empty path. It acts on the
    /// hidden paths under that path.
    Form(Vec<u8>),
    /// Any other operand: its root-relative path, taken as given.
    Literal(Vec<u8>),
}

/// What `add`'s words come to.
#[derive(Debug, PartialEq, Eq)]
pub enum Scoped {
    /// No operand and the all-flag clear: the run is the user's words unchanged.
    Unchanged,
    /// Only forms, and nothing hidden but `.gitdupe` lies under them: no run, a `hint:`.
    NothingHidden,
    Scope(Scope),
}

/// The scope of a run, each path once.
#[derive(Debug, PartialEq, Eq)]
pub struct Scope {
    /// The literal operands, in the order given.
    pub literals: Vec<Vec<u8>>,
    /// The paths the forms or the all-flag brought in that are no literal operand, in
    /// byte order.
    pub forms: Vec<Vec<u8>>,
}

impl Scope {
    /// Every path of the scope: the literal operands, then the forms' paths.
    pub fn paths(&self) -> impl Iterator<Item = &[u8]> {
        self.literals.iter().chain(&self.forms).map(Vec::as_slice)
    }
}

/// The scope of `operands`, given the region paths and every hidden path: for a form, the
/// hidden paths under its path (`scope::hidden_under`); with no operand and the all-flag
/// set, every region path. The forms find nothing hidden but `.gitdupe` when they bring in
/// nothing else and no hidden path lies below `.gitdupe`, as a privately tracked file does
/// below a directory standing there.
pub fn scope(
    region: &[Vec<u8>],
    hidden: &BTreeSet<Vec<u8>>,
    gitdupe: &[u8],
    operands: &[Operand],
    all: bool,
) -> Scoped {
    if operands.is_empty() && !all {
        return Scoped::Unchanged;
    }
    let mut literals: Vec<Vec<u8>> = Vec::new();
    let mut forms = BTreeSet::new();
    if operands.is_empty() {
        forms.extend(region.iter().cloned());
    }
    for operand in operands {
        match operand {
            Operand::Form(path) => forms.extend(scope::hidden_under(region, path)),
            Operand::Literal(path) if !literals.contains(path) => literals.push(path.clone()),
            Operand::Literal(_) => {}
        }
    }
    let only_gitdupe = forms.iter().all(|path| path == gitdupe)
        && !(forms.contains(gitdupe) && operand::any_below(hidden, gitdupe));
    if literals.is_empty() && only_gitdupe {
        return Scoped::NothingHidden;
    }
    for literal in &literals {
        forms.remove(literal);
    }
    Scoped::Scope(Scope {
        literals,
        forms: forms.into_iter().collect(),
    })
}

/// The skipped set: each publicly tracked path at or below a scope path that the private
/// repository does not track, in byte order. A path tracked by both is staged as any
/// privately tracked file (G8, G14).
pub fn skipped(
    scope: &Scope,
    publicly_tracked: &BTreeSet<Vec<u8>>,
    privately_tracked: &BTreeSet<Vec<u8>>,
) -> Vec<Vec<u8>> {
    let scope: BTreeSet<&[u8]> = scope.paths().collect();
    publicly_tracked
        .iter()
        .filter(|path| {
            scope.contains(path.as_slice())
                || operand::ancestors(path).any(|above| scope.contains(above))
        })
        .filter(|path| !privately_tracked.contains(*path))
        .cloned()
        .collect()
}

/// Whether any skipped path has a proper ancestor in `privately_tracked`, so `add` must
/// inspect the private index's `--stage` entries to drop exclusions strictly below a
/// `160000` private submodule entry (`Holds/G13, G14`).
pub fn needs_private_submodules(
    skipped: &[Vec<u8>],
    privately_tracked: &BTreeSet<Vec<u8>>,
) -> bool {
    skipped
        .iter()
        .any(|path| operand::ancestors(path).any(|above| privately_tracked.contains(above)))
}

/// The first literal operand that is itself a skipped path: `add` refuses it (G14).
pub fn refused<'s>(scope: &'s Scope, skipped: &[Vec<u8>]) -> Option<&'s [u8]> {
    scope
        .literals
        .iter()
        .find(|literal| skipped.binary_search(literal).is_ok())
        .map(Vec::as_slice)
}

/// What the handler found by `lstat`, without following a symbolic link at the path.
#[derive(Debug, Default)]
pub struct Found {
    /// Paths with a symbolic link among their ancestors.
    pub beyond_a_link: BTreeSet<Vec<u8>>,
    /// Paths at which nothing stands.
    pub absent: BTreeSet<Vec<u8>>,
}

/// The pathspecs of the runs, as far as each step has decided them.
#[derive(Debug, PartialEq, Eq)]
pub struct Pathspecs {
    /// The scope paths the first run carries: the literal operands, then the forms' paths
    /// that keep their pathspec.
    pub first: Vec<Vec<u8>>,
    /// The forms' paths staged by the second run, with `-u`.
    pub second: Vec<Vec<u8>>,
    /// The skipped paths that keep their exclusion, in both runs.
    pub exclusions: Vec<Vec<u8>>,
}

impl Pathspecs {
    /// The pathspecs a form's path and an exclusion keep before the ignore question: a
    /// form's path loses its own beyond a symbolic link, and where no privately tracked
    /// file lies at or below it while nothing stands at it or `updating` (`-u`,
    /// `--update`, `--refresh`); an exclusion is lost beyond a symbolic link or strictly
    /// below a `160000` private submodule entry (`Holds/G13, G14`, S4).
    pub fn kept(
        scope: &Scope,
        skipped: &[Vec<u8>],
        privately_tracked: &BTreeSet<Vec<u8>>,
        private_submodules: &BTreeSet<Vec<u8>>,
        found: &Found,
        updating: bool,
    ) -> Pathspecs {
        let forms = scope.forms.iter().filter(|path| {
            !found.beyond_a_link.contains(*path)
                && (operand::any_at_or_below(privately_tracked, path)
                    || !(updating || found.absent.contains(*path)))
        });
        Pathspecs {
            first: scope.literals.iter().chain(forms).cloned().collect(),
            second: Vec::new(),
            exclusions: skipped
                .iter()
                .filter(|path| {
                    !found.beyond_a_link.contains(*path)
                        && !operand::ancestors(path).any(|above| private_submodules.contains(above))
                })
                .cloned()
                .collect(),
        }
    }

    /// The paths to ask the ignore question about: every form's path and every exclusion
    /// that still has its pathspec. Never a literal operand.
    pub fn asked<'p>(&'p self, scope: &Scope) -> Vec<&'p [u8]> {
        self.first
            .iter()
            .filter(|path| scope.forms.binary_search(path).is_ok())
            .chain(&self.exclusions)
            .map(Vec::as_slice)
            .collect()
    }

    /// The `--no-index`-ignored paths that must be confirmed by an index-aware private
    /// `check-ignore` before losing their pathspec (`Holds/G13, G14`): every form path
    /// with no privately tracked file at or below it, and every exclusion with no
    /// privately tracked file strictly below it (S5).
    pub fn to_confirm<'p>(
        &'p self,
        scope: &Scope,
        no_index_ignored: &BTreeSet<Vec<u8>>,
        privately_tracked: &BTreeSet<Vec<u8>>,
    ) -> Vec<&'p [u8]> {
        let mut confirm = Vec::new();
        let mut seen = BTreeSet::new();
        for path in &self.first {
            if scope.forms.binary_search(path).is_ok()
                && no_index_ignored.contains(path)
                && !operand::any_at_or_below(privately_tracked, path)
                && seen.insert(path.as_slice())
            {
                confirm.push(path.as_slice());
            }
        }
        for path in &self.exclusions {
            if no_index_ignored.contains(path)
                && !operand::any_below(privately_tracked, path)
                && seen.insert(path.as_slice())
            {
                confirm.push(path.as_slice());
            }
        }
        confirm
    }

    /// The pathspecs once `--no-index` (`no_index_ignored`) and index-aware
    /// (`index_ignored`) private `check-ignore` have answered (`Holds/G13, G14`): a
    /// `--no-index`-ignored form path with a privately tracked file at or below it moves
    /// to the second (`-u`) run; a `--no-index`-ignored exclusion with a privately
    /// tracked file strictly below it keeps its exclusion (S5); any other
    /// `--no-index`-ignored path loses its pathspec only when `index_ignored` also
    /// reports it ignored.
    pub fn answered(
        self,
        scope: &Scope,
        no_index_ignored: &BTreeSet<Vec<u8>>,
        index_ignored: &BTreeSet<Vec<u8>>,
        privately_tracked: &BTreeSet<Vec<u8>>,
    ) -> Pathspecs {
        let mut first = Vec::new();
        let mut second = Vec::new();
        for path in self.first {
            let form = scope.forms.binary_search(&path).is_ok();
            if !form || !no_index_ignored.contains(&path) {
                first.push(path);
            } else if operand::any_at_or_below(privately_tracked, &path) {
                second.push(path);
            } else if !index_ignored.contains(&path) {
                first.push(path);
            }
        }
        let exclusions = self
            .exclusions
            .into_iter()
            .filter(|path| {
                !no_index_ignored.contains(path)
                    || operand::any_below(privately_tracked, path)
                    || !index_ignored.contains(path)
            })
            .collect();
        Pathspecs {
            first,
            second,
            exclusions,
        }
    }
}

#[cfg(test)]
mod tests;
