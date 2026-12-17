use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{
    cli::{
        ApplyArgs, CheckArgs, Commands, DependentsArgs, DoctorArgs, FmtArgs, ForwardReportArgs,
        GodotArgs, GodotUpgradeArgs, HealthArgs, HookAction, HookArgs, ImpactArgs, InitArgs,
        LintArgs, MigrateArgs, OutputModeArg, PlanAction, PlanArgs, ReferencesArgs, RenameArgs,
        ReportArgs, SceneAction, SceneArgs, SetupArgs, TypesArgs, TypingArgs, UnusedArgs,
        UpdateArgs,
    },
    config::{CheckStep, CompatibilityVerdict, GdsuiteConfig, HealthFailOn, Manifest},
    config_command, editor_addon, health, hook,
    output::{CommandScope, OutputContext, OutputMode},
    process, self_update,
    tool_pins::{self, PinChange},
    tooling::{self, ProjectContext},
};

pub const EXIT_USAGE_ERROR: u8 = 2;
pub const EXIT_SETUP_ERROR: u8 = 10;
pub const EXIT_TOOLCHAIN_ERROR: u8 = 11;
pub const EXIT_VALIDATION_ERROR: u8 = 12;
pub const EXIT_INTERNAL_ERROR: u8 = 70;

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct CommandError {
    pub code: u8,
    pub message: String,
}

const EDITOR_ADDON_INSTALLED: &str = "installed the GDSuite editor addon in addons/gdsuite; turn it on in Project > Project Settings > Plugins";

/// `--godot-exe`, for the commands that find Godot themselves.
static CLI_GODOT: OnceLock<PathBuf> = OnceLock::new();

pub fn run() -> Result<()> {
    let cli = crate::cli::parse();
    if let Some(godot) = cli.godot_exe() {
        let _ = CLI_GODOT.set(godot.to_path_buf());
    }
    let root = fs::canonicalize(&cli.project_root)
        .with_context(|| format!("invalid project root {}", cli.project_root.display()))?;
    let context = ProjectContext::new(process::normalize_windows_path(&root));
    tooling::load_dotenv_if_present(&context)?;

    let cli_godot = cli.godot_exe().map(Path::to_path_buf);
    let cli_godot = cli_godot.as_deref();
    match cli.command {
        Commands::Init(args) => init(&context, cli_godot, args),
        Commands::Migrate(args) => migrate(&context, args),
        Commands::Rename(args) => rename(&context, args),
        Commands::References(args) => references(&context, args),
        Commands::Scene(args) => scene(&context, args),
        Commands::Impact(args) => impact(&context, args),
        Commands::Plan(args) => plan(&context, args),
        Commands::Apply(args) => apply(&context, args),
        Commands::Setup(args) => setup(&context, cli_godot, args),
        Commands::Update(args) => update(&context, args),
        Commands::Doctor(args) => doctor(&context, cli_godot, args),
        Commands::Fmt(args) => fmt(&context, args),
        Commands::Lint(args) => lint(&context, args),
        Commands::Compile(args) => compile(&context, args),
        Commands::Test(args) => test(&context, args),
        Commands::Health(args) => run_health(&context, args),
        Commands::Check(args) => check(&context, args),
        Commands::Dependents(args) => dependents(&context, args),
        Commands::Report(args) => report(&context, args),
        Commands::Config(args) => config_command::run(&context, args.action),
        Commands::Hook(args) => run_hook(&context, args),
        Commands::Lsp => lsp(),
        Commands::Unused(args) => unused(&context, args),
        Commands::Signals(args) => signals(&context, args),
        Commands::Typing(args) => typing(&context, args),
        Commands::Types(args) => types(&context, args),
        Commands::GodotUpgrade(args) => godot_upgrade(&context, args),
    }
}

fn init(context: &ProjectContext, cli_godot: Option<&Path>, args: InitArgs) -> Result<()> {
    let output = OutputContext::new(resolve_output_mode(args.output.output), CommandScope::Init);
    setup_impl(
        context,
        cli_godot,
        SetupArgs {
            output: args.output,
            godot: args.godot,
            sync_product_configs: false,
        },
        &output,
    )?;
    if args.hook {
        output.step("installing the Git pre-commit hook");
        let installed = hook::install(context, &hook::Options::default())
            .map_err(|error| command_error(EXIT_SETUP_ERROR, format!("{error:#}")))?;
        output.step(installed.message());
    }
    finish_mutating_command(&output, "initialization complete");
    Ok(())
}

fn run_hook(context: &ProjectContext, args: HookArgs) -> Result<()> {
    let output = OutputContext::new(OutputMode::Pretty, CommandScope::Hook);
    match args.action {
        HookAction::Install(install) => {
            let options = hook::Options {
                staged: install.staged,
                check_only: install.check_only,
                force: install.force,
            };
            let installed = hook::install(context, &options)
                .map_err(|error| command_error(EXIT_SETUP_ERROR, format!("{error:#}")))?;
            output.ok(installed.message());
        }
        HookAction::Uninstall => {
            let uninstalled = hook::uninstall(context)
                .map_err(|error| command_error(EXIT_SETUP_ERROR, format!("{error:#}")))?;
            output.ok(uninstalled.message());
        }
        HookAction::Run(run) => hook_run(context, run.check_only)?,
    }
    Ok(())
}

/// `gdsuite hook run`: what the pre-commit hook runs. Everything goes to
/// standard error, where Git shows a hook's output.
fn hook_run(context: &ProjectContext, check_only: bool) -> Result<()> {
    let toolchain = load_toolchain_or_error(context)?;
    let report = hook::run(context, &toolchain.gdtidy, check_only)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, format!("{error:#}")))?;
    let plural =
        |count: usize, noun: &str| format!("{count} {noun}{}", if count == 1 { "" } else { "s" });
    if !report.fixed.is_empty() {
        eprintln!(
            "gdsuite: fixed and formatted {}, and staged {} again: {}",
            plural(report.fixed.len(), "script"),
            if report.fixed.len() == 1 {
                "it"
            } else {
                "them"
            },
            report.fixed.join(", ")
        );
    }
    for note in &report.notes {
        eprintln!("gdsuite: not checked: {note}");
    }
    if report.problems.is_empty() {
        let checked = report.checked - report.notes.len();
        if checked > 0 {
            eprintln!(
                "gdsuite: {} formatted and linted",
                plural(checked, "staged script")
            );
        }
        return Ok(());
    }
    for problem in &report.problems {
        eprintln!("{problem}");
    }
    eprintln!();
    let count = report.problems.len();
    let fix_them = if count == 1 {
        " Fix it, stage the change, and commit again."
    } else {
        " Fix them, stage the changes, and commit again."
    };
    let mut hint = format!(
        "The commit was stopped: {} in the staged scripts.",
        plural(count, "problem")
    );
    if report.fixable {
        hint += if check_only {
            " Run `gdsuite check --fix`, stage the changes, and commit again."
        } else if !report.not_fixed.is_empty() {
            " Some scripts have changes that are not staged, so they were not fixed: stage them, or run `gdsuite check --fix` and stage what it changes, then commit again."
        } else {
            fix_them
        };
    } else {
        hint += fix_them;
    }
    hint += " `git commit --no-verify` commits without the check.";
    Err(command_error(EXIT_VALIDATION_ERROR, hint))
}

/// `gdsuite migrate gut test/`: `gdtest migrate gut test/`.
fn migrate(context: &ProjectContext, args: MigrateArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let toolchain = load_toolchain_or_error(context)?;
    let mut forwarded = vec!["migrate".to_string(), args.from.name().to_string()];
    if args.paths.is_empty() {
        forwarded.push(config.commands.default_test_target.clone());
    } else {
        forwarded.extend(args.paths);
    }
    if let Some(out) = args.out {
        forwarded.push("--out".to_string());
        forwarded.push(out.display().to_string());
    }
    process::run_checked_streaming(&toolchain.gdtest, &forwarded, &context.root)
        .map_err(forwarded_error)
}

fn setup(context: &ProjectContext, cli_godot: Option<&Path>, args: SetupArgs) -> Result<()> {
    let output = OutputContext::new(resolve_output_mode(args.output.output), CommandScope::Setup);
    setup_impl(context, cli_godot, args, &output)?;
    finish_mutating_command(&output, "setup complete");
    Ok(())
}

/// `gdsuite update`: the latest release in place of this gdsuite, then
/// `gdsuite setup` with it in the project.
fn update(context: &ProjectContext, args: UpdateArgs) -> Result<()> {
    let output = OutputContext::new(
        resolve_output_mode(args.output.output),
        CommandScope::Update,
    );
    let current = env!("CARGO_PKG_VERSION");
    let fail = |error: anyhow::Error| command_error(EXIT_SETUP_ERROR, format!("{error:#}"));
    let work = tempfile_dir().map_err(fail)?;
    let installed = self_update::Channel::installed(current);
    let channel = args.channel.unwrap_or(installed);
    let release = self_update::latest(work.path(), channel).map_err(fail)?;
    if !channel.should_install(current, &release.version) {
        output.info(format!("gdsuite {current} is the latest release"));
        return Ok(());
    }
    if args.check {
        output.info(format!(
            "gdsuite {} is available (this is {current}): `gdsuite update --channel {}` installs it",
            release.version, channel.name()
        ));
        return Ok(());
    }
    let exe = std::env::current_exe()
        .and_then(fs::canonicalize)
        .context("can't tell where this gdsuite is")
        .map_err(fail)?;
    let to = self_update::destination(&exe, current, &release.version).map_err(fail)?;
    output.step(format!("downloading gdsuite {}", release.version));
    self_update::install(&release, work.path(), &to).map_err(fail)?;
    output.step(format!(
        "updated gdsuite {current} to {} in {}",
        release.version,
        to.display()
    ));
    if args.no_setup || !context.config_path.exists() {
        return Ok(());
    }
    output.step("setting the project up with the new gdsuite");
    let mut setup = std::process::Command::new(&to);
    if channel != installed {
        setup.env("GDSUITE_SWITCH_FROM", current);
    }
    setup.arg("--project-root").arg(&context.root).arg("setup");
    if let Some(godot) = args.godot.godot_exe.as_ref() {
        setup.arg("--godot-exe").arg(godot);
    }
    let status = setup
        .status()
        .context("failed to run the new gdsuite")
        .map_err(fail)?;
    if !status.success() {
        return Err(command_error(
            EXIT_SETUP_ERROR,
            "gdsuite setup failed with the new gdsuite".into(),
        ));
    }
    Ok(())
}

/// A folder of its own for a download, removed when dropped.
struct WorkDir(PathBuf);

impl WorkDir {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tempfile_dir() -> Result<WorkDir> {
    let path = std::env::temp_dir().join(format!("gdsuite-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).with_context(|| format!("failed to create {}", path.display()))?;
    Ok(WorkDir(path))
}

/// Removes the pins of gdsuite's own tools that gdsuite 0.4 and earlier
/// wrote in `[tools]`: the tools are built into gdsuite now.
fn unpin_old_tools(context: &ProjectContext, output: &OutputContext) -> Result<()> {
    let Ok(text) = fs::read_to_string(&context.config_path) else {
        return Ok(());
    };
    let release = tooling::release_manifest();
    let (updated, changes) = tool_pins::refresh_tool_pins(&text, release);
    for change in &changes {
        match change {
            PinChange::Unpinned { tool, from } => {
                let built_in = release
                    .tool(tool)
                    .map(|entry| entry.version().to_string())
                    .unwrap_or_default();
                output.step(format!(
                    "{tool}: removed {from}; it now runs the {tool} built into gdsuite ({built_in})"
                ));
            }
            PinChange::Kept { tool, source } => {
                output.info(format!(
                    "{tool}: kept {source}, which gdsuite does not manage"
                ));
            }
        }
    }
    if updated != text {
        fs::write(&context.config_path, updated)
            .with_context(|| format!("failed to write {}", context.config_path.display()))?;
    }
    Ok(())
}

fn setup_impl(
    context: &ProjectContext,
    cli_godot: Option<&Path>,
    args: SetupArgs,
    output: &OutputContext,
) -> Result<()> {
    output.step("resolving project setup");
    unpin_old_tools(context, output)?;
    context.ensure_dirs()?;
    output.step("resolving Godot executable");
    let existing = if context.config_path.exists() {
        Some(tooling::load_config(context)?)
    } else {
        None
    };
    let godot_path = tooling::resolve_godot(context, cli_godot, existing.as_ref())?;

    // This file is meant to be committed, so a machine's Godot path stays out of it.
    // The manifest in .gdsuite/ remembers it instead.
    output.step("writing gdsuite config");
    GdsuiteConfig::write_if_missing(&context.config_path, None)?;
    tooling::ensure_gitignored(context)?;
    tooling::ensure_marked_generated(context)?;
    let config = tooling::load_config(context)?;
    if args.sync_product_configs {
        output.warn(
            "`--sync-product-configs` is deprecated and has no effect; gdsuite no longer manages gdtest.toml or gdhealth.toml",
        );
    }
    output.step("installing local toolchain");
    let install = tooling::install_toolchain(context, &config, &godot_path)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, error.to_string()))?;
    output.step("saving tool manifest");
    tooling::save_manifest(context, &install.manifest)?;
    output.step("installing the gdtest addon");
    let addon_report = tooling::install_gdtest_addons(context, &config)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, error.to_string()))?;
    if let Some(upgrade) = &addon_report.upgrade {
        let backup = if upgrade.replaced.is_empty() {
            String::new()
        } else {
            format!(
                "; the {} replaced file(s) are backed up in {}",
                upgrade.replaced.len(),
                upgrade.backup_dir.display()
            )
        };
        output.warn(format!(
            "upgraded the gdtest addon from harness {} to {}{backup}",
            upgrade.from_version, upgrade.to_version
        ));
    }
    for skipped in &addon_report.skipped_modified {
        output.warn(format!(
            "gdtest addon install skipped modified file {}",
            skipped.display()
        ));
    }
    let had_editor_addon = editor_addon::is_installed(&context.root);
    let installed = editor_addon::install(&context.root)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, error.to_string()))?;
    if !had_editor_addon {
        output.step(EDITOR_ADDON_INSTALLED);
    } else if installed.written > 0 || installed.removed > 0 {
        output.step("updated the GDSuite editor addon in addons/gdsuite");
    }
    for kept in &installed.kept {
        output.warn(kept.message());
    }
    if let Some(message) = installed.newer_message() {
        output.warn(message);
    }
    match old_editor_addon_note(context)? {
        Some((note, true)) => output.warn(note),
        Some((note, false)) => output.step(note),
        None => {}
    }
    output.step("refreshing Godot class cache");
    tooling::ensure_gdtest_class_cache(context, &config, &godot_path, &addon_report)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, error.to_string()))?;
    output.step("verifying installed tools");
    let toolchain = tooling::resolve_toolchain(context, Some(&install.manifest))
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    tooling::verify_toolchain(context, &toolchain)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    if let Some(conversion) = tooling::convert_tool_configs(context, &toolchain.gdtidy)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, error.to_string()))?
    {
        output.step(format!(
            "converted {} into {}",
            conversion.files.join(" and "),
            conversion.target
        ));
        for note in conversion.notes {
            output.info(format!("gdtidy migrate: {note}"));
        }
    }
    output.step("recording installation state");
    let installation =
        tooling::probe_installation_state(context, &config, &install.manifest, &install.requested)
            .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    tooling::save_installation_state(context, &installation)
        .map_err(|error| command_error(EXIT_INTERNAL_ERROR, error.to_string()))?;
    let compatibility = tooling::compatibility_report(&installation);
    for tool in [
        &compatibility.gdtest,
        &compatibility.gdhealth,
        &compatibility.gdcompile,
        &compatibility.gdtidy,
    ] {
        if tool.verdict == CompatibilityVerdict::Warning {
            output.warn(&tool.reason);
        }
    }
    if tooling::report_status(&compatibility) == CompatibilityVerdict::Error {
        let errors = [
            &compatibility.gdtest,
            &compatibility.gdhealth,
            &compatibility.gdcompile,
            &compatibility.gdtidy,
        ]
        .into_iter()
        .filter(|tool| tool.verdict == CompatibilityVerdict::Error)
        .map(|tool| tool.reason.clone())
        .collect::<Vec<_>>();
        if output.mode() != OutputMode::Json {
            output.status("error");
        }
        return Err(command_error(EXIT_TOOLCHAIN_ERROR, errors.join("; ")));
    }
    Ok(())
}

