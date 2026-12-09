use std::{ffi::OsString, path::PathBuf, process::Command};

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "gdsuite",
    version,
    about = "Format, lint, compile-check, test and measure the health of a Godot project"
)]
pub struct Cli {
    #[arg(long, global = true, default_value = ".")]
    pub project_root: PathBuf,
    #[arg(long, global = true)]
    pub godot_exe: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    #[command(about = "Add GDSuite to a project: write gdsuite.toml and install the test addons")]
    Init(InitArgs),
    #[command(
        about = "Convert GUT or gdUnit4 tests to gdtest, in copies, leaving the originals",
        long_about = "Convert GUT or gdUnit4 tests to gdtest.\n\nThe converted copies go to .gdtest_rewrite/<framework> (or --out), with a report of what could not be converted. The originals are left untouched: `gdsuite migrate gut test/`."
    )]
    Migrate(MigrateArgs),
    #[command(about = "Install or repair what the project needs, such as after cloning it")]
    Setup(SetupArgs),
    #[command(
        about = "Bring a project set up by gdsuite 0.4 or earlier up to date",
        long_about = "Bring a project set up by gdsuite 0.4 or earlier up to date: use the tools built into this gdsuite.\n\nRelease pins of gdsuite's tools are removed from [tools] in gdsuite.toml, and the tools older versions downloaded are removed from .gdsuite/. crates.io sources move to the built-in version. Other sources (a folder, a Git repository, another release) are kept."
    )]
    Update(OutputArgs),
    #[command(about = "Show where Godot and each tool are, their versions, and what is missing")]
    Doctor(DoctorArgs),
    #[command(
        about = "Format the project's scripts; other options go to `gdtidy fmt`",
        long_about = "Format the project's scripts.\n\nOptions gdsuite doesn't know, and paths, go to `gdtidy fmt`: `gdsuite fmt --check`, `gdsuite fmt --diff player/`. Without a path, the whole project."
    )]
    Fmt(FmtArgs),
    #[command(
        about = "Lint the project's scripts; other options go to `gdtidy lint`",
        long_about = "Lint the project's scripts.\n\nOptions gdsuite doesn't know, and paths, go to `gdtidy lint`: `gdsuite lint --fix`, `gdsuite lint player/`. Without a path, the whole project."
    )]
    Lint(LintArgs),
    #[command(
        about = "Compile the project's scripts, shaders and scenes with Godot, writing nothing; other options go to gdcompile",
        long_about = "Compile the project's scripts, shaders and scenes with Godot, writing nothing.\n\nOptions gdsuite doesn't know, and paths, go to gdcompile: `gdsuite compile --fast`, `gdsuite compile --strict player/`. Without a path, the whole project."
    )]
    Compile(ForwardReportArgs),
    #[command(
        about = "Run the tests; other options go to gdtest",
        long_about = "Run the tests in [commands] default_test_target (test/).\n\nOptions gdsuite doesn't know, and targets, go to gdtest: `gdsuite test --filter combat`. Targets replace the default one; put them first: `gdsuite test test/combat/ --filter slash`."
    )]
    Test(ForwardReportArgs),
    #[command(
        about = "Measure code health; other options go to gdhealth",
        long_about = "Measure code health, and write the full report in reports/code-health/.\n\nOptions gdsuite doesn't know go to `gdhealth health`: `gdsuite health --fail-on critical`. Start with another gdhealth subcommand to run it instead: `gdsuite health graph`."
    )]
    Health(HealthArgs),
    #[command(
        about = "Run the [check] steps in order (format, lint, compile, health), stopping at the first that fails"
    )]
    Check(CheckArgs),
    #[command(
        about = "Print, as JSON, the files a change to FILES can change the meaning of",
        long_about = "Print, as JSON, the files a change to FILES can change the meaning of: FILES, and the scripts, scenes and resources that use one of them, directly or through others (extends, preload and load of a known path, class_name, autoloads, scenes' ext_resources). A computed load() adds nothing.

Editors use it to compile again only what a save can break."
    )]
    Dependents(DependentsArgs),
    #[command(about = "Print a saved JSON report, or combine them with `ci`")]
    Report(ReportArgs),
    #[command(
        about = "Install, remove or run the Git pre-commit hook",
        long_about = "Install, remove or run the Git pre-commit hook.

