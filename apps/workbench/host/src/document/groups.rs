//! The groups of the nodes, in the header of their sections, and the marks
//! that lock a node or make its children act as one, as Godot saves them.

use super::{Document, SceneChange, SceneOperation, overrides, set_header_field, write_property};
use gdsyntax::resource::{self, AstNode, Section};
use std::collections::{BTreeMap, BTreeSet};

/// What the editor remembers on a node: Godot keeps it as metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mark {
    /// A click in the view leaves it alone.
    Lock,
    /// A click on one of its children takes it instead.
    Group,
}

impl Mark {
    fn property(self) -> &'static str {
        match self {
            Self::Lock => "metadata/_edit_lock_",
            Self::Group => "metadata/_edit_group_",
        }
    }
}

/// What Godot writes before the end of a header, after the groups.
const AFTER_GROUPS: &[&str] = &["instance_placeholder", "instance"];

/// The groups a section adds to its node.
fn own_groups(section: &Section) -> Result<BTreeSet<String>, String> {
    let Some(field) = section.field("groups") else { return Ok(BTreeSet::new()) };
    let text = field.syntax().text().to_string();
    serde_json::from_str(&text).map_err(|_| "Les groupes de ce nœud sont illisibles.".to_owned())
}

/// The value of the field: in alphabetical order, as Godot sorts them.
fn written(groups: &BTreeSet<String>) -> Option<String> {
    let quoted = |name: &String| format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""));
    (!groups.is_empty()).then(|| format!("[{}]", groups.iter().map(quoted).collect::<Vec<_>>().join(", ")))
}

/// A name Godot takes for a group.
pub fn group_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Donnez un nom au groupe.".into());
    }
    // Godot keeps the names with a leading _ for its own groups.
    if name.starts_with('_') || name.chars().any(|c| c.is_control() || matches!(c, '"' | '\\' | '/' | ':')) {
        return Err("Un nom de groupe ne commence pas par _ et ne contient pas / \\ : ni \".".into());
    }
    Ok(name)
}

/// What the history says of an edit of groups: `Groupe +murs`, `Groupe -murs`,
/// or both for another name.
pub(super) fn change_label(before: &str, after: &str) -> String {
    let count = |text: &str| {
        let mut found: BTreeMap<String, i64> = BTreeMap::new();
        for section in resource::parse(text).file().sections() {
            for name in own_groups(&section).unwrap_or_default() {
                *found.entry(name).or_default() += 1;
            }
        }
        found
    };
    let (old, new) = (count(before), count(after));
    let less = |from: &BTreeMap<String, i64>, to: &BTreeMap<String, i64>| from.iter().find(|(name, count)| to.get(*name).unwrap_or(&0) < *count).map(|(name, _)| name.clone());
    match (less(&old, &new), less(&new, &old)) {
        (Some(gone), Some(come)) => format!("Groupe {gone} → {come}"),
        (None, Some(come)) => format!("Groupe +{come}"),
        (Some(gone), None) => format!("Groupe -{gone}"),
        (None, None) => "Groupes".into(),
    }
}

/// The same for a mark, with the node that has it: a click on a row marks a
/// node that is not selected.
pub(super) fn mark_label(operation: SceneOperation, before: &str, after: &str) -> String {
    let property = if matches!(operation, SceneOperation::Lock) { Mark::Lock } else { Mark::Group }.property();
    let marked = |text: &str| -> BTreeSet<String> {
        let sections = resource::parse(text).file().sections().filter(|section| section.properties().any(|entry| entry.key() == property)).collect::<Vec<_>>();
        sections.iter().filter_map(super::scene_node_path).collect()
    };
    let (old, new) = (marked(before), marked(after));
    let on = new.len() > old.len();
    let action = match (operation, on) {
        (SceneOperation::Lock, true) => "Verrou",
        (SceneOperation::Lock, false) => "Déverrouillage",
        (_, true) => "Regroupement",
        (_, false) => "Dégroupement",
    };
    let changed: Vec<_> = old.symmetric_difference(&new).collect();
    match changed[..] {
        [path] if path == "." => format!("{action} · racine"),
        [path] => format!("{action} · {}", path.rsplit('/').next().unwrap_or(path)),
        _ => format!("{action} · {} nœuds", changed.len()),
    }
}

impl Document {
    /// Edits the groups of some nodes in one step of the history.
    fn edit_groups(&self, paths: &[String], selection: &[String], edit: impl Fn(&mut BTreeSet<String>)) -> Result<Option<SceneChange>, String> {
        let mut text = self.text.clone();
        let read = |file: &str| self.read_scene(file);
        for path in paths {
            let (source, section) = self.node_section(&text, path)?;
            let mut groups = own_groups(&section)?;
            let before = groups.clone();
            edit(&mut groups);
            if groups == before {
                continue;
            }
            let edited = set_header_field(&source, path, "groups", written(&groups).as_deref(), AFTER_GROUPS)?;
            text = overrides::without_empty(&edited, path, &read);
        }
        Ok(self.nodes_change(text, selection, SceneOperation::Groups))
    }

    fn nodes_change(&self, text: String, selection: &[String], operation: SceneOperation) -> Option<SceneChange> {
        (text != self.text).then(|| SceneChange { text, before: selection.to_vec(), after: selection.to_vec(), operation, file: None })
    }

    /// Puts nodes in a group, or takes them out of it.
    pub fn set_group(&self, paths: &[String], group: &str, on: bool, selection: &[String]) -> Result<Option<SceneChange>, String> {
        self.edit_groups(paths, selection, |groups| {
            if on {
                groups.insert(group.to_owned());
            } else {
                groups.remove(group);
            }
        })
    }

