use super::duplicate::{
    duplication_roots, is_instance, resolve_scene_path, split_path, visit_paths,
};
use super::{SceneChange, SceneOperation, is_local_section, scene_node_path, span};
use gdsyntax::resource;
use std::collections::HashSet;
use std::ops::Range;

pub(super) fn plan(
    text: &str,
    selection: &[String],
    live_paths: &[String],
) -> Result<SceneChange, String> {
    if selection.is_empty() || selection.iter().any(|path| path == ".") {
        return Err("Sélectionnez des nœuds locaux autres que la racine.".into());
    }
    let roots = duplication_roots(selection)
        .into_iter()
        .collect::<HashSet<_>>();
    let parsed = resource::parse(text);
    let sections = parsed.file().sections().collect::<Vec<_>>();
    let mut authored = HashSet::new();
    let mut removed_names = HashSet::new();
    for section in &sections {
        let Some(path) = scene_node_path(section) else {
            continue;
        };
        if roots.contains(path.as_str())
            && ((!is_local_section(section) && !is_instance(section))
                || !authored.insert(path.clone()))
        {
            return Err(format!("Le nœud {path} est hérité ou en lecture seule."));
        }
        if in_subtree(&path, &roots) {
            removed_names.insert(split_path(&path).1.to_owned());
        }
    }
    if authored.len() != roots.len() {
        return Err("Un nœud sélectionné ne figure pas dans le fichier de scène.".into());
    }
    removed_names.extend(
        live_paths
            .iter()
            .filter(|path| in_subtree(path, &roots))
            .map(|path| split_path(path).1.to_owned()),
    );

    let mut changes = Vec::<(Range<usize>, &str)>::new();
    for section in &sections {
        let origin = scene_node_path(section);
        let kind = section.name();
        let endpoints: &[&str] = match kind.as_deref() {
            Some("connection") => &["from", "to"],
            Some("editable") => &["path"],
            _ => &[],
        };
        let removes_section = origin
            .as_deref()
            .is_some_and(|path| in_subtree(path, &roots))
            || endpoints.iter().any(|field| {
                section
                    .field_str(field)
                    .is_some_and(|path| in_subtree(&path, &roots))
            });
        if removes_section {
            changes.push((span(section), ""));
            continue;
        }

        for property in section.properties() {
            let Some(value) = property.value() else {
                continue;
            };
            let mut ambiguous = false;
            visit_paths(&value, &mut |path, argument| {
                let relative = origin
                    .as_deref()
                    .and_then(|origin| resolve_scene_path(origin, &path));
                if let Some(target) = relative {
                    if in_subtree(&target, &roots) {
                        changes.push((span(argument), "\"\""));
                    }
                } else {
                    ambiguous |= mentions_removed_name(&path, &removed_names);
                }
            });
            if ambiguous {
                return Err("Une ressource contient une référence ambiguë vers la sélection. La suppression a été annulée.".into());
            }
        }
        // Connection binds have no single node-relative context.
        if let Some(binds) = section.field("binds") {
            let mut ambiguous = false;
            visit_paths(&binds, &mut |path, _| {
                ambiguous |= mentions_removed_name(&path, &removed_names);
            });
            if ambiguous {
                return Err("Un signal conserve une référence ambiguë vers la sélection. La suppression a été annulée.".into());
            }
        }
    }
    changes.sort_unstable_by_key(|(span, _)| std::cmp::Reverse(span.start));
    let mut output = text.to_owned();
    for (span, value) in changes {
        output.replace_range(span, value);
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide après la suppression.".into());
    }
    Ok(SceneChange {
        text: output,
        before: selection.to_vec(),
        after: Vec::new(),
        operation: SceneOperation::Delete,
        file: None,
    })
}

fn mentions_removed_name(path: &str, names: &HashSet<String>) -> bool {
    path.split(':')
        .next()
        .unwrap_or_default()
        .split('/')
        .any(|part| names.contains(part.trim_start_matches('%')))
}

fn in_subtree(path: &str, roots: &HashSet<&str>) -> bool {
    let mut ancestor = path;
    loop {
        if roots.contains(ancestor) {
            return true;
        }
        let Some((parent, _)) = ancestor.rsplit_once('/') else {
            return false;
        };
        ancestor = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r#"[gd_scene format=3]

[node name="World" type="Node3D"]
metadata/path = NodePath("A/Child:position")

[node name="A" type="Node3D" parent="."]

[node name="Child" type="Node3D" parent="A"]

[node name="AA" type="Node3D" parent="."]
metadata/paths = [NodePath("../A/Child"), NodePath("../Other")]

[node name="Other" type="Node3D" parent="."]

[connection signal="tree_entered" from="A/Child" to="AA" method="show"]
[connection signal="tree_entered" from="AA" to="A" method="show"]
[connection signal="tree_entered" from="AA" to="Other" method="show"]
"#;

    #[test]
    fn removes_subtrees_and_clears_only_their_references() {
        let selection = ["A/Child", "A"].map(str::to_owned);
        let edit = plan(SCENE, &selection, &[]).unwrap();
        assert_eq!(edit.before, selection);
        assert!(edit.after.is_empty());
        assert!(!edit.text.contains("name=\"A\"") && !edit.text.contains("name=\"Child\""));
        assert!(edit.text.contains("name=\"AA\""));
        assert!(edit.text.contains(r#"metadata/path = NodePath("")"#));
        assert!(
            edit.text
                .contains(r#"metadata/paths = [NodePath(""), NodePath("../Other")]"#)
        );
        assert_eq!(edit.text.matches("[connection").count(), 1);
        assert!(edit.text.contains(r#"from="AA" to="Other""#));
    }

    #[test]
    fn protects_root_and_ambiguous_resource_scopes() {
        assert!(plan(SCENE, &[".".into()], &[]).is_err());
        assert!(plan(SCENE, &["Missing".into()], &[]).is_err());
        let with_track = SCENE.replace(
            "[node name=\"World\"",
            "[sub_resource type=\"Animation\" id=\"track\"]\ntracks/0/path = NodePath(\"A/Child:position\")\n[node name=\"World\"",
        );
        assert!(plan(&with_track, &["A".into()], &[]).is_err());
    }
}
