//! The icons of the buttons, nodes and files. Each theme names an icon set: a
//! folder of SVG files named as Godot names its icons, such as `ToolMove.svg`
//! or `MeshInstance3D.svg`. A set may hold only some icons, and Godot's own
//! set gives the others. The sets live in the app's `Resources/icons`, or in
//! the folder that `WORKBENCH_ICONS` names.

use crate::{SceneNode, theme};
use gpui::SharedString;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The set every other set falls back on.
pub const GODOT: &str = "godot";

// The icons of the editor's buttons, by Godot's names.
pub const ADD: &str = "Add";
pub const DUPLICATE: &str = "Duplicate";
pub const REMOVE: &str = "Remove";
/// Godot draws undo; redo shows it mirrored.
pub const UNDO: &str = "UndoRedo";
pub const SAVE: &str = "Save";
pub const MOVE: &str = "ToolMove";
pub const ROTATE: &str = "ToolRotate";
pub const SCALE: &str = "ToolScale";
pub const LOCAL_SPACE: &str = "Object";
pub const SNAP: &str = "Snap";
pub const SNAP_GRID: &str = "SnapGrid";
pub const MORE: &str = "GuiDropdown";
pub const FRAME: &str = "CenterView";
pub const ANCHORS: &str = "Anchor";
pub const LAYOUT: &str = "ControlLayout";
pub const PANELS: [&str; 4] = ["Panels1", "Panels2", "Panels3", "Panels4"];
pub const MAXIMIZE: &str = "DistractionFree";
pub const PARENT_FOLDER: &str = "ArrowUp";
pub const RELOAD: &str = "Reload";
pub const BACK: &str = "Back";
pub const FORWARD: &str = "Forward";
pub const SORT: &str = "Sort";
pub const FAVORITES: &str = "Favorites";
pub const FILE_LIST: &str = "FileList";
pub const FILE_PICTURES: &str = "FileThumbnail";
pub const REVERT: &str = "Reload";
pub const COPY: &str = "ActionCopy";
pub const RENAME: &str = "Rename";
pub const CLEAR: &str = "Clear";
pub const PLAY: &str = "Play";
pub const PAUSE: &str = "Pause";
pub const STOP: &str = "Stop";
pub const DEBUG_CONTINUE: &str = "DebugContinue";
pub const DEBUG_OVER: &str = "DebugNext";
pub const DEBUG_INTO: &str = "DebugStep";
pub const DEBUG_OUT: &str = "DebugOut";
pub const SKIP_BREAKPOINTS: &str = "DebugSkipBreakpointsOn";
pub const USE_BREAKPOINTS: &str = "DebugSkipBreakpointsOff";
pub const BREAKPOINT: &str = "Breakpoint";
pub const STOPPED_LINE: &str = "TextEditorPlay";
pub const PLAY_START: &str = "BackStart";
pub const BEZIER: &str = "EditBezier";
pub const KEY: &str = "Key";
pub const PREVIOUS: &str = "MoveUp";
pub const NEXT: &str = "MoveDown";
pub const MATCH_CASE: &str = "MatchCase";
pub const CLOSE: &str = "Close";
pub const EDIT: &str = "Edit";
pub const CHECK: &str = "ImportCheck";
pub const REVERSE: &str = "ReverseGradient";
pub const LIST: &str = "GuiTabMenuHl";
pub const PAINT: &str = "Paint";
pub const RECTANGLE: &str = "Rectangle";
pub const LINE: &str = "Line";
pub const SELECT: &str = "ToolSelect";
pub const RANDOM: &str = "RandomNumberGenerator";
pub const BUCKET: &str = "Bucket";
pub const PICKER: &str = "ColorPick";
pub const ERASER: &str = "Eraser";
pub const ROTATE_LEFT: &str = "RotateLeft";
pub const ROTATE_RIGHT: &str = "RotateRight";
pub const MIRROR_X: &str = "MirrorX";
pub const MIRROR_Y: &str = "MirrorY";

