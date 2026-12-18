use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GdsuiteConfig {
    #[serde(default)]
    pub project: ProjectConfig,
    #[serde(default)]
    pub tools: ToolsConfig,
    #[serde(default)]
    pub commands: CommandsConfig,
    #[serde(default)]
    pub reports: ReportsConfig,
    #[serde(default)]
    pub check: CheckConfig,
    #[serde(default)]
    pub compile: CompileConfig,
    #[serde(default)]
    pub map: MapConfig,
}

/// `[map]`: the editor's map of the project.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MapConfig {
    /// Groups of one's own, by name: the folders, files or patterns (`*`,
    /// `**`) of their scripts and files, from the project's root. A file in
    /// several is in the one whose matching entry is the longest.
    #[serde(default)]
    pub groups: std::collections::BTreeMap<String, Vec<String>>,
}

/// `[compile]`: what `gdsuite compile`, the check's compile step and the
/// editor report, on top of the warnings Godot's project settings turn on.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompileConfig {
    /// Also report method and property accesses the compiler can't verify.
    #[serde(default)]
    pub strict: bool,
}

impl GdsuiteConfig {
    /// The gdcompile flags for `gdsuite compile`, but those already in
    /// `args`: `--strict`, and `--warnings-as-errors` when warnings fail
    /// the compile step.
    pub fn compile_flags(&self, args: &[String]) -> Vec<String> {
        let no_warnings = args.iter().any(|arg| arg == "--no-warnings");
        let warnings_fail = self.fail_on(&CheckStep::Compile, None) == FailOn::Warning;
        [
            (self.compile.strict, "--strict"),
            (warnings_fail && !no_warnings, "--warnings-as-errors"),
        ]
        .into_iter()
        .filter(|(on, flag)| *on && !args.iter().any(|arg| arg == flag))
        .map(|(_, flag)| flag.to_string())
        .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_root")]
    pub root: String,
    pub godot_exe: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolsConfig {
    #[serde(default = "default_gdtest_source")]
    pub gdtest_source: String,
    #[serde(default = "default_gdhealth_source")]
    pub gdhealth_source: String,
    #[serde(default = "default_gdcompile_source")]
    pub gdcompile_source: String,
    #[serde(default = "default_gdtidy_source")]
    pub gdtidy_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandsConfig {
    #[serde(default = "default_test_target")]
    pub default_test_target: String,
    #[serde(default = "default_health_subcommand")]
    pub default_health_subcommand: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportsConfig {
    #[serde(default = "default_report_format")]
    pub default: String,
    #[serde(default = "default_artifacts_dir")]
    pub artifacts_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckConfig {
    #[serde(default = "default_check_steps")]
    pub steps: Vec<CheckStep>,
    /// What fails the check: errors, by default. Each step can say
    /// otherwise with its own `<step>_fail_on`.
    #[serde(default)]
    pub fail_on: FailOn,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fmt_fail_on: Option<FailOn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lint_fail_on: Option<FailOn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compile_fail_on: Option<FailOn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_fail_on: Option<FailOn>,
    /// A revision health findings are compared with: only those new or
    /// worse since then can fail the check. Left out, or `""`, none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_compare: Option<String>,
}

/// The findings that fail a step: `error` ones, `warning` ones too (and
/// unformatted scripts), or `never` any.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "lowercase")]
pub enum FailOn {
    Never,
    #[default]
    Error,
    Warning,
}

impl FailOn {
    /// Whether a finding of `severity` (`error`, `warning` or `info`) fails.
    pub fn fails(self, severity: &str) -> bool {
        match self {
            FailOn::Never => false,
            FailOn::Error => severity == "error",
            FailOn::Warning => severity == "error" || severity == "warning",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "never" => Some(FailOn::Never),
            "error" => Some(FailOn::Error),
            "warning" => Some(FailOn::Warning),
            _ => None,
        }
    }
}

impl GdsuiteConfig {
    /// What fails `step`: its own setting, or else `[check] fail_on`.
    /// `--fail-on` overrides them all.
    pub fn fail_on(&self, step: &CheckStep, cli: Option<FailOn>) -> FailOn {
        if let Some(cli) = cli {
            return cli;
        }
        let check = &self.check;
        let own = match step {
            CheckStep::Fmt => check.fmt_fail_on,
            CheckStep::Lint => check.lint_fail_on,
            CheckStep::Compile => check.compile_fail_on,
            CheckStep::Health => check.health_fail_on,
            CheckStep::Test => None,
        };
        own.unwrap_or(check.fail_on)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CheckStep {
    Fmt,
    Lint,
    Compile,
    Test,
    Health,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Manifest {
    pub godot_exe: Option<PathBuf>,
    pub gdtidy: Option<PathBuf>,
    pub gdtest: Option<PathBuf>,
    pub gdhealth: Option<PathBuf>,
    pub gdcompile: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub suite: ReleaseSuite,
    pub tools: ReleaseTools,
    pub contracts: ReleaseContracts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseSuite {
    pub version: String,
    pub manifest_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseTools {
    pub gdtest: ReleaseTool,
    pub gdhealth: ReleaseTool,
    pub gdcompile: ReleaseTool,
    pub gdtidy: ReleaseTool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseTool {
    pub acquire: ToolAcquireSpec,
    pub tested: String,
}

impl ReleaseTool {
    /// The version this gdsuite was tested with, such as `0.2.6`.
    pub fn version(&self) -> &str {
        self.tested.trim_start_matches("==")
    }
}

impl ReleaseManifest {
    /// The tool entry for `name`, or `None` for a tool the suite does not pin.
    pub fn tool(&self, name: &str) -> Option<&ReleaseTool> {
        match name {
            "gdtest" => Some(&self.tools.gdtest),
            "gdhealth" => Some(&self.tools.gdhealth),
            "gdcompile" => Some(&self.tools.gdcompile),
            "gdtidy" => Some(&self.tools.gdtidy),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseContracts {
    pub gdtest: GdtestContract,
    pub gdhealth: GdhealthContract,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GdtestContract {
    pub required_harness: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GdhealthContract {
    pub required_schema_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolAcquireSpec {
    Crate {
        #[serde(rename = "crate")]
        crate_name: String,
        version: String,
    },
    Path {
        path: String,
    },
    Git {
        url: String,
        rev: String,
        subdir: Option<String>,
    },
    GithubRelease {
        url: String,
    },
    GithubReleaseRepo {
        owner: String,
        repo: String,
        tag: String,
    },
    /// Built into gdsuite: nothing to download or build.
    Bundled,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolPolicy {
    pub tested: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledState {
    pub suite_version: String,
    pub manifest_version: u32,
    pub tools: InstalledToolsState,
    pub contracts: InstalledContractsState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledToolsState {
    pub gdtest: InstalledToolState,
    pub gdhealth: InstalledToolState,
    pub gdcompile: InstalledToolState,
    pub gdtidy: InstalledToolState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledToolState {
    pub requested: ToolAcquireSpec,
    pub resolved_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstalledContractsState {
    pub gdtest_harness_version: Option<String>,
    pub gdhealth_schema_version: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CompatibilityVerdict {
    Ok,
    Warning,
    Error,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            root: default_root(),
            godot_exe: None,
        }
    }
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            gdtest_source: default_gdtest_source(),
            gdhealth_source: default_gdhealth_source(),
            gdcompile_source: default_gdcompile_source(),
            gdtidy_source: default_gdtidy_source(),
        }
    }
}

/// The tools gdsuite installs, with the key of each one's source in `[tools]`.
pub const TOOL_NAMES: [&str; 4] = ["gdtest", "gdhealth", "gdcompile", "gdtidy"];

impl ToolsConfig {
    pub fn source(&self, tool: &str) -> &str {
        match tool {
            "gdtest" => &self.gdtest_source,
            "gdhealth" => &self.gdhealth_source,
            "gdcompile" => &self.gdcompile_source,
            "gdtidy" => &self.gdtidy_source,
            _ => panic!("unknown tool {tool}"),
        }
    }

    /// The sources that differ from the ones this gdsuite was tested with:
    /// a project pins or builds these tools itself. The others follow gdsuite.
    pub fn pinned(&self) -> Vec<(&'static str, &str)> {
        let defaults = Self::default();
        TOOL_NAMES
            .into_iter()
            .filter(|tool| self.source(tool) != defaults.source(tool))
            .map(|tool| (tool, self.source(tool)))
            .collect()
    }
}

impl Default for CommandsConfig {
    fn default() -> Self {
        Self {
            default_test_target: default_test_target(),
            default_health_subcommand: default_health_subcommand(),
        }
    }
}

impl Default for ReportsConfig {
    fn default() -> Self {
        Self {
            default: default_report_format(),
            artifacts_dir: default_artifacts_dir(),
        }
    }
}

impl Default for CheckConfig {
    fn default() -> Self {
        Self {
            steps: default_check_steps(),
            fail_on: FailOn::default(),
            fmt_fail_on: None,
            lint_fail_on: None,
            compile_fail_on: None,
            health_fail_on: None,
            health_compare: None,
        }
    }
}

impl GdsuiteConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read config {}", path.display()))?;
        let value: toml::Value = toml::from_str(&text)
            .with_context(|| format!("failed to parse config {}", path.display()))?;
        reject_legacy_sections(path, &value)?;
        warn_unknown_keys(path, &value);
        value
            .try_into()
            .with_context(|| format!("failed to parse config {}", path.display()))
    }

    pub fn write_if_missing(path: &Path, godot_exe: Option<&Path>) -> Result<()> {
        if path.exists() {
            return Ok(());
        }

        fs::write(path, default_config_template(godot_exe))
            .with_context(|| format!("failed to write config {}", path.display()))
    }
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read manifest {}", path.display()))?;
        serde_json::from_str(&text)
            .with_context(|| format!("failed to parse manifest {}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        fs::write(path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("failed to write manifest {}", path.display()))
    }
}

impl ReleaseManifest {
    pub fn bundled() -> &'static Self {
        static RELEASE_MANIFEST: OnceLock<ReleaseManifest> = OnceLock::new();
        RELEASE_MANIFEST.get_or_init(|| {
            toml::from_str(include_str!("../.gdsuite-release.toml"))
                .expect("bundled release manifest must parse")
        })
    }
}

impl InstalledState {
    #[allow(dead_code)]
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read installation state {}", path.display()))?;
        serde_json::from_str(&text)
            .with_context(|| format!("failed to parse installation state {}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        fs::write(path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("failed to write installation state {}", path.display()))
    }
}

impl ToolAcquireSpec {
    pub fn render_requested(&self) -> String {
        match self {
            Self::Crate {
                crate_name,
                version,
            } => format!("crate:{crate_name}@{version}"),
            Self::Path { path } => format!("path:{path}"),
            Self::Git { url, rev, subdir } => {
                if let Some(subdir) = subdir {
                    format!("git:{url}?rev={rev}&subdir={subdir}")
                } else {
                    format!("git:{url}?rev={rev}")
                }
            }
            Self::GithubRelease { url } => format!("github:{url}"),
            Self::GithubReleaseRepo { owner, repo, tag } => {
                format!("github:{owner}/{repo}@{tag}")
            }
            Self::Bundled => "bundled".to_string(),
        }
    }
}

/// The keys of gdtidy's `[lint]` section.
const LINT_KEYS: &[&str] = &["disable", "enable", "exclude", "rules"];

/// The keys of gdhealth's `[health]` section: gdhealth.toml's sections.
const HEALTH_KEYS: &[&str] = &[
    "project",
    "discovery",
    "groups",
    "thresholds",
    "policy",
    "git",
    "refactoring",
    "duplication",
];

/// Whether a `[lint]` or `[health]` section has the shape gdsuite 0.1 gave
/// it (`[lint] line_length`, `[health] command`), not the tool's.
pub fn is_legacy_tool_section(name: &str, value: &toml::Value) -> bool {
    let known = match name {
        "lint" => LINT_KEYS,
        "health" => HEALTH_KEYS,
        _ => return false,
    };
    value
        .as_table()
        .is_some_and(|table| table.keys().any(|key| !known.contains(&key.as_str())))
}

fn reject_legacy_sections(path: &Path, value: &toml::Value) -> Result<()> {
    let Some(table) = value.as_table() else {
        return Ok(());
    };

    let legacy = [
        (
            "lint",
            "[lint] now holds gdtidy's settings (`disable`, `enable`, `exclude`, `rules`)",
        ),
        (
            "health",
            "[health] now holds gdhealth's settings, with the sections of gdhealth.toml",
        ),
        (
            "gdtest",
            "create `gdtest.toml` with your native gdtest settings",
        ),
        (
            "gdhealth",
            "create `gdhealth.toml` with your native gdhealth settings",
        ),
        (
            "fix",
            "remove suite-owned fixers; use the delegated tool behavior instead",
        ),
    ]
    .into_iter()
    .filter(|(key, _)| {
        table.get(*key).is_some_and(|section| {
            !matches!(*key, "lint" | "health") || is_legacy_tool_section(key, section)
        })
    })
    .collect::<Vec<_>>();

    if legacy.is_empty() {
        return Ok(());
    }

    let guidance = legacy
        .into_iter()
        .map(|(key, message)| format!("[{key}] is no longer supported: {message}"))
        .collect::<Vec<_>>()
        .join("; ");
    Err(anyhow!(
        "unsupported legacy sections in {}: {}",
        path.display(),
        guidance
    ))
}

/// gdsuite's sections and their keys, and the sections each tool reads
/// itself (`None`: the tool checks their keys).
const KNOWN_SECTIONS: [(&str, Option<&[&str]>); 12] = [
    ("project", Some(&["root", "godot_exe"])),
    (
        "tools",
        Some(&[
            "gdtest_source",
            "gdhealth_source",
            "gdcompile_source",
            "gdtidy_source",
        ]),
    ),
    (
        "commands",
        Some(&["default_test_target", "default_health_subcommand"]),
    ),
    ("reports", Some(&["default", "artifacts_dir"])),
    (
        "check",
        Some(&[
            "steps",
            "fail_on",
            "fmt_fail_on",
            "lint_fail_on",
            "compile_fail_on",
            "health_fail_on",
            "health_compare",
        ]),
    ),
    ("compile", Some(&["strict"])),
    ("map", Some(&["groups"])),
    (
        "editor",
        Some(&[
            "autofix",
            "tests",
            "check_format",
            "check_lint",
            "check_compile",
            "check_health",
            "check_on_save",
            "test_on_save",
            "underline",
            "compile_in_code",
            "unused",
            "run_on_errors",
            // Older names, still read by the editor addon.
            "format_on_save",
            "lint_on_save",
            "run_tests_on_save",
            "warn_before_play",
            "stop_play_on_errors",
            // No longer read: the editor addon has no Find Usages any more,
            // and the rest are always there.
            "find_usages",
            "rename",
            "quick_fixes",
            "hover",
            "typing_in_status_bar",
        ]),
    ),
    ("fmt", None),
    ("lint", None),
    ("test", None),
    ("health", None),
];

/// The sections and keys of `value` that nothing reads, such as a misspelt
/// `[heatlh.thresholds]`, as `section` or `section.key`.
pub fn unknown_keys(value: &toml::Value) -> Vec<String> {
    let Some(table) = value.as_table() else {
        return Vec::new();
    };
    let mut unknown = Vec::new();
    for (section, body) in table {
        match KNOWN_SECTIONS.iter().find(|(name, _)| name == section) {
            None => unknown.push(section.clone()),
            Some((_, Some(keys))) => {
                if let Some(body) = body.as_table() {
                    unknown.extend(
                        body.keys()
                            .filter(|key| !keys.contains(&key.as_str()))
                            .map(|key| format!("{section}.{key}")),
                    );
                }
            }
            Some((_, None)) => {}
        }
    }
    unknown
}

/// Warn, once per run, about what [`unknown_keys`] finds: gdsuite would
/// otherwise ignore it without a word.
fn warn_unknown_keys(path: &Path, value: &toml::Value) {
    static WARNED: std::sync::Once = std::sync::Once::new();
    let unknown = unknown_keys(value);
    if unknown.is_empty() {
        return;
    }
    WARNED.call_once(|| {
        eprintln!(
            "warning: {} has settings nothing reads: {}. Check their spelling; the keys are listed at https://q-rault.github.io/gdsuite/reference/gdsuite-toml",
            path.display(),
            unknown.join(", ")
        );
    });
}

fn default_root() -> String {
    ".".to_string()
}

fn default_gdtest_source() -> String {
    ReleaseManifest::bundled()
        .tools
        .gdtest
        .acquire
        .render_requested()
}

fn default_gdhealth_source() -> String {
    ReleaseManifest::bundled()
        .tools
        .gdhealth
        .acquire
        .render_requested()
}

fn default_gdcompile_source() -> String {
    ReleaseManifest::bundled()
        .tools
        .gdcompile
        .acquire
        .render_requested()
}

fn default_gdtidy_source() -> String {
    ReleaseManifest::bundled()
        .tools
        .gdtidy
        .acquire
        .render_requested()
}

fn default_test_target() -> String {
    "test/".to_string()
}

fn default_health_subcommand() -> String {
    "health".to_string()
}

fn default_report_format() -> String {
    "text".to_string()
}

fn default_artifacts_dir() -> PathBuf {
    PathBuf::from("reports/gdsuite")
}

fn default_check_steps() -> Vec<CheckStep> {
    vec![
        CheckStep::Fmt,
        CheckStep::Lint,
        CheckStep::Compile,
        CheckStep::Health,
    ]
}

fn default_config_template(godot_exe: Option<&Path>) -> String {
    let godot_exe = godot_exe
        .map(|path| {
            format!(
                "godot_exe = \"{}\"\n",
                path.display().to_string().replace('\\', "\\\\")
            )
        })
        .unwrap_or_default();

    format!(
        r#"[project]
root = "."
{godot_exe}
# The tools are built into gdsuite: updating gdsuite updates them. To use
# another build of a tool instead, add a [tools] section:
# https://q-rault.github.io/gdsuite/reference/gdsuite-toml

[commands]
default_test_target = "test/"
default_health_subcommand = "health"

[reports]
default = "text"
artifacts_dir = "reports/gdsuite"

[check]
steps = ["fmt", "lint", "compile", "health"]
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_github_release_repo_render_requested() {
        let spec = ToolAcquireSpec::GithubReleaseRepo {
            owner: "q-rault".to_string(),
            repo: "gdtest".to_string(),
            tag: "v0.1.0".to_string(),
        };
        assert_eq!(spec.render_requested(), "github:q-rault/gdtest@v0.1.0");
    }

    #[test]
    fn fail_on_is_one_level_for_every_step_and_one_for_each() {
        let config: GdsuiteConfig = toml::from_str(
            "[check]
fail_on = \"warning\"
health_fail_on = \"never\"
",
        )
        .unwrap();
        assert_eq!(config.fail_on(&CheckStep::Lint, None), FailOn::Warning);
        assert_eq!(config.fail_on(&CheckStep::Health, None), FailOn::Never);
        let cli = Some(FailOn::Error);
        assert_eq!(config.fail_on(&CheckStep::Health, cli), FailOn::Error);
        assert_eq!(config.compile_flags(&[]), ["--warnings-as-errors"]);
        let none = config.compile_flags(&["--no-warnings".to_string()]);
        assert!(none.is_empty());
        let default = GdsuiteConfig::default();
        assert_eq!(default.fail_on(&CheckStep::Fmt, None), FailOn::Error);
        // gdhealth's own word is not one of these.
        let old = toml::from_str::<GdsuiteConfig>("[check]\nhealth_fail_on = \"critical\"\n");
        assert!(old.is_err());
    }

    #[test]
    fn unknown_keys_names_misspelt_sections_and_gdsuite_keys() {
        let value: toml::Value = toml::from_str(
            "[check]
steps = []
health_fail = \"warning\"

[heatlh.thresholds]
x = 1

[lint.rules.max-line-length]
max = 1

[editor]
lint_on_save = true
",
        )
        .unwrap();
        assert_eq!(unknown_keys(&value), ["check.health_fail", "heatlh"]);
    }

    #[test]
    fn every_setting_is_documented() {
        let docs = |page: &str| {
            std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("docs/content/docs")
                    .join(page),
            )
            .unwrap()
        };
        let reference = docs("reference/gdsuite-toml.mdx");
        let editor = docs("editor/settings.mdx");
        let mut missing = Vec::new();
        for (section, keys) in KNOWN_SECTIONS {
            if !reference.contains(&format!("[{section}]")) {
                missing.push(format!("[{section}]"));
            }
            for key in keys.unwrap_or_default() {
                let page = if section == "editor" {
                    &editor
                } else {
                    &reference
                };
                if !page.contains(&format!("`{key}`")) && !page.contains(&format!("] {key}`")) {
                    missing.push(format!("{section}.{key}"));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "gdsuite.toml reference or editor settings page lacks: {}",
            missing.join(", ")
        );
    }

    #[test]
    fn command_summaries_follow_check_defaults_and_known_settings() {
        let summaries: serde_json::Value =
            serde_json::from_str(include_str!("../docs/content/command-summaries.json")).unwrap();
        let defaults = GdsuiteConfig::default();
        assert_eq!(
            summaries["check"]["steps"],
            serde_json::to_value(defaults.check.steps).unwrap()
        );
        assert!(
            summaries["test"]["scope"]
                .as_str()
                .unwrap()
                .contains(&defaults.commands.default_test_target),
            "update the default test target in the test summary"
        );
        for (command, summary) in summaries.as_object().unwrap() {
            let settings = summary["config"].as_array().unwrap();
            assert!(!settings.is_empty(), "{command} has no settings");
            for setting in settings {
                let name = setting.as_str().unwrap();
                let (section, key) = name.split_once('.').unwrap_or((name, ""));
                assert!(
                    KNOWN_SECTIONS.iter().any(|(s, keys)| {
                        *s == section && (key.is_empty() || keys.is_some_and(|k| k.contains(&key)))
                    }),
                    "unknown setting in the {command} summary: {name}"
                );
            }
        }
    }

    #[test]
    fn the_init_template_has_no_unknown_keys() {
        let value: toml::Value = toml::from_str(&default_config_template(None)).unwrap();
        assert!(unknown_keys(&value).is_empty());
    }
}