fn doctor(context: &ProjectContext, cli_godot: Option<&Path>, args: DoctorArgs) -> Result<()> {
    let output = OutputContext::new(
        resolve_output_mode(args.output.output),
        CommandScope::Doctor,
    );
    let config = load_runtime_config(context)?;
    let manifest = if context.manifest_path.exists() {
        tooling::load_manifest(context).ok()
    } else if tooling::all_bundled(&config) {
        // Never set up, and nothing to install: the tools are built in.
        let toolchain = tooling::bundled_toolchain(context, cli_godot, &config);
        Some(Manifest {
            godot_exe: None,
            gdtidy: Some(toolchain.gdtidy),
            gdtest: Some(toolchain.gdtest),
            gdhealth: Some(toolchain.gdhealth),
            gdcompile: Some(toolchain.gdcompile),
        })
    } else {
        None
    };

    let mut missing: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    let mut tool_reports = BTreeMap::new();

    let godot = match tooling::resolve_godot(context, cli_godot, Some(&config)) {
        Ok(path) => {
            let version = probe_version(&path, &["--version"]);
            DoctorToolReport::ok(Some(path), version)
        }
        Err(_) => {
            missing.push("godot".to_string());
            DoctorToolReport::error(
                None,
                None,
                "not found; install Godot and add to PATH, or set GODOT_EXE, or set project.godot_exe in gdsuite.toml",
            )
        }
    };
    tool_reports.insert("godot".to_string(), godot);

    let gdtidy = manifest
        .as_ref()
        .and_then(|m| m.gdtidy.clone())
        .or_else(|| tooling::find_binary(context, &["gdtidy"]));
    tool_reports.insert(
        "gdtidy".to_string(),
        match gdtidy {
            Some(path) => {
                DoctorToolReport::ok(Some(path.clone()), probe_version(&path, &["--version"]))
            }
            None => {
                missing.push("gdtidy".to_string());
                DoctorToolReport::error(
                    None,
                    None,
                    "not found; run `gdsuite setup` to install the toolchain",
                )
            }
        },
    );

    let gdtest = manifest
        .as_ref()
        .and_then(|m| m.gdtest.clone())
        .or_else(|| tooling::find_binary(context, &["gdtest"]));
    tool_reports.insert(
        "gdtest".to_string(),
        match gdtest {
            Some(path) => {
                DoctorToolReport::ok(Some(path.clone()), probe_version(&path, &["--version"]))
            }
            None => {
                missing.push("gdtest".to_string());
                DoctorToolReport::error(
                    None,
                    None,
                    "not found; run `gdsuite setup` to install the toolchain",
                )
            }
        },
    );

    let gdhealth = manifest
        .as_ref()
        .and_then(|m| m.gdhealth.clone())
        .or_else(|| tooling::find_binary(context, &["gdhealth"]));
    tool_reports.insert(
        "gdhealth".to_string(),
        match gdhealth {
            Some(path) => {
                DoctorToolReport::ok(Some(path.clone()), probe_version(&path, &["--version"]))
            }
            None => {
                missing.push("gdhealth".to_string());
                DoctorToolReport::error(
                    None,
                    None,
                    "not found; run `gdsuite setup` to install the toolchain",
                )
            }
        },
    );

    let gdcompile = manifest
        .as_ref()
        .and_then(|m| m.gdcompile.clone())
        .or_else(|| tooling::find_binary(context, &["gdcompile"]));
    tool_reports.insert(
        "gdcompile".to_string(),
        match gdcompile {
            Some(path) => {
                DoctorToolReport::ok(Some(path.clone()), probe_version(&path, &["--version"]))
            }
            None => {
                missing.push("gdcompile".to_string());
                DoctorToolReport::error(
                    None,
                    None,
                    "not found; run `gdsuite setup` to install the toolchain",
                )
            }
        },
    );

    let mut status = if missing.is_empty() {
        CompatibilityVerdict::Ok
    } else {
        CompatibilityVerdict::Error
    };

    if context.versions_path.exists() && !context.installation_path.exists() {
        warnings.push(format!(
            "legacy state file {} is stale; run `gdsuite setup` to regenerate installation.json",
            context.versions_path.display()
        ));
        if status == CompatibilityVerdict::Ok {
            status = CompatibilityVerdict::Warning;
        }
    }

    let mut compatibility_reports = BTreeMap::new();
    if let Some(manifest) = manifest.as_ref()
        && missing.is_empty()
    {
        let requested = tooling::install_plan(&config);
        if let Ok(installation) =
            tooling::probe_installation_state(context, &config, manifest, &requested)
        {
            let compatibility = tooling::compatibility_report(&installation);
            compatibility_reports.insert(
                "gdtest".to_string(),
                DoctorCompatibilityReport::from_tool(&compatibility.gdtest),
            );
            compatibility_reports.insert(
                "gdhealth".to_string(),
                DoctorCompatibilityReport::from_tool(&compatibility.gdhealth),
            );
            compatibility_reports.insert(
                "gdcompile".to_string(),
                DoctorCompatibilityReport::from_tool(&compatibility.gdcompile),
            );
            compatibility_reports.insert(
                "gdtidy".to_string(),
                DoctorCompatibilityReport::from_tool(&compatibility.gdtidy),
            );
            status = match (status, tooling::report_status(&compatibility)) {
                (CompatibilityVerdict::Error, _) | (_, CompatibilityVerdict::Error) => {
                    CompatibilityVerdict::Error
                }
                (CompatibilityVerdict::Warning, _) | (_, CompatibilityVerdict::Warning) => {
                    CompatibilityVerdict::Warning
                }
                _ => CompatibilityVerdict::Ok,
            };
        }
    }

    for drift in tooling::installed_drift(context, &config) {
        warnings.push(drift.message());
        if status == CompatibilityVerdict::Ok {
            status = CompatibilityVerdict::Warning;
        }
    }
    // Changing this version's addon is the project's choice. A changed file
    // that stayed behind when the rest was updated can break the addon.
    if let Some(version) = editor_addon::newer_project_addon(&context.root) {
        let installed = editor_addon::Installed {
            newer: Some(version),
            ..Default::default()
        };
        warnings.extend(installed.newer_message());
        if status == CompatibilityVerdict::Ok {
            status = CompatibilityVerdict::Warning;
        }
    } else if editor_addon::is_installed(&context.root) {
        for kept in editor_addon::changed_files(&context.root)? {
            if kept.other_version {
                warnings.push(kept.message());
                if status == CompatibilityVerdict::Ok {
                    status = CompatibilityVerdict::Warning;
                }
            }
        }
    }
    // A pin is the project's choice, so it is mentioned without changing the status.
    for (tool, pinned, tested) in tooling::outdated_pins(&config) {
        warnings.push(format!(
            "{tool} is pinned to {pinned} in gdsuite.toml, and this gdsuite was tested with {tested}; run `gdsuite setup` to follow gdsuite"
        ));
    }

    let report = DoctorReport {
        channel: self_update::Channel::installed(env!("CARGO_PKG_VERSION")).name(),
        command: "doctor".to_string(),
        status: verdict_label(&status).to_string(),
        paths: DoctorPaths::from_context(context),
        settings: tooling::settings_sources(context)
            .into_iter()
            .map(|(name, source)| (name.to_string(), source))
            .collect(),
        tools: tool_reports,
        compatibility: compatibility_reports,
        warnings,
        summary: doctor_summary(&status),
    };

    match output.mode() {
        OutputMode::Pretty => render_doctor_pretty(&output, &report),
        OutputMode::Plain => render_doctor_plain(&output, &report),
        OutputMode::Json => println!("{}", ascii_json(serde_json::to_string_pretty(&report)?)),
    }

    match status {
        CompatibilityVerdict::Ok | CompatibilityVerdict::Warning => Ok(()),
        CompatibilityVerdict::Error => Err(command_error(
            EXIT_TOOLCHAIN_ERROR,
            if missing.is_empty() {
                "toolchain compatibility check failed".to_string()
            } else if missing == ["godot"] {
                // setup can't install Godot: say how to point gdsuite at it.
                "Godot not found; install Godot and add it to PATH, set GODOT_EXE, or pass --godot-exe"
                    .to_string()
            } else {
                format!(
                    "missing tools: {}; run `gdsuite setup` to install the local toolchain",
                    missing.join(", ")
                )
            },
        )),
    }
}

fn resolve_output_mode(mode: OutputModeArg) -> OutputMode {
    match mode {
        OutputModeArg::Pretty => OutputMode::Pretty,
        OutputModeArg::Plain => OutputMode::Plain,
        OutputModeArg::Json => OutputMode::Json,
    }
}

fn finish_mutating_command(output: &OutputContext, summary: &str) {
    match output.mode() {
        OutputMode::Pretty => output.ok(summary),
        OutputMode::Plain => {
            output.status("ok");
            output.summary(summary);
        }
        OutputMode::Json => {}
    }
}

fn fmt(context: &ProjectContext, args: FmtArgs) -> Result<()> {
    let toolchain = load_toolchain_or_error(context)?;
    if let Some(input) = args.input {
        return fmt_input(context, &toolchain, &input, args.args);
    }
    warn_unconverted_configs(context);
    let mut cmd_args = vec!["fmt".to_string()];
    cmd_args.extend(default_or_dot_or_append_target_for_flags(args.args));
    process::run_checked_streaming(&toolchain.gdtidy, &cmd_args, &context.root)
        .map_err(forwarded_error)?;
    Ok(())
}

/// The exit code of a command that ran a tool: the tools exit with 1 when
/// they find problems (files to format, failed tests), which is gdsuite's
/// validation error, and with another code when they could not run.
fn forwarded_error(error: anyhow::Error) -> anyhow::Error {
    let found_problems = error
        .downcast_ref::<process::ToolExit>()
        .is_some_and(|exit| exit.code == Some(1));
    let code = if found_problems {
        EXIT_VALIDATION_ERROR
    } else {
        EXIT_TOOLCHAIN_ERROR
    };
    command_error(code, error.to_string())
}

/// `gdsuite lsp`: the language server. Each project's tools are found as
/// gdsuite's commands find them, and tests run as `gdsuite test` does.
fn lsp() -> Result<()> {
    crate::lsp::serve(crate::lsp::Tools {
        gdtidy: Box::new(|root| {
            let context = ProjectContext::new(root.to_path_buf());
            Ok(load_toolchain_or_error(&context)?.gdtidy)
        }),
        run_tests: Box::new(|root, script| {
            let exe = std::env::current_exe().context("where gdsuite is")?;
            let args = [
                "--project-root".to_string(),
                root.to_string_lossy().into_owned(),
                "test".to_string(),
                "--".to_string(),
                script.to_string(),
            ];
            let output = process::run(&exe, &args, root)?;
            Ok((
                output.status.success(),
                format!("{}{}", output.stdout, output.stderr),
            ))
        }),
    })
}

