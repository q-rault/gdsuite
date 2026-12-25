//! Completion in the Script panel: the names that fit where the cursor is,
//! asked to GDSuite (`gdanalyzer::navigation::complete`). This module only
//! converts positions, orders the names and labels their kinds.

use super::buffer::Pos;
use gdanalyzer::navigation::{self, CompletionKind};
use gdanalyzer::project::Project;

/// The names offered at most.
const LIMIT: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemKind {
    Local,
    Member,
    Method,
    Signal,
    Constant,
    Class,
    Function,
    Keyword,
    /// A node that the script reaches in its scene.
    Node,
    /// An input action.
    Action,
}

impl ItemKind {
    fn from(kind: CompletionKind) -> Self {
        match kind {
            CompletionKind::Local => ItemKind::Local,
            CompletionKind::Member => ItemKind::Member,
            CompletionKind::Method => ItemKind::Method,
            CompletionKind::Signal => ItemKind::Signal,
            CompletionKind::Constant => ItemKind::Constant,
            CompletionKind::Class => ItemKind::Class,
            CompletionKind::Function => ItemKind::Function,
            CompletionKind::Keyword => ItemKind::Keyword,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ItemKind::Local => "locale",
            ItemKind::Member => "membre",
            ItemKind::Method => "méthode",
            ItemKind::Signal => "signal",
            ItemKind::Constant => "constante",
            ItemKind::Class => "classe",
            ItemKind::Function => "fonction",
            ItemKind::Keyword => "mot-clé",
            ItemKind::Node => "nœud",
            ItemKind::Action => "action",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub kind: ItemKind,
    /// For a callable: whether it takes arguments, to leave the cursor between its parentheses.
    pub arguments: Option<bool>,
    /// What says more than its kind: the class of a node.
    pub detail: Option<String>,
    /// What is typed, when it is not the name.
    pub insert: Option<String>,
}

impl Item {
    /// What replaces the typed word: a method or function with its parentheses.
    pub fn text(&self) -> String {
        if let Some(text) = &self.insert {
            return text.clone();
        }
        match self.arguments {
            Some(_) => format!("{}()", self.name),
            None => self.name.clone(),
        }
    }
}

/// Whether the text before `col` calls for a list on its own: a word, or a dot.
pub fn wanted(line: &str, col: usize) -> bool {
    let start = line[..col].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_').len();
    start < col || line[..start].trim_end_matches([' ', '\t']).ends_with('.')
}

/// The names to offer at `cursor`, and where the typed word starts; `None`
/// in a comment or a string, or with nothing to complete. Without `forced`,
/// an empty word only completes after a dot.
pub fn complete(project: &Project, resource: &str, lines: &[String], cursor: Pos, forced: bool) -> Option<(Pos, Vec<Item>)> {
    let line = &lines[cursor.line];
    // The cursor and prefix use UTF-8 byte offsets.
    let start = line[..cursor.col].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_').len();
    let prefix = &line[start..cursor.col];
    if !forced && !wanted(line, cursor.col) {
        return None;
    }
    let before: usize = lines[..cursor.line].iter().map(|line| line.len() + 1).sum();
    let found = navigation::complete(project, resource, &lines.join("\n"), before + cursor.col)?;
    let items = found
        .items
        .into_iter()
        .filter(|item| item.name != prefix)
        .map(|item| {
            let callable = matches!(item.kind, CompletionKind::Method | CompletionKind::Function);
            let arguments = callable.then(|| item.variadic || item.arguments.as_ref().is_some_and(|a| !a.is_empty()));
            Item { name: item.name, kind: ItemKind::from(item.kind), arguments, detail: None, insert: None }
        })
        .collect();
    Some((Pos::new(cursor.line, found.prefix.start - before), rank(items, prefix)))
}

/// Shorter names first, private ones (a leading underscore) last unless
/// typed; GDSuite's scope order breaks ties.
fn rank(mut items: Vec<Item>, prefix: &str) -> Vec<Item> {
    let private = |item: &Item| item.name.starts_with('_') && !prefix.starts_with('_');
    items.sort_by_key(|item| (private(item), item.kind == ItemKind::Keyword, item.name.len()));
    items.truncate(LIMIT);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(text: &str, line: usize, col: usize) -> Vec<Item> {
        let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        complete(&Project::new(), "res://a.gd", &lines, Pos::new(line, col), false).unwrap_or_default().1
    }

    fn names(text: &str, line: usize, col: usize) -> Vec<String> {
        items(text, line, col).into_iter().map(|item| item.name).collect()
    }

    #[test]
    fn a_word_after_a_wide_character() {
        let line = "\tvar light\u{3000}pri";
        let lines = vec!["extends Node".to_owned(), String::new(), "func _ready() -> void:".to_owned(), line.to_owned()];
        let (start, _) = complete(&Project::new(), "res://a.gd", &lines, Pos::new(3, line.len()), false).unwrap();
        assert_eq!(start, Pos::new(3, line.len() - 3), "the word starts after the ideographic space");
    }

    #[test]
    fn members_of_an_engine_type_after_a_dot() {
        let text = "extends Node\n\nfunc _ready() -> void:\n\tvar light := DirectionalLight3D.new()\n\tlight.light_en";
        let found = names(text, 4, 15);
        assert_eq!(found.first().map(String::as_str), Some("light_energy"), "{found:?}");
        let text = "extends Node\n\nfunc _ready() -> void:\n\tvar v := Vector3.ZERO\n\tv.norm";
        let found = items(text, 4, 7);
        let normalized = found.iter().find(|item| item.name == "normalized").expect("normalized");
        assert_eq!((normalized.kind, normalized.arguments), (ItemKind::Method, Some(false)));
    }

    #[test]
    fn members_of_the_script_and_its_base_then_globals() {
        let text = "extends Node3D\n\nvar speed := 2.0\n\n\nfunc _ready() -> void:\n\tvar spare := 1\n\tsp";
        let found = names(text, 7, 3);
        assert_eq!(&found[..2], ["spare", "speed"], "the local, then the member: {found:?}");
        let found = names("extends Node3D\n\nfunc _ready() -> void:\n\tglobal_pos", 3, 11);
        assert_eq!(found.first().map(String::as_str), Some("global_position"), "{found:?}");
        let found = items("extends Node\n\nfunc f() -> void:\n\tpri", 3, 4);
        assert!(found.iter().any(|item| item.name == "print" && item.arguments == Some(true)), "{found:?}");
    }

    #[test]
    fn nothing_in_comments_and_strings() {
        assert!(names("extends Node\n# pri", 1, 5).is_empty());
        assert!(names("extends Node\nvar s := \"pri", 1, 13).is_empty());
        assert!(names("extends Node\nvar s := \"a\" + pri", 1, 18).contains(&"print".to_string()));
    }

    #[test]
    fn methods_end_with_parentheses() {
        let item = |arguments| Item { name: "hide".into(), kind: ItemKind::Method, arguments, detail: None, insert: None };
        assert_eq!(item(Some(false)).text(), "hide()");
        assert_eq!(item(None).text(), "hide");
    }

    #[test]
    fn scopes_arguments_and_errors_come_from_gdsuite() {
        let text = "extends Node\n\nfunc f() -> void:\n\tif true:\n\t\tvar inner := 1\n\tinn\n\tpass\n";
        assert!(!names(text, 5, 4).contains(&"inner".to_string()), "a closed block's local");
        let text = "extends Node\n\nfunc go(to: int) -> void:\n\tpass\n\nfunc stay() -> void:\n\tpass\n\nfunc f() -> void:\n\tvar x = (\n\tg";
        let found = items(text, 10, 2);
        assert!(found.iter().any(|item| item.name == "go" && item.arguments == Some(true)), "{found:?}");
        let found = items("extends Node\n\nfunc stay() -> void:\n\tpass\n\nfunc f() -> void:\n\tst", 6, 3);
        assert!(found.iter().any(|item| item.name == "stay" && item.arguments == Some(false)), "{found:?}");
    }
}
