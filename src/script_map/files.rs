//! The project's other files on the map: the scenes and resources that hold
//! the scripts, and the files the scripts and they load.
//!
//! gdhealth's graph links a script using a scene to the scripts in it
//! (`through a scene`). Here the scene is a file of its own: the script uses
//! the scene, and the scene holds its scripts.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use gdsyntax::project::{Graph, UseKind};

/// The files linked to the scripts, and their links.
#[derive(Debug, Default, PartialEq)]
pub struct ProjectFiles {
    /// Each file, as `res://` path without the prefix, and its kind:
    /// "scene", "resource", "image", "shader", "audio", "font" or "file".
    pub files: Vec<(String, &'static str)>,
    /// `[from, to, line, how]`: how is "script" (a scene or resource holds
    /// the script), "instance" (a scene holds another), "uses" (a scene or
    /// resource uses a file), or "load" (a script loads the file).
    pub links: Vec<(String, String, usize, &'static str)>,
}

/// The kind of file `path` is on the map; None for a script, or a file the
/// map leaves out.
fn kind(path: &str) -> Option<&'static str> {
    let extension = path.rsplit_once('.').map_or("", |(_, ext)| ext);
    Some(match extension.to_ascii_lowercase().as_str() {
        "tscn" | "scn" => "scene",
        "tres" | "res" => "resource",
        "png" | "jpg" | "jpeg" | "svg" | "webp" | "bmp" | "tga" | "exr" | "hdr" => "image",
        "gdshader" | "shader" | "gdshaderinc" => "shader",
        "wav" | "ogg" | "mp3" => "audio",
        "ttf" | "otf" | "woff" | "woff2" | "fnt" => "font",
        "gd" | "uid" | "import" | "godot" | "cfg" | "md" | "txt" => return None,
        _ => "file",
    })
}

/// The scenes and resources of the project at `root`, but in `addons/`, and
/// the files `scripts` and they use, with every link between them and the
/// scripts. Files linked to nothing of these are left out.
pub fn project_files(root: &Path, scripts: &[String]) -> ProjectFiles {
    let graph = Graph::build(root);
    let scripts: BTreeSet<&str> = scripts.iter().map(String::as_str).collect();
    let holders: Vec<&str> = (graph.forward.keys())
        .filter_map(|file| file.strip_prefix("res://"))
        .filter(|file| matches!(kind(file), Some("scene" | "resource")))
        .filter(|file| !file.starts_with("addons/"))
        .collect();
    let mut links = BTreeMap::new();
    let froms = scripts.iter().copied().chain(holders.iter().copied());
    for from in froms {
        let is_script = scripts.contains(from);
        for used in graph.uses(&format!("res://{from}")) {
            let Some(to) = used.to.strip_prefix("res://") else {
                continue;
            };
            if to.starts_with("addons/") || to == from {
                continue;
            }
            let how = match kind(to) {
                // A scene or resource holding a script; a script using
                // another is gdhealth's.
                None if !is_script && scripts.contains(to) => "script",
                None => continue,
                Some("scene") if !is_script => "instance",
                Some(_) if is_script => {
                    if used.kind == UseKind::Folder {
                        continue;
                    }
                    "load"
                }
                Some(_) => "uses",
            };
            links
                .entry((from.to_string(), to.to_string()))
                .or_insert((used.line, how));
        }
    }
    // A scene that holds nothing the map shows, and that nothing uses, is
    // left out with its links.
    let mut linked: BTreeMap<&str, usize> = BTreeMap::new();
    for (from, to) in links.keys() {
        *linked.entry(from).or_default() += 1;
        *linked.entry(to).or_default() += 1;
    }
    let files: Vec<(String, &'static str)> = (linked.keys())
        .filter_map(|path| Some((path.to_string(), kind(path)?)))
        .collect();
    ProjectFiles {
        files,
        links: links
            .into_iter()
            .map(|((from, to), (line, how))| (from, to, line, how))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_holds_its_scripts_and_uses_its_files() {
        let project = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = project.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("project.godot", "config_version=5\n");
        write(
            "player.gd",
            "extends Node\nconst HUD = preload(\"res://hud.tscn\")\n",
        );
        write("hud.gd", "extends Control\n");
        write(
            "hud.tscn",
            "[gd_scene format=3]\n\n\
             [ext_resource type=\"Script\" path=\"res://hud.gd\" id=\"1\"]\n\
             [ext_resource type=\"Texture2D\" path=\"res://icon.png\" id=\"2\"]\n\n\
             [node name=\"Hud\" type=\"Control\"]\nscript = ExtResource(\"1\")\n",
        );
        write("icon.png", "");
        write(
            "unused.tscn",
            "[gd_scene format=3]\n\n[node name=\"A\" type=\"Node\"]\n",
        );
        write(
            "addons/tool/tool.tscn",
            "[gd_scene format=3]\n\n\
             [ext_resource type=\"Script\" path=\"res://hud.gd\" id=\"1\"]\n",
        );

        let found = project_files(project.path(), &["player.gd".into(), "hud.gd".into()]);
        assert_eq!(
            found.files,
            vec![
                ("hud.tscn".to_string(), "scene"),
                ("icon.png".to_string(), "image")
            ]
        );
        let links: Vec<(&str, &str, &str)> = (found.links.iter())
            .map(|(from, to, _, how)| (from.as_str(), to.as_str(), *how))
            .collect();
        assert_eq!(
            links,
            vec![
                ("hud.tscn", "hud.gd", "script"),
                ("hud.tscn", "icon.png", "uses"),
                ("player.gd", "hud.tscn", "load"),
            ]
        );
    }
}
