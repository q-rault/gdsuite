//! The reference pages must list every command, option and setting: a new
//! one fails here until it is documented.

use std::{collections::BTreeSet, fs, path::Path};

use assert_cmd::Command;

fn page(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/content/docs")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn help(args: &[&str]) -> String {
    let output = Command::cargo_bin("gdsuite")
        .unwrap()
        .args(args)
        .arg("--help")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

/// The subcommands a `--help` lists.
fn subcommands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| !line.starts_with("Commands:"))
        .skip(1)
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

/// The long options a `--help` lists, except --help and --version.
fn long_options(help: &str) -> BTreeSet<String> {
    help.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            // Only strip a short option (`-j, --jobs`). The description of
            // a long option can also contain a comma.
            let line = line
                .strip_prefix('-')
                .and_then(|rest| rest.get(1..))
                .and_then(|rest| rest.strip_prefix(", "))
                .unwrap_or(line);
            line.strip_prefix("--").map(|rest| {
                rest.split([' ', '=', '<'])
                    .next()
                    .unwrap_or(rest)
                    .to_string()
            })
        })
        .filter(|option| !option.is_empty() && option != "help" && option != "version")
        .map(|option| format!("--{option}"))
        .collect()
}

#[test]
fn every_command_and_option_is_in_the_commands_page() {
    let docs = page("reference/commands.mdx");
    let mut missing = Vec::new();
    let top = help(&[]);
    for option in long_options(&top) {
        if !docs.contains(&option) {
            missing.push(option);
        }
    }
    for command in subcommands(&top) {
        if !docs.contains(&format!("`gdsuite {command}")) {
            missing.push(format!("gdsuite {command}"));
        }
        let command_help = help(&[&command]);
        // The options of the tool behind the command, which `--help` lists
        // after gdsuite's own, are on the tool's options page.
        let own_help = command_help
            .split("Options of `")
            .next()
            .unwrap_or(&command_help);
        for option in long_options(own_help) {
            if !docs.contains(&option) {
                missing.push(format!("gdsuite {command} {option}"));
            }
        }
        for sub in subcommands(&command_help) {
            if !docs.contains(&sub) {
                missing.push(format!("gdsuite {command} {sub}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "docs/content/docs/reference/commands.mdx doesn't mention: {}",
        missing.join(", ")
    );
}

#[test]
fn command_summaries_match_the_cli_and_its_bundled_tools() {
    let summaries: serde_json::Value =
        serde_json::from_str(include_str!("../docs/content/command-summaries.json")).unwrap();
    let commands = subcommands(&help(&[]));
    for (command, summary) in summaries.as_object().unwrap() {
        assert!(commands.contains(command), "unknown command: {command}");
        let full = help(&[command]);
        let own = full.split("Options of `").next().unwrap();
        assert_eq!(
            summary["godot"].is_string(),
            long_options(own).contains("--godot-exe"),
            "check Godot requirements for {command}"
        );
        let options = long_options(&full);
        let flags = summary["flags"].as_object().unwrap();
        assert!(!flags.is_empty(), "no flags for {command}");
        for example in flags.keys() {
            assert!(example.starts_with("--"), "invalid flag: {example}");
            for flag in example.split_whitespace().filter(|s| s.starts_with("--")) {
                assert!(
                    options.contains(flag),
                    "unknown flag: gdsuite {command} {flag}"
                );
            }
        }
    }
    for mode in ["--all", "--changed", "--fix", "--changed --fix"] {
        assert!(
            summaries["check"]["flags"][mode].is_string(),
            "missing check {mode}"
        );
    }
}

#[test]
fn every_check_step_is_in_the_check_page() {
    let docs = page("check/index.mdx");
    for step in ["fmt", "lint", "compile", "test", "health"] {
        assert!(
            docs.contains(&format!("| `{step}` |")),
            "check/index.mdx has no row for the {step} step"
        );
    }
}

/// The string literals of gdsuite's source, as patterns: `{...}` stands for
/// any text.
fn message_templates() -> Vec<Vec<String>> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut templates = Vec::new();
    for entry in fs::read_dir(src).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '"' {
                continue;
            }
            let mut literal = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(escaped) = chars.next() {
                            literal.push(if escaped == 'n' { '\n' } else { escaped });
                        }
                    }
                    '"' => break,
                    _ => literal.push(c),
                }
            }
            let pieces = split_template(&literal);
            // `"{}"` would match any line.
            if pieces.iter().map(String::len).sum::<usize>() >= 5 {
                templates.push(pieces);
            }
        }
    }
    templates
}

