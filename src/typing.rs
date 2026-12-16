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
pub(crate) fn scripts(root: &Path) -> Vec<PathBuf> {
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

/// The `res://` path of a script given as a path (from the current folder)
/// or as a `res://` path. `None` when it is outside the project.
pub fn res_path(root: &Path, script: &str) -> Option<String> {
    if script.starts_with("res://") {
        return Some(script.to_string());
    }
    // Relative to the current folder, or else to the project.
    let path = Path::new(script);
    let path = if path.is_relative() && !path.exists() && root.join(path).exists() {
        root.join(path)
    } else {
        path.to_path_buf()
    };
    let path = std::path::absolute(path).ok()?;
    let root = std::path::absolute(root).ok()?;
    let path = path.canonicalize().unwrap_or(path);
    let root = root.canonicalize().unwrap_or(root);
    let relative = path.strip_prefix(&root).ok()?;
    Some(format!(
        "res://{}",
        relative.to_string_lossy().replace('\\', "/")
    ))
}

/// An untyped declaration and the type gdanalyzer infers for it.
#[derive(Debug, Serialize)]
pub struct DeclarationType {
    pub line: i32,
    pub column: i32,
    pub name: String,
    /// `var`, `const`, `parameter` or `for`.
    pub kind: &'static str,
    /// The inferred type, as GDScript writes it: `None` when it can't be
    /// written (unknown, or a type GDScript has no name for).
    pub r#type: Option<String>,
    /// Written with `:=`: the type is already static, only not written.
    pub colon_equal: bool,
}

/// The project, with `source` as the text of `res` when given.
fn project_with(root: &Path, res: &str, source: Option<&str>) -> Project {
    let mut project = Project::open(root);
    if let Some(source) = source {
        project.add_script(res, source);
    }
    project
}

/// The untyped declarations of a script, with their inferred types.
pub fn script_types(root: &Path, res: &str, source: Option<&str>) -> Option<Vec<DeclarationType>> {
    let project = project_with(root, res, source);
    let found = inferred::project_declarations(&project, res)?;
    Some(
        found
            .into_iter()
            .map(|d| DeclarationType {
                line: d.line,
                column: d.column,
                name: d.name,
                kind: d.kind.keyword(),
                r#type: d.annotation,
                colon_equal: d.colon_equal,
            })
            .collect(),
    )
}

/// Which types [`add_types`] writes.
pub enum Target {
    /// The declaration on a line, with its name when the line has several.
    Line(i32, Option<String>),
    /// Every variable and parameter written without a type.
    All,
}

#[derive(Debug, Serialize)]
pub struct Added {
    pub line: i32,
    /// `speed: float`.
    pub declaration: String,
}

#[derive(Debug, Serialize)]
pub struct Skipped {
    pub line: i32,
    pub name: String,
    pub reason: String,
}

pub struct AddedTypes {
    /// The script's text, with the types written.
    pub source: String,
    pub added: Vec<Added>,
    pub skipped: Vec<Skipped>,
}

/// Writes inferred types into a script, each only when the script stays
/// free of errors with it. `None` when the script can't be read.
pub fn add_types(
    root: &Path,
    res: &str,
    source: Option<&str>,
    target: &Target,
) -> Option<AddedTypes> {
    add_types_to(&mut project_with(root, res, source), res, target)
}

/// [`add_types`], in a project that keeps the script with its types.
pub fn add_types_to(project: &mut Project, res: &str, target: &Target) -> Option<AddedTypes> {
    let mut text = project.source(res)?;
    let declarations = inferred::project_declarations(project, res)?;
    let wanted: Vec<(i32, Option<String>, String)> = match target {
        Target::Line(line, name) => {
            let on_line: Vec<_> = declarations
                .iter()
                .filter(|d| d.line == *line && name.as_ref().is_none_or(|n| &d.name == n))
                .collect();
            match on_line.as_slice() {
                [] => vec![(*line, name.clone(), name.clone().unwrap_or_default())],
                // Several: add_type says which.
                [_, _, ..] => vec![(*line, None, String::new())],
                [d] => vec![(d.line, Some(d.name.clone()), d.name.clone())],
            }
        }
        Target::All => declarations
            .iter()
            .filter(|d| {
                !d.colon_equal
                    && matches!(
                        d.kind,
                        inferred::DeclarationKind::Variable | inferred::DeclarationKind::Parameter
                    )
            })
            .map(|d| (d.line, Some(d.name.clone()), d.name.clone()))
            .collect(),
    };
    let (mut added, mut skipped) = (Vec::new(), Vec::new());
    for (line, name, shown) in wanted {
        match inferred::add_type(project, res, line, name.as_deref()) {
            Ok(typed) => {
                // The declaration's type, as it was listed.
                let annotation = declarations
                    .iter()
                    .find(|d| d.line == line && d.name == shown)
                    .and_then(|d| d.annotation.clone())
                    .unwrap_or_default();
                added.push(Added {
                    line,
                    declaration: format!("{shown}: {annotation}"),
                });
                project.add_script(res, &typed);
                text = typed;
            }
            Err(e) => skipped.push(Skipped {
                line,
                name: shown,
                reason: e.to_string(),
            }),
        }
    }
    Some(AddedTypes {
        source: text,
        added,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gdsuite-types-{}-{}",
            std::process::id(),
            files[0].1.len()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        dir
    }

    #[test]
    fn lists_and_writes_inferred_types() {
        let source = "extends Node\n\nvar speed = 2.5\nvar name_ := \"x\"\n\n\nfunc f(n = 3) -> void:\n\tvar total = n + 1\n\tprint(total)\n";
        let root = temp_project(&[("a.gd", source)]);
        let found = script_types(&root, "res://a.gd", None).unwrap();
        let shown: Vec<_> = found
            .iter()
            .map(|d| format!("{} {} {:?} {}", d.line, d.name, d.r#type, d.colon_equal))
            .collect();
        assert!(
            shown.contains(&"3 speed Some(\"float\") false".to_string()),
            "{shown:?}"
        );
        assert!(
            shown.contains(&"4 name_ Some(\"String\") true".to_string()),
            "{shown:?}"
        );
        let one = add_types(&root, "res://a.gd", None, &Target::Line(3, None)).unwrap();
        assert!(
            one.source.contains("var speed: float = 2.5"),
            "{}",
            one.source
        );
        assert_eq!(one.added[0].declaration, "speed: float");
        // The editor's unsaved text, not the file's.
        let edited = source.replace("2.5", "7");
        let all = add_types(&root, "res://a.gd", Some(&edited), &Target::All).unwrap();
        assert!(all.source.contains("var speed: int = 7"), "{}", all.source);
        assert!(all.source.contains("func f(n: int = 3)"), "{}", all.source);
        assert!(
            all.source.contains("\tvar total: int = n + 1"),
            "{}",
            all.source
        );
        // `:=` is left as it is by --all.
        assert!(all.source.contains("var name_ := \"x\""), "{}", all.source);
        let none = add_types(&root, "res://a.gd", None, &Target::Line(1, None)).unwrap();
        assert!(none.added.is_empty() && !none.skipped.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn script_paths_become_res_paths() {
        let root = temp_project(&[("b.gd", "extends Node\n")]);
        assert_eq!(res_path(&root, "res://b.gd").as_deref(), Some("res://b.gd"));
        let file = root.join("b.gd");
        assert_eq!(
            res_path(&root, file.to_str().unwrap()).as_deref(),
            Some("res://b.gd")
        );
        assert_eq!(res_path(&root, "/elsewhere/c.gd"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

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
