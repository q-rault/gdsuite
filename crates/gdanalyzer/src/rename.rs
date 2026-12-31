//! Safe renaming: a local variable, constant or parameter in its function,
//! or a member variable, constant, function or signal of a script class in
//! the whole project, at the references the analysis resolved to it and
//! only those. When a name could still mean the symbol and the analysis
//! can't tell (an access on a value of unknown type, the name in a string,
//! a member declared again in a subclass), nothing is renamed: the doubts
//! are returned instead. In scenes and resources, the saved properties and
//! connections of nodes whose script has the member are renamed with it
//! ([`crate::scene`]). [`node`] renames a node of a scene in the scripts.
//!
//! ```
//! use gdanalyzer::{project::Project, rename};
//!
//! let mut project = Project::new();
//! let enemy = "class_name Enemy\nextends Node\n\nvar hp := 3\n";
//! project.add_script("res://enemy.gd", enemy);
//! project.add_script("res://game.gd", "extends Node\n\n\nfunc f(e: Enemy) -> void:\n\te.hp -= 1\n");
//! let at = enemy.find("hp").unwrap();
//! let renamed = rename::rename(&project, "res://enemy.gd", at, "health").unwrap();
//! let places: Vec<_> = renamed.edits.iter().map(|e| (e.path.as_str(), e.line)).collect();
//! assert_eq!(places, [("res://enemy.gd", 4), ("res://game.gd", 5)]);
//! ```

pub mod node;

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use crate::ast::{IdentifierSource, Kind, MemberKind, NodeId};
use crate::project::{Project, resolve_path};
use crate::scene::{Attached, Owner, Place, SceneIndex};
use crate::script::ParsedScript;
use crate::variant::Variant;

/// One occurrence of the name to replace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edit {
    /// The `res://` path of the file.
    pub path: String,
    /// Its line, from 1.
    pub line: i32,
    /// The bytes of the name in the file's text.
    pub start: usize,
    pub end: usize,
}

/// A place where the name may mean the symbol, which the analysis can't
/// tell.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Doubt {
    /// The `res://` path of the file.
    pub path: String,
    /// Its line, from 1 (0 when unknown).
    pub line: i32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    pub old_name: String,
    /// Every occurrence, the declaration included, by path and position.
    pub edits: Vec<Edit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameError {
    /// The script can't be read, or there's no name at that place.
    NotFound,
    /// The name there isn't one this renames: what it is.
    NotRenamable(String),
    /// The new name isn't a valid identifier, or is a keyword.
    InvalidName(String),
    /// The new name is taken where the symbol is visible: what has it.
    Taken(String),
    /// A script that may use the symbol has errors: its analysis may have
    /// stopped before its uses.
    ScriptHasErrors(String),
    /// Places the analysis can't tell about.
    Doubts(Vec<Doubt>),
}

impl std::fmt::Display for RenameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenameError::NotFound => write!(f, "no name to rename there"),
            RenameError::NotRenamable(what) => write!(f, "{what} can't be renamed"),
            RenameError::InvalidName(name) => write!(f, "\"{name}\" is not a valid name"),
            RenameError::Taken(by) => write!(f, "the name is taken: {by}"),
            RenameError::ScriptHasErrors(path) => {
                write!(f, "{path} has errors: fix them first")
            }
            RenameError::Doubts(doubts) => {
                write!(
                    f,
                    "{} place(s) may use the name, and the analysis can't tell",
                    doubts.len()
                )
            }
        }
    }
}

impl std::error::Error for RenameError {}

/// What a name declares.
pub(crate) enum Symbol {
    /// A local variable, constant, parameter, loop variable or match bind
    /// of the script: its declaration.
    Local(NodeId),
    /// A member of a script class: the script and the declaration.
    Member(String, NodeId),
}

/// Renames the symbol whose name is at byte `offset` of the script at
/// `path` (its declaration or any use) to `new_name`: the occurrences to
/// replace, or why it can't be done safely.
pub fn rename(
    project: &Project,
    path: &str,
    offset: usize,
    new_name: &str,
) -> Result<Renamed, RenameError> {
    let script = project.analyzed(path).ok_or(RenameError::NotFound)?;
    if !script.errors.is_empty() {
        return Err(RenameError::ScriptHasErrors(path.to_string()));
    }
    let at = identifier_at(&script, offset).ok_or(RenameError::NotFound)?;
    let old_name = name_of(&script, at).ok_or(RenameError::NotFound)?;
    check_name(new_name)?;
    if new_name == old_name {
        return Ok(Renamed {
            old_name,
            edits: Vec::new(),
        });
    }
    let (edits, doubts) = occurrences(project, path, &script, at, &old_name, Some(new_name))?;
    if !doubts.is_empty() {
        return Err(RenameError::Doubts(doubts));
    }
    Ok(Renamed { old_name, edits })
}