/// Every icon the editor names, for the check that the Godot set has them.
#[cfg(test)]
pub const ALL: &[&str] = &[
    ADD, DUPLICATE, REMOVE, UNDO, SAVE, MOVE, ROTATE, SCALE, LOCAL_SPACE, SNAP, FRAME, ANCHORS, LAYOUT, PANELS[0], PANELS[1],
    PANELS[2], PANELS[3], MAXIMIZE, PARENT_FOLDER, RELOAD, BACK, FORWARD, SORT, FAVORITES, FILE_LIST, FILE_PICTURES, REVERT, COPY, RENAME, CLEAR, PLAY, PAUSE, STOP,
    DEBUG_CONTINUE, DEBUG_OVER, DEBUG_INTO, DEBUG_OUT, SKIP_BREAKPOINTS, USE_BREAKPOINTS, BREAKPOINT, STOPPED_LINE,
    PLAY_START, BEZIER, KEY, PREVIOUS, NEXT, MATCH_CASE, CLOSE, EDIT, CHECK, REVERSE, LIST, PAINT, RECTANGLE, LINE, SELECT, RANDOM, BUCKET, PICKER, ERASER, ROTATE_LEFT, ROTATE_RIGHT, MIRROR_X, MIRROR_Y, "Folder", "PackedScene", "GDScript", "Shader", "Object", "ImageTexture", "AudioStream",
    "FontFile", "CSharpScript", "File", "Node", "Node2D", "Node3D", "Control",
    "DefaultProjectIcon",
];

/// Gives the code editor the icons beside its lines, by their file.
pub struct Assets;

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let file = Path::new(path);
        Ok(file.starts_with(directory()).then(|| std::fs::read(file)).transpose()?.map(Into::into))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

fn directory() -> &'static Path {
    static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
    DIRECTORY.get_or_init(|| {
        std::env::var_os("WORKBENCH_ICONS").map(PathBuf::from).unwrap_or_else(|| {
            let executable = std::env::current_exe().unwrap_or_default();
            // Contents/MacOS/gdsuite-workbench → Contents/Resources/icons
            executable.parent().and_then(Path::parent).map(|contents| contents.join("Resources/icons")).unwrap_or_default()
        })
    })
}

/// The file of an icon in the theme's set, else in Godot's set.
pub fn path(name: &str) -> Option<SharedString> {
    path_in(directory(), GODOT, name)
}

/// An icon with its own colors, `size` points wide. Godot's colors make them
/// more vivid, as Godot does since its 4.6 theme, and light ones darken them.
pub fn picture(path: &str, size: f32) -> gpui::Img {
    use gpui::{Styled, px};
    type Drawn = HashMap<(String, bool), std::sync::Arc<gpui::Image>>;
    static DRAWN: OnceLock<Mutex<Drawn>> = OnceLock::new();
    let dark = theme::dark();
    let key = (path.to_owned(), dark);
    let icon = if !dark || theme::current() == theme::ColorsId::Godot {
        let mut kept = DRAWN.get_or_init(Default::default).lock().unwrap();
        if !kept.contains_key(&key) && let Ok(text) = std::fs::read_to_string(path) {
            let bytes = if dark { vivid(&text) } else { on_light(&text) }.into_bytes();
            kept.insert(key.clone(), gpui::Image::from_bytes(gpui::ImageFormat::Svg, bytes).into());
        }
        kept.get(&key).cloned()
    } else {
        None
    };
    icon.map_or_else(|| gpui::img(PathBuf::from(path)), gpui::img).size(px(size))
}

