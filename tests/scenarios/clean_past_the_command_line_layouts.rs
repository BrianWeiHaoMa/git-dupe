//! `clean` past one Git command line over layouts a seed settles: whatever stands beside what
//! is hidden, it names, prints, and deletes what the same layouts give where the patterns
//! fit (G16).

use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{FewAndPast, Tree, copy, report, symlink, under_each_release, write};

/// How many layouts a project holds, each in a directory of its own, so that one run judges
/// them all.
const LAYOUTS: usize = 40;

/// Numbers that look like no order and are the same on every run (xorshift64).
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) % limit
    }

    fn one_in(&mut self, limit: u64) -> bool {
        self.below(limit) == 0
    }
}

/// What is laid below a root, and what of it is whose.
struct Laying<'r> {
    root: &'r Path,
    /// A repository's `.git`, copied wherever one is laid.
    repository: &'r Path,
    numbers: Numbers,
    hidden: Vec<String>,
    tracked: Vec<String>,
}

impl Laying<'_> {
    fn file(&mut self, path: &str) {
        write(self.root, path, format!("{path}\n").as_bytes());
    }

    fn make_repository(&self, directory: &str) {
        copy(self.repository, &self.root.join(directory).join(".git"));
    }

    /// Fills `directory`, which stands: with `hidden_alone`, with nothing but hidden paths,
    /// where there is anything at all.
    fn fill(&mut self, directory: &str, depth: usize, hidden_alone: bool) {
        for name in ["a.md", "b c.md", "d.tmp", "e"] {
            if self.numbers.one_in(2) {
                self.fill_file(&format!("{directory}/{name}"), hidden_alone);
            }
        }
        if self.numbers.one_in(8) {
            self.fill_ignore_file(directory, hidden_alone);
        }
        for name in ["deep", "sub"] {
            if depth < 3 && self.numbers.one_in(2) {
                let below = format!("{directory}/{name}");
                fs::create_dir(self.root.join(&below)).unwrap();
                self.fill_directory(&below, depth, hidden_alone);
            }
        }
    }

    fn fill_file(&mut self, path: &str, hidden_alone: bool) {
        match self.numbers.below(12) {
            // Hidden, and nothing stands there.
            0 => return self.hidden.push(path.to_owned()),
            1 => symlink("deep", self.root.join(path)).unwrap(),
            _ => self.file(path),
        }
        if hidden_alone || self.numbers.below(5) < 2 {
            self.hidden.push(path.to_owned());
            if self.numbers.one_in(12) {
                self.tracked.push(path.to_owned());
            }
        } else if self.numbers.one_in(4) {
            self.tracked.push(path.to_owned());
        }
    }

    fn fill_ignore_file(&mut self, directory: &str, hidden_alone: bool) {
        let path = format!("{directory}/.gitignore");
        if self.numbers.one_in(2) {
            // Git reads no `.gitignore` that is a symbolic link, and says so.
            symlink("a.md", self.root.join(&path)).unwrap();
        } else {
            write(self.root, &path, b"*.tmp\ne\n");
        }
        if hidden_alone || self.numbers.one_in(2) {
            self.hidden.push(path);
        }
    }

    fn fill_directory(&mut self, directory: &str, depth: usize, hidden_alone: bool) {
        match self.numbers.below(10) {
            // Hidden as it stands: with a repository in it, as one, or as neither.
            0 | 1 => {
                self.file(&format!("{directory}/in/saved.md"));
                match self.numbers.below(3) {
                    0 => self.make_repository(directory),
                    1 => self.make_repository(&format!("{directory}/in")),
                    _ => {}
                }
                self.hidden.push(directory.to_owned());
            }
            // Empty.
            2 => {}
            // A repository, with something hidden in it or nothing.
            3 => {
                self.make_repository(directory);
                self.file(&format!("{directory}/saved.md"));
                if self.numbers.one_in(2) {
                    self.hidden.push(format!("{directory}/saved.md"));
                }
            }
            _ => {
                let hidden_alone = hidden_alone || self.numbers.one_in(2);
                self.fill(directory, depth + 1, hidden_alone);
            }
        }
    }
}