/// Where a symbol is declared and used, as a rename would find it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct References {
    pub name: String,
    /// The declaration and every use the analysis resolved to the symbol.
    pub places: Vec<Edit>,
    /// Places that may use it, which the analysis can't tell about.
    pub maybe: Vec<Doubt>,
}

/// The declaration and uses of the symbol whose name is at byte `offset`
/// of the script at `path`, with the places the analysis can't tell
/// about: what `rename` would change, and what would stop it.
pub fn references(project: &Project, path: &str, offset: usize) -> Result<References, RenameError> {
    let script = project.analyzed(path).ok_or(RenameError::NotFound)?;
    if !script.errors.is_empty() {
        return Err(RenameError::ScriptHasErrors(path.to_string()));
    }
    let at = identifier_at(&script, offset).ok_or(RenameError::NotFound)?;
    let name = name_of(&script, at).ok_or(RenameError::NotFound)?;
    let (places, maybe) = occurrences(project, path, &script, at, &name, None)?;
    Ok(References {
        name,
        places,
        maybe,
    })
}

/// The occurrences of the symbol named at `at`, and the doubts. With a
/// `new_name`, also checks it is free where the symbol is visible.
fn occurrences(
    project: &Project,
    path: &str,
    script: &ParsedScript,
    at: NodeId,
    old_name: &str,
    new_name: Option<&str>,
) -> Result<(Vec<Edit>, Vec<Doubt>), RenameError> {
    match symbol_at(script, at)? {
        Symbol::Local(declaration) => {
            rename_local(project, path, script, declaration, old_name, new_name)
        }
        Symbol::Member(declaring, declaration) => {
            rename_member(project, &declaring, declaration, old_name, new_name)
        }
    }
}

fn check_name(name: &str) -> Result<(), RenameError> {
    let mut chars = name.chars();
    let valid = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid || crate::confusable::KEYWORDS.contains(&name) {
        return Err(RenameError::InvalidName(name.to_string()));
    }
    Ok(())
}

/// The innermost identifier whose text holds `offset` (its end included,
/// as an editor's caret right after a name is on it).
pub(crate) fn identifier_at(script: &ParsedScript, offset: usize) -> Option<NodeId> {
    let offset = u32::try_from(offset).ok()?;
    script
        .tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| matches!(n.kind, Kind::Identifier { .. }))
        .filter(|(_, n)| {
            let (start, end) = (u32::from(n.span.start()), u32::from(n.span.end()));
            start <= offset && offset <= end && start < end
        })
        .min_by_key(|(_, n)| n.span.len())
        .map(|(i, _)| NodeId(i as u32))
}

fn name_of(script: &ParsedScript, id: NodeId) -> Option<String> {
    match &script.tree[id].kind {
        Kind::Identifier { name, .. } => Some(name.clone()),
        _ => None,
    }
}

/// The node naming a declaration.
pub(crate) fn declaration_name(script: &ParsedScript, declaration: NodeId) -> Option<NodeId> {
    match &script.tree[declaration].kind {
        Kind::Variable { a, .. } | Kind::Constant(a) | Kind::Parameter(a) => Some(a.identifier),
        Kind::Function(f) => f.identifier,
        Kind::Signal { identifier, .. } => Some(*identifier),
        Kind::For { variable, .. } => *variable,
        Kind::Identifier { .. } => Some(declaration),
        _ => None,
    }
}

/// The declaration a name node declares, if it is one's name.
fn declared_by(script: &ParsedScript, id: NodeId) -> Option<NodeId> {
    script
        .tree
        .nodes
        .iter()
        .enumerate()
        .map(|(i, _)| NodeId(i as u32))
        .find(|&d| {
            d != id
                && declaration_name(script, d) == Some(id)
                || matches!(&script.tree[d].kind, Kind::Pattern { binds, .. } if binds.iter().any(|(_, b)| *b == id))
        })
}

/// Whether `declaration` is a member of one of the script's classes.
fn is_member(script: &ParsedScript, declaration: NodeId) -> bool {
    script.tree.nodes.iter().any(|n| match &n.kind {
        Kind::Class(c) => c.members.iter().any(|m| m.node == declaration),
        _ => false,
    })
}