/// `gdsuite typing`: the share of typed declarations.
fn typing(context: &ProjectContext, args: TypingArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let typing = crate::typing::project_typing(&context.root);
    if report_mode == "json" {
        println!("{}", ascii_json(serde_json::to_string_pretty(&typing)?));
    } else {
        let mut files: Vec<_> = typing
            .files
            .iter()
            .filter(|f| f.declarations > f.typed)
            .collect();
        if args.list {
            for file in &files {
                for untyped in &file.untyped {
                    let (line, what) = untyped.split_once(": ").unwrap_or(("0", untyped));
                    println!("{}:{line}: {what} has no type", file.file);
                }
            }
        } else {
            files.sort_by(|a, b| {
                a.percent()
                    .total_cmp(&b.percent())
                    .then(a.file.cmp(&b.file))
            });
            for file in files.iter().take(10) {
                println!(
                    "{:5.1}%  {}  ({} of {} typed)",
                    file.percent(),
                    file.file,
                    file.typed,
                    file.declarations
                );
            }
            if files.len() > 10 {
                println!(
                    "        ... and {} more scripts not fully typed (--list shows each declaration)",
                    files.len() - 10
                );
            }
        }
        println!(
            "Typed: {}% ({} of {} variables, parameters and returns){}",
            typing.percent,
            typing.typed,
            typing.declarations,
            if typing.can_add_type > 0 {
                format!(
                    "; {} more {} a type gdanalyzer can write (\"Add the type\" in gdsuite lsp)",
                    typing.can_add_type,
                    if typing.can_add_type == 1 {
                        "has"
                    } else {
                        "have"
                    }
                )
            } else {
                String::new()
            }
        );
    }
    if let Some(min) = args.min
        && typing.percent < min
    {
        return Err(command_error(
            EXIT_VALIDATION_ERROR,
            format!("{}% typed, under the {min}% asked for", typing.percent),
        ));
    }
    Ok(())
}

/// `gdsuite godot-upgrade`: what moving to a later Godot version breaks.
fn godot_upgrade(context: &ProjectContext, args: GodotUpgradeArgs) -> Result<()> {
    use gdanalyzer::engine::GodotVersion;
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let to = match args.to.as_deref() {
        None => GodotVersion::LATEST,
        Some(series) => GodotVersion::of_series(series).ok_or_else(|| {
            command_error(
                EXIT_VALIDATION_ERROR,
                format!("gdsuite knows Godot 4.6, 4.7 and 4.8, not {series}"),
            )
        })?,
    };
    let migration = crate::godot_upgrade::migrate(&context.root, to);
    if report_mode == "json" {
        println!("{}", ascii_json(serde_json::to_string_pretty(&migration)?));
    } else {
        for f in &migration.findings {
            println!(
                "{}:{}: {}[{}]: {}",
                f.file, f.line, f.severity, f.code, f.message
            );
        }
        if migration.from == migration.to {
            println!("The project is made with Godot {} already.", migration.to);
        } else {
            println!(
                "Moving from Godot {} to {}: {} new error(s), {} new warning(s) ({} scripts)",
                migration.from,
                migration.to,
                migration.errors,
                migration.warnings,
                migration.scripts
            );
        }
    }
    if migration.errors > 0 {
        return Err(command_error(
            EXIT_VALIDATION_ERROR,
            format!(
                "moving to Godot {} adds {} error(s)",
                migration.to, migration.errors
            ),
        ));
    }
    Ok(())
}

/// `gdsuite types`: the inferred types of a script's untyped declarations,
/// and writing them.
/// `gdsuite rename`: a symbol, wherever it is used.
/// The res:// path of `script` and the 0-based line and column of `at`
/// (`LINE:COLUMN`, from 1).
fn script_position(
    context: &ProjectContext,
    script: &str,
    at: &str,
) -> Result<(String, usize, usize)> {
    let res = crate::typing::res_path(&context.root, script).ok_or_else(|| {
        command_error(
            EXIT_VALIDATION_ERROR,
            format!("{script} is not a script of the project"),
        )
    })?;
    let (line, column) = at
        .split_once(':')
        .and_then(|(l, c)| Some((l.parse::<usize>().ok()?, c.parse::<usize>().ok()?)))
        .filter(|&(l, c)| l >= 1 && c >= 1)
        .ok_or_else(|| {
            command_error(
                EXIT_VALIDATION_ERROR,
                format!("{at} is not LINE:COLUMN (from 1)"),
            )
        })?;
    Ok((res, line - 1, column - 1))
}

/// Prints a report as JSON every console can show.
pub(crate) fn print_json(report: &impl Serialize) -> Result<()> {
    println!("{}", ascii_json(serde_json::to_string_pretty(report)?));
    Ok(())
}

fn scene(context: &ProjectContext, args: SceneArgs) -> Result<()> {
    let SceneAction::Inspect(args) = args.action;
    let config = load_runtime_config(context)?;
    let json = resolve_report_mode(&config, args.report.as_deref())? == "json";
    crate::scene::inspect(context, &args.scene, json)
}

fn impact(context: &ProjectContext, args: ImpactArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let json = resolve_report_mode(&config, args.report.as_deref())? == "json";
    let target = &config.commands.default_test_target;
    crate::impact::run(context, &args.files, args.since.as_deref(), target, json)
}

fn plan(context: &ProjectContext, args: PlanArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let json = resolve_report_mode(&config, args.report.as_deref())? == "json";
    let target = &config.commands.default_test_target;
    let plan = match args.action {
        PlanAction::Rename(args) => {
            let (res, line, column) = script_position(context, &args.script, &args.at)?;
            let source = fs::read_to_string(context.root.join(res.trim_start_matches("res://")))
                .map_err(|e| {
                    command_error(EXIT_VALIDATION_ERROR, format!("can't read {res}: {e}"))
                })?;
            let offset =
                crate::renaming::offset_at(&source, line, column, crate::renaming::characters)
                    .ok_or_else(|| {
                        command_error(
                            EXIT_VALIDATION_ERROR,
                            format!("{res} has no line {}", line + 1),
                        )
                    })?;
            crate::plan::rename(context, &res, offset, &args.new_name, target)?
        }
        PlanAction::Types(args) => {
            let scripts = if args.changed {
                changed_files(context)?
                    .scripts
                    .into_iter()
                    .map(|file| format!("res://{file}"))
                    .collect()
            } else if args.scripts.is_empty() {
                crate::typing::scripts(&context.root)
                    .iter()
                    .filter_map(|path| crate::typing::res_path(&context.root, path.to_str()?))
                    .collect()
            } else {
                let mut named = Vec::new();
                for script in &args.scripts {
                    let res = crate::typing::res_path(&context.root, script)
                        .filter(|res| {
                            res.ends_with(".gd")
                                && context
                                    .root
                                    .join(res.trim_start_matches("res://"))
                                    .is_file()
                        })
                        .ok_or_else(|| {
                            command_error(
                                EXIT_VALIDATION_ERROR,
                                format!("{script} is not a script of the project"),
                            )
                        })?;
                    named.push(res);
                }
                named
            };
            crate::plan::types(context, &scripts, target)?
        }
    };
    crate::plan::show(context, &plan, args.out.as_deref(), json)
}

fn apply(context: &ProjectContext, args: ApplyArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let json = resolve_report_mode(&config, args.report.as_deref())? == "json";
    crate::plan::apply(context, &args.plan, json)
}

fn references(context: &ProjectContext, args: ReferencesArgs) -> Result<()> {
    use crate::renaming;
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let (res, line, column) = script_position(context, &args.script, &args.at)?;
    let mut project = gdanalyzer::project::Project::open(&context.root);
    if let Some(source) = &args.source {
        let text = fs::read_to_string(source).map_err(|e| {
            command_error(EXIT_VALIDATION_ERROR, format!("can't read {source}: {e}"))
        })?;
        project.add_script(&res, &text);
    }
    let source = project
        .source(&res)
        .ok_or_else(|| command_error(EXIT_VALIDATION_ERROR, format!("can't read {res}")))?;
    let offset =
        renaming::offset_at(&source, line, column, renaming::characters).ok_or_else(|| {
            command_error(
                EXIT_VALIDATION_ERROR,
                format!("{res} has no line {}", line + 1),
            )
        })?;
    let found = gdanalyzer::rename::references(&project, &res, offset)
        .map_err(|error| command_error(EXIT_VALIDATION_ERROR, renaming::explain(&error)))?;
    let places: Vec<_> = found
        .places
        .iter()
        .map(|e| {
            let text = project.source(&e.path).unwrap_or_default();
            let (line, column) = renaming::position_of(&text, e.start, renaming::characters);
            let code = text
                .lines()
                .nth(line)
                .unwrap_or_default()
                .trim()
                .to_string();
            (
                e.path.trim_start_matches("res://").to_string(),
                line + 1,
                column + 1,
                code,
            )
        })
        .collect();
    if report_mode == "json" {
        let out = serde_json::json!({
            "name": found.name,
            "places": places.iter().map(|(file, line, column, code)| serde_json::json!({
                "file": file, "line": line, "column": column, "code": code,
            })).collect::<Vec<_>>(),
            "maybe": found.maybe.iter().map(|d| serde_json::json!({
                "file": d.path.trim_start_matches("res://"), "line": d.line, "reason": d.reason,
            })).collect::<Vec<_>>(),
        });
        println!("{}", ascii_json(serde_json::to_string_pretty(&out)?));
    } else {
        for (file, line, column, code) in &places {
            println!("{file}:{line}:{column}: {code}");
        }
        for d in &found.maybe {
            println!(
                "{}:{}: maybe: {}",
                d.path.trim_start_matches("res://"),
                d.line,
                d.reason
            );
        }
        let mut scripts: Vec<&str> = places.iter().map(|p| p.0.as_str()).collect();
        scripts.dedup();
        println!(
            "{}: {} place(s) in {} script(s){}",
            found.name,
            places.len(),
            scripts.len(),
            if found.maybe.is_empty() {
                String::new()
            } else {
                format!(", {} the analysis can't tell about", found.maybe.len())
            }
        );
    }
    Ok(())
}

fn rename(context: &ProjectContext, args: RenameArgs) -> Result<()> {
    use crate::renaming;
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let res = crate::typing::res_path(&context.root, &args.script).ok_or_else(|| {
        command_error(
            EXIT_VALIDATION_ERROR,
            format!("{} is not a script of the project", args.script),
        )
    })?;
    let at = args
        .at
        .split_once(':')
        .and_then(|(l, c)| Some((l.parse::<usize>().ok()?, c.parse::<usize>().ok()?)))
        .filter(|&(l, c)| l >= 1 && c >= 1)
        .ok_or_else(|| {
            command_error(
                EXIT_VALIDATION_ERROR,
                format!("{} is not LINE:COLUMN (from 1)", args.at),
            )
        })?;
    let project = gdanalyzer::project::Project::open(&context.root);
    let source = project
        .source(&res)
        .ok_or_else(|| command_error(EXIT_VALIDATION_ERROR, format!("can't read {res}")))?;
    let offset = renaming::offset_at(&source, at.0 - 1, at.1 - 1, renaming::characters)
        .ok_or_else(|| {
            command_error(EXIT_VALIDATION_ERROR, format!("{res} has no line {}", at.0))
        })?;
    let renamed = renaming::rename_at(&project, &res, offset, &args.new_name)
        .map_err(|error| command_error(EXIT_VALIDATION_ERROR, renaming::explain(&error)))?;
    let written = if args.dry_run {
        Vec::new()
    } else {
        renaming::write(&context.root, &project, &renamed, &args.new_name)?
    };
    if report_mode == "json" {
        let edits: Vec<_> = renamed
            .edits
            .iter()
            .map(|e| {
                let text = project.source(&e.path).unwrap_or_default();
                let (line, column) = renaming::position_of(&text, e.start, renaming::characters);
                serde_json::json!({"file": e.path.trim_start_matches("res://"), "line": line + 1, "column": column + 1})
            })
            .collect();
        let out = serde_json::json!({
            "old_name": renamed.old_name,
            "new_name": args.new_name,
            "edits": edits,
            "written": !args.dry_run,
        });
        println!("{}", ascii_json(serde_json::to_string_pretty(&out)?));
    } else {
        for e in &renamed.edits {
            println!("{}:{}", e.path.trim_start_matches("res://"), e.line);
        }
        let mut scripts: Vec<&str> = renamed.edits.iter().map(|e| e.path.as_str()).collect();
        scripts.dedup();
        let verb = if args.dry_run {
            "Would rename"
        } else {
            "Renamed"
        };
        println!(
            "{verb} {} to {}: {} place(s) in {} script(s)",
            renamed.old_name,
            args.new_name,
            renamed.edits.len(),
            if args.dry_run {
                scripts.len()
            } else {
                written.len()
            }
        );
    }
    Ok(())
}

