//! The project's global classes (`class_name`), as the preview knows them. Godot
//! reads their list when it starts and only its editor changes it later. When a
//! script brings, moves or drops a class, the list is written as Godot's editor
//! would, and the preview starts again with it. Any other saved script is read
//! again in place, and the scene too when the variables it exports changed.

use crate::revival::State;
use crate::*;
use crate::system::PathText as _;
use gdanalyzer::ast::Kind;
use gdanalyzer::project::resolve_path;
use std::collections::BTreeMap;

const LIST: &str = ".godot/global_script_class_cache.cfg";
/// Our own scripts, in the preview's copy only.
const OWN: &str = "res://__workbench/";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Class {
    pub(crate) name: String,
    pub(crate) base: String,
    pub(crate) path: String,
    icon: String,
    language: String,
    pub(crate) is_abstract: bool,
    is_tool: bool,
}

/// The names that a new list brings, moves or drops.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Change {
    pub(crate) added: Vec<String>,
    pub(crate) changed: Vec<String>,
    pub(crate) gone: Vec<String>,
}

impl Change {
    fn between(old: &[Class], new: &[Class]) -> Option<Self> {
        let mut change = Self::default();
        for class in new {
            match old.iter().find(|known| known.name == class.name) {
                None => change.added.push(class.name.clone()),
                Some(known) if (&known.base, &known.path) != (&class.base, &class.path) => change.changed.push(class.name.clone()),
                Some(_) => {}
            }
        }
        change.gone.extend(old.iter().filter(|known| !new.iter().any(|class| class.name == known.name)).map(|known| known.name.clone()));
        (change != Self::default()).then_some(change)
    }