fn member_kind(script: &ParsedScript, declaration: NodeId) -> Option<MemberKind> {
    script.tree.nodes.iter().find_map(|n| match &n.kind {
        Kind::Class(c) => c
            .members
            .iter()
            .find(|m| m.node == declaration)
            .map(|m| m.kind),
        _ => None,
    })
}

pub(crate) fn symbol_at(script: &ParsedScript, at: NodeId) -> Result<Symbol, RenameError> {
    if let Some(declaration) = declared_by(script, at) {
        return Ok(if is_member(script, declaration) {
            Symbol::Member(script.script_path.clone(), declaration)
        } else if matches!(script.tree[declaration].kind, Kind::Pattern { .. }) {
            // A match bind: the bind's own identifier is its declaration.
            Symbol::Local(at)
        } else {
            Symbol::Local(declaration)
        });
    }
    if let Kind::Identifier {
        source:
            IdentifierSource::LocalVariable
            | IdentifierSource::LocalConstant
            | IdentifierSource::FunctionParameter
            | IdentifierSource::LocalIterator
            | IdentifierSource::LocalBind,
        source_node: Some(source),
        ..
    } = script.tree[at].kind
    {
        return Ok(Symbol::Local(source));
    }
    if let Some(r) = script.member_refs.iter().find(|r| r.at == at) {
        return Ok(Symbol::Member(r.script.clone(), r.declaration));
    }
    Err(RenameError::NotRenamable(
        "only a variable, constant, parameter, function or signal of the project's scripts"
            .to_string(),
    ))
}

/// The edit replacing `name` at the start of a node's text, when it is
/// there.
fn edit_at(script: &ParsedScript, source: &str, node: NodeId, name: &str) -> Option<Edit> {
    let n = &script.tree[node];
    let start = u32::from(n.span.start()) as usize;
    let end = start + name.len();
    (source.get(start..end) == Some(name)).then(|| Edit {
        path: script.script_path.clone(),
        line: n.start_line,
        start,
        end,
    })
}

fn rename_local(
    project: &Project,
    path: &str,
    script: &ParsedScript,
    declaration: NodeId,
    old_name: &str,
    new_name: Option<&str>,
) -> Result<(Vec<Edit>, Vec<Doubt>), RenameError> {
    let source = project.source(path).ok_or(RenameError::NotFound)?;
    let name_node = declaration_name(script, declaration).ok_or(RenameError::NotFound)?;
    // The function (or class body) around it: the new name must be free
    // there, and in the class, so that nothing is shadowed.
    let span = script.tree[name_node].span;
    let function = script
        .tree
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, Kind::Function(_) | Kind::Lambda { .. }))
        .filter(|n| n.span.contains_range(span))
        .min_by_key(|n| n.span.len());
    if let Some(new_name) = new_name
        && let Some(function) = function
    {
        let taken = script.tree.nodes.iter().any(|n| {
            function.span.contains_range(n.span)
                && matches!(&n.kind, Kind::Identifier { name, .. } if name == new_name)
        });
        if taken {
            return Err(RenameError::Taken(format!(
                "\"{new_name}\" is already used in the function"
            )));
        }
    }
    if let Some(new_name) = new_name {
        member_name_free(project, path, new_name)?;
    }
    let mut edits = Vec::new();
    let mut doubts = Vec::new();
    edits.extend(edit_at(script, &source, name_node, old_name));
    for (i, n) in script.tree.nodes.iter().enumerate() {
        if let Kind::Identifier {
            source_node: Some(s),
            source:
                IdentifierSource::LocalVariable
                | IdentifierSource::LocalConstant
                | IdentifierSource::FunctionParameter
                | IdentifierSource::LocalIterator
                | IdentifierSource::LocalBind,
            ..
        } = n.kind
            && s == declaration
        {
            match edit_at(script, &source, NodeId(i as u32), old_name) {
                Some(edit) => edits.push(edit),
                None => doubts.push(Doubt {
                    path: path.to_string(),
                    line: n.start_line,
                    reason: "the name isn't written there as it is declared".to_string(),
                }),
            }
        }
    }
    edits.sort();
    edits.dedup();
    Ok((edits, doubts))
}

