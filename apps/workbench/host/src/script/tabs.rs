//! Several scripts open at once. The one shown is `ScriptEditor::open`; the
//! others wait with their text, their undo history and their editor. A strip
//! above the text shows them all, and the project's session keeps the list.

use crate::system::PathText as _;
use super::{OpenScript, ScriptEditor};
use crate::layout::Panel;
use crate::{Workbench, theme};
use gpui::{ClickEvent, Context, div, prelude::*, px, rgb};
use std::path::{Path, PathBuf};

/// What each of the two code panels keeps for itself: Script, and Godot's
/// Éditeur de shader. The editor in hand has them in `ScriptEditor`, the other
/// one here. They trade places when the other one is used.
#[derive(Default)]
pub(super) struct Aside {
    pub(super) open: Option<OpenScript>,
    others: Vec<OpenScript>,
    place: usize,
    armed: Option<usize>,
    editing: bool,
    scroll: gpui::UniformListScrollHandle,
    pub(super) origin: gpui::Point<gpui::Pixels>,
    pub(super) height: gpui::Pixels,
    pub(super) component_bounds: gpui::Bounds<gpui::Pixels>,
    prompt: Option<super::navigate::Prompt>,
    prompt_active: bool,
    completion: Option<super::Completion>,
    asked: Option<super::worker::Asked>,
    pub(super) ui: super::godot_panel::CodeUi,
}

impl Aside {
    pub(super) fn list(&self) -> (Vec<&OpenScript>, usize) {
        (self.scripts().collect(), self.place)
    }

    fn scripts(&self) -> impl Iterator<Item = &OpenScript> {
        let (before, after) = self.others.split_at(self.place);
        before.iter().chain(&self.open).chain(after)
    }
}

impl ScriptEditor {
    /// The panel of the editor in hand.
    pub(crate) fn panel(&self) -> Panel {
        if self.shaders { Panel::Shader } else { Panel::Script }
    }

    /// Where the text of one of the two editors is in the window, for the tests.
    pub(crate) fn area_of(&self, shaders: bool) -> gpui::Bounds<gpui::Pixels> {
        if self.shaders == shaders { self.component_bounds } else { self.aside.component_bounds }
    }

    /// Trades the editor in hand for the other one, as it was left.
    pub(super) fn swap(&mut self) {
        use std::mem::swap;
        let aside = &mut self.aside;
        swap(&mut self.open, &mut aside.open);
        swap(&mut self.others, &mut aside.others);
        swap(&mut self.place, &mut aside.place);
        swap(&mut self.armed, &mut aside.armed);
        swap(&mut self.editing, &mut aside.editing);
        swap(&mut self.scroll, &mut aside.scroll);
        swap(&mut self.origin, &mut aside.origin);
        swap(&mut self.height, &mut aside.height);
        swap(&mut self.component_bounds, &mut aside.component_bounds);
        swap(&mut self.prompt, &mut aside.prompt);
        swap(&mut self.prompt_active, &mut aside.prompt_active);
        swap(&mut self.completion, &mut aside.completion);
        swap(&mut self.asked, &mut aside.asked);
        swap(&mut self.ui, &mut aside.ui);
        self.shaders = !self.shaders;
    }

    /// Takes in hand the shaders' editor, or the scripts' one. The other one
    /// no longer has the keys.
    pub(crate) fn hold(&mut self, shaders: bool) {
        if self.shaders == shaders {
            return;
        }
        self.editing = false;
        self.prompt_active = false;
        self.completion = None;
        self.asked = None;
        self.armed = None;
        self.swap();
    }

    /// Whether a file belongs to the shaders' editor.
    fn is_apart(&self, script: &OpenScript) -> bool {
        self.apart && script.shader
    }

    /// Shaders get their own editor, or go back among the scripts.
    fn separate(&mut self, apart: bool) {
        if self.apart == apart {
            return;
        }
        self.apart = apart;
        let held = self.open.as_ref().map(|open| open.path.clone());
        let (aside, shown) = (self.aside.open.as_ref().map(|open| open.path.clone()), self.shaders);
        let mut all: Vec<OpenScript> = Vec::new();
        for _ in 0..2 {
            let place = self.place;
            let open = self.open.take();
            let mut side = std::mem::take(&mut self.others);
            side.splice(place..place, open);
            // The scripts come before the shaders.
            let at = if self.shaders { all.len() } else { 0 };
            all.splice(at..at, side);
            self.place = 0;
            self.swap();
        }
        for script in all {
            self.hold(self.is_apart(&script));
            self.add(script);
        }
        // The files shown stay shown.
        for path in [aside, held].into_iter().flatten() {
            self.show_file(&path);
        }
        if self.open.is_none() {
            self.hold(shown && apart);
        }
    }

