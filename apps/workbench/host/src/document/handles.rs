//! What a handle of the view changed: a shape or a curve, the node, or both in one edit.

use super::*;
use crate::OverrideDelta;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct HandleEdit {
    pub(crate) path: String,
    /// The embedded resource that holds the shape or the curve, and the file it is in.
    resource: String,
    file: String,
    changes: Vec<CanvasProperty>,
    order: Vec<String>,
    /// The lines of the node itself.
    node: Vec<CanvasProperty>,
    node_order: Vec<String>,
    /// Where a 3D node was and is, when one side of its shape stayed still.
    pose_before: Option<Pose>,
    pose: Option<Pose>,
    override_delta: Option<OverrideDelta>,
}

impl Document {
    /// One history entry for the whole drag. `overridden` is a node whose scene only
    /// stores what differs from its base.
    pub(crate) fn edit_handle(&self, edit: &HandleEdit, overridden: bool, selection: &[String]) -> Result<Option<SceneChange>, String> {
        let resource = if edit.changes.is_empty() { None } else { self.set_resource_lines(&edit.file, &edit.resource, &edit.changes, &edit.order, selection)? };
        // An edit of a resource file leaves the text of the scene as it was.
        let before = resource.as_ref().map_or(&self.text, |change| &change.text);
        let mut text = before.clone();
        for change in &edit.node {
            let (source, node) = self.node_section(&text, &edit.path)?;
            let stored = node.properties().find(|entry| entry.key() == change.name)
                .map(|entry| entry.value().ok_or("Valeur illisible.").map(|value| value.syntax().text().to_string()))
                .transpose()?;
            if stored.as_ref().is_some_and(|value| value != &change.before) {
                return Err("La valeur du fichier diffère de celle que Godot a chargée. Le nœud reste intact.".into());
            }
            text = write_property(&source, &node, &change.name, stored.as_deref(), change.after.as_deref(), &edit.node_order)?;
        }
        if let (Some(from), Some(to)) = (edit.pose_before, edit.pose) {
            text = if overridden {
                let delta = edit.override_delta.as_ref().ok_or("Godot n’a pas donné la surcharge de transformation.")?;
                let (source, node) = self.node_section(&text, &edit.path)?;
                write_property(&source, &node, "transform", delta.before.as_deref(), delta.after.as_deref(), &delta.order)?
            } else {
                self.moved_text(&text, &edit.path, Component::Position, from, to)?
            };
        }
        if text == *before {
            return Ok(resource);
        }
        let read = |file: &str| self.read_scene(file);
        let text = overrides::without_empty(&text, &edit.path, &read);
        Ok(Some(SceneChange {
            text,
            before: selection.to_vec(),
            after: selection.to_vec(),
            operation: SceneOperation::Property,
            file: resource.and_then(|change| change.file),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[sub_resource type=\"RectangleShape2D\" id=\"Shape_a\"]\nsize = Vector2(20, 10)\n\n[node name=\"Root\" type=\"Node2D\"]\n\n[node name=\"Shape\" type=\"CollisionShape2D\" parent=\".\"]\nposition = Vector2(4, 0)\nshape = SubResource(\"Shape_a\")\n";

    #[test]
    fn a_side_writes_the_shape_and_the_node_in_one_edit() {
        let mut document = Document::blank("handles.tscn".into());
        document.text = SCENE.to_owned();
        let edit: HandleEdit = serde_json::from_str(r#"{"path": "Shape", "resource": "Shape_a", "order": ["size"],
            "changes": [{"name": "size", "before": "Vector2(20, 10)", "after": "Vector2(30, 10)"}],
            "node": [{"name": "position", "before": "Vector2(4, 0)", "after": "Vector2(9, 0)"}], "node_order": ["position", "shape"]}"#).unwrap();
        let change = document.edit_handle(&edit, false, &["Shape".to_owned()]).unwrap().unwrap();
        assert_eq!(change.text, SCENE.replace("(20, 10)", "(30, 10)").replace("(4, 0)", "(9, 0)"));
        assert!(document.edit_handle(&HandleEdit { path: "Shape".into(), ..Default::default() }, false, &[]).unwrap().is_none());
        document.text = SCENE.replace("(4, 0)", "(5, 0)");
        assert!(document.edit_handle(&edit, false, &[]).is_err(), "the file is not the scene Godot loaded");
    }
}