/// The scripts a script's class extends, from the script itself up, and
/// the engine class at the top (`None` when a base can't be followed).
fn chain(project: &Project, path: &str) -> (Vec<String>, Option<String>) {
    chain_of(project, path, |path| project.analyzed(path))
}

/// [`chain`], with the scripts `load` gives.
fn chain_of(
    project: &Project,
    path: &str,
    load: impl Fn(&str) -> Option<Rc<ParsedScript>>,
) -> (Vec<String>, Option<String>) {
    let mut scripts = Vec::new();
    let mut current = path.to_string();
    for _ in 0..64 {
        if scripts.contains(&current) {
            return (scripts, None);
        }
        scripts.push(current.clone());
        let Some(script) = load(&current) else {
            return (scripts, None);
        };
        let Some(head) = script.head else {
            return (scripts, None);
        };
        let Kind::Class(class) = &script.tree[head].kind else {
            return (scripts, None);
        };
        if !class.extends_path.is_empty() {
            current = resolve_path(&current, &class.extends_path);
            continue;
        }
        let names: Vec<String> = class
            .extends
            .iter()
            .filter_map(|&e| name_of(&script, e))
            .collect();
        match names.as_slice() {
            [] => return (scripts, Some("RefCounted".to_string())),
            [name] => match project.class_path(name) {
                Some(base) => current = base.to_string(),
                None => return (scripts, Some(name.clone())),
            },
            // `extends Outer.Inner`: not followed.
            _ => return (scripts, None),
        }
    }
    (scripts, None)
}

fn main_class_member(project: &Project, path: &str, name: &str) -> bool {
    let Some(script) = project.analyzed(path) else {
        return false;
    };
    let Some(head) = script.head else {
        return false;
    };
    matches!(&script.tree[head].kind, Kind::Class(c) if c.get_member(name).is_some())
}

/// Whether an engine class or one of its bases has a member `name`.
fn native_has(project: &Project, class: &str, name: &str) -> bool {
    let engine = crate::engine::engine_for(project.godot_version());
    engine
        .owner(class, |c| {
            c.method_info(name).is_some()
                || c.property(name).is_some()
                || c.has_signal(name)
                || c.has_integer_constant(name)
        })
        .is_some()
}

/// The new name must not be a member of the script's class or its bases,
/// a global class, an autoload, or a GDScript function.
fn member_name_free(project: &Project, path: &str, new_name: &str) -> Result<(), RenameError> {
    let (scripts, native) = chain(project, path);
    if let Some(owner) = scripts
        .iter()
        .find(|s| main_class_member(project, s, new_name))
    {
        return Err(RenameError::Taken(format!(
            "{owner} has a member \"{new_name}\""
        )));
    }
    let engine = crate::engine::engine_for(project.godot_version());
    if let Some(native) = &native
        && (native_has(project, native, new_name)
            || engine.owner(native, |c| c.has_enum(new_name)).is_some())
    {
        return Err(RenameError::Taken(format!(
            "{native} has a member \"{new_name}\""
        )));
    }
    if project.class_path(new_name).is_some()
        || project.autoload_path(new_name).is_some()
        || engine.classes.contains_key(new_name)
        || engine.builtins.contains_key(new_name)
        || engine.singletons.contains(new_name)
        || engine.utility_functions.contains_key(new_name)
        || engine.global_enum_values.contains_key(new_name)
    {
        return Err(RenameError::Taken(format!(
            "\"{new_name}\" is a global name"
        )));
    }
    Ok(())
}

/// A member a scene can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SceneMember {
    Export,
    Function,
    Signal,
    /// A variable or constant scenes don't save.
    Other,
}

/// Where a script or one it extends declares a member: see
/// [`declaration_in`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// The `res://` path of the script that declares it.
    pub path: String,
    pub line: i32,
    pub kind: MemberKind,
    /// A variable with `@export`.
    pub exported: bool,
}

/// The declaration of the member `name` a node with the script at `path`
/// has: in the script, or the closest script it extends.
pub fn declaration_in(project: &Project, path: &str, name: &str) -> Option<Declared> {
    chain(project, path).0.into_iter().find_map(|path| {
        let script = project.analyzed(&path)?;
        let Kind::Class(class) = &script.tree[script.head?].kind else {
            return None;
        };
        let member = class.get_member(name)?;
        let node = &script.tree[member.node];
        Some(Declared {
            line: node.start_line,
            kind: member.kind,
            exported: matches!(node.kind, Kind::Variable { exported: true, .. }),
            path,
        })
    })
}

