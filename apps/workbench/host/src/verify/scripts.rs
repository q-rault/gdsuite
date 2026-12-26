//! The `scripts` mode, with real clicks and keys: what spans several scripts.
//! A text is searched in every file, opened, replaced and put back.

use super::materials::Test;
use crate::commands::Command;
use crate::layout::Panel;
use crate::{Workbench, test_key};
use gpui::{App, WeakEntity, Window};
use std::time::{Duration, Instant};

const NAME: &str = "is_instance_valid";
const CAMERA: &str = "player/follow_camera.gd";
const ENEMY: &str = "enemy/enemy.gd";

impl Test<'_> {
    fn script_disk(&mut self, file: &str) -> String {
        self.with(|this| std::fs::read_to_string(this.files.root().join(file)).unwrap())
    }

    /// The open scripts, and whether each has edits.
    fn scripts(&mut self) -> Vec<(String, bool)> {
        self.with(|this| this.script.scripts().map(|open| (open.path.file_name().unwrap().to_string_lossy().into_owned(), open.buffer.dirty())).collect())
    }

    fn open_file(&mut self, file: &str) {
        self.entity
            .update(self.cx, |this, cx| {
                let path = this.files.root().join(file);
                this.open_script(&path, cx);
            })
            .unwrap();
    }

    fn type_end(&mut self, end: &str) {
        self.with(|this| {
            let open = this.script.open.as_mut().unwrap();
            let text = open.buffer.text() + end;
            assert!(open.buffer.replace_all(&text));
        });
    }

    /// Puts the cursor at the end of the script shown.
    fn new_line(&mut self) {
        self.type_end("\n\nfunc _essai() -> void:\n\t");
        self.with(|this| {
            let buffer = &mut this.script.open.as_mut().unwrap().buffer;
            let line = buffer.lines().len() - 1;
            buffer.set_cursor(crate::script::buffer::Pos::new(line, 1), false);
            this.script.editing = true;
        });
    }

    fn type_here(&mut self, text: &str) {
        super::script::type_text(text, self.window, self.cx);
        self.entity.update(self.cx, |this, cx| this.script_component_changed(cx)).unwrap();
        self.window.draw(self.cx).clear(self.cx);
    }

    fn offered(&mut self) -> Vec<String> {
        self.with(|this| {
            this.finish_completion();
            this.script.completion.as_ref().map(|list| list.items.iter().map(|item| item.name.clone()).collect()).unwrap_or_default()
        })
    }

    fn close_unsaved(&mut self) {
        for _ in 0..2 {
            self.with(|this| this.close_shown_script());
        }
    }

    fn open_text(&mut self) -> (String, String) {
        self.with(|this| {
            let open = this.script.open.as_ref().expect("a script is open");
            (open.resource.clone(), open.buffer.text())
        })
    }

    fn scripts_step(&mut self, step: usize) {
        match step {
            0 => self.menu(Command::FindInFiles),
            1 => {
                self.with(|this| assert!(this.panel_shown(Panel::Search) && this.number_input.is_some(), "the query takes the keys"));
                self.fill("find:query", NAME);
            }
            2 => {
                let places = self.with(|this| this.find_files.places());
                assert_eq!(places, [(ENEMY.to_owned(), vec![34]), (CAMERA.to_owned(), vec![21])]);
                self.hit(&format!("find:line:{CAMERA}:21"));
            }
            3 => {
                self.with(|this| {
                    let open = this.script.open.as_ref().expect("the result opens its script");
                    assert_eq!((open.resource.as_str(), open.buffer.selected_text().as_deref()), ("res://player/follow_camera.gd", Some(NAME)));
                    assert!(this.panel_shown(Panel::Script) && this.panel_shown(Panel::Search));
                });
                println!("SCRIPTS FIND PASS every script is searched, and a result opens at its line");
                crate::demo::clip("undo-replace");
                self.hit("find:replacing");
                self.fill("find:replace", "est_valide");
            }
            4 => self.hit("find:all"),
            5 => {
                assert!(self.script_disk(ENEMY).contains("if est_valide(contact_collider)"), "a closed script is written");
                assert!(self.script_disk(CAMERA).contains(NAME) && self.open_text().1.contains("while est_valide(node)"), "the open one waits for a save");
                self.with(|this| assert!(this.script_dirty() && this.status.starts_with("2 remplacements dans 2 fichiers"), "{}", this.status));
                self.hit("find:undo");
            }
            6 => {
                assert!(self.script_disk(ENEMY).contains(NAME) && self.open_text().1.contains(NAME));
                assert_eq!(self.with(|this| this.find_files.places().len()), 2, "searched again");
                self.show_result();
                crate::demo::clip_end();
                // The open script holds the same text again, as an edit.
                self.with(|this| assert!(this.save_script()));
                self.hit("find:replacing");
                println!("SCRIPTS REPLACE PASS a closed script, an open one, then both taken back");
                test_key("cmd-shift-f", self.window, self.cx);
                self.with(|this| assert!(this.number_input.is_some(), "the shortcut comes back to the query"));
                test_key("escape", self.window, self.cx);
            }
            7 => {
                // The camera's script is open: two others beside it, one with edits.
                self.type_end("\n# Un\n");
                self.open_file(ENEMY);
                self.open_file("coin/coin.gd");
                self.type_end("\n# Deux\n");
            }
            8 => {
                assert_eq!(self.scripts(), [("follow_camera.gd", true), ("enemy.gd", false), ("coin.gd", true)].map(|(name, edited)| (name.to_owned(), edited)));
                self.hit("script:res://player/follow_camera.gd");
            }
            9 => {
                let (resource, text) = self.open_text();
                assert!(resource == "res://player/follow_camera.gd" && text.ends_with("# Un\n"), "its edits stay");
                assert!(!self.script_disk(CAMERA).contains("# Un") && !self.script_disk("coin/coin.gd").contains("# Deux"));
                super::script::type_text("# Ici\n", self.window, self.cx);
            }
            10 => {
                assert!(self.open_text().1.contains("# Ici\n"), "the clicked script takes the keys");
                test_key("cmd-s", self.window, self.cx);
                assert!(self.script_disk(CAMERA).contains("# Un") && !self.script_disk("coin/coin.gd").contains("# Deux"), "⌘S writes the one shown");
                self.menu(Command::Save);
            }
            11 => {
                assert!(self.script_disk("coin/coin.gd").contains("# Deux"), "Enregistrer la scène writes them all");
                assert!(self.with(|this| !this.script_dirty()));
                self.type_end("# Perdu\n");
                self.hit("script:close:res://player/follow_camera.gd");
            }
            12 => {
                self.with(|this| assert!(this.status.contains("n’est pas enregistré"), "{}", this.status));
                assert_eq!(self.scripts().len(), 3);
                self.hit("script:close:res://player/follow_camera.gd");
            }
            13 => {
                assert_eq!((self.scripts().len(), self.open_text().0.as_str()), (2, "res://enemy/enemy.gd"));
                assert!(!self.script_disk(CAMERA).contains("Perdu"));
                test_key("cmd-w", self.window, self.cx);
                assert_eq!(self.scripts(), [("coin.gd".to_owned(), false)]);
                let session = self.with(|this| this.script_session());
                assert_eq!(session, (vec!["coin/coin.gd".to_owned()], Some("coin/coin.gd".to_owned())));
                println!("SCRIPTS TABS PASS three scripts keep their edits, are saved and closed");
            }
            14 => {
                self.open_file(ENEMY);
                self.new_line();
            }
            15 => {
                self.type_here("$");
                assert!(self.offered().contains(&"SoundHit".to_owned()), "a node of enemy.tscn, which is not open: {:?}", self.offered());
                self.type_here("ray");
                assert_eq!(self.offered(), ["Enemy/Skeleton/RayFloor", "Enemy/Skeleton/RayWall"]);
                self.window.refresh();
            }
            16 => {
                test_key("enter", self.window, self.cx);
                self.type_here(" if Input.is_action_pressed(\"ju");
                assert_eq!(self.offered(), ["jump"]);
                test_key("enter", self.window, self.cx);
                let text = self.open_text().1;
                assert!(text.contains("$Enemy/Skeleton/RayFloor if Input.is_action_pressed(\"jump\""), "{text}");
                self.close_unsaved();
                self.open_file("stage/stage.gd");
                self.new_line();
            }
            17 => {
                self.type_here("$extrafloor");
                let live = self.offered();
                assert!(live.contains(&"ExtraFloor1".to_owned()) && live.contains(&"ExtraFloor2".to_owned()), "{live:?}");
                test_key("escape", self.window, self.cx);
                self.close_unsaved();
                println!("SCRIPTS NAMES PASS nodes after $, of a saved scene and of the open one, and an action");
            }
            18 => {
                // A closed script that names the node twice.
                assert_eq!(self.scripts(), [("coin.gd".to_owned(), false)]);
                if crate::demo::recording() {
                    // The lines that will change, instead of the last search.
                    self.entity
                        .update(self.cx, |this, cx| {
                            this.toggle_panel(Panel::Search, cx);
                            let path = this.files.root().join("stage/stage.gd");
                            this.open_script(&path, cx);
                            let lines = this.script.open.as_ref().unwrap().buffer.lines();
                            let line = lines.iter().position(|line| line.contains("$DirectionalLight3D")).unwrap();
                            this.place_cursor(crate::script::buffer::Pos::new(line, 0));
                        })
                        .unwrap();
                    self.show_result();
                }
                crate::demo::clip("rename-scripts");
                // As a click in the tree does.
                let focus = self.with(|this| this.focus.clone());
                self.window.focus(&focus, self.cx);
                self.with(|this| {
                    this.script.editing = false;
                    this.select("DirectionalLight3D", false);
                });
            }
            19 => {
                self.menu(Command::Rename);
            }
            20 => {
                self.window.draw(self.cx).clear(self.cx);
                self.with(|this| assert!(this.rename_input.is_some(), "{} {:?} {}", this.selection, this.can_rename(), this.status));
                for key in ["cmd-a", "backspace"] {
                    test_key(key, self.window, self.cx);
                }
                super::script::type_text("Grand soleil", self.window, self.cx);
                self.with(|this| assert_eq!(this.rename_input.as_ref().map(|input| input.text.as_str()), Some("Grand soleil")));
                test_key("enter", self.window, self.cx);
            }
            21 => {
                assert!(self.scripts().contains(&("stage.gd".to_owned(), true)), "it opens, changed: {:?}", self.scripts());
                self.with(|this| assert!(this.status.contains("2 chemins ont suivi dans 1 script"), "{}", this.status));
                assert!(self.script_disk("stage/stage.gd").contains("$DirectionalLight3D.duplicate()"), "nothing is written before the scene");
                self.menu(Command::Undo);
            }
            22 => {
                assert!(self.scripts().contains(&("stage.gd".to_owned(), false)), "undone with the scene: {:?}", self.scripts());
                assert!(self.script_disk("stage/stage.gd").contains("= $DirectionalLight3D.duplicate()"), "the same text comes back");
                self.menu(Command::Redo);
            }
            23 => {
                self.menu(Command::Save);
            }
            24 => {
                assert!(self.script_disk("stage/stage.gd").contains("= $\"Grand soleil\".duplicate()"), "saved with the scene");
                assert!(self.scripts().contains(&("stage.gd".to_owned(), false)));
                self.show_result();
                crate::demo::clip_end();
                println!("SCRIPTS RENAME PASS the script of a renamed node follows, back and forth, and is saved with the scene");
            }
            25 => {
                crate::demo::clip("move-scripts");
                self.with(|this| this.drop_scene_node("Grand soleil", "ExtraFloor1").unwrap());
            }
            26 => {
                self.with(|this| assert!(this.status.contains("Parent du nœud changé. 2 chemins ont suivi dans 1 script"), "{}", this.status));
                let text = self.with(|this| this.script.scripts().find(|open| open.resource == "res://stage/stage.gd").unwrap().buffer.text());
                assert!(text.contains("= $\"ExtraFloor1/Grand soleil\".duplicate()"), "{text}");
                assert!(self.script_disk("stage/stage.gd").contains("= $\"Grand soleil\".duplicate()"), "nothing is written before the scene");
                self.show_result();
                self.menu(Command::Undo);
            }
            27 => {
                assert!(self.scripts().contains(&("stage.gd".to_owned(), false)), "the saved text comes back: {:?}", self.scripts());
                self.menu(Command::Redo);
            }
            28 => {
                self.menu(Command::Save);
            }
            29 => {
                assert!(self.script_disk("stage/stage.gd").contains("= $\"ExtraFloor1/Grand soleil\".duplicate()"), "saved with the scene");
                assert!(self.scripts().contains(&("stage.gd".to_owned(), false)));
                self.show_result();
                crate::demo::clip_end();
                println!("SCRIPTS MOVE PASS the script of a node under another parent follows, back and forth, and is saved with the scene");
            }
            _ => unreachable!(),
        }
    }
}

const STEPS: usize = 30;

pub(crate) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let mut step = 0;
            while step <= STEPS {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                cx.update(|window, cx| {
                    let waiting = entity
                        .update(cx, |this, _| {
                            assert!(start.elapsed() < crate::verify::patience(80), "scripts step {step}: {}", this.status);
                            this.busy() || this.properties.pending.is_some() || this.properties.pending_edit.is_some() || this.find_files.busy() || this.following_rename()
                                || step == 19 && !this.can_rename()
                        })
                        .unwrap();
                    if waiting {
                        return;
                    }
                    if step < STEPS {
                        (Test { entity: &entity, window, cx }).scripts_step(step);
                        window.refresh();
                    }
                    step += 1;
                })
                .unwrap();
            }
            cx.update(|window, _| window.remove_window()).unwrap();
        })
        .detach();
}
