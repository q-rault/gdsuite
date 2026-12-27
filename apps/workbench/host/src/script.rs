//! The Script panel: a GDScript editor, as a tab next to the 3D view like
//! Godot's Script screen.

pub mod buffer;
pub(crate) mod component;
pub mod complete;
pub mod diagnostics;
pub mod highlight;
pub mod navigate;
pub mod outline;
pub(crate) mod renamed;
pub mod scene_names;
pub mod shader_highlight;
pub(crate) mod godot_panel;
mod single;
use crate::system::PathText as _;
pub(crate) use single::is_text;
mod tabs;
mod worker;

use crate::{Workbench, layout::Panel, theme};
use buffer::{Buffer, Pos};
use diagnostics::{Diagnostic, Severity};
use gpui::{
    Context, Div, Keystroke, MouseButton, Pixels, Point, ScrollStrategy, UniformListScrollHandle, Window, canvas, div,
    prelude::*, px, rgb, rgba,
};
use std::path::{Path, PathBuf};
use gpui_component::input::{GutterColumn, InputHitArea};
use std::sync::Arc;

const FONT: &str = "Menlo";
const FONT_SIZE: f32 = 13.;
pub const LINE: f32 = 20.;
/// The pause in typing before the script is analyzed again.
const ANALYSIS_DELAY: std::time::Duration = std::time::Duration::from_millis(300);
/// Godot's background for a line with an error (its "mark" color).
const ERROR_LINE: u32 = 0xff786b4d;
/// Godot's colors for a breakpoint and for the line where the game is stopped.
pub(crate) const BREAKPOINT: u32 = 0xff4533;
const STOPPED: u32 = 0xfae345;
/// Godot’s color for a bookmark.
pub(crate) const BOOKMARK: u32 = 0x147dfa;
const BAR: f32 = 24.;

pub struct OpenScript {
    /// The file on disk.
    pub path: PathBuf,
    /// Its path in the project, res://….
    pub resource: String,
    /// What the file held when it was last read or written.
    pub(crate) disk: String,
    pub buffer: Buffer,
    pub(crate) component: Option<component::Component>,
    /// The lines at a version of the text, which the breakpoints follow.
    pub(crate) marked: Option<(u64, Vec<u64>)>,
    /// What gdanalyzer found, for the text at `analyzed`.
    pub diagnostics: Arc<Vec<Diagnostic>>,
    pub(crate) analyzed: Option<u64>,
    /// The text version an analysis waits for.
    scheduled: Option<u64>,
    /// It was saved: what the analysis finds goes to Sortie.
    report: bool,
    /// A Godot shader rather than a GDScript: Godot's preview checks it.
    pub shader: bool,
    pub language: outline::Language,
    /// Its parts, at a version of the text.
    outline: std::cell::RefCell<Option<(u64, std::rc::Rc<outline::Outline>)>>,
    /// The text version Godot is checking, for a shader.
    pub(crate) checking: Option<u64>,
    /// The lines marked by the user, and the text they were marked in.
    pub(crate) bookmarks: Vec<usize>,
    bookmarked: Option<(u64, Vec<String>)>,
}

impl OpenScript {
    fn new(path: PathBuf, root: &Path, text: String) -> Self {
        let resource = path.strip_prefix(root).map_or_else(|_| path.slashed(), |relative| format!("res://{}", relative.slashed()));
        Self {
            resource,
            buffer: Buffer::new(&text),
            disk: text,
            component: None,
            marked: None,
            diagnostics: Arc::default(),
            analyzed: None,
            scheduled: None,
            report: false,
            shader: is_shader(&path),
            language: outline::Language::of(&path),
            outline: Default::default(),
            checking: None,
            bookmarks: Vec::new(),
            bookmarked: None,
            path,
        }
    }

    /// Takes the text of its file, without its edits.
    pub(crate) fn read_again(&mut self, text: String) {
        let cursor = self.buffer.cursor;
        self.buffer = Buffer::new(&text);
        let line = cursor.line.min(self.buffer.lines().len() - 1);
        let col = self.buffer.line(line).floor_char_boundary(cursor.col);
        self.buffer.cursor = Pos::new(line, col);
        self.disk = text;
        self.component = None;
        self.marked = None;
        self.diagnostics = Arc::default();
        self.analyzed = None;
        self.scheduled = None;
        self.report = false;
        self.checking = None;
    }

    /// Whether it is a GDScript: only these have breakpoints, names and an analysis.
    pub(crate) fn is_script(&self) -> bool {
        self.language == outline::Language::Script
    }

    pub(crate) fn outline(&self) -> std::rc::Rc<outline::Outline> {
        let version = self.buffer.version();
        let mut kept = self.outline.borrow_mut();
        match kept.as_ref() {
            Some((at, outline)) if *at == version => outline.clone(),
            _ => {
                let outline = std::rc::Rc::new(outline::Outline::read(&self.buffer.text_lf(), self.language));
                *kept = Some((version, outline.clone()));
                outline
            }
        }
    }

    /// The text of the file, when another program changed it.
    pub(crate) fn newer(&self) -> Option<String> {
        std::fs::read_to_string(&self.path).ok().filter(|text| *text != self.disk)
    }
}

/// Whether a file is a Godot shader, or a shader include.
pub fn is_shader(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "gdshader" || ext == "gdshaderinc")
}

/// An error Godot found compiling a shader: its line, from 1.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct ShaderError {
    pub line: usize,
    pub message: String,
}