/// What each color of the icons becomes on a light background, from Godot's
/// `editor_color_map.cpp`.
const ON_LIGHT: &[(&str, &str)] = &[
    ("ffffff", "414141"),
    ("000000", "bfbfbf"),
    ("e0e0e0", "5a5a5a"),
    ("b3b3b3", "363636"),
    ("f9f9f9", "606060"),
    ("5fb2ff", "0079f0"),
    ("003e7a", "2b74bb"),
    ("f7f5cf", "615f3a"),
    ("c38ef1", "a85de9"),
    ("8da5f3", "3d64dd"),
    ("7582a8", "6d83c8"),
    ("fc7f7f", "cd3838"),
    ("b56d6d", "be6a6a"),
    ("99c4ff", "4589e6"),
    ("869ebf", "7097cd"),
    ("ffa6bd", "e65c7f"),
    ("bf909c", "cd8b9c"),
    ("8eef97", "2fa139"),
    ("76ad7b", "64a66a"),
    ("f0caa0", "844b0e"),
    ("ff4545", "ff2929"),
    ("ffe345", "ffe337"),
    ("80ff45", "74ff34"),
    ("45ffa2", "2cff98"),
    ("45d7ff", "22ccff"),
    ("8045ff", "702aff"),
    ("ff4596", "ff2781"),
    ("e1da5b", "d6cf4b"),
    ("62aeff", "1678e0"),
    ("75d1e6", "41acc5"),
    ("84ffee", "49ccba"),
    ("f70000", "c91616"),
    ("eec315", "d58c0b"),
    ("dbee15", "b7d10a"),
    ("288027", "218309"),
    ("ffca5f", "fea900"),
    ("2998ff", "68b6ff"),
    ("a2d2ff", "4998e3"),
    ("69c4d4", "29a3cc"),
    ("ea7940", "bd5e2c"),
    ("ff2b88", "bd165f"),
    ("eac840", "bd9d1f"),
    ("3cf34e", "16a827"),
    ("2877f6", "236be6"),
    ("eae440", "9f9722"),
    ("a448f0", "9853ce"),
    ("5ad5c4", "0a9c88"),
    ("d6d6d6", "474747"),
    ("474747", "d6d6d6"),
    ("919191", "6e6e6e"),
    ("fce00e", "aa8d24"),
    ("0e71fc", "0350bd"),
    ("c6ced4", "828f9b"),
    ("41ecad", "25e3a0"),
    ("6f91f0", "6d8eeb"),
    ("5abbef", "4fb2e9"),
    ("35d4f4", "27ccf0"),
    ("4593ec", "4690e7"),
    ("ee5677", "ee7991"),
    ("e1ec41", "b2bb19"),
    ("54ed9e", "57e99f"),
    ("417aec", "6993ec"),
    ("55f3e3", "12d5c3"),
    ("f74949", "f77070"),
    ("44bd44", "46b946"),
    ("ec418e", "ec69a3"),
    ("f1738f", "ee758e"),
    ("41ec80", "2ce573"),
    ("b9ec41", "96ce1a"),
    ("f68f45", "f49047"),
    ("ac73f1", "ad76ee"),
    ("de66f0", "dc6aed"),
    ("f066bd", "ed6abd"),
    ("77ce57", "67c046"),
    ("ea686c", "d95256"),
    ("eac968", "d9b64f"),
    ("cf68ea", "c050dd"),
];

fn on_light(svg: &str) -> String {
    let mut parts = svg.split('#');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push('#');
        let digits = part.bytes().take_while(u8::is_ascii_hexdigit).count();
        let whole = match digits {
            3 => part[..3].chars().flat_map(|digit| [digit, digit]).collect(),
            6 => part[..6].to_ascii_lowercase(),
            _ => String::new(),
        };
        match ON_LIGHT.iter().find(|(from, _)| *from == whole).filter(|_| !out.ends_with("url(#")) {
            Some((_, to)) => {
                out.push_str(to);
                out.push_str(&part[digits..]);
            }
            None => out.push_str(part),
        }
    }
    out
}

/// The SVG with the saturation that Godot's editor gives its icons: each
/// channel goes twice as far from the color's average.
fn vivid(svg: &str) -> String {
    let mut parts = svg.split('#');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let digits = part.bytes().take_while(u8::is_ascii_hexdigit).count();
        let channel = |from: usize, len: usize| u8::from_str_radix(&part[from..from + len].repeat(3 - len), 16).unwrap_or_default();
        let color = match digits {
            3 => Some([0, 1, 2].map(|at| channel(at, 1))),
            6 => Some([0, 2, 4].map(|at| channel(at, 2))),
            _ => None,
        };
        out.push('#');
        // An identifier that looks like a color, such as `url(#a)`, is kept as it is.
        match color.filter(|_| !out.ends_with("url(#")) {
            Some(color) => {
                let average = color.iter().map(|&c| f32::from(c)).sum::<f32>() / 3.;
                for c in color {
                    let c = (average + 2. * (f32::from(c) - average)).round().clamp(0., 255.) as u8;
                    out.push_str(&format!("{c:02x}"));
                }
                out.push_str(&part[digits..]);
            }
            None => out.push_str(part),
        }
    }
    out
}