    fn message(&self) -> String {
        match (self.added.as_slice(), self.changed.as_slice(), self.gone.as_slice()) {
            ([name], [], []) => format!("L’aperçu connaît la nouvelle classe {name}."),
            ([], [name], []) => format!("L’aperçu a repris la classe {name}."),
            ([], [], [name]) => format!("L’aperçu a oublié la classe {name}."),
            _ => "L’aperçu a repris les classes du projet.".into(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Classes {
    /// The list the running preview started with.
    pub(crate) known: Vec<Class>,
    /// A script changed since the last look.
    pub(crate) stale: bool,
    looking: bool,
    /// What the preview does not know yet: it starts again as soon as nothing is under way.
    waiting: Option<Change>,
    /// The scripts saved here that the preview has not read again.
    pub(crate) saved: Vec<String>,
    /// The preview is reading them.
    pub(crate) reading: bool,
    /// The scene has to load again, for the variables its scripts export.
    exports: bool,
}

impl Classes {
    /// Those of the preview that is starting.
    pub(crate) fn open(preview: &Path) -> Self {
        Self { known: read(preview), ..Self::default() }
    }

    /// A new process reads the list and every script.
    pub(crate) fn restart(&mut self, preview: &Path) {
        self.known = read(preview);
        self.saved.clear();
        (self.reading, self.exports) = (false, false);
    }

    /// The preview has read the saved scripts.
    pub(crate) fn scripts_read(&mut self, exports: bool) {
        self.reading = false;
        self.exports |= exports;
    }

    /// Whether the preview knows them all, for the tests.
    pub(crate) fn settled(&self) -> bool {
        !self.stale && !self.looking && self.waiting.is_none() && !self.reading && !self.exports
    }
}

fn quoted(value: &str) -> String {
    value.trim_start_matches('&').trim_matches('"').replace("\\\"", "\"").replace("\\\\", "\\")
}

/// The list in the preview's copy.
pub(crate) fn read(preview: &Path) -> Vec<Class> {
    let text = fs::read_to_string(preview.join(LIST)).unwrap_or_default();
    let mut classes = Vec::new();
    for line in text.lines() {
        if line.ends_with('{') {
            classes.push(Class::default());
        }
        let (Some(class), Some((key, value))) = (classes.last_mut(), line.trim_end_matches(',').split_once(": ")) else { continue };
        match key {
            "\"class\"" => class.name = quoted(value),
            "\"base\"" => class.base = quoted(value),
            "\"path\"" => class.path = quoted(value),
            "\"icon\"" => class.icon = quoted(value),
            "\"language\"" => class.language = quoted(value),
            "\"is_abstract\"" => class.is_abstract = value == "true",
            "\"is_tool\"" => class.is_tool = value == "true",
            _ => {}
        }
    }
    classes
}

fn write(preview: &Path, classes: &[Class]) -> std::io::Result<()> {
    let text = |value: &str| format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""));
    let entries: Vec<_> = classes
        .iter()
        .map(|class| {
            format!(
                "{{\n\"base\": &{},\n\"class\": &{},\n\"icon\": {},\n\"is_abstract\": {},\n\"is_tool\": {},\n\"language\": &{},\n\"path\": {}\n}}",
                text(&class.base),
                text(&class.name),
                text(&class.icon),
                class.is_abstract,
                class.is_tool,
                text(&class.language),
                text(&class.path)
            )
        })
        .collect();
    fs::create_dir_all(preview.join(".godot"))?;
    fs::write(preview.join(LIST), format!("list=[{}]\n", entries.join(", ")))
}

/// What comes before the first member of a script: all that its class needs.
fn head(source: &str) -> &str {
    const MEMBERS: &[&str] = &["func ", "static ", "var ", "const ", "signal ", "enum ", "enum{", "class ", "@export", "@onready", "@rpc", "@warning_ignore"];
    let mut end = 0;
    for line in source.split_inclusive('\n') {
        if MEMBERS.iter().any(|member| line.starts_with(member)) {
            break;
        }
        end += line.len();
    }
    &source[..end]
}

/// The class a script declares, or a class without a name, and the script it
/// extends by its path.
fn declared(source: &str, path: &str) -> Option<(Class, Option<String>)> {
    let head = head(source);
    let script = gdanalyzer::lower::parse(head, path);
    let Kind::Class(class) = &script.tree[script.head?].kind else { return None };
    let icon = head.lines().find_map(|line| line.trim_start().strip_prefix("@icon(")?.split(['"', '\'']).nth(1));
    let base = match class.extends.as_slice() {
        [name] => script.tree.name_of(*name),
        _ => "RefCounted".into(),
    };
    let found = Class {
        name: class.identifier.map(|name| script.tree.name_of(name)).unwrap_or_default(),
        base,
        path: path.to_owned(),
        icon: icon.map(|icon| if icon.contains("://") { icon.to_owned() } else { resolve_path(path, icon) }).unwrap_or_default(),
        language: "GDScript".into(),
        is_abstract: class.is_abstract || head.lines().any(|line| line.trim_start().starts_with("@abstract")),
        is_tool: head.lines().any(|line| line.trim_start().starts_with("@tool")),
    };
    let extends = (!class.extends_path.is_empty()).then(|| resolve_path(path, &class.extends_path));
    Some((found, extends))
}

fn scripts(root: &Path) -> Vec<PathBuf> {
    let (mut found, mut folders) = (Vec::new(), vec![PathBuf::new()]);
    while let Some(folder) = folders.pop() {
        if root.join(&folder).join(".gdignore").exists() {
            continue;
        }
        for entry in fs::read_dir(root.join(&folder)).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let path = folder.join(name);
            // Through a link too, as Godot does: a link in the copy stays inside.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "gd") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The classes of the scripts, in the order Godot writes them. Two scripts may
/// declare the same one: the script that had it keeps it.
fn declared_classes(root: &Path, before: &[Class]) -> Vec<Class> {
    let source = |path: &str| fs::read_to_string(root.join(path.strip_prefix("res://")?)).ok();
    // As Godot, which gives the class that the other script extends.
    let base_of = |path: String| {
        let (mut path, mut seen) = (path, Vec::new());
        loop {
            let (class, extends) = declared(&source(&path)?, &path)?;
            let Some(next) = extends else { return Some(class.base) };
            seen.push(path);
            if seen.contains(&next) {
                return None;
            }
            path = next;
        }
    };
    let mut classes: BTreeMap<String, Class> =
        before.iter().filter(|class| class.language != "GDScript" || class.path.starts_with(OWN)).map(|class| (class.name.clone(), class.clone())).collect();
    for file in scripts(root) {
        let path = format!("res://{}", file.slashed());
        let Some(text) = source(&path).filter(|text| !path.starts_with(OWN) && text.contains("class_name")) else { continue };
        let Some((mut class, extends)) = declared(&text, &path) else { continue };
        if class.name.is_empty() {
            continue;
        }
        if let Some(base) = extends.and_then(base_of) {
            class.base = base;
        }
        let had = before.iter().any(|known| known.name == class.name && known.path == class.path);
        if had || !classes.contains_key(&class.name) {
            classes.insert(class.name.clone(), class);
        }
    }
    classes.into_values().collect()
}

/// Writes the list of the preview's copy again when its scripts no longer match
/// it. What the running preview, which started with `known`, does not know.
pub(crate) fn refresh(preview: &Path, known: &[Class]) -> Option<Change> {
    let listed = read(preview);
    let classes = declared_classes(preview, &listed);
    if classes != listed && write(preview, &classes).is_err() {
        return None;
    }
    Change::between(known, &classes)
}

impl Workbench {
    /// Nothing that loading the scene again would interrupt.
    fn can_load_again(&self) -> bool {
        self.external_idle()
            && !self.external.running()
            && self.revival.state == State::Running
            && self.rename_input.is_none()
            && self.placing.is_none()
            && !self.tree_dragging
            && !self.animation.previewing
    }

    /// The preview learns the classes that a changed script brings or drops.
    pub(crate) fn follow_classes(&mut self, cx: &mut Context<Self>) {
        if self.classes.waiting.is_some() && self.can_load_again() {
            let change = self.classes.waiting.take().expect("a change waits");
            self.restart_for_classes(&change, None);
        } else if self.classes.exports && self.can_load_again() {
            self.classes.exports = false;
            let status = self.status.clone();
            self.send_outside(&self.selected_paths.to_vec(), ReloadAction::Files { status });
        }
        if !self.classes.stale || self.classes.looking || self.external.running() {
            return;
        }
        (self.classes.stale, self.classes.looking) = (false, true);
        let change = self.look_for_classes();
        cx.spawn(async move |this, cx| {
            let change = change.await;
            let _ = this.update(cx, |this, cx| {
                this.classes.looking = false;
                this.classes.waiting = change.ok().flatten();
                let saved = std::mem::take(&mut this.classes.saved);
                // A preview that starts again reads them all.
                if this.classes.waiting.is_none() && !saved.is_empty() && this.revival.state == State::Running {
                    this.classes.reading = true;
                    this.send(&format!("saved_scripts {}", serde_json::json!(saved)));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts the preview again: the scene comes back as it stands, with its edits.
    pub(crate) fn restart_for_classes(&mut self, change: &Change, status: Option<String>) {
        self.classes.waiting = None;
        // A preview that is stopped reads the list when it starts.
        if self.revival.state != State::Running {
            return;
        }
        let message = change.message();
        self.revival.expect_stop(status.map_or(message.clone(), |status| format!("{status}. {message}")));
        self.engine.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn listed(root: &Path) -> Vec<(String, String, String)> {
        read(root).into_iter().map(|class| (class.name, class.base, class.path)).collect()
    }

    fn row(name: &str, base: &str, path: &str) -> (String, String, String) {
        (name.into(), base.into(), path.into())
    }

    #[test]
    fn follows_the_classes_of_the_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "mob.gd", "@tool\n@icon(\"mob.svg\")\nclass_name Mob\nextends Node3D\n\nclass Part extends Resource:\n\tvar a := 1\n");
        put(root, "foes/boss.gd", "## The class_name of the last level.\nclass_name Boss extends \"../mob.gd\"\n");
        put(root, "plain.gd", "extends Mob\n\n# class_name Nobody\n");
        put(root, "data.gd", "class_name Data\n");
        put(root, "hidden/.gdignore", "");
        put(root, "hidden/ghost.gd", "class_name Ghost\n");
        put(root, "__workbench/copy_effect.gd", "class_name CopyEffect\nextends CompositorEffect\n");
        let own = Class { name: "CopyEffect".into(), base: "CompositorEffect".into(), path: "res://__workbench/copy_effect.gd".into(), language: "GDScript".into(), ..Default::default() };
        write(root, std::slice::from_ref(&own)).unwrap();
        let known = read(root);
        assert_eq!(known, [own]);
        assert_eq!(refresh(root, &known).unwrap().added, ["Boss", "Data", "Mob"]);
        assert_eq!(
            listed(root),
            [
                row("Boss", "Node3D", "res://foes/boss.gd"),
                row("CopyEffect", "CompositorEffect", "res://__workbench/copy_effect.gd"),
                row("Data", "RefCounted", "res://data.gd"),
                row("Mob", "Node3D", "res://mob.gd"),
            ]
        );
        let mob = read(root).pop().unwrap();
        assert!(mob.is_tool && !mob.is_abstract && mob.icon == "res://mob.svg", "{mob:?}");

        let known = read(root);
        assert_eq!(refresh(root, &known), None);
        // Members and comments change nothing.
        put(root, "mob.gd", "@tool\n@icon(\"mob.svg\")\nclass_name Mob\nextends Node3D\nvar speed := 2.0\n");
        assert_eq!(refresh(root, &known), None);

        // A second script with the name, the first one moved, then gone.
        put(root, "a_copy.gd", "class_name Mob\nextends Node2D\n");
        assert_eq!(refresh(root, &known), None);
        fs::remove_file(root.join("a_copy.gd")).unwrap();
        fs::rename(root.join("mob.gd"), root.join("foes/mob.gd")).unwrap();
        put(root, "foes/boss.gd", "class_name Boss\nextends Mob\n");
        let moved = refresh(root, &known).unwrap();
        assert_eq!((moved.changed.as_slice(), moved.message().as_str()), (["Boss".to_owned(), "Mob".to_owned()].as_slice(), "L’aperçu a repris les classes du projet."));
        fs::remove_file(root.join("foes/mob.gd")).unwrap();
        assert_eq!(refresh(root, &known).unwrap().gone, ["Mob"]);
    }

    #[test]
    fn a_circle_of_scripts_ends() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "a.gd", "class_name A\nextends \"b.gd\"\n");
        put(dir.path(), "b.gd", "class_name B\nextends \"a.gd\"\n");
        assert_eq!(refresh(dir.path(), &[]).unwrap().added, ["A", "B"]);
    }
}
