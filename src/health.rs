//! Code health findings, as gdsuite shows them: one shape with lint and the
//! compile check, so that editors list them all alike.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::Path,
};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::{process, script_map};

/// A gdhealth finding, in the shape of a `lint --report json` finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthFinding {
    pub file: String,
    pub line: usize,
    pub column: usize,
    /// `error` for what gdhealth calls critical, else `warning`.
    pub severity: String,
    pub message: String,
    pub rule: String,
    pub fixable: bool,
    /// The other scripts it is about: a cycle's, or the one depended on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<String>,
    /// What gdhealth suggests to do about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    /// Compared with an older revision: `new`, `worse` or `existing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    /// What to do about it, each with the line it is about when there is
    /// one: the biggest `match` of a complex function, the block of a long
    /// one that could be its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub text: String,
}

impl HealthFinding {
    /// The finding on one line, as `gdsuite lint` prints its own.
    pub fn line_text(&self) -> String {
        format!(
            "{}:{}:{}: {}[{}]: {}",
            self.file, self.line, self.column, self.severity, self.rule, self.message
        )
    }
}

/// What `gdsuite health --quick --report json` prints.
#[derive(Debug, Serialize)]
pub struct QuickReport {
    status: &'static str,
    success: bool,
    pub summary: String,
    pub findings: Vec<HealthFinding>,
    graph: Graph,
}