/// The names offered at the cursor, and the chosen one.
pub struct Completion {
    /// Where the typed word starts.
    pub start: Pos,
    pub items: Vec<complete::Item>,
    pub selected: usize,
}

/// The completion entries shown at once.
const COMPLETION_ROWS: usize = 8;

#[derive(Default)]
pub struct ScriptEditor {
    /// The script shown.
    pub open: Option<OpenScript>,
    /// The other open scripts, in the order of the strip, and where the one shown goes.
    others: Vec<OpenScript>,
    place: usize,
    /// A modified script whose × was clicked once: the next click closes it.
    armed: Option<usize>,
    /// Whether the editor takes the keys: after a click in its text, until a click elsewhere.
    pub editing: bool,
    /// Watches the keys for the editor in hand.
    keys: Option<gpui::Subscription>,
    scroll: UniformListScrollHandle,
    /// The top left corner of the text, after the line numbers, in the window.
    pub origin: Point<Pixels>,
    /// The step of the script test that ran last.
    pub test_step: u8,
    /// The editor in hand is the one of the shaders, and what the other one keeps.
    pub(crate) shaders: bool,
    aside: tabs::Aside,
    /// Shaders have their own editor.
    apart: bool,
    /// What their panel shows in Godot's interface.
    pub(crate) ui: godot_panel::CodeUi,
    /// The height of the text area, for Page Up and Page Down.
    height: Pixels,
    component_bounds: gpui::Bounds<Pixels>,
    /// The thread that has the project's scripts, for the analysis and the completion.
    worker: Option<worker::Worker>,
    /// The completion list it is looking for, and the number of the last one.
    asked: Option<worker::Asked>,
    latest: Arc<std::sync::atomic::AtomicU64>,
    /// The nodes renamed that the scripts must follow, and whether one is looked for.
    pub(crate) renamed: Vec<renamed::Renaming>,
    renaming: bool,
    /// The scripts that followed a rename, saved with its scene.
    pub(crate) with_scene: std::collections::BTreeMap<PathBuf, String>,
    /// What the renames changed, for their undo.
    renames: Vec<renamed::Change>,
    /// The test step to run once the next analysis is done.
    pub test_wait: Option<u8>,
    /// The find bar or Go to line, under the text.
    pub prompt: Option<navigate::Prompt>,
    /// Whether the prompt takes the keys.
    pub prompt_active: bool,
    /// The last find bar, for the next ⌘F.
    last_find: Option<navigate::FindBar>,
    /// The completion list under the cursor.
    pub completion: Option<Completion>,
    /// A new shader's file and its copy in the preview, until the scene has it.
    new_shader: Option<(PathBuf, PathBuf)>,
    /// The width of a character of the code font.
    char_width: Pixels,
    /// The list open under the path of the file, in the interfaces with one editor.
    pub(crate) trail: Option<single::Trail>,
    /// What the code of the selected node is, in Autour de l’objet.
    pub(crate) follows: single::Follows,
}

pub(crate) fn char_width(window: &Window) -> Pixels {
    let system = window.text_system();
    let font = system.resolve_font(&gpui::font(FONT));
    system.advance(font, px(FONT_SIZE), 'm').map_or(px(FONT_SIZE * 0.6), |size| size.width)
}

/// Godot's default script for a node (its `Node/default.gd` template).
pub(crate) fn template(class: &str) -> String {
    format!(
        "extends {class}\n\n\n# Called when the node enters the scene tree for the first time.\nfunc _ready() -> void:\n\tpass # Replace with function body.\n\n\n# Called every frame. 'delta' is the elapsed time since the previous frame.\nfunc _process(delta: float) -> void:\n\tpass\n"
    )
}

/// Godot's template for a new shader of this type.
pub(crate) fn shader_template(kind: &str) -> String {
    let light = |affected: &str| {
        format!(
            "\nvoid vertex() {{\n\t// Called for every vertex the material is visible on.\n}}\n\nvoid fragment() {{\n\t// Called for every pixel the material is visible on.\n}}\n\n//void light() {{\n//\t// Called for every pixel for every light affecting the {affected}.\n//\t// Uncomment to replace the default light processing function with this one.\n//}}\n"
        )
    };
    let body = match kind {
        "canvas_item" => light("CanvasItem"),
        "particles" => "\nvoid start() {\n\t// Called when a particle is spawned.\n}\n\nvoid process() {\n\t// Called every frame on existing particles (according to the Fixed FPS property).\n}\n".into(),
        "sky" => "\nvoid sky() {\n\t// Called for every visible pixel in the sky background, as well as all pixels\n\t// in the radiance cubemap.\n}\n".into(),
        "fog" => "\nvoid fog() {\n\t// Called once for every froxel that is touched by an axis-aligned bounding box\n\t// of the associated FogVolume. This means that froxels that just barely touch\n\t// a given FogVolume will still be used.\n}\n".into(),
        _ => light("material"),
    };
    format!("shader_type {kind};\n{body}")
}

