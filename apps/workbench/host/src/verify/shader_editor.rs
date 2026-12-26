//! The `shader-editor` mode, in Godot's interface: a shader opens under the
//! 3D view while a script stays in the main area, each with its own text and
//! find bar. Then the menus, the list, the small map and the status bar of
//! Godot's editor. In the Workbench interface it goes back among the scripts.

use super::interface::Interface;
use crate::commands::{Command, ProfileId};
use crate::layout::Panel;
use crate::{TestInput, Workbench, demo, run_test_input};
use gpui::{App, EntityInputHandler, WeakEntity, Window, point, px};
use std::time::{Duration, Instant};

const SHADER: &str = "res://shader/tint.gdshader";
const SCRIPT: &str = "res://player/player.gd";
const STEPS: usize = 14;

impl Interface<'_> {
    pub(super) fn picture(&mut self) {
        if demo::recording() {
            self.draw();
            demo::frame(self.window, 900, None);
        }
    }

    /// Clicks after the text of a line, from 0, in one of the two editors.
    pub(super) fn click_code(&mut self, shaders: bool, line: usize) {
        self.draw();
        let area = self.with(|this| this.script.area_of(shaders));
        let at = point(area.right() - px(20.), area.top() + px(4. + crate::script::LINE * (line as f32 + 0.5)));
        run_test_input(TestInput::Click(at), self.window, self.cx);
        self.draw();
        self.with(|this| assert!(this.script.editing && this.script.shaders == shaders, "the clicked editor takes the keys at {at:?} of {area:?}"));
    }

    /// Types in the editor in hand, as macOS gives it the text.
    pub(super) fn type_code(&mut self, text: &str) {
        let state = self.with(|this| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone());
        state.update(self.cx, |editor, cx| editor.replace_text_in_range(None, text, self.window, cx));
        self.draw();
    }

    pub(super) fn open_file(&mut self, filter: &str, file: &str) {
        self.filter("Filtrer les fichiers", filter);
        let at = self.file(file);
        self.double_click(at);
    }

    /// The file and the text of the editor in hand.
    pub(super) fn held(&mut self) -> (String, String) {
        self.with(|this| this.script.open.as_ref().map(|open| (open.resource.clone(), open.buffer.text())).expect("an open file"))
    }

    pub(super) fn files(&mut self) -> Vec<String> {
        self.with(|this| this.script.scripts().map(|open| open.resource.clone()).collect())
    }

    /// Opens menus of the editor in hand one after the other, and chooses the last word.
    pub(super) fn choose_in(&mut self, menu: &str, path: &[&str]) {
        let tag = if self.with(|this| this.script.shaders) { "shader" } else { "script" };
        self.press(&format!("{tag}:{menu}"));
        for word in path {
            self.press(&format!("{tag}:menu:{word}"));
        }
        self.draw();
    }

    pub(super) fn shader_text(&mut self) -> String {
        self.held().1
    }

    pub(super) fn put_cursor(&mut self, line: usize, col: usize) {
        self.with(|this| {
            this.script.open.as_mut().unwrap().buffer.set_cursor(crate::script::buffer::Pos::new(line, col), false);
            this.script.editing = true;
        });
        self.draw();
    }

    pub(super) fn cursor(&mut self) -> (usize, usize) {
        self.with(|this| this.script.open.as_ref().map(|open| (open.buffer.cursor.line, open.buffer.cursor.col)).unwrap())
    }

    /// The first line shown, from 0, and how many rows the text takes with its folds.
    pub(super) fn view(&mut self) -> (f64, usize) {
        let state = self.with(|this| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone());
        self.draw();
        let state = state.read(self.cx);
        (-state.scroll_y_f64() / f64::from(f32::from(state.line_height().unwrap())), state.display_map().display_row_count())
    }

    /// Runs one step. False when it has to wait.
    fn shader_editor(&mut self, step: usize) -> bool {
        match step {
            0 => {
                // The gizmo of a selected node would hide the box.
                self.with(|this| {
                    this.send("frame");
                    this.select("", false);
                });
                demo::clip("shader-bottom");
                self.press("bottom:Éditeur de shader");
                self.shows(&[Panel::Shader, Panel::Viewport]);
                self.open_file("tint", "shader/tint.gdshader");
                self.shows(&[Panel::Shader, Panel::Viewport]);
                self.hides(&[Panel::Script]);
                assert_eq!(self.held().0, SHADER);
                self.picture();
                println!("SHADER EDITOR OPEN PASS under the 3D view, which stays");
            }
            1 => {
                self.click_code(true, 2);
                self.with(|this| {
                    let open = this.script.open.as_mut().unwrap();
                    assert_eq!(open.buffer.cursor.line, 2, "the clicked line");
                    let line = 4;
                    let end = open.buffer.line(line).len();
                    open.buffer.select(crate::script::buffer::Pos::new(line, 0), crate::script::buffer::Pos::new(line, end));
                    open.buffer.insert("\tALBEDO = vec3(0.0, 0.0, 1.0);");
                });
                self.picture();
                self.key("cmd-s");
            }
            2 => {
                let saved = self.with(|this| std::fs::read_to_string(this.files.root().join("shader/tint.gdshader")).unwrap());
                assert!(saved.contains("vec3(0.0, 0.0, 1.0)"), "{saved}");
                self.with(|this| {
                    this.pixels = None;
                    this.send("pixel_probe");
                });
            }
            3 => {
                let Some(color) = self.with(|this| this.pixels) else { return false };
                assert!(color[2] > 0.9 && color[0] < 0.1, "the box is blue under the open editor: {color:?}");
                self.picture();
                println!("SHADER EDITOR SAVE PASS the view shows the saved code, still on screen");
                self.open_file("player.gd", "player/player.gd");
                self.shows(&[Panel::Shader, Panel::Script]);
                self.hides(&[Panel::Viewport]);
                assert_eq!((self.held().0, self.files()), (SCRIPT.to_owned(), vec![SCRIPT.to_owned()]));
                self.picture();
            }
            4 => {
                let script = self.held().1;
                self.click_code(true, 0);
                self.type_code(" // teinte");
                self.draw();
                let (file, shader) = self.held();
                assert!(file == SHADER && shader.contains("; // teinte\n"), "{shader}");
                self.click_code(false, 0);
                assert_eq!(self.held(), (SCRIPT.to_owned(), script));
                self.picture();
                self.key("cmd-f");
                self.with(|this| assert!(this.script.prompt_active));
                self.click_code(true, 0);
                self.with(|this| assert!(this.script.prompt.is_none(), "the find bar stays with the script"));
                self.click_code(false, 0);
                self.with(|this| assert!(this.script.prompt.is_some()));
                println!("SHADER EDITOR BOTH PASS each keeps its text and its find bar");
            }
            5 => {
                // Both are checked, whichever has the keys.
                let checked = self.with(|this| this.script.every().all(|open| open.analyzed == Some(open.buffer.version())));
                if !checked {
                    return false;
                }
                self.click_code(true, 0);
                self.key("cmd-z");
                let left = self.held().1;
                assert!(!left.contains("teinte"), "{left}");
                assert!(self.with(|this| !this.script_dirty()));
                self.with(|this| assert_eq!(this.script_session(), (vec!["player/player.gd".into(), "shader/tint.gdshader".into()], Some("player/player.gd".into()))));
            }
            6 => {
                // The script leaves its place to the view; the panel gets some height.
                self.press("area:3D");
                self.shows(&[Panel::Viewport, Panel::Shader]);
                // Narrow docks leave room for all of Godot's bar.
                self.with(|this| {
                    this.layout.set_share(&[], 0.18);
                    this.layout.set_share(&[true], 0.82);
                    this.layout.set_share(&[true, false], 0.1);
                });
                self.draw();
                self.with(|this| assert!(this.script.ui.pane.size.width > px(500.) && this.script.ui.pane.size.height > px(330.), "{:?}", this.script.ui.pane));
                self.click_code(true, 0);
                let before = self.shader_text();
                // The menus, then the keys: Godot's words and shortcuts.
                self.put_cursor(4, 1);
                self.choose_in("Édition", &["Ligne", "Commenter ou décommenter"]);
                assert!(self.shader_text().contains("\n//\tALBEDO"), "{}", self.shader_text());
                self.key("cmd-k");
                assert_eq!(self.shader_text(), before);
                self.key("cmd-shift-down");
                assert_eq!((self.shader_text().matches("ALBEDO").count(), self.cursor()), (3, (5, 1)));
                self.key("alt-up");
                assert_eq!(self.cursor(), (4, 1));
                self.key("cmd-shift-k");
                assert_eq!(self.shader_text(), before);
                self.choose_in("Édition", &["Indentation", "Convertir en espaces"]);
                assert!(self.shader_text().contains("\n    ALBEDO"));
                self.picture();
                self.choose_in("Édition", &["Annuler"]);
                assert_eq!(self.shader_text(), before);
                self.picture();
                println!("SHADER EDITOR MENUS PASS lines and indentation, by the menus and by the keys");
            }
            7 => {
                let (_, rows) = self.view();
                self.put_cursor(4, 1);
                self.choose_in("Édition", &["Repli", "Replier ou déplier la ligne"]);
                assert_eq!((self.view().1, self.cursor().0), (rows - 2, 3), "the body goes, and its braces stay");
                self.picture();
                self.key("cmd-ctrl-f");
                assert_eq!(self.view().1, rows);
                self.choose_in("Atteindre", &["Signets", "Ajouter ou retirer un signet"]);
                self.put_cursor(0, 0);
                self.type_code("\n");
                self.key("cmd-shift-b");
                assert_eq!(self.cursor(), (4, 0), "the bookmark went down with its line");
                self.key("cmd-z");
                self.choose_in("Atteindre", &["Signets", "Retirer tous les signets"]);
                assert!(self.with(|this| !this.script_dirty() && this.script.open.as_ref().unwrap().bookmarks.is_empty()));
                println!("SHADER EDITOR FOLD PASS a block folds, and a bookmark follows its line");
            }
            8 => {
                self.choose_in("zoom", &["150 %"]);
                let state = self.with(|this| this.script.open.as_ref().unwrap().component.as_ref().unwrap().state.clone());
                assert_eq!(state.read(self.cx).line_height(), Some(px(30.)));
                self.picture();
                self.key("cmd--");
                self.with(|this| assert_eq!(this.script.ui.zoom, 143));
                self.choose_in("zoom", &["100 %"]);
                // A text longer than the panel: its small map scrolls it.
                let before = self.shader_text();
                self.with(|this| {
                    let open = this.script.open.as_mut().unwrap();
                    let end = open.buffer.lines().len() - 1;
                    open.buffer.set_cursor(crate::script::buffer::Pos::new(end, 0), false);
                    open.buffer.insert(&(0..80).map(|index| format!("float f{index}() {{ return {index}.0; }}\n")).collect::<String>());
                    open.buffer.set_cursor(Default::default(), false);
                });
                self.draw();
                self.picture();
                let map = self.with(|this| this.script.ui.map_bounds);
                run_test_input(TestInput::Click(point(map.center().x, map.top() + px(90.))), self.window, self.cx);
                let (top, _) = self.view();
                assert!((40. ..60.).contains(&top), "the map scrolled to {top}: {map:?}");
                self.picture();
                println!("SHADER EDITOR MAP PASS a click shows its lines");
                self.key("cmd-z");
                assert_eq!(self.shader_text(), before);
                self.draw();
            }
            9 => {
                // Another file: the list, its filter and the arrows.
                self.with(|this| {
                    this.layout.set_share(&[], 0.3);
                    this.layout.set_share(&[true], 0.7);
                    let root = this.files.root().to_path_buf();
                    std::fs::write(root.join("shader/wave.gdshaderinc"), "float wave(float x) {\n\treturn sin(x);\n}\n").unwrap();
                    this.files.refresh();
                });
                let include = self.with(|this| this.files.root().join("shader/wave.gdshaderinc"));
                self.entity.update(self.cx, |this, cx| this.open_script(&include, cx)).unwrap();
                self.draw();
                assert_eq!(self.held().0, "res://shader/wave.gdshaderinc");
                self.press("shader:file:tint.gdshader");
                self.draw();
                assert_eq!(self.held().0, SHADER);
                self.picture();
                self.filter("Filtrer les documents", "wav");
                self.with(|this| this.test.points.clear());
                self.draw();
                self.with(|this| assert!(this.test.points.contains_key("shader:file:wave.gdshaderinc") && !this.test.points.contains_key("shader:file:tint.gdshader")));
                self.key("enter");
                self.filter("Filtrer les documents", "");
                self.key("enter");
                self.click_code(true, 0);
                self.with(|this| this.save_code_as(&this.files.root().join("shader/tint.gdshader"), &this.files.root().join("shader/copy.gdshader")).unwrap());
                self.with(|this| {
                    let read = |name: &str| std::fs::read_to_string(this.files.root().join("shader").join(name)).unwrap();
                    assert_eq!(read("copy.gdshader"), read("tint.gdshader"));
                });
                assert_eq!(self.held().0, "res://shader/copy.gdshader");
                println!("SHADER EDITOR LIST PASS a filter, and a copy that takes the place of the first");
            }
            10 => {
                self.choose_in("Fichier", &["Fermer"]);
                assert_eq!(self.files(), ["res://shader/wave.gdshaderinc"]);
                self.choose_in("Fichier", &["Rouvrir le fichier fermé"]);
                assert_eq!(self.held().0, "res://shader/copy.gdshader");
                self.choose_in("Fichier", &["Fermer tout"]);
                assert!(self.files().is_empty());
                self.with(|this| {
                    for name in ["copy.gdshader", "wave.gdshaderinc"] {
                        std::fs::remove_file(this.files.root().join("shader").join(name)).unwrap();
                    }
                    this.files.refresh();
                });
                self.open_file("tint", "shader/tint.gdshader");
                assert_eq!(self.held().0, SHADER);
                self.click_code(true, 0);
                println!("SHADER EDITOR FILES PASS closed, opened again, all closed");
            }
            11 => {
                self.command(Command::Profile(ProfileId::Workbench));
                self.draw();
                assert_eq!((self.files(), self.with(|this| this.script.shaders)), (vec![SCRIPT.to_owned(), SHADER.to_owned()], false));
                self.command(Command::TogglePanel(Panel::Shader));
                self.draw();
                assert_eq!((self.files(), self.with(|this| this.script.shaders)), (vec![SHADER.to_owned()], true), "opened, the panel has the shaders");
                self.command(Command::TogglePanel(Panel::Shader));
                self.draw();
                assert_eq!(self.files(), [SCRIPT, SHADER]);
                println!("SHADER EDITOR WORKBENCH PASS without its panel, the shader is among the scripts");
            }
            12 => {
                self.command(Command::Profile(ProfileId::Godot));
                self.press("area:Script");
                self.shows(&[Panel::Shader]);
                self.click_code(true, 0);
                assert_eq!(self.files(), [SHADER], "its layout comes back as it was left");
                self.key("cmd-w");
                self.with(|this| assert!(this.script.open.is_none(), "{}", this.status));
                self.shows(&[Panel::Shader]);
                self.press("bottom:Éditeur de shader");
                self.hides(&[Panel::Shader]);
                self.draw();
                assert_eq!(self.files(), [SCRIPT], "the commands go to the panel that is seen");
                println!("SHADER EDITOR CLOSE PASS its tab, then its panel");
            }
            13 => demo::clip_end(),
            _ => unreachable!(),
        }
        true
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    run(entity, window, cx, "SHADER EDITOR", STEPS, |test, step| test.shader_editor(step));
}

/// Runs the steps of a mode of Godot's interface, each once the editor is at rest.
pub(super) fn run(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App, name: &'static str, steps: usize, run: fn(&mut Interface, usize) -> bool) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step < steps {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(70), "{name} step {step}: {}", this.status);
                            // The steps go on while B holds a vertex, to look at the drag.
                            (this.busy() && this.vertex_snap.is_none()) || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.external.running()
                        })
                        .unwrap();
                    if !waiting && run(&mut Interface { entity: &entity, window, cx }, step) {
                        step += 1;
                        window.refresh();
                    }
                })
                .unwrap();
            }
            println!("{name} PASS");
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