/// Finds the member in the project's scenes and resources: the saved
/// properties and connections of nodes whose script declares or inherits it
/// are `edits`; the name where the files can't tell whose it is, `doubts`.
fn in_scenes(
    project: &Project,
    declaring: &str,
    old_name: &str,
    member: SceneMember,
    edits: &mut BTreeSet<Edit>,
    doubts: &mut BTreeSet<Doubt>,
) {
    let index = SceneIndex::new(project);
    // Whether a node with this script has the member: `None` when its bases
    // can't be followed.
    let mut related: HashMap<String, Option<bool>> = HashMap::new();
    let mut has_member = |owner: Owner| match owner {
        Owner::Native(_) => Some(false),
        Owner::Unknown => None,
        Owner::Script(path) => *related.entry(path).or_insert_with_key(|path| {
            if !path.ends_with(".gd") {
                return Some(false);
            }
            let (scripts, native) = chain(project, path);
            if scripts.iter().any(|s| s == declaring) {
                Some(true)
            } else {
                native.map(|_| false)
            }
        }),
    };
    let quoted = format!("\"{old_name}\"");
    for (res, _) in index.files() {
        let Some(text) = project.source(res) else {
            continue;
        };
        if !text.contains(old_name) {
            continue;
        }
        let Some(scene) = index.scene(res) else {
            continue;
        };
        let mut doubt = |line: i32, reason: &str| {
            doubts.insert(Doubt {
                path: res.clone(),
                line,
                reason: reason.to_string(),
            });
        };
        // Quoted names told apart below: no doubt about them.
        let mut settled = scene.structural.clone();
        let mut settle = |has: Option<bool>, place: Option<Place>, line: i32, what: &str| {
            if let Some(place) = place {
                settled.push((place.start, place.end));
            }
            match (has, place) {
                (Some(false), _) => {}
                (Some(true), Some(place)) => {
                    edits.insert(Edit {
                        path: res.clone(),
                        line: place.line,
                        start: place.start,
                        end: place.end,
                    });
                }
                (Some(true), None) => doubt(line, "the name isn't written there as it is declared"),
                (None, _) => doubt(line, what),
            }
        };
        if member == SceneMember::Export {
            let what = "a saved property, on a node whose script can't be told";
            for node in &scene.nodes {
                for p in node.properties.iter().chain(&node.node_paths) {
                    if p.name == old_name {
                        settle(
                            has_member(index.owner(res, &node.path)),
                            p.place,
                            p.line,
                            what,
                        );
                    }
                }
            }
            for holder in &scene.resources {
                for p in holder.properties.iter().filter(|p| p.name == old_name) {
                    let has = match &holder.script {
                        Attached::File(path) => has_member(Owner::Script(path.clone())),
                        Attached::Other => None,
                        Attached::Nothing | Attached::Removed => Some(false),
                    };
                    let what = "a saved property, on a resource whose script can't be told";
                    settle(has, p.place, p.line, what);
                }
            }
        }
        for c in &scene.connections {
            if c.signal == old_name {
                let has = match member {
                    SceneMember::Signal => has_member(index.owner(res, &c.from)),
                    _ => Some(false),
                };
                settle(
                    has,
                    c.signal_place,
                    c.line,
                    "a connection, from a node whose script can't be told",
                );
            }
            if c.method == old_name {
                let has = match member {
                    SceneMember::Function => has_member(index.owner(res, &c.to)),
                    _ => Some(false),
                };
                settle(
                    has,
                    c.method_place,
                    c.line,
                    "a connection, to a node whose script can't be told",
                );
            }
        }
        for (line, source) in &scene.built_in_scripts {
            let names = gdsyntax::project::parse_script(source, res).names;
            if names.contains(old_name) {
                doubt(*line, "the name in a script built into the file");
            }
        }
        let line_of = |at: usize| text[..at].matches('\n').count() as i32 + 1;
        for (at, _) in text.match_indices(&quoted) {
            if !settled
                .iter()
                .any(|&(start, end)| start <= at + 1 && at + 1 + old_name.len() <= end)
            {
                doubt(line_of(at), "the name in a scene or resource");
            }
        }
        // An animation's track: `NodePath("Enemy:hp")`, `NodePath(".:hp:x")`.
        for pattern in [format!(":{old_name}\""), format!(":{old_name}:")] {
            for (at, _) in text.match_indices(&pattern) {
                doubt(line_of(at), "the name in a property path");
            }
        }
        if scene.has_errors {
            doubt(1, "the file has syntax errors");
        }
    }
    // Project settings can name one too.
    if let Some(text) = project.source("res://project.godot") {
        for (i, line) in text.lines().enumerate() {
            if line.contains(&quoted) {
                doubts.insert(Doubt {
                    path: "res://project.godot".to_string(),
                    line: i as i32 + 1,
                    reason: "the name in a scene or resource".to_string(),
                });
            }
        }
    }
}

