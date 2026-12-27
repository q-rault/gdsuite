//! The projects on this machine, without opening one: the recent ones, the
//! scene to open in each, and new projects written as Godot 4.8 writes them.

use crate::project::text;
use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

const VERSION: &str = "4.8";

/// `HOME`, which the tests change. Without it, as on Windows, what the system says.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).or_else(std::env::home_dir)
}

/// Where the settings, sessions and recovery copies are kept.
pub fn support() -> Option<PathBuf> {
    static FOLDER: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    FOLDER.get_or_init(|| home().map(|home| support_in(&crate::system::support(&home)))).clone()
}

/// The application was called Scene Workbench: its settings and sessions are
/// copied once. The old ones stay, for a version that still uses them.
fn support_in(parent: &Path) -> PathBuf {
    let folder = parent.join("GDSuite Workbench");
    let old = parent.join("Scene Workbench");
    if !folder.exists() && old.is_dir() && std::fs::create_dir_all(&folder).is_ok() {
        for name in ["layouts.json", "sessions.json"] {
            if old.join(name).is_file()
                && let Err(error) = std::fs::copy(old.join(name), folder.join(name))
            {
                eprintln!("{name} n’a pas été repris de Scene Workbench : {error}");
            }
        }
    }
    folder
}

/// A folder with the home folder written `~`.
pub fn short(folder: &Path) -> String {
    match home().and_then(|home| folder.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(inside) if inside.as_os_str().is_empty() => "~".into(),
        Some(inside) => format!("~/{}", inside.display()),
        None => folder.display().to_string(),
    }
}

/// What the list of projects shows of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub folder: PathBuf,
    pub name: String,
    /// The Godot version that saved it, such as `4.8`.
    pub version: Option<String>,
    pub icon: Option<PathBuf>,
    /// The last time Workbench opened it or a program changed its settings.
    pub used: SystemTime,
}

/// The text between quotes, with Godot's escapes read.
fn string(value: &str) -> Option<String> {
    let inner = value.trim().strip_prefix('"')?.strip_suffix('"')?;
    let mut read = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        read.push(match ch {
            '\\' => match chars.next()? {
                'n' => '\n',
                't' => '\t',
                other => other,
            },
            other => other,
        });
    }
    Some(read)
}

fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn setting(settings: &str, name: &str) -> Option<String> {
    string(text::value(settings, name)?).filter(|value| !value.is_empty())
}

/// The file of a `res://` path, relative to its project, when it stays inside.
fn relative(path: &str) -> Option<PathBuf> {
    let path = PathBuf::from(path.strip_prefix("res://")?);
    path.components().all(|part| matches!(part, Component::Normal(_))).then_some(path)
}