    /// Every open script, those of the other editor included.
    pub(crate) fn every(&self) -> impl Iterator<Item = &OpenScript> {
        self.scripts().chain(self.aside.scripts())
    }

    pub(crate) fn every_mut(&mut self) -> impl Iterator<Item = &mut OpenScript> {
        let (before, after) = self.others.split_at_mut(self.place);
        let aside = &mut self.aside;
        let (aside_before, aside_after) = aside.others.split_at_mut(aside.place);
        before.iter_mut().chain(&mut self.open).chain(after).chain(aside_before).chain(&mut aside.open).chain(aside_after)
    }

    /// Shows an open file, in its editor. False when it is not open.
    fn show_file(&mut self, path: &Path) -> bool {
        if self.find(path).is_none() {
            if !self.aside.scripts().any(|open| open.path == path) {
                return false;
            }
            self.hold(!self.shaders);
        }
        if let Some(index) = self.find(path) {
            self.show(index);
        }
        true
    }

    pub(crate) fn scripts(&self) -> impl Iterator<Item = &OpenScript> {
        let (before, after) = self.others.split_at(self.place);
        before.iter().chain(&self.open).chain(after)
    }

    pub(super) fn find(&self, path: &Path) -> Option<usize> {
        self.scripts().position(|open| open.path == path)
    }

    /// Adds a script after the one shown, and shows it, in its editor.
    pub(super) fn add(&mut self, script: OpenScript) {
        self.hold(self.is_apart(&script));
        if let Some(shown) = self.open.replace(script) {
            self.others.insert(self.place, shown);
            self.place += 1;
        }
        self.left();
    }

    /// Adds a script after the others; the one shown stays.
    pub(super) fn add_behind(&mut self, script: OpenScript) {
        let here = self.is_apart(&script) == self.shaders;
        if !here && self.aside.open.is_some() {
            self.aside.others.push(script);
        } else if self.open.is_none() || !here {
            self.add(script);
        } else {
            self.others.push(script);
        }
    }

    /// Shows another open script.
    pub(super) fn show(&mut self, index: usize) {
        if index == self.place && self.open.is_some() || index >= self.scripts().count() {
            return;
        }
        if let Some(shown) = self.open.take() {
            self.others.insert(self.place, shown);
        }
        let mut next = self.others.remove(index);
        // Another script may have changed what this one sees, and an analysis
        // that was waiting ended with the switch.
        next.analyzed = None;
        next.scheduled = None;
        next.report = false;
        self.open = Some(next);
        self.place = index;
        self.left();
    }

    /// What belonged to the script that was shown goes.
    fn left(&mut self) {
        self.completion = None;
        self.armed = None;
        if !matches!(self.prompt, Some(super::navigate::Prompt::Find(_))) {
            self.prompt = None;
            self.prompt_active = false;
        }
    }

    /// Closes a script, and shows the next one when it was the one shown.
    fn close(&mut self, index: usize) {
        if index != self.place {
            self.others.remove(index - usize::from(index > self.place));
            self.place -= usize::from(index < self.place);
            self.armed = None;
            return;
        }
        self.open = None;
        if self.others.is_empty() {
            self.editing = false;
            self.prompt = None;
            self.prompt_active = false;
        } else {
            // One place too far when the last tab closes.
            self.place = index.min(self.others.len());
            let next = index.min(self.others.len() - 1);
            self.show(next);
        }
        self.left();
    }
}

impl Workbench {
    /// Shows a script that is already open. False when it is not.
    pub(super) fn show_open_script(&mut self, path: &Path) -> bool {
        if !self.script.show_file(path) {
            return false;
        }
        self.remember_tabs();
        true
    }

    /// The next or the previous script of the strip, around its ends.
    pub(crate) fn step_script(&mut self, forward: bool) {
        let count = self.script.scripts().count();
        if count > 1 {
            self.script.show((self.script.place + if forward { 1 } else { count - 1 }) % count);
            self.script.editing = true;
            self.remember_tabs();
        }
    }