Before each commit, the hook runs `gdsuite check --changed`. With `install --staged`, it instead fixes and formats the GDScript files the commit adds or changes, stages them again, then lints them, checking the staged text, which is what the commit records: fast, and without Godot. `git commit --no-verify` skips the hook once."
    )]
    Hook(HookArgs),
    #[command(
        about = "Read or change gdsuite.toml, keeping its comments",
        long_about = "Read or change gdsuite.toml, keeping its comments and layout.

Keys are dotted: `lint.disable`, `editor.test_on_save`, `check.steps`. Values are TOML (`true`, `100`, `[\"fmt\"]`); anything else is a string."
    )]
    Config(ConfigArgs),
    #[command(
        about = "Serve the Language Server Protocol on standard input and output, for editors",
        long_about = "Serve the Language Server Protocol on standard input and output, for editors (VS Code, Zed, Neovim, Helix, Rider...).

Errors as you type (gdanalyzer, as `gdsuite compile --fast`), gdtidy's lint problems on open and save, formatting, the inferred type of untyped declarations on hover and as inlay hints, an \"Add the type\" code action, and a \"Run tests\" code lens on test scripts. Each script uses the project of the closest folder above it with a project.godot."
    )]
    Lsp,
    #[command(
        about = "Measure how much of the project's GDScript is statically typed",
        long_about = "Measure how much of the project's GDScript is statically typed: variables, function parameters and returns with a written type or `:=`, per script and in all.

`--min 80` fails under 80%: in CI, raise it as the project gets typed, so typing can only go up. gdanalyzer counts the untyped declarations whose type it can write: `gdsuite lsp`'s \"Add the type\" writes them, one at a time."
    )]
    Typing(TypingArgs),
    #[command(
        about = "List functions, signals and constants nothing in the project names",
        long_about = "List functions, signals and constants nothing in the project names.

A name counts as used when it appears anywhere else in the project's scripts, scenes, resources and config files, strings and comments included, so what it lists is very likely dead. Names starting with `_` (engine callbacks), gdtest's test_ and bench_ functions and addons/ are left out. Code that builds a name at run time (`call(\"do_\" + action)`) can still use what it lists: check before deleting."
    )]
    Unused(UnusedArgs),
    #[command(
        about = "Map the project's signals: where each is emitted and connected, and which never are",
        long_about = "Map the project's signals: where each is declared, emitted (`died.emit()`, `emit_signal(\"died\")`) and connected (`died.connect(...)`, `connect(\"died\", ...)`, `await died`, a scene's [connection]), and list those never emitted or never connected.

Signals are matched by name: two signals with one name share their uses, and a name built at run time is not seen."
    )]
    Signals(UnusedArgs),
}