fn path_in(directory: &Path, set: &str, name: &str) -> Option<SharedString> {
    type Found = HashMap<(PathBuf, String, String), Option<SharedString>>;
    static FOUND: OnceLock<Mutex<Found>> = OnceLock::new();
    let key = (directory.to_path_buf(), set.to_owned(), name.to_owned());
    let mut found = FOUND.get_or_init(Default::default).lock().unwrap();
    found
        .entry(key)
        .or_insert_with(|| {
            [set, GODOT].into_iter().map(|set| directory.join(set).join(format!("{name}.svg"))).find(|file| file.is_file()).map(|file| file.to_string_lossy().into_owned().into())
        })
        .clone()
}

/// The icon of a node's class. Without one, the icon of the closest class the
/// editor knows: `Control`, `Node2D`, `Node3D` or `Node`.
pub fn class(row: &SceneNode) -> Option<SharedString> {
    path(&row.class).or_else(|| path(class_fallback(row.control, row.canvas, row.spatial)))
}

fn class_fallback(control: bool, canvas: bool, spatial: bool) -> &'static str {
    if control {
        "Control"
    } else if canvas {
        "Node2D"
    } else if spatial {
        "Node3D"
    } else {
        "Node"
    }
}

/// The icon of a file in the Files panel, as Godot shows it.
pub fn file(name: &str, directory: bool) -> &'static str {
    if directory {
        return "Folder";
    }
    match name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).as_deref() {
        Some("tscn" | "scn") => "PackedScene",
        Some("gd") => "GDScript",
        Some("gdshader" | "gdshaderinc") => "Shader",
        Some("tres" | "res") => "Object",
        Some("png" | "jpg" | "jpeg" | "webp" | "svg" | "bmp" | "tga") => "ImageTexture",
        Some("glb" | "gltf" | "blend" | "fbx" | "obj") => "PackedScene",
        Some("wav" | "ogg" | "mp3") => "AudioStream",
        Some("ttf" | "otf" | "woff" | "woff2") => "FontFile",
        Some("cs") => "CSharpScript",
        _ => "File",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_colors_as_vivid_as_godot_does() {
        // Read on a screenshot of Godot 4.8: its red is ff5555.
        assert_eq!(vivid(r##"<path fill="#fc7f7f" clip-path="url(#abc)"/>"##), r##"<path fill="#ff5555" clip-path="url(#abc)"/>"##);
        assert_eq!(vivid(r##"<path fill="#e0e0e0" stroke="#fff"/>"##), r##"<path fill="#e0e0e0" stroke="#ffffff"/>"##);
    }

    #[test]
    fn falls_back_on_godot_and_on_a_parent_class() {
        let directory = std::env::temp_dir().join(format!("workbench-icons-{}", std::process::id()));
        std::fs::create_dir_all(directory.join(GODOT)).unwrap();
        std::fs::create_dir_all(directory.join("mine")).unwrap();
        std::fs::write(directory.join(GODOT).join("ToolMove.svg"), "<svg/>").unwrap();
        std::fs::write(directory.join(GODOT).join("Save.svg"), "<svg/>").unwrap();
        std::fs::write(directory.join("mine").join("Save.svg"), "<svg/>").unwrap();
        let found = |name| path_in(&directory, "mine", name).map(|path| path.to_string());
        assert!(Path::new(&found("Save").unwrap()).ends_with("mine/Save.svg"), "the set's own icon");
        assert!(Path::new(&found("ToolMove").unwrap()).ends_with("godot/ToolMove.svg"), "Godot's icon");
        assert_eq!(found("Nothing"), None);
        assert_eq!(class_fallback(true, true, false), "Control");
        assert_eq!(class_fallback(false, true, false), "Node2D");
        assert_eq!(class_fallback(false, false, true), "Node3D");
        assert_eq!(file("level.tscn", false), "PackedScene");
        assert_eq!(file("enemy", true), "Folder");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_godot_set_holds_every_icon_the_editor_names() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
        if !directory.join(GODOT).is_dir() {
            return;
        }
        for name in ALL {
            assert!(path_in(&directory, GODOT, name).is_some(), "{name}.svg is missing");
        }
    }
}