fn rename_member(
    project: &Project,
    declaring: &str,
    declaration: NodeId,
    old_name: &str,
    new_name: Option<&str>,
) -> Result<(Vec<Edit>, Vec<Doubt>), RenameError> {
    let script = project
        .analyzed_whole(declaring)
        .ok_or(RenameError::NotFound)?;
    if !script.errors.is_empty() {
        return Err(RenameError::ScriptHasErrors(declaring.to_string()));
    }
    let kind = member_kind(&script, declaration);
    if !matches!(
        kind,
        Some(
            MemberKind::Variable | MemberKind::Constant | MemberKind::Function | MemberKind::Signal
        )
    ) {
        return Err(RenameError::NotRenamable(
            "only a variable, constant, function or signal".to_string(),
        ));
    }
    let (_, native) = chain(project, declaring);
    match &native {
        None => {
            return Err(RenameError::Doubts(vec![Doubt {
                path: declaring.to_string(),
                line: 1,
                reason: "the class's bases can't be followed".to_string(),
            }]));
        }
        Some(native) if native_has(project, native, old_name) => {
            return Err(RenameError::NotRenamable(format!(
                "a member that overrides {native}'s \"{old_name}\""
            )));
        }
        _ => {}
    }
    if let Some(new_name) = new_name {
        member_name_free(project, declaring, new_name)?;
    }

    let source = project.source(declaring).ok_or(RenameError::NotFound)?;
    let name_node = declaration_name(&script, declaration).ok_or(RenameError::NotFound)?;
    let mut edits: BTreeSet<Edit> = BTreeSet::new();
    edits.extend(edit_at(&script, &source, name_node, old_name));
    let mut doubts: BTreeSet<Doubt> = BTreeSet::new();
    let doubt = |doubts: &mut BTreeSet<Doubt>, path: &str, line: i32, reason: &str| {
        doubts.insert(Doubt {
            path: path.to_string(),
            line,
            reason: reason.to_string(),
        });
    };

    for path in project.script_paths() {
        let Some(text) = project.source(&path) else {
            continue;
        };
        if !text.contains(old_name) && new_name.is_none_or(|new| !text.contains(new)) {
            continue;
        }
        let Some(other) = project.analyzed_whole(&path) else {
            continue;
        };
        // A subclass: the new name must be free there too, and the old
        // one not declared again (an override to rename with it).
        let (bases, _) = chain(project, &path);
        let related = bases.iter().any(|b| b == declaring) && path != declaring;
        if let Some(new_name) = new_name
            && related
            && main_class_member(project, &path, new_name)
        {
            return Err(RenameError::Taken(format!(
                "{path} has a member \"{new_name}\""
            )));
        }
        if !text.contains(old_name) {
            continue;
        }
        if !other.errors.is_empty() {
            doubt(
                &mut doubts,
                &path,
                other.errors[0].start_line,
                "the script has errors",
            );
            continue;
        }
        if related && main_class_member(project, &path, old_name) {
            doubt(&mut doubts, &path, 1, "a subclass declares the name again");
        }
        let ours: std::collections::HashSet<NodeId> = other
            .member_refs
            .iter()
            .filter(|r| r.script == declaring && r.declaration == declaration)
            .map(|r| r.at)
            .collect();
        let resolved: std::collections::HashSet<NodeId> =
            other.member_refs.iter().map(|r| r.at).collect();
        for &at in &ours {
            match edit_at(&other, &text, at, old_name) {
                Some(edit) => {
                    edits.insert(edit);
                }
                None => doubt(
                    &mut doubts,
                    &path,
                    other.tree[at].start_line,
                    "the name isn't written there as it is declared",
                ),
            }
        }
        for (i, n) in other.tree.nodes.iter().enumerate() {
            let id = NodeId(i as u32);
            match &n.kind {
                Kind::Identifier { name, source, .. } if name == old_name => {
                    let local = matches!(
                        source,
                        IdentifierSource::LocalVariable
                            | IdentifierSource::LocalConstant
                            | IdentifierSource::FunctionParameter
                            | IdentifierSource::LocalIterator
                            | IdentifierSource::LocalBind
                    );
                    if !local && !resolved.contains(&id) && declared_by(&other, id).is_none() {
                        doubt(
                            &mut doubts,
                            &path,
                            n.start_line,
                            "a use of the name the analysis can't resolve",
                        );
                    }
                }
                Kind::Call {
                    callee: None,
                    function_name,
                    ..
                } if function_name == old_name && !resolved.contains(&id) => doubt(
                    &mut doubts,
                    &path,
                    n.start_line,
                    "a call the analysis can't resolve",
                ),
                Kind::Literal {
                    value: Variant::String(s) | Variant::StringName(s),
                } if s == old_name => {
                    doubt(&mut doubts, &path, n.start_line, "the name in a string")
                }
                _ => {}
            }
        }
    }
    let member = match (&script.tree[declaration].kind, kind) {
        (Kind::Variable { exported: true, .. }, _) => SceneMember::Export,
        (_, Some(MemberKind::Function)) => SceneMember::Function,
        (_, Some(MemberKind::Signal)) => SceneMember::Signal,
        _ => SceneMember::Other,
    };
    in_scenes(
        project,
        declaring,
        old_name,
        member,
        &mut edits,
        &mut doubts,
    );
    Ok((edits.into_iter().collect(), doubts.into_iter().collect()))
}