fn types(context: &ProjectContext, args: TypesArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let res = crate::typing::res_path(&context.root, &args.script).ok_or_else(|| {
        command_error(
            EXIT_VALIDATION_ERROR,
            format!("{} is not a script of the project", args.script),
        )
    })?;
    let source = match &args.source {
        Some(file) => Some(
            std::fs::read_to_string(file)
                .with_context(|| format!("failed to read {}", file.display()))?,
        ),
        None => None,
    };
    let json = report_mode == "json";
    if args.add.is_none() && !args.all {
        let found = crate::typing::script_types(&context.root, &res, source.as_deref())
            .ok_or_else(|| command_error(EXIT_VALIDATION_ERROR, format!("can't read {res}")))?;
        if json {
            let out = serde_json::json!({"file": res, "declarations": found});
            println!("{}", ascii_json(serde_json::to_string_pretty(&out)?));
        } else {
            for d in &found {
                let ty = d.r#type.as_deref().unwrap_or("(can't be written)");
                println!("{}:{}: {} {}: {ty}", res, d.line, d.kind, d.name);
            }
        }
        return Ok(());
    }
    let to = match args.add {
        Some(line) => crate::typing::Target::Line(line, args.name.clone()),
        None => crate::typing::Target::All,
    };
    let result = crate::typing::add_types(&context.root, &res, source.as_deref(), &to)
        .ok_or_else(|| command_error(EXIT_VALIDATION_ERROR, format!("can't read {res}")))?;
    if args.source.is_none() && !result.added.is_empty() {
        let file = context.root.join(res.trim_start_matches("res://"));
        std::fs::write(&file, &result.source)
            .with_context(|| format!("failed to write {}", file.display()))?;
    }
    if json {
        let mut out = serde_json::json!({
            "file": res, "added": result.added, "skipped": result.skipped,
        });
        if args.source.is_some() {
            out["source"] = serde_json::Value::String(result.source.clone());
        }
        println!("{}", ascii_json(serde_json::to_string(&out)?));
    } else if args.source.is_some() {
        print!("{}", result.source);
    } else {
        for added in &result.added {
            println!(
                "{res}:{}: added the type: {}",
                added.line, added.declaration
            );
        }
        for skipped in &result.skipped {
            println!(
                "{res}:{}: {}: {}",
                skipped.line, skipped.name, skipped.reason
            );
        }
    }
    if result.added.is_empty() && args.add.is_some() {
        let reason = result
            .skipped
            .first()
            .map(|s| s.reason.clone())
            .unwrap_or_default();
        return Err(command_error(
            EXIT_VALIDATION_ERROR,
            format!("no type written: {reason}"),
        ));
    }
    Ok(())
}

/// `gdsuite unused`: declarations nothing names. A list to look at, not a
/// check: it never fails.
fn unused(context: &ProjectContext, args: UnusedArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let found = crate::unused::unused(&context.root);
    if report_mode == "json" {
        println!("{}", ascii_json(serde_json::to_string_pretty(&found)?));
        return Ok(());
    }
    for item in &found {
        println!(
            "{}:{}: {} {} is never used",
            item.file, item.line, item.kind, item.name
        );
    }
    println!(
        "{} unused declaration{} (names nothing else in the project mentions)",
        found.len(),
        if found.len() == 1 { "" } else { "s" }
    );
    Ok(())
}

/// `gdsuite signals`: the signal map. A map to read: it never fails.
fn signals(context: &ProjectContext, args: UnusedArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let found = crate::signals::signals(&context.root);
    if report_mode == "json" {
        println!("{}", ascii_json(serde_json::to_string_pretty(&found)?));
        return Ok(());
    }
    for signal in &found {
        println!(
            "{}  ({})  emitted {} time(s), connected {} time(s)",
            signal.name,
            signal.declared.join(", "),
            signal.emitted.len(),
            signal.connected.len()
        );
    }
    let never = |what: &str, list: Vec<&crate::signals::SignalUses>| {
        if list.is_empty() {
            return;
        }
        println!("\nNever {what}:");
        for signal in list {
            println!("  {}: signal {}", signal.declared.join(", "), signal.name);
        }
    };
    never(
        "emitted",
        found.iter().filter(|s| s.emitted.is_empty()).collect(),
    );
    never(
        "connected",
        found.iter().filter(|s| s.connected.is_empty()).collect(),
    );
    Ok(())
}

/// `gdsuite fmt --input FILE`: formats the file's text with the project's
/// settings and prints it, changing no file. gdtidy reads standard input from
/// the project's root, where it finds the project's settings.
fn fmt_input(
    context: &ProjectContext,
    toolchain: &tooling::Toolchain,
    input: &Path,
    extra: Vec<String>,
) -> Result<()> {
    let text = fs::read(input)
        .with_context(|| format!("failed to read {}", input.display()))
        .map_err(|error| command_error(EXIT_USAGE_ERROR, format!("{error:#}")))?;
    let mut cmd_args = vec!["fmt".to_string()];
    cmd_args.extend(strip_passthrough_marker(extra));
    cmd_args.push("-".to_string());
    let output = process::run_with_stdin(&toolchain.gdtidy, &cmd_args, &context.root, text)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    print!("{}", output.stdout);
    eprint!("{}", output.stderr);
    if !output.status.success() {
        return Err(command_error(
            EXIT_VALIDATION_ERROR,
            "the text was not formatted".to_string(),
        ));
    }
    Ok(())
}

/// Prints `{"files": [...], "project_files": N}`: the given files and those
/// that use them, and how many scripts, scenes and resources the project has
/// outside `addons/`.
fn dependents(context: &ProjectContext, args: DependentsArgs) -> Result<()> {
    let changed: Vec<String> = args
        .files
        .iter()
        .map(|file| {
            if file.starts_with("res://") {
                file.clone()
            } else {
                let relative = file.replace('\\', "/");
                format!("res://{}", relative.trim_start_matches("./"))
            }
        })
        .collect();
    let graph = gdsyntax::project::Graph::build(&context.root);
    let files: Vec<String> = graph.dependents_of(&changed).into_iter().collect();
    // What the project has, but its addons: for editors to tell whether
    // checking `files` is much less than checking the whole project.
    let project_files = graph
        .forward
        .keys()
        .filter(|file| !file.starts_with("res://addons/"))
        .count();
    println!(
        "{}",
        serde_json::json!({ "files": files, "project_files": project_files })
    );
    Ok(())
}

fn lint(context: &ProjectContext, args: LintArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let toolchain = load_toolchain_or_error(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    warn_unconverted_configs(context);
    // `--format sarif` (or text, json): gdtidy's own output, as is.
    let own_format = args
        .args
        .iter()
        .any(|arg| arg == "--format" || arg.starts_with("--format="));
    if own_format && args.input.is_none() {
        let mut cmd_args = vec!["lint".to_string()];
        cmd_args.extend(strip_passthrough_marker(args.args));
        process::run_checked_streaming(&toolchain.gdtidy, &cmd_args, &context.root)
            .map_err(forwarded_error)?;
        return Ok(());
    }
    let output = match (&args.input, &args.as_path) {
        (Some(input), Some(as_path)) => {
            // gdtidy reads standard input from the project's root, where the
            // path of the script the text is resolves.
            let text = fs::read(input)
                .with_context(|| format!("failed to read {}", input.display()))
                .map_err(|error| command_error(EXIT_USAGE_ERROR, format!("{error:#}")))?;
            let mut cmd_args = lint_args(args.args);
            cmd_args.extend(["-".to_string(), "--stdin-filename".to_string()]);
            cmd_args.push(as_path.trim_start_matches("res://").to_string());
            process::run_with_stdin(&toolchain.gdtidy, &cmd_args, &context.root, text)
        }
        _ => process::run(&toolchain.gdtidy, &lint_args(args.args), &context.root),
    }
    .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    let report = JsonLintReport::from_output(&output);
    print_lint_report(&report, &report_mode)?;
    if !report.success {
        // The summary is already printed with the report.
        return Err(command_error(
            EXIT_VALIDATION_ERROR,
            "lint failed".to_string(),
        ));
    }
    Ok(())
}

/// gdtidy reads neither gdlintrc nor gdformatrc; until they are converted,
/// their settings are lost.
fn warn_unconverted_configs(context: &ProjectContext) {
    for path in tooling::unconverted_configs(context) {
        eprintln!(
            "warning: {} is not read by gdsuite; run `gdsuite init` to convert it into gdsuite.toml",
            path.display()
        );
    }
}

fn test(context: &ProjectContext, args: ForwardReportArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    if report_mode == "json" {
        let step = run_test_step_with_args(context, args.args)?;
        let report = SuiteReport::from_steps("test", context, vec![step]);
        print_and_store_report(context, &config, "test", &report)?;
        if report.status == "failed" {
            return Err(command_error(
                EXIT_VALIDATION_ERROR,
                "test failed".to_string(),
            ));
        }
        return Ok(());
    }

    let toolchain = load_toolchain_or_error(context)?;
    install_test_addons_if_needed(context, &config, &toolchain)?;
    let user_target = starts_with_target(&strip_passthrough_marker(args.args.clone()));
    let args = default_test_args(&config, args.args);
    if !user_target {
        precheck_tests(context, &toolchain, &config.commands.default_test_target)?;
    }
    process::run_checked_streaming(&toolchain.gdtest, &args, &context.root)
        .map_err(forwarded_error)?;
    Ok(())
}

/// Before Godot starts: the test scripts' GDScript errors, found in
/// milliseconds by `gdcompile --fast`, which reports only errors Godot
/// reports too. A test script with one could not run, so the tests stop
/// there, with the line and message, instead of after Godot's start-up.
/// Missing files are left to the tests: they fail only when a line runs.
fn precheck_tests(
    context: &ProjectContext,
    toolchain: &tooling::Toolchain,
    target: &str,
) -> Result<()> {
    if !context
        .root
        .join(target.trim_start_matches("res://"))
        .exists()
    {
        return Ok(());
    }
    let args = ["--fast", "--no-warnings", "--format", "json", target].map(String::from);
    // A gdcompile without --fast (before 0.3) or that fails: no precheck.
    let Ok(output) = process::run(&toolchain.gdcompile, &args, &context.root) else {
        return Ok(());
    };
    let Ok(report) = serde_json::from_str::<serde_json::Value>(&output.stdout) else {
        return Ok(());
    };
    let errors: Vec<String> = report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["rule"] == "gdscript" && d["severity"] == "error")
        .map(|d| {
            format!(
                "{}:{}: error: {}",
                d["file"].as_str().unwrap_or("?"),
                d["line"],
                d["message"].as_str().unwrap_or("")
            )
        })
        .collect();
    if errors.is_empty() {
        return Ok(());
    }
    for error in &errors {
        println!("{error}");
    }
    Err(command_error(
        EXIT_VALIDATION_ERROR,
        format!(
            "{} error(s) in the test scripts, found before starting Godot: fix them, then run the tests again",
            errors.len()
        ),
    ))
}

fn run_health(context: &ProjectContext, args: HealthArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    if args.quick {
        return health_quick(context, &report_mode);
    }
    if report_mode == "json" {
        let step = run_health_step(context, args.args)?;
        let report = SuiteReport::from_steps("health", context, vec![step]);
        print_and_store_report(context, &config, "health", &report)?;
        if report.status == "failed" {
            return Err(command_error(
                EXIT_VALIDATION_ERROR,
                "health failed".to_string(),
            ));
        }
        return Ok(());
    }

    let step = run_health_step(context, args.args)?;
    if step.status == "failed" {
        return Err(command_error(EXIT_VALIDATION_ERROR, step.summary));
    }
    // gdhealth writes its bundle quietly, so say where it went.
    println!("{}", step.summary);
    Ok(())
}

/// `gdsuite health --quick`: the findings, in the shape of `lint --report
/// json`, with the dependency graph.
fn health_quick(context: &ProjectContext, report_mode: &str) -> Result<()> {
    let toolchain = load_toolchain_or_error(context)?;
    // The map's own groups; a gdsuite.toml gdsuite can't read has none.
    let groups = load_runtime_config(context)
        .map(|config| config.map.groups)
        .unwrap_or_default();
    let report = health::quick(&toolchain.gdhealth, &context.root, &groups)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, format!("{error:#}")))?;
    if report_mode == "json" {
        println!("{}", ascii_json(serde_json::to_string(&report)?));
        return Ok(());
    }
    for finding in &report.findings {
        println!("{}", finding.line_text());
    }
    eprintln!("{}", report.summary);
    Ok(())
}

fn compile(context: &ProjectContext, args: ForwardReportArgs) -> Result<()> {
    let toolchain = load_toolchain_or_error(context)?;
    let config = load_runtime_config(context)?;
    let mut targets = default_or_dot(args.args);
    let mut flags = config.compile.flags(&targets);
    flags.append(&mut targets);
    if args.report.as_deref() == Some("json") {
        // The same shape as `lint --report json`, so editors read both alike.
        let mut cmd_args = vec!["--format".to_string(), "json".to_string()];
        cmd_args.extend(flags);
        let output = process::run(&toolchain.gdcompile, &cmd_args, &context.root)
            .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
        let report = JsonLintReport::from_compile_output(&output);
        println!("{}", ascii_json(serde_json::to_string_pretty(&report)?));
        if !report.success {
            return Err(command_error(
                EXIT_VALIDATION_ERROR,
                "compile failed".to_string(),
            ));
        }
        return Ok(());
    }
    process::run_checked_streaming(&toolchain.gdcompile, &flags, &context.root)
        .map_err(forwarded_error)?;
    Ok(())
}

/// What `check --changed` checks: the files Git sees changed (staged or
/// not) or new, and for the compile step the files that use them.
struct Changed {
    /// Changed scripts, relative to the project root.
    scripts: Vec<String>,
    /// Changed scripts, scenes, resources and shaders, and those that use
    /// them, relative to the project root.
    compile: Vec<String>,
}

