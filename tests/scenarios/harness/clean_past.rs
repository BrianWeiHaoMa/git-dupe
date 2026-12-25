//! Two workspaces alike but for how many files are hidden, each by itself, in `bulk/`: a few in
//! one, and in the other so many that one `-e` pattern each passes one Git command line. What
//! `git dupe clean` does in the first is what it must do in the second (G16).

use std::path::{Path, PathBuf};

use super::files::write;
use super::long_named::{long_named, past_one_command_line};
use super::output::{End, Output};
use super::scenario::Scenario;
use super::trace::run_traced;

/// How many files are a few: their patterns fit on one command line.
const FEW: usize = 6;

/// An attached project with files hidden each by itself in `bulk/`, on Linux and macOS one
/// directory below another there.
pub struct Bulk {
    pub root: PathBuf,
    pub files: Vec<String>,
}

impl Bulk {
    /// The workspace past the command line.
    pub fn past(s: &Scenario) -> Bulk {
        Bulk::holding(s, "past", past_one_command_line())
    }

    fn holding(s: &Scenario, name: &str, count: usize) -> Bulk {
        let root = s.dir().join(name);
        s.attached_project(&root);
        let files = long_named("bulk", count);
        for path in &files {
            write(&root, path, b"private\n");
        }
        let bulk = Bulk { root, files };
        bulk.hide::<&str>(&[]);
        bulk
    }

    /// `.gitdupe` lists every file of `bulk/` and `paths`.
    pub fn hide<P: AsRef<str>>(&self, paths: &[P]) {
        let listed = self.files.iter().map(String::as_str);
        let listed: Vec<&str> = listed.chain(paths.iter().map(AsRef::as_ref)).collect();
        let listed = listed.join("\n") + "\n";
        write(&self.root, ".gitdupe", listed.as_bytes());
    }

    /// The directory the files stand in.
    pub fn deepest(&self) -> &str {
        self.files[0].rsplit_once('/').unwrap().0
    }

    /// `git <words>`, a `clean`, from `directory` below the root, whose user's words end with
    /// the last of `words`.
    pub fn clean(&self, s: &Scenario, directory: &str, words: &[&str]) -> Cleaned {
        let git = s.git(words).from(&self.root.join(directory));
        let (output, runs) = run_traced(git, &s.dir().join("trace"));
        let own = runs.own();
        let at = own.commands().iter().position(|word| *word == b"clean");
        let ran = at.map_or(&[][..], |at| &own.words()[at]);
        let last = words.last().unwrap().as_bytes();
        let last = ran.iter().position(|word| word == last);
        let (typed, added) = ran.split_at(last.map_or(0, |last| last + 1));
        let patterns = added.chunks(2).map(|pair| {
            assert_eq!(pair[0], b"-e", "{words:?}");
            String::from_utf8(pair[1].clone()).unwrap()
        });
        Cleaned {
            output,
            commands: own.commands().into_iter().map(<[u8]>::to_vec).collect(),
            typed: typed.to_vec(),
            patterns: patterns.collect(),
        }
    }
}

/// What a `git dupe clean` did.
pub struct Cleaned {
    pub output: Output,
    /// The command words of the Git runs git-dupe made.
    commands: Vec<Vec<u8>>,
    /// The words of its `clean`, up to the last of the user's.
    typed: Vec<Vec<u8>>,
    /// The patterns after them, each the value of an `-e` of its own.
    patterns: Vec<String>,
}

/// The two workspaces.
pub struct FewAndPast<'s> {
    s: &'s Scenario,
    pub few: Bulk,
    pub past: Bulk,
}

/// What a `clean` did alike in both.
pub struct Alike {
    pub output: Output,
    /// The patterns but those of `bulk/`, where they fit, one for each spared path.
    pub fitting: Vec<String>,
    /// The same past the command line.
    pub past: Vec<String>,
}

impl FewAndPast<'_> {
    /// Each laid out by `lay`, which gives the paths hidden beside those of `bulk/`.
    pub fn laid<P: AsRef<str>>(s: &Scenario, lay: impl Fn(&Path) -> Vec<P>) -> FewAndPast<'_> {
        let laid = |bulk: Bulk| {
            bulk.hide(&lay(&bulk.root));
            bulk
        };
        FewAndPast {
            s,
            few: laid(Bulk::holding(s, "few", FEW)),
            past: laid(Bulk::past(s)),
        }
    }

    /// `Bulk::clean` in both: it exits 0, and in both it prints the same on both streams,
    /// makes the same Git runs, and gives Git the user's words the same. The files of `bulk/`
    /// have a pattern each where they fit, and past the command line `bulk/` has one.
    pub fn clean(&self, directory: &str, words: &[&str]) -> Alike {
        let [fits, past] = [&self.few, &self.past].map(|bulk| bulk.clean(self.s, directory, words));
        let case = format!("{words:?} from {directory:?}");
        assert_eq!(past.output.end, End::Code(0), "{case}: {:?}", past.output);
        assert_eq!(past.output, fits.output, "{case}");
        assert_eq!(past.commands, fits.commands, "{case}");
        assert_eq!(past.typed, fits.typed, "{case}");
        let of_bulk = |pattern: &String| pattern.starts_with("/bulk");
        let (each, fitting) = fits.patterns.into_iter().partition::<Vec<_>, _>(of_bulk);
        let files = self.few.files.iter().map(|path| format!("/{path}"));
        assert_eq!(each, files.collect::<Vec<_>>(), "{case}");
        let (one, spared) = past.patterns.into_iter().partition::<Vec<_>, _>(of_bulk);
        assert_eq!(one, ["/bulk"], "{case}");
        Alike {
            output: past.output,
            fitting,
            past: spared,
        }
    }
}
