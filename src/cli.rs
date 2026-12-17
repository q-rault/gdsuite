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
    #[command(subcommand)]
    pub command: Commands,
}

impl Cli {
    /// `--godot-exe`, which only the commands that run Godot take.
    pub fn godot_exe(&self) -> Option<&std::path::Path> {
        let godot = match &self.command {
            Commands::Init(args) => &args.godot,
            Commands::Setup(args) => &args.godot,
            Commands::Update(args) => &args.godot,
            Commands::Doctor(args) => &args.godot,
            Commands::Compile(args) | Commands::Test(args) => &args.godot,
            Commands::Check(args) => &args.godot,
            _ => return None,
        };
        godot.godot_exe.as_deref()
    }
}

/// For the commands that run Godot.
#[derive(Debug, Clone, Args)]
pub struct GodotArgs {
    /// The Godot 4 program. By default: the one `gdsuite init` remembered,
    /// then GODOT_EXE, then one found on this computer
    #[arg(long, value_name = "PATH")]
    pub godot_exe: Option<PathBuf>,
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
    #[command(
        about = "Rename a variable, constant, function or signal everywhere it is used",
        long_about = "Rename a variable, constant, function or signal everywhere it is used.

A local is renamed in its function; a member of a script class in every script that uses it, at the uses gdanalyzer resolved to it, and in the saved properties and connections of scene nodes that have the script. When the name could still mean it somewhere the analysis can't tell (a value of unknown type, the name in a string, a node whose script the scene doesn't tell, a script with errors), nothing is written and those places are listed. `gdsuite rename player.gd 12:9 health`."
    )]
    Rename(RenameArgs),
    #[command(
        about = "List where a variable, constant, function or signal is declared and used",
        long_about = "List where a variable, constant, function or signal is declared and used.

The places are the ones `gdsuite rename` would change: the uses gdanalyzer resolved to the symbol. Places that may use it, where the analysis can't tell (a value of unknown type, the name in a string or a scene), are listed apart. `gdsuite references player.gd 12:9`."
    )]
    References(ReferencesArgs),
    #[command(about = "Show what a scene's nodes and connections have to do with the scripts")]
    Scene(SceneArgs),
    #[command(
        about = "Show what a change affects, why, and the commands that check it",
        long_about = "Show what a change affects, why, and the commands that check it.

The change is FILES, or else what Git says changed since the last commit, or since the branch left --since. Each affected script, scene and resource is listed with the uses that lead from it to a changed file, then the tests the change can affect. Deleted and moved files count: the scripts that still name a deleted class are affected. `gdsuite impact --since origin/main`."
    )]
    Impact(ImpactArgs),
    #[command(
        about = "Work out an edit across files without writing it, to review then apply",
        long_about = "Work out an edit across files without writing it, to review then apply.

The edited scripts, and those that use them, are analyzed with the edit: one that would add an error is not planned. `gdsuite plan rename player.gd 12:9 health --out plan.json`, then `gdsuite apply plan.json`."
    )]
    Plan(PlanArgs),
    #[command(
        about = "Apply a plan `gdsuite plan` saved, if it still fits the project",
        long_about = "Apply a plan `gdsuite plan` saved, if it still fits the project.

Nothing is written when a file the plan edits has changed since, or when the edits would add an error to a script."
    )]
    Apply(ApplyArgs),
    #[command(about = "Install or repair what the project needs, such as after cloning it")]
    Setup(SetupArgs),
    #[command(
        about = "Update gdsuite to its latest release, then the project's addons",
        long_about = "Update gdsuite to its latest release, then the project's addons.\n\nFollows the installed channel. Use --channel nightly to try nightly builds or --channel stable to return, even to an older version. Downloads the release from GitHub with curl, checks it against the SHA-256 the release lists, and replaces this gdsuite (the gdsuite the Godot editor downloaded gets a folder of its own version, next to this one). Then, in a project, runs `gdsuite setup` with the new gdsuite, which updates addons/gdsuite and addons/gdtest. A gdsuite installed with cargo is updated with `cargo install gdsuite`.\n\ngdsuite never looks for updates on its own: only this command does.\n\n  gdsuite update --check   say whether a newer release is out, and change nothing"
    )]
    Update(UpdateArgs),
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
        about = "Run the configured [check] steps in order, stopping at the first failure by default"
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
        about = "Show the types gdanalyzer infers for a script's untyped declarations, and write them",
        long_about = "Show the types gdanalyzer infers for a script's untyped declarations, and write them.

