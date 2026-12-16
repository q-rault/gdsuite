//! `gdsuite scene inspect`: what a scene's nodes and connections have to do
//! with the project's scripts.

use anyhow::Result;
use gdanalyzer::{
    ast::MemberKind,
    project::Project,
    rename::{Declared, declaration_in},
    scene::{Attached, Owner, SceneIndex},
};
use serde::Serialize;

use crate::{
    app::{EXIT_VALIDATION_ERROR, command_error, print_json},
    impact::shown,
    tooling::ProjectContext,
};

#[derive(Debug, Serialize)]
struct Report {
    scene: String,
    nodes: Vec<NodeReport>,
    connections: Vec<ConnectionReport>,
    /// The file has syntax errors: some of it may be missing here.
    has_errors: bool,
}

#[derive(Debug, Serialize)]
struct NodeReport {
    /// From the scene's root, which is `.`.
    node: String,
    line: i32,
    r#type: Option<String>,
    /// The scene it instances, or inherits for the root.
    instance: Option<String>,
    script: Option<String>,
    /// Whether the files tell which script it has, if any.
    resolved: bool,
    /// The script's exported variables this scene sets.
    exports: Vec<ExportReport>,
}

#[derive(Debug, Serialize)]
struct ExportReport {
    name: String,
    line: i32,
    value: String,
    /// `file:line`.
    declared: String,
}

#[derive(Debug, Serialize)]
struct ConnectionReport {
    line: i32,
    signal: String,
    from: String,
    /// Where a script declares the signal: `None` for an engine one, or one
    /// nothing declares.
    signal_declared: Option<String>,
    to: String,
    method: String,
    method_declared: Option<String>,
    /// Whether the files tell which script each end has, if any.
    resolved: bool,
}

fn place(declared: &Declared) -> String {
    format!("{}:{}", shown(&declared.path), declared.line)
}

pub fn inspect(context: &ProjectContext, scene: &str, json: bool) -> Result<()> {
    let unreadable = || {
        command_error(
            EXIT_VALIDATION_ERROR,
            format!("{scene} is not a scene of the project"),
        )
    };
    let res = crate::typing::res_path(&context.root, scene)
        .filter(|res| res.ends_with(".tscn"))
        .ok_or_else(unreadable)?;
    let project = Project::open(&context.root);
    let index = SceneIndex::new(&project);
    let found = index.scene(&res).ok_or_else(unreadable)?;
    let member = |node: &str, name: &str| match index.owner(&res, node) {
        Owner::Script(script) => declaration_in(&project, &script, name),
        _ => None,
    };
    let known = |node: &str| index.owner(&res, node) != Owner::Unknown;
    let report = Report {
        scene: shown(&res).to_string(),
        has_errors: found.has_errors,
        nodes: found
            .nodes
            .iter()
            .map(|node| {
                let script = match index.owner(&res, &node.path) {
                    Owner::Script(script) => Some(shown(&script).to_string()),
                    _ => None,
                };
                NodeReport {
                    node: node.path.clone(),
                    line: node.line,
                    r#type: node.type_name.clone(),
                    instance: node.instance.as_deref().map(|s| shown(s).to_string()),
                    resolved: script.is_some() || known(&node.path),
                    script,
                    exports: node
                        .properties
                        .iter()
                        .filter_map(|p| {
                            let declared = member(&node.path, &p.name).filter(|d| d.exported)?;
                            Some(ExportReport {
                                name: p.name.clone(),
                                line: p.line,
                                value: p.value.clone(),
                                declared: place(&declared),
                            })
                        })
                        .collect(),
                }
            })
            .collect(),
        connections: found
            .connections
            .iter()
            .map(|c| ConnectionReport {
                line: c.line,
                signal: c.signal.clone(),
                from: c.from.clone(),
                signal_declared: member(&c.from, &c.signal)
                    .filter(|d| d.kind == MemberKind::Signal)
                    .as_ref()
                    .map(place),
                to: c.to.clone(),
                method: c.method.clone(),
                method_declared: member(&c.to, &c.method)
                    .filter(|d| d.kind == MemberKind::Function)
                    .as_ref()
                    .map(place),
                resolved: known(&c.from) && known(&c.to),
            })
            .collect(),
    };
    if json {
        return print_json(&report);
    }
    println!("{}", report.scene);
    for (node, source) in report.nodes.iter().zip(&found.nodes) {
        let what = node.instance.as_ref().or(node.r#type.as_ref());
        let mut line = format!("  {}", node.node);
        if let Some(what) = what {
            line.push_str(&format!("  ({what})"));
        }
        if let Some(script) = &node.script {
            let from = if matches!(source.script, Attached::File(_)) {
                ""
            } else {
                ", from its scene"
            };
            line.push_str(&format!("  {script}{from}"));
        } else if !node.resolved {
            line.push_str("  script unknown");
        }
        println!("{line}");
        for export in &node.exports {
            // A long value (an array, a dictionary) on one line.
            let value = export
                .value
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let short: String = value.chars().take(60).collect();
            let more = if short.len() < value.len() { "…" } else { "" };
            println!(
                "      {} = {short}{more}  ({})",
                export.name, export.declared
            );
        }
    }
    if !report.connections.is_empty() {
        println!("Connections");
    }
    for c in &report.connections {
        let end = |name: &str, declared: &Option<String>| match declared {
            Some(place) => format!("{name} ({place})"),
            None => name.to_string(),
        };
        println!(
            "  {}:{}  {} {} -> {} {}",
            report.scene,
            c.line,
            c.from,
            end(&c.signal, &c.signal_declared),
            c.to,
            end(&c.method, &c.method_declared),
        );
    }
    if report.has_errors {
        println!("The file has syntax errors: some of it may be missing here.");
    }
    Ok(())
}