    /// Closes a script. A modified one asks for a second click, and its edits are lost.
    pub(crate) fn close_script(&mut self, index: usize) {
        let Some(open) = self.script.scripts().nth(index) else { return };
        if open.buffer.dirty() && self.script.armed != Some(index) {
            self.status = format!("{} n’est pas enregistré : fermez-le encore une fois pour perdre ses modifications.", open.resource);
            self.script.armed = Some(index);
            return;
        }
        self.status = format!("{} fermé.", open.resource);
        let path = open.path.clone();
        self.script.ui.closed(&path);
        self.script.close(index);
        self.remember_tabs();
    }

    pub(crate) fn close_shown_script(&mut self) {
        self.close_script(self.script.place);
    }

    /// Closes the scripts `gone` accepts, without a question: their files are.
    pub(crate) fn drop_scripts(&mut self, gone: impl Fn(&OpenScript) -> bool) {
        let shaders = self.script.shaders;
        let paths: Vec<PathBuf> = self.script.every().filter(|open| gone(open)).map(|open| open.path.clone()).collect();
        for path in paths {
            for _ in 0..2 {
                if let Some(index) = self.script.find(&path) {
                    self.script.close(index);
                }
                self.script.swap();
            }
        }
        debug_assert_eq!(self.script.shaders, shaders);
        self.remember_tabs();
    }

    /// Writes every open script with edits; false when one failed.
    pub(crate) fn save_scripts(&mut self) -> bool {
        let edited: Vec<PathBuf> = self.script.every().filter(|open| open.buffer.dirty()).map(|open| open.path.clone()).collect();
        // Every one is tried, and the first error stays shown.
        let mut failed = None;
        for path in edited {
            if !self.save_script_at(&path) {
                failed.get_or_insert_with(|| self.status.clone());
            }
        }
        let saved = failed.is_none();
        if let Some(error) = failed {
            self.status = error;
        }
        saved
    }

    /// Before each frame: where the shaders go, and which editor has the commands.
    /// Godot has one for the shaders under its main area. In the Workbench
    /// interface they are among the scripts, unless that panel is open.
    pub(crate) fn follow_script_panels(&mut self, cx: &gpui::App) {
        self.pull_script_component(cx);
        let open = self.layout.dock.as_ref().is_some_and(|dock| dock.contains(Panel::Shader));
        self.script.separate(open || self.layout.interface() == crate::commands::ProfileId::Godot);
        // The commands of the scripts go to the panel that is seen.
        let (held, other) = if self.script.shaders { (Panel::Shader, Panel::Script) } else { (Panel::Script, Panel::Shader) };
        if !self.panel_shown(held) && self.panel_shown(other) {
            self.script.hold(!self.script.shaders);
        }
        self.follow_code();
    }

    /// A click in one of the two panels: its editor takes the keys and the commands.
    pub(crate) fn take_editor(&mut self, shaders: bool, cx: &gpui::App) {
        if self.script.shaders != shaders {
            self.pull_script_component(cx);
            self.script.hold(shaders);
        }
    }

    /// The open scripts of the project and the one shown, for its session.
    pub(crate) fn script_session(&self) -> (Vec<String>, Option<String>) {
        let ours = |open: &OpenScript| open.resource.strip_prefix("res://").map(str::to_owned);
        let (held, aside) = (self.script.open.as_ref(), self.script.aside.open.as_ref());
        let (scripts, shaders) = if self.script.shaders { (aside, held) } else { (held, aside) };
        // The shader shown is written last: it is the one that opens last.
        let last = shaders.and_then(ours);
        let mut all: Vec<_> = self.script.every().filter_map(ours).filter(|path| Some(path) != last.as_ref()).collect();
        all.extend(last);
        (all, scripts.or(shaders).and_then(ours))
    }

    /// Opens the scripts of the last session, without showing the panel.
    pub(crate) fn restore_scripts(&mut self, scripts: &[String], shown: Option<&str>) {
        for script in scripts {
            let Ok(path) = self.files.absolute(Path::new(script)).and_then(|path| path.real()) else { continue };
            if let Ok(text) = std::fs::read_to_string(&path) {
                self.script.add(OpenScript::new(path, self.files.root(), text));
            }
        }
        if let Some(shown) = shown {
            self.script.show_file(&self.files.root().join(shown));
        }
    }

