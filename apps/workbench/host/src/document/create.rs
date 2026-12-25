use super::{SceneChange, SceneOperation, scene_node_path, serialize_number, span};
use crate::transform::Axes;
use gdsyntax::resource;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Cube,
    Sphere,
    Marker,
    Light,
    Camera,
    Spatial,
    /// Created from the Animation panel, never placed in the 3D view.
    AnimationPlayer,
    Node2D,
    Marker2D,
    Sprite2D,
    Polygon2D,
    Camera2D,
    Control,
    Label,
    Button,
    ColorRect,
    Panel,
    VBoxContainer,
    /// Any class of Godot, from the dialog that lists them all: added under
    /// its parent, never placed in the view.
    Class { class: &'static str, name: &'static str, control: bool },
}

impl NodeKind {
    pub const ALL: [Self; 6] = [
        Self::Cube,
        Self::Sphere,
        Self::Marker,
        Self::Light,
        Self::Camera,
        Self::Spatial,
    ];

    pub const CANVAS: [Self; 11] = [
        Self::Node2D,
        Self::Marker2D,
        Self::Sprite2D,
        Self::Polygon2D,
        Self::Camera2D,
        Self::Control,
        Self::Label,
        Self::Button,
        Self::ColorRect,
        Self::Panel,
        Self::VBoxContainer,
    ];

    pub fn is_control(self) -> bool {
        matches!(
            self,
            Self::Control
                | Self::Label
                | Self::Button
                | Self::ColorRect
                | Self::Panel
                | Self::VBoxContainer
                | Self::Class { control: true, .. }
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Sphere => "Sphère",
            Self::Marker => "Repère",
            Self::Light => "Lumière",
            Self::Camera => "Caméra",
            Self::Spatial => "Node3D",
            Self::AnimationPlayer => "AnimationPlayer",
            Self::Node2D => "Node2D",
            Self::Marker2D => "Marker2D",
            Self::Sprite2D => "Sprite2D",
            Self::Polygon2D => "Polygon2D",
            Self::Camera2D => "Camera2D",
            Self::Control => "Control",
            Self::Label => "Label",
            Self::Button => "Button",
            Self::ColorRect => "ColorRect",
            Self::Panel => "Panel",
            Self::VBoxContainer => "VBoxContainer",
            Self::Class { name, .. } => name,
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Cube | Self::Sphere => "MeshInstance3D",
            Self::Marker => "Marker3D",
            Self::Light => "OmniLight3D",
            Self::Camera => "Camera3D",
            Self::Class { class, .. } => class,
            other => other.label(),
        }
    }

    fn base_name(self) -> &'static str {
        match self {
            Self::Sphere => "Sphere",
            Self::Cube => "Cube",
            Self::Class { name, .. } => name,
            other => other.class(),
        }
    }

    fn primitive(self) -> Option<&'static str> {
        match self {
            Self::Cube => Some("BoxMesh"),
            Self::Sphere => Some("SphereMesh"),
            _ => None,
        }
    }
}

