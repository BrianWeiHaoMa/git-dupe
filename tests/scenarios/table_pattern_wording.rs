//! Pattern and pathspec-magic usage errors in `git dupe status` and `git dupe add`
//! name literal paths or a directory first, name `git dupe git <command>`, and state
//! that it runs unguarded (and for `add`, stages matching project files) (G12, G13, G25).

use crate::harness::{End, holds, names, region_rules, under_each_release, usage_line, write};

#[test]
fn pattern_and_magic_usage_errors_name_literal_paths_first_and_state_unguarded_behavior() {
    under_each_release(|s| {
        let dir = s.dir().join("attached");
        s.attached_project(&dir);
        write(&dir, ".gitdupe", b"notes\n");
        let add_text = s.git(["dupe", "help", "add"]).succeeds().stdout;
        let status_text = s.git(["dupe", "help", "status"]).succeeds().stdout;

        let pos = |line: &[u8], needle: &[u8]| {
            line.windows(needle.len())
                .position(|window| window == needle)
                .unwrap_or_else(|| {
                    panic!(
                        "missing {:?} in {}",
                        String::from_utf8_lossy(needle),
                        String::from_utf8_lossy(line)
                    )
                })
        };

        for (command, text, operand, stages_project) in [
            ("add", &add_text, "*.md", true),
            ("add", &add_text, ":(glob)*.md", true),
            ("status", &status_text, "*.md", false),
            ("status", &status_text, ":(glob)*.md", false),
        ] {
            let output = s.git(["dupe", command, operand]).from(&dir).run();
            assert_eq!(
                output.end,
                End::Code(129),
                "{command} {operand}: {output:?}"
            );
            assert!(output.stdout.is_empty(), "{command} {operand}: {output:?}");
            let line = output.line_then("error", usage_line(text));
            names(line, operand.as_bytes());
            let unguarded_cmd = format!("git dupe git {command}");
            let safe_at = pos(line, b"literal paths or a directory");
            let unguarded_at = pos(line, unguarded_cmd.as_bytes());
            assert!(
                safe_at < unguarded_at,
                "safe alternative must precede unguarded route: {}",
                String::from_utf8_lossy(line)
            );
            names(line, b"unguarded");
            assert_eq!(
                holds(line, b"can stage matching project files"),
                stages_project,
                "{command} {operand}: {}",
                String::from_utf8_lossy(line)
            );
            // Usage errors never settle.
            assert_eq!(region_rules(&dir), [b"/.gitdupe".as_slice()]);
        }
    });
}
