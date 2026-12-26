//! The `files` mode, with real clicks and drags in Fichiers: a new folder, a
//! folder moved into it, a texture and the open scene renamed, a script
//! created, then put in the trash, and several files at once. An independent Godot then opens the project.

use super::materials::Test;
use crate::commands::Command;
use crate::system::PathText as _;
use crate::{TestInput, Workbench, run_test_input, test_key, test_text};
use gpui::{App, WeakEntity, Window};
use std::path::Path;
use std::time::{Duration, Instant};

impl Test<'_> {
    fn redraw_files(&mut self) {
        for _ in 0..2 {
            self.window.draw(self.cx).clear(self.cx);
        }
    }

    pub(super) fn file_place(&mut self, name: &str) -> gpui::Point<gpui::Pixels> {
        let name = &crate::files::test_entry(self.entity, name, self.cx);
        self.with(|this| this.files.verify_files.clear());
        if self.with(|this| this.files.entry_names().contains(name)) {
            crate::files::scroll_to_test_file(self.entity, name, self.window, self.cx);
        }
        self.redraw_files();
        self.with(|this| {
            let at = *this.files.verify_files.get(name).unwrap_or_else(|| panic!("{name} was not drawn: {:?}", this.files.entry_names()));
            assert!(this.files.pane.contains(&at), "{name} is outside Fichiers");
            at
        })
    }

    pub(super) fn press_file(&mut self, name: &str) {
        let at = self.file_place(name);
        run_test_input(TestInput::Click(at), self.window, self.cx);
    }

    /// Right-clicks a file, and chooses in its menu.
    pub(super) fn choose_file(&mut self, name: &str, command: Command) {
        let at = self.file_place(name);
        crate::context_menu::test_right_click(at, self.window, self.cx);
        self.redraw_files();
        let entry = self.with(|this| {
            let entry = this.test.points[&format!("menu:{}", command.label())];
            assert!(this.files.pane.contains(&entry), "the menu stays inside Fichiers");
            entry
        });
        run_test_input(TestInput::Click(entry), self.window, self.cx);
    }

    /// Clicks a file with a modifier key: ⌘ adds or removes it, ⇧ takes the ones between.
    fn click_with(&mut self, name: &str, modifiers: gpui::Modifiers) {
        let position = self.file_place(name);
        let down = gpui::MouseDownEvent { button: gpui::MouseButton::Left, position, modifiers, click_count: 1, ..Default::default() };
        self.window.dispatch_event(gpui::PlatformInput::MouseDown(down), self.cx);
        crate::verify::input::test_mouse_up(position, modifiers, self.window, self.cx);
        if crate::demo::recording() {
            self.redraw_files();
            crate::demo::frame(self.window, 650, Some(position));
        }
    }

    fn chosen(&mut self) -> Vec<String> {
        self.with(|this| this.files.chosen().iter().map(|path| path.slashed()).collect())
    }

    /// Whether the two files of the test are in `res://`, with their links.
    fn assert_together(&mut self, moved: bool) {
        let status = self.with(|this| this.status.clone());
        for name in ["tile_material.tres", "tiles_rough.webp"] {
            assert_eq!(self.both(&format!("stage/{name}")), [!moved; 2], "{status}");
            assert_eq!(self.both(name), [moved; 2], "{status}");
        }
        assert_eq!(self.both("tiles_rough.webp.import"), [moved; 2]);
        assert_eq!(self.both("stage/tiles.tres"), [true; 2], "the file taken out of the choice stays");
        let folder = if moved { "" } else { "stage/" };
        let material = self.file_text(&format!("{folder}tile_material.tres"));
        assert!(material.contains(&format!("path=\"res://{folder}tiles_rough.webp\"")), "{material}");
    }

    fn name_it(&mut self, text: &str) {
        self.redraw_files();
        test_text(text, self.window, self.cx);
        if crate::demo::recording() {
            self.redraw_files();
            crate::demo::frame(self.window, 700, None);
        }
        test_key("enter", self.window, self.cx);
        self.redraw_files();
        self.with(|this| assert!(this.number_input.is_none(), "{text}: {}", this.status));
    }

    fn both(&mut self, relative: &str) -> [bool; 2] {
        self.with(|this| [this.files.root().join(relative).exists(), this.preview.join(relative).exists()])
    }

    fn file_text(&mut self, relative: &str) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(relative)).unwrap())
    }

    fn files_step(&mut self, step: usize) {
        match step {
            0 => {
                run_test_input(TestInput::Menu(Command::NewFolder), self.window, self.cx);
            }
            1 => {
                self.name_it("objets");
                assert_eq!(self.both("objets"), [true; 2]);
                let (start, end) = (self.file_place("coin"), self.file_place("objets"));
                run_test_input(TestInput::BoxPreview { start, end }, self.window, self.cx);
                self.window.draw(self.cx).clear(self.cx);
                run_test_input(TestInput::Release(end), self.window, self.cx);
            }
            2 => {
                let status = self.with(|this| this.status.clone());
                assert_eq!((self.both("coin"), self.both("objets/coin/coin.tscn")), ([false; 2], [true; 2]), "{status}");
                assert!(status.ends_with("2 fichiers mis à jour"), "{status}");
                assert!(self.file_text("game.tscn").contains("path=\"res://objets/coin/coin.tscn\""));
                assert!(self.file_text("objets/coin/coin.tscn").contains("path=\"res://objets/coin/coin.gd\""));
                println!("FILES MOVE PASS a folder and the links to its files");
                self.press_file("stage");
                self.choose_file("tiles_albedo.webp", Command::RenameFile);
                self.name_it("carreaux");
            }
            3 => {
                assert_eq!((self.both("stage/tiles_albedo.webp"), self.both("stage/carreaux.webp.import")), ([false; 2], [true; 2]));
                self.choose_file("stage.tscn", Command::RenameFile);
                self.name_it("niveau.tscn");
            }
            4 => {
                self.with(|this| {
                    assert_eq!(this.scene, "stage/niveau.tscn", "{}", this.status);
                    assert!(!this.document.dirty() && !this.nodes.is_empty());
                    assert_eq!(this.selected_paths.as_slice(), ["ExtraFloor1"], "the selection stays");
                });
                assert!(self.file_text("game.tscn").contains("path=\"res://stage/niveau.tscn\""));
                println!("FILES RENAME PASS a texture and the open scene");
                self.choose_file("niveau.tscn", Command::DeleteFile);
                self.with(|this| assert!(this.files.deletion.is_none() && this.status.contains("est ouverte"), "{}", this.status));
                self.choose_file("niveau.tscn", Command::NewScriptFile);
                self.name_it("essai");
                self.with(|this| {
                    let open = this.script.open.as_ref().expect("the new script opens");
                    assert_eq!(open.resource, "res://stage/essai.gd");
                });
                assert_eq!(self.both("stage/essai.gd"), [true; 2]);
            }
            5 => {
                self.choose_file("essai.gd", Command::DeleteFile);
                self.press_file("delete:no");
                assert_eq!(self.both("stage/essai.gd"), [true; 2], "Annuler keeps the file");
                self.choose_file("essai.gd", Command::DeleteFile);
                self.press_file("delete:yes");
                assert_eq!(self.both("stage/essai.gd"), [false; 2]);
                self.with(|this| assert!(this.script.open.is_none(), "its editor closes"));
                self.choose_file("niveau.tscn", Command::NewSceneFile);
                self.press_file("root:2D");
                self.name_it("carte");
            }
            6 => {
                self.with(|this| {
                    assert_eq!(this.scene, "stage/carte.tscn", "{}", this.status);
                    assert_eq!((this.nodes[0].name.as_str(), this.nodes[0].class.as_str()), ("Carte", "Node2D"));
                });
                println!("FILES CREATE PASS a script put in the trash, and a scene in its tab");
                self.file_place("niveau.tscn");
                // A file that others use says so, and Godot's own file stays.
                self.with(|this| {
                    this.files.show("objets/coin".into());
                    this.files.selected = Some("coin.gd".into());
                    this.ask_deletion().unwrap();
                    assert_eq!(this.files.deletion.as_ref().unwrap().users, [Path::new("objets/coin/coin.tscn")]);
                    this.files.deletion = None;
                    this.files.show("".into());
                    this.files.selected = Some("project.godot".into());
                    assert!(this.ask_deletion().is_err());
                    this.files.show("stage".into());
                });
                self.press_file("files:large");
                self.with(|this| assert!(this.files.large && this.layout.large_files()));
                self.press_file("tile_material.tres");
                self.click_with("tiles_rough.webp", gpui::Modifiers::shift());
                assert_eq!(self.chosen(), ["stage/tile_material.tres", "stage/tiles.tres", "stage/tiles_rough.webp"]);
                self.click_with("tiles.tres", gpui::Modifiers::command());
                assert_eq!(self.chosen(), ["stage/tile_material.tres", "stage/tiles_rough.webp"]);
            }
            7 => {
                // Godot has drawn the pictures of the folder: the binary meshes among them name this material.
                let solo = |test: &mut Self| {
                    if crate::demo::recording() {
                        test.entity.update(test.cx, |this, cx| this.toggle_solo(crate::layout::Panel::Files, cx)).unwrap();
                    }
                };
                solo(self);
                self.redraw_files();
                crate::demo::clip("undo-move");
                // The arrow of the parent folder takes the files too.
                let start = self.file_place("tiles_rough.webp");
                let end = self.with(|this| this.files.verify_parent.unwrap());
                run_test_input(TestInput::BoxPreview { start, end }, self.window, self.cx);
                self.window.draw(self.cx).clear(self.cx);
                run_test_input(TestInput::Release(end), self.window, self.cx);
            }
            8 => {
                self.assert_together(true);
                run_test_input(TestInput::Shortcut("cmd-z"), self.window, self.cx);
            }
            9 => {
                self.assert_together(false);
                run_test_input(TestInput::Shortcut("cmd-shift-z"), self.window, self.cx);
            }
            10 => {
                self.assert_together(true);
                run_test_input(TestInput::Shortcut("cmd-z"), self.window, self.cx);
            }
            11 => {
                self.assert_together(false);
                self.show_result();
                crate::demo::clip_end();
                println!("FILES SEVERAL PASS two files moved together, undone and redone");
                self.with(|this| {
                    for (root, name) in [(this.files.root().to_path_buf(), "note_a.json"), (this.files.root().to_path_buf(), "note_b.json"), (this.preview.clone(), "note_a.json"), (this.preview.clone(), "note_b.json")] {
                        std::fs::write(root.join("stage").join(name), "{}").unwrap();
                    }
                    this.files.refresh();
                });
                self.press_file("note_a.json");
                self.click_with("note_b.json", gpui::Modifiers::command());
                self.choose_file("note_a.json", Command::DeleteFile);
                assert_eq!(self.chosen().len(), 2, "a right click keeps the choice");
                self.press_file("delete:yes");
                assert_eq!((self.both("stage/note_a.json"), self.both("stage/note_b.json")), ([false; 2], [false; 2]));
                self.press_file("files:large");
                self.with(|this| assert!(!this.files.large && !this.layout.large_files()));
                println!("FILES DELETE PASS two files put in the trash together");
            }
            _ => unreachable!(),
        }
    }
}

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step < 12 {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(40), "files step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.previews.waiting()
                        })
                        .unwrap();
                    if !waiting {
                        (Test { entity: &entity, window, cx }).files_step(step);
                        step += 1;
                        window.refresh();
                    }
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
