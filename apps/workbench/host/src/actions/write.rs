//! Last, with what Godot said: the text that the steps leave, one after the other, on a
//! draft of the document. The functions are those of every other edit.

use super::resolve::{Step, Tree, follow};
use super::{Change, Focus, Move, Plan, Refusal};
use crate::document::{Document, NodeKind, inherited, split_path, with_script};
use crate::messages::payload;
use crate::{SceneChange, SceneOperation};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Mutex;

/// A name that lives as long as the program, as a kind of node asks: a few bytes, once for each.
fn kept(name: &str) -> &'static str {
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut names = NAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let names = names.get_or_insert_default();
    match names.get(name) {
        Some(name) => name,
        None => {
            let name: &'static str = name.to_owned().leak();
            names.insert(name);
            name
        }
    }
}

fn last(path: &str) -> &str {
    if path == "." { "la racine" } else { split_path(path).1 }
}

impl Step {
    /// What the history says of it.
    fn label(&self) -> String {
        match self {
            Self::Create { name, .. } => format!("Création de {name}"),
            Self::Rename { node, name, .. } => format!("Renommage de {} en {name}", last(node)),
            Self::Reparent { node, parent, .. } => format!("Déplacement de {} sous {}", last(node), last(parent)),
            Self::Set { node, property, .. } => format!("{property} de {}", last(node)),
            Self::Nothing { node } => last(node).to_owned(),
        }
    }

    /// What the person reads before a preview is done.
    fn told(&self, written: &[String]) -> String {
        match self {
            Self::Create { parent, name, asked, .. } => format!("Crée {name} ({asked}) sous {parent}"),
            Self::Rename { node, name, .. } => format!("Renomme {node} en {name}"),
            Self::Reparent { node, parent, name } if split_path(node).1 == name => format!("Déplace {node} sous {parent}"),
            Self::Reparent { node, parent, name } => format!("Déplace {node} sous {parent}, avec le nom {name}"),
            Self::Set { node, property, .. } if written.is_empty() => format!("{node} · {property} a déjà cette valeur"),
            Self::Set { node, .. } => format!("{node} · {}", written.join(" · ")),
            Self::Nothing { node } => format!("{node} est déjà ainsi"),
        }
    }
}

/// One step on the draft: what it changes, and the lines that a property writes.
fn change(draft: &Document, tree: &Tree, step: &Step, fact: Option<&Value>, selection: &[String]) -> Result<(Option<SceneChange>, Vec<String>), String> {
    fn read<T: serde::de::DeserializeOwned>(fact: Option<&Value>) -> Result<T, String> {
        serde_json::from_value(fact.cloned().unwrap_or_default()).map_err(|error| format!("Réponse illisible de Godot. {error}"))
    }
    let live = tree.paths();
    let change = match step {
        Step::Create { parent, name, class, script, uid, class_of, .. } => {
            let kind = NodeKind::Class { class: kept(class), name: kept(name), control: class_of.control };
            let row = tree.row(parent)?;
            let change = match tree.base_ids() {
                Some(base_ids) => {
                    let id = (parent != "." && row.base_id != -1).then_some(row.base_id);
                    let parent = inherited::ChildParent { path: parent, index: row.child_count, id, base_ids: &base_ids };
                    draft.create_inherited_child(kind, [0.; 3], selection, &live, parent)?
                }
                None => draft.create_canvas_node(kind, [0.; 3], selection, &live, parent, row.container)?,
            };
            Some(if script.is_empty() { change } else { with_script(change, script, uid)? })
        }
        Step::Rename { node, asked, .. } => draft.rename(node, asked, &live)?,
        Step::Reparent { node, parent, .. } => {
            let payload::Reparent { before, after, tracks, .. } = read(fact)?;
            let (Some(before), Some(after)) = (before, after) else {
                return Err("Godot n’a pas fourni la transformation du nœud.".into());
            };
            draft.reparent(node, parent, &live, before, after, &tracks)?
        }
        Step::Set { .. } => return property(draft, read(fact)?, selection),
        Step::Nothing { .. } => None,
    };
    // The next steps, and Godot, have this path already.
    if let (Some(change), Some(path)) = (&change, target(step))
        && change.after != [path.clone()]
    {
        return Err(format!("Le nœud serait {}, et non {path}.", change.after.join(", ")));
    }
    Ok((change, Vec::new()))
}