fn changed_files(context: &ProjectContext) -> Result<Changed> {
    let gdtest_analysis::changes::Changes { files, past } =
        gdtest_analysis::changes::since(&context.root, None).map_err(|error| {
            command_error(
                EXIT_USAGE_ERROR,
                format!("--changed needs the project in a Git repository: {error:#}"),
            )
        })?;
    // Deleted paths still lead to dependents, but cannot be formatted or linted.
    let scripts = files
        .iter()
        .filter(|file| file.ends_with(".gd") && context.root.join(file).is_file())
        .cloned()
        .collect();
    let compiled: Vec<String> = files
        .iter()
        .filter(|file| {
            [
                ".gd",
                ".tscn",
                ".tres",
                ".gdshader",
                ".gdshaderinc",
                ".godot",
            ]
            .iter()
            .any(|extension| file.ends_with(extension))
        })
        .map(|file| format!("res://{file}"))
        .collect();
    let compile = if compiled.is_empty() {
        Vec::new()
    } else {
        gdsyntax::project::Graph::build_with_past(&context.root, &past)
            .dependents_of(&compiled)
            .into_iter()
            .filter(|file| {
                [".gd", ".tscn", ".tres", ".gdshader"]
                    .iter()
                    .any(|extension| file.ends_with(extension))
            })
            .map(|file| file.trim_start_matches("res://").to_string())
            .filter(|file| context.root.join(file).is_file())
            .collect()
    };
    Ok(Changed { scripts, compile })
}

/// A step `check --changed` does not run.
fn nothing_changed(name: &str, summary: &str) -> CheckStepResult {
    CheckStepResult::passed(StepReport::ok(name, 0, summary), summary, name, 0)
}

fn report(context: &ProjectContext, args: ReportArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    if args.name == "ci" {
        let report = aggregate_ci_report(context, &config)?;
        print_and_store_report(context, &config, "ci", &report)?;
        return Ok(());
    }

    let path = report_path(context, &config, &args.name);
    if !path.exists() {
        return Err(command_error(
            EXIT_USAGE_ERROR,
            format!(
                "report artifact not found at {}; run `gdsuite check --report json`, `gdsuite test --report json`, `gdsuite health --report json`, or `gdsuite report ci` first",
                path.display()
            ),
        ));
    }
    let body = fs::read_to_string(&path)
        .with_context(|| format!("failed to read report {}", path.display()))
        .map_err(|error| command_error(EXIT_USAGE_ERROR, error.to_string()))?;
    println!("{body}");
    Ok(())
}

/// Combines the saved check, test and health reports into one, with one entry
/// per step. `check.json` is required; `test.json` and `health.json` are
/// required unless the check already ran that step. A step that ran in both
/// keeps the result of its own command, which ran with that command's options.
fn aggregate_ci_report(context: &ProjectContext, config: &GdsuiteConfig) -> Result<SuiteReport> {
    let check = load_saved_suite_report(context, config, "check")?;
    let mut reports = vec![check];
    for name in ["test", "health"] {
        let in_check = reports[0].steps.iter().any(|step| step.name == name);
        if in_check && !report_path(context, config, name).exists() {
            continue;
        }
        reports.push(load_saved_suite_report(context, config, name)?);
    }

    let expected_root = context.root.display().to_string();
    for report in &reports {
        if report.project_root != expected_root {
            return Err(command_error(
                EXIT_USAGE_ERROR,
                format!(
                    "report `{}` was generated for {}; expected {}",
                    report.command, report.project_root, expected_root
                ),
            ));
        }
    }

    let mut steps: Vec<StepReport> = Vec::new();
    for step in reports.into_iter().flat_map(|report| report.steps) {
        match steps.iter_mut().find(|existing| existing.name == step.name) {
            Some(existing) => *existing = step,
            None => steps.push(step),
        }
    }
    Ok(SuiteReport::from_steps("ci", context, steps))
}

fn load_saved_suite_report(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    name: &str,
) -> Result<SuiteReport> {
    let path = report_path(context, config, name);
    if !path.exists() {
        return Err(command_error(
            EXIT_USAGE_ERROR,
            format!(
                "missing {} report artifact at {}; run `gdsuite check --report json`, `gdsuite test --report json`, and `gdsuite health --report json` before `gdsuite report ci`",
                name,
                path.display()
            ),
        ));
    }

    let body = fs::read_to_string(&path)
        .with_context(|| format!("failed to read report {}", path.display()))
        .map_err(|error| command_error(EXIT_USAGE_ERROR, error.to_string()))?;
    serde_json::from_str(&body).map_err(|error| {
        command_error(
            EXIT_USAGE_ERROR,
            format!("failed to parse report {}: {}", path.display(), error),
        )
    })
}

/// Tests run inside Godot, with gdtest's addons in the project: install them
/// the first time, or when this gdsuite's gdtest needs another version.
fn install_test_addons_if_needed(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    toolchain: &tooling::Toolchain,
) -> Result<()> {
    let report = tooling::ensure_test_addons(context, config, &toolchain.godot_exe)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, format!("{error:#}")))?;
    if let Some((note, warning)) = old_editor_addon_note(context)? {
        let prefix = if warning { "warning" } else { "gdsuite" };
        eprintln!("{prefix}: {note}");
    }
    let Some(report) = report else {
        return Ok(());
    };
    match &report.upgrade {
        Some(upgrade) => eprintln!(
            "gdsuite: upgraded the gdtest addon from {} to {}; the files it replaced are in {}",
            upgrade.from_version,
            upgrade.to_version,
            upgrade.backup_dir.display()
        ),
        None => {
            eprintln!("gdsuite: installed the gdtest addon tests need in addons/gdtest; commit it")
        }
    }
    if !editor_addon::is_installed(&context.root) {
        let installed = editor_addon::install(&context.root)
            .map_err(|error| command_error(EXIT_SETUP_ERROR, format!("{error:#}")))?;
        eprintln!("gdsuite: {EDITOR_ADDON_INSTALLED}");
        for kept in &installed.kept {
            eprintln!("warning: {}", kept.message());
        }
    }
    for skipped in &report.skipped_modified {
        eprintln!(
            "warning: kept {}, which you changed; it may not match this gdtest",
            skipped.display()
        );
    }
    Ok(())
}

/// Removes the gdtest Editor addon the Tests dock of the GDSuite addon
/// replaces, and says so: `(note, is_warning)`, or None when there was none.
fn old_editor_addon_note(context: &ProjectContext) -> Result<Option<(String, bool)>> {
    let outcome = tooling::retire_gdtest_editor_addon(context)
        .map_err(|error| command_error(EXIT_SETUP_ERROR, format!("{error:#}")))?;
    Ok(match outcome {
        tooling::OldEditorAddon::Absent => None,
        tooling::OldEditorAddon::Removed { backup } => Some((
            format!(
                "removed addons/gdtest_editor: the Tests dock of the GDSuite addon replaces it (a copy is in {})",
                backup.display()
            ),
            false,
        )),
        tooling::OldEditorAddon::KeptModified => Some((
            "kept addons/gdtest_editor, which you changed: the Tests dock of the GDSuite addon replaces it, so you can delete it".to_string(),
            true,
        )),
    })
}

fn load_runtime_config(context: &ProjectContext) -> Result<GdsuiteConfig> {
    if context.config_path.exists() {
        tooling::load_config(context)
            .map_err(|error| command_error(EXIT_USAGE_ERROR, format!("{error:#}")))
    } else {
        Ok(GdsuiteConfig::default())
    }
}

fn load_toolchain_or_error(context: &ProjectContext) -> Result<tooling::Toolchain> {
    let config = load_runtime_config(context)?;
    let toolchain = if !context.manifest_path.exists() && tooling::all_bundled(&config) {
        // Never set up, and nothing to install: the tools are built in.
        tooling::bundled_toolchain(context, CLI_GODOT.get().map(PathBuf::as_path), &config)
    } else {
        let manifest = load_manifest_or_error(context, EXIT_USAGE_ERROR)?;
        resolve_toolchain_or_error(context, Some(&manifest), EXIT_TOOLCHAIN_ERROR)?
    };
    if !toolchain.godot_exe.as_os_str().is_empty() {
        process::set_godot_exe(&toolchain.godot_exe);
    }
    if process::bundled_tool_name(&toolchain.gdtest).is_some()
        && tooling::gdtest_launcher_path(context).exists()
    {
        // Keep the programs the editor addons run this gdsuite. Best effort:
        // a running editor can hold the files.
        let _ = tooling::refresh_editor_links(context);
    }
    if editor_addon::is_installed(&context.root)
        && let Ok(installed) = editor_addon::install(&context.root)
    {
        if let Some(message) = installed.newer_message() {
            eprintln!("warning: {message}");
        } else if installed.written > 0 || installed.removed > 0 {
            eprintln!("gdsuite: updated the GDSuite editor addon in addons/gdsuite");
            // Only when it was updated: setup and doctor say it every time.
            for kept in &installed.kept {
                eprintln!("warning: {}", kept.message());
            }
        }
    }
    // After updating gdsuite, or editing [tools], the installed tools lag
    // behind until `gdsuite setup` runs: say so instead of running them silently.
    for drift in tooling::installed_drift(context, &config) {
        eprintln!("warning: {}", drift.message());
    }
    Ok(toolchain)
}

fn load_manifest_or_error(context: &ProjectContext, code: u8) -> Result<Manifest> {
    if !context.manifest_path.exists() {
        return Err(command_error(
            code,
            format!(
                "missing {}; run `gdsuite setup` to install the tools [tools] in gdsuite.toml asks for",
                context.manifest_path.display()
            ),
        ));
    }

    tooling::load_manifest(context).map_err(|error| command_error(code, error.to_string()))
}

fn resolve_toolchain_or_error(
    context: &ProjectContext,
    manifest: Option<&Manifest>,
    code: u8,
) -> Result<tooling::Toolchain> {
    tooling::resolve_toolchain(context, Some(&manifest.cloned().unwrap_or_default())).map_err(
        |error| {
            command_error(
                code,
                format!(
                    "{}; run `gdsuite setup` to repair the local toolchain",
                    error
                ),
            )
        },
    )
}

fn resolve_report_mode(config: &GdsuiteConfig, cli_report: Option<&str>) -> Result<String> {
    let report = cli_report.unwrap_or(&config.reports.default);
    match report {
        "text" | "json" => Ok(report.to_string()),
        other => Err(command_error(
            EXIT_USAGE_ERROR,
            format!(
                "unsupported report mode `{other}` in gdsuite config; expected `text` or `json`"
            ),
        )),
    }
}

/// `gdtidy lint` with its JSON report, which gdsuite renders itself. The
/// arguments gdsuite passes on (paths, `--fix`) follow; without paths gdtidy
/// lints `.`.
fn lint_args(args: Vec<String>) -> Vec<String> {
    let mut cmd_args = vec![
        "lint".to_string(),
        "--format".to_string(),
        "json".to_string(),
    ];
    cmd_args.extend(strip_passthrough_marker(args));
    cmd_args
}

fn strip_passthrough_marker(mut args: Vec<String>) -> Vec<String> {
    if args.first().is_some_and(|value| value == "--") {
        args.remove(0);
    }
    args
}

fn default_or_dot(args: Vec<String>) -> Vec<String> {
    let mut args = strip_passthrough_marker(args);
    if args.is_empty() {
        args.push(".".to_string());
    }
    args
}

fn default_or_dot_or_append_target_for_flags(args: Vec<String>) -> Vec<String> {
    let mut args = strip_passthrough_marker(args);
    // `-` is standard input, a target, not an option.
    if args.is_empty()
        || args
            .iter()
            .all(|value| value.starts_with('-') && value != "-")
    {
        args.push(".".to_string());
    }
    args
}

/// Whether the forwarded arguments start with a target or subcommand of
/// their own: `test/combat/ --filter slash`, `graph`. Options alone
/// (`--filter slash`) keep the default one in front of them.
fn starts_with_target(args: &[String]) -> bool {
    // `-` is standard input, a target, not an option.
    args.first()
        .is_some_and(|first| !first.starts_with('-') || first == "-")
}

fn default_test_args(config: &GdsuiteConfig, args: Vec<String>) -> Vec<String> {
    let mut args = strip_passthrough_marker(args);
    if !starts_with_target(&args) {
        args.insert(0, config.commands.default_test_target.clone());
    }
    args
}

fn default_health_args(config: &GdsuiteConfig, args: Vec<String>) -> Vec<String> {
    let mut args = strip_passthrough_marker(args);
    if !starts_with_target(&args) {
        args.insert(0, config.commands.default_health_subcommand.clone());
    }
    args
}

fn print_lint_report(report: &JsonLintReport, mode: &str) -> Result<()> {
    if mode == "json" {
        println!("{}", ascii_json(serde_json::to_string_pretty(report)?));
        return Ok(());
    }
    for finding in &report.findings {
        println!(
            "{}:{}:{}: {}[{}]: {}",
            finding.file,
            finding.line,
            finding.column,
            finding.severity,
            finding.rule.as_deref().unwrap_or("lint"),
            finding.message
        );
    }
    for skipped in &report.skipped {
        eprintln!(
            "{}:{}:{}: skipped: {}",
            skipped.file, skipped.line, skipped.column, skipped.message
        );
    }
    for line in &report.stderr {
        eprintln!("{line}");
    }
    if let Some(summary) = &report.summary {
        eprintln!("{summary}");
    }
    Ok(())
}