/// `Found {count} lint {noun}.` → `["Found ", " lint ", "."]`.
fn split_template(literal: &str) -> Vec<String> {
    let literal = literal.replace("{{", "\u{1}").replace("}}", "\u{2}");
    let mut pieces = vec![String::new()];
    let mut in_placeholder = false;
    for c in literal.chars() {
        match c {
            '{' => in_placeholder = true,
            '}' if in_placeholder => {
                in_placeholder = false;
                pieces.push(String::new());
            }
            _ if in_placeholder => {}
            '\u{1}' => pieces.last_mut().unwrap().push('{'),
            '\u{2}' => pieces.last_mut().unwrap().push('}'),
            _ => pieces.last_mut().unwrap().push(c),
        }
    }
    pieces
}

/// Whether `line` is the template with its placeholders filled in.
fn matches_template(line: &str, pieces: &[String]) -> bool {
    let (first, rest) = pieces.split_first().unwrap();
    let Some(mut remaining) = line.strip_prefix(first.as_str()) else {
        return false;
    };
    if rest.is_empty() {
        return remaining.is_empty();
    }
    // Each placeholder stands for at least one character.
    let (last, middle) = rest.split_last().unwrap();
    for piece in middle {
        let Some(at) = remaining
            .get(1..)
            .and_then(|tail| tail.find(piece.as_str()))
        else {
            return false;
        };
        remaining = &remaining[1 + at + piece.len()..];
    }
    remaining.len() > last.len() && remaining.ends_with(last.as_str())
}

fn mdx_files(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            mdx_files(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "mdx") {
            files.push(path);
        }
    }
}

/// gdsuite's own lines in the docs' sample output (`pass: …`, `error: …`,
/// `Found …`) are what it prints today: a changed message fails here until
/// the samples follow.
#[test]
fn sample_output_in_the_docs_matches_gdsuite_messages() {
    let templates = message_templates();
    let mut files = Vec::new();
    mdx_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/content/docs"),
        &mut files,
    );
    let mut stale = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let mut in_text_block = false;
        for line in text.lines() {
            if line.starts_with("```") {
                in_text_block = !in_text_block && line.trim() == "```text";
                continue;
            }
            if !in_text_block {
                continue;
            }
            let message = ["pass: ", "error: ", "warning: "]
                .iter()
                .find_map(|prefix| line.strip_prefix(prefix))
                .map(|rest| {
                    // `Lint check failed (lint, 9ms)`: the step and its time.
                    match rest.rfind(" (") {
                        Some(at) if rest.ends_with("ms)") => &rest[..at],
                        _ => rest,
                    }
                })
                .or_else(|| line.starts_with("Found ").then_some(line));
            let Some(message) = message else { continue };
            if !templates
                .iter()
                .any(|pieces| matches_template(message, pieces))
            {
                stale.push(format!("{}: {line}", file.display()));
            }
        }
    }
    assert!(
        stale.is_empty(),
        "sample output gdsuite no longer prints:\n{}",
        stale.join("\n")
    );
}

/// Words that say a feature doesn't exist yet. Such a sentence goes stale the
/// day the feature ships, as the editor pages did; one that is still true is
/// marked with `{/* future: what would end it */}` just before it.
#[test]
fn promises_in_the_docs_are_marked() {
    const PROMISES: [&str; 6] = [
        "not yet",
        "is planned",
        "are planned",
        "coming soon",
        "will be installable",
        "coming to the editor",
    ];
    let mut files = Vec::new();
    mdx_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/content/docs"),
        &mut files,
    );
    let mut unmarked = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            let lower = line.to_lowercase();
            if !PROMISES.iter().any(|promise| lower.contains(promise)) {
                continue;
            }
            let marked = lines[index.saturating_sub(4)..=index]
                .iter()
                .any(|line| line.contains("{/* future:"));
            if !marked {
                unmarked.push(format!("{}:{}: {line}", file.display(), index + 1));
            }
        }
    }
    assert!(
        unmarked.is_empty(),
        "still true? Update it, or mark it with {{/* future: ... */}}:\n{}",
        unmarked.join("\n")
    );
}