/// Where the node of a step is once it is done, when its name was chosen here.
fn target(step: &Step) -> Option<String> {
    match step {
        Step::Create { parent, name, .. } => Some(crate::document::join_path(parent, name)),
        step => step.moved().map(|(_, to)| to),
    }
}

fn property(draft: &Document, fact: payload::NodeProperty, selection: &[String]) -> Result<(Option<SceneChange>, Vec<String>), String> {
    let payload::NodeProperty { path, property, before, after, order, node_paths, changes, resource, file } = fact;
    let (old, new) = (before.as_deref(), after.as_deref());
    let change = if !changes.is_empty() {
        draft.set_resource_lines(&file, &resource, &changes, &order, selection)?
    } else if !file.is_empty() {
        draft.set_file_property(&file, &resource, &property, old, new, &order, selection)?
    } else if resource.is_empty() {
        draft.set_node_property(&path, &property, old, new, &order, node_paths.as_deref())?
    } else {
        draft.set_resource_property(&resource, &property, old, new, &order, selection)?
    };
    if change.is_none() {
        return Ok((None, Vec::new()));
    }
    let line = |name: &str, old: Option<&str>, new: Option<&str>| {
        let shown = |value: Option<&str>| value.map_or("valeur par défaut".to_owned(), crate::compare::short);
        format!("{name} : {} → {}", shown(old), shown(new))
    };
    let lines = if changes.is_empty() { vec![line(&property, old, new)] } else { changes.iter().map(|one| line(&one.name, Some(&one.before), one.after.as_deref())).collect() };
    Ok((change, lines))
}

/// The scene that the actions are about.
pub(super) struct Shown<'a> {
    pub(super) document: &'a Document,
    pub(super) scene: &'a str,
    pub(super) selection: &'a [String],
}

/// What the steps give on this scene. `facts` has one answer of Godot for each, or none
/// at all when no step asks for it.
pub(super) fn write(shown: &Shown<'_>, mut tree: Tree, steps: &[Step], names: &[&str], facts: &[Value], focus: Focus) -> Result<Plan, Refusal> {
    let &Shown { document, scene, selection } = shown;
    let mut draft = document.draft();
    let (mut changes, mut moves, mut created) = (Vec::new(), Vec::new(), Vec::<String>::new());
    let mut kept_selection = selection.to_vec();
    // The words, and the selections, of an action alone.
    let mut alone = None;
    let mut file: Option<String> = None;
    for (index, step) in steps.iter().enumerate() {
        let refused = |reason| Refusal { index, name: names[index].to_owned(), reason };
        let (change, written) = change(&draft, &tree, step, facts.get(index), selection).map_err(refused)?;
        changes.push(Change { action: index, text: step.told(&written), changes: change.is_some() });
        let Some(change) = change else { continue };
        if let Some(changed) = &change.file
            && *file.get_or_insert_with(|| changed.path.clone()) != changed.path
        {
            return Err(refused(format!("Un enchaînement modifie un seul fichier de ressource, et {} l’est déjà.", file.unwrap_or_default())));
        }
        if let Some(moved) = step.moved() {
            moves.push(Move { from: moved.0.clone(), to: moved.1.clone(), scene: draft.text().to_owned() });
            for path in created.iter_mut().chain(&mut kept_selection) {
                *path = follow(path, &moved);
            }
        }
        if let Step::Create { .. } = step {
            created.extend(target(step));
        }
        alone = Some((change.before.clone(), change.after.clone(), change.operation));
        draft.commit_reload(change).map_err(refused)?;
        tree.advance(step);
    }
    let text = draft.text().to_owned();
    let file = file.and_then(|path| draft.files().into_iter().find(|file| file.path == path));
    let gesture = alone.filter(|_| focus == Focus::Touched && steps.len() == 1);
    let world = gesture.as_ref().and_then(|_| serde_json::from_value::<payload::Reparent>(facts.first()?.clone()).ok()?.world_pose);
    let done: Vec<_> = changes.iter().filter(|change| change.changes).map(|change| &steps[change.action]).collect();
    let label = (gesture.is_none() && !done.is_empty()).then(|| match done[1..].len() {
        0 => done[0].label(),
        1 => format!("{} et une autre action", done[0].label()),
        more => format!("{} et {more} autres actions", done[0].label()),
    });
    let (before, after, operation) = gesture.unwrap_or_else(|| (selection.to_vec(), kept_selection, SceneOperation::Actions));
    Ok(Plan {
        scene: scene.to_owned(),
        base: document.text().to_owned(),
        files: document.files(),
        change: SceneChange { text, before, after, operation, file },
        moves,
        label,
        world,
        changes,
        created,
    })
}