impl Project {
    pub fn read(folder: &Path) -> Result<Self, String> {
        let file = folder.join("project.godot");
        let settings = std::fs::read_to_string(&file)
            .map_err(|error| format!("Impossible de lire {}. {error}", file.display()))?;
        let name = setting(&settings, "application/config/name")
            .or_else(|| folder.file_name().map(|name| name.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let version = text::value(&settings, "application/config/features").and_then(|features| {
            features
                .split('"')
                .skip(1)
                .step_by(2)
                .find(|feature| feature.starts_with(|ch: char| ch.is_ascii_digit()))
                .map(str::to_owned)
        });
        let icon = setting(&settings, "application/config/icon")
            .and_then(|path| relative(&path))
            .map(|path| folder.join(path))
            .filter(|path| path.is_file());
        let used = file.metadata().and_then(|data| data.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        Ok(Self { folder: folder.to_path_buf(), name, version, icon, used })
    }

    /// Whether another version of Godot saved it last.
    pub fn other_version(&self) -> bool {
        self.version.as_deref() != Some(VERSION)
    }
}

/// The folders in Godot's own list of projects, which Workbench only reads.
fn godot_projects(list: &str) -> impl Iterator<Item = PathBuf> {
    list.lines().filter_map(|line| Some(PathBuf::from(line.trim().strip_prefix('[')?.strip_suffix(']')?)))
}

/// The projects Workbench has opened and those Godot lists, the last used
/// first. A project whose folder is gone is left out.
pub fn recent(opened: &BTreeMap<String, u64>, godot: Option<&Path>) -> Vec<Project> {
    let list = godot.and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
    let mut found: BTreeMap<PathBuf, Project> = BTreeMap::new();
    for folder in opened.keys().map(PathBuf::from).chain(godot_projects(&list)) {
        let Ok(folder) = folder.canonicalize() else { continue };
        let Ok(mut project) = Project::read(&folder) else { continue };
        if let Some(seconds) = opened.get(&*folder.to_string_lossy()) {
            project.used = project.used.max(SystemTime::UNIX_EPOCH + Duration::from_secs(*seconds));
        }
        found.insert(folder, project);
    }
    let mut projects: Vec<_> = found.into_values().collect();
    projects.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.name.cmp(&b.name)));
    projects
}

/// The scenes of a project: those near its root first, and add-ons last.
fn scenes(folder: &Path) -> Vec<PathBuf> {
    let mut scenes = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(relative) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder.join(&relative)) else { continue };
        let entries: Vec<_> = entries.flatten().collect();
        // Godot does not look in a folder with this file.
        if entries.iter().any(|entry| entry.file_name() == ".gdignore") {
            continue;
        }
        for entry in entries {
            let name = entry.file_name();
            let path = relative.join(&name);
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            // Links are not followed: `file_type` does not.
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(path),
                Ok(kind) if kind.is_file() && path.extension().is_some_and(|extension| extension == "tscn") => scenes.push(path),
                _ => {}
            }
        }
    }
    scenes.sort_by_key(|path| (path.starts_with("addons"), path.components().count(), path.clone()));
    scenes
}

/// The scene a `uid://` names: Godot writes it on the first line of the file.
fn scene_with_uid(folder: &Path, uid: &str) -> Option<PathBuf> {
    use std::io::{BufRead, BufReader};
    let field = format!("uid=\"{uid}\"");
    scenes(folder).into_iter().find(|path| {
        let mut line = String::new();
        std::fs::File::open(folder.join(path))
            .and_then(|file| BufReader::new(file).read_line(&mut line))
            .is_ok_and(|_| line.contains(&field))
    })
}

/// The scene to open in a project, relative to it: the one shown last, else
/// the main scene, else the first one found. None when it has no scene.
pub fn scene_to_open(folder: &Path, last: Option<&str>) -> Option<PathBuf> {
    let usable = |path: &PathBuf| {
        path.extension().is_some_and(|extension| extension == "tscn") && folder.join(path).is_file()
    };
    let main = || {
        let settings = std::fs::read_to_string(folder.join("project.godot")).ok()?;
        let main = setting(&settings, "application/run/main_scene")?;
        if main.starts_with("uid://") { scene_with_uid(folder, &main) } else { relative(&main) }
    };
    last.and_then(|last| relative(&format!("res://{last}")))
        .filter(usable)
        .or_else(|| main().filter(usable))
        .or_else(|| scenes(folder).into_iter().next())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Renderer {
    #[default]
    Forward,
    Mobile,
    Compatibility,
}

impl Renderer {
    pub const ALL: [Self; 3] = [Self::Forward, Self::Mobile, Self::Compatibility];

    pub fn label(self) -> &'static str {
        match self {
            Self::Forward => "Forward+",
            Self::Mobile => "Mobile",
            Self::Compatibility => "Compatibilité",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Forward => "Pour ordinateur. Toutes les fonctions 3D.",
            Self::Mobile => "Pour ordinateur et téléphone. Moins d’effets 3D, plus rapide sur des scènes simples.",
            Self::Compatibility => "Pour toutes les machines et le web. Le moins d’effets 3D.",
        }
    }

    fn feature(self) -> &'static str {
        match self {
            Self::Forward => "Forward Plus",
            Self::Mobile => "Mobile",
            Self::Compatibility => "GL Compatibility",
        }
    }

    /// Its lines in `[rendering]`. Godot leaves its default out.
    fn settings(self) -> &'static str {
        match self {
            Self::Forward => "",
            Self::Mobile => "renderer/rendering_method=\"mobile\"\n",
            Self::Compatibility => "renderer/rendering_method=\"gl_compatibility\"\nrenderer/rendering_method.mobile=\"gl_compatibility\"\n",
        }
    }
}