/// Layouts that `seed` settles, in a project whose own `.gitignore` is `ignored`: `clean`
/// asked what it would delete in every form that has a second one, then deleting with
/// `deleting`.
fn alike_over_layouts(seed: u64, ignored: &str, deleting: &str) {
    under_each_release(|s| {
        let repository = s.dir().join("repository");
        s.git(["init", "-q", "--template=", "repository"])
            .succeeds();
        let layouts: Vec<String> = (0..LAYOUTS)
            .map(|at| format!("{}/l{at:02}", ["even", "odd"][at % 2]))
            .collect();
        let both = FewAndPast::laid(s, |root| {
            let mut laying = Laying {
                root,
                repository: &repository.join(".git"),
                numbers: Numbers(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                hidden: Vec::new(),
                tracked: vec![".gitignore".to_owned()],
            };
            write(root, ".gitignore", ignored.as_bytes());
            for layout in &layouts {
                fs::create_dir_all(root.join(layout)).unwrap();
                laying.fill(layout, 0, false);
            }
            let words = ["add", "-f", "--"].into_iter();
            s.git(words.chain(laying.tracked.iter().map(String::as_str)))
                .from(root)
                .succeeds();
            s.commit_public(root);
            laying.hidden
        });

        let mut collapsed = 0;
        for flags in ["-n", "-nd", "-nx", "-ndx"] {
            both.clean("even", &["dupe", "clean", flags]);
            let alike = both.clean("", &["dupe", "clean", flags]);
            let of = |patterns: &[String], layout: &String| {
                let below = format!("/{layout}");
                patterns
                    .iter()
                    .filter(|one| one.starts_with(&below))
                    .count()
            };
            let fewer = |layout: &&String| of(&alike.past, layout) < of(&alike.fitting, layout);
            collapsed = layouts.iter().filter(fewer).count();
            assert!(collapsed > 0, "{flags}: {collapsed}");
            // From inside a directory with one pattern, which Git then reads as a pathspec.
            let whole = alike.past.iter().find(|one| !alike.fitting.contains(one));
            let whole = whole.unwrap().trim_start_matches('/').replace('\\', "");
            both.clean(&whole, &["dupe", "clean", flags]);
        }
        report(&format!(
            "{}: seed {seed}: {collapsed} of {LAYOUTS} layouts had fewer patterns past the \
             command line",
            s.release_git().display()
        ));

        let before = Tree::working(&both.past.root);
        both.clean("", &["dupe", "clean", deleting]);
        let after = Tree::working(&both.past.root);
        let listed = fs::read_to_string(both.past.root.join(".gitdupe")).unwrap();
        // Everything in `bulk/` is hidden.
        let hidden = listed.lines().filter(|path| !path.starts_with("bulk/"));
        for path in hidden.chain(["bulk", ".gitdupe"]) {
            let path = both.past.root.join(path);
            assert!(before.same_at_or_below(&after, &path), "{}", path.display());
        }
        let [few, past] = [&both.few, &both.past].map(|bulk| {
            let apart = ["bulk", ".git", ".gitdupe"].map(Path::new);
            Tree::relative(&bulk.root).without(&apart)
        });
        assert_eq!(few.changed_in(&past), Vec::<PathBuf>::new());
        assert!(!before.changed_in(&after).is_empty());
    });
}

#[test]
fn layouts_in_a_project_that_ignores_files_are_cleaned_as_where_the_patterns_fit() {
    alike_over_layouts(1, "*.tmp\n", "-fdx");
}

#[test]
fn layouts_in_a_project_that_ignores_directories_are_cleaned_as_where_the_patterns_fit() {
    alike_over_layouts(2, "sub/\n", "-ffd");
}

#[test]
fn layouts_in_a_project_that_ignores_all_but_a_name_are_cleaned_as_where_the_patterns_fit() {
    alike_over_layouts(3, "*.md\n!a.md\n", "-f");
}
