use crate::cli::CommandOptions;
use crate::config::{Config, ForbiddenDependencyRule};
use crate::error::{GdHealthError, Result};
use crate::graph::build_graph;
use crate::metrics::compute_metrics_of;
use crate::model::{
    DependencyEdge, DependencyKind, FileMetric, FunctionMetric, GraphReport, OutputMetadata,
    PolicyFinding, PolicyReport, ProjectFile,
};
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::collections::BTreeMap;

pub fn evaluate_policy(config: &Config, options: &CommandOptions) -> Result<PolicyReport> {
    let graph = build_graph(config, options)?;
    let metrics = compute_metrics_of(config, options, &graph)?;
    let mut findings = collect_findings(config, &graph, &metrics)?;
    crate::compare::compare(options, &mut findings, |options| {
        Ok(evaluate_policy(config, options)?.findings)
    })?;

    Ok(PolicyReport {
        metadata: OutputMetadata::default(),
        root: options.root.to_string_lossy().into_owned(),
        findings,
    })
}

pub fn enforce_fail_on(findings: &[PolicyFinding], fail_on: Option<&str>) -> Result<()> {
    let Some(raw_threshold) = fail_on else {
        return Ok(());
    };
    let threshold = Severity::parse(raw_threshold)?;
    let matched = findings
        .iter()
        // Compared with an older revision, what was already there passes.
        .filter(|finding| finding.change != Some(crate::model::FindingChange::Existing))
        .filter(|finding| {
            Severity::parse(&finding.severity).is_ok_and(|severity| severity >= threshold)
        })
        .count();

    if matched == 0 {
        return Ok(());
    }

    Err(GdHealthError::FailOnTriggered {
        message: format!("{matched} finding(s) at or above {threshold}",),
    })
}

pub fn collect_findings(
    config: &Config,
    graph: &GraphReport,
    metrics: &crate::model::MetricsReport,
) -> Result<Vec<PolicyFinding>> {
    let mut findings = Vec::new();
    let group_by_file = graph
        .files
        .iter()
        .map(|file| (file.path.clone(), file.group.clone()))
        .collect::<BTreeMap<_, _>>();

    findings.extend(evaluate_forbidden_dependencies(
        &config.policy.forbidden_dependencies,
        &group_by_file,
        graph,
    )?);
    findings.extend(evaluate_file_thresholds(&config.thresholds, &metrics.files));
    findings.extend(evaluate_function_thresholds(
        &config.thresholds,
        &metrics.functions,
    ));
    findings.extend(evaluate_cycles(&config.policy.allow_cycles, graph)?);

    findings.sort_by(|left, right| {
        severity_rank(&right.severity)
            .cmp(&severity_rank(&left.severity))
            .then_with(|| left.file.cmp(&right.file))
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| left.rule_id.cmp(&right.rule_id))
            .then_with(|| left.message.cmp(&right.message))
    });

    Ok(findings)
}

fn evaluate_forbidden_dependencies(
    rules: &[ForbiddenDependencyRule],
    group_by_file: &BTreeMap<String, Option<String>>,
    graph: &GraphReport,
) -> Result<Vec<PolicyFinding>> {
    let mut findings = Vec::new();

    for edge in &graph.edges {
        let from_group = group_by_file
            .get(&edge.from)
            .and_then(|value| value.as_deref());
        let to_group = group_by_file
            .get(&edge.to)
            .and_then(|value| value.as_deref());

        for rule in rules {
            if from_group == Some(rule.from.as_str()) && to_group == Some(rule.to.as_str()) {
                let severity = Severity::parse(&rule.severity)?.to_string();
                findings.push(PolicyFinding {
                    rule_id: "forbidden_dependency".to_string(),
                    severity,
                    message: format!(
                        "{} depends on {} across forbidden boundary {} -> {}",
                        edge.from, edge.to, rule.from, rule.to
                    ),
                    file: Some(edge.from.clone()),
                    line: Some(edge.line),
                    related_files: vec![edge.from.clone(), edge.to.clone()],
                    suggested_fix: None,
                    ..Default::default()
                });
            }
        }
    }

    Ok(findings)
}