/// The root of a first scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Root {
    #[default]
    Space,
    Plane,
    Interface,
}

impl Root {
    pub const ALL: [Self; 3] = [Self::Space, Self::Plane, Self::Interface];

    pub fn label(self) -> &'static str {
        match self {
            Self::Space => "Scène 3D",
            Self::Plane => "Scène 2D",
            Self::Interface => "Interface",
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Space => "Node3D",
            Self::Plane => "Node2D",
            Self::Interface => "Control",
        }
    }

    /// The scene as Godot writes it. An interface fills the window.
    pub fn scene(self, name: &str) -> String {
        let fill = match self {
            Self::Interface => "layout_mode = 3\nanchors_preset = 15\nanchor_right = 1.0\nanchor_bottom = 1.0\ngrow_horizontal = 2\ngrow_vertical = 2\n",
            _ => "",
        };
        scene(name, self.class(), fill)
    }
}

/// A scene with one node, and the lines of its properties.
pub(crate) fn scene(name: &str, class: &str, properties: &str) -> String {
    format!(
        "[gd_scene format=3 uid=\"{}\"]\n\n[node name={} type=\"{class}\" unique_id={}]\n{properties}",
        new_uid(),
        quoted(name),
        (random() >> 33).max(1)
    )
}

/// A new identifier for a scene.
pub(crate) fn new_uid() -> String {
    uid(random() >> 1)
}

fn random() -> u64 {
    std::hash::RandomState::new().build_hasher().finish()
}

/// Godot's text of a resource id: base 34, letters up to `y` then digits up to `8`.
fn uid(mut id: u64) -> String {
    let mut text = Vec::new();
    loop {
        let digit = (id % 34) as u8;
        text.push(if digit < 25 { b'a' + digit } else { b'0' + digit - 25 });
        id /= 34;
        if id == 0 {
            break;
        }
    }
    text.reverse();
    format!("uid://{}", String::from_utf8(text).expect("ASCII"))
}

/// The folder name Godot proposes for a project: `mon-jeu` for « Mon jeu ».
pub fn folder_name(name: &str) -> String {
    let words: Vec<String> = crate::search::normalize(name)
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    if words.is_empty() { "nouveau-projet".into() } else { words.join("-") }
}

pub struct NewProject {
    pub folder: PathBuf,
    pub name: String,
    pub renderer: Renderer,
    pub root: Root,
    pub git: bool,
}

impl NewProject {
    /// The settings a new project of Godot 4.8 starts with, and the main scene.
    fn settings(&self) -> String {
        format!(
            "; Engine configuration file.\n\
             ; It's best edited using the editor UI and not directly,\n\
             ; since the parameters that go here are not all obvious.\n\
             ;\n\
             ; Format:\n\
             ;   [section] ; section goes between []\n\
             ;   param=value ; assign values to parameters\n\
             \n\
             config_version=5\n\
             \n[application]\n\n\
             config/name={}\n\
             run/main_scene=\"res://main.tscn\"\n\
             config/features=PackedStringArray(\"{VERSION}\", \"{}\")\n\
             config/icon=\"res://icon.svg\"\n\
             \n[display]\n\n\
             window/stretch/mode=\"canvas_items\"\n\
             window/stretch/aspect=\"expand\"\n\
             \n[gui]\n\n\
             common/auto_focus_strategy=1\n\
             \n[input_devices]\n\n\
             joypads/ignore_joypad_on_unfocused_application=true\n\
             \n[physics]\n\n\
             3d/physics_engine=\"Jolt Physics\"\n\
             \n[rendering]\n\n\
             rendering_device/driver.windows=\"d3d12\"\n\
             {}lights_and_shadows/multi_bounce_occlusion/enabled=true\n",
            quoted(&self.name),
            self.renderer.feature(),
            self.renderer.settings(),
        )
    }