/// The comments the docs and the editor's "ignore on this line" write are
/// ones the built-in linter and formatter read.
#[test]
fn the_documented_comments_work() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("project.godot"), "config_version=5\n").unwrap();
    fs::write(
        dir.path().join("a.gd"),
        "extends Node\n\n# fmt: off\nconst T = [\n\t[1,   0],\n]\n# fmt: on\nvar x = 1\n\n\nfunc f() -> void:\n\tx = x  # lint: ignore=self-assignment\n",
    )
    .unwrap();
    for args in [["lint"].as_slice(), &["fmt", "--check"]] {
        let output = Command::cargo_bin("gdsuite")
            .unwrap()
            .args(["--project-root", dir.path().to_str().unwrap()])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "gdsuite {}: {}{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// The Godot versions page says which series GDSuite supports: the ones in
/// godot-versions.json, which every repository's CI tests.
#[test]
fn the_godot_versions_page_follows_godot_versions_json() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("godot-versions.json");
    let versions: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    let mut series: Vec<String> = versions["supported"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    series.sort_by_key(|s| {
        s.split('.')
            .map(|p| p.parse::<u32>().unwrap())
            .collect::<Vec<_>>()
    });
    let (last, rest) = series.split_last().unwrap();
    let sentence = format!("GDSuite supports **Godot {} and {last}**", rest.join(", "));
    assert!(
        page("godot-versions.mdx").contains(&sentence),
        "godot-versions.mdx should say: {sentence}"
    );
}

#[test]
fn documentation_links_and_toml_examples_are_current() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    mdx_files(&root.join("docs/content"), &mut files);
    for entry in fs::read_dir(root.join("crates")).unwrap() {
        let docs = entry.unwrap().path().join("docs");
        if docs.is_dir() {
            mdx_files(&docs, &mut files);
        }
    }
    let links = regex::Regex::new(r#"https://github\.com/q-rault/(gdsuite|gdtest|gdcompile|gdhealth|gdsyntax|gdtidy|gdanalyzer)/(blob|tree)/main/([^\s)#?"'<>]+)"#).unwrap();
    let blocks =
        regex::Regex::new(r"(?ms)^[ \t]*```toml[ \t]*\r?\n(.*?)^[ \t]*```[ \t]*\r?$").unwrap();
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).unwrap();
        for link in links.captures_iter(&source) {
            let path = root.join(&link[3]);
            if &link[1] != "gdsuite"
                || !match &link[2] {
                    "tree" => path.is_dir(),
                    _ => path.is_file(),
                }
            {
                failures.push(format!(
                    "{}: stale source link {}",
                    file.display(),
                    &link[0]
                ));
            }
        }
        for block in blocks.captures_iter(&source) {
            if let Err(error) = toml::from_str::<toml::Table>(&block[1]) {
                failures.push(format!("{}: {error}", file.display()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn catalog_examples_trigger_and_resolve_the_named_lint() {
    let examples: std::collections::BTreeMap<String, [String; 2]> =
        serde_json::from_str(include_str!("../docs/content/lint-examples.json")).unwrap();
    assert!(!examples.is_empty());
    for (id, [before, after]) in examples {
        for (source, expected) in [(before, true), (after, false)] {
            let findings: Vec<serde_json::Value> =
                serde_json::from_str(&gdtidy::embed::lint_json(&source, "").unwrap()).unwrap();
            assert_eq!(
                findings.iter().any(|d| d["rule"] == id),
                expected,
                "{id}: {source} {findings:?}"
            );
        }
    }
}