/// What `gdtidy lint --format json` reported, as gdsuite shows it.
#[derive(Debug, Default, Serialize)]
struct JsonLintReport {
    status: &'static str,
    success: bool,
    exit_code: Option<i32>,
    summary: Option<String>,
    findings: Vec<JsonLintFinding>,
    /// Files gdtidy could not check. Syntax errors are Godot's to report, so
    /// they are left to the compile step and do not fail lint.
    skipped: Vec<JsonLintSkipped>,
    stderr: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct JsonLintFinding {
    file: String,
    line: usize,
    column: usize,
    severity: String,
    message: String,
    rule: Option<String>,
    /// `gdtidy lint --fix` can fix it.
    fixable: bool,
    /// With `[check] lint_compare`: `"existing"` when the file already had
    /// it at that revision, which does not fail the check, or `"new"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    change: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct JsonLintSkipped {
    file: String,
    line: usize,
    column: usize,
    reason: String,
    message: String,
}

/// gdtidy's JSON report (version 1); only the fields gdsuite uses.
#[derive(Debug, Deserialize)]
struct GdtidyReport {
    files: usize,
    #[serde(default)]
    fixed: usize,
    diagnostics: Vec<GdtidyDiagnostic>,
    skipped: Vec<GdtidySkipped>,
}

#[derive(Debug, Deserialize)]
struct GdtidyDiagnostic {
    path: String,
    line: usize,
    column: usize,
    severity: String,
    rule: String,
    message: String,
    #[serde(default)]
    fixable: bool,
}

#[derive(Debug, Deserialize)]
struct GdtidySkipped {
    path: String,
    line: usize,
    column: usize,
    reason: String,
    message: String,
}

impl JsonLintReport {
    /// What `gdcompile --format json` reported, as lint findings.
    fn from_compile_output(output: &process::ProcessOutput) -> Self {
        #[derive(Deserialize)]
        struct Report {
            ok: bool,
            files_checked: usize,
            errors: usize,
            warnings: usize,
            #[serde(default)]
            diagnostics: Vec<Diagnostic>,
            tool_error: Option<String>,
        }
        #[derive(Deserialize)]
        struct Diagnostic {
            file: String,
            line: usize,
            severity: String,
            rule: String,
            message: String,
            /// gdcompile 0.2.5 and newer: what exactly Godot reported, such
            /// as `unused-variable`, within `rule`.
            #[serde(default)]
            code: Option<String>,
        }
        let stderr = output
            .stderr
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        let Ok(report) = serde_json::from_str::<Report>(&output.stdout) else {
            return Self {
                status: "failed",
                success: false,
                exit_code: output.status.code(),
                summary: stderr.last().cloned().or_else(|| {
                    Some(format!(
                        "gdcompile {}",
                        process::describe_exit(output.status.code())
                    ))
                }),
                findings: Vec::new(),
                skipped: Vec::new(),
                stderr,
            };
        };
        let summary = match &report.tool_error {
            Some(error) => error.clone(),
            None => format!(
                "{} error(s), {} warning(s) in {} scripts",
                report.errors, report.warnings, report.files_checked
            ),
        };
        Self {
            status: if report.ok { "ok" } else { "failed" },
            success: report.ok,
            exit_code: output.status.code(),
            summary: Some(summary),
            findings: report
                .diagnostics
                .into_iter()
                .map(|d| JsonLintFinding {
                    file: d.file,
                    line: d.line,
                    // gdcompile reports lines only.
                    column: 1,
                    severity: d.severity,
                    message: d.message,
                    rule: Some(d.code.unwrap_or(d.rule)),
                    fixable: false,
                    change: None,
                })
                .collect(),
            skipped: Vec::new(),
            stderr,
        }
    }

    fn from_output(output: &process::ProcessOutput) -> Self {
        let stderr = output
            .stderr
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        let Ok(report) = serde_json::from_str::<GdtidyReport>(&output.stdout) else {
            // No report: gdtidy could not run, such as with an invalid gdtidy.toml.
            return Self {
                status: "failed",
                success: false,
                exit_code: output.status.code(),
                summary: stderr.last().cloned().or_else(|| {
                    Some(format!(
                        "gdtidy {}",
                        process::describe_exit(output.status.code())
                    ))
                }),
                findings: Vec::new(),
                skipped: Vec::new(),
                stderr,
            };
        };

        let findings = report
            .diagnostics
            .into_iter()
            .map(|d| JsonLintFinding {
                file: d.path,
                line: d.line,
                column: d.column,
                severity: d.severity,
                message: d.message,
                rule: Some(d.rule),
                fixable: d.fixable,
                change: None,
            })
            .collect::<Vec<_>>();
        let skipped = report
            .skipped
            .into_iter()
            .map(|s| JsonLintSkipped {
                file: s.path,
                line: s.line,
                column: s.column,
                reason: s.reason,
                message: s.message,
            })
            .collect::<Vec<_>>();
        let success = findings.is_empty();
        let problems = if findings.len() == 1 {
            "problem"
        } else {
            "problems"
        };
        let mut summary = format!(
            "{} lint {problems} in {} files",
            findings.len(),
            report.files
        );
        if report.fixed > 0 {
            summary += &format!(", {} fixed", report.fixed);
        }
        if !skipped.is_empty() {
            summary += &format!(
                "; {} skipped with a syntax error, which the compile step reports",
                skipped.len()
            );
        }

        Self {
            status: if success { "ok" } else { "failed" },
            success,
            exit_code: output.status.code(),
            summary: Some(summary),
            findings,
            skipped,
            stderr,
        }
    }
}

fn probe_version(path: &Path, args: &[&str]) -> Option<String> {
    let args_owned: Vec<String> = args.iter().map(|v| v.to_string()).collect();
    process::run_checked(path, &args_owned, PathBuf::from(".").as_path())
        .ok()
        .and_then(|output| output.stdout.trim().lines().next().map(ToString::to_string))
}

fn render_doctor_pretty(output: &OutputContext, report: &DoctorReport) {
    output.kv("project root", &report.paths.project_root);
    output.kv("config", &report.paths.config);
    output.kv("manifest", &report.paths.manifest);
    output.kv("installation", &report.paths.installation);
    output.kv("channel", report.channel);
    output.blank();

    for (name, label) in [
        ("test", "[test]"),
        ("health", "[health]"),
        ("fmt_lint", "[fmt]/[lint]"),
    ] {
        if let Some(source) = report.settings.get(name) {
            output.kv(label, source);
        }
    }
    output.blank();

    for name in ["godot", "gdtidy", "gdtest", "gdhealth", "gdcompile"] {
        if let Some(tool) = report.tools.get(name) {
            match tool.status.as_str() {
                "ok" => {
                    output.kv(name, tool.path.as_deref().unwrap_or("unknown"));
                    if let Some(version) = tool.version.as_deref() {
                        output.kv("version", version);
                    }
                }
                _ => output.warn(format!(
                    "{} {}",
                    name,
                    tool.summary.as_deref().unwrap_or("unavailable")
                )),
            }
        }
    }

    if !report.compatibility.is_empty() {
        output.blank();
        for name in ["gdtest", "gdhealth", "gdcompile", "gdtidy"] {
            if let Some(tool) = report.compatibility.get(name) {
                let installed = tool.installed.as_deref().unwrap_or("unknown");
                let message = format!(
                    "{name:<13} requested {}, installed {}",
                    tool.requested, installed
                );
                match tool.status.as_str() {
                    "ok" => output.ok(message),
                    "warning" => output.warn(message),
                    _ => output.error(message),
                }
            }
        }
    }

    if !report.warnings.is_empty() {
        output.blank();
        for warning in &report.warnings {
            output.warn(warning);
        }
    }

    output.blank();
    output.status(&report.status);
}

fn render_doctor_plain(output: &OutputContext, report: &DoctorReport) {
    output.kv("project_root", &report.paths.project_root);
    output.kv("config", &report.paths.config);
    output.kv("manifest", &report.paths.manifest);
    output.kv("installation", &report.paths.installation);
    output.kv("channel", report.channel);
    for (name, source) in &report.settings {
        output.kv(&format!("{name}_settings"), source);
    }

    for (name, tool) in &report.tools {
        if let Some(path) = tool.path.as_deref() {
            output.kv(name, path);
        } else if let Some(summary) = tool.summary.as_deref() {
            output.kv(name, summary);
        }
        output.kv(
            &format!("{name}_version"),
            tool.version.as_deref().unwrap_or("unavailable"),
        );
    }

    for (name, tool) in &report.compatibility {
        output.kv(&format!("{name}_requested"), &tool.requested);
        output.kv(
            &format!("{name}_installed"),
            tool.installed.as_deref().unwrap_or("unknown"),
        );
        output.kv(&format!("{name}_compat"), &tool.status);
        output.kv(&format!("{name}_reason"), &tool.reason);
        for (key, value) in &tool.extra {
            output.kv(key, value);
        }
    }

    for warning in &report.warnings {
        output.warn(warning);
    }

    output.status(&report.status);
    output.summary(&report.summary);
}

fn verdict_label(verdict: &CompatibilityVerdict) -> &'static str {
    match verdict {
        CompatibilityVerdict::Ok => "ok",
        CompatibilityVerdict::Warning => "warning",
        CompatibilityVerdict::Error => "error",
    }
}

fn doctor_summary(status: &CompatibilityVerdict) -> String {
    match status {
        CompatibilityVerdict::Ok => "toolchain healthy".to_string(),
        CompatibilityVerdict::Warning => "toolchain healthy with warnings".to_string(),
        CompatibilityVerdict::Error => "toolchain check failed".to_string(),
    }
}

pub(crate) fn command_error(code: u8, message: String) -> anyhow::Error {
    CommandError { code, message }.into()
}

#[derive(Debug, Serialize)]
struct DoctorReport {
    channel: &'static str,
    command: String,
    status: String,
    paths: DoctorPaths,
    /// Where each tool reads its settings: a gdsuite.toml section, its own
    /// file, or "defaults".
    settings: BTreeMap<String, String>,
    tools: BTreeMap<String, DoctorToolReport>,
    compatibility: BTreeMap<String, DoctorCompatibilityReport>,
    warnings: Vec<String>,
    summary: String,
}

#[derive(Debug, Serialize)]
struct DoctorPaths {
    project_root: String,
    config: String,
    manifest: String,
    installation: String,
}