`gdsuite types player.gd` lists each declaration written without a type (or with `:=`) and the type inferred for it. `--add 12` writes the type of the declaration on line 12 (`--name` picks one when the line has several), `--all` every type it can write. A type is written only when the script stays free of errors with it; other scripts are not checked again.

`--source FILE` reads the script's text from FILE, such as an editor's unsaved text, and prints the result instead of writing the script."
    )]
    Types(TypesArgs),
    #[command(
        about = "List what moving the project to a later Godot version breaks",
        long_about = "List what moving the project to a later Godot version breaks, without that Godot.

Each script is checked twice by gdanalyzer: as the Godot version the project is made with (`config/features` in project.godot), and as `--to` (the latest gdanalyzer follows by default). What only `--to` reports is listed, with Godot's messages: classes, methods and arguments removed or changed in the engine API, new errors and new warnings. Deprecated API that still works is not reported. Fails when moving adds an error."
    )]
    GodotUpgrade(GodotUpgradeArgs),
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
pub struct GodotUpgradeArgs {
    /// The Godot version to move to, such as 4.8. Defaults to the latest
    /// gdanalyzer follows
    #[arg(long, value_name = "VERSION")]
    pub to: Option<String>,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct TypesArgs {
    /// The script: a path, or a res:// path
    pub script: String,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
    /// Write the type of the declaration on this line
    #[arg(long, value_name = "LINE", conflicts_with = "all")]
    pub add: Option<i32>,
    /// With --add, the declaration's name, when the line has several
    #[arg(long, requires = "add")]
    pub name: Option<String>,
    /// Write every variable's and parameter's type that can be written
    #[arg(long)]
    pub all: bool,
    /// Read the script's text from this file, and print the result
    /// instead of writing the script
    #[arg(long, value_name = "FILE")]
    pub source: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct RenameArgs {
    /// The script: a path, or a res:// path
    pub script: String,
    /// Where the name is: LINE:COLUMN, from 1, as editors show them
    pub at: String,
    /// The new name
    pub new_name: String,
    /// List the places without writing them
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct ReferencesArgs {
    /// The script: a path, or a res:// path
    pub script: String,
    /// Where the name is: LINE:COLUMN, from 1, as editors show them
    pub at: String,
    /// Read the script's text from this file instead, such as an editor's
    /// unsaved text
    #[arg(long)]
    pub source: Option<String>,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct SceneArgs {
    #[command(subcommand)]
    pub action: SceneAction,
}

#[derive(Debug, Subcommand)]
pub enum SceneAction {
    /// List a scene's nodes with their scripts (written in the scene, or in
    /// the one they come from), the exported variables it sets, and its
    /// connections with where each signal and method is declared
    Inspect(SceneInspectArgs),
}

#[derive(Debug, Args)]
pub struct SceneInspectArgs {
    /// The .tscn file: a path, or a res:// path
    pub scene: String,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct ImpactArgs {
    /// The changed files. By default, those Git says changed
    #[arg(value_name = "FILES", conflicts_with = "since")]
    pub files: Vec<String>,
    /// What changed since the branch left this commit or branch, such as
    /// origin/main, committed or not
    #[arg(long, value_name = "REV")]
    pub since: Option<String>,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct PlanArgs {
    #[command(subcommand)]
    pub action: PlanAction,
    /// Save the plan in this file
    #[arg(long, value_name = "FILE", global = true)]
    pub out: Option<PathBuf>,
    /// Print the plan as text or JSON
    #[arg(long, value_parser = ["json", "text"], global = true)]
    pub report: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum PlanAction {
    /// Rename a variable, constant, function or signal, as `gdsuite rename`
    Rename(PlanRenameArgs),
    /// Write the types gdanalyzer infers, in every script or those named. A
    /// script whose types would break another is left as it is
    Types(PlanTypesArgs),
}

#[derive(Debug, Args)]
pub struct PlanRenameArgs {
    /// The script: a path, or a res:// path
    pub script: String,
    /// Where the name is: LINE:COLUMN, from 1, as editors show them
    pub at: String,
    /// The new name
    pub new_name: String,
}

#[derive(Debug, Args)]
pub struct PlanTypesArgs {
    /// The scripts: paths, or res:// paths
    pub scripts: Vec<String>,
    /// The scripts Git says changed since the last commit
    #[arg(long, conflicts_with = "scripts")]
    pub changed: bool,
}

#[derive(Debug, Args)]
pub struct ApplyArgs {
    /// The plan, as `gdsuite plan --out` saved it
    pub plan: PathBuf,
    #[arg(long, value_parser = ["json", "text"])]
    pub report: Option<String>,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    #[command(flatten)]
    pub output: OutputArgs,
    #[command(flatten)]
    pub godot: GodotArgs,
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
    /// Options and paths for the tool behind this command (see below)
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
    #[command(flatten)]
    pub godot: GodotArgs,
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
    #[command(flatten)]
    pub godot: GodotArgs,
}

#[derive(Debug, Clone, Args)]
pub struct UpdateArgs {
    /// Switch channels. Defaults to the installed channel.
    #[arg(long, value_enum)]
    pub channel: Option<crate::self_update::Channel>,
    /// Say whether a newer release is out, and change nothing.
    #[arg(long)]
    pub check: bool,
    /// Don't run `gdsuite setup` in the project afterwards.
    #[arg(long)]
    pub no_setup: bool,
    #[command(flatten)]
    pub output: OutputArgs,
    #[command(flatten)]
    pub godot: GodotArgs,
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
    /// Options and paths for the tool behind this command (see below)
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
    /// Options and paths for the tool behind this command (see below)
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
    #[command(flatten)]
    pub godot: GodotArgs,
    /// Options and paths for the tool behind this command (see below)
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
    /// Options and paths for the tool behind this command (see below)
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
    #[command(flatten)]
    pub godot: GodotArgs,
    /// Continue after failures and report all configured steps in order.
    /// The command still fails if any step fails.
    #[arg(long)]
    pub all: bool,
    /// Fix what can be fixed first: lint problems with a safe fix, then
    /// formatting. Only for the steps the check runs.
    #[arg(long)]
    pub fix: bool,
    /// Limit configured steps to changed and new files in Git. Compile also
    /// checks files that use them. Affected tests run only if check.steps
    /// includes "test". Code health is skipped. Use --fix to write changes.
    #[arg(long)]
    pub changed: bool,
    /// What fails every step, whatever gdsuite.toml says: `warning` also
    /// fails on warnings and unformatted scripts, but those in the baseline.
    #[arg(long, value_name = "LEVEL", value_parser = ["never", "error", "warning"])]
    pub fail_on: Option<String>,
    /// Save what the steps find now, but compile errors and failed tests,
    /// to gdsuite-baseline.json: from then on, only new problems fail.
    #[arg(long, conflicts_with = "changed")]
    pub update_baseline: bool,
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
    let args = own_options_first(&command, args);
    let mut matches = command.get_matches_from(args);
    Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|error| error.exit())
}

/// The command line with gdsuite's own options moved before the tool's, for
/// the commands that pass options on to a tool: everything after the first
/// option gdsuite doesn't know goes to the tool, so `gdsuite lint --fix
/// --report json` would give `--report` to gdtidy. After a `--`, everything
/// is the tool's.
fn own_options_first(command: &clap::Command, args: Vec<OsString>) -> Vec<OsString> {
    // gdsuite's options and whether each takes a value: the global ones, then
    // the command's.
    let options = |command: &clap::Command| -> Vec<(String, bool)> {
        command
            .get_arguments()
            .filter_map(|arg| {
                let takes_value = arg.get_action().takes_values();
                Some((format!("--{}", arg.get_long()?), takes_value))
            })
            .collect()
    };
    let global = options(command);
    let takes_value = |known: &[(String, bool)], arg: &OsString| {
        let arg = arg.to_str()?;
        let name = arg.split_once('=').map_or(arg, |(name, _)| name);
        let (_, value) = known.iter().find(|(known, _)| known == name)?;
        Some(*value && !arg.contains('='))
    };
    // The command: the first argument that is not an option or its value.
    let mut at = 1;
    while at < args.len() {
        match takes_value(&global, &args[at]) {
            Some(value) => at += if value { 2 } else { 1 },
            None => break,
        }
    }
    let Some(name) = args.get(at).and_then(|arg| arg.to_str()) else {
        return args;
    };
    if !FORWARDING.iter().any(|(forwarding, _)| *forwarding == name) {
        return args;
    }
    let Some(sub) = command.find_subcommand(name) else {
        return args;
    };
    let known: Vec<_> = global.into_iter().chain(options(sub)).collect();
    let (head, rest) = args.split_at(at + 1);
    let (mut own, mut tool) = (Vec::new(), Vec::new());
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            tool.push(arg.clone());
            tool.extend(rest.cloned());
            break;
        }
        match takes_value(&known, arg) {
            Some(value) => {
                own.push(arg.clone());
                if value && let Some(value) = rest.next() {
                    own.push(value.clone());
                }
            }
            None => tool.push(arg.clone()),
        }
    }
    head.iter().cloned().chain(own).chain(tool).collect()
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

    fn reordered(args: &[&str]) -> Vec<String> {
        let args = std::iter::once("gdsuite")
            .chain(args.iter().copied())
            .map(OsString::from)
            .collect();
        own_options_first(&Cli::command(), args)
            .into_iter()
            .skip(1)
            .map(|arg| arg.into_string().unwrap())
            .collect()
    }

    #[test]
    fn gdsuite_options_count_anywhere_on_the_line() {
        assert_eq!(
            reordered(&["lint", "--fix", "--report", "json", "src"]),
            ["lint", "--report", "json", "--fix", "src"]
        );
        assert_eq!(
            reordered(&[
                "test",
                "--filter",
                "combat",
                "--godot-exe=/g",
                "--report=json"
            ]),
            [
                "test",
                "--godot-exe=/g",
                "--report=json",
                "--filter",
                "combat"
            ]
        );
        assert_eq!(
            reordered(&["compile", "--fast", "--project-root", "game"]),
            ["compile", "--project-root", "game", "--fast"]
        );
        assert_eq!(
            reordered(&[
                "--project-root",
                "game",
                "fmt",
                "--check",
                "--input",
                "a.gd"
            ]),
            [
                "--project-root",
                "game",
                "fmt",
                "--input",
                "a.gd",
                "--check"
            ]
        );
        let args = ["gdsuite", "lint", "--fix", "--report", "json"].map(OsString::from);
        let cli = Cli::try_parse_from(own_options_first(&Cli::command(), args.to_vec())).unwrap();
        let Commands::Lint(lint) = cli.command else {
            panic!("not lint")
        };
        assert_eq!(lint.report.as_deref(), Some("json"));
        assert_eq!(lint.args, ["--fix"]);
    }

    #[test]
    fn after_a_double_dash_everything_is_the_tool_s() {
        assert_eq!(
            reordered(&["lint", "--fix", "--", "--report", "json"]),
            ["lint", "--fix", "--", "--report", "json"]
        );
    }

    #[test]
    fn other_commands_are_left_as_they_are() {
        assert_eq!(
            reordered(&["config", "set", "lint.disable", "--report"]),
            ["config", "set", "lint.disable", "--report"]
        );
    }

    #[test]
    fn only_the_commands_that_run_godot_take_godot_exe() {
        for command in ["fmt", "lint", "health", "config", "report", "typing"] {
            let parsed = Cli::try_parse_from(["gdsuite", command, "--godot-exe", "/g"]);
            if let Ok(cli) = parsed {
                assert!(cli.godot_exe().is_none(), "{command} took --godot-exe");
            }
        }
        for command in [
            "init", "setup", "update", "doctor", "compile", "test", "check",
        ] {
            let cli = Cli::try_parse_from(["gdsuite", command, "--godot-exe", "/g"]).unwrap();
            assert_eq!(
                cli.godot_exe(),
                Some(std::path::Path::new("/g")),
                "{command}"
            );
        }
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