#[derive(Debug, Args)]
pub struct UnusedArgs {
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct TypingArgs {
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
    /// Fail when less than this percent is typed
    #[arg(long, value_name = "PERCENT")]
    pub min: Option<f64>,
    /// List every untyped declaration
    #[arg(long)]
    pub list: bool,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    #[command(flatten)]
    pub output: OutputArgs,
    /// Also install the Git pre-commit hook, as `gdsuite hook install` does
    #[arg(long)]
    pub hook: bool,
}

#[derive(Debug, Args)]
pub struct HookArgs {
    #[command(subcommand)]
    pub action: HookAction,
}

#[derive(Debug, Subcommand)]
pub enum HookAction {
    /// Install the pre-commit hook in the project's Git repository, or bring
    /// it up to date. An existing shell hook is kept: gdsuite's lines go
    /// first in it
    Install(HookInstallArgs),
    /// Remove gdsuite's lines from the pre-commit hook, and the hook when
    /// nothing else is left in it
    Uninstall,
    /// What `install --staged` runs: fix, format and lint the staged GDScript files.
    /// Other hook managers (pre-commit, Lefthook, Husky) can run it too
    Run(HookRunArgs),
}

#[derive(Debug, Args)]
pub struct HookInstallArgs {
    /// Run `gdsuite hook run` instead of `gdsuite check --changed`: fix,
    /// format and lint the staged scripts only, without Godot
    #[arg(long)]
    pub staged: bool,
    /// With `--staged`: change no file, only check
    #[arg(long, requires = "staged")]
    pub check_only: bool,
    /// Replace a pre-commit hook gdsuite can't add to, keeping a copy of it
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct HookRunArgs {
    /// Change no file: only check the staged scripts, and stop the commit
    /// when one needs formatting or fixing
    #[arg(long)]
    pub check_only: bool,
}

#[derive(Debug, Args)]
pub struct MigrateArgs {
    /// The test framework the tests are written for
    pub from: MigrateFrom,
    /// Test files or folders to convert; [commands] default_test_target
    /// (test/) by default
    pub paths: Vec<String>,
    /// Where to write the converted tests; .gdtest_rewrite/<framework> by
    /// default
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum MigrateFrom {
    Gut,
    #[value(name = "gdunit4")]
    GdUnit4,
}

impl MigrateFrom {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gut => "gut",
            Self::GdUnit4 => "gdunit4",
        }
    }
}

#[derive(Debug, Args)]
pub struct FmtArgs {
    /// Format this file's text and print the result, instead of formatting
    /// files in place. Editors use it to format unsaved text with the
    /// project's settings.
    #[arg(long, value_name = "FILE")]
    pub input: Option<PathBuf>,
    /// Options and paths for the tool behind this command (see below).
    /// `--` before them still works.
    #[arg(
        value_name = "TOOL ARGS",
        trailing_var_arg = true,
        allow_hyphen_values = true
    )]
    pub args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub action: ConfigAction,
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print a value as JSON, `null` when it is not set
    Get { key: String },
    /// Set a value
    Set { key: String, value: String },
    /// Remove a value
    Unset { key: String },
    /// Add a value to a list, once
    Add { key: String, value: String },
    /// Remove a value from a list
    Remove { key: String, value: String },
}

#[derive(Debug, Args)]
pub struct SetupArgs {
    #[command(flatten)]
    pub output: OutputArgs,
    #[arg(long, hide = true, help = "Deprecated; has no effect")]
    pub sync_product_configs: bool,
}

#[derive(Debug, Clone, Args)]
pub struct OutputArgs {
    #[arg(long, value_enum, default_value = "pretty")]
    pub output: OutputModeArg,
}

#[derive(Debug, Clone, Args)]
pub struct DoctorArgs {
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputModeArg {
    Pretty,
    Plain,
    Json,
}

#[derive(Debug, Args)]
pub struct LintArgs {
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
    /// Lint this file's text instead of the project's files. Editors use it
    /// to lint unsaved text with the project's settings; `--as` says which
    /// script the text is.
    #[arg(long, value_name = "FILE", requires = "as_path")]
    pub input: Option<PathBuf>,
    /// With `--input`: the script the text is, as a path in the project. Its
    /// settings apply, and its problems are reported under it.
    #[arg(long = "as", value_name = "PATH", requires = "input")]
    pub as_path: Option<String>,
    /// Options and paths for the tool behind this command (see below).
    /// `--` before them still works.
    #[arg(
        value_name = "TOOL ARGS",
        trailing_var_arg = true,
        allow_hyphen_values = true
    )]
    pub args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct DependentsArgs {
    /// The changed files: `res://` paths, or paths from the project's root.
    #[arg(required = true, value_name = "FILES")]
    pub files: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ForwardArgs {
    /// Options and paths for the tool behind this command (see below).
    /// `--` before them still works.
    #[arg(
        value_name = "TOOL ARGS",
        trailing_var_arg = true,
        allow_hyphen_values = true
    )]
    pub args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ForwardReportArgs {
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
    /// Options and paths for the tool behind this command (see below).
    /// `--` before them still works.
    #[arg(
        value_name = "TOOL ARGS",
        trailing_var_arg = true,
        allow_hyphen_values = true
    )]
    pub args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct HealthArgs {
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
    /// List the findings and nothing else: no Git history, no report written.
    /// With `--report json`, also prints the dependency graph. Editors use it.
    #[arg(long, conflicts_with = "args")]
    pub quick: bool,
    /// Options and paths for the tool behind this command (see below).
    /// `--` before them still works.
    #[arg(
        value_name = "TOOL ARGS",
        trailing_var_arg = true,
        allow_hyphen_values = true
    )]
    pub args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct CheckArgs {
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
    /// Fix what can be fixed first: lint problems with a safe fix, then
    /// formatting. Only for the steps the check runs.
    #[arg(long)]
    pub fix: bool,
    /// Check only what Git sees changed or new: the changed scripts are
    /// formatted and linted, they and the files that use them compiled, and
    /// the tests they can affect run. Code health is skipped. For a
    /// pre-commit hook: `gdsuite hook install`.
    #[arg(long)]
    pub changed: bool,
}