    /// Writes the project in a folder that does not exist yet or is empty.
    pub fn create(&self, icon: &[u8]) -> Result<(), String> {
        let folder = &self.folder;
        let failed = |error: std::io::Error| format!("Impossible de créer {}. {error}", short(folder));
        if !folder.exists() {
            std::fs::create_dir(folder).map_err(failed)?;
        }
        let mut entries = std::fs::read_dir(folder).map_err(failed)?;
        if entries.any(|entry| entry.is_ok_and(|entry| entry.file_name() != ".DS_Store")) {
            return Err(format!("Le dossier {} contient déjà des fichiers.", short(folder)));
        }
        let mut files = vec![
            ("icon.svg", icon.to_vec()),
            ("main.tscn", self.root.scene("Main").into_bytes()),
            (".editorconfig", b"root = true\n\n[*]\ncharset = utf-8\n".to_vec()),
        ];
        if self.git {
            files.push((".gitignore", b"# Godot 4+ specific ignores\n.godot/\n/android/\n".to_vec()));
            files.push((".gitattributes", b"# Normalize EOL for all files that Git considers text files.\n* text=auto eol=lf\n".to_vec()));
        }
        // The settings go last: without them, the folder is not a project.
        files.push(("project.godot", self.settings().into_bytes()));
        for (name, content) in files {
            write_new(&folder.join(name), &content).map_err(failed)?;
        }
        Ok(())
    }
}

/// Writes a file that must not exist.
fn write_new(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::File::create_new(path)?.write_all(content)
}