#[derive(Debug, Serialize)]
struct Graph {
    scripts: Vec<Script>,
    /// `[from, to, line, how]`: `from` uses `to`, by `extends`, `preload`,
    /// `load`, `class` (its class name), `autoload`, `scene`, `folder` or
    /// `path`.
    edges: Vec<(String, String, usize, &'static str)>,
    cycles: Vec<Vec<String>>,
    /// `[from, to, line, signal]`: `from` connects to `signal` of `to`.
    /// Only with the gdhealth built into gdsuite.
    signals: Vec<(String, String, usize, String)>,
    /// The scenes, resources and other files linked to the scripts, on the
    /// same map, and their links (see `script_map::files`).
    files: Vec<MapFile>,
    file_links: Vec<(String, String, usize, &'static str)>,
}

#[derive(Debug, Serialize)]
struct Script {
    path: String,
    group: Option<String>,
    lines: usize,
    #[serde(flatten)]
    map: MapPlace,
}

#[derive(Debug, Serialize)]
struct MapFile {
    path: String,
    kind: &'static str,
    #[serde(flatten)]
    map: MapPlace,
}

/// A script's or file's groups on the editor's map: its folder, the files it
/// is most linked to, and one's own group when there are some; its shape's
/// radius, and its place in the map of each grouping.
#[derive(Debug, Serialize)]
struct MapPlace {
    folder: String,
    cluster: String,
    radius: f64,
    place: (f64, f64),
    cluster_place: (f64, f64),
    #[serde(skip_serializing_if = "Option::is_none")]
    custom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    custom_place: Option<(f64, f64)>,
}

// gdhealth's reports; only the fields gdsuite uses.

#[derive(Debug, Deserialize)]
struct Report {
    #[serde(default)]
    policy_findings: Vec<Finding>,
}

#[derive(Debug, Deserialize)]
struct Finding {
    rule_id: String,
    severity: String,
    message: String,
    file: Option<String>,
    line: Option<usize>,
    #[serde(default)]
    related_files: Vec<String>,
    suggested_fix: Option<Suggestion>,
    change: Option<String>,
    #[serde(default)]
    hints: Vec<Hint>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind")]
enum Suggestion {
    BreakCycle {
        cut_edges: Vec<(String, String)>,
    },
    SplitFile {
        proposed_groups: Vec<Vec<String>>,
    },
    /// One a newer gdhealth makes.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Deserialize)]
struct GraphReport {
    files: Vec<GraphFile>,
    edges: Vec<GraphEdge>,
    cycles: Vec<Vec<String>>,
    /// Each script's community: those linked to each other more than to
    /// the rest.
    #[serde(default)]
    file_communities: Vec<Community>,
    /// Not in gdhealth's graph: from its metrics, when there are some.
    #[serde(skip)]
    signals: Vec<SignalConnection>,
}

#[derive(Debug, Deserialize)]
struct SignalConnection {
    from: String,
    to: String,
    signal: String,
    line: usize,
}

#[derive(Debug, Deserialize)]
struct Community {
    id: String,
    community_id: usize,
}

#[derive(Debug, Deserialize)]
struct GraphFile {
    path: String,
    group: Option<String>,
    line_count: usize,
}

#[derive(Debug, Deserialize)]
struct GraphEdge {
    from: String,
    to: String,
    line: usize,
    #[serde(default)]
    kind: String,
}

/// How a script uses another, in a word: gdhealth's edge kinds.
fn how(kind: &str) -> &'static str {
    match kind {
        "Extends" => "extends",
        "Preload" | "ConstPreload" => "preload",
        "Load" => "load",
        "ClassName" => "class",
        "Autoload" => "autoload",
        "Scene" | "PreloadScene" => "scene",
        "Folder" => "folder",
        _ => "path",
    }
}

/// Runs gdhealth without Git history, which takes most of its time and no
/// finding needs, and without writing the project's report.
/// `groups` are one's own groups for the map (see `script_map::custom_groups`).
pub fn quick(
    gdhealth: &Path,
    root: &Path,
    groups: &BTreeMap<String, Vec<String>>,
) -> Result<QuickReport> {
    let (report, graph) = if process::bundled_tool_name(gdhealth) == Some("gdhealth") {
        analyze_here(root)?
    } else {
        analyze_with(gdhealth, root)?
    };
    let scripts: Vec<String> = graph.files.iter().map(|file| file.path.clone()).collect();
    let files = script_map::files::project_files(root, &scripts);
    Ok(quick_report(report, graph, files, groups))
}

/// gdhealth built into gdsuite: one analysis, without starting a program.
fn analyze_here(root: &Path) -> Result<(Report, GraphReport)> {
    use clap::Parser as _;
    use gdhealth::cli::{Cli, Command};
    let root_text = root.to_string_lossy();
    let cli = Cli::try_parse_from(["gdhealth", "health", "--no-git", "--root", &root_text])?;
    let Command::Health(options) = cli.command else {
        unreachable!("parsed as `health`");
    };
    let config = gdhealth::config::Config::load_in(root)?;
    let artifacts = gdhealth::health::build_health_artifacts(&config, &options)?;
    // Read as gdhealth's JSON is, from the same fields.
    let report = serde_json::from_value(serde_json::to_value(&artifacts.health)?)
        .context("failed to read gdhealth's report")?;
    let mut graph: GraphReport = serde_json::from_value(serde_json::to_value(&artifacts.graph)?)
        .context("failed to read gdhealth's graph")?;
    graph.signals = serde_json::from_value(serde_json::to_value(
        &artifacts.metrics.signal_flow.connections,
    )?)
    .context("failed to read gdhealth's signals")?;
    Ok((report, graph))
}

/// Another gdhealth: its report and its graph, from two runs.
fn analyze_with(gdhealth: &Path, root: &Path) -> Result<(Report, GraphReport)> {
    let run = |args: &[&str]| -> Result<String> {
        let args = args.iter().map(ToString::to_string).collect::<Vec<_>>();
        let output = process::run(gdhealth, &args, root)?;
        if !output.status.success() {
            return Err(anyhow!(
                "gdhealth {}: {}",
                process::describe_exit(output.status.code()),
                output.stderr.trim()
            ));
        }
        Ok(output.stdout)
    };

    // gdhealth prints this report to a file only.
    let path = std::env::temp_dir().join(format!("gdsuite-health-{}.json", std::process::id()));
    let shown = path.display().to_string();
    let ran = run(&["health", "--no-git", "--format", "json", "--output", &shown]);
    let report = ran
        .and_then(|_| fs::read_to_string(&path).with_context(|| format!("failed to read {shown}")));
    let _ = fs::remove_file(&path);
    let report: Report =
        serde_json::from_str(&report?).context("failed to read gdhealth's report")?;
    let graph: GraphReport = serde_json::from_str(&run(&["graph", "--format", "json"])?)
        .context("failed to read gdhealth's graph")?;
    Ok((report, graph))
}

/// The radius of a file's shape on the map, at 100%.
fn file_radius(kind: &str) -> f64 {
    match kind {
        "scene" => 5.5,
        "resource" => 4.5,
        _ => 4.0,
    }
}

fn quick_report(
    report: Report,
    graph: GraphReport,
    files: script_map::files::ProjectFiles,
    groups: &BTreeMap<String, Vec<String>>,
) -> QuickReport {
    let findings = findings(report);
    let errors = findings.iter().filter(|f| f.severity == "error").count();
    let summary = format!(
        "{errors} critical, {} other code health findings in {} scripts",
        findings.len() - errors,
        graph.files.len()
    );
    // A script that loads itself is no loop between scripts. One that uses
    // another in several places is one arrow, from the first.
    let edges: BTreeSet<_> = graph
        .edges
        .into_iter()
        .filter(|edge| edge.from != edge.to)
        .map(|edge| (edge.from, edge.to, edge.line, how(&edge.kind)))
        .collect();
    let mut edges: Vec<_> = edges.into_iter().collect();
    edges.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let signals = (graph.signals.into_iter())
        .map(|link| (link.from, link.to, link.line, link.signal))
        .collect();
    // The scripts, then the other files: one map for all.
    let script_count = graph.files.len();
    let paths: Vec<String> = (graph.files.iter().map(|file| file.path.clone()))
        .chain(files.files.iter().map(|(path, _)| path.clone()))
        .collect();
    let index: HashMap<&str, usize> = (paths.iter().enumerate())
        .map(|(i, path)| (path.as_str(), i))
        .collect();
    let script_links = edges.iter().map(|(from, to, ..)| (from, to));
    let file_links = files.links.iter().map(|(from, to, ..)| (from, to));
    let links: Vec<(usize, usize)> = script_links
        .chain(file_links)
        .filter_map(|(from, to)| Some((*index.get(from.as_str())?, *index.get(to.as_str())?)))
        .collect();
    let mut linked = vec![false; paths.len()];
    for &(from, to) in &links {
        linked[from] = true;
        linked[to] = true;
    }
    let community: HashMap<&str, usize> = (graph.file_communities.iter())
        .map(|item| (item.id.as_str(), item.community_id))
        .collect();
    let mut communities: Vec<Option<usize>> = (paths.iter())
        .map(|path| community.get(path.as_str()).copied())
        .collect();
    // A file is in the community of most of the files it is linked to: the
    // scripts first, then the scenes holding them.
    for _ in 0..2 {
        let mut votes: Vec<HashMap<usize, usize>> = vec![HashMap::new(); paths.len()];
        for &(from, to) in &links {
            for (file, other) in [(from, to), (to, from)] {
                if file >= script_count
                    && communities[file].is_none()
                    && let Some(id) = communities[other]
                {
                    *votes[file].entry(id).or_default() += 1;
                }
            }
        }
        for (file, votes) in votes.into_iter().enumerate() {
            let most = votes
                .into_iter()
                .max_by_key(|&(id, count)| (count, std::cmp::Reverse(id)));
            if let Some((id, _)) = most {
                communities[file] = Some(id);
            }
        }
    }
    let folders = script_map::folders(&paths);
    let clusters = script_map::clusters(&communities, &folders, &linked);
    let radii: Vec<f64> = (graph.files.iter())
        .map(|file| script_map::radius(file.line_count))
        .chain(files.files.iter().map(|(_, kind)| file_radius(kind)))
        .collect();
    let numbers = |names: &[String]| -> Vec<usize> {
        let mut number: HashMap<&str, usize> = HashMap::new();
        (names.iter())
            .map(|name| {
                let next = number.len();
                *number.entry(name.as_str()).or_insert(next)
            })
            .collect()
    };
    let places = script_map::places(&numbers(&folders), &radii, &links);
    let cluster_places = script_map::places(&numbers(&clusters), &radii, &links);
    let (custom, custom_places) = if groups.is_empty() {
        (vec![None; paths.len()], vec![None; paths.len()])
    } else {
        let custom = script_map::custom_groups(&paths, groups);
        let places = script_map::places(&numbers(&custom), &radii, &links);
        (
            custom.into_iter().map(Some).collect(),
            places.into_iter().map(Some).collect(),
        )
    };
    let mut map = (folders.into_iter().zip(clusters).zip(radii))
        .zip(places.into_iter().zip(cluster_places))
        .zip(custom.into_iter().zip(custom_places))
        .map(
            |((((folder, cluster), radius), (place, cluster_place)), (custom, custom_place))| {
                MapPlace {
                    folder,
                    cluster,
                    radius: (radius * 10.0).round() / 10.0,
                    place,
                    cluster_place,
                    custom,
                    custom_place,
                }
            },
        );
    let script_places: Vec<MapPlace> = map.by_ref().take(script_count).collect();
    let map_files = (files.files.into_iter().zip(map))
        .map(|((path, kind), map)| MapFile { path, kind, map })
        .collect();
    QuickReport {
        status: "ok",
        success: true,
        summary,
        findings,
        graph: Graph {
            scripts: graph
                .files
                .into_iter()
                .zip(script_places)
                .map(|(file, map)| Script {
                    path: file.path,
                    group: file.group,
                    lines: file.line_count,
                    map,
                })
                .collect(),
            edges,
            cycles: graph.cycles.into_iter().filter(|c| c.len() > 1).collect(),
            signals,
            files: map_files,
            file_links: files.links,
        },
    }
}

/// The findings of the `health.json` gdhealth wrote at `path`; none when it
/// can't be read.
pub fn findings_of_report(path: &Path) -> Vec<HealthFinding> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Report>(&text).ok())
        .map(findings)
        .unwrap_or_default()
}

fn findings(report: Report) -> Vec<HealthFinding> {
    report
        .policy_findings
        .into_iter()
        .filter_map(convert)
        .collect()
}

/// gdhealth's rules for what lint checks already: one script's length
/// (gdtidy's `max-file-lines`) and a function's parameters
/// (`function-arguments-number`). A limit that needs only the file is
/// lint's, which reports it as you type and can be silenced on its line;
/// code health keeps what needs the whole project or its history.
const LINT_OWNED_RULES: &[&str] = &["file_lines_threshold", "parameters_threshold"];

fn convert(finding: Finding) -> Option<HealthFinding> {
    if LINT_OWNED_RULES.contains(&finding.rule_id.as_str()) {
        return None;
    }
    let file = finding.file?;
    if finding.rule_id == "cycle_detected"
        && finding.related_files.iter().all(|related| *related == file)
    {
        return None;
    }
    Some(HealthFinding {
        line: finding.line.unwrap_or(1),
        column: 1,
        // An error is a bug, such as a cycle that makes a scene load empty.
        // A measure past its critical limit is code to improve, not a bug:
        // a warning. gdhealth's info, such as a script that could be split,
        // is no warning.
        severity: match finding.severity.as_str() {
            "critical" if finding.rule_id.ends_with("_threshold") => "warning",
            "critical" => "error",
            "info" => "info",
            _ => "warning",
        }
        .to_string(),
        message: message(&finding.message, &file),
        rule: finding
            .rule_id
            .trim_end_matches("_threshold")
            .replace('_', "-"),
        fixable: false,
        related: finding
            .related_files
            .into_iter()
            .filter(|related| *related != file)
            .collect(),
        suggestion: finding.suggested_fix.and_then(suggestion),
        change: finding.change,
        hints: finding.hints,
        file,
    })
}

/// gdhealth's message without the script it starts with, which is said
/// already: `a.gd::_ready spans 90 lines` is `_ready() spans 90 lines`.
fn message(message: &str, file: &str) -> String {
    let Some(rest) = message.strip_prefix(file) else {
        return message.to_string();
    };
    match rest.strip_prefix("::") {
        Some(rest) => match rest.split_once(' ') {
            Some((function, rest)) => format!("{function}() {rest}"),
            None => rest.to_string(),
        },
        None => format!("This script{rest}"),
    }
}

fn suggestion(suggestion: Suggestion) -> Option<String> {
    match suggestion {
        Suggestion::BreakCycle { cut_edges } if !cut_edges.is_empty() => Some(format!(
            "Breaking one dependency ends the cycle: {}.",
            cut_edges
                .iter()
                .map(|(from, to)| format!("{from} → {to}"))
                .collect::<Vec<_>>()
                .join(", or ")
        )),
        Suggestion::SplitFile { proposed_groups } if !proposed_groups.is_empty() => Some(format!(
            "Could be split into {}: {}.",
            proposed_groups.len(),
            proposed_groups
                .iter()
                .map(|group| group.join(", "))
                .collect::<Vec<_>>()
                .join(" | ")
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Vec<HealthFinding> {
        findings(serde_json::from_str(json).unwrap())
    }

    #[test]
    fn the_built_in_gdhealth_gives_the_map_in_one_analysis() {
        let project = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = project.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("project.godot", "config_version=5\n");
        write(
            "player/player.gd",
            "class_name Player\nextends Node\nsignal died\n",
        );
        write(
            "player/hud.gd",
            "extends Node\nvar player: Player\nfunc _ready():\n    player.died.connect(hide)\n",
        );
        write("enemies/slime.gd", "extends Node\nvar target: Player\n");
        write("alone.gd", "extends Node\n");

        let gdhealth = process::bundled_tool_path("gdhealth");
        let report =
            serde_json::to_value(quick(&gdhealth, project.path(), &BTreeMap::new()).unwrap())
                .unwrap();
        let scripts = report["graph"]["scripts"].as_array().unwrap();
        let script = |path: &str| {
            scripts
                .iter()
                .find(|script| script["path"] == path)
                .unwrap_or_else(|| panic!("{path} in {scripts:?}"))
        };
        assert_eq!(script("player/hud.gd")["folder"], "player");
        assert_eq!(script("enemies/slime.gd")["folder"], "enemies");
        assert_eq!(script("alone.gd")["cluster"], script_map::UNLINKED);
        assert_ne!(script("player/hud.gd")["cluster"], script_map::UNLINKED);
        // Every script has a place in each map, and none shares one.
        let places: BTreeSet<String> = scripts
            .iter()
            .map(|script| script["place"].to_string())
            .collect();
        assert_eq!(places.len(), 4, "{scripts:?}");
        assert!(
            scripts
                .iter()
                .all(|script| script["cluster_place"].is_array())
        );
        // Without groups of one's own, none.
        assert!(script("alone.gd").get("custom").is_none());
        let groups = BTreeMap::from([("Player".to_string(), vec!["player/".to_string()])]);
        let grouped = serde_json::to_value(quick(&gdhealth, project.path(), &groups).unwrap());
        let grouped = grouped.unwrap();
        let custom = |path: &str| {
            let scripts = grouped["graph"]["scripts"].as_array().unwrap();
            let script = scripts
                .iter()
                .find(|script| script["path"] == path)
                .unwrap();
            assert!(script["custom_place"].is_array());
            script["custom"].clone()
        };
        assert_eq!(custom("player/hud.gd"), "Player");
        assert_eq!(custom("alone.gd"), script_map::UNGROUPED);
        // The HUD listens to the player's signal.
        assert_eq!(
            report["graph"]["signals"],
            serde_json::json!([["player/hud.gd", "player/player.gd", 4, "died"]])
        );
    }

    #[test]
    fn findings_read_like_lint_findings() {
        let found = read(
            r#"{"policy_findings": [
                {"rule_id": "function_lines_threshold", "severity": "critical",
                 "message": "a/b.gd::_ready spans 110 lines (warn 50, critical 100)",
                 "file": "a/b.gd", "line": 12, "related_files": ["a/b.gd"],
                 "hints": [{"line": 20, "text": "Lines 20–50: this for block is 31 lines."}]},
                {"rule_id": "split-file-candidate", "severity": "info",
                 "message": "a/b.gd (568 lines) could split into 2 cohesive groups (modularity 0.40)",
                 "file": "a/b.gd", "line": null, "related_files": ["a/b.gd"],
                 "suggested_fix": {"kind": "SplitFile", "proposed_groups": [["f", "g"], ["h"]],
                                   "modularity": 0.4}},
                {"rule_id": "file_lines_threshold", "severity": "warning",
                 "message": "a/b.gd has 568 lines (warn 500, critical 1000)",
                 "file": "a/b.gd", "line": null, "related_files": ["a/b.gd"]},
                {"rule_id": "parameters_threshold", "severity": "warning",
                 "message": "a/b.gd::_ready has 6 parameters (warn 5)",
                 "file": "a/b.gd", "line": 12, "related_files": ["a/b.gd"]}]}"#,
        );
        // Lint reports a script's length and a function's parameters. A
        // measure past its critical limit is no bug: a warning.
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0].line_text(),
            "a/b.gd:12:1: warning[function-lines]: _ready() spans 110 lines (warn 50, critical 100)"
        );
        assert!(found[0].related.is_empty());
        assert_eq!(
            found[0].hints,
            [Hint {
                line: Some(20),
                text: "Lines 20–50: this for block is 31 lines.".to_string()
            }]
        );
        assert_eq!(
            found[1].line_text(),
            "a/b.gd:1:1: info[split-file-candidate]: This script (568 lines) could split into 2 cohesive groups (modularity 0.40)"
        );
        assert_eq!(
            found[1].suggestion.as_deref(),
            Some("Could be split into 2: f, g | h.")
        );
    }

    #[test]
    fn a_cycle_names_its_scripts_and_a_script_loading_itself_is_none() {
        let found = read(
            r#"{"policy_findings": [
                {"rule_id": "cycle_detected", "severity": "critical",
                 "message": "dependency cycle detected: a.gd -> b.gd",
                 "file": "a.gd", "line": null, "related_files": ["a.gd", "b.gd"],
                 "suggested_fix": {"kind": "BreakCycle", "cut_edges": [["b.gd", "a.gd"]]}},
                {"rule_id": "cycle_detected", "severity": "info",
                 "message": "dependency cycle detected: c.gd",
                 "file": "c.gd", "line": null, "related_files": ["c.gd"]}]}"#,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rule, "cycle-detected");
        // A cycle that makes a scene load empty is a bug.
        assert_eq!(found[0].severity, "error");
        assert_eq!(found[0].related, ["b.gd"]);
        assert_eq!(
            found[0].suggestion.as_deref(),
            Some("Breaking one dependency ends the cycle: b.gd → a.gd.")
        );
    }
}