fn evaluate_file_thresholds(
    thresholds: &crate::config::ThresholdConfig,
    files: &[FileMetric],
) -> Vec<PolicyFinding> {
    let mut findings = Vec::new();

    for file in files {
        if let Some(severity) = threshold_severity(
            file.line_count,
            thresholds.file_lines_warn,
            thresholds.file_lines_critical,
        ) {
            findings.push(PolicyFinding {
                rule_id: "file_lines_threshold".to_string(),
                severity: severity.to_string(),
                message: format!(
                    "{} has {} lines (warn above {}, critical above {})",
                    file.file,
                    file.line_count,
                    thresholds.file_lines_warn,
                    thresholds.file_lines_critical
                ),
                file: Some(file.file.clone()),
                line: None,
                value: Some(file.line_count),
                related_files: vec![file.file.clone()],
                hints: crate::advice::file_length(),
                suggested_fix: None,
                ..Default::default()
            });
        }
    }

    findings
}

fn evaluate_function_thresholds(
    thresholds: &crate::config::ThresholdConfig,
    functions: &[FunctionMetric],
) -> Vec<PolicyFinding> {
    let mut findings = Vec::new();

    for function in functions {
        if let Some(severity) = threshold_severity(
            function.line_count,
            thresholds.function_lines_warn,
            thresholds.function_lines_critical,
        ) {
            findings.push(PolicyFinding {
                rule_id: "function_lines_threshold".to_string(),
                severity: severity.to_string(),
                message: format!(
                    "{}::{} has {} lines of code (warn above {}, critical above {})",
                    function.file,
                    function.function_name,
                    function.line_count,
                    thresholds.function_lines_warn,
                    thresholds.function_lines_critical
                ),
                file: Some(function.file.clone()),
                line: Some(function.start_line),
                function: Some(function.function_name.clone()),
                value: Some(function.line_count),
                related_files: vec![function.file.clone()],
                hints: crate::advice::length(function),
                suggested_fix: None,
                ..Default::default()
            });
        }

        if let Some(severity) = threshold_severity(
            function.cyclomatic_estimate,
            thresholds.cyclomatic_warn,
            thresholds.cyclomatic_critical,
        ) {
            findings.push(PolicyFinding {
                rule_id: "cyclomatic_threshold".to_string(),
                severity: severity.to_string(),
                message: format!(
                    "{}::{} has complexity {} (warn above {}, critical above {})",
                    function.file,
                    function.function_name,
                    function.cyclomatic_estimate,
                    thresholds.cyclomatic_warn,
                    thresholds.cyclomatic_critical
                ),
                file: Some(function.file.clone()),
                line: Some(function.start_line),
                function: Some(function.function_name.clone()),
                value: Some(function.cyclomatic_estimate),
                related_files: vec![function.file.clone()],
                hints: crate::advice::complexity(function),
                suggested_fix: None,
                ..Default::default()
            });
        }

        if let Some(severity) = threshold_severity(
            function.max_nesting_depth,
            thresholds.nesting_warn,
            thresholds.nesting_critical,
        ) {
            findings.push(PolicyFinding {
                rule_id: "nesting_threshold".to_string(),
                severity: severity.to_string(),
                message: format!(
                    "{}::{} has nesting depth {} (warn above {}, critical above {})",
                    function.file,
                    function.function_name,
                    function.max_nesting_depth,
                    thresholds.nesting_warn,
                    thresholds.nesting_critical
                ),
                file: Some(function.file.clone()),
                line: Some(function.start_line),
                function: Some(function.function_name.clone()),
                value: Some(function.max_nesting_depth),
                related_files: vec![function.file.clone()],
                hints: crate::advice::nesting(function),
                suggested_fix: None,
                ..Default::default()
            });
        }

        if function.parameter_count > thresholds.parameters_warn {
            findings.push(PolicyFinding {
                rule_id: "parameters_threshold".to_string(),
                severity: Severity::Warning.to_string(),
                message: format!(
                    "{}::{} has {} parameters (warn above {})",
                    function.file,
                    function.function_name,
                    function.parameter_count,
                    thresholds.parameters_warn
                ),
                file: Some(function.file.clone()),
                line: Some(function.start_line),
                function: Some(function.function_name.clone()),
                value: Some(function.parameter_count),
                related_files: vec![function.file.clone()],
                hints: crate::advice::parameters(function),
                suggested_fix: None,
                ..Default::default()
            });
        }
    }

    findings
}