#[cfg(test)]
mod tests {
    use super::super::resolve::{resolve, tests::{actions, class_of, tree}};
    use super::*;
    use serde_json::json;

    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Monde\" type=\"Node3D\" unique_id=1]\n\n[node name=\"Maison\" type=\"Node3D\" parent=\".\" unique_id=2]\n\n[node name=\"Lampe\" type=\"Node3D\" parent=\"Maison\" unique_id=3]\nposition = Vector3(1, 0, 0)\n\n[node name=\"Mur\" type=\"Node3D\" parent=\"Maison\" unique_id=4]\n\n[node name=\"Jardin\" type=\"Node3D\" parent=\".\" unique_id=5]\n";

    fn document() -> (tempfile::TempDir, Document) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("monde.tscn");
        std::fs::write(&path, SCENE).unwrap();
        let document = Document::open(path).unwrap();
        (folder, document)
    }

    /// Godot is not there: its answers are written in the test.
    fn plan(document: &Document, list: Value, facts: &[Value], focus: Focus) -> Result<Plan, Refusal> {
        let actions = actions(list);
        let steps = resolve(&actions, tree(), &class_of)?;
        let names: Vec<_> = actions.iter().map(super::super::Action::name).collect();
        write(&Shown { document, scene: "monde.tscn", selection: &["Maison/Lampe".into()] }, tree(), &steps, &names, facts, focus)
    }

    fn five() -> (Value, Vec<Value>) {
        let pose = |x: f64| json!({"position": [x, 0, 0], "basis": [1, 0, 0, 0, 1, 0, 0, 0, 1], "rotation": [0, 0, 0], "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]});
        let list = json!([
            {"action": "create", "class": "OmniLight3D", "parent": "Jardin", "name": "Phare", "as": "phare"},
            {"action": "set_property", "node": "@phare", "property": "light_energy", "value": 4},
            {"action": "rename", "node": "Maison", "name": "Villa"},
            {"action": "reparent", "node": "Villa/Lampe", "parent": "@phare"},
            {"action": "rename", "node": "@phare", "name": "Feu"},
        ]);
        let set = json!({"path": "Jardin/Phare", "property": "light_energy", "before": null, "after": "4.0", "order": ["light_energy"]});
        (list, vec![json!({}), set, json!({}), json!({"before": pose(1.), "after": pose(3.)}), json!({})])
    }

    #[test]
    fn computes_without_touching_the_document_and_twice_the_same() {
        let (_folder, document) = document();
        let (list, facts) = five();
        let first = plan(&document, list.clone(), &facts, Focus::Keep).unwrap();
        assert_eq!((document.text(), document.history_place()), (SCENE, (0, 0)));
        assert!(first.text().contains("[node name=\"Lampe\" type=\"Node3D\" parent=\"Jardin/Feu\" unique_id=3]\nposition = Vector3(3"), "{}", first.text());
        assert!(first.text().contains("light_energy = 4.0") && first.text().contains("parent=\"Villa\""), "{}", first.text());
        assert_eq!(first.created, ["Jardin/Feu"]);
        assert_eq!(first.changes[1].text, "Jardin/Phare · light_energy : valeur par défaut → 4.0");
        assert_eq!(first.label.as_deref(), Some("Création de Phare et 4 autres actions"));
        assert_eq!(first.change.after, ["Jardin/Feu/Lampe"], "the selection follows its node");
        let moves: Vec<_> = first.moves.iter().map(|one| (one.from.as_str(), one.to.as_str())).collect();
        assert_eq!(moves, [("Maison", "Villa"), ("Villa/Lampe", "Jardin/Phare/Lampe"), ("Jardin/Phare", "Jardin/Feu")]);
        assert_eq!(plan(&document, list, &facts, Focus::Keep).unwrap().text(), first.text());
    }

    #[test]
    fn several_actions_are_one_edit_that_undo_takes_back() {
        let (_folder, mut document) = document();
        let (list, facts) = five();
        let plan = plan(&document, list, &facts, Focus::Keep).unwrap();
        plan.check("monde.tscn", &document).unwrap();
        assert!(plan.check("autre.tscn", &document).is_err());
        let text = plan.text().to_owned();
        let Plan { change, moves, label, .. } = plan;
        document.commit_actions(change, label.unwrap(), moves).unwrap();
        assert_eq!((document.text(), document.history_place().0), (text.as_str(), 1));
        let forward = document.moves_by(false);
        document.undo();
        assert_eq!(document.text(), SCENE);
        // Each node comes back from the scene where it was last.
        let paths: Vec<_> = forward.iter().map(|one| (one.from.as_str(), one.to.as_str())).collect();
        assert_eq!(paths, [("Jardin/Feu", "Jardin/Phare"), ("Jardin/Phare/Lampe", "Villa/Lampe"), ("Villa", "Maison")]);
        for (one, parent) in forward.iter().zip(["Jardin/Feu", "Jardin/Phare", "Villa"]) {
            assert!(one.scene.contains(&format!("name=\"Lampe\" type=\"Node3D\" parent=\"{parent}\"")), "{}", one.scene);
        }
        document.redo();
        assert_eq!(document.text(), text);
    }

    #[test]
    fn a_plan_is_for_the_scene_it_was_computed_on() {
        let (_folder, mut document) = document();
        let rename = json!([{"action": "rename", "node": "Maison/Mur", "name": "Porte"}]);
        let old = plan(&document, rename.clone(), &[], Focus::Keep).unwrap();
        let other = plan(&document, json!([{"action": "rename", "node": "Jardin", "name": "Parc"}]), &[], Focus::Touched).unwrap();
        document.commit_reload(other.change).unwrap();
        assert!(old.check("monde.tscn", &document).unwrap_err().contains("a changé depuis"));
        document.undo();
        old.check("monde.tscn", &document).unwrap();
    }

    #[test]
    fn an_action_alone_keeps_the_words_of_its_gesture() {
        let (_folder, document) = document();
        let rename = json!([{"action": "rename", "node": "Maison/Mur", "name": "Porte"}]);
        let gesture = plan(&document, rename.clone(), &[], Focus::Touched).unwrap();
        assert!(matches!(gesture.change.operation, SceneOperation::Rename) && gesture.label.is_none());
        assert_eq!(gesture.change.after, ["Maison/Porte"]);
        let asked = plan(&document, rename, &[], Focus::Keep).unwrap();
        assert_eq!(asked.label.as_deref(), Some("Renommage de Mur en Porte"));
        assert_eq!((asked.change.after.as_slice(), asked.text()), (["Maison/Lampe".to_owned()].as_slice(), gesture.text()));
        let same = plan(&document, json!([{"action": "rename", "node": "Jardin", "name": "Jardin"}]), &[], Focus::Keep).unwrap();
        assert!(same.is_empty() && same.text() == SCENE);
    }

    #[test]
    fn a_refusal_in_the_middle_gives_the_action() {
        let (_folder, document) = document();
        let (list, mut facts) = five();
        facts[1]["before"] = json!("2.0");
        let refusal = plan(&document, list, &facts, Focus::Keep).err().unwrap();
        assert_eq!((refusal.index, refusal.name.as_str()), (1, "set_property"));
        assert_eq!((document.text(), document.history_place()), (SCENE, (0, 0)));
    }
}