/// Gives a project without scenes its first one, and makes it the main scene
/// unless the project names another.
pub fn create_first_scene(folder: &Path, root: Root) -> Result<PathBuf, String> {
    let settings = folder.join("project.godot");
    let failed = |error: std::io::Error| format!("Impossible de créer la scène. {error}");
    let before = std::fs::read_to_string(&settings).map_err(failed)?;
    write_new(&folder.join("main.tscn"), root.scene("Main").as_bytes()).map_err(failed)?;
    if setting(&before, "application/run/main_scene").is_none() {
        let change = text::Change {
            name: "application/run/main_scene".into(),
            after: Some("run/main_scene=\"res://main.tscn\"".into()),
            ..Default::default()
        };
        // Godot's order around this key.
        let order = ["run/main_scene", "config/features", "config/icon", "boot_splash/image"].map(str::to_owned);
        let after = text::apply(&before, &[change], &order)?;
        let mut staged = tempfile::NamedTempFile::new_in(folder).map_err(failed)?;
        std::io::Write::write_all(&mut staged, after.as_bytes()).map_err(failed)?;
        let permissions = settings.metadata().map_err(failed)?.permissions();
        staged.as_file().set_permissions(permissions).map_err(failed)?;
        staged.persist(&settings).map_err(|error| failed(error.error))?;
    }
    Ok("main.tscn".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(folder: &Path, name: &str, content: &str) {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn takes_the_settings_of_scene_workbench_once() {
        let parent = tempfile::tempdir().unwrap();
        write(parent.path(), "Scene Workbench/layouts.json", "old");
        write(parent.path(), "Scene Workbench/recovery/1.json", "copy");
        let folder = support_in(parent.path());
        assert_eq!(folder, parent.path().join("GDSuite Workbench"));
        assert_eq!(std::fs::read_to_string(folder.join("layouts.json")).unwrap(), "old");
        assert!(!folder.join("sessions.json").exists() && !folder.join("recovery").exists());
        assert!(parent.path().join("Scene Workbench/layouts.json").exists());
        write(&folder, "layouts.json", "new");
        support_in(parent.path());
        assert_eq!(std::fs::read_to_string(folder.join("layouts.json")).unwrap(), "new");
    }

    fn new_project(folder: PathBuf) -> NewProject {
        NewProject { folder, name: "Mon \"jeu\" \\ été".into(), renderer: Renderer::Compatibility, root: Root::Interface, git: true }
    }

    #[test]
    fn creates_a_project_that_reads_back_and_never_writes_over_files() {
        let temporary = tempfile::tempdir().unwrap();
        let folder = temporary.path().join("jeu");
        let new = new_project(folder.clone());
        new.create(b"<svg/>").unwrap();
        let project = Project::read(&folder).unwrap();
        assert_eq!((project.name.as_str(), project.version.as_deref()), ("Mon \"jeu\" \\ été", Some("4.8")));
        assert!(!project.other_version());
        assert_eq!(project.icon, Some(folder.join("icon.svg")));
        assert_eq!(scene_to_open(&folder, None), Some("main.tscn".into()));
        assert!(folder.join(".gitignore").is_file());
        assert!(new.create(b"").unwrap_err().contains("contient déjà"));
        assert_eq!(std::fs::read(folder.join("icon.svg")).unwrap(), b"<svg/>");
        assert!(new_project(temporary.path().join("no/parent")).create(b"").is_err());
    }

    #[test]
    fn opens_the_last_scene_then_the_main_one_then_the_first() {
        let temporary = tempfile::tempdir().unwrap();
        let folder = temporary.path();
        write(folder, "project.godot", "[application]\n\nrun/main_scene=\"uid://game\"\n");
        assert_eq!(scene_to_open(folder, None), None);
        write(folder, "addons/a.tscn", "[gd_scene format=3]\n");
        assert_eq!(scene_to_open(folder, None), Some("addons/a.tscn".into()));
        write(folder, "levels/one.tscn", "[gd_scene format=3]\n");
        write(folder, "hidden/.gdignore", "");
        write(folder, "hidden/a.tscn", "");
        assert_eq!(scene_to_open(folder, None), Some("levels/one.tscn".into()));
        write(folder, "levels/deep/game.tscn", "[gd_scene format=3 uid=\"uid://game\"]\n");
        assert_eq!(scene_to_open(folder, None), Some("levels/deep/game.tscn".into()));
        assert_eq!(scene_to_open(folder, Some("levels/one.tscn")), Some("levels/one.tscn".into()));
        assert_eq!(scene_to_open(folder, Some("gone.tscn")), Some("levels/deep/game.tscn".into()));
        assert_eq!(scene_to_open(folder, Some("../out.tscn")), Some("levels/deep/game.tscn".into()));
    }

    #[test]
    fn gives_a_first_scene_to_a_project_without_one() {
        let temporary = tempfile::tempdir().unwrap();
        let folder = temporary.path();
        write(folder, "project.godot", "; mine\n[application]\n\nconfig/name=\"A\"\nconfig/icon=\"res://i.svg\"\n");
        create_first_scene(folder, Root::Plane).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.join("project.godot")).unwrap(),
            "; mine\n[application]\n\nconfig/name=\"A\"\nrun/main_scene=\"res://main.tscn\"\nconfig/icon=\"res://i.svg\"\n"
        );
        assert!(std::fs::read_to_string(folder.join("main.tscn")).unwrap().contains("type=\"Node2D\""));
        assert!(create_first_scene(folder, Root::Plane).is_err(), "never over a file");
    }

    #[test]
    fn lists_the_last_used_projects_first_without_the_missing_ones() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        for name in ["old", "new [1]"] {
            write(&root, &format!("{name}/project.godot"), "config_version=5\n");
        }
        let list = root.join("projects.cfg");
        let folder = |name: &str| root.join(name).to_string_lossy().into_owned();
        write(&root, "projects.cfg", &format!("[{}]\n\nfavorite=false\n\n[{}]\n\nfavorite=true\n", folder("new [1]"), folder("gone")));
        let far = 32_503_680_000;
        let projects = recent(&BTreeMap::from([(folder("old"), far), (folder("gone"), far)]), Some(&list));
        assert_eq!(projects.iter().map(|project| project.name.as_str()).collect::<Vec<_>>(), ["old", "new [1]"]);
        assert!(projects[0].other_version(), "an unknown version is another one");
    }

    #[test]
    fn writes_ids_and_folder_names_as_godot_does() {
        // ResourceUID.id_to_text in Godot 4.8.
        assert_eq!([uid(0), uid(24), uid(25), uid(33), uid(34)], ["uid://a", "uid://y", "uid://0", "uid://8", "uid://ba"]);
        assert_eq!([folder_name("Mon  Jeu d’été !"), folder_name("  ")], ["mon-jeu-d-ete", "nouveau-projet"]);
    }
}
