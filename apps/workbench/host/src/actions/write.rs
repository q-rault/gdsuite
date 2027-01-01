//! Last, with what Godot said: the text that the steps leave, one after the other, on a
//! draft of the document. The functions are those of every other edit.

use super::resolve::{Part, Step, Tree, follow};
use super::{Change, Focus, Move, Plan, Refusal};
use crate::document::{Document, ExternalFile, NodeKind, TransformChange, inherited, split_path, with_script};
use crate::messages::payload;
use crate::transform::{Component, Pose};
use crate::{SceneChange, SceneOperation};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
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

/// The only node, or how many there are.
fn several(nodes: &[String]) -> String {
    match nodes {
        [node] => last(node).to_owned(),
        nodes => format!("{} nœuds", nodes.len()),
    }
}

/// `(1, 2.5, 3)`, and `45°` for an angle.
fn numbers(value: &Value, unit: &str) -> String {
    match value.as_array() {
        Some(items) => format!("({})", items.iter().map(|item| format!("{item}{unit}")).collect::<Vec<_>>().join(", ")),
        None => format!("{value}{unit}"),
    }
}

impl Step {
    /// What the history says of it.
    fn label(&self) -> String {
        match self {
            Self::Create { name, .. } => format!("Création de {name}"),
            Self::Rename { node, name, .. } => format!("Renommage de {} en {name}", last(node)),
            Self::Reparent { node, parent, .. } => format!("Déplacement de {} sous {}", last(node), last(parent)),
            Self::Set { node, property, .. } | Self::Resource { node, property, .. } => format!("{property} de {}", last(node)),
            Self::Transform { node, .. } => format!("Pose de {}", last(node)),
            Self::Duplicate { nodes, .. } => format!("Duplication de {}", several(nodes)),
            Self::Delete { nodes, .. } => format!("Suppression de {}", several(nodes)),
            Self::Nothing { node } => last(node).to_owned(),
        }
    }

    /// What the person reads before a preview is done.
    fn told(&self, tree: &Tree, written: &[String]) -> String {
        let said = |path| tree.told(path);
        match self {
            Self::Create { parent, name, asked, .. } => format!("Crée {name} ({asked}) sous {}", said(parent)),
            Self::Rename { node, name, .. } => format!("Renomme {node} en {name}"),
            Self::Reparent { node, parent, name } if split_path(node).1 == name => format!("Déplace {node} sous {}", said(parent)),
            Self::Reparent { node, parent, name } => format!("Déplace {node} sous {}, avec le nom {name}", said(parent)),
            Self::Set { node, property, .. } | Self::Resource { node, property, .. } if written.is_empty() => format!("{} · {property} a déjà cette valeur", said(node)),
            Self::Set { node, .. } | Self::Resource { node, .. } => format!("{} · {}", said(node), written.join(" · ")),
            Self::Transform { node, .. } if written.is_empty() => format!("{} est déjà à cette place", said(node)),
            Self::Transform { node, .. } => format!("Place {} : {}", said(node), written.join(" · ")),
            Self::Duplicate { .. } => {
                let copies: Vec<_> = self.copies().into_iter().map(|(node, copy)| format!("{node} en {copy}")).collect();
                format!("Duplique {}", copies.join(", "))
            }
            Self::Delete { nodes, .. } => format!("Supprime {}{}", nodes.join(", "), written.concat()),
            Self::Nothing { node } => format!("{node} est déjà ainsi"),
        }
    }
}

/// The ids of the resources that the steps make, by what Godot calls them until the scene has them:
/// `@` and the index of the step.
type Made = HashMap<String, String>;