impl DoctorPaths {
    fn from_context(context: &ProjectContext) -> Self {
        Self {
            project_root: context.root.display().to_string(),
            config: context.config_path.display().to_string(),
            manifest: context.manifest_path.display().to_string(),
            installation: context.installation_path.display().to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
struct DoctorToolReport {
    path: Option<String>,
    version: Option<String>,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
}

impl DoctorToolReport {
    fn ok(path: Option<PathBuf>, version: Option<String>) -> Self {
        Self {
            path: path.map(|value| value.display().to_string()),
            version,
            status: "ok".to_string(),
            summary: None,
        }
    }

    fn error(path: Option<PathBuf>, version: Option<String>, summary: &str) -> Self {
        Self {
            path: path.map(|value| value.display().to_string()),
            version,
            status: "error".to_string(),
            summary: Some(summary.to_string()),
        }
    }
}

#[derive(Debug, Serialize)]
struct DoctorCompatibilityReport {
    requested: String,
    installed: Option<String>,
    status: String,
    reason: String,
    #[serde(flatten)]
    extra: BTreeMap<String, String>,
}

impl DoctorCompatibilityReport {
    fn from_tool(tool: &tooling::ToolCompatibility) -> Self {
        Self {
            requested: tool.requested.clone(),
            installed: tool.resolved_version.clone(),
            status: verdict_label(&tool.verdict).to_string(),
            reason: tool.reason.clone(),
            extra: tool.extra.iter().cloned().collect(),
        }
    }
}

fn display_error(error: &anyhow::Error) -> String {
    error
        .downcast_ref::<CommandError>()
        .map(|value| value.message.clone())
        .unwrap_or_else(|| error.to_string())
}

#[derive(Debug, Clone)]
struct CheckStepResult {
    report: StepReport,
    success_message: String,
    failure_message: String,
    diagnostics: Vec<String>,
    failure_summary: String,
}

impl CheckStepResult {
    fn passed(report: StepReport, label: &str, tool: &str, duration_ms: u128) -> Self {
        Self {
            report,
            success_message: format!("{label} ({tool}, {duration_ms}ms)"),
            failure_message: String::new(),
            diagnostics: Vec::new(),
            failure_summary: String::new(),
        }
    }

    fn failed(
        report: StepReport,
        label: &str,
        tool: &str,
        duration_ms: u128,
        diagnostics: Vec<String>,
        failure_summary: String,
    ) -> Self {
        Self {
            report,
            success_message: String::new(),
            failure_message: format!("{label} ({tool}, {duration_ms}ms)"),
            diagnostics,
            failure_summary,
        }
    }
}

#[derive(Default)]
struct CheckRun {
    steps: Vec<CheckStepResult>,
    execution_error: Option<u8>,
}

impl CheckRun {
    fn last_failed(&self) -> bool {
        self.steps
            .last()
            .is_some_and(|s| s.report.status == "failed")
    }

    fn step(&mut self, name: &str, run: impl FnOnce() -> Result<CheckStepResult>) -> Result<()> {
        let started = Instant::now();
        let result = match run() {
            Ok(result) => result,
            Err(error) => {
                // With --all a tool that couldn't run needn't prevent other
                // checks. Keep its exit code even if they find problems too.
                let Some(err) = error.downcast_ref::<CommandError>() else {
                    return Err(error);
                };
                if !matches!(err.code, EXIT_SETUP_ERROR | EXIT_TOOLCHAIN_ERROR) {
                    return Err(error);
                }
                self.execution_error.get_or_insert(err.code);
                let ms = started.elapsed().as_millis();
                CheckStepResult::failed(
                    StepReport::failed(name, ms, &err.message),
                    "Could not run check",
                    name,
                    ms,
                    Vec::new(),
                    err.message.clone(),
                )
            }
        };
        self.steps.push(result);
        Ok(())
    }
}

fn check(context: &ProjectContext, args: CheckArgs) -> Result<()> {
    let config = load_runtime_config(context)?;
    let report_mode = resolve_report_mode(&config, args.report.as_deref())?;
    let changed = args.changed.then(|| changed_files(context)).transpose()?;
    let scripts = changed.as_ref().map(|c| c.scripts.as_slice());
    let mut run = CheckRun::default();
    if args.fix {
        run.step("fix", || run_fix_step(context, &config, scripts))?;
    }

    for step in &config.check.steps {
        if !args.all && run.last_failed() {
            break;
        }
        match step {
            CheckStep::Fmt if scripts.is_some_and(<[String]>::is_empty) => {
                run.steps.push(nothing_changed("fmt", "no changed scripts"));
            }
            CheckStep::Lint if scripts.is_some_and(<[String]>::is_empty) => {
                run.steps
                    .push(nothing_changed("lint", "no changed scripts"));
            }
            CheckStep::Compile if changed.as_ref().is_some_and(|c| c.compile.is_empty()) => {
                run.steps
                    .push(nothing_changed("compile", "no changed files"));
            }
            // Code health is about the whole project, and its history.
            CheckStep::Health if args.changed => {
                run.steps
                    .push(nothing_changed("health", "skipped with --changed"));
            }
            CheckStep::Fmt => run.step("fmt", || run_fmt_step(context, scripts))?,
            CheckStep::Lint => run.step("lint", || run_lint_step(context, &config, scripts))?,
            CheckStep::Compile => run.step("compile", || {
                run_compile_step(
                    context,
                    &config,
                    changed.as_ref().map(|c| c.compile.as_slice()),
                )
            })?,
            CheckStep::Test => run.step("test", || {
                run_test_step(context, &config, args.changed, report_mode == "json")
            })?,
            CheckStep::Health => run.step("health", || run_health_check_step(context, &config))?,
        }
    }

    finish_check_pipeline(context, &config, report_mode, run)
}

/// What `check --fix` does before the steps: the safe lint fixes, then
/// formatting, as a fix can leave code to format. Only those of the steps the
/// check runs. What is left is theirs to report.
fn run_fix_step(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    scripts: Option<&[String]>,
) -> Result<CheckStepResult> {
    if scripts.is_some_and(<[String]>::is_empty) {
        return Ok(nothing_changed("fix", "no changed scripts"));
    }
    #[derive(Deserialize)]
    struct Fixed {
        #[serde(default)]
        fixed: usize,
        #[serde(default)]
        changed: Vec<String>,
    }
    let started = Instant::now();
    let toolchain = load_toolchain_or_error(context)?;
    let run = |args: &[&str]| -> Result<Fixed> {
        let mut args = args.iter().map(ToString::to_string).collect::<Vec<_>>();
        args.extend(step_paths(scripts));
        let output = process::run(&toolchain.gdtidy, &args, &context.root)
            .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
        serde_json::from_str(&output.stdout).map_err(|_| check_tool_error("gdtidy", &output))
    };
    let steps = &config.check.steps;
    let mut done = Vec::new();
    if steps.contains(&CheckStep::Lint) {
        let fixed = run(&["lint", "--format", "json", "--fix"])?.fixed;
        if fixed > 0 {
            done.push(format!(
                "fixed {fixed} lint problem{}",
                if fixed == 1 { "" } else { "s" }
            ));
        }
    }
    if steps.contains(&CheckStep::Fmt) {
        let formatted = run(&["fmt", "--format", "json"])?.changed.len();
        if formatted > 0 {
            done.push(format!(
                "formatted {formatted} file{}",
                if formatted == 1 { "" } else { "s" }
            ));
        }
    }
    let summary = if done.is_empty() {
        "nothing to fix".to_string()
    } else {
        done.join(", ")
    };
    let duration_ms = started.elapsed().as_millis();
    Ok(CheckStepResult::passed(
        StepReport::ok("fix", duration_ms, summary.clone()),
        &format!("Fixes: {summary}"),
        "fix",
        duration_ms,
    ))
}

/// The paths a step runs on: the changed scripts, or the whole project.
fn step_paths(paths: Option<&[String]>) -> Vec<String> {
    match paths {
        Some(paths) => paths.to_vec(),
        None => vec![".".to_string()],
    }
}

fn check_tool_error(tool: &str, output: &process::ProcessOutput) -> anyhow::Error {
    let reason = if output.status.success() {
        "did not return a valid report".to_string()
    } else {
        process::describe_exit(output.status.code())
    };
    let details = collect_nonempty_lines(&output.stdout, &output.stderr).join("\n");
    command_error(
        EXIT_TOOLCHAIN_ERROR,
        format!("{tool} {reason}\n{details}").trim_end().to_string(),
    )
}

fn run_fmt_step(context: &ProjectContext, scripts: Option<&[String]>) -> Result<CheckStepResult> {
    let started = Instant::now();
    let toolchain = load_toolchain_or_error(context)?;
    warn_unconverted_configs(context);
    let mut cmd_args = ["fmt", "--check", "--format", "json"]
        .map(String::from)
        .to_vec();
    cmd_args.extend(step_paths(scripts));
    let output = process::run(&toolchain.gdtidy, &cmd_args, &context.root)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    let duration_ms = started.elapsed().as_millis();
    let diagnostics = fmt_diagnostics(&output)?;

    if diagnostics.is_empty() {
        return Ok(CheckStepResult::passed(
            StepReport::ok("fmt", duration_ms, "format check passed"),
            "Formatting check passed",
            "fmt",
            duration_ms,
        ));
    }

    Ok(CheckStepResult::failed(
        StepReport::failed("fmt", duration_ms, "formatting issues found"),
        "Formatting issues found",
        "fmt",
        duration_ms,
        diagnostics.clone(),
        format!(
            "{}. Run `gdsuite check --fix` (or `gdsuite fmt`) to format them.",
            format_formatting_summary(&diagnostics)
        ),
    ))
}

fn run_lint_step(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    scripts: Option<&[String]>,
) -> Result<CheckStepResult> {
    let started = Instant::now();
    let toolchain = load_toolchain_or_error(context)?;
    warn_unconverted_configs(context);
    let paths = scripts.map(<[String]>::to_vec).unwrap_or_default();
    let output = process::run(&toolchain.gdtidy, &lint_args(paths), &context.root)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    let mut lint_report = JsonLintReport::from_output(&output);
    if !lint_report.success && lint_report.findings.is_empty() {
        return Err(check_tool_error("gdtidy", &output));
    }
    // A project that adopts gdsuite late: only what a change adds fails.
    let compared = config
        .check
        .lint_compare
        .as_deref()
        .filter(|rev| !rev.trim().is_empty());
    let mut existing = 0;
    if let Some(rev) = compared {
        existing = mark_existing_lint(context, &toolchain.gdtidy, rev, &mut lint_report)?;
    }
    let findings = lint_report
        .findings
        .iter()
        .map(serde_json::to_value)
        .collect::<serde_json::Result<Vec<_>>>()?;

    let duration_ms = started.elapsed().as_millis();
    let report = StepReport {
        name: "lint".to_string(),
        status: if lint_report.success {
            "ok".to_string()
        } else {
            "failed".to_string()
        },
        duration_ms,
        summary: lint_report
            .summary
            .clone()
            .unwrap_or_else(|| "lint completed".to_string()),
        findings,
        artifacts: Vec::new(),
    };

    if lint_report.success {
        let label = match (compared, existing) {
            (Some(rev), 1) => format!("Lint check passed, with 1 finding older than {rev}"),
            (Some(rev), count @ 2..) => {
                format!("Lint check passed, with {count} findings older than {rev}")
            }
            _ => "Lint check passed".to_string(),
        };
        return Ok(CheckStepResult::passed(report, &label, "lint", duration_ms));
    }

    // Older findings stay in the report, and only the new ones are shown.
    let new_report = JsonLintReport {
        findings: lint_report
            .findings
            .iter()
            .filter(|finding| finding.change != Some("existing"))
            .cloned()
            .collect(),
        stderr: lint_report.stderr.clone(),
        ..JsonLintReport::default()
    };
    Ok(CheckStepResult::failed(
        report,
        "Lint check failed",
        "lint",
        duration_ms,
        lint_diagnostics(&new_report),
        lint_failure_summary(&new_report),
    ))
}

/// Marks the findings that the files already had where the branch left
/// `rev`, and returns how many. A finding is the same one when it has the
/// same rule on a line with the same text, wherever the line moved. When
/// only older findings remain, the report succeeds.
fn mark_existing_lint(
    context: &ProjectContext,
    gdtidy: &Path,
    rev: &str,
    report: &mut JsonLintReport,
) -> Result<usize> {
    let base = git_output(&context.root, &["merge-base", "HEAD", rev]).ok_or_else(|| {
        command_error(
            EXIT_USAGE_ERROR,
            format!(
                "[check] lint_compare: `{rev}` is not a commit this branch shares history with"
            ),
        )
    })?;
    let base = base.trim();
    let mut files = report
        .findings
        .iter()
        .map(|finding| finding.file.clone())
        .collect::<Vec<_>>();
    files.sort();
    files.dedup();
    let mut existing = 0;
    for file in files {
        let relative = file.trim_start_matches("./");
        // A file that is new since `rev` has no older findings.
        let Some(old_text) = git_output(&context.root, &["show", &format!("{base}:./{relative}")])
        else {
            continue;
        };
        let mut args = lint_args(Vec::new());
        args.extend(["-".to_string(), "--stdin-filename".to_string()]);
        args.push(relative.to_string());
        let output = process::run_with_stdin(gdtidy, &args, &context.root, old_text.clone().into())
            .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
        let old_lines = old_text.lines().collect::<Vec<_>>();
        let mut old = HashMap::<(Option<String>, &str), usize>::new();
        for finding in JsonLintReport::from_output(&output).findings {
            let line = old_lines.get(finding.line.wrapping_sub(1)).copied();
            *old.entry((finding.rule, line.unwrap_or("").trim()))
                .or_default() += 1;
        }
        let new_text = fs::read_to_string(context.root.join(relative)).unwrap_or_default();
        let new_lines = new_text.lines().collect::<Vec<_>>();
        for finding in report.findings.iter_mut().filter(|f| f.file == file) {
            let line = new_lines.get(finding.line.wrapping_sub(1)).copied();
            let key = (finding.rule.clone(), line.unwrap_or("").trim());
            let older = old.get_mut(&key).filter(|count| **count > 0);
            finding.change = Some(if let Some(count) = older {
                *count -= 1;
                existing += 1;
                "existing"
            } else {
                "new"
            });
        }
    }
    if report.findings.iter().all(|f| f.change == Some("existing")) {
        report.success = true;
        report.status = "ok";
    }
    Ok(existing)
}

/// What `git -C root ARGS` prints, when it succeeds.
fn git_output(root: &Path, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_compile_step(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    targets: Option<&[String]>,
) -> Result<CheckStepResult> {
    let started = Instant::now();
    let toolchain = load_toolchain_or_error(context)?;
    let mut args = config.compile.flags(&[]);
    // Warnings that don't fail the step would not be shown here, and
    // reporting them takes a second Godot run.
    if !config.compile.warnings_as_errors {
        args.push("--no-warnings".to_string());
    }
    args.extend(step_paths(targets));
    let output = process::run(&toolchain.gdcompile, &args, &context.root)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    let duration_ms = started.elapsed().as_millis();

    if output.status.success() {
        return Ok(CheckStepResult::passed(
            StepReport::ok("compile", duration_ms, "compile passed"),
            "Compile check passed",
            "compile",
            duration_ms,
        ));
    }

    if output.status.code() != Some(1) {
        return Err(check_tool_error("gdcompile", &output));
    }
    let diagnostics = collect_nonempty_lines(&output.stdout, &output.stderr);

    Ok(CheckStepResult::failed(
        StepReport::failed("compile", duration_ms, "compile failed"),
        "Compile check failed",
        "compile",
        duration_ms,
        diagnostics.clone(),
        compile_failure_summary(&diagnostics),
    ))
}

fn run_test_step(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    changed: bool,
    json: bool,
) -> Result<CheckStepResult> {
    let started = Instant::now();
    let toolchain = load_toolchain_or_error(context)?;
    install_test_addons_if_needed(context, config, &toolchain)?;
    let mut args = vec![config.commands.default_test_target.clone()];
    // The tests the uncommitted changes can affect, as gdtest finds them.
    if changed {
        args.push("--changed-only".to_string());
    }
    // Keep gdtest's output with this step in text mode, and off the
    // report's stdout in JSON mode.
    let output = process::run(&toolchain.gdtest, &args, &context.root)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    let duration_ms = started.elapsed().as_millis();
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(check_tool_error("gdtest", &output));
    }
    let diagnostics = if json {
        eprint!("{}{}", output.stdout, output.stderr);
        Vec::new()
    } else {
        collect_nonempty_lines(&output.stdout, &output.stderr)
    };
    if output.status.success() {
        let mut step = CheckStepResult::passed(
            StepReport::ok("test", duration_ms, "tests passed"),
            "Tests passed",
            "test",
            duration_ms,
        );
        step.diagnostics = diagnostics;
        return Ok(step);
    }
    Ok(CheckStepResult::failed(
        StepReport::failed("test", duration_ms, "tests failed"),
        "Tests failed",
        "test",
        duration_ms,
        diagnostics,
        "Fix the reported test failure and rerun `gdsuite check`.".to_string(),
    ))
}

fn run_health_check_step(
    context: &ProjectContext,
    config: &GdsuiteConfig,
) -> Result<CheckStepResult> {
    let mut args = vec![config.commands.default_health_subcommand.clone()];
    // Failing on old debt would fail every check of a project that adopts
    // gdsuite late: compared, only what a change adds fails it.
    let compared = match config.check.health_fail_on {
        HealthFailOn::Never => None,
        _ => health_compare_rev(context, config),
    };
    if let Some(rev) = &compared {
        args.extend(["--compare".to_string(), rev.clone()]);
    }
    let report = run_health_step(context, args)?;
    let duration_ms = report.duration_ms;
    if report.status == "ok" {
        let failing = report
            .findings
            .iter()
            .filter(|finding| finding["change"] != "existing")
            .filter(|finding| match config.check.health_fail_on {
                HealthFailOn::Never => false,
                HealthFailOn::Critical => finding["severity"] == "error",
                HealthFailOn::Warning => finding["severity"] != "info",
            })
            .filter_map(|finding| {
                serde_json::from_value::<health::HealthFinding>(finding.clone()).ok()
            })
            .map(|finding| finding.line_text())
            .collect::<Vec<_>>();
        if failing.is_empty() {
            let label = match report.findings.len() {
                0 => "Health checks passed".to_string(),
                1 => "Health checks passed, with 1 finding to look at".to_string(),
                count => format!("Health checks passed, with {count} findings to look at"),
            };
            return Ok(CheckStepResult::passed(
                report,
                &label,
                "health",
                duration_ms,
            ));
        }
        let mut report = report;
        report.status = "failed".to_string();
        report.summary = format!(
            "{} code health finding{}{} at or above the level of [check] health_fail_on",
            failing.len(),
            if failing.len() == 1 { "" } else { "s" },
            compared
                .as_deref()
                .map(|rev| format!(" new or worse since {rev}"))
                .unwrap_or_default()
        );
        let summary = format!("Found {}.", report.summary);
        return Ok(CheckStepResult::failed(
            report,
            "Health checks failed",
            "health",
            duration_ms,
            failing,
            summary,
        ));
    }
    Ok(CheckStepResult::failed(
        report.clone(),
        "Health checks failed",
        "health",
        duration_ms,
        Vec::new(),
        report.summary,
    ))
}

/// What health findings are compared with: `[check] health_compare`, or
/// else the project's main branch, when the project is a Git repository
/// that has one. `""` compares with nothing.
fn health_compare_rev(context: &ProjectContext, config: &GdsuiteConfig) -> Option<String> {
    if let Some(rev) = &config.check.health_compare {
        return (!rev.trim().is_empty()).then(|| rev.clone());
    }
    let exists = |rev: &str| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&context.root)
            .args([
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{rev}^{{commit}}"),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    [
        "origin/HEAD",
        "origin/main",
        "origin/master",
        "main",
        "master",
    ]
    .into_iter()
    .find(|rev| exists(rev))
    .map(ToString::to_string)
}

fn run_test_step_with_args(context: &ProjectContext, forwarded: Vec<String>) -> Result<StepReport> {
    let started = Instant::now();
    match test(
        context,
        ForwardReportArgs {
            report: Some("text".to_string()),
            godot: GodotArgs { godot_exe: None },
            args: forwarded,
        },
    ) {
        Ok(()) => Ok(StepReport::ok(
            "test",
            started.elapsed().as_millis(),
            "tests passed",
        )),
        Err(error) => Ok(StepReport::failed(
            "test",
            started.elapsed().as_millis(),
            display_error(&error),
        )),
    }
}

fn bundle_summary_path(context: &ProjectContext) -> PathBuf {
    context
        .root
        .join(tooling::GDHEALTH_ARTIFACT_DIR)
        .join("summary.txt")
}

fn run_health_step(context: &ProjectContext, forwarded: Vec<String>) -> Result<StepReport> {
    let started = Instant::now();
    let toolchain = load_toolchain_or_error(context)?;
    let args = default_health_args(&load_runtime_config(context)?, forwarded);
    let health_json = context
        .root
        .join(tooling::GDHEALTH_ARTIFACT_DIR)
        .join("health.json");
    let written = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    let written_before = written(&health_json);
    let summary_before = written(&bundle_summary_path(context));

    let output = process::run(&toolchain.gdhealth, &args, &context.root)
        .map_err(|error| command_error(EXIT_TOOLCHAIN_ERROR, error.to_string()))?;
    let bundle_dir = context.root.join(tooling::GDHEALTH_ARTIFACT_DIR);
    let summary_path = bundle_summary_path(context);
    let mut artifacts = Vec::new();

    for (name, path) in [
        ("summary", summary_path.clone()),
        ("health_json", bundle_dir.join("health.json")),
    ] {
        if path.exists() {
            artifacts.push(ArtifactRef {
                name: name.to_string(),
                path: path.display().to_string(),
            });
        }
    }

    // A summary left by an earlier run would hide why this one failed, such
    // as a revision `--compare` cannot find.
    let bundle_summary = (written(&summary_path) > summary_before)
        .then(|| read_trimmed_file_if_exists(&summary_path))
        .flatten();
    let summary = if output.status.success() {
        if artifacts.is_empty() {
            "health passed".to_string()
        } else {
            format!("health passed; artifacts in {}", bundle_dir.display())
        }
    } else if let Some(bundle_summary) = bundle_summary {
        bundle_summary
    } else if !output.stderr.trim().is_empty() {
        output.stderr.trim().to_string()
    } else if !output.stdout.trim().is_empty() {
        output.stdout.trim().to_string()
    } else {
        "health failed".to_string()
    };

    // The findings of this run: an older report may be there, when the
    // arguments ask for something else than the report.
    let findings = if written(&health_json) > written_before {
        health::findings_of_report(&health_json)
    } else {
        Vec::new()
    };

    Ok(StepReport {
        name: "health".to_string(),
        status: if output.status.success() {
            "ok".to_string()
        } else {
            "failed".to_string()
        },
        duration_ms: started.elapsed().as_millis(),
        summary,
        findings: findings
            .iter()
            .map(serde_json::to_value)
            .collect::<serde_json::Result<Vec<_>>>()?,
        artifacts,
    })
}

fn read_trimmed_file_if_exists(path: &Path) -> Option<String> {
    let body = fs::read_to_string(path).ok()?;
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

fn finish_check_pipeline(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    report_mode: String,
    run: CheckRun,
) -> Result<()> {
    let steps = run.steps;
    let report = SuiteReport::from_steps(
        "check",
        context,
        steps.iter().map(|step| step.report.clone()).collect(),
    );
    if report_mode == "json" {
        print_and_store_report(context, config, "check", &report)?;
    } else {
        render_check_text_results(&steps);
    }

    if report.status == "failed" {
        return Err(command_error(
            run.execution_error.unwrap_or(EXIT_VALIDATION_ERROR),
            "check failed".to_string(),
        ));
    }
    Ok(())
}

fn render_check_text_results(steps: &[CheckStepResult]) {
    for step in steps {
        if step.report.status == "ok" {
            println!("pass: {}", step.success_message);
        } else {
            println!("error: {}", step.failure_message);
        }
        for line in &step.diagnostics {
            println!("{line}");
        }
        if !step.failure_summary.is_empty() {
            println!();
            println!("{}", step.failure_summary);
        }
    }
}

fn collect_nonempty_lines(stdout: &str, stderr: &str) -> Vec<String> {
    stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// What fails the format check, from `gdtidy fmt --check --format json`: the
/// files that would change, and files gdtidy could not format safely. Files
/// with a syntax error are left to the compile step, as in lint.
fn fmt_diagnostics(output: &process::ProcessOutput) -> Result<Vec<String>> {
    #[derive(serde::Deserialize)]
    struct Report {
        changed: Vec<String>,
        skipped: Vec<Skipped>,
    }
    #[derive(serde::Deserialize)]
    struct Skipped {
        path: String,
        reason: String,
        message: String,
    }
    let report: Report =
        serde_json::from_str(&output.stdout).map_err(|_| check_tool_error("gdtidy", output))?;
    Ok(report
        .changed
        .into_iter()
        .map(|path| format!("{path}: would be reformatted"))
        .chain(
            report
                .skipped
                .into_iter()
                .filter(|s| s.reason != "syntax-error")
                .map(|s| format!("{}: {}", s.path, s.message)),
        )
        .collect())
}

fn format_formatting_summary(diagnostics: &[String]) -> String {
    let count = diagnostics.len();
    if count == 1 {
        "Found formatting issues in 1 file".to_string()
    } else {
        format!("Found formatting issues in {count} files")
    }
}

fn lint_diagnostics(report: &JsonLintReport) -> Vec<String> {
    let mut diagnostics = report
        .findings
        .iter()
        .map(|finding| {
            format!(
                "{}:{}:{}: {}[{}]: {}",
                finding.file,
                finding.line,
                finding.column,
                finding.severity,
                finding.rule.as_deref().unwrap_or("lint"),
                finding.message
            )
        })
        .collect::<Vec<_>>();
    diagnostics.extend(report.stderr.iter().cloned());
    diagnostics
}

fn lint_failure_summary(report: &JsonLintReport) -> String {
    let count = report.findings.len();
    let noun = if count == 1 { "problem" } else { "problems" };
    let fixable = report.findings.iter().filter(|f| f.fixable).count();
    if fixable == 0 {
        let pronoun = if count == 1 { "it" } else { "them" };
        format!("Found {count} lint {noun}. Fix {pronoun} and rerun `gdsuite check`.")
    } else if fixable == count {
        format!("Found {count} lint {noun}. Run `gdsuite check --fix` to fix them.")
    } else {
        format!(
            "Found {count} lint {noun}, {fixable} fixable with `gdsuite check --fix`. Fix the others and rerun `gdsuite check`."
        )
    }
}

fn compile_failure_summary(diagnostics: &[String]) -> String {
    let count = |kind: &str| {
        diagnostics
            .iter()
            .filter(|line| line.contains(&format!(": {kind}[")))
            .count()
    };
    // Warnings fail the step only with [compile] warnings_as_errors.
    match (count("error"), count("warning")) {
        (0, 0) => "gdcompile could not run. See the message above.".to_string(),
        (0, 1) => {
            "Found 1 warning, which [compile] warnings_as_errors makes fail the check. Fix it and rerun `gdsuite check`.".to_string()
        }
        (0, warnings) => format!(
            "Found {warnings} warnings, which [compile] warnings_as_errors makes fail the check. Fix them and rerun `gdsuite check`."
        ),
        (1, _) => "Found 1 error. Fix it and rerun `gdsuite check`.".to_string(),
        (errors, _) => format!("Found {errors} errors. Fix them and rerun `gdsuite check`."),
    }
}

/// `json` with every character past ASCII written as a `\u` escape: the
/// same JSON, which no reader can decode with the wrong code page. Godot's
/// `OS.execute` on Windows can read a program's output as the system code
/// page, which turns `→` into `â†’`.
pub(crate) fn ascii_json(json: String) -> String {
    if json.is_ascii() {
        return json;
    }
    let mut out = String::with_capacity(json.len() + 16);
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

fn print_and_store_report(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    command: &str,
    report: &SuiteReport,
) -> Result<()> {
    let json = ascii_json(serde_json::to_string_pretty(report)?);
    println!("{json}");
    write_report_artifacts(context, config, command, &json)?;
    Ok(())
}

fn write_report_artifacts(
    context: &ProjectContext,
    config: &GdsuiteConfig,
    command: &str,
    json: &str,
) -> Result<()> {
    let dir = context.root.join(&config.reports.artifacts_dir);
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create report directory {}", dir.display()))?;
    fs::write(dir.join(format!("{command}.json")), json)
        .with_context(|| format!("failed to write {} report", command))?;
    fs::write(dir.join("latest.json"), json)
        .with_context(|| format!("failed to write latest report in {}", dir.display()))?;
    Ok(())
}

fn report_path(context: &ProjectContext, config: &GdsuiteConfig, name: &str) -> PathBuf {
    let dir = context.root.join(&config.reports.artifacts_dir);
    if name == "latest" {
        return dir.join("latest.json");
    }
    dir.join(format!("{name}.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SuiteReport {
    status: String,
    command: String,
    project_root: String,
    duration_ms: u128,
    steps: Vec<StepReport>,
}

impl SuiteReport {
    fn from_steps(command: &str, context: &ProjectContext, steps: Vec<StepReport>) -> Self {
        let duration_ms = steps.iter().map(|step| step.duration_ms).sum();
        let status = if steps.iter().any(|step| step.status == "failed") {
            "failed"
        } else {
            "ok"
        };

        Self {
            status: status.to_string(),
            command: command.to_string(),
            project_root: context.root.display().to_string(),
            duration_ms,
            steps,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StepReport {
    name: String,
    status: String,
    duration_ms: u128,
    summary: String,
    findings: Vec<serde_json::Value>,
    artifacts: Vec<ArtifactRef>,
}

impl StepReport {
    fn ok(name: &str, duration_ms: u128, summary: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            status: "ok".to_string(),
            duration_ms,
            summary: summary.into(),
            findings: Vec::new(),
            artifacts: Vec::new(),
        }
    }

    fn failed(name: &str, duration_ms: u128, summary: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            status: "failed".to_string(),
            duration_ms,
            summary: summary.into(),
            findings: Vec::new(),
            artifacts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArtifactRef {
    name: String,
    path: String,
}

#[cfg(test)]
mod tests {
    use super::ascii_json;

    #[test]
    fn ascii_json_is_the_same_json_in_ascii() {
        let value = serde_json::json!({"hint": "a.gd → b.gd (for › if) 130–162 🎮"});
        let json = ascii_json(serde_json::to_string(&value).unwrap());
        assert!(json.is_ascii());
        let escape = |units: &str| {
            units
                .split(' ')
                .map(|unit| format!("{}u{unit}", '\\'))
                .collect::<String>()
        };
        assert!(json.contains(&escape("2192")));
        assert!(json.contains(&escape("d83c dfae")));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap(),
            value
        );
    }
}