fn evaluate_cycles(allow_cycles: &[String], graph: &GraphReport) -> Result<Vec<PolicyFinding>> {
    let allowlist = compile_allowlist(allow_cycles)?;
    let mut findings = Vec::new();

    for cycle in &graph.cycles {
        if is_allowlisted_cycle(cycle, &allowlist) {
            continue;
        }
        // Godot 4 loads scripts that use each other, even through extends
        // and preload, so a loop is about design: none of them can be
        // changed or tested alone. Two loops are bugs. Scripts that extend
        // each other don't compile, which the compile check reports. And a
        // loop of preloads through two scenes or resources gives one of
        // them empty, without an error.
        if inherits_in_a_loop(cycle, graph) {
            continue;
        }
        let empty = preloads_resources_in_a_loop(cycle, graph);
        let severity = if empty {
            Severity::Critical
        } else {
            Severity::Warning
        };

        findings.push(PolicyFinding {
            rule_id: "cycle_detected".to_string(),
            severity: severity.to_string(),
            message: format!(
                "dependency cycle: {} {}",
                cycle.join(", "),
                if empty {
                    "preload each other's scenes or resources, and one of them loads empty"
                } else {
                    "use each other"
                }
            ),
            file: cycle.first().cloned(),
            line: None,
            related_files: cycle.clone(),
            hints: crate::advice::cycle(empty),
            suggested_fix: None,
            ..Default::default()
        });
    }

    Ok(findings)
}

/// The edges between the scripts of `cycle` that `keep` keeps, and those
/// scripts.
fn within(
    cycle: &[String],
    graph: &GraphReport,
    keep: impl Fn(&DependencyKind) -> bool,
) -> (Vec<ProjectFile>, Vec<DependencyEdge>) {
    let members: std::collections::BTreeSet<&str> = cycle.iter().map(String::as_str).collect();
    let files = graph
        .files
        .iter()
        .filter(|file| members.contains(file.path.as_str()))
        .cloned()
        .collect();
    let edges = graph
        .edges
        .iter()
        .filter(|edge| {
            keep(&edge.kind)
                && members.contains(edge.from.as_str())
                && members.contains(edge.to.as_str())
        })
        .cloned()
        .collect();
    (files, edges)
}

/// Whether the scripts of `cycle` are all in a loop of `extends`: Godot's
/// compiler refuses it ("Cyclic inheritance").
fn inherits_in_a_loop(cycle: &[String], graph: &GraphReport) -> bool {
    let (files, edges) = within(cycle, graph, |kind| *kind == DependencyKind::Extends);
    crate::graph::find_cycles(&files, &edges)
        .iter()
        .any(|inner| inner.len() == cycle.len())
}

/// Whether the scripts of `cycle` loop through what loads with them
/// (`extends`, `preload`) by way of two scenes or resources they preload or
/// more: Godot, loading one again before it is done, gives it empty.
fn preloads_resources_in_a_loop(cycle: &[String], graph: &GraphReport) -> bool {
    let (files, edges) = within(cycle, graph, crate::graph::loads_with_script);
    crate::graph::find_cycles(&files, &edges)
        .iter()
        .any(|inner| {
            let preloaded: std::collections::BTreeSet<&str> = edges
                .iter()
                .filter(|edge| {
                    edge.kind == DependencyKind::PreloadScene
                        && inner.contains(&edge.from)
                        && inner.contains(&edge.to)
                })
                .map(|edge| edge.to.as_str())
                .collect();
            preloaded.len() >= 2
        })
}

fn compile_allowlist(patterns: &[String]) -> Result<Option<GlobSet>> {
    if patterns.is_empty() {
        return Ok(None);
    }

    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = Glob::new(pattern).map_err(|error| GdHealthError::InvalidGlob {
            pattern: pattern.clone(),
            message: error.to_string(),
        })?;
        builder.add(glob);
    }

    let set = builder
        .build()
        .map_err(|error| GdHealthError::InvalidGlob {
            pattern: patterns.join(", "),
            message: error.to_string(),
        })?;

    Ok(Some(set))
}

fn is_allowlisted_cycle(cycle: &[String], allowlist: &Option<GlobSet>) -> bool {
    let Some(allowlist) = allowlist else {
        return false;
    };
    cycle.iter().all(|file| allowlist.is_match(file))
}