pub(super) enum Parent<'a> {
    Root,
    Inherited(super::inherited::ChildParent<'a>),
    Canvas { path: &'a str, managed: bool },
}

pub(super) fn plan(
    text: &str,
    kind: NodeKind,
    mut position: Axes,
    previous: &[String],
    live_paths: &[String],
    placement: Parent<'_>,
) -> Result<SceneChange, String> {
    let inherited_parent = match &placement {
        Parent::Inherited(parent) => Some(parent),
        _ => None,
    };
    let parsed = resource::parse(text);
    let sections = parsed.file().sections().collect::<Vec<_>>();
    let mut scene_nodes = sections
        .iter()
        .filter_map(|section| scene_node_path(section).map(|path| (section, path)));
    let (root, root_path) = scene_nodes
        .next()
        .ok_or("La scène n’a pas de nœud racine.")?;
    if root_path != "." {
        return Err("La scène n’a pas de nœud racine valide.".into());
    }
    let mut taken = live_paths.iter().cloned().collect::<HashSet<_>>();
    let mut ids = HashSet::new();
    let mut node_end = span(root).end;
    for (node, path) in std::iter::once((root, root_path)).chain(scene_nodes) {
        taken.insert(path);
        node_end = node_end.max(span(node).end);
        if let Some(id) = node.field("unique_id").and_then(|value| value.as_int()) {
            ids.insert(id);
        }
    }
    if let Some(parent) = inherited_parent {
        ids.extend(parent.base_ids);
    }
    let uid = (1..=i32::MAX)
        .find(|id| !ids.contains(&i64::from(*id)))
        .ok_or("Aucun identifiant de nœud disponible.")?;
    let parent = match &placement {
        Parent::Canvas { path, .. } => {
            super::find_scene_node(text, path)?;
            path
        }
        Parent::Inherited(parent) => parent.path,
        Parent::Root => ".",
    };
    let sibling_names = taken
        .iter()
        .filter_map(|path| {
            let (owner, name) = super::duplicate::split_path(path);
            (owner == parent).then(|| name.to_owned())
        })
        .collect();
    let name = available_name(kind.base_name(), &sibling_names);
    let path = super::duplicate::join_path(parent, &name);
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut primitive = None;
    let mut mesh_section = None;
    if let Some(mesh_class) = kind.primitive() {
        position[1] += 0.5;
        let base_id = format!("Workbench_{mesh_class}");
        let mut occupied = HashSet::new();
        for section in &sections {
            if section.name().as_deref() != Some("sub_resource") {
                continue;
            }
            if let Some(id) = section.field_str("id") {
                if (id == base_id || id.starts_with(&format!("{base_id}_")))
                    && section.field_str("type").as_deref() == Some(mesh_class)
                    && section.properties().next().is_none()
                {
                    primitive = Some(id.clone());
                }
                occupied.insert(id);
            }
        }
        if primitive.is_none() {
            let id = available_name(&format!("{base_id}_"), &occupied);
            mesh_section = Some(format!(
                "[sub_resource type=\"{mesh_class}\" id=\"{id}\"]{newline}{newline}"
            ));
            primitive = Some(id);
        }
    }

    let [x, y, z] = position
        .map(serialize_number)
        .map(|number| number.ok_or("Placement hors limites."));
    let index = inherited_parent
        .as_ref()
        .map(|parent| format!(" index=\"{}\"", parent.index))
        .unwrap_or_default();
    let parent_id = inherited_parent
        .as_ref()
        .and_then(|parent| parent.id)
        .filter(|_| super::inherited::section_at(text, parent).is_none());
    let parent_id = super::inherited::parent_field(parent_id);
    let header = format!(
        "[node name=\"{name}\" type=\"{}\" parent={}{parent_id}{index} unique_id={uid}]",
        kind.class(),
        serde_json::json!(parent)
    );
    let mut node = match placement {
        Parent::Canvas { managed, .. } => {
            format!(
                "{header}{}",
                canvas_fields(kind, [position[0], position[1]], managed, newline)?
            )
        }
        _ if matches!(kind, NodeKind::AnimationPlayer | NodeKind::Class { .. }) => header,
        _ => format!(
            "{header}{newline}transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, {}, {}, {})",
            x?, y?, z?
        ),
    };
    if let Some(id) = primitive {
        node.push_str(&format!("{newline}mesh = SubResource(\"{id}\")"));
    }
    let mut output = text.to_owned();
    if parent == "." {
        output.insert_str(node_end, &format!("{newline}{newline}{node}"));
    } else {
        let mut order = live_paths.to_vec();
        let at = order
            .iter()
            .rposition(|path| {
                path == parent
                    || path
                        .strip_prefix(parent)
                        .is_some_and(|tail| tail.starts_with('/'))
            })
            .ok_or("Parent absent de l’arbre Godot.")?;
        order.insert(at + 1, path.clone());
        super::inherited::insert_node(&mut output, &path, &node, &order)?;
    }
    if let Some(section) = mesh_section {
        output.insert_str(span(root).start, &section);
    }
    if !output.ends_with('\n') {
        output.push_str(newline);
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide avec ce nœud.".into());
    }
    Ok(SceneChange {
        text: output,
        before: previous.to_vec(),
        after: vec![path],
        operation: SceneOperation::Create,
        file: None,
    })
}

fn canvas_fields(
    kind: NodeKind,
    [x, y]: [f64; 2],
    managed: bool,
    newline: &str,
) -> Result<String, String> {
    if !x.is_finite() || !y.is_finite() {
        return Err("Placement hors limites.".into());
    }
    let mut fields = Vec::new();
    if let NodeKind::Class { control, .. } = kind {
        // The size Godot gives a control it adds.
        let fields = match (control, managed) {
            (false, _) => vec![],
            (true, true) => vec!["layout_mode = 2"],
            (true, false) => vec!["layout_mode = 0", "offset_right = 40.0", "offset_bottom = 40.0"],
        };
        return Ok(fields.into_iter().map(|field| format!("{newline}{field}")).collect());
    }
    if kind.is_control() {
        let size = match kind {
            NodeKind::Label | NodeKind::Button => [120., 36.],
            _ => [160., 96.],
        };
        if managed {
            fields.push(format!(
                "custom_minimum_size = Vector2({}, {})",
                size[0], size[1]
            ));
            fields.push("layout_mode = 2".into());
        } else {
            fields.push("layout_mode = 0".into());
            for (side, value) in
                ["left", "top", "right", "bottom"]
                    .into_iter()
                    .zip([x, y, x + size[0], y + size[1]])
            {
                if value != 0. {
                    fields.push(format!("offset_{side} = {value:?}"));
                }
            }
        }
        match kind {
            NodeKind::Button => fields.push("text = \"Bouton\"".into()),
            NodeKind::Label => fields.push("text = \"Texte\"".into()),
            NodeKind::ColorRect => fields.push("color = Color(0.25, 0.55, 0.85, 1)".into()),
            _ => {}
        }
    } else {
        if x != 0. || y != 0. {
            fields.push(format!("position = Vector2({x}, {y})"));
        }
        if kind == NodeKind::Polygon2D {
            fields.push("color = Color(0.25, 0.55, 0.85, 1)".into());
            fields.push("polygon = PackedVector2Array(-40, -30, 40, -30, 40, 30, -40, 30)".into());
        }
    }
    Ok(fields
        .into_iter()
        .map(|field| format!("{newline}{field}"))
        .collect())
}

pub(super) fn available_name(base: &str, occupied: &HashSet<String>) -> String {
    if !occupied.contains(base) {
        return base.to_owned();
    }
    (2..)
        .map(|index| format!("{base}{index}"))
        .find(|name| !occupied.contains(name))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"World\" type=\"Node3D\" unique_id=1]\n\n[node name=\"Cube\" type=\"Node3D\" parent=\".\" unique_id=2]\n";

    #[test]
    fn places_a_cube_at_scene_root_and_reuses_the_default_mesh() {
        let first = plan(
            SCENE,
            NodeKind::Cube,
            [1., 2., 3.],
            &["Cube".into()],
            &[],
            Parent::Root,
        )
        .unwrap();
        assert_eq!(first.after, ["Cube2"]);
        assert_eq!(first.before, ["Cube"]);
        assert!(first.text.contains("parent=\".\" unique_id=3"));
        assert!(
            first
                .text
                .contains("transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 2.5, 3)"),
            "{}",
            first.text
        );
        assert!(first.text.find("[sub_resource").unwrap() < first.text.find("[node").unwrap());
        let next = plan(
            &first.text,
            NodeKind::Cube,
            [0.; 3],
            &[],
            &["Cube3".into()],
            Parent::Root,
        )
        .unwrap();
        assert_eq!(next.after, ["Cube4"]);
        assert_eq!(next.text.matches("[sub_resource").count(), 1);
    }

    #[test]
    fn places_a_local_child_under_an_inherited_parent() {
        let scene = "[gd_scene format=3]\n\n[node name=\"World\" instance=ExtResource(\"1\")]\n";
        let live = [".", "Base", "Base/Marker3D", "Other"].map(String::from);
        let parent = super::super::inherited::ChildParent {
            path: "Base",
            index: 1,
            id: Some(200),
            base_ids: &[1, 200],
        };
        let change = plan(
            scene,
            NodeKind::Marker,
            [0.; 3],
            &[],
            &live,
            Parent::Inherited(parent),
        )
        .unwrap();
        assert_eq!(change.after, ["Base/Marker3D2"]);
        assert!(change.text.contains(
            "[node name=\"Marker3D2\" type=\"Marker3D\" parent=\"Base\" parent_id_path=PackedInt32Array(200) index=\"1\" unique_id=2]"
        ));
    }

    #[test]
    fn placed_helpers_do_not_add_mesh_resources() {
        let light = plan(SCENE, NodeKind::Light, [0., 1., 0.], &[], &[], Parent::Root).unwrap();
        assert!(light.text.contains("type=\"OmniLight3D\""));
        assert!(
            light
                .text
                .contains("transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0)"),
            "{}",
            light.text
        );
        assert!(!light.text.contains("[sub_resource"));
        assert!(
            plan(
                SCENE,
                NodeKind::Camera,
                [f64::INFINITY, 0., 0.],
                &[],
                &[],
                Parent::Root
            )
            .is_err()
        );
    }

    #[test]
    fn an_animation_player_has_no_position() {
        let player = plan(
            SCENE,
            NodeKind::AnimationPlayer,
            [0.; 3],
            &[],
            &[],
            Parent::Root,
        )
        .unwrap();
        assert!(
            player.text.trim_end().ends_with(
                "[node name=\"AnimationPlayer\" type=\"AnimationPlayer\" parent=\".\" unique_id=3]"
            ),
            "{}",
            player.text
        );
        assert_eq!(player.after, ["AnimationPlayer"]);
    }
}