    /// The open scripts, above the text.
    pub(super) fn script_strip(&self, shaders: bool, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let palette = theme::get();
        let held = self.script.shaders == shaders;
        let (scripts, place): (Vec<&OpenScript>, usize) =
            if held { (self.script.scripts().collect(), self.script.place) } else { (self.script.aside.scripts().collect(), self.script.aside.place) };
        let names: Vec<_> = scripts.iter().map(|open| open.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
        let tabs = scripts.into_iter().enumerate().map(|(index, open)| {
            let active = index == place;
            // Two files with one name say their folder.
            let twice = names.iter().filter(|name| **name == names[index]).count() > 1;
            let folder = open.path.parent().and_then(Path::file_name).filter(|_| twice);
            let name = folder.map_or_else(|| names[index].clone(), |folder| format!("{}/{}", folder.to_string_lossy(), names[index]));
            let id = open.resource.clone();
            div()
                .id(("script-tab", index))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .h(theme::tall(22.))
                .pl_2()
                .pr_1()
                .rounded(crate::theme::medium())
                .cursor_pointer()
                .text_size(theme::text(12.))
                .bg(rgb(if active { palette.selected } else { palette.chrome }))
                .text_color(rgb(if active { palette.text } else { palette.muted }))
                .when(!active, |tab| tab.hover(|tab| tab.bg(rgb(palette.hover))))
                .tooltip(theme::hint(id.clone()))
                .children(self.property_point(format!("script:{id}"), cx))
                .child(name)
                .children(open.buffer.dirty().then(|| theme::dot(palette.warning)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.script.show(index);
                    this.script.editing = true;
                    this.remember_tabs();
                    cx.notify();
                }))
                .child(
                    div()
                        .id(("script-tab-close", index))
                        .relative()
                        .px_1()
                        .rounded(crate::theme::small())
                        .text_size(theme::text(11.))
                        .text_color(rgb(palette.disabled))
                        .hover(|close| close.text_color(rgb(palette.text)).bg(rgb(palette.control)))
                        .children(self.property_point(format!("script:close:{id}"), cx))
                        .child(theme::icon("Close", palette.muted).size(px(12.)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.close_script(index);
                            cx.notify();
                        })),
                )
        });
        div()
            .id("script-tabs")
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .w_full()
            .overflow_x_scroll()
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .children(tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(editor: &ScriptEditor) -> String {
        let shown = editor.open.as_ref().map(|open| open.path.clone());
        let name = |open: &OpenScript| {
            let name = open.path.file_name().unwrap().to_string_lossy().into_owned();
            if Some(&open.path) == shown.as_ref() { format!("[{name}]") } else { name }
        };
        editor.scripts().map(name).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn opens_beside_the_shown_script_and_closes_to_the_next() {
        let mut editor = ScriptEditor::default();
        let root = Path::new("/game");
        for name in ["a", "b", "c"] {
            editor.add(OpenScript::new(root.join(name), root, String::new()));
        }
        assert_eq!(names(&editor), "a b [c]");
        editor.show(0);
        editor.add(OpenScript::new(root.join("d"), root, String::new()));
        assert_eq!(names(&editor), "a [d] b c");
        editor.close(1);
        assert_eq!(names(&editor), "a [b] c");
        editor.close(0);
        assert_eq!(names(&editor), "[b] c");
        editor.close(1);
        assert_eq!(names(&editor), "[b]");
        editor.add(OpenScript::new(root.join("e"), root, String::new()));
        editor.close(1);
        assert_eq!(names(&editor), "[b]", "the last tab closes to the one before");
        editor.close(0);
        assert_eq!(names(&editor), "");
    }

    #[test]
    fn shaders_get_their_own_editor_and_come_back_among_the_scripts() {
        let mut editor = ScriptEditor::default();
        let root = Path::new("/game");
        for name in ["a.gd", "b.gdshader", "c.gd", "d.gdshader"] {
            editor.add(OpenScript::new(root.join(name), root, String::new()));
        }
        editor.show_file(&root.join("b.gdshader"));
        editor.separate(true);
        assert_eq!((names(&editor).as_str(), editor.panel()), ("[b.gdshader] d.gdshader", Panel::Shader));
        editor.hold(false);
        assert_eq!((names(&editor).as_str(), editor.every().count()), ("a.gd [c.gd]", 4));
        // A file opens in its own editor, whichever is in hand.
        editor.add(OpenScript::new(root.join("e.gdshaderinc"), root, String::new()));
        assert_eq!(names(&editor), "b.gdshader [e.gdshaderinc] d.gdshader");
        assert!(editor.show_file(&root.join("a.gd")) && editor.panel() == Panel::Script);
        editor.separate(false);
        assert_eq!((names(&editor).as_str(), editor.panel()), ("[a.gd] c.gd b.gdshader e.gdshaderinc d.gdshader", Panel::Script));
        assert_eq!(editor.aside.scripts().count(), 0);
    }
}
