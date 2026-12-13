//! The docs site must keep up with the code: every option, every setting and
//! every function of the test API is named on the pages that document them.

use std::{fs, process::Command};

fn read(path: &str) -> String {
    fs::read_to_string(format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap()
        .replace("\r\n", "\n")
}

fn gdtest_help(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_gdtest"))
        .args(args)
        .arg("--help")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn all_pages() -> String {
    let dir = format!("{}/../../docs", env!("CARGO_MANIFEST_DIR"));
    let mut pages = String::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "mdx") {
            pages += &fs::read_to_string(path).unwrap().replace("\r\n", "\n");
            pages.push('\n');
        }
    }
    pages
}

/// The subcommands listed under `Commands:` in a help text.
fn subcommands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| !line.starts_with("Commands:"))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

/// The long options declared in a help text, without `--help` and `--version`.
fn long_options(help: &str) -> Vec<String> {
    help.lines()
        .map(str::trim_start)
        .filter_map(|line| {
            let line = if line.starts_with("--") {
                line
            } else {
                line.strip_prefix('-')?.split_once(", ")?.1
            };
            let name: String = line
                .strip_prefix("--")?
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            Some(name)
        })
        .filter(|name| !name.is_empty() && name != "help" && name != "version")
        .collect()
}

#[test]
fn every_option_is_in_the_cli_reference() {
    let docs = read("docs/cli-reference.mdx");
    let top = gdtest_help(&[]);
    let mut commands = vec![(String::from("gdtest"), top.clone())];
    // The page is GDSuite's, which installs the addons itself (`init`).
    for command in subcommands(&top)
        .into_iter()
        .filter(|command| command != "init")
    {
        let help = gdtest_help(&[&command]);
        commands.push((format!("gdtest {command}"), help));
    }
    let mut missing = Vec::new();
    let mut checked = 0;
    for (command, help) in &commands {
        for option in long_options(help) {
            checked += 1;
            if !docs.contains(&format!("--{option}")) {
                missing.push(format!("{command} --{option}"));
            }
        }
    }
    assert!(checked >= 20, "found only {checked} options in the help");
    assert!(
        missing.is_empty(),
        "docs/cli-reference.mdx does not mention: {}",
        missing.join(", ")
    );
}

/// The `pub` fields of a struct in src/config.rs.
fn fields(config: &str, name: &str) -> Vec<String> {
    config
        .split(&format!("pub struct {name} {{"))
        .nth(1)
        .and_then(|rest| rest.split("\n}").next())
        .unwrap_or_else(|| panic!("src/config.rs has no struct {name}"))
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub ")?.split_once(':'))
        .map(|(field, _)| field.to_string())
        .collect()
}

#[test]
fn every_setting_is_documented() {
    let config = read("crates/gdtest/src/config.rs");
    let docs = read("docs/configuration.mdx");
    let settings = fields(&config, "GdtestConfig");
    assert!(settings.len() >= 10, "found only {settings:?}");
    // GDSuite sets where Godot and the harness are.
    for key in settings
        .iter()
        .filter(|key| !["godot_exe", "harness"].contains(&key.as_str()))
    {
        assert!(
            docs.lines().any(|line| line
                .trim_start()
                .strip_prefix(key.as_str())
                .is_some_and(|rest| rest.trim_start().starts_with('=')))
                || docs.contains(&format!("`{key}`"))
                || docs.contains(&format!("[{key}.")),
            "docs/configuration.mdx does not show the `{key}` setting"
        );
    }

    // "A profile accepts the same keys except `godot_exe`, `include` and `plugins`."
    let except = docs
        .split("A profile accepts the same keys except")
        .nth(1)
        .and_then(|rest| rest.split('.').next())
        .expect("configuration.mdx says which keys a profile accepts");
    let mut expected: Vec<&String> = settings
        .iter()
        .filter(|key| *key != "profile" && !except.contains(&format!("`{key}`")))
        .collect();
    let profile = fields(&config, "ProfileConfig");
    let mut actual: Vec<&String> = profile.iter().collect();
    expected.sort();
    actual.sort();
    assert_eq!(
        actual, expected,
        "configuration.mdx's list of keys a profile can't set is out of date"
    );
}

/// The public functions of an addon script: top-level, not starting with `_`.
fn public_functions(script: &str) -> Vec<String> {
    read(&format!("addons/gdtest/{script}"))
        .lines()
        .filter_map(|line| {
            let rest = line
                .strip_prefix("static func ")
                .or_else(|| line.strip_prefix("func "))?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            (!name.starts_with('_')).then_some(name)
        })
        .collect()
}

/// Whether the docs name `function`: called, in inline code, or listed in a
/// code block (as in `# also expect_ne, expect_lt`).
fn names(docs: &str, function: &str) -> bool {
    if docs.contains(&format!("{function}(")) || docs.contains(&format!("`{function}`")) {
        return true;
    }
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    docs.split("```").skip(1).step_by(2).any(|block| {
        block.match_indices(function).any(|(at, _)| {
            let before = block[..at].chars().next_back();
            let after = block[at + function.len()..].chars().next();
            !before.is_some_and(is_word) && !after.is_some_and(is_word)
        })
    })
}

#[test]
fn every_test_api_function_is_documented() {
    let docs = all_pages();
    let mut missing = Vec::new();
    for script in ["gdt.gd", "gd_test.gd", "scene_runner.gd"] {
        let functions = public_functions(script);
        assert!(functions.len() >= 5, "found only {functions:?} in {script}");
        for function in functions {
            if !names(&docs, &function) {
                missing.push(format!("{script}: {function}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "the docs never name these functions: {}",
        missing.join(", ")
    );
}
