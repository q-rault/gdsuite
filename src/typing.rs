//! `gdsuite typing`: how much of the project's GDScript is statically typed.
//!
//! What counts: every variable (member or local), every function parameter,
//! and every function's return. One is typed when its type is written
//! (`var speed: float`, `-> void`) or inferred with `:=`. Constants are
//! left out (Godot types them from their value), as are `for` variables and
//! lambdas. gdanalyzer tells how many of the untyped ones have a type it
//! can write: the "Add the type" action of `gdsuite lsp` writes them.

use std::path::{Path, PathBuf};

use gdanalyzer::{inferred, project::Project};
use gdsyntax::{
    SyntaxKind,
    ast::{AstNode, Func, Param, Var},
    rowan::NodeOrToken,
};
use serde::Serialize;

/// One script's counts.
#[derive(Debug, Default, Serialize, Clone)]
pub struct FileTyping {
    pub file: String,
    pub declarations: usize,
    pub typed: usize,
    /// Untyped declarations whose type gdanalyzer can write.
    pub can_add_type: usize,
    /// Where the untyped ones are: `line: what`.
    pub untyped: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Typing {
    pub declarations: usize,
    pub typed: usize,
    pub can_add_type: usize,
    /// Typed, in percent: 100 when there is nothing to type.
    pub percent: f64,
    pub files: Vec<FileTyping>,
}

fn percent(typed: usize, declarations: usize) -> f64 {
    if declarations == 0 {
        100.0
    } else {
        (typed as f64 * 1000.0 / declarations as f64).floor() / 10.0
    }
}

impl FileTyping {
    pub fn percent(&self) -> f64 {
        percent(self.typed, self.declarations)
    }
}

/// Whether a `:` is directly followed by `=`, with no type between them.
fn colon_equal(node: &gdsyntax::SyntaxNode) -> bool {
    let kinds: Vec<SyntaxKind> = node
        .children_with_tokens()
        .map(|e| match e {
            NodeOrToken::Node(n) => n.kind(),
            NodeOrToken::Token(t) => t.kind(),
        })
        .filter(|kind| !kind.is_trivia())
        .collect();
    kinds
        .windows(2)
        .any(|w| w == [SyntaxKind::COLON, SyntaxKind::EQUAL])
}

/// Counts one script's declarations.
pub fn file_typing(source: &str, file: &str) -> FileTyping {
    let tree = gdsyntax::parse(source);
    let mut counts = FileTyping {
        file: file.to_string(),
        ..FileTyping::default()
    };
    let line =
        |node: &gdsyntax::SyntaxNode| tree.position(usize::from(node.text_range().start())).line;
    let mut count = |typed: bool, line: usize, what: String| {
        counts.declarations += 1;
        if typed {
            counts.typed += 1;
        } else {
            counts.untyped.push(format!("{line}: {what}"));
        }
    };
    for node in tree.root().descendants() {
        if let Some(var) = Var::cast(node.clone()) {
            let name = var.name().map(|n| n.text().to_string()).unwrap_or_default();
            let at = var.name().map_or_else(
                || line(&node),
                |n| tree.position(usize::from(n.text_range().start())).line,
            );
            count(
                var.declared_type().is_some() || var.is_inferred(),
                at,
                format!("var {name}"),
            );
        } else if let Some(param) = Param::cast(node.clone()) {
            // Lambdas' parameters are left out with the lambdas.
            if node.ancestors().any(|a| a.kind() == SyntaxKind::LAMBDA) {
                continue;
            }
            let name = param
                .name()
                .map(|n| n.text().to_string())
                .unwrap_or_default();
            count(
                param.declared_type().is_some() || colon_equal(&node),
                line(&node),
                format!("parameter {name}"),
            );
        } else if let Some(func) = Func::cast(node.clone()) {
            let name = func
                .name()
                .map(|n| n.text().to_string())
                .unwrap_or_default();
            let at = func.func_token().map_or_else(
                || line(&node),
                |t| tree.position(usize::from(t.text_range().start())).line,
            );
            count(
                func.return_type().is_some(),
                at,
                format!("return type of {name}()"),
            );
        }
    }
    counts
}

/// The scripts of the project, without `addons/`, hidden folders, folders
/// with a `.gdignore` and nested projects.
fn scripts(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                let skipped = name.starts_with('.')
                    || (dir == root && name == "addons")
                    || path.join(".gdignore").exists()
                    || path.join("project.godot").exists();
                if !skipped {
                    stack.push(path);
                }
            } else if name.ends_with(".gd") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The project's typing.
pub fn project_typing(root: &Path) -> Typing {
    let project = Project::open(root);
    let mut files = Vec::new();
    for path in scripts(root) {
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let mut counts = file_typing(&source, &relative);
        let res = format!("res://{relative}");
        if let Some(declarations) = inferred::project_declarations(&project, &res) {
            counts.can_add_type = declarations
                .iter()
                .filter(|d| {
                    !d.colon_equal
                        && d.annotation.is_some()
                        && matches!(
                            d.kind,
                            inferred::DeclarationKind::Variable
                                | inferred::DeclarationKind::Parameter
                        )
                })
                .count();
        }
        files.push(counts);
    }
    let declarations = files.iter().map(|f| f.declarations).sum();
    let typed = files.iter().map(|f| f.typed).sum();
    Typing {
        declarations,
        typed,
        can_add_type: files.iter().map(|f| f.can_add_type).sum(),
        percent: percent(typed, declarations),
        files,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_variables_parameters_and_returns() {
        let source = "extends Node\n\nvar a: int\nvar b := 2\nvar c = 3\nconst D = 4\n\n\nfunc f(x: int, y = 1, z := 2) -> void:\n\tvar local = x\n\tvar l = func(q): return q\n\n\nfunc g():\n\tfor i in 3:\n\t\tpass\n";
        let counts = file_typing(source, "a.gd");
        // a, b, c, local, l; x, y, z; f, g.
        assert_eq!(counts.declarations, 10, "{:?}", counts.untyped);
        assert_eq!(counts.typed, 5, "{:?}", counts.untyped);
        assert_eq!(
            counts.untyped,
            [
                "5: var c",
                "9: parameter y",
                "10: var local",
                "11: var l",
                "14: return type of g()"
            ]
        );
        assert_eq!(counts.percent(), 50.0);
    }

    #[test]
    fn nothing_to_type_is_fully_typed() {
        assert_eq!(percent(0, 0), 100.0);
        assert_eq!(percent(2, 3), 66.6);
    }
}