    /// Gives a group another name on every node of the scene, or takes it off.
    pub fn replace_group(&self, from: &str, to: Option<&str>, selection: &[String]) -> Result<Option<SceneChange>, String> {
        let holds = |section: &Section| section.name().as_deref() == Some("node") && own_groups(section).is_ok_and(|groups| groups.contains(from));
        let paths: Vec<_> = resource::parse(&self.text).file().sections().filter(holds).filter_map(|section| super::scene_node_path(&section)).collect();
        self.edit_groups(&paths, selection, |groups| {
            if groups.remove(from) {
                groups.extend(to.map(str::to_owned));
            }
        })
    }

    /// The groups this scene gives a node: the others come from the scene of an instance.
    #[cfg(test)]
    fn groups_of(&self, path: &str) -> Vec<String> {
        super::find_scene_node(&self.text, path).ok().and_then(|section| own_groups(&section).ok()).unwrap_or_default().into_iter().collect()
    }

    /// Locks nodes or groups their children, or stops.
    pub fn set_mark(&self, paths: &[String], mark: Mark, on: bool, selection: &[String]) -> Result<Option<SceneChange>, String> {
        let mut text = self.text.clone();
        let read = |file: &str| self.read_scene(file);
        for path in paths {
            let (source, section) = self.node_section(&text, path)?;
            let before = section.properties().find(|entry| entry.key() == mark.property()).and_then(|entry| Some(entry.value()?.syntax().text().to_string()));
            if on == (before.as_deref() == Some("true")) {
                if !on && overrides::base_value(&self.text, path, mark.property(), &read).as_deref() == Some("true") {
                    return Err("Cette marque vient de la scène instanciée : retirez-la dans cette scène.".into());
                }
                continue;
            }
            let edited = write_property(&source, &section, mark.property(), before.as_deref(), on.then_some("true"), &[])?;
            text = overrides::without_empty(&edited, path, &read);
        }
        Ok(self.nodes_change(text, selection, if mark == Mark::Lock { SceneOperation::Lock } else { SceneOperation::GroupChildren }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1_c\"]\n\n[node name=\"Root\" type=\"Node3D\" unique_id=1]\n\n[node name=\"Box\" type=\"MeshInstance3D\" parent=\".\" unique_id=2 groups=[\"walls\"]]\nvisible = false\n\n[node name=\"Coin\" parent=\".\" unique_id=3 instance=ExtResource(\"1_c\")]\n";

    fn document(text: &str) -> Document {
        let mut document = Document::blank("scene.tscn".into());
        document.text = text.into();
        document
    }

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn writes_the_groups_of_nodes_where_godot_does() {
        let scene = document(SCENE);
        let both = paths(&["Box", "Coin"]);
        let change = scene.set_group(&both, "doors", true, &both).unwrap().unwrap();
        assert_eq!(
            change.text,
            SCENE.replace("groups=[\"walls\"]", "groups=[\"doors\", \"walls\"]").replace("unique_id=3 instance", "unique_id=3 groups=[\"doors\"] instance")
        );
        assert_eq!(change.after, both);
        let edited = document(&change.text);
        assert_eq!(edited.groups_of("Box"), ["doors", "walls"]);
        assert_eq!(change_label(SCENE, &change.text), "Groupe +doors");
        assert_eq!(change_label(SCENE, &SCENE.replace("walls", "solid")), "Groupe walls → solid");
        // Without the group, the file is what it was.
        assert_eq!(edited.set_group(&both, "doors", false, &both).unwrap().unwrap().text, SCENE);
        assert!(scene.set_group(&both[..1], "walls", true, &both).unwrap().is_none());
    }

    #[test]
    fn renames_and_deletes_a_group_everywhere() {
        let scene = document(SCENE);
        assert_eq!(scene.replace_group("walls", Some("solid"), &[]).unwrap().unwrap().text, SCENE.replace("walls", "solid"));
        assert_eq!(scene.replace_group("walls", None, &[]).unwrap().unwrap().text, SCENE.replace(" groups=[\"walls\"]", ""));
        assert!(scene.replace_group("doors", None, &[]).unwrap().is_none());
    }

    #[test]
    fn locks_and_groups_nodes_as_metadata() {
        let scene = document(SCENE);
        let both = paths(&["Box", "Coin"]);
        let locked = scene.set_mark(&both, Mark::Lock, true, &both).unwrap().unwrap();
        assert_eq!(
            locked.text,
            SCENE.replace("visible = false\n", "visible = false\nmetadata/_edit_lock_ = true\n").replace("(\"1_c\")]\n", "(\"1_c\")]\nmetadata/_edit_lock_ = true\n")
        );
        assert_eq!(mark_label(SceneOperation::Lock, SCENE, &locked.text), "Verrou · 2 nœuds");
        assert_eq!(mark_label(SceneOperation::Lock, &locked.text, &locked.text.replacen("metadata/_edit_lock_ = true\n", "", 1)), "Déverrouillage · Box");
        assert_eq!(document(&locked.text).set_mark(&both, Mark::Lock, false, &both).unwrap().unwrap().text, SCENE);
        assert!(scene.set_mark(&both, Mark::Group, false, &both).unwrap().is_none());
    }

    #[test]
    fn refuses_the_names_godot_keeps() {
        assert_eq!(group_name(" doors "), Ok("doors"));
        assert!(group_name("  ").is_err() && group_name("_hidden").is_err() && group_name("a/b").is_err());
    }
}