#[derive(Debug, Args)]
pub struct ReportArgs {
    #[arg(default_value = "latest")]
    #[arg(help = "Saved report name or `ci` to aggregate check/test/health artifacts")]
    pub name: String,
}

/// The commands that pass the arguments they don't know on to a tool, and
/// the tool, as `gdsuite tool` runs it: `gdsuite fmt --check` runs
/// `gdtidy fmt --check`.
pub const FORWARDING: [(&str, &[&str]); 5] = [
    ("fmt", &["gdtidy", "fmt"]),
    ("lint", &["gdtidy", "lint"]),
    ("compile", &["gdcompile"]),
    ("test", &["gdtest"]),
    ("health", &["gdhealth", "health"]),
];

/// Parses gdsuite's command line. `gdsuite fmt --help` also shows the
/// options of the tool behind `fmt`, since they work on `gdsuite fmt` too.
pub fn parse() -> Cli {
    let args: Vec<OsString> = std::env::args_os().collect();
    let mut command = Cli::command();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        let forwarding = args
            .iter()
            .skip(1)
            .find_map(|arg| FORWARDING.iter().find(|(name, _)| arg == name));
        if let Some((name, tool)) = forwarding
            && let Some(help) = tool_help(tool)
        {
            let tool = tool.join(" ");
            let text = format!("Options of `{tool}`, which work here too:\n\n{help}");
            command = command.mut_subcommand(*name, |sub| {
                sub.after_help(text.clone()).after_long_help(text)
            });
        }
    }
    let mut matches = command.get_matches_from(args);
    Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|error| error.exit())
}

/// The tool's own `--help`, from the copy built into this gdsuite.
fn tool_help(tool: &[&str]) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let output = Command::new(exe)
        .arg(crate::bundled::TOOL_SUBCOMMAND)
        .args(tool)
        .arg("--help")
        .output()
        .ok()?;
    let help = String::from_utf8(output.stdout).ok()?;
    // Its usage line names the tool, not gdsuite: the options are what matters.
    let options = help
        .find("Options:\n")
        .map_or(help.as_str(), |at| &help[at + "Options:\n".len()..]);
    Some(options.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forwarded(args: &[&str]) -> Vec<String> {
        let cli = Cli::try_parse_from(std::iter::once("gdsuite").chain(args.iter().copied()))
            .expect("parses");
        match cli.command {
            Commands::Fmt(args) => args.args,
            Commands::Lint(args) => args.args,
            Commands::Compile(args) | Commands::Test(args) => args.args,
            Commands::Health(args) => args.args,
            other => panic!("not a forwarding command: {other:?}"),
        }
    }

    #[test]
    fn options_gdsuite_does_not_know_go_to_the_tool_without_a_double_dash() {
        assert_eq!(forwarded(&["fmt", "--check", "src"]), ["--check", "src"]);
        assert_eq!(forwarded(&["compile", "--fast"]), ["--fast"]);
        assert_eq!(
            forwarded(&["test", "--filter", "combat"]),
            ["--filter", "combat"]
        );
        assert_eq!(
            forwarded(&["health", "--fail-on", "critical"]),
            ["--fail-on", "critical"]
        );
    }

    #[test]
    fn a_double_dash_still_works() {
        let args = forwarded(&["fmt", "--", "--check"]);
        assert_eq!(args.last().map(String::as_str), Some("--check"));
        assert!(args.len() <= 2, "{args:?}");
    }

    #[test]
    fn gdsuite_reads_its_own_options_before_the_tool_ones() {
        let cli = Cli::try_parse_from(["gdsuite", "lint", "--report", "json", "--fix"]).unwrap();
        let Commands::Lint(args) = cli.command else {
            panic!("lint")
        };
        assert_eq!(args.report.as_deref(), Some("json"));
        assert_eq!(args.args, ["--fix"]);
    }
}