/// One step on the draft: what it changes, and the lines that a property writes.
fn change(draft: &Document, tree: &Tree, step: &Step, fact: Option<&Value>, selection: &[String], index: usize, made: &mut Made) -> Result<(Option<SceneChange>, Vec<String>), String> {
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
        Step::Set { .. } => return property(draft, read(fact)?, selection, made),
        Step::Resource { property, new, file, .. } => return given(draft, property, new.as_deref(), file.as_deref(), read(fact)?, selection, index, made),
        Step::Transform { node, parts } => return placed(draft, node, parts, read(fact)?),
        Step::Duplicate { asked, .. } => {
            let change = draft.duplicate(asked, &live)?;
            let mut chosen: Vec<_> = step.copies().into_iter().map(|(_, copy)| copy).collect();
            let mut made = change.after.clone();
            chosen.sort_unstable();
            made.sort_unstable();
            if made != chosen {
                return Err(format!("Les copies seraient {}, et non {}.", made.join(", "), chosen.join(", ")));
            }
            Some(change)
        }
        Step::Delete { nodes, asked } => {
            let others = match tree.inside(nodes) - nodes.len() {
                0 => String::new(),
                1 => " et le nœud à l’intérieur".to_owned(),
                count => format!(" et les {count} nœuds à l’intérieur"),
            };
            return Ok((Some(draft.delete(asked, &live)?), vec![others]));
        }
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

/// What Godot says of a node that `transform` places.
#[derive(Deserialize)]
struct Placed {
    parts: Vec<PlacedPart>,
}

/// One component. The lines are those that Godot writes: a 3D node of this scene has none,
/// since the document keeps the form that the file already has.
#[derive(Deserialize)]
struct PlacedPart {
    #[serde(default)]
    before: Option<Pose>,
    #[serde(default)]
    after: Option<Pose>,
    #[serde(default)]
    lines: Option<Vec<payload::NodeProperty>>,
}

fn placed(draft: &Document, node: &str, parts: &[Part], fact: Placed) -> Result<(Option<SceneChange>, Vec<String>), String> {
    if fact.parts.len() != parts.len() {
        return Err("Godot n’a pas répondu pour chaque partie de la pose.".into());
    }
    let mut placing = draft.draft();
    let mut told = Vec::new();
    for (part, said) in parts.iter().zip(fact.parts) {
        let before = placing.text().to_owned();
        match (said.lines, said.before, said.after) {
            (Some(lines), ..) => {
                for line in lines {
                    if let Some(change) = placing.set_node_property(node, &line.property, line.before.as_deref(), line.after.as_deref(), &line.order, None)? {
                        placing.commit_reload(change)?;
                    }
                }
            }
            (None, Some(before), Some(after)) => placing.apply_transform(node, part.component, before, after)?,
            _ => return Err("Godot n’a pas fourni la transformation du nœud.".into()),
        }
        if placing.text() != before {
            let unit = if part.component == Component::Rotation { "°" } else { "" };
            told.push(format!("{} {}", part.component.label().to_lowercase(), numbers(&part.asked, unit)));
        }
    }
    let selection = vec![node.to_owned()];
    let text = placing.text().to_owned();
    Ok(((text != draft.text()).then(|| SceneChange { text, before: selection.clone(), after: selection, operation: SceneOperation::Property, file: None }), told))
}

/// What a gesture placed, when Godot only has to move the node.
fn only_moved(step: &Step, fact: Option<&Value>) -> Option<TransformChange> {
    let Step::Transform { node, .. } = step else { return None };
    let Placed { parts } = serde_json::from_value(fact?.clone()).ok()?;
    if parts.iter().any(|part| part.lines.is_some()) {
        return None;
    }
    Some(TransformChange { path: node.clone(), before: parts.first()?.before?, after: parts.last()?.after? })
}

fn property(draft: &Document, fact: payload::NodeProperty, selection: &[String], made: &Made) -> Result<(Option<SceneChange>, Vec<String>), String> {
    let payload::NodeProperty { path, property, before, after, order, node_paths, changes, resource, file } = fact;
    let resource = made.get(&resource).cloned().unwrap_or(resource);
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

/// Puts a resource in `slot`, the property as the action says it.
#[allow(clippy::too_many_arguments)]
fn given(draft: &Document, slot: &str, new: Option<&str>, asked: Option<&str>, fact: payload::NodeResource, selection: &[String], index: usize, made: &mut Made) -> Result<(Option<SceneChange>, Vec<String>), String> {
    let payload::NodeResource { path, resource, property, holder, was, stored, order, file, kind, uid } = fact;
    let owner = made.get(&resource).cloned().unwrap_or(resource);
    let change = if let Some(class) = new {
        let (change, id) = if holder.is_empty() {
            draft.new_sub_resource(&path, &owner, &property, class, stored, &order)?
        } else {
            draft.new_file_sub_resource(&holder, &owner, &property, class, stored, &order, selection)?
        };
        made.insert(format!("@{index}"), id);
        change
    } else {
        let external = ExternalFile { kind: &kind, uid: &uid, path: &file };
        let external = (!file.is_empty()).then_some(&external);
        if holder.is_empty() {
            draft.set_resource_file(&path, &owner, &property, external, stored, &order)?
        } else {
            draft.set_file_resource_file(&holder, &owner, &property, external, stored, &order, selection)?
        }
    };
    let same = match &change.file {
        Some(file) => draft.file_text(&file.path)? == file.text,
        None => change.text == draft.text(),
    };
    if same {
        return Ok((None, Vec::new()));
    }
    let was = if was.is_empty() { "vide" } else { &was };
    let now = new.map(|class| format!("nouveau {class}")).or(asked.map(str::to_owned)).unwrap_or("vide".into());
    Ok((Some(change), vec![format!("{slot} : {was} → {now}")]))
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
    let mut made = Made::new();
    for (index, step) in steps.iter().enumerate() {
        let refused = |reason| Refusal { index, name: names[index].to_owned(), reason };
        let (change, written) = change(&draft, &tree, step, facts.get(index), selection, index, &mut made).map_err(refused)?;
        changes.push(Change { action: index, text: step.told(&tree, &written), changes: change.is_some() });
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
        created.extend(step.copies().into_iter().map(|(_, copy)| copy));
        for paths in [&mut created, &mut kept_selection] {
            paths.retain(|path| !step.removes(path));
        }
        alone = Some((change.before.clone(), change.after.clone(), change.operation));
        draft.commit_reload(change).map_err(refused)?;
        tree.advance(step);
    }
    let text = draft.text().to_owned();
    let file = file.and_then(|path| draft.files().into_iter().find(|file| file.path == path));
    let gesture = alone.filter(|_| focus == Focus::Touched && steps.len() == 1);
    let world = gesture.as_ref().and_then(|_| serde_json::from_value::<payload::Reparent>(facts.first()?.clone()).ok()?.world_pose);
    let placed = gesture.as_ref().and_then(|_| only_moved(&steps[0], facts.first()));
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
        placed,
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

    fn pose(x: f64) -> Value {
        json!({"position": [x, 0, 0], "basis": [1, 0, 0, 0, 1, 0, 0, 0, 1], "rotation": [0, 0, 0], "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]})
    }

    #[test]
    fn a_pose_is_written_as_a_gesture_does_and_told() {
        let (_folder, mut document) = document();
        let list = json!([{"action": "transform", "node": "Maison/Lampe", "position": [2.5, 0, 0], "scale": [1, 1, 1]}]);
        let facts = [json!({"parts": [{"before": pose(1.), "after": pose(2.5)}, {"before": pose(2.5), "after": pose(2.5)}]})];
        let asked = plan(&document, list.clone(), &facts, Focus::Keep).unwrap();
        assert_eq!(asked.text(), SCENE.replace("Vector3(1, 0, 0)", "Vector3(2.5, 0, 0)"));
        assert_eq!(asked.changes[0].text, "Place Maison/Lampe : position (2.5, 0, 0)");
        assert!(asked.placed.is_none() && asked.label.as_deref() == Some("Pose de Lampe"));
        // A handle writes the same, with the same words in the history.
        let Plan { change, placed, .. } = plan(&document, list.clone(), &facts, Focus::Touched).unwrap();
        document.commit_transform(change.text, placed.unwrap()).unwrap();
        let (text, steps) = (document.text().to_owned(), document.steps().0);
        document.undo();
        let read = |fact: &str| serde_json::from_value(facts[0]["parts"][0][fact].clone()).unwrap();
        document.apply_transform("Maison/Lampe", Component::Position, read("before"), read("after")).unwrap();
        assert_eq!((document.text(), document.steps().0), (text.as_str(), steps));
        document.undo();
        let same = json!([{"action": "transform", "node": "Maison/Lampe", "position": [1, 0, 0]}]);
        let same = plan(&document, same, &[json!({"parts": [{"before": pose(1.), "after": pose(1.)}]})], Focus::Keep).unwrap();
        assert!(same.is_empty() && same.changes[0].text == "Maison/Lampe est déjà à cette place");
    }

    #[test]
    fn the_root_has_its_name_in_every_sentence() {
        let (_folder, document) = document();
        let list = json!([
            {"action": "create", "class": "OmniLight3D", "parent": ".", "name": "Phare"},
            {"action": "reparent", "node": "Maison/Lampe", "parent": "."},
            {"action": "set_property", "node": ".", "property": "visible", "value": false},
            {"action": "set_property", "node": ".", "property": "visible", "value": false},
            {"action": "transform", "node": ".", "position": [2, 0, 0]},
            {"action": "transform", "node": ".", "position": [2, 0, 0]},
        ]);
        let set = |before: Value| json!({"path": ".", "property": "visible", "before": before, "after": "false", "order": ["visible"]});
        let place = |from: f64| json!({"parts": [{"before": pose(from), "after": pose(2.)}]});
        let facts = [json!({}), json!({"before": pose(1.), "after": pose(1.)}), set(Value::Null), set(json!("false")), place(0.), place(2.)];
        let plan = plan(&document, list, &facts, Focus::Keep).unwrap();
        let told: Vec<_> = plan.changes.iter().map(|change| change.text.as_str()).collect();
        let expected = [
            "Crée Phare (OmniLight3D) sous Monde",
            "Déplace Maison/Lampe sous Monde",
            "Monde · visible : valeur par défaut → false",
            "Monde · visible a déjà cette valeur",
            "Place Monde : position (2, 0, 0)",
            "Monde est déjà à cette place",
        ];
        assert_eq!(told, expected);
        for step in resolve(&actions(json!([{"action": "set_property", "node": ".", "property": "visible", "value": true}, {"action": "transform", "node": ".", "scale": [2, 2, 2]}])), tree(), &class_of).unwrap() {
            assert!(!step.label().contains('.'), "{}", step.label());
        }
    }

    #[test]
    fn a_copy_is_created_and_what_is_deleted_is_neither_created_nor_selected() {
        let (_folder, document) = document();
        let list = json!([
            {"action": "duplicate", "nodes": ["Maison"], "as": ["copie"]},
            {"action": "create", "class": "Node3D", "parent": "Maison", "name": "Neuf"},
            {"action": "rename", "node": "@copie", "name": "Villa"},
            {"action": "delete", "nodes": ["Maison"]},
        ]);
        let plan = plan(&document, list, &[], Focus::Keep).unwrap();
        assert_eq!(plan.created, ["Villa"]);
        assert!(plan.change.after.is_empty(), "the lamp chosen was in the house");
        assert!(plan.text().contains("name=\"Lampe\" type=\"Node3D\" parent=\"Villa\"") && !plan.text().contains("Maison"), "{}", plan.text());
        let told: Vec<_> = plan.changes.iter().map(|change| change.text.as_str()).collect();
        assert_eq!((told[0], told[3]), ("Duplique Maison en Maison2", "Supprime Maison et les 3 nœuds à l’intérieur"));
    }

    #[test]
    fn a_resource_is_made_then_set_by_the_actions_after() {
        let (_folder, document) = document();
        let give = |property: &str, value: Value| json!({"action": "set_property", "node": "Maison/Mur", "property": property, "value": value});
        let list = json!([give("mesh", json!({"new": "BoxMesh"})), give("mesh›material", json!({"new": "ORMMaterial3D"})), give("mesh›material›metallic", json!(1)), give("mesh›size", json!([4, 1, 4])), give("skin", Value::Null)]);
        let slot = |resource: &str, property: &str, was: &str, stored: bool| json!({"path": "Maison/Mur", "resource": resource, "property": property, "holder": "", "was": was, "stored": stored, "order": [property]});
        let set = |resource: &str, property: &str, after: &str| json!({"path": "Maison/Mur", "resource": resource, "property": property, "before": null, "after": after, "order": [property]});
        let facts = [slot("", "mesh", "", false), slot("@0", "material", "", false), set("@1", "metallic", "1.0"), set("@0", "size", "Vector3(4, 1, 4)"), slot("", "skin", "", false)];
        let made = plan(&document, list.clone(), &facts, Focus::Keep).unwrap();
        let text = made.text();
        let id = |class: &str| text.split(&format!("type=\"{class}\" id=\"")).nth(1).unwrap().split('"').next().unwrap().to_owned();
        let (mesh, material) = (id("BoxMesh"), id("ORMMaterial3D"));
        assert!(text.contains(&format!("[sub_resource type=\"ORMMaterial3D\" id=\"{material}\"]\nmetallic = 1.0\n\n[sub_resource type=\"BoxMesh\" id=\"{mesh}\"]\n")), "{text}");
        assert!(text.contains(&format!("material = SubResource(\"{material}\")")) && text.contains("size = Vector3(4, 1, 4)") && text.contains(&format!("mesh = SubResource(\"{mesh}\")")), "{text}");
        let told: Vec<_> = made.changes.iter().map(|change| (change.text.as_str(), change.changes)).collect();
        assert_eq!((told[0], told[4]), (("Maison/Mur · mesh : vide → nouveau BoxMesh", true), ("Maison/Mur · skin a déjà cette valeur", false)));
        assert_eq!(plan(&document, list, &facts, Focus::Keep).unwrap().text(), text);
        // Nothing uses the first ones once another takes the slot, or none.
        let both = json!([give("mesh", json!({"new": "BoxMesh"})), give("mesh›material", json!({"new": "ORMMaterial3D"})), give("mesh", json!({"new": "SphereMesh"})), give("mesh", Value::Null)]);
        let facts = [facts[0].clone(), facts[1].clone(), slot("", "mesh", "BoxMesh", true), slot("", "mesh", "SphereMesh", true)];
        let none = plan(&document, both, &facts, Focus::Keep).unwrap();
        assert_eq!(none.text(), SCENE);
        assert_eq!(none.changes[2].text, "Maison/Mur · mesh : BoxMesh → nouveau SphereMesh");
        assert_eq!(none.changes[3].text, "Maison/Mur · mesh : SphereMesh → vide");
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