fn threshold_severity(value: usize, warn: usize, critical: usize) -> Option<Severity> {
    // A limit is the most allowed, as in gdtidy and most linters: warn 50
    // lets 50 through and flags 51.
    if value > critical {
        Some(Severity::Critical)
    } else if value > warn {
        Some(Severity::Warning)
    } else {
        None
    }
}

pub(crate) fn severity_rank(value: &str) -> usize {
    Severity::parse(value)
        .map(|severity| severity.rank())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Severity {
    Info,
    Warning,
    Critical,
}

impl Severity {
    fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "info" => Ok(Self::Info),
            "warning" | "warn" => Ok(Self::Warning),
            "critical" => Ok(Self::Critical),
            other => Err(GdHealthError::InvalidSeverity {
                severity: other.to_string(),
            }),
        }
    }

    fn rank(self) -> usize {
        match self {
            Self::Info => 0,
            Self::Warning => 1,
            Self::Critical => 2,
        }
    }
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Info => f.write_str("info"),
            Self::Warning => f.write_str("warning"),
            Self::Critical => f.write_str("critical"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{collect_findings, enforce_fail_on};
    use crate::config::{Config, ForbiddenDependencyRule};
    use crate::model::{
        DependencyEdge, DependencyKind, FileMetric, FunctionMetric, GraphReport, MetricsReport,
        OutputMetadata, PolicyFinding, ProjectFile,
    };

    #[test]
    fn emits_forbidden_dependency_and_threshold_findings() {
        let mut config = Config::default();
        config.policy.forbidden_dependencies = vec![ForbiddenDependencyRule {
            from: "server".to_string(),
            to: "hud".to_string(),
            severity: "critical".to_string(),
        }];
        config.policy.allow_cycles = vec![];

        let graph = GraphReport {
            metadata: OutputMetadata::default(),
            root: ".".to_string(),
            file_count: 2,
            files: vec![
                ProjectFile {
                    id: "server/a.gd".to_string(),
                    path: "server/a.gd".to_string(),
                    group: Some("server".to_string()),
                    line_count: 50,
                },
                ProjectFile {
                    id: "levels/main_level/hud/b.gd".to_string(),
                    path: "levels/main_level/hud/b.gd".to_string(),
                    group: Some("hud".to_string()),
                    line_count: 60,
                },
            ],
            edges: vec![DependencyEdge {
                from: "server/a.gd".to_string(),
                to: "levels/main_level/hud/b.gd".to_string(),
                kind: DependencyKind::ConstPreload,
                line: 12,
            }],
            cycles: vec![vec!["server/a.gd".to_string()]],
            parser_warnings: vec![],
            file_communities: Vec::new(),
            file_graph_metrics: None,
            entity_scan: None,
        };

        let metrics = MetricsReport {
            metadata: OutputMetadata::default(),
            root: ".".to_string(),
            files: vec![FileMetric {
                file: "server/a.gd".to_string(),
                line_count: 1200,
                function_count: 1,
                number_of_methods: 1,
                signal_count: 0,
                signal_emit_count: 0,
                signal_connection_count: 0,
                unresolved_signal_reference_count: 0,
                public_function_count: 1,
                outgoing_dependency_count: 1,
                incoming_dependency_count: 0,
                cycle_count: 1,
                ws_complexity: 16,
                tfidf: 0.8,
                louvain_modularity: 0,
                file_hotspot_score: 10,
            }],
            functions: vec![FunctionMetric {
                file: "server/a.gd".to_string(),
                function_name: "oversized".to_string(),
                start_line: 20,
                end_line: 140,
                line_count: 121,
                branch_count: 10,
                cyclomatic_estimate: 16,
                max_nesting_depth: 7,
                parameter_count: 6,
                hotspot_score: 99,
                spots: Default::default(),
            }],
            entities: Vec::new(),
            signal_flow: crate::model::SignalFlowReport {
                available: true,
                files: Vec::new(),
                unresolved_references: Vec::new(),
                connections: Vec::new(),
            },
            duplication: crate::model::DuplicationReport {
                available: true,
                unavailable_reason: None,
                clones: Vec::new(),
            },
        };

        let findings = collect_findings(&config, &graph, &metrics).expect("policy findings");

        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "forbidden_dependency")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "file_lines_threshold")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "function_lines_threshold")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "cyclomatic_threshold")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "nesting_threshold")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "parameters_threshold")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule_id == "cycle_detected")
        );
    }

    #[test]
    fn fail_on_blocks_when_threshold_is_met() {
        let findings = vec![
            PolicyFinding {
                rule_id: "x".to_string(),
                severity: "warning".to_string(),
                message: "warn".to_string(),
                file: None,
                line: None,
                related_files: vec![],
                suggested_fix: None,
                ..Default::default()
            },
            PolicyFinding {
                rule_id: "y".to_string(),
                severity: "critical".to_string(),
                message: "crit".to_string(),
                file: None,
                line: None,
                related_files: vec![],
                suggested_fix: None,
                ..Default::default()
            },
        ];

        assert!(enforce_fail_on(&findings, Some("critical")).is_err());
        assert!(enforce_fail_on(&findings, Some("warning")).is_err());
        assert!(enforce_fail_on(&findings, Some("info")).is_err());
        assert!(enforce_fail_on(&findings, None).is_ok());
    }

    /// The cycle findings of a project made of `files`, as (severity,
    /// message).
    fn cycles_of(name: &str, files: &[(&str, &str)]) -> Vec<(String, String)> {
        let root =
            std::env::temp_dir().join(format!("gdhealth-cycles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("fixture folder");
        for (path, text) in files {
            std::fs::write(root.join(path), text).expect("write fixture");
        }
        let options = crate::cli::CommandOptions {
            root: root.clone(),
            format: crate::cli::OutputFormat::Json,
            output: None,
            include_tests: false,
            fail_on: None,
            no_git: true,
            compare: None,
        };
        let graph = crate::graph::build_graph(&Config::default(), &options).expect("graph");
        let found = super::evaluate_cycles(&[], &graph)
            .expect("cycles")
            .into_iter()
            .map(|finding| (finding.severity, finding.message))
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        found
    }

    fn scene(script: &str) -> String {
        format!(
            "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://{script}\" id=\"1\"]\n"
        )
    }

    #[test]
    fn a_cycle_is_a_warning_and_critical_only_when_a_resource_loads_empty() {
        // Godot 4 loads scripts that preload each other: design only.
        let found = cycles_of(
            "preload",
            &[
                (
                    "a.gd",
                    "extends RefCounted\nconst B = preload(\"res://b.gd\")\n",
                ),
                (
                    "b.gd",
                    "extends RefCounted\nconst A = preload(\"res://a.gd\")\n",
                ),
            ],
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "warning");
        assert!(found[0].1.ends_with("a.gd, b.gd use each other"));

        // A scene each, preloaded in a loop: Godot gives one of them empty.
        let (a, b) = (scene("a.gd"), scene("b.gd"));
        let found = cycles_of(
            "scenes",
            &[
                (
                    "a.gd",
                    "extends Node\nconst SB = preload(\"res://b.tscn\")\n",
                ),
                (
                    "b.gd",
                    "extends Node\nconst SA = preload(\"res://a.tscn\")\n",
                ),
                ("a.tscn", &a),
                ("b.tscn", &b),
            ],
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "critical");
        assert!(found[0].1.contains("one of them loads empty"));

        // One scene in the loop loads fine.
        let found = cycles_of(
            "one-scene",
            &[
                (
                    "a.gd",
                    "extends Node\nconst SB = preload(\"res://b.tscn\")\n",
                ),
                ("b.gd", "extends Node\nconst A = preload(\"res://a.gd\")\n"),
                ("b.tscn", &b),
            ],
        );
        assert_eq!(found[0].0, "warning");

        // Scenes loaded with load(), when the code runs: fine too.
        let found = cycles_of(
            "load",
            &[
                (
                    "a.gd",
                    "extends Node\nfunc f():\n\treturn load(\"res://b.tscn\")\n",
                ),
                (
                    "b.gd",
                    "extends Node\nfunc f():\n\treturn load(\"res://a.tscn\")\n",
                ),
                ("a.tscn", &a),
                ("b.tscn", &b),
            ],
        );
        assert!(found.iter().all(|(severity, _)| severity == "warning"));

        // Scripts that extend each other: the compile check's error.
        let found = cycles_of(
            "extends",
            &[
                ("a.gd", "extends \"res://b.gd\"\n"),
                ("b.gd", "extends \"res://a.gd\"\n"),
            ],
        );
        assert!(found.is_empty());
    }
}