/// A node name as Godot names its script: `ExtraFloor1` gives `extra_floor_1`.
pub(super) fn snake_case(name: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in name.chars() {
        let boundary = match previous {
            Some(p) if c.is_uppercase() => p.is_lowercase() || p.is_ascii_digit(),
            Some(p) if c.is_ascii_digit() => p.is_alphabetic(),
            Some(p) if c.is_alphabetic() => p.is_ascii_digit(),
            _ => false,
        };
        if c == ' ' || c == '-' {
            out.push('_');
        } else {
            if boundary && !out.ends_with('_') {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        }
        previous = Some(c);
    }
    out
}

/// Whether a key types text, rather than being a shortcut.
fn typed_text(key: &Keystroke) -> Option<&str> {
    let modifiers = &key.modifiers;
    if modifiers.platform || modifiers.control || modifiers.function {
        return None;
    }
    key.key_char.as_deref().filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
}

impl Workbench {
    /// Opens a script of the project, or another text file, in the Script panel.
    pub(super) fn open_script(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.load_script(path) {
            self.reveal_panel(self.script.panel(), cx);
        }
    }

    /// Opens a file in its editor, without showing the panel. False when it cannot.
    fn load_script(&mut self, path: &Path) -> bool {
        let path = match path.real() {
            Ok(path) => path,
            Err(error) => {
                self.status = format!("Impossible d’ouvrir le script. {error}");
                return false;
            }
        };
        self.script.follows.missing = None;
        if self.show_open_script(&path) {
            return true;
        }
        let resource = path.strip_prefix(self.files.root()).ok().map(|relative| format!("res://{}", relative.slashed()));
        if let Some(resource) = &resource {
            if self.signal_script_pending(resource) {
                self.status = "Attendez que la connexion soit appliquée.".into();
                return false;
            }
            if self.document.file_changed(resource) {
                self.status = "Enregistrez la scène avant d’ouvrir ce script modifié par une connexion.".into();
                return false;
            }
            if let Err(error) = self.check_file_free(resource) {
                self.status = error;
                return false;
            }
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                self.status = if error.kind() == std::io::ErrorKind::InvalidData {
                    format!("{} n’est pas un fichier texte.", path.file_name().unwrap_or_default().to_string_lossy())
                } else {
                    format!("Impossible de lire le script. {error}")
                };
                return false;
            }
        };
        let script = OpenScript::new(path, self.files.root(), text);
        self.status = format!("{} ouvert.", script.resource);
        self.script.add(script);
        self.remember_tabs();
        self.script.scroll.scroll_to_item(0, ScrollStrategy::Top);
        true
    }

    /// The open scripts take their new places, and their new texts if they name
    /// a file that moved. They had no edits.
    pub(crate) fn follow_script_move(&mut self, changes: &[crate::relocate::Move], linked: &[PathBuf]) {
        let root = self.files.root().to_path_buf();
        for open in self.script.every_mut() {
            let Ok(relative) = open.path.strip_prefix(&root).map(Path::to_path_buf) else { continue };
            let target = crate::relocate::target(changes, &relative);
            if let Some(target) = &target {
                open.path = root.join(target);
                open.resource = format!("res://{}", target.slashed());
            }
            if target.is_none() && !linked.contains(&relative) {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&open.path) {
                open.read_again(text);
            }
        }
    }

    /// Opens the script of the selected node.
    pub(super) fn open_node_script(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_paths.last().cloned() else {
            self.status = "Sélectionnez un nœud qui a un script.".into();
            return;
        };
        let Some(resource) = self.document.node_script(&path) else {
            self.status = "Ce nœud n’a pas de script dans un fichier du projet.".into();
            return;
        };
        match resource.strip_prefix("res://").map(|relative| self.files.absolute(Path::new(relative))) {
            Some(Ok(file)) => self.open_script(&file, cx),
            _ => self.status = format!("Script introuvable : {resource}"),
        }
    }

    /// Creates a script for the selected node, next to the scene, from Godot's
    /// default template, puts it in the node's `script` and opens it.
    pub(super) fn attach_script(&mut self, cx: &mut Context<Self>) {
        let Some(node) = self.attachable_node() else {
            self.status = "Sélectionnez un seul nœud de cette scène, sans script.".into();
            return;
        };
        let (path, name, class) = (node.path.clone(), node.name.clone(), node.class.clone());
        if self.busy() || self.properties.pending_edit.is_some() {
            self.status = "Une modification est déjà en cours.".into();
            return;
        }
        let folder = Path::new(&self.scene).parent().unwrap_or(Path::new("")).to_path_buf();
        let stem = snake_case(&name);
        let relative = (1..)
            .map(|count| folder.join(if count == 1 { format!("{stem}.gd") } else { format!("{stem}_{count}.gd") }))
            .find(|relative| self.files.new_file(relative).is_ok())
            .expect("a free name");
        let file = match self.files.new_file(&relative) {
            Ok(file) => file,
            Err(error) => {
                self.status = format!("Impossible de créer le script. {error}");
                return;
            }
        };
        // Godot's preview runs a copy of the project, which needs the file too.
        let text = template(&class);
        if let Err(error) = std::fs::write(&file, &text).and_then(|()| std::fs::write(self.preview.join(&relative), &text)) {
            self.status = format!("Impossible de créer le script. {error}");
            return;
        }
        self.files.refresh();
        let resource = format!("res://{}", relative.slashed());
        if let Err(error) = self.set_node_resource_file(&path, "script", Some(resource)) {
            self.status = error;
            return;
        }
        self.open_script(&file, cx);
    }

    fn attachable_node(&self) -> Option<&crate::SceneNode> {
        let [path] = self.selected_paths.as_slice() else { return None };
        let node = self.nodes.iter().find(|node| &node.path == path)?;
        (node.local && self.document.node_script(path).is_none()).then_some(node)
    }

    pub(super) fn can_attach_script(&self) -> bool {
        self.attachable_node().is_some()
    }

    pub(super) fn can_open_node_script(&self) -> bool {
        self.selected_paths.last().is_some_and(|path| self.document.node_script(path).is_some())
    }

    /// Writes a script or a shader of the project. The preview's copy, the open
    /// scenes and the other scripts follow.
    pub(crate) fn write_script(&mut self, path: &Path, resource: &str, text: &str) -> std::io::Result<()> {
        std::fs::write(path, text)?;
        if let Some(copy) = resource.strip_prefix("res://").map(|relative| self.preview.join(relative)).filter(|copy| copy.exists()) {
            let _ = std::fs::write(copy, text);
        }
        self.document.follow_saved_file(resource, text);
        self.follow_saved_files(&[crate::FileText { path: resource.to_owned(), text: text.to_owned() }]);
        if is_shader(path) {
            // The preview's materials take the new code at once, as in Godot's editor.
            let message = serde_json::json!({"path": resource, "code": text.replace("\r\n", "\n")});
            self.send(&format!("shader_code {message}"));
        } else if outline::Language::of(path) != outline::Language::Script {
            // An open scene or resource asks to be read again, as after another program.
            self.external.look_again = true;
        } else {
            // Other scripts may use this one: the next analysis reads the project again.
            self.reopen_script_project();
            self.classes.saved.push(resource.to_owned());
            self.debugger_script_saved(resource);
        }
        Ok(())
    }

    /// Writes the script shown; false when that failed.
    pub(super) fn save_script(&mut self) -> bool {
        match &self.script.open {
            Some(open) if open.buffer.dirty() => self.save_script_at(&open.path.clone()),
            _ => true,
        }
    }

    pub(crate) fn save_script_at(&mut self, path: &Path) -> bool {
        let Some(open) = self.script.every().find(|open| open.path == path) else { return true };
        let (resource, text, shader) = (open.resource.clone(), open.buffer.text(), open.shader);
        if let Err(error) = self.write_script(path, &resource, &text) {
            self.status = format!("Impossible d’enregistrer {resource}. {error}");
            return false;
        }
        self.status = format!("{resource} enregistré.");
        if let Some(open) = self.script.every_mut().find(|open| open.path == path) {
            open.buffer.mark_saved();
            open.disk = text;
            if let Some(component) = open.component.as_mut() {
                component.saved_text = open.buffer.text_lf();
            }
        }
        if let Some(open) = self.script.open.iter_mut().chain(&mut self.script.aside.open).find(|open| !shader && open.path == path) {
            // As Godot does on save, once the text is analyzed.
            if open.analyzed == Some(open.buffer.version()) {
                self.report_script_diagnostics(path);
            } else {
                open.report = true;
                open.scheduled = None;
            }
        }
        true
    }

    /// Analyzes the scripts shown after a pause in typing, or at once after a
    /// save, then runs a waiting test step.
    pub(super) fn schedule_script_analysis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for open in self.script.open.iter_mut().chain(&mut self.script.aside.open) {
            Self::schedule_analysis(open, window, cx);
        }
    }

    /// The script shown in one of the two panels, by its file.
    fn shown_script(&mut self, path: &Path) -> Option<&mut OpenScript> {
        self.script.open.iter_mut().chain(&mut self.script.aside.open).find(|open| open.path == path)
    }

    fn schedule_analysis(open: &mut OpenScript, window: &mut Window, cx: &mut Context<Self>) {
        let version = open.buffer.version();
        if open.analyzed == Some(version) || open.scheduled == Some(version) {
            return;
        }
        open.scheduled = Some(version);
        let path = open.path.clone();
        let delay = if open.report { std::time::Duration::ZERO } else { ANALYSIS_DELAY };
        cx.spawn_in(window, async move |entity, cx| {
            cx.background_executor().timer(delay).await;
            let asked = entity.update(cx, |this, _| {
                // A newer text waits for its own analysis.
                let open = this.shown_script(&path).filter(|open| open.buffer.version() == version)?;
                if open.analyzed == Some(version) {
                    return None;
                }
                if open.shader {
                    this.check_shader(&path);
                    return None;
                }
                if !open.is_script() {
                    // Nothing checks the other files.
                    open.analyzed = Some(version);
                    open.report = false;
                    return None;
                }
                let (text, resource) = (open.buffer.text_lf(), open.resource.clone());
                Some(this.script_worker().ask(move |known| diagnostics::analyze(known.project(), &text, &resource)))
            });
            let found = match asked {
                Ok(Some(asked)) => asked.await.ok(),
                _ => None,
            };
            let _ = cx.update(|window, cx| {
                let step = entity
                    .update(cx, |this, cx| {
                        let open = this.shown_script(&path).filter(|open| open.buffer.version() == version);
                        if let (Some(open), Some(found)) = (open, found) {
                            open.diagnostics = Arc::new(found);
                            open.analyzed = Some(version);
                            if std::mem::take(&mut open.report) {
                                this.report_script_diagnostics(&path);
                            }
                            cx.notify();
                        }
                        let analyzed = this.script.open.as_ref().is_some_and(|open| open.analyzed == Some(open.buffer.version()));
                        if analyzed { this.script.test_wait.take() } else { None }
                    })
                    .ok()
                    .flatten();
                if let Some(step) = step {
                    crate::verify::script::verify(step, &entity, window, cx);
                }
            });
        })
        .detach();
    }

    /// Has Godot compile the open shader in the preview; its answer comes back as a message.
    fn check_shader(&mut self, path: &Path) {
        let Some(open) = self.shown_script(path) else { return };
        let version = open.buffer.version();
        if open.checking != Some(version) {
            open.checking = Some(version);
            let message = serde_json::json!({"path": open.resource, "code": open.buffer.text_lf(), "version": version});
            self.send(&format!("shader_check {message}"));
        }
    }

    /// Writes the open script's errors and warnings in Sortie, as Godot does when it saves a script.
    fn report_script_diagnostics(&mut self, path: &Path) {
        let Some(open) = self.script.every().find(|open| open.path == path) else { return };
        for diagnostic in open.diagnostics.iter() {
            let level = match diagnostic.severity {
                Severity::Error if open.shader => "SHADER ERROR",
                Severity::Error => "ERROR",
                Severity::Warning => "WARNING",
            };
            self.output.stream.note(false, format!("{level}: {}:{} - {}", open.resource, diagnostic.line + 1, diagnostic.message));
        }
        self.output.stream.acknowledge();
    }

    /// Formats the open script with GDSuite's gdtidy, in one undo step, with
    /// the project's gdtidy.toml if there is one.
    pub(super) fn format_script(&mut self) {
        let Some(open) = self.script.open.as_mut() else {
            self.status = "Ouvrez un script pour le formater.".into();
            return;
        };
        if !open.is_script() {
            self.status = "Le formatage ne concerne que les scripts GDScript.".into();
            return;
        }
        let root = self.files.root().to_path_buf();
        let settings = open
            .path
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(&root))
            .find_map(|folder| std::fs::read_to_string(folder.join("gdtidy.toml")).ok())
            .unwrap_or_default();
        self.status = match gdtidy::embed::format(&open.buffer.text_lf(), &settings) {
            Ok(text) if open.buffer.replace_all(&text) => {
                let line = open.buffer.cursor.line;
                self.script.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
                format!("{} formaté avec gdtidy.", open.resource)
            }
            Ok(_) => format!("{} est déjà formaté.", open.resource),
            Err(error) => format!("Formatage impossible : {error}"),
        };
    }

    /// The diagnostic the bar under the script shows: the cursor's line's, or the first one.
    fn shown_diagnostic(open: &OpenScript) -> Option<&Diagnostic> {
        let line = open.buffer.cursor.line;
        open.diagnostics.iter().find(|diagnostic| diagnostic.line == line).or_else(|| open.diagnostics.first())
    }

    /// Puts the cursor on a diagnostic and shows its line.
    fn go_to_diagnostic(&mut self, line: usize, column: usize) {
        let Some(open) = self.script.open.as_mut() else { return };
        let text = open.buffer.line(line.min(open.buffer.lines().len() - 1));
        let col = text.char_indices().nth(column.saturating_sub(1)).map_or(text.len(), |(byte, _)| byte);
        open.buffer.set_cursor(Pos::new(line, col), false);
        self.script.editing = true;
        self.script.scroll.scroll_to_item(line, ScrollStrategy::Center);
    }

    pub(super) fn script_dirty(&self) -> bool {
        self.script.every().any(|open| open.buffer.dirty())
    }

    /// Handles a key while the script editor takes the keys, with the
    /// completion list first: it follows the typed word, and closes on
    /// other keys.
    pub(super) fn script_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = key.modifiers;
        let plain = !m.platform && !m.control && !m.alt && !m.shift;
        if self.script.editing && let Some(completion) = self.script.completion.as_mut() {
            let count = completion.items.len();
            match key.key.as_str() {
                "up" if plain => {
                    completion.selected = (completion.selected + count - 1) % count;
                    return true;
                }
                "down" if plain => {
                    completion.selected = (completion.selected + 1) % count;
                    return true;
                }
                "enter" | "tab" if plain => {
                    let index = completion.selected;
                    self.accept_completion(index);
                    return true;
                }
                "escape" => {
                    self.script.completion = None;
                    return true;
                }
                _ => {}
            }
        }
        if self.script.editing && key.key == "space" && m.control {
            self.refresh_completion(true, cx);
            return true;
        }
        if key.key == "escape" {
            self.script.asked = None;
        }
        // Outside macOS, gpui-component only has Ctrl+Y.
        if !crate::keys::MAC && self.script.editing && key.key == "z" && m.platform && m.shift {
            self.script_undo(true, window, cx);
            return true;
        }
        // gpui-component edits the text; the Workbench keeps its own commands.
        self.script.editing && match (key.key.as_str(), m.platform, m.control) {
            ("left", true, _) if m.control || m.alt => self.script_edit_key(key, window, cx),
            ("j", true, true) | ("g" | "l" | "s" | "k", true, _) |
            ("f", true, _) | ("r", true, _) if key.key != "r" || m.shift => self.script_edit_key(key, window, cx),
            ("w", true, false) => self.script_edit_key(key, window, cx),
            ("." | "," | ">" | "<", true, false) if m.shift => self.script_edit_key(key, window, cx),
            ("p", true, _) if m.shift => self.script_edit_key(key, window, cx),
            ("f", false, _) if m.alt && m.shift => self.script_edit_key(key, window, cx),
            ("f3", _, _) => self.script_edit_key(key, window, cx),
            _ => false,
        }
    }

    /// Replaces the typed word with the chosen name; a method's parentheses
    /// hold the cursor when it takes arguments.
    pub(crate) fn accept_completion(&mut self, index: usize) {
        let Some(completion) = self.script.completion.take() else { return };
        let (Some(item), Some(open)) = (completion.items.get(index), self.script.open.as_mut()) else { return };
        let cursor = open.buffer.cursor;
        open.buffer.select(completion.start, cursor);
        open.buffer.insert(&item.text());
        if item.arguments == Some(true) {
            open.buffer.move_left();
        }
        self.script.editing = true;
    }

    /// The Script panel's own commands while the editor has the keys.
    fn script_edit_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &key.modifiers;
        match key.key.as_str() {
            "left" if m.platform && (m.control || m.alt) => self.go_back(cx),
            "j" if m.platform && m.control => self.open_goto_function(),
            "k" if m.platform => {
                let Some(open) = self.script.open.as_mut() else { return false };
                let Some(mark) = open.language.comment() else { return true };
                open.buffer.toggle_comment(mark);
            }
            "f" | "r" if m.platform && m.shift => self.open_find_files(key.key == "r", cx),
            "f" if m.platform => self.open_find(m.alt),
            "w" if m.platform => self.close_shown_script(),
            "." | "," | ">" | "<" if m.platform => self.step_script(matches!(key.key.as_str(), "." | ">")),
            "l" if m.platform => self.open_goto_line(),
            "g" if m.platform => self.find_step(!m.shift),
            "f" if m.alt && m.shift && !m.platform => self.format_script(),
            "s" if m.platform => {
                self.save_script();
            }
            // Godot's quick opening also works from its script editor.
            "p" if m.platform && !m.shift => {
                self.script.editing = false;
                self.open_quick(crate::commands::Command::QuickOpen, window, cx);
            }
            "o" if m.platform => {
                let command = match (m.control, m.alt, m.shift) {
                    (true, ..) => crate::commands::Command::QuickOpen,
                    (_, true, _) => crate::commands::Command::QuickOpenScript,
                    (.., true) => crate::commands::Command::QuickOpenScene,
                    _ => return false,
                };
                self.script.editing = false;
                self.open_quick(command, window, cx);
            }
            "p" if m.platform && m.shift => {
                self.script.editing = false;
                self.open_command_search(window, cx);
            }
            "f3" => {
                self.script.editing = false;
                self.open_command_search(window, cx);
            }
            _ => return false,
        }
        true
    }

    /// The Script panel, or the one of the shaders.
    pub(super) fn script_panel(&self, shaders: bool, cx: &mut Context<Self>) -> Div {
        let content = if theme::godot() {
            self.godot_code_panel(shaders, cx)
        } else if self.layout.interface().modern() {
            self.single_code_panel(shaders, cx)
        } else {
            self.script_panel_content(shaders, cx)
        };
        div().size_full().child(
            content
                .id(if shaders { "shader-panel" } else { "script-panel" })
                // Before what is clicked: its editor takes the commands first.
                .capture_any_mouse_down(cx.listener(move |this, _, _, cx| this.take_editor(shaders, cx))),
        )
    }

    fn script_panel_content(&self, shaders: bool, cx: &mut Context<Self>) -> Div {
        let panel = if shaders { Panel::Shader } else { Panel::Script };
        let held = self.script.shaders == shaders;
        let palette = theme::get();
        let background = palette.code;
        let Some(open) = (if held { &self.script.open } else { &self.script.aside.open }) else {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(background))
                .child(self.pane_header(panel, "", None, cx))
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .text_size(theme::text(12.))
                        .text_color(rgb(palette.muted))
                        .child(if shaders {
                            "Double-cliquez sur un shader dans Fichiers, ou choisissez Nouveau shader… dans le menu Shader."
                        } else {
                            "Double-cliquez sur un script dans Fichiers, ou choisissez Ouvrir le script sur un nœud."
                        }),
                );
        };
        // The editor is created on the first render after the script opens.
        let Some(component) = &open.component else {
            return div().size_full().bg(rgb(background));
        };
        let detail = format!("{}{}", open.resource, if open.buffer.dirty() { " (modifié)" } else { "" });
        let prompt = if held { self.script_prompt_bar(cx) } else { None };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(background))
            .child(self.pane_header(panel, detail, None, cx))
            .child(self.script_strip(shaders, cx))
            .child(self.code_area(open, component, shaders, cx))
            .children(prompt)
            .child(self.script_bar(open, cx))
    }

    /// The text of an open file, with the completion list over it.
    fn code_area(&self, open: &OpenScript, component: &component::Component, shaders: bool, cx: &mut Context<Self>) -> Div {
        let state = component.state.clone();
        let entity = cx.entity().downgrade();
        let popup = if self.script.shaders == shaders { self.completion_popup(open, cx) } else { None };
        let scale = if theme::godot() { self.script.ui_of(shaders).scale() } else { 1. };
        div().relative().flex_1().min_h_0().overflow_hidden()
                    .children(self.point_of(format!("{}:code", if shaders { "shader" } else { "script" }), cx))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        this.script.editing = true;
                        let gutter = this.script.open.as_ref().and_then(|open| {
                            let hit = open.component.as_ref()?.state.read(cx).hit_test(event.position)?;
                            // The numbers select their line, as in Godot.
                            let marks = matches!(hit.area, InputHitArea::Gutter { column, .. } if column != Some(GutterColumn::LineNumbers) && column != Some(GutterColumn::FoldIcons));
                            hit.row.filter(|_| marks && open.is_script())
                        });
                        if let Some(row) = gutter {
                            this.toggle_breakpoint_at(Some(row));
                        } else if crate::keys::command(event.modifiers) && event.click_count == 1
                            && let Some(open) = this.script.open.as_mut()
                            && let Some(component) = &open.component
                            && let Some(hit) = component.state.read(cx).hit_test(event.position)
                            && let InputHitArea::Text { offset, .. } = hit.area
                        {
                            let pos = component::position(&open.buffer.text_lf(), offset);
                            open.buffer.set_cursor(pos, false);
                            this.go_to_definition(cx);
                        }
                        cx.notify();
                    }))
                    .child(canvas(
                        move |bounds, window, cx| {
                            let gutter = state.read(cx).line_number_width();
                            entity.update(cx, |this, _| {
                                let origin = bounds.origin + gpui::point(gutter + px(8.), px(4.));
                                let script = &mut this.script;
                                if script.shaders == shaders {
                                    (script.origin, script.height, script.component_bounds) = (origin, bounds.size.height, bounds);
                                } else {
                                    (script.aside.origin, script.aside.height, script.aside.component_bounds) = (origin, bounds.size.height, bounds);
                                }
                                this.script.char_width = char_width(window);
                            }).ok();
                        },
                        |_, _, _, _| {},
                    ).absolute().size_full())
                    .child(component::editor(&component.state, scale))
                    .children(popup)
    }

    /// The completion list, under the cursor's line, or over it near the bottom.
    fn completion_popup(&self, open: &OpenScript, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let completion = self.script.completion.as_ref()?;
        let palette = theme::get();
        let rows = completion.items.len().min(COMPLETION_ROWS);
        let height = px(LINE) * rows as f32 + px(2.);
        let state = open.component.as_ref()?.state.read(cx);
        let area = self.script.component_bounds;
        let start = component::offset(open, completion.start);
        let caret = state.range_to_bounds(&(start..start))?;
        let width = px(340.).min(area.size.width);
        let left = (caret.left() - area.left()).max(px(0.)).min(area.size.width - width);
        let (above, below) = (caret.top() - area.top(), caret.bottom() - area.top());
        let top = if below + height > self.script.height { (above - height).max(px(0.)) } else { below };
        let first = completion.selected.saturating_sub(COMPLETION_ROWS - 1);
        Some(
            div()
                .id("script-completion")
                .occlude()
                .absolute()
                .top(top)
                .left(left)
                .w(width)
                .bg(rgb(palette.field))
                .border_1()
                .border_color(rgb(palette.border))
                .rounded(crate::theme::small())
                .shadow_md()
                .children(completion.items.iter().enumerate().skip(first).take(rows).map(|(index, item)| {
                    div()
                        .id(("completion", index))
                        .relative()
                        .children(self.point_of(format!("completion:{index}"), cx))
                        .h(px(LINE))
                        .px_1()
                        .flex()
                        .items_center()
                        .gap_3()
                        .cursor_pointer()
                        .when(index == completion.selected, |row| row.bg(rgba(palette.accent << 8 | 0x66)))
                        .child(div().flex_1().overflow_hidden().whitespace_nowrap().child(item.name.clone()))
                        .child(div().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(item.detail.clone().unwrap_or_else(|| item.kind.label().to_owned())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.accept_completion(index);
                            cx.notify();
                        }))
                })),
        )
    }

    /// The diagnostic of the cursor's line, or the first one. A click goes to it.
    fn script_diagnostic(&self, open: &OpenScript, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        div().id("script-diagnostic").flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(theme::text(12.)).when_some(Self::shown_diagnostic(open).cloned(), |label, diagnostic| {
            let (line, column) = (diagnostic.line, diagnostic.column);
            label
                .text_color(rgba(diagnostic.severity.color()))
                .cursor_pointer()
                .child(format!("Ligne {} ({}) : {}", line + 1, column, diagnostic.message))
                .relative()
                .children(self.point_of("script:diagnostic".into(), cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.go_to_diagnostic(line, column);
                    cx.notify();
                }))
        })
    }

    /// The bar under the text, as in Godot's script editor: the diagnostic of
    /// the cursor's line, or the first one, then the counts.
    fn script_bar(&self, open: &OpenScript, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let count = |severity| open.diagnostics.iter().filter(|diagnostic| diagnostic.severity == severity).count();
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        let tally = |count: usize, one: &str, many: &str, severity: Severity| {
            div()
                .text_color(if count == 0 { rgb(palette.muted) } else { rgba(severity.color()) })
                .child(format!("{count} {}", if count == 1 { one } else { many }))
        };
        div()
            .h(px(BAR))
            .flex_none()
            .w_full()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .border_t_1()
            .border_color(rgb(palette.border))
            .text_size(theme::text(12.))
            .child(self.script_diagnostic(open, cx))
            .child(tally(errors, "erreur", "erreurs", Severity::Error))
            .child(tally(warnings, "avertissement", "avertissements", Severity::Warning))
    }
}