/// `source` with the edits of one file applied.
pub fn apply(source: &str, edits: &[Edit], new_name: &str) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.start));
    let mut text = source.to_string();
    for edit in sorted {
        text.replace_range(edit.start..edit.end, new_name);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> Project {
        let mut p = Project::new();
        for (path, text) in files {
            p.add_script(path, text);
        }
        p
    }

    fn renamed(
        p: &Project,
        path: &str,
        text: &str,
        at: &str,
        new: &str,
    ) -> Result<Renamed, RenameError> {
        let offset = text.find(at).expect("the text to rename");
        rename(p, path, offset, new)
    }

    #[test]
    fn renames_a_local_in_its_function_only() {
        let a = "extends Node\n\n\nfunc f() -> void:\n\tvar speed := 2\n\tprint(speed + 1)\n\n\nfunc g() -> void:\n\tvar speed := 3\n\tprint(speed)\n";
        let p = project(&[("res://a.gd", a)]);
        let r = renamed(&p, "res://a.gd", a, "speed + 1", "pace").unwrap();
        let text = apply(a, &r.edits, "pace");
        assert!(
            text.contains("\tvar pace := 2\n\tprint(pace + 1)"),
            "{text}"
        );
        assert!(text.contains("\tvar speed := 3\n\tprint(speed)"), "{text}");
        // Taken in the function.
        let r = renamed(&p, "res://a.gd", a, "speed + 1", "print");
        assert!(matches!(r, Err(RenameError::Taken(_))), "{r:?}");
        assert!(matches!(
            renamed(&p, "res://a.gd", a, "speed + 1", "for"),
            Err(RenameError::InvalidName(_))
        ));
    }

    #[test]
    fn renames_a_member_across_scripts() {
        let enemy = "class_name Enemy\nextends Node\n\nsignal died\nvar hp := 3\n\n\nfunc hit(n: int) -> void:\n\thp -= n\n\tif hp <= 0:\n\t\tdied.emit()\n";
        let game = "extends Node\n\n\nfunc f(e: Enemy) -> void:\n\te.hit(1)\n\te.died.connect(queue_free)\n\tvar hp := 1\n\tprint(hp)\n";
        let p = project(&[("res://enemy.gd", enemy), ("res://game.gd", game)]);
        let r = renamed(&p, "res://game.gd", game, "hit(1)", "damage").unwrap();
        assert_eq!(
            r.edits
                .iter()
                .map(|e| (e.path.as_str(), e.line))
                .collect::<Vec<_>>(),
            [("res://enemy.gd", 8), ("res://game.gd", 5)]
        );
        let r = renamed(&p, "res://enemy.gd", enemy, "hp := 3", "health").unwrap();
        // game.gd's local `hp` is not the member.
        assert_eq!(
            r.edits
                .iter()
                .map(|e| (e.path.as_str(), e.line))
                .collect::<Vec<_>>(),
            [
                ("res://enemy.gd", 5),
                ("res://enemy.gd", 9),
                ("res://enemy.gd", 10)
            ]
        );
        let r = renamed(&p, "res://enemy.gd", enemy, "died\n", "killed").unwrap();
        assert_eq!(r.edits.len(), 3, "{r:?}");
    }

    #[test]
    fn doubts_stop_the_rename() {
        let enemy = "class_name Enemy\nextends Node\n\n\nfunc hit() -> void:\n\tpass\n";
        let game = "extends Node\n\n\nfunc f(e) -> void:\n\te.hit()\n\tcall(\"hit\")\n";
        let p = project(&[("res://enemy.gd", enemy), ("res://game.gd", game)]);
        let Err(RenameError::Doubts(doubts)) =
            renamed(&p, "res://enemy.gd", enemy, "hit()", "damage")
        else {
            panic!("expected doubts");
        };
        let lines: Vec<_> = doubts.iter().map(|d| (d.line, d.reason.as_str())).collect();
        assert!(
            lines.contains(&(5, "a use of the name the analysis can't resolve")),
            "{lines:?}"
        );
        assert!(lines.contains(&(6, "the name in a string")), "{lines:?}");
    }

    #[test]
    fn engine_callbacks_and_taken_names_are_refused() {
        let a = "extends Node\n\nvar speed := 1\n\n\nfunc _ready() -> void:\n\tpass\n";
        let p = project(&[("res://a.gd", a)]);
        assert!(matches!(
            renamed(&p, "res://a.gd", a, "_ready", "_go"),
            Err(RenameError::NotRenamable(_))
        ));
        for taken in [
            "name",
            "free",
            "_notification",
            "ProcessMode",
            "PROCESS_MODE_INHERIT",
        ] {
            assert!(
                matches!(
                    renamed(&p, "res://a.gd", a, "speed", taken),
                    Err(RenameError::Taken(_))
                ),
                "{taken}"
            );
        }
        assert!(matches!(
            renamed(&p, "res://a.gd", a, "speed", "Node2D"),
            Err(RenameError::Taken(_))
        ));
    }

    #[test]
    fn references_list_uses_and_doubts() {
        let enemy = "class_name Enemy\nextends Node\n\n\nfunc hit() -> void:\n\tpass\n";
        let game = "extends Node\n\n\nfunc f(e: Enemy, x) -> void:\n\te.hit()\n\tx.hit()\n";
        let p = project(&[("res://enemy.gd", enemy), ("res://game.gd", game)]);
        let found = references(&p, "res://enemy.gd", enemy.find("hit").unwrap()).unwrap();
        assert_eq!(found.name, "hit");
        let places: Vec<_> = found
            .places
            .iter()
            .map(|e| (e.path.as_str(), e.line))
            .collect();
        assert_eq!(places, [("res://enemy.gd", 5), ("res://game.gd", 5)]);
        let maybe: Vec<_> = found
            .maybe
            .iter()
            .map(|d| (d.path.as_str(), d.line))
            .collect();
        assert_eq!(maybe, [("res://game.gd", 6)]);
        // A local: its declaration and uses, from any of them.
        let local = "extends Node\n\n\nfunc f() -> void:\n\tvar n := 1\n\tprint(n + n)\n";
        let p = project(&[("res://a.gd", local)]);
        let found = references(&p, "res://a.gd", local.rfind("n)").unwrap()).unwrap();
        let lines: Vec<_> = found.places.iter().map(|e| e.line).collect();
        assert_eq!(lines, [5, 6, 6]);
        assert!(found.maybe.is_empty());
    }

    #[test]
    fn references_reach_scripts_in_a_dependency_cycle() {
        // Hud needs GameState, which needs Hud: GameState is first analyzed
        // while Hud still is, without Hud's members.
        let hud = "class_name Hud\nextends Node\n\n\nfunc show_coins() -> void:\n\tpass\n\n\n\
                   func _ready() -> void:\n\tGameState.hud = self\n";
        let state = "class_name GameState\nextends RefCounted\n\nstatic var hud: Hud\n\n\n\
                     static func add() -> void:\n\thud.show_coins()\n";
        let p = project(&[("res://hud.gd", hud), ("res://game_state.gd", state)]);
        let found = references(&p, "res://hud.gd", hud.find("show_coins").unwrap()).unwrap();
        let places: Vec<_> = found
            .places
            .iter()
            .map(|e| (e.path.as_str(), e.line))
            .collect();
        assert_eq!(places, [("res://game_state.gd", 8), ("res://hud.gd", 5)]);
        assert!(found.maybe.is_empty());
    }
}
