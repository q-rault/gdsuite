//! The commands that pass the options they don't know on to a tool:
//! `gdsuite fmt --check` runs `gdtidy fmt --check`.

use std::collections::BTreeSet;

use assert_cmd::Command;

/// Each forwarding command, and the tool behind it as `gdsuite tool` runs it.
const FORWARDING: [(&str, &[&str]); 5] = [
    ("fmt", &["gdtidy", "fmt"]),
    ("lint", &["gdtidy", "lint"]),
    ("compile", &["gdcompile"]),
    ("test", &["gdtest"]),
    ("health", &["gdhealth", "health"]),
];

/// gdsuite's own options that a tool may have too, with the same meaning:
/// gdsuite reads them and runs the tool with them.
const SHARED: [&str; 3] = ["--help", "--project-root", "--godot-exe"];

fn help(args: &[&str]) -> String {
    let output = Command::cargo_bin("gdsuite")
        .unwrap()
        .args(args)
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?} --help failed");
    String::from_utf8(output.stdout).unwrap()
}

/// The long options a clap help lists, one per line: `  -c, --check ...`.
fn long_options(help: &str) -> BTreeSet<String> {
    help.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let line = line
                .strip_prefix('-')
                .and_then(|rest| rest.get(1..))
                .and_then(|rest| rest.strip_prefix(", "))
                .unwrap_or(line);
            let name = line.strip_prefix("--")?;
            let end = name
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .unwrap_or(name.len());
            Some(format!("--{}", &name[..end]))
        })
        .collect()
}

#[test]
fn no_option_of_gdsuite_hides_one_of_the_tool_behind_it() {
    for (command, tool) in FORWARDING {
        let full = help(&[command]);
        let own = full
            .split("Options of `")
            .next()
            .expect("split always yields a first part");
        let mut tool_args = vec!["tool"];
        tool_args.extend(tool);
        let clashes: Vec<_> = long_options(own)
            .intersection(&long_options(&help(&tool_args)))
            .filter(|option| !SHARED.contains(&option.as_str()))
            .cloned()
            .collect();
        assert!(
            clashes.is_empty(),
            "`gdsuite {command}` reads {clashes:?} itself, so `{}`'s own never get them",
            tool.join(" ")
        );
    }
}

#[test]
fn help_shows_the_options_of_the_tool_behind_the_command() {
    for (command, tool) in FORWARDING {
        let text = help(&[command]);
        let header = format!("Options of `{}`, which work here too:", tool.join(" "));
        assert!(
            text.contains(&header),
            "`gdsuite {command} --help`:\n{text}"
        );
    }
    assert!(help(&["fmt"]).contains("--check"));
}