impl Workbench {
    /// Godot's answer to a shader check: its errors, if the text is still the same.
    pub(crate) fn shader_checked(&mut self, path: &str, version: u64, errors: &[ShaderError]) {
        let Some(open) = self.script.every_mut().find(|open| open.shader && open.resource == path) else { return };
        if open.checking != Some(version) {
            return;
        }
        open.checking = None;
        if open.buffer.version() != version {
            return;
        }
        let lines = open.buffer.lines();
        let mut found: Vec<Diagnostic> = Vec::new();
        for error in errors {
            let line = error.line.max(1) - 1;
            if found.iter().any(|diagnostic| diagnostic.line == line) {
                continue;
            }
            let range = diagnostics::word(lines.get(line).map_or("", String::as_str), i32::MAX);
            found.push(Diagnostic { line, column: 1, range, severity: Severity::Error, message: error.message.clone() });
        }
        open.diagnostics = Arc::new(found);
        open.analyzed = Some(version);
    }

    /// Creates a shader file from Godot's template and puts it in the material's
    /// `shader`. It opens once the scene has it.
    pub(crate) fn create_shader(&mut self, group: usize, index: usize, file: &str) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        let (name, kind) = self.shader_slot(group, index).ok_or("Cette propriété n’existe plus.")?;
        let relative = file.trim().trim_start_matches("res://").trim_start_matches('/');
        if !relative.ends_with(".gdshader") || relative.split('/').any(|part| matches!(part, "" | "." | ".." | ".gdshader")) {
            return Err("Entrez un chemin de fichier .gdshader dans le projet, par exemple stage/sol.gdshader.".into());
        }
        let source = self.files.new_file(Path::new(relative)).map_err(|error| error.to_string())?;
        // Godot's preview runs a copy of the project, which needs the file too.
        let copy = self.preview.join(relative);
        let text = shader_template(&kind);
        std::fs::write(&source, &text).and_then(|()| std::fs::write(&copy, &text)).map_err(|error| format!("Impossible de créer le shader. {error}"))?;
        self.files.refresh();
        self.script.new_shader = Some((source, copy));
        let result = self.set_resource_file(&name, Some(format!("res://{relative}")));
        if result.is_err() {
            self.discard_new_shader();
        }
        result
    }

    /// The scene has the new shader: it opens, as in Godot's editor.
    pub(crate) fn open_new_shader(&mut self, cx: &mut Context<Self>) {
        if let Some((source, _)) = self.script.new_shader.take() {
            self.open_script(&source, cx);
        }
    }

    /// The scene did not take the new shader: its file goes.
    pub(crate) fn discard_new_shader(&mut self) {
        if let Some((source, copy)) = self.script.new_shader.take() {
            let _ = std::fs::remove_file(source);
            let _ = std::fs::remove_file(copy);
            self.files.refresh();
        }
    }

    /// A free file name for the selected node's new shader, next to the scene.
    pub(crate) fn default_shader_file(&self) -> String {
        let node = self.selected_paths.last().and_then(|path| self.nodes.iter().find(|node| &node.path == path));
        let stem = node.map_or_else(|| "new_shader".to_owned(), |node| snake_case(&node.name));
        let folder = Path::new(&self.scene).parent().unwrap_or(Path::new(""));
        (1..)
            .map(|count| folder.join(if count == 1 { format!("{stem}.gdshader") } else { format!("{stem}_{count}.gdshader") }))
            .find(|relative| self.files.new_file(relative).is_ok())
            .map_or_else(String::new, |relative| relative.slashed())
    }

    /// Opens a file of the project given by its res:// path.
    pub(crate) fn open_resource_script(&mut self, resource: &str, cx: &mut Context<Self>) {
        match resource.strip_prefix("res://").map(|relative| self.files.absolute(Path::new(relative))) {
            Some(Ok(file)) => self.open_script(&file, cx),
            _ => self.status = format!("Fichier introuvable : {resource}"),
        }
    }

    /// Godot took a saved shader: its materials show the new code, and its
    /// errors go to Sortie, as in Godot's editor.
    pub(crate) fn shader_applied(&mut self, path: &str, applied: bool, errors: &[ShaderError]) {
        for error in errors {
            self.output.stream.note(false, format!("SHADER ERROR: {path}:{} - {}", error.line, error.message));
        }
        self.output.stream.acknowledge();
        if applied {
            // The inspector lists the parameters the shader has now.
            self.request_properties();
        } else {
            self.status = format!("{path} enregistré. L’aperçu ne l’utilise pas encore.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_named_as_godot_names_them() {
        assert_eq!(snake_case("ExtraFloor1"), "extra_floor_1");
        assert_eq!(snake_case("Player"), "player");
        assert_eq!(snake_case("HUD Label"), "hud_label");
        assert!(template("MeshInstance3D").starts_with("extends MeshInstance3D\n\n\n"));
    }

    #[test]
    fn godot_template_is_formatted_and_warns_like_godot() {
        let text = template("MeshInstance3D");
        assert_eq!(gdtidy::embed::format(&text, "").unwrap(), text);
        let found = diagnostics::analyze(&gdanalyzer::project::Project::new(), &text, "res://a.gd");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].line, found[0].severity), (9, Severity::Warning));
    }

    #[test]
    fn functions_are_listed_and_filtered() {
        let lines: Vec<String> = "extends Node\nfunc _ready() -> void:\n\tpass\nstatic func make():\n\tpass\nclass Inner:\n\tfunc ready_inner():\n\t\tpass\n"
            .split('\n')
            .map(str::to_owned)
            .collect();
        let names: Vec<_> = navigate::functions(&lines).into_iter().map(|f| (f.name, f.line, f.col)).collect();
        assert_eq!(names, [("_ready".to_string(), 1, 5), ("make".to_string(), 3, 12), ("ready_inner".to_string(), 6, 6)]);
        let found: Vec<_> = navigate::matching_functions(&lines, "READY").into_iter().map(|f| f.name).collect();
        assert_eq!(found, ["ready_inner", "_ready"], "names that start with the filter first");
    }
}
